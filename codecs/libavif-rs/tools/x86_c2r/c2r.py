"""Typing-aware C-subset printer for libaom's x86 intrinsics files (not C2Rust).

Usage: python3 tools/x86_c2r/c2r.py configs/NAME.json [WORK_DIR]
       (normally driven by tools/x86_c2r/assemble.py)

Needs pycparser and clang's x86 intrinsic headers (CLANG_INCLUDE, default:
the Command Line Tools on macOS) for the intrinsic signatures. Written for the
x86 counterparts of the still-image Neon families (port ADR 0058, amendment
of 2026-11-14); like the printer of the high-bitdepth transforms it is not
part of the build. Its output is reviewed and tested like a hand
translation: tools/x86_c2r/callseq.py compares the call sequence of every
function with the C, and the gates of ADR 0056/0058 compare the result with
the original's SIMD build.

The config names the C source, the target feature, the stub prelude (typedefs
and prototypes of external functions), Rust-side macros for C statement
macros, exported RTCD names, and functions to skip. The printer keeps the C
statement order, names, constants and comments; it makes C's integer
conversions explicit and fails on any construct it does not know.
"""
import json
import os
import re
import sys
from pathlib import Path

from pycparser import c_ast, c_parser

import intrin

INTRIN = intrin.load()

SCALAR = {
    'int': 'i32', 'signed int': 'i32', 'unsigned int': 'u32', 'unsigned': 'u32', 'short': 'i16',
    'unsigned short': 'u16', 'char': 'i8', 'signed char': 'i8', 'unsigned char': 'u8', 'long long': 'i64',
    'unsigned long long': 'u64', 'long': 'i64', 'unsigned long': 'u64',
    'int8_t': 'i8', 'int16_t': 'i16', 'int32_t': 'i32', 'int64_t': 'i64', 'uint8_t': 'u8', 'uint16_t': 'u16',
    'uint32_t': 'u32', 'uint64_t': 'u64', 'size_t': 'usize', 'intptr_t': 'isize', 'ptrdiff_t': 'isize',
    'tran_low_t': 'i32', 'TX_SIZE': 'u8', 'TX_TYPE': 'u8', 'ITX_TYPE_1D': 'u8', 'bool': 'bool',
    'double': 'f64', 'float': 'f32', 'TX_CLASS': 'u8', 'PREDICTION_MODE': 'u8', 'qm_val_t': 'u8', 'CONV_BUF_TYPE': 'u16', 'TXFM_TYPE': 'u8', 'TX_TYPE_1D': 'u8',
}
VECTORS = {'__m128i', '__m256i', '__m128', '__m256', '__m128d', '__m256d', '__m64'}
RANK = {'i32': (1, False), 'u32': (1, True), 'i64': (2, False), 'u64': (2, True), 'isize': (2, False),
        'usize': (2, True)}
# Shift intrinsics whose count is an `int` in C and an immediate in Rust.
IMM_SHIFTS = re.compile(r'^_mm(256)?_(slli|srli|srai)_(epi16|epi32|epi64)$')
REG_SHIFT = {'slli': 'sll', 'srli': 'srl', 'srai': 'sra'}

# Known safe external functions (imported from libaom/ or hand-written simd/).
KNOWN_SAFE_EXTERNS = {
    'AOMMIN', 'AOMMAX',
    'cospi_slice', 'sinpi_slice', 'flip_cfg', 'get_rect_tx_log_ratio', 'get_txh_idx', 'get_txw_idx',
    'get_txb_bhl', 'get_txb_high', 'get_txb_wide',
    'xx_set2_epi16', 'xx_round_epu16', 'xx_roundn_epu16', 'xx_roundn_epu32',
    'xx_roundn_epi16_unsigned', 'xx_roundn_epi32_unsigned', 'xx_roundn_epi16',
    'yy_set2_epi16', 'yy_set_m128i', 'yy_roundn_epu16',
    'pair_set_epi16', 'mm_reverse_epi16', 'octa_set_epi16',
    'pair_set_w16_epi16', 'round_shift_32_avx2', 'scale_round_avx2',
    'btf_16_w16_avx2_val', 'btf_16_adds_subs_avx2_val', 'btf_32_add_sub_avx2_val',
    'btf_16_w4_sse2_val',
    'btf_32_avx2_type0_val', 'btf_32_avx2_type1_val',
    'btf_32_avx2_type0_new_val', 'btf_32_avx2_type1_new_val',
    # Hand-written safe helpers in parts/*.hand.rs (updated in Phase L9)
    'invert_sign_32_sse2', 'calculate_non_zero_count',
    'highbd_transpose4x8_8x4_low_sse2_val', 'highbd_transpose4x8_8x4_high_sse2_val',
    'highbd_transpose4x8_8x4_sse2_val', 'highbd_transpose8x8_low_sse2_val',
    'highbd_transpose8x8_high_sse2_val', 'highbd_transpose8x8_sse2_val',
}
# Public safe functions emitted across configs in the current assemble.py run.
SAFE_FUNCS = set(KNOWN_SAFE_EXTERNS)
# Public vector-core twins emitted across configs: name -> (core_name, param_modes, ret).
PUBLIC_CORE_TWINS = {}
PUBLIC_BODY_TWINS = {}
# Canonical hashes of outlined helpers emitted across configs to guarantee 0 duplicate copies.
GLOBAL_OUTLINED_KEYS = set()


def _is_ptr_intrin(name, info):
    if name in ('_mm_loadh_pi', '_mm_storeh_pi', '_mm_loadl_pi', '_mm_storel_pi'):
        return True
    if name in ('_mm_storeu_si32', '_mm_loadu_si32', '_mm_storeu_si16', '_mm_loadu_si16',
                '_mm_storeu_si64', '_mm_loadu_si64', '_mm256_broadcast_pd', '_mm256_broadcast_ps',
                '_mm256_broadcast_ss', '_mm_broadcast_ss', '_mm256_broadcast_sd',
                '_mm_undefined_si128', '_mm256_undefined_si256', '_mm_undefined_ps',
                '_mm256_undefined_ps', '_mm_undefined_pd', '_mm256_undefined_pd',
                '_mm256_zeroupper', '_mm256_zeroall'):
        return True
    if info.get('macro'):
        return any(k in name for k in ('gather', 'load', 'store', 'stream', 'broadcast'))
    return any('*' in p for p in info.get('params', []))


PTR_INTRINS = {name for name, info in INTRIN.items() if _is_ptr_intrin(name, info)}


class Unsupported(Exception):
    pass


class _ClosureBail(Exception):
    """Raised during trial emission of a closure-backed safe body to fall back cleanly."""
    pass


ELEM_SIZES = {
    ('int', 'i8'): 1, ('int', 'u8'): 1, ('bool',): 1,
    ('int', 'i16'): 2, ('int', 'u16'): 2,
    ('int', 'i32'): 4, ('int', 'u32'): 4, ('float', 'f32'): 4,
    ('int', 'i64'): 8, ('int', 'u64'): 8, ('float', 'f64'): 8, ('vec', '__m64'): 8,
    ('vec', '__m128i'): 16, ('vec', '__m128'): 16, ('vec', '__m128d'): 16,
    ('vec', '__m256i'): 32, ('vec', '__m256'): 32, ('vec', '__m256d'): 32,
    ('void',): 1,
}


def elem_size(t):
    s = ELEM_SIZES.get(t)
    if s is not None:
        return s
    if t and t[0] == 'arr' and t[2] is not None and str(t[2]).isdigit():
        inner = elem_size(t[1])
        if inner is not None:
            return inner * int(t[2])
    return None


# Types: ('int', rust) | ('lit',) integer literal/const expr | ('bool',) | ('vec', name) |
# ('ptr', T, const) | ('slice', T, const, size_or_None) | ('ref', T, const) |
# ('arr', T, size_rust) | ('fn', ret, [params], name) | ('fnptr', typedef) |
# ('struct', name) | ('void',) | ('float', 'f32'|'f64') | ('flit',) floating literal
def rust_type(t):
    k = t[0]
    if k in ('int', 'float'):
        return t[1]
    if k == 'flit':
        return 'f64'
    if k == 'lit':
        return 'i32'
    if k == 'bool':
        return 'bool'
    if k == 'vec':
        # Rust dropped the MMX type; a `__m64 *` only ever addresses 8 bytes here.
        return 'u64' if t[1] == '__m64' else t[1]
    if k == 'ptr':
        inner = 'core::ffi::c_void' if t[1][0] == 'void' else rust_type(t[1])
        return ('*const ' if t[2] else '*mut ') + inner
    if k == 'slice':
        prefix = '&' if t[2] else '&mut '
        return f'{prefix}[{rust_type(t[1])}; {t[3]}]' if t[3] is not None else f'{prefix}[{rust_type(t[1])}]'
    if k == 'ref':
        return ('&' if t[2] else '&mut ') + rust_type(t[1])
    if k == 'arr':
        return f'[{rust_type(t[1])}; {t[2]}]'
    if k == 'fnptr':
        return t[1]
    if k == 'struct':
        return t[1]
    if k == 'void':
        return '()'
    raise Unsupported(f'type {t}')


def safe_zero(t):
    """A safe zero initializer expression for type `t`, or None for opaque structs."""
    k = t[0]
    if k in ('int', 'lit'):
        return '0'
    if k in ('float', 'flit'):
        return '0.0'
    if k == 'bool':
        return 'false'
    if k == 'vec':
        return {
            '__m128i': '_mm_setzero_si128()',
            '__m256i': '_mm256_setzero_si256()',
            '__m128': '_mm_setzero_ps()',
            '__m256': '_mm256_setzero_ps()',
            '__m128d': '_mm_setzero_pd()',
            '__m256d': '_mm256_setzero_pd()',
            '__m64': '0u64',
        }.get(t[1])
    if k == 'ptr':
        return 'core::ptr::null()' if t[2] else 'core::ptr::null_mut()'
    if k == 'fnptr':
        return 'None'
    if k == 'arr':
        inner = safe_zero(t[1])
        return f'[{inner}; {t[2]}]' if inner is not None else None
    return None


def is_int(t):
    return t[0] in ('int', 'lit', 'bool')


def promote(t):
    if t[0] == 'lit':
        return t
    if t[0] == 'bool':
        return ('int', 'i32')
    if t[0] == 'int' and t[1] in ('i8', 'i16', 'u8', 'u16'):
        return ('int', 'i32')
    return t


def common(a, b):
    if a[0] in ('float', 'flit') or b[0] in ('float', 'flit'):
        # float op double is double; an unsuffixed literal is a double.
        if ('float', 'f64') in (a, b) or ('flit',) in (a, b) and a != b:
            return ('float', 'f64') if ('flit',) not in (a, b) or ('float', 'f32') not in (a, b) else ('float', 'f64')
        return a if a[0] == 'float' else b
    a, b = promote(a), promote(b)
    if a[0] == 'lit':
        return b
    if b[0] == 'lit':
        return a
    ra, rb = RANK[a[1]], RANK[b[1]]
    if ra[0] != rb[0]:
        return a if ra[0] > rb[0] else b
    return a if ra[1] else b


# Rust precedence, higher binds tighter.
PREC = {'postfix': 14, 'unary': 13, 'as': 12, '*': 11, '/': 11, '%': 11, '+': 10, '-': 10, '<<': 9, '>>': 9,
        '&': 8, '^': 7, '|': 6, '==': 5, '!=': 5, '<': 5, '>': 5, '<=': 5, '>=': 5, '&&': 4, '||': 3,
        'atom': 15, 'low': 0}


class E:
    """An emitted expression: code, type, precedence, and whether it is a constant expression."""

    def __init__(self, code, typ, prec='atom', const=False, place=False):
        self.code, self.typ, self.prec, self.const, self.place = code, typ, PREC[prec], const, place

    def at(self, prec):
        """Code usable as an operand that needs at least precedence `prec`."""
        return self.code if self.prec >= PREC[prec] else f'({self.code})'


class Printer:
    def __init__(self, config, comments, source_lines):
        self.cfg = config
        self.feature = config['feature']
        self.macros = config.get('macros', {})
        self.exports = set(config.get('rtcd', []))
        self.public = set(config.get('public', []))
        self.consts = dict(config.get('consts', {}))
        self.structs = config.get('structs', {})
        self.fnptrs = {}
        self.funcs = {}
        self.globals = {}
        self.typedefs = {}
        self.comments = comments
        self.comment_lines = sorted(comments)
        self.emitted_comments = set()
        self.out = []
        self.indent = 0
        self.scopes = []
        self.fn_ret = None
        self.source_lines = source_lines
        self.aligned = {}
        self.aligned_locals = set()
        self.aligned_globals = set()
        self.fn_body = None
        self.const_vars = set()
        self.loop_next = []
        self.used_unsafe = False
        self.safe_callees = set(SAFE_FUNCS)
        self.core_twins = dict(PUBLIC_CORE_TWINS)
        self.by_val_deref_params = set()
        self.suppress_comments = False
        self.allow_outline = False
        self.current_fn_name = ''
        self.current_fn_shared = False
        self.outline_counter = 0
        self.pending_helpers = []
        self.module_outlined = {}
        self.mutable_vars = set()
        self.force_zero_init = False
        self.disjoint_static_fns = set()
        self.private_wrappers = []
        self.optional_core_bodies = []
        self.promoted_unsafe_fns = set()
        self.private_call_sites = {}
        self.addr_taken_fns = set()
        # Closure-backed safe-kernel split state (Phase L9.5-x86-c2r-v2).
        self.closure_mode = False
        self.closure_bases = {}       # base_id -> (shim_expr, orig_elem_t, orig_const)
        self.closure_shim_setup = []  # extra setup lines emitted inside the unsafe shim
        self.closure_ops = []         # [(op_name, fn_trait_type_str, shim_closure_str)]
        self.closure_op_map = {}      # dedup_key -> op_name
        self.closure_null_checks = {} # base_id -> bool_param_name
        self.closure_zero_poffs = set()
        self.closure_hoisted_arrs = set()
        self.closure_escaped_arrs = set()
        self.closure_derived_map = {} # (kind, base_id) -> derived_base_id
        self.closure_uninit_ptrs = {} # local_ptr_name -> ('single', bid) | ('pair', b0, b1)
        self.closure_sel_helpers = {} # (b0, b1, is_bytes, ptr_ty_str) -> sel_fn_name
        self.closure_hoisted_memalign = {} # c_name -> (rn, elem_t)
        self.body_twins = dict(PUBLIC_BODY_TWINS)  # c_fn_name -> dict describing safe `{name}_body` for direct forwarding

    # ---------------------------------------------------------------- types
    def ctype(self, node, quals=()):
        if isinstance(node, c_ast.TypeDecl):
            return self.ctype(node.type, node.quals)
        if isinstance(node, c_ast.IdentifierType):
            name = ' '.join(node.names)
            if name in SCALAR:
                r = SCALAR[name]
                return ('bool',) if r == 'bool' else ('float', r) if r in ('f32', 'f64') else ('int', r)
            if name in VECTORS:
                return ('vec', name)
            if name == 'void':
                return ('void',)
            if name in self.fnptrs:
                return ('fnptr', name)
            if name in self.structs:
                return ('struct', name)
            if name in self.typedefs:
                return self.typedefs[name]
            raise Unsupported(f'type name {name}')
        if isinstance(node, c_ast.PtrDecl):
            inner = node.type
            const = isinstance(inner, c_ast.TypeDecl) and 'const' in inner.quals
            return ('ptr', self.ctype(inner), const)
        if isinstance(node, c_ast.ArrayDecl):
            size = self.expr(node.dim).code if node.dim is not None else None
            return ('arr', self.ctype(node.type), f'({size}) as usize' if size and not size.isdigit() else size)
        if isinstance(node, c_ast.Struct):
            return ('struct', node.name)
        if isinstance(node, c_ast.FuncDecl):
            return self.functype(node, None)
        raise Unsupported(f'type node {type(node).__name__}')

    def functype(self, decl, name):
        params = []
        if decl.args:
            for p in decl.args.params:
                if isinstance(p, c_ast.Typename) and isinstance(p.type, c_ast.TypeDecl) and \
                        isinstance(p.type.type, c_ast.IdentifierType) and p.type.type.names == ['void']:
                    continue
                t = self.ctype(p.type)
                if t[0] == 'arr':  # array parameters decay
                    t = ('ptr', t[1], False)
                params.append((p.name, t))
        return ('fn', self.ctype(decl.type), params, name)

    # ---------------------------------------------------------------- scopes
    def lookup(self, name):
        for scope in reversed(self.scopes):
            if name in scope:
                return scope[name]
        if name in self.globals:
            return self.globals[name]
        if name in self.funcs:
            return self.funcs[name]
        if name in self.consts:
            return ('const', self.consts[name])
        if name in INTRIN:
            return ('intrin', name)
        raise Unsupported(f'unknown identifier {name}')

    # ---------------------------------------------------------------- closure helpers
    def _reg_op(self, key, fn_type, shim_closure, desc=None):
        if key in self.closure_op_map:
            return self.closure_op_map[key]
        if len(self.closure_ops) >= 32:
            raise _ClosureBail('too many closures')
        op_name = f'_op{len(self.closure_ops)}'
        self.closure_op_map[key] = op_name
        self.closure_ops.append((op_name, fn_type, shim_closure, desc))
        return op_name

    def _reg_null_check(self, base_id):
        if base_id not in self.closure_bases:
            raise _ClosureBail(f'null check on unknown base {base_id}')
        if base_id in self.closure_null_checks:
            return self.closure_null_checks[base_id]
        nm = f'_null_{len(self.closure_null_checks)}'
        self.closure_null_checks[base_id] = nm
        return nm

    def _poff_ptr_expr(self, base_id, off_var, is_bytes, target_ptr_t=None, infer_ok=False):
        shim_expr, orig_elem, orig_const = self.closure_bases[base_id]
        assert orig_elem[0] != 'arr', f'array pointee {base_id} ({orig_elem}) must be cast to flat element pointer'
        if is_bytes:
            if elem_size(orig_elem) == 1:
                base_at = f'{shim_expr}.offset({off_var})'
            else:
                base_at = f'{shim_expr}.byte_offset({off_var})'
        else:
            base_at = f'{shim_expr}.offset({off_var})'
        if target_ptr_t is None:
            return base_at
        if target_ptr_t == ('ptr', orig_elem, orig_const):
            return base_at
        if infer_ok and target_ptr_t[0] == 'ptr':
            return f'{base_at} as {"*const _" if target_ptr_t[2] else "*mut _"}'
        return f'{base_at} as {rust_type(target_ptr_t)}'

    def _poff2_ptr_expr(self, b0, b1, sel_var, off_var, is_bytes, target_ptr_t=None, infer_ok=False):
        e0, elem0, c0 = self.closure_bases[b0]
        e1, elem1, c1 = self.closure_bases[b1]
        if elem0 == elem1:
            skey = (b0, b1, is_bytes, '')
            base_c = c0 or c1
            if skey not in self.closure_sel_helpers:
                sname = f'_s{len(self.closure_sel_helpers)}'
                self.closure_sel_helpers[skey] = sname
                pe0 = f'{e0} as *const {rust_type(elem0)}' if (base_c and not c0) else e0
                pe1 = f'{e1} as *const {rust_type(elem1)}' if (base_c and not c1) else e1
                meth = 'byte_offset' if (is_bytes and elem_size(elem0) != 1) else 'offset'
                self.closure_shim_setup.append(
                    f'let {sname} = |(s, o): (bool, isize)| unsafe {{ (if s {{ {pe1} }} else {{ {pe0} }}).{meth}(o) }};'
                )
            sname = self.closure_sel_helpers[skey]
            if sel_var == 's' and off_var == 'o':
                call = f'{sname}((s, o))'
            elif sel_var.endswith('.0') and off_var.endswith('.1') and sel_var[:-2] == off_var[:-2]:
                call = f'{sname}({sel_var[:-2]})'
            else:
                call = f'{sname}(({sel_var}, {off_var}))'
            if target_ptr_t is None or target_ptr_t == ('ptr', elem0, base_c):
                return call
            if infer_ok and target_ptr_t[0] == 'ptr':
                return f'{call} as {"*const _" if target_ptr_t[2] else "*mut _"}'
            return f'{call} as {rust_type(target_ptr_t)}'
        p0 = self._poff_ptr_expr(b0, 'o', is_bytes, target_ptr_t, infer_ok=False)
        p1 = self._poff_ptr_expr(b1, 'o', is_bytes, target_ptr_t, infer_ok=False)
        rt = rust_type(target_ptr_t) if target_ptr_t is not None else ''
        skey = (b0, b1, is_bytes, rt)
        if skey not in self.closure_sel_helpers:
            sname = f'_s{len(self.closure_sel_helpers)}'
            self.closure_sel_helpers[skey] = sname
            self.closure_shim_setup.append(
                f'let {sname} = |(s, o): (bool, isize)| unsafe {{ if s {{ {p1} }} else {{ {p0} }} }};'
            )
        sname = self.closure_sel_helpers[skey]
        if sel_var == 's' and off_var == 'o':
            return f'{sname}((s, o))'
        if sel_var.endswith('.0') and off_var.endswith('.1') and sel_var[:-2] == off_var[:-2]:
            return f'{sname}({sel_var[:-2]})'
        return f'{sname}(({sel_var}, {off_var}))'

    def _poffn_ptr_expr(self, bases, tag_var, off_var, is_bytes, target_ptr_t=None, infer_ok=False, sa_si_var=None):
        """Build a pointer expression selecting among `bases` (strings in `closure_bases`, or
        `('sptr_arr', bid, fname)` entries) by `u8` tag `tag_var` and offset `off_var`."""
        rt = rust_type(target_ptr_t) if target_ptr_t is not None else ''
        if sa_si_var is None and all(isinstance(b, str) for b in bases):
            elems = [self.closure_bases[b][1] for b in bases]
            if len(set(elems)) == 1:
                skey = ('poffn', bases, is_bytes, '')
                base_c = any(self.closure_bases[b][2] for b in bases)
                if skey not in self.closure_sel_helpers:
                    sname = f'_s{len(self.closure_sel_helpers)}'
                    self.closure_sel_helpers[skey] = sname
                    arr_ps = [
                        (f'{e} as *const {rust_type(el)}' if (base_c and not c) else e)
                        for e, el, c in (self.closure_bases[b] for b in bases)
                    ]
                    meth = 'byte_offset' if (is_bytes and elem_size(elems[0]) != 1) else 'offset'
                    self.closure_shim_setup.append(
                        f'let {sname} = |(t, o): (u8, isize)| unsafe {{ [{", ".join(arr_ps)}][t as usize].{meth}(o) }};'
                    )
                sname = self.closure_sel_helpers[skey]
                if tag_var.endswith('.0') and off_var.endswith('.1') and tag_var[:-2] == off_var[:-2]:
                    call = f'{sname}({tag_var[:-2]})'
                else:
                    call = f'{sname}(({tag_var}, {off_var}))'
                if target_ptr_t is None or target_ptr_t == ('ptr', elems[0], base_c):
                    return call
                return f'{call} as {"*const _" if target_ptr_t[2] else "*mut _"}' if infer_ok else f'{call} as {rt}'
        if sa_si_var is not None:
            skey = ('poffn_sa', bases, is_bytes, rt)
            if skey not in self.closure_sel_helpers:
                sname = f'_s{len(self.closure_sel_helpers)}'
                self.closure_sel_helpers[skey] = sname
                arms = []
                last = len(bases) - 1
                for idx, b in enumerate(bases):
                    pat = '_' if idx == last else f'{idx}'
                    if isinstance(b, tuple) and b[0] == 'sptr_arr':
                        _, bid, fname = b
                        base_e = self._poff_ptr_expr(bid, '0', is_bytes)
                        pe = f'(*{base_e}).{fname}[si].offset(o)'
                        if target_ptr_t is not None:
                            pe = f'{pe} as {rt}'
                    else:
                        pe = self._poff_ptr_expr(b, 'o', is_bytes, target_ptr_t, infer_ok=False)
                    arms.append(f'{pat} => {pe}')
                self.closure_shim_setup.append(
                    f'let {sname} = |(t, o): (u8, isize), si: usize| unsafe {{ match t {{ {", ".join(arms)} }} }};'
                )
            sname = self.closure_sel_helpers[skey]
            if tag_var.endswith('.0') and off_var.endswith('.1') and tag_var[:-2] == off_var[:-2]:
                return f'{sname}({tag_var[:-2]}, {sa_si_var})'
            return f'{sname}(({tag_var}, {off_var}), {sa_si_var})'
        arms = []
        last = len(bases) - 1
        for idx, b in enumerate(bases):
            pat = '_' if idx == last else f'{idx}'
            pe = self._poff_ptr_expr(b, off_var, is_bytes, target_ptr_t, infer_ok=False)
            arms.append(f'{pat} => {pe}')
        return f'match {tag_var} {{ {", ".join(arms)} }}'

    def _cast_poff(self, e, target):
        """Cast a `('poff', ...)`, `('poff2', ...)` or `('poffn', ...)` to pointer type `('ptr', T2, c2)`."""
        if e.typ[0] == 'poffn':
            _, bases, t1, c1, is_bytes, sa_var = e.typ
            _, t2, c2 = target
            if t2[0] == 'void':
                return E(e.code, ('poffn', bases, t1, c2, is_bytes, sa_var), 'atom' if e.prec == PREC['atom'] else 'low', e.const)
            s1, s2 = elem_size(t1), elem_size(t2)
            if t1 == t2 or (s1 is not None and s1 == s2):
                return E(e.code, ('poffn', bases, t2, c2, is_bytes, sa_var), 'atom' if e.prec == PREC['atom'] else 'low', e.const)
            if s1 is None or s2 is None:
                raise _ClosureBail(f'cannot cast poffn {t1} -> {t2}')
            if is_bytes or s1 == 1:
                return E(e.code, ('poffn', bases, t2, c2, True, sa_var), 'atom' if e.prec == PREC['atom'] else 'low', e.const)
            return E(f'{{ let _p = {e.code}; (_p.0, _p.1 * {s1}_isize) }}', ('poffn', bases, t2, c2, True, sa_var), 'atom')
        if e.typ[0] == 'poff2':
            _, b0, b1, t1, c1, is_bytes = e.typ
            _, t2, c2 = target
            if t2[0] == 'void':
                return E(e.code, ('poff2', b0, b1, t1, c2, is_bytes), 'atom' if e.prec == PREC['atom'] else 'low', e.const)
            s1, s2 = elem_size(t1), elem_size(t2)
            if t1 == t2 or (s1 is not None and s1 == s2):
                return E(e.code, ('poff2', b0, b1, t2, c2, is_bytes), 'atom' if e.prec == PREC['atom'] else 'low', e.const)
            if s1 is None or s2 is None:
                raise _ClosureBail(f'cannot cast poff2 {t1} -> {t2}')
            if is_bytes or s1 == 1:
                return E(e.code, ('poff2', b0, b1, t2, c2, True), 'atom' if e.prec == PREC['atom'] else 'low', e.const)
            return E(f'{{ let _p = {e.code}; (_p.0, _p.1 * {s1}_isize) }}', ('poff2', b0, b1, t2, c2, True), 'atom')
        _, base_id, t1, c1, is_bytes = e.typ
        _, t2, c2 = target
        if t2[0] == 'void':
            return E(e.code, ('poff', base_id, t1, c2, is_bytes), 'atom' if e.prec == PREC['atom'] else 'low', e.const)
        s1, s2 = elem_size(t1), elem_size(t2)
        if t1 == t2 or (s1 is not None and s1 == s2):
            return E(e.code, ('poff', base_id, t2, c2, is_bytes), 'atom' if e.prec == PREC['atom'] else 'low', e.const)
        if s1 is None or s2 is None:
            raise _ClosureBail(f'cannot cast poff {t1} -> {t2}')
        if is_bytes or s1 == 1:
            code = e.code
            prec = 'atom' if e.prec == PREC['atom'] else 'low'
        elif e.code == '0_isize':
            code = '0_isize'
            prec = 'atom'
        else:
            code = f'{e.at("*")} * {s1}_isize'
            prec = '*'
        return E(code, ('poff', base_id, t2, c2, True), prec, e.const)

    def _poff_to_bytes(self, e):
        _, base_id, t1, c1, is_bytes = e.typ
        if is_bytes:
            return e.code
        s1 = elem_size(t1)
        if s1 is None:
            raise _ClosureBail(f'unknown elem size for {t1}')
        if s1 == 1 or e.code == '0_isize':
            return e.code
        return f'({e.at("*")} * {s1}_isize)'

    def _try_safe_vec_deref(self, cast_node):
        """Convert `*(__m128i *)arr` / `*(__m256i *)arr` on an integer array into safe `_mm*_setr_*`."""
        target = self.ctype(cast_node.to_type.type)
        if target[0] != 'ptr' or target[1] not in (('vec', '__m128i'), ('vec', '__m256i')):
            return None
        is_256 = target[1][1] == '__m256i'
        nbytes = 32 if is_256 else 16
        inner = cast_node.expr
        while isinstance(inner, c_ast.Cast):
            inner = inner.expr
        off_expr = None
        if isinstance(inner, c_ast.BinaryOp) and inner.op == '+':
            base_node, off_expr = inner.left, inner.right
        elif isinstance(inner, c_ast.UnaryOp) and inner.op == '&' and isinstance(inner.expr, c_ast.ArrayRef):
            base_node, off_expr = inner.expr.name, inner.expr.subscript
        else:
            base_node = inner
        saved_u = self.used_unsafe
        self.used_unsafe = False
        try:
            base = self.expr(base_node)
        except Exception:
            self.used_unsafe = saved_u
            return None
        elem_info = {
            ('int', 'u8'): (1, 'epi8', ' as i8'),
            ('int', 'i8'): (1, 'epi8', ''),
            ('int', 'u16'): (2, 'epi16', ' as i16'),
            ('int', 'i16'): (2, 'epi16', ''),
            ('int', 'u32'): (4, 'epi32', ' as i32'),
            ('int', 'i32'): (4, 'epi32', ''),
        }
        if self.used_unsafe or base.typ[0] not in ('arr', 'slice') or base.typ[1] not in elem_info:
            self.used_unsafe = saved_u
            return None
        ebytes, suffix, cast_s = elem_info[base.typ[1]]
        count = nbytes // ebytes
        len_s = base.typ[2] if base.typ[0] == 'arr' else base.typ[3]
        arr_len = int(len_s) if len_s is not None and len_s.isdigit() else None
        base_off = 0
        if off_expr is not None:
            off = self.as_int(self.expr(off_expr))
            if self.used_unsafe or not (off.typ[0] == 'lit' and off.code.isdigit()):
                self.used_unsafe = saved_u
                return None
            base_off = int(off.code)
        if arr_len is None or base_off + count > arr_len:
            self.used_unsafe = saved_u
            return None
        self.used_unsafe = saved_u
        fn = f'_mm256_setr_{suffix}' if is_256 else f'_mm_setr_{suffix}'
        elems = ', '.join(f'_a[{base_off + k}]{cast_s}' for k in range(count))
        code = f'{{ let _a = &{base.at("postfix")}; {fn}({elems}) }}'
        return E(code, target[1], 'atom')

    def _try_poff_arg(self, arg):
        """Evaluate `arg` and return it if it is a `poff` or `poff2`; otherwise restore
        closure state and return None without propagating `_ClosureBail`."""
        saved_ops = list(self.closure_ops)
        saved_op_map = dict(self.closure_op_map)
        saved_bases = dict(self.closure_bases)
        saved_setup = list(self.closure_shim_setup)
        saved_derived = dict(self.closure_derived_map)
        saved_escaped = set(self.closure_escaped_arrs)
        try:
            p = self.expr(arg)
            if p.typ[0] in ('arr', 'slice'):
                p = self.decay(p)
            if p.typ[0] in ('poff', 'poff2'):
                return p
        except _ClosureBail:
            pass
        self.closure_ops = saved_ops
        self.closure_op_map = saved_op_map
        self.closure_bases = saved_bases
        self.closure_shim_setup = saved_setup
        self.closure_derived_map = saved_derived
        self.closure_escaped_arrs = saved_escaped
        return None

    def _try_expr_no_bail(self, arg):
        """Evaluate `arg` and restore closure state on `_ClosureBail`."""
        saved_ops = list(self.closure_ops)
        saved_op_map = dict(self.closure_op_map)
        saved_bases = dict(self.closure_bases)
        saved_setup = list(self.closure_shim_setup)
        saved_derived = dict(self.closure_derived_map)
        saved_escaped = set(self.closure_escaped_arrs)
        try:
            return self.expr(arg)
        except Exception:
            self.closure_ops = saved_ops
            self.closure_op_map = saved_op_map
            self.closure_bases = saved_bases
            self.closure_shim_setup = saved_setup
            self.closure_derived_map = saved_derived
            self.closure_escaped_arrs = saved_escaped
            return None

    def _closure_read(self, p, unaligned=False):
        if p.typ[0] == 'poffn':
            _, bases, elem_t, _, is_bytes, sa_var = p.typ
            rt = rust_type(elem_t)
            key = ('readn', bases, rt, is_bytes, unaligned)
            if sa_var is not None:
                ptr_e = self._poffn_ptr_expr(bases, 's', 'o', is_bytes, ('ptr', elem_t, True), sa_si_var='si')
                clos = f'|(s, o), si| unsafe {{ core::ptr::read_unaligned({ptr_e}) }}' if unaligned else f'|(s, o), si| unsafe {{ *({ptr_e}) }}'
                op = self._reg_op(key, f'impl Fn((u8, isize), usize) -> {rt}', clos)
                return E(f'{op}({p.code}, {sa_var})', elem_t, 'postfix')
            ptr_e = self._poffn_ptr_expr(bases, 's', 'o', is_bytes, ('ptr', elem_t, True))
            clos = f'|(s, o)| unsafe {{ core::ptr::read_unaligned({ptr_e}) }}' if unaligned else f'|(s, o)| unsafe {{ *({ptr_e}) }}'
            op = self._reg_op(key, f'impl Fn((u8, isize)) -> {rt}', clos)
            return E(f'{op}({p.code})', elem_t, 'postfix')
        if p.typ[0] == 'poff2':
            _, b0, b1, elem_t, _, is_bytes = p.typ
            rt = rust_type(elem_t)
            key = ('read2', b0, b1, rt, is_bytes, unaligned)
            e0, el0, c0 = self.closure_bases[b0]
            e1, el1, c1 = self.closure_bases[b1]
            if not unaligned and not is_bytes and el0 == elem_t and el1 == elem_t:
                ptr_e = self._poff2_ptr_expr(b0, b1, 's', 'o', is_bytes, ('ptr', elem_t, True))
                clos = f'|(s, o)| unsafe {{ *({ptr_e}) }}'
            else:
                ptr_e = self._poff2_ptr_expr(b0, b1, 's', 'o', is_bytes, ('ptr', elem_t, True))
                if unaligned:
                    clos = f'|(s, o)| unsafe {{ core::ptr::read_unaligned({ptr_e}) }}'
                else:
                    clos = f'|(s, o)| unsafe {{ *({ptr_e}) }}'
            op = self._reg_op(key, f'impl Fn((bool, isize)) -> {rt}', clos,
                              desc=('read2', b0, b1, elem_t, is_bytes, unaligned))
            return E(f'{op}({p.code})', elem_t, 'postfix')
        _, base_id, elem_t, _, is_bytes = p.typ
        rt = rust_type(elem_t)
        key = ('read', base_id, rt, is_bytes, unaligned)
        if unaligned:
            ptr_e = self._poff_ptr_expr(base_id, 'o', is_bytes, ('ptr', elem_t, True), infer_ok=True)
            clos = f'|o| unsafe {{ core::ptr::read_unaligned({ptr_e}) }}'
        else:
            ptr_e = self._poff_ptr_expr(base_id, 'o', is_bytes, ('ptr', elem_t, True), infer_ok=False)
            clos = f'|o| unsafe {{ *({ptr_e}) }}' if ' as ' in ptr_e else f'|o| unsafe {{ *{ptr_e} }}'
        op = self._reg_op(key, f'impl Fn(isize) -> {rt}', clos,
                          desc=('read', base_id, elem_t, is_bytes, unaligned))
        return E(f'{op}({p.code})', elem_t, 'postfix')

    def _closure_write(self, p, rhs_code, op_str='=', unaligned=False):
        if p.typ[0] == 'dptr':
            _, bid, elem_t, _, isb, di_var = p.typ
            rt = rust_type(elem_t)
            base_e = self._poff_ptr_expr(bid, 'di', False)
            orig_inner = self.closure_bases[bid][1][1]
            use_b = isb and elem_size(orig_inner) != 1
            meth = 'byte_offset' if use_b else 'offset'
            pe = f'(*{base_e}).{meth}(o)'
            key = ('dptr_write', op_str, bid, rt, isb, unaligned)
            se_d, el_d, sc_d = self.closure_bases[bid]
            pa_d = se_d if sc_d else f'{se_d}.cast_const()'
            if op_str == '=' and not use_b and el_d[0] == 'ptr' and not el_d[2]:
                if unaligned:
                    clos = f'_dwru({pa_d})'
                elif elem_t == el_d[1]:
                    clos = f'_dwr({pa_d})'
                else:
                    clos = f'|di, o, v| unsafe {{ *({pe} as *mut {rt}) = v }}'
            elif unaligned and op_str == '=':
                clos = f'|di, o, v| unsafe {{ core::ptr::write_unaligned({pe} as *mut _, v) }}'
            else:
                clos = f'|di, o, v| unsafe {{ *({pe}) {op_str} v }}'
            op = self._reg_op(key, f'impl Fn(isize, isize, {rt})', clos,
                              desc=('dptr_write', op_str, bid, elem_t, isb, unaligned))
            return f'{op}({di_var}, {p.code}, {rhs_code})'
        if p.typ[0] == 'poff2':
            _, b0, b1, elem_t, _, is_bytes = p.typ
            rt = rust_type(elem_t)
            key = ('write2', op_str, b0, b1, rt, is_bytes, unaligned)
            e0, el0, c0 = self.closure_bases[b0]
            e1, el1, c1 = self.closure_bases[b1]
            if op_str == '=' and not is_bytes and not c0 and not c1:
                if not unaligned and el0 == elem_t and el1 == elem_t:
                    clos = f'_w_sel([{e0}, {e1}])'
                elif unaligned and el0 == el1:
                    clos = f'_wru_sel([{e0}, {e1}])'
                else:
                    ptr_e = self._poff2_ptr_expr(b0, b1, 's', 'o', is_bytes, ('ptr', elem_t, False))
                    clos = f'|(s, o), v| unsafe {{ core::ptr::write_unaligned({ptr_e}, v) }}' if unaligned else f'|(s, o), v| unsafe {{ *({ptr_e}) {op_str} v }}'
            else:
                ptr_e = self._poff2_ptr_expr(b0, b1, 's', 'o', is_bytes, ('ptr', elem_t, False))
                if unaligned and op_str == '=':
                    clos = f'|(s, o), v| unsafe {{ core::ptr::write_unaligned({ptr_e}, v) }}'
                else:
                    clos = f'|(s, o), v| unsafe {{ *({ptr_e}) {op_str} v }}'
            op = self._reg_op(key, f'impl Fn((bool, isize), {rt})', clos,
                              desc=('write2', op_str, b0, b1, elem_t, is_bytes, unaligned))
            return f'{op}({p.code}, {rhs_code})'
        _, base_id, elem_t, _, is_bytes = p.typ
        rt = rust_type(elem_t)
        key = ('write', op_str, base_id, rt, is_bytes, unaligned)
        if unaligned and op_str == '=':
            ptr_e = self._poff_ptr_expr(base_id, 'o', is_bytes, ('ptr', elem_t, False), infer_ok=True)
            clos = f'|o, v| unsafe {{ core::ptr::write_unaligned({ptr_e}, v) }}'
        else:
            ptr_e = self._poff_ptr_expr(base_id, 'o', is_bytes, ('ptr', elem_t, False), infer_ok=False)
            deref = f'*({ptr_e})' if ' as ' in ptr_e else f'*{ptr_e}'
            clos = f'|o, v| unsafe {{ {deref} {op_str} v }}'
        op = self._reg_op(key, f'impl Fn(isize, {rt})', clos,
                          desc=('write', op_str, base_id, elem_t, is_bytes, unaligned))
        return f'{op}({p.code}, {rhs_code})'

    def _closure_field_read(self, base, field_name, ftype):
        _, base_id, _, _, is_bytes = base.typ
        rt = rust_type(ftype)
        ptr_e = self._poff_ptr_expr(base_id, 'o', is_bytes)
        key = ('fread', base_id, field_name, is_bytes)
        clos = f'|o| unsafe {{ (*{ptr_e}).{field_name} }}'
        op = self._reg_op(key, f'impl Fn(isize) -> {rt}', clos)
        return E(f'{op}({base.code})', ftype, 'postfix')

    def _closure_field_write(self, base, field_name, ftype, rhs_code, op_str='='):
        _, base_id, _, _, is_bytes = base.typ
        rt = rust_type(ftype)
        ptr_e = self._poff_ptr_expr(base_id, 'o', is_bytes)
        key = ('fwrite', op_str, base_id, field_name, is_bytes)
        clos = f'|o, v| unsafe {{ (*{ptr_e}).{field_name} {op_str} v }}'
        op = self._reg_op(key, f'impl Fn(isize, {rt})', clos)
        return f'{op}({base.code}, {rhs_code})'

    def _closure_call_unsafe(self, callee_name, sig, args, fnptr_e=None, is_ref_twin=False, ref_specs=None):
        """Wrap an unsafe function or fnptr call in a deduplicated closure."""
        _, ret, params, _ = sig
        if len(params) != len(args):
            raise _ClosureBail(f'{callee_name}: arg count mismatch')
        key_parts = [callee_name, fnptr_e is not None]
        fn_arg_types = []
        clos_params = []
        clos_call_args = []
        body_call_args = []
        used_mut_locals = set()
        used_ro_locals = set()

        if fnptr_e is not None:
            ft = rust_type(fnptr_e.typ)
            fn_arg_types.append(ft)
            clos_params.append('f')
            body_call_args.append(fnptr_e.code)
            callee_expr = 'f.unwrap()'
            # Fast-path compact `_tx2_sel` / `_tx3_sel` when calling a transform fnptr on two `poff2` args
            # sharing the same `(b0, b1)` mutable bases, avoiding emitting a `_s0` selector closure.
            if ret[0] == 'void' and len(args) in (2, 3) and params[0][1][0] == 'ptr' and params[1][1][0] == 'ptr':
                a0_e = self._try_expr_no_bail(args[0])
                a1_e = self._try_expr_no_bail(args[1])
                if (a0_e is not None and a1_e is not None
                        and a0_e.typ[0] == 'poff2' and a1_e.typ[0] == 'poff2'
                        and a0_e.typ[1] == a1_e.typ[1] and a0_e.typ[2] == a1_e.typ[2]
                        and not a0_e.typ[5] and not a1_e.typ[5]):
                    b0, b1 = a0_e.typ[1], a0_e.typ[2]
                    e0, el0, c0 = self.closure_bases[b0]
                    e1, el1, c1 = self.closure_bases[b1]
                    pt0, pt1 = params[0][1], params[1][1]
                    if (not c0 and not c1 and el0 == el1 and pt0[2] and not pt1[2]
                            and pt0[1] == el0 and pt1[1] == el0):
                        if len(args) == 2:
                            pass
                        elif params[2][1][0] not in ('ptr', 'ref', 'slice'):
                            pt2 = params[2][1]
                            a2_e = self.cast(self.as_int(self.expr(args[2])) if is_int(pt2) else self.expr(args[2]), pt2)
                            key = ('tx3_sel', b0, b1, ft, rust_type(pt2))
                            op = self._reg_op(key, f'impl Fn({ft}, (bool, isize), (bool, isize), {rust_type(pt2)})',
                                              f'_tx3_sel([{e0}, {e1}])')
                            return E(f'{op}({fnptr_e.code}, {a0_e.code}, {a1_e.code}, {a2_e.code})', ret, 'postfix')
        else:
            callee_expr = callee_name
            # Fast-path compact `_c_sel2p` for 3-arg helpers like `pack_reg(p0, p1, p2)` where
            # `p0`/`p1` are `poff2` sharing `(b0, b1)` mutable bases and `p2` is `poff`.
            if (len(args) == 3 and params[0][1][0] == 'ptr' and params[1][1][0] == 'ptr' and params[2][1][0] == 'ptr'
                    and params[0][1][2] and params[1][1][2] and not params[2][1][2]
                    and callee_name not in self.exports
                    and callee_name not in self.cfg.get('extern_c', [])
                    and not re.match(self.cfg.get('extern_c_regex', '$^'), callee_name)
                    and not callee_name.endswith('_c')):
                a0_e = self._try_expr_no_bail(args[0])
                a1_e = self._try_expr_no_bail(args[1])
                a2_e = self._try_expr_no_bail(args[2])
                if (a0_e is not None and a1_e is not None and a2_e is not None
                        and a0_e.typ[0] == 'poff2' and a1_e.typ[0] == 'poff2' and a2_e.typ[0] == 'poff'
                        and a0_e.typ[1] == a1_e.typ[1] and a0_e.typ[2] == a1_e.typ[2]
                        and not a0_e.typ[5] and not a1_e.typ[5] and not a2_e.typ[4]):
                    b0, b1, b2 = a0_e.typ[1], a0_e.typ[2], a2_e.typ[1]
                    e0, el0, c0 = self.closure_bases[b0]
                    e1, el1, c1 = self.closure_bases[b1]
                    e2, el2, c2 = self.closure_bases[b2]
                    if not c0 and not c1 and not c2 and el0 == el1:
                        ret_s_sp = '' if ret[0] == 'void' else f' -> {rust_type(ret)}'
                        op_sp = self._reg_op(('c_sel2p', callee_name, b0, b1, b2),
                                             f'impl Fn((bool, isize), (bool, isize), isize){ret_s_sp}',
                                             f'_c_sel2p([{e0}, {e1}], {e2}, {callee_name})')
                        return E(f'{op_sp}({a0_e.code}, {a1_e.code}, {a2_e.code})', ret, 'postfix')
            if (len(args) == 3 and params[0][1][0] == 'ptr' and params[1][1][0] == 'ptr' and params[2][1][0] not in ('ptr', 'ref', 'slice')
                    and not params[0][1][2] and not params[1][1][2]
                    and callee_name not in self.exports
                    and callee_name not in self.cfg.get('extern_c', [])
                    and not re.match(self.cfg.get('extern_c_regex', '$^'), callee_name)
                    and not callee_name.endswith('_c')):
                a0_e = self._try_expr_no_bail(args[0])
                a1_e = self._try_expr_no_bail(args[1])
                if (a0_e is not None and a1_e is not None
                        and a0_e.typ[0] == 'poff' and not a0_e.typ[4]
                        and a1_e.typ[0] == 'poff2' and not a1_e.typ[5]):
                    b0, pb0, pb1 = a0_e.typ[1], a1_e.typ[1], a1_e.typ[2]
                    e0, _, c0 = self.closure_bases[b0]
                    pe0, el0, pc0 = self.closure_bases[pb0]
                    pe1, el1, pc1 = self.closure_bases[pb1]
                    if not c0 and not pc0 and not pc1 and el0 == el1:
                        pt2 = params[2][1]
                        a2_e = self.cast(self.as_int(self.expr(args[2])) if is_int(pt2) else self.expr(args[2]), pt2)
                        ret_s_sp = '' if ret[0] == 'void' else f' -> {rust_type(ret)}'
                        op_sp = self._reg_op(('c_psel_a1', callee_name, b0, pb0, pb1, rust_type(pt2)),
                                             f'impl Fn(isize, (bool, isize), {rust_type(pt2)}){ret_s_sp}',
                                             f'_c_psel_a1({e0}, [{pe0}, {pe1}], {callee_name})')
                        return E(f'{op_sp}({a0_e.code}, {a1_e.code}, {a2_e.code})', ret, 'postfix')
            if (len(args) == 3 and params[0][1][0] == 'ptr' and not params[0][1][2]
                    and params[1][1][0] not in ('ptr', 'ref', 'slice') and params[2][1][0] not in ('ptr', 'ref', 'slice')
                    and callee_name not in self.exports
                    and callee_name not in self.cfg.get('extern_c', [])
                    and not re.match(self.cfg.get('extern_c_regex', '$^'), callee_name)
                    and not callee_name.endswith('_c')):
                a0_e = self._try_expr_no_bail(args[0])
                if a0_e is not None and a0_e.typ[0] == 'poff2' and not a0_e.typ[5]:
                    pb0, pb1 = a0_e.typ[1], a0_e.typ[2]
                    pe0, el0, pc0 = self.closure_bases[pb0]
                    pe1, el1, pc1 = self.closure_bases[pb1]
                    if not pc0 and not pc1 and el0 == el1:
                        pt1, pt2 = params[1][1], params[2][1]
                        a1_e = self.cast(self.as_int(self.expr(args[1])) if is_int(pt1) else self.expr(args[1]), pt1)
                        a2_e = self.cast(self.as_int(self.expr(args[2])) if is_int(pt2) else self.expr(args[2]), pt2)
                        ret_s_sp = '' if ret[0] == 'void' else f' -> {rust_type(ret)}'
                        op_sp = self._reg_op(('c_sel_a2', callee_name, pb0, pb1, rust_type(pt1), rust_type(pt2)),
                                             f'impl Fn((bool, isize), {rust_type(pt1)}, {rust_type(pt2)}){ret_s_sp}',
                                             f'_c_sel_a2([{pe0}, {pe1}], {callee_name})')
                        return E(f'{op_sp}({a0_e.code}, {a1_e.code}, {a2_e.code})', ret, 'postfix')

        can_capture_outer = (
            fnptr_e is None
            and bool(getattr(self, 'closure_outer_const_params', None))
            and callee_name not in getattr(self, 'local_rust_fns', ())
            and len(params) >= 8
        )
        for idx_i, (a, p) in enumerate(zip(args, params)):
            pt = p[1]
            # Capture unmodified outer ro_struct or scalar parameters directly inside extern fallback closures.
            if (can_capture_outer and isinstance(a, c_ast.ID)
                    and not any(a.name in sc for sc in self.scopes[1:])):
                if pt[0] == 'ptr' and a.name in getattr(self, 'closure_outer_ro_structs', ()):
                    rn_o = rename(a.name)
                    key_parts.append(('outer_s', rn_o, rust_type(pt)))
                    clos_call_args.append(rn_o if pt == ('ptr', self.closure_bases[rn_o][1], True) else f'{rn_o} as *const _')
                    continue
                if pt[0] in ('int', 'float', 'bool') and a.name in self.closure_outer_const_params:
                    ot = self.closure_outer_const_params[a.name]
                    rn_o = rename(a.name)
                    key_parts.append(('outer_v', rn_o, rust_type(pt)))
                    clos_call_args.append(rn_o if ot == pt else f'{rn_o} as {rust_type(pt)}')
                    continue
            # Check for `&local_var` or `local_arr` / `&local_arr[k]` passed to a pointer parameter
            if pt[0] == 'ptr':
                ua = a
                while isinstance(ua, c_ast.Cast):
                    ua = ua.expr
                # Literal 0 -> null pointer baked into closure
                if isinstance(ua, c_ast.Constant) and ua.value.rstrip('uUlL') == '0':
                    np = 'core::ptr::null()' if pt[2] else 'core::ptr::null_mut()'
                    key_parts.append(('null', pt[2]))
                    clos_call_args.append(np)
                    continue
                if isinstance(ua, c_ast.ID) and ua.name == 'NULL':
                    np = 'core::ptr::null()' if pt[2] else 'core::ptr::null_mut()'
                    key_parts.append(('null', pt[2]))
                    clos_call_args.append(np)
                    continue
                # `&local_var` (non-array local scalar/vec)
                if isinstance(ua, c_ast.UnaryOp) and ua.op == '&' and isinstance(ua.expr, c_ast.ID):
                    vname = ua.expr.name
                    vt = self.lookup(vname)
                    if vt[0] in ('int', 'float', 'bool', 'vec'):
                        if not pt[2]:
                            if vname in used_mut_locals or vname in used_ro_locals:
                                raise _ClosureBail('aliased &mut local in call')
                            used_mut_locals.add(vname)
                            if vname not in self.mutable_vars:
                                raise _ClosureBail('non-mut local passed as *mut')
                        else:
                            if vname in used_mut_locals:
                                raise _ClosureBail('aliased &local with &mut local')
                            used_ro_locals.add(vname)
                        ref_t = ('ref', vt, pt[2])
                        rname = f'a{idx_i}'
                        key_parts.append(('ref_local', rust_type(ref_t), rust_type(pt), pt[1] == vt, rust_type(vt)))
                        fn_arg_types.append(rust_type(ref_t))
                        clos_params.append(rname)
                        amp = '&' if pt[2] else '&mut '
                        body_call_args.append(f'{amp}{rename(vname)}')
                        if pt[1] == vt:
                            clos_call_args.append(f'{rname} as {"*const _" if pt[2] else "*mut _"}')
                        else:
                            clos_call_args.append(f'{rname} as *{"const" if pt[2] else "mut"} {rust_type(vt)} as {rust_type(pt)}')
                        continue
                # Local array `arr` or `&arr[k]` or `arr + k`
                arr_node, arr_off_node = None, None
                if isinstance(ua, c_ast.ID):
                    vt = self.lookup(ua.name)
                    if vt[0] == 'arr' and ua.name not in self.globals and ua.name not in self.closure_hoisted_arrs:
                        arr_node = ua
                elif isinstance(ua, c_ast.UnaryOp) and ua.op == '&' and isinstance(ua.expr, c_ast.ArrayRef) and isinstance(ua.expr.name, c_ast.ID):
                    vt = self.lookup(ua.expr.name.name)
                    if vt[0] == 'arr' and ua.expr.name.name not in self.globals and ua.expr.name.name not in self.closure_hoisted_arrs:
                        arr_node, arr_off_node = ua.expr.name, ua.expr.subscript
                elif isinstance(ua, c_ast.BinaryOp) and ua.op == '+' and isinstance(ua.left, c_ast.ID):
                    vt = self.lookup(ua.left.name)
                    if vt[0] == 'arr' and ua.left.name not in self.globals and ua.left.name not in self.closure_hoisted_arrs:
                        arr_node, arr_off_node = ua.left, ua.right
                if arr_node is not None:
                    aname = arr_node.name
                    if (not pt[2] and (aname in used_mut_locals or aname in used_ro_locals)) or (pt[2] and aname in used_mut_locals):
                        self.closure_escaped_arrs.add(aname)
                        raise _ClosureBail('aliased local array in call')
                    if not pt[2]:
                        used_mut_locals.add(aname)
                    else:
                        used_ro_locals.add(aname)
                    ae = self.expr(arr_node)
                    at = ae.typ
                    slice_t = ('slice', at[1], pt[2], None)
                    rname = f'a{idx_i}'
                    ptr_meth = 'as_ptr' if pt[2] else 'as_mut_ptr'
                    amp = '&' if pt[2] else '&mut '
                    if arr_off_node is not None:
                        oe = self.as_int(self.expr(arr_off_node))
                        ocode = oe.code if oe.typ == ('int', 'isize') else f'{oe.at("as")} as isize'
                    else:
                        ocode = '0_isize'
                    oname = f'o{idx_i}'
                    key_parts.append(('arr_off', rust_type(slice_t), rust_type(pt), ptr_meth, pt[1] == at[1]))
                    fn_arg_types.extend([rust_type(slice_t), 'isize'])
                    clos_params.extend([rname, oname])
                    body_call_args.extend([f'{amp}{ae.code}[..]', ocode])
                    p_expr = f'{rname}.{ptr_meth}().offset({oname})'
                    if pt[1] == at[1]:
                        clos_call_args.append(p_expr)
                    else:
                        clos_call_args.append(f'{p_expr} as {"*const _" if pt[2] else "*mut _"}')
                    continue
                # Otherwise evaluate expression: must be `poff` / `poff2` / `ptab` / `sptr` / `sptr_arr` / `ref`!
                ae = self.expr(a)
                if ae.typ[0] == 'ref' and (pt[2] or not ae.typ[2]):
                    rname = f'a{idx_i}'
                    key_parts.append(('ref_val', rust_type(ae.typ), rust_type(pt), pt[1] == ae.typ[1]))
                    fn_arg_types.append(rust_type(ae.typ))
                    clos_params.append(rname)
                    body_call_args.append(ae.code)
                    if pt[1] == ae.typ[1]:
                        clos_call_args.append(f'{rname} as {"*const _" if pt[2] else "*mut _"}')
                    else:
                        clos_call_args.append(f'{rname} as *{"const" if pt[2] else "mut"} {rust_type(ae.typ[1])} as {rust_type(pt)}')
                    continue
                if ae.typ[0] == 'arr':
                    ae = self.decay(ae)
                if ae.typ[0] == 'poffn':
                    _, bases, _, _, isb, sa_var = ae.typ
                    pn = f'p{idx_i}'
                    key_parts.append(('poffn', bases, isb, rust_type(pt)))
                    if sa_var is not None:
                        sn = f'si{idx_i}'
                        fn_arg_types.extend(['(u8, isize)', 'usize'])
                        clos_params.extend([pn, sn])
                        body_call_args.extend([ae.code, sa_var])
                        clos_call_args.append(self._poffn_ptr_expr(bases, f'{pn}.0', f'{pn}.1', isb, pt, sa_si_var=sn))
                    else:
                        fn_arg_types.append('(u8, isize)')
                        clos_params.append(pn)
                        body_call_args.append(ae.code)
                        clos_call_args.append(self._poffn_ptr_expr(bases, f'{pn}.0', f'{pn}.1', isb, pt))
                    continue
                if ae.typ[0] == 'poff2':
                    _, b0, b1, _, _, isb = ae.typ
                    pn = f'p{idx_i}'
                    key_parts.append(('poff2', b0, b1, isb, rust_type(pt)))
                    fn_arg_types.append('(bool, isize)')
                    clos_params.append(pn)
                    body_call_args.append(ae.code)
                    clos_call_args.append(self._poff2_ptr_expr(b0, b1, f'{pn}.0', f'{pn}.1', isb, pt, infer_ok=True))
                    continue
                if ae.typ[0] == 'ptab':
                    _, tab_expr, elem_t, is_c, ti_var = ae.typ
                    tn, on = f'ti{idx_i}', f'o{idx_i}'
                    key_parts.append(('ptab', tab_expr, rust_type(pt)))
                    fn_arg_types.extend(['usize', 'isize'])
                    clos_params.extend([tn, on])
                    body_call_args.extend([ti_var, ae.code])
                    pe = f'{tab_expr}[{tn}].offset({on})'
                    clos_call_args.append(pe if pt == ('ptr', elem_t, is_c) else f'{pe} as {"*const _" if pt[2] else "*mut _"}')
                    continue
                if ae.typ[0] == 'dptr':
                    _, bid, elem_t, is_c, isb, di_var = ae.typ
                    dn, on = f'di{idx_i}', f'o{idx_i}'
                    key_parts.append(('dptr', bid, isb, rust_type(pt)))
                    fn_arg_types.extend(['isize', 'isize'])
                    clos_params.extend([dn, on])
                    body_call_args.extend([di_var, ae.code])
                    base_e = self._poff_ptr_expr(bid, dn, False)
                    orig_inner = self.closure_bases[bid][1][1]
                    meth = 'byte_offset' if (isb and elem_size(orig_inner) != 1) else 'offset'
                    pe = f'(*{base_e}).{meth}({on})'
                    clos_call_args.append(pe if pt == ('ptr', elem_t, is_c) else f'{pe} as {"*const _" if pt[2] else "*mut _"}')
                    continue
                if ae.typ[0] == 'sptr_arr':
                    _, bid, fname, elem_t, is_c, isb, si_var = ae.typ
                    sn, on = f'si{idx_i}', f'o{idx_i}'
                    key_parts.append(('sptr_arr', bid, fname, isb, rust_type(pt)))
                    fn_arg_types.extend(['usize', 'isize'])
                    clos_params.extend([sn, on])
                    body_call_args.extend([si_var, ae.code])
                    base_e = self._poff_ptr_expr(bid, '0', isb)
                    pe = f'(*{base_e}).{fname}[{sn}].offset({on})'
                    clos_call_args.append(pe if pt == ('ptr', elem_t, is_c) else f'{pe} as {"*const _" if pt[2] else "*mut _"}')
                    continue
                if ae.typ[0] == 'sptr':
                    _, bid, fname, elem_t, is_c, isb = ae.typ
                    on = f'o{idx_i}'
                    key_parts.append(('sptr', bid, fname, isb, rust_type(pt)))
                    fn_arg_types.append('isize')
                    clos_params.append(on)
                    body_call_args.append(ae.code)
                    base_e = self._poff_ptr_expr(bid, '0', isb)
                    pe = f'(*{base_e}).{fname}.offset({on})'
                    clos_call_args.append(pe if pt == ('ptr', elem_t, is_c) else f'{pe} as {"*const _" if pt[2] else "*mut _"}')
                    continue
                if ae.typ[0] != 'poff':
                    raise _ClosureBail(f'non-poff ptr arg {ae.typ} in call to {callee_name}')
                _, base_id, _, _, is_bytes = ae.typ
                if ae.const and ae.code == '0_isize' and len(params) >= 4 and callee_name not in ('transpose_16x8', 'transpose_16x8_to_8x16'):
                    shim_expr, orig_elem, orig_const = self.closure_bases[base_id]
                    pe = shim_expr if pt == ('ptr', orig_elem, orig_const) else f'{shim_expr} as {"*const _" if pt[2] else "*mut _"}'
                    key_parts.append(('poff0', base_id, rust_type(pt)))
                    clos_call_args.append(pe)
                else:
                    oname = f'o{idx_i}'
                    key_parts.append(('poff', base_id, is_bytes, rust_type(pt)))
                    fn_arg_types.append('isize')
                    clos_params.append(oname)
                    body_call_args.append(ae.code)
                    clos_call_args.append(self._poff_ptr_expr(base_id, oname, is_bytes, pt, infer_ok=True))
                continue
            # Non-pointer parameter
            if pt[0] == 'ref':
                # From `_ref` promoted twin (`&mut __m128i`)
                ae = self.expr(a)
                if ae.typ[0] != 'ref':
                    raise _ClosureBail('expected ref arg')
                rname = f'a{idx_i}'
                key_parts.append(('val', rust_type(pt)))
                fn_arg_types.append(rust_type(pt))
                clos_params.append(rname)
                body_call_args.append(ae.code)
                clos_call_args.append(rname)
                continue
            ae = self.cast(self.as_int(self.expr(a)) if is_int(pt) else self.expr(a), pt)
            if ae.typ[0] in ('ptr', 'poff'):
                raise _ClosureBail('ptr passed as non-ptr')
            vname = f'a{idx_i}'
            key_parts.append(('val', rust_type(pt)))
            fn_arg_types.append(rust_type(pt))
            clos_params.append(vname)
            body_call_args.append(ae.code)
            clos_call_args.append(vname)

        ret_s = '' if ret[0] == 'void' else f' -> {rust_type(ret)}'
        fn_type = f'impl Fn({", ".join(fn_arg_types)}){ret_s}'
        clos = f'|{", ".join(clos_params)}| unsafe {{ {callee_expr}({", ".join(clos_call_args)}) }}'
        # Record descriptor for `body_twins` forwarding when all args are simple poff/val/null/arr_off/ref_local (optionally fnptr).
        c_desc = None
        if all(kp[0] in ('poff', 'poff0', 'val', 'null', 'arr_off', 'ref_local', 'ref_val') for kp in key_parts[2:]):
            fnptr_ty = rust_type(fnptr_e.typ) if fnptr_e is not None else None
            c_desc = ('call_simple', callee_name, ret, list(key_parts[2:]), [p[1] for p in params], fnptr_ty)
        op = self._reg_op(('call', tuple(key_parts)), fn_type, clos, desc=c_desc)
        return E(f'{op}({", ".join(body_call_args)})', ret, 'postfix')

    # ---------------------------------------------------------------- casts
    def cast(self, e, target):
        """Convert e to type target the way C's implicit conversion does."""
        t = e.typ
        if target[0] == 'bool':
            return self.boolean(e)
        if target[0] == 'float':
            if t == target or t[0] == 'flit':
                return e
            if t[0] in ('int', 'lit', 'float'):
                return E(f'{e.at("as")} as {target[1]}', target, 'as', e.const)
            raise Unsupported(f'convert {t} to {target}')
        if target[0] == 'int' and t[0] in ('float', 'flit'):
            # C truncates toward zero; the values the kernels convert are in range.
            return E(f'{e.at("as")} as {target[1]}', target, 'as', e.const)
        if target[0] == 'int':
            if t[0] == 'lit':
                if target[1] == 'i32':
                    return e
                if e.code.lstrip('-').isdigit() or re.fullmatch(r'-?0x[0-9a-fA-F]+', e.code):
                    v = int(e.code, 0) if not e.code.startswith('-') else -int(e.code[1:], 0)
                    bits = {'i8': 8, 'u8': 8, 'i16': 16, 'u16': 16, 'i32': 32, 'u32': 32}.get(target[1], 64)
                    signed = target[1].startswith('i')
                    lo, hi = (-(1 << (bits - 1)), (1 << (bits - 1)) - 1) if signed else (0, (1 << bits) - 1)
                    if not lo <= v <= hi:
                        # C converts the int constant modulo 2^N.
                        return E(f'{e.code.lstrip("-") if v >= 0 else e.code}_i32 as {target[1]}'
                                 if v >= 0 else f'({e.code}_i32) as {target[1]}', target, 'as', True)
                    return E(e.code, target, 'unary' if e.code.startswith('-') else 'atom', True)
                return E(f'{e.at("as")} as {target[1]}', target, 'as', e.const)
            if t == target:
                return e
            if t[0] in ('int', 'bool'):
                return E(f'{e.at("as")} as {target[1]}', target, 'as', e.const)
            raise Unsupported(f'convert {t} to {target}')
        if target[0] == 'poffn':
            _, bases, t_elem, t_c, t_bytes, sa_var = target
            if t[0] == 'poffn' and t[1] == bases and t[4] == t_bytes:
                return E(e.code, target, 'atom' if e.prec == PREC['atom'] else 'low', e.const)
            if t[0] == 'poff2' and t[1] in bases and t[2] in bases and t[5] == t_bytes:
                i0, i1 = bases.index(t[1]), bases.index(t[2])
                return E(f'{{ let _p = {e.code}; (if _p.0 {{ {i1}_u8 }} else {{ {i0}_u8 }}, _p.1) }}', target, 'atom')
            if t[0] == 'poff' and t[1] in bases:
                idx_b = bases.index(t[1])
                off_c = self._poff_to_bytes(e) if t_bytes else e.code
                return E(f'({idx_b}_u8, {off_c})', target, 'atom')
            raise _ClosureBail(f'convert {t} to poffn')
        if target[0] == 'poff2':
            _, b0, b1, t_elem, t_c, t_bytes = target
            if t[0] == 'poff2' and (t[1], t[2]) == (b0, b1):
                if t[5] == t_bytes:
                    return E(e.code, target, 'atom' if e.prec == PREC['atom'] else 'low', e.const)
                if t_bytes and not t[5]:
                    s1 = elem_size(t[3])
                    if s1 == 1:
                        return E(e.code, target, 'low', e.const)
                    return E(f'{{ let _p = {e.code}; (_p.0, _p.1 * {s1}_isize) }}', target, 'atom')
                raise _ClosureBail('poff2 byte->elem cast')
            if t[0] == 'poff' and t[1] in (b0, b1):
                sel = 'false' if t[1] == b0 else 'true'
                off_c = self._poff_to_bytes(e) if t_bytes else e.code
                return E(f'({sel}, {off_c})', target, 'atom')
            raise _ClosureBail(f'convert {t} to poff2')
        if target[0] == 'poff':
            if t[0] == 'poff':
                if t[1] != target[1]:
                    raise _ClosureBail(f'poff base mismatch {t[1]} vs {target[1]}')
                if t[4] == target[4]:
                    return E(e.code, target, 'atom' if e.prec == PREC['atom'] else 'low', e.const)
                if target[4] and not t[4]:
                    return E(self._poff_to_bytes(e), target, 'low', e.const)
                raise _ClosureBail('cannot cast byte poff back to elem poff')
            raise _ClosureBail(f'convert {t} to poff')
        if target[0] == 'ptr':
            if self.closure_mode:
                if t[0] == 'arr':
                    e = self.decay(e)
                    t = e.typ
                if t[0] in ('poff', 'poff2', 'poffn'):
                    return self._cast_poff(e, target)
                if t[0] in ('ptab', 'sptr', 'sptr_arr', 'dptr'):
                    return e
            if t[0] in ('arr', 'slice'):
                e = self.decay(e)
                t = e.typ
            elif t[0] == 'ref':
                return E(f'{e.at("as")} as {rust_type(target)}', target, 'as')
            if t == target:
                return e
            if t[0] == 'ptr':
                return E(f'{e.at("as")} as {rust_type(target)}', target, 'as')
            if t[0] == 'lit' and e.code == '0':
                return E('core::ptr::null_mut()' if not target[2] else 'core::ptr::null()', target)
            raise Unsupported(f'convert {t} to {target}')
        if target[0] == 'slice':
            if t == target:
                return e
            if t[0] == 'arr' and t[1] == target[1]:
                amp = '&' if target[2] else '&mut '
                if target[3] is None:
                    return E(f'{amp}{e.at("postfix")}[..]', target, 'unary')
                return E(f'{amp}{e.at("postfix")}', target, 'unary')
            if t[0] == 'slice' and t[1] == target[1]:
                if target[2] and not t[2]:
                    return E(f'&*{e.at("unary")}', target, 'unary') if target[3] == t[3] else E(f'&{e.at("postfix")}[..]', target, 'unary')
                if target[3] is None:
                    amp = '&' if target[2] else '&mut '
                    return E(f'{amp}{e.at("postfix")}[..]', target, 'unary')
                return e
            raise Unsupported(f'convert {t} to {target}')
        if target[0] == 'ref':
            if t == target:
                return e
            if t[0] == 'ref' and t[1] == target[1] and target[2] and not t[2]:
                return E(f'&*{e.at("unary")}', target, 'unary')
            raise Unsupported(f'convert {t} to {target}')
        if target[0] == 'fnptr':
            if t[0] == 'fn':
                return E(f'Some({e.code})', target)
            if t[0] == 'lit' and e.code == '0':
                return E('None', target)
            if t == target:
                return e
            raise Unsupported(f'convert {t} to {target}')
        if t != target and not (t[0] == 'vec' and target[0] == 'vec' and t[1] == target[1]):
            if t[0] == 'struct' and target[0] == 'struct':
                return e
            raise Unsupported(f'convert {t} to {target}')
        return e

    def decay(self, e):
        """An array or slice as a pointer to its first element."""
        if self.closure_mode:
            if e.typ[0] == 'arr':
                base_raw = e.code.split('[')[0]
                base_nm = base_raw[:-2] if base_raw.endswith('.0') else base_raw
                is_static = base_nm in self.globals and not any(base_nm in sc for sc in self.scopes)
                if is_static and '[' not in e.code:
                    bid = f'_g_{base_nm}'
                    if bid not in self.closure_bases:
                        self.closure_bases[bid] = (f'{e.at("postfix")}.as_ptr()', e.typ[1], True)
                    return E('0_isize', ('poff', bid, e.typ[1], True, False), 'atom', const=True)
                if not is_static:
                    self.closure_escaped_arrs.add(base_nm)
                raise _ClosureBail(f'array decay of {e.code}')
            raise _ClosureBail(f'decay of {e.typ}')
        if e.typ[0] == 'slice':
            method = 'as_ptr' if e.typ[2] else 'as_mut_ptr'
            return E(f'{e.at("postfix")}.{method}()', ('ptr', e.typ[1], e.typ[2]), 'postfix')
        base = e.code.split('[')[0]
        base = base[:-2] if base.endswith('.0') else base
        static = base in self.globals
        method = 'as_ptr' if static else 'as_mut_ptr'
        return E(f'{e.at("postfix")}.{method}()', ('ptr', e.typ[1], static), 'postfix')

    def boolean(self, e):
        if e.typ[0] == 'bool':
            return e
        if e.typ[0] in ('int', 'lit'):
            return E(f'{e.at("<")} != 0', ('bool',), '!=')
        if e.typ[0] == 'poff':
            nm = self._reg_null_check(e.typ[1])
            return E(f'!{nm}', ('bool',), 'unary')
        if e.typ[0] == 'ptr':
            return E(f'!{e.at("postfix")}.is_null()', ('bool',), 'unary')
        raise Unsupported(f'boolean of {e.typ}')

    def as_int(self, e):
        if e.typ[0] == 'bool':
            return E(f'{e.at("as")} as i32', ('int', 'i32'), 'as')
        return e

    # ---------------------------------------------------------------- expressions
    def expr(self, n):
        m = getattr(self, 'x_' + type(n).__name__, None)
        if m is None:
            raise Unsupported(f'expression {type(n).__name__} at {n.coord}')
        return m(n)

    def x_Constant(self, n):
        if n.type in ('int', 'unsigned int', 'long int', 'long long int', 'unsigned long long int'):
            v = n.value.rstrip('uUlL')
            if n.type.startswith('unsigned'):
                # The suffix keeps the type through `!` and `as` (`~0u` is 0xffffffff).
                t = 'u64' if 'long long' in n.type else 'u32'
                return E(f'{v}_{t}', ('int', t), const=True)
            return E(v, ('lit',), const=True)
        if n.type == 'char':
            return E(n.value.replace("'", "b'", 1) + ' as i8', ('int', 'i8'), 'as', True)
        if n.type in ('double', 'float'):
            v = n.value.rstrip('fF')
            v = v if '.' in v or 'e' in v.lower() else v + '.0'
            if n.value[-1] in 'fF':
                # A `float` literal: C rounds it to single precision, and
                # arithmetic with other floats stays single precision.
                return E(f'{v}f32', ('float', 'f32'), const=True)
            return E(v, ('flit',), const=True)
        raise Unsupported(f'constant {n.type} {n.value}')

    def x_ID(self, n):
        name = n.name
        if name == 'NULL':
            return E('0', ('lit',), const=True)
        v = self.lookup(name)
        if v[0] == 'const':
            return E(name, ('lit',) if v[1] in ('i32', None) else ('int', v[1]), const=True)
        if v[0] == 'intrin':
            raise Unsupported(f'intrinsic {name} used as a value')
        if v[0] == 'fn':
            return E(name, v)
        if self.closure_mode and name in self.closure_zero_poffs and any(name in sc for sc in self.scopes):
            return E('0_isize', v, 'atom', const=True)
        if (name in self.aligned_globals or name in self.cfg.get('aligned_externs', [])) and \
                not any(name in sc for sc in self.scopes):
            return E(f'{name}.0', v, 'postfix', place=True)
        if name in self.aligned_locals and any(name in sc for sc in self.scopes):
            return E(f'{rename(name)}.0', v, 'postfix', place=True)
        return E(rename(name), v, place=True)

    def x_UnaryOp(self, n):
        op = n.op
        if op == 'sizeof':
            t = self.ctype(n.expr.type) if isinstance(n.expr, c_ast.Typename) else self.expr(n.expr).typ
            return E(f'core::mem::size_of::<{rust_type(t)}>()', ('int', 'usize'), 'postfix')
        if op in ('p++', 'p--', '++', '--'):
            raise Unsupported(f'{op} inside an expression at {n.coord}')
        if op == '*' and isinstance(n.expr, c_ast.Cast) and not self.allow_outline:
            sv = self._try_safe_vec_deref(n.expr)
            if sv is not None:
                return sv
        if op == '&' and isinstance(n.expr, c_ast.ArrayRef):
            if self.closure_mode and isinstance(n.expr.name, c_ast.StructRef) and n.expr.name.type == '->':
                sbase = self.expr(n.expr.name.name)
                if sbase.typ[0] == 'poff':
                    sname = sbase.typ[2][1]
                    ftype = ftype_parse(self.structs[sname][n.expr.name.field.name])
                    if ftype[0] == 'ptr' and sbase.code == '0_isize':
                        idx = self.index_value(n.expr.subscript)
                        icode = idx.code if idx.typ == ('int', 'isize') else f'{idx.at("as")} as isize'
                        return E(icode, ('sptr', sbase.typ[1], n.expr.name.field.name, ftype[1], ftype[2], sbase.typ[4]), 'low')
                elif sbase.typ[0] == 'ref' and sbase.typ[1][0] == 'struct' and sbase.code in self.closure_bases:
                    sname = sbase.typ[1][1]
                    ftype = ftype_parse(self.structs[sname][n.expr.name.field.name])
                    if ftype[0] == 'ptr':
                        idx = self.index_value(n.expr.subscript)
                        icode = idx.code if idx.typ == ('int', 'isize') else f'{idx.at("as")} as isize'
                        return E(icode, ('sptr', sbase.code, n.expr.name.field.name, ftype[1], ftype[2], False), 'low')
            base = self.expr(n.expr.name)
            idx = self.index_value(n.expr.subscript)
            if self.closure_mode and base.typ[0] == 'arr' and base.typ[1][0] == 'struct':
                base_raw = base.code.split('[')[0]
                base_nm = base_raw[:-2] if base_raw.endswith('.0') else base_raw
                if base_nm in self.globals and not any(base_nm in sc for sc in self.scopes):
                    icode = idx.code if idx.typ == ('int', 'usize') else f'{idx.at("as")} as usize'
                    return E(f'&{base.at("postfix")}[{icode}]', ('ref', base.typ[1], True), 'unary')
            if base.typ[0] in ('arr', 'slice'):
                p = self.decay(base)
            elif base.typ[0] in ('ptr', 'poff', 'poff2', 'poffn', 'ptab', 'sptr', 'sptr_arr', 'dptr'):
                p = base
            else:
                raise Unsupported(f'&[] of {base.typ}')
            return self.ptr_offset(p, idx)
        e = self.expr(n.expr)
        if op == '-':
            if e.typ[0] == 'lit' and e.prec == PREC['atom'] and e.code.isdigit():
                return E('-' + e.code, e.typ, 'unary', True)
            e = self.as_int(e)
            t = promote(e.typ)
            e = self.cast(e, t) if t[0] != 'lit' else e
            return E(f'-{e.at("unary")}', t, 'unary', e.const)
        if op == '+':
            return e
        if op == '~':
            t = promote(self.as_int(e).typ)
            e = self.cast(self.as_int(e), t) if t[0] != 'lit' else e
            return E(f'!{e.at("unary")}', t, 'unary', e.const)
        if op == '!':
            b = self.boolean(e)
            return E(f'!{b.at("unary")}', ('bool',), 'unary', e.const)
        if op == '*':
            if isinstance(n.expr, c_ast.ID) and n.expr.name in self.by_val_deref_params:
                return E(rename(n.expr.name), e.typ, place=True)
            if self.closure_mode and e.typ[0] == 'ref':
                return E(f'*{e.code}', e.typ[1], 'unary', place=not e.typ[2])
            if e.typ[0] in ('poff', 'poff2', 'poffn'):
                et = e.typ[2] if e.typ[0] in ('poff', 'poffn') else e.typ[3]
                if e.typ[0] == 'poff' and et[0] == 'ptr' and not e.typ[4]:
                    return E('0_isize', ('dptr', e.typ[1], et[1], et[2], False, e.code), 'atom', const=True)
                unaligned = isinstance(n.expr, c_ast.Cast) and et[0] == 'int'
                return self._closure_read(e, unaligned=unaligned)
            if e.typ[0] == 'dptr':
                _, bid, elem_t, _, isb, di_var = e.typ
                rt = rust_type(elem_t)
                base_e = self._poff_ptr_expr(bid, 'di', False)
                orig_inner = self.closure_bases[bid][1][1]
                use_b = isb and elem_size(orig_inner) != 1
                meth = 'byte_offset' if use_b else 'offset'
                se_d, el_d, sc_d = self.closure_bases[bid]
                pa_d = se_d if sc_d else f'{se_d}.cast_const()'
                if not use_b and el_d[0] == 'ptr' and el_d[2] and elem_t == el_d[1]:
                    cl_dr = f'_drd({pa_d})'
                else:
                    cl_dr = f'|di, o| unsafe {{ *(*{base_e}).{meth}(o) }}'
                op_fn = self._reg_op(('dptr_read', bid, rt, isb, False), f'impl Fn(isize, isize) -> {rt}',
                                     cl_dr, desc=('dptr_read', bid, elem_t, isb, False))
                return E(f'{op_fn}({di_var}, {e.code})', elem_t, 'postfix')
            if e.typ[0] == 'ptab':
                _, tab_expr, elem_t, _, ti_var = e.typ
                rt = rust_type(elem_t)
                pt_clos = f'_rd_tab(&raw const {tab_expr})'
                pt_key = ('ptab_read', tab_expr)
                pt_ty = f'impl Fn(usize, isize) -> {rt}'
                op_fn = self._reg_op(pt_key, pt_ty, pt_clos, desc=('passthrough', pt_key, pt_ty, pt_clos))
                return E(f'{op_fn}({ti_var}, {e.code})', elem_t, 'postfix')
            if e.typ[0] == 'sptr_arr':
                _, bid, fname, elem_t, _, isb, si_var = e.typ
                rt = rust_type(elem_t)
                base_e = self._poff_ptr_expr(bid, '0', isb)
                op_fn = self._reg_op(('sptr_arr_read', bid, fname, isb), f'impl Fn(usize, isize) -> {rt}',
                                     f'|si, o| unsafe {{ *(*{base_e}).{fname}[si].offset(o) }}')
                return E(f'{op_fn}({si_var}, {e.code})', elem_t, 'postfix')
            if e.typ[0] == 'sptr':
                _, bid, fname, elem_t, _, isb = e.typ
                rt = rust_type(elem_t)
                base_e = self._poff_ptr_expr(bid, '0', isb)
                op_fn = self._reg_op(('sptr_read', bid, fname, isb), f'impl Fn(isize) -> {rt}',
                                     f'|o| unsafe {{ *(*{base_e}).{fname}.offset(o) }}')
                return E(f'{op_fn}({e.code})', elem_t, 'postfix')
            if e.typ[0] == 'ref':
                return E(f'*{e.at("unary")}', e.typ[1], 'unary', place=True)
            if e.typ[0] == 'slice':
                return E(f'{e.at("postfix")}[0]', e.typ[1], 'postfix', place=True)
            if e.typ[0] == 'ptr' and isinstance(n.expr, c_ast.Cast) and e.typ[1][0] == 'int':
                # `*(int *)p`: a scalar access through a cast pointer, which x86
                # compilers emit as an unaligned move.
                self.used_unsafe = True
                r = E(f'core::ptr::read_unaligned({e.code})', e.typ[1], 'postfix')
                r.unaligned = e.code
                return r
            if e.typ[0] == 'ptr':
                self.used_unsafe = True
                return E(f'*{e.at("unary")}', e.typ[1], 'unary', place=True)
            if e.typ[0] == 'arr':
                return E(f'{e.at("postfix")}[0]', e.typ[1], 'postfix', place=True)
            raise Unsupported(f'deref of {e.typ}')
        if op == '&':
            if e.typ[0] == 'fn':
                return e
            if self.closure_mode:
                raise _ClosureBail(f'raw addr-of {n.expr}')
            if isinstance(n.expr, c_ast.ID) and n.expr.name in self.const_vars:
                return E(f'&raw const {e.at("postfix")}', ('ptr', e.typ, True), 'unary')
            return E(f'&raw mut {e.at("postfix")}', ('ptr', e.typ, False), 'unary')
        raise Unsupported(f'unary {op}')

    def index_value(self, sub):
        return self.as_int(self.expr(sub))

    def ptr_offset(self, p, idx, negate=False):
        if p.typ[0] in ('ptab', 'sptr', 'sptr_arr', 'dptr'):
            scale = elem_size(p.typ[2]) if (p.typ[0] == 'dptr' and p.typ[4]) else 1
            if idx.typ[0] == 'lit' and idx.code.lstrip('-').isdigit():
                v = (-int(idx.code) if negate else int(idx.code)) * scale
                if v == 0:
                    return p
                if p.code == '0_isize':
                    return E(f'{v}_isize', p.typ, 'unary' if v < 0 else 'atom', const=True)
                return E(f'{p.at("+")} - {-v}_isize' if v < 0 else f'{p.at("+")} + {v}_isize', p.typ, '+')
            code = idx.code if idx.typ == ('int', 'isize') else f'{idx.at("as")} as isize'
            if scale != 1:
                code = f'({code}) * {scale}_isize'
            if p.code == '0_isize':
                return E(f'-({code})' if negate else code, p.typ, 'unary' if negate else 'low')
            return E(f'{p.at("+")} {"-" if negate else "+"} ({code})', p.typ, '+')
        if p.typ[0] == 'poffn':
            _, bases, elem_t, is_const, is_bytes, sa_var = p.typ
            scale = elem_size(elem_t) if is_bytes else 1
            if scale is None:
                raise _ClosureBail(f'unknown scale for poffn byte offset on {elem_t}')
            if idx.typ[0] == 'lit' and idx.code.lstrip('-').isdigit():
                v = (-int(idx.code) if negate else int(idx.code)) * scale
                if v == 0:
                    return p
                delta = f'- {-v}_isize' if v < 0 else f'+ {v}_isize'
            else:
                code = idx.code if idx.typ == ('int', 'isize') else f'{idx.at("as")} as isize'
                if scale != 1:
                    code = f'({code}) * {scale}_isize'
                delta = f'- ({code})' if negate else f'+ ({code})'
            return E(f'{{ let _p = {p.code}; (_p.0, _p.1 {delta}) }}', p.typ, 'atom')
        if p.typ[0] == 'poff2':
            _, b0, b1, elem_t, is_const, is_bytes = p.typ
            scale = elem_size(elem_t) if is_bytes else 1
            if scale is None:
                raise _ClosureBail(f'unknown scale for poff2 byte offset on {elem_t}')
            if idx.typ[0] == 'lit' and idx.code.lstrip('-').isdigit():
                v = (-int(idx.code) if negate else int(idx.code)) * scale
                if v == 0:
                    return p
                delta = f'- {-v}_isize' if v < 0 else f'+ {v}_isize'
            else:
                code = idx.code if idx.typ == ('int', 'isize') else f'{idx.at("as")} as isize'
                if scale != 1:
                    code = f'({code}) * {scale}_isize'
                delta = f'- ({code})' if negate else f'+ ({code})'
            return E(f'{{ let _p = {p.code}; (_p.0, _p.1 {delta}) }}', p.typ, 'atom')
        if p.typ[0] == 'poff':
            _, base_id, elem_t, is_const, is_bytes = p.typ
            if elem_t[0] == 'arr' and not is_bytes:
                if not str(elem_t[2]).isdigit():
                    raise _ClosureBail(f'non-constant array stride {elem_t} in poff ptr_offset')
                scale = int(elem_t[2])
                inner_t = elem_t[1]
                while inner_t[0] == 'arr':
                    if not str(inner_t[2]).isdigit():
                        raise _ClosureBail(f'non-constant nested array stride {inner_t} in poff ptr_offset')
                    scale *= int(inner_t[2])
                    inner_t = inner_t[1]
            else:
                scale = elem_size(elem_t) if is_bytes else 1
            if scale is None:
                raise _ClosureBail(f'unknown scale for byte offset on {elem_t}')
            if idx.typ[0] == 'lit' and idx.code.lstrip('-').isdigit():
                v = (-int(idx.code) if negate else int(idx.code)) * scale
                if v == 0:
                    return p
                if p.code == '0_isize':
                    return E(f'{v}_isize', p.typ, 'unary' if v < 0 else 'atom', const=True)
                if v < 0:
                    return E(f'{p.at("+")} - {-v}_isize', p.typ, '+')
                return E(f'{p.at("+")} + {v}_isize', p.typ, '+')
            code = idx.code if idx.typ == ('int', 'isize') else f'{idx.at("as")} as isize'
            if scale != 1:
                code = f'({code}) * {scale}_isize'
            if p.code == '0_isize':
                return E(f'-({code})' if negate else code, p.typ, 'unary' if negate else 'low')
            op_s = '-' if negate else '+'
            return E(f'{p.at("+")} {op_s} ({code})', p.typ, '+')
        if idx.typ[0] == 'lit' and idx.code.lstrip('-').isdigit():
            v = -int(idx.code) if negate else int(idx.code)
            if v == 0:
                return p
            self.used_unsafe = True
            return E(f'{p.at("postfix")}.offset({v})', p.typ, 'postfix')
        code = idx.code if idx.typ == ('int', 'isize') else f'{idx.at("as")} as isize'
        if negate:
            code = f'-({code})'
        self.used_unsafe = True
        return E(f'{p.at("postfix")}.offset({code})', p.typ, 'postfix')

    def x_ArrayRef(self, n):
        if self.closure_mode and isinstance(n.name, c_ast.StructRef) and n.name.type == '->':
            sbase = self.expr(n.name.name)
            if sbase.typ[0] == 'ref' and sbase.typ[1][0] == 'struct' and sbase.code in self.closure_bases:
                sname = sbase.typ[1][1]
                ftype = ftype_parse(self.structs[sname][n.name.field.name])
                if ftype[0] == 'arr' and ftype[1][0] == 'ptr':
                    idx = self.index_value(n.subscript)
                    icode = idx.code if idx.typ == ('int', 'usize') else f'{idx.at("as")} as usize'
                    return E('0_isize', ('sptr_arr', sbase.code, n.name.field.name, ftype[1][1], ftype[1][2], False, icode), 'atom', const=True)
                if ftype[0] == 'ptr':
                    idx = self.index_value(n.subscript)
                    icode = idx.code if idx.typ == ('int', 'isize') else f'{idx.at("as")} as isize'
                    if ftype[1][0] == 'ptr':
                        return E('0_isize', ('sptr_arr', sbase.code, n.name.field.name, ftype[1][1], ftype[1][2], False, icode), 'atom', const=True)
                    rt = rust_type(ftype[1])
                    se_s = self.closure_bases[sbase.code][0]
                    fp_c = f'(*{se_s}).{n.name.field.name}'
                    if not ftype[2]:
                        fp_c = f'{fp_c}.cast_const()'
                    key = ('fpread_ref', sbase.code, n.name.field.name)
                    op = self._reg_op(key, f'impl Fn(isize) -> {rt}', f'_rd({fp_c})')
                    return E(f'{op}({icode})', ftype[1], 'postfix')
            if sbase.typ[0] == 'poff':
                sname = sbase.typ[2][1]
                ftype = ftype_parse(self.structs[sname][n.name.field.name])
                idx = self.index_value(n.subscript)
                _, base_id, _, _, is_bytes = sbase.typ
                ptr_e = self._poff_ptr_expr(base_id, 'o', is_bytes)
                if ftype[0] == 'arr':
                    icode = idx.code if idx.typ == ('int', 'usize') else f'{idx.at("as")} as usize'
                    if ftype[1][0] == 'ptr' and sbase.code == '0_isize':
                        return E('0_isize', ('sptr_arr', base_id, n.name.field.name, ftype[1][1], ftype[1][2], is_bytes, icode), 'atom', const=True)
                    rt = rust_type(ftype[1])
                    key = ('farread', base_id, n.name.field.name, is_bytes)
                    clos = f'|o, i| unsafe {{ (*{ptr_e}).{n.name.field.name}[i] }}'
                    ft = f'impl Fn(isize, usize) -> {rt}'
                    fdesc = ('passthrough', key, ft, clos) if base_id.startswith('_g_') else None
                    op = self._reg_op(key, ft, clos, desc=fdesc)
                    return E(f'{op}({sbase.code}, {icode})', ftype[1], 'postfix')
                if ftype[0] == 'ptr':
                    icode = idx.code if idx.typ == ('int', 'isize') else f'{idx.at("as")} as isize'
                    if ftype[1][0] == 'ptr' and sbase.code == '0_isize':
                        return E('0_isize', ('sptr_arr', base_id, n.name.field.name, ftype[1][1], ftype[1][2], is_bytes, icode), 'atom', const=True)
                    rt = rust_type(ftype[1])
                    key = ('fpread', base_id, n.name.field.name, is_bytes)
                    clos = f'|o, i| unsafe {{ *(*{ptr_e}).{n.name.field.name}.offset(i) }}'
                    op = self._reg_op(key, f'impl Fn(isize, isize) -> {rt}', clos)
                    return E(f'{op}({sbase.code}, {icode})', ftype[1], 'postfix')
                raise _ClosureBail('struct field index on non-arr/ptr')
        base = self.expr(n.name)
        idx = self.index_value(n.subscript)
        if base.typ[0] in ('arr', 'slice'):
            if idx.typ[0] == 'lit' and idx.code.isdigit():
                i = idx.code
            elif idx.typ == ('int', 'usize'):
                i = idx.code
            else:
                i = f'{idx.at("as")} as usize'
            if self.closure_mode and base.typ[0] == 'arr' and base.typ[1][0] == 'ptr':
                base_raw = base.code.split('[')[0]
                base_nm = base_raw[:-2] if base_raw.endswith('.0') else base_raw
                if base_nm in self.globals and not any(base_nm in sc for sc in self.scopes):
                    return E('0_isize', ('ptab', base.at('postfix'), base.typ[1][1], base.typ[1][2], i), 'atom', const=True)
            return E(f'{base.at("postfix")}[{i}]', base.typ[1], 'postfix', place=True)
        if base.typ[0] in ('poff', 'poff2', 'poffn'):
            et = base.typ[2] if base.typ[0] in ('poff', 'poffn') else base.typ[3]
            if base.typ[0] == 'poff' and et[0] == 'arr':
                # Indexing outer dimension of a hoisted 2D local array (e.g. `buf[buf_index]`)
                inner_elem, inner_len = et[1], et[2]
                icode = idx.code if idx.typ == ('int', 'isize') else f'{idx.at("as")} as isize'
                off_c = f'({icode}) * (({inner_len}) as isize)'
                if base.code != '0_isize':
                    off_c = f'{base.at("+")} + {off_c}'
                return E(off_c, ('poff', base.typ[1], inner_elem, base.typ[3], False), '+')
            p = self.ptr_offset(base, idx)
            if base.typ[0] == 'poff' and et[0] == 'ptr' and not base.typ[4]:
                return E('0_isize', ('dptr', base.typ[1], et[1], et[2], False, p.code), 'atom', const=True)
            unaligned = isinstance(n.name, c_ast.Cast) and et[0] == 'int'
            return self._closure_read(p, unaligned=unaligned)
        if base.typ[0] == 'dptr':
            p = self.ptr_offset(base, idx)
            _, bid, elem_t, _, isb, di_var = p.typ
            rt = rust_type(elem_t)
            base_e = self._poff_ptr_expr(bid, 'di', False)
            orig_inner = self.closure_bases[bid][1][1]
            use_b = isb and elem_size(orig_inner) != 1
            meth = 'byte_offset' if use_b else 'offset'
            se_d, el_d, sc_d = self.closure_bases[bid]
            pa_d = se_d if sc_d else f'{se_d}.cast_const()'
            if not use_b and el_d[0] == 'ptr' and el_d[2] and elem_t == el_d[1]:
                cl_dr = f'_drd({pa_d})'
            else:
                cl_dr = f'|di, o| unsafe {{ *(*{base_e}).{meth}(o) }}'
            op_fn = self._reg_op(('dptr_read', bid, rt, isb, False), f'impl Fn(isize, isize) -> {rt}',
                                 cl_dr, desc=('dptr_read', bid, elem_t, isb, False))
            return E(f'{op_fn}({di_var}, {p.code})', elem_t, 'postfix')
        if base.typ[0] == 'ptab':
            p = self.ptr_offset(base, idx)
            _, tab_expr, elem_t, _, ti_var = p.typ
            rt = rust_type(elem_t)
            pt_clos = f'_rd_tab(&raw const {tab_expr})'
            pt_key = ('ptab_read', tab_expr)
            pt_ty = f'impl Fn(usize, isize) -> {rt}'
            op_fn = self._reg_op(pt_key, pt_ty, pt_clos, desc=('passthrough', pt_key, pt_ty, pt_clos))
            return E(f'{op_fn}({ti_var}, {p.code})', elem_t, 'postfix')
        if base.typ[0] == 'sptr_arr':
            p = self.ptr_offset(base, idx)
            _, bid, fname, elem_t, _, isb, si_var = p.typ
            rt = rust_type(elem_t)
            base_e = self._poff_ptr_expr(bid, '0', isb)
            op_fn = self._reg_op(('sptr_arr_read', bid, fname, isb), f'impl Fn(usize, isize) -> {rt}',
                                 f'|si, o| unsafe {{ *(*{base_e}).{fname}[si].offset(o) }}')
            return E(f'{op_fn}({si_var}, {p.code})', elem_t, 'postfix')
        if base.typ[0] == 'sptr':
            p = self.ptr_offset(base, idx)
            _, bid, fname, elem_t, _, isb = p.typ
            rt = rust_type(elem_t)
            base_e = self._poff_ptr_expr(bid, '0', isb)
            op_fn = self._reg_op(('sptr_read', bid, fname, isb), f'impl Fn(isize) -> {rt}',
                                 f'|o| unsafe {{ *(*{base_e}).{fname}.offset(o) }}')
            return E(f'{op_fn}({p.code})', elem_t, 'postfix')
        if base.typ[0] == 'ptr':
            p = self.ptr_offset(base, idx)
            self.used_unsafe = True
            if isinstance(n.name, c_ast.Cast) and base.typ[1][0] == 'int':
                r = E(f'core::ptr::read_unaligned({p.code})', base.typ[1], 'postfix')
                r.unaligned = p.code
                return r
            return E(f'*{p.at("unary")}', base.typ[1], 'unary', place=True)
        raise Unsupported(f'index into {base.typ} at {n.coord}')

    def x_StructRef(self, n):
        base = self.expr(n.name)
        if n.type == '->':
            if base.typ[0] == 'ref' and base.typ[1][0] == 'struct':
                sname = base.typ[1][1]
                ftype = ftype_parse(self.structs[sname][n.field.name])
                if self.closure_mode and ftype[0] == 'ptr' and base.code in self.closure_bases:
                    return E('0_isize', ('sptr', base.code, n.field.name, ftype[1], ftype[2], False), 'atom', const=True)
                code = f'{base.at("postfix")}.{n.field.name}'
                return E(code, ftype, 'postfix', place=True)
            if base.typ[0] == 'poff' and base.typ[2][0] == 'struct':
                sname = base.typ[2][1]
                ftype = ftype_parse(self.structs[sname][n.field.name])
                if ftype[0] in ('int', 'float', 'bool', 'vec', 'fnptr'):
                    return self._closure_field_read(base, n.field.name, ftype)
                if ftype[0] == 'ptr' and base.code == '0_isize':
                    return E('0_isize', ('sptr', base.typ[1], n.field.name, ftype[1], ftype[2], base.typ[4]), 'atom', const=True)
                raise _ClosureBail(f'struct->field of type {ftype}')
            if base.typ[0] != 'ptr' or base.typ[1][0] != 'struct':
                raise Unsupported(f'-> on {base.typ}')
            self.used_unsafe = True
            sname = base.typ[1][1]
            code = f'(*{base.at("unary")}).{n.field.name}'
        else:
            sname = base.typ[1]
            code = f'{base.at("postfix")}.{n.field.name}'
        ftype = self.structs[sname][n.field.name]
        return E(code, ftype_parse(ftype), 'postfix', place=True)

    def x_Cast(self, n):
        target = self.ctype(n.to_type.type)
        e = self.expr(n.expr)
        if target[0] == 'void':
            return E(f'let _ = {e.code}', ('void',), 'low')
        if target[0] in ('int', 'bool'):
            if e.typ[0] == 'ptr' and target[0] == 'int':
                if target[1] == 'usize':
                    return E(f'{e.at("postfix")}.addr()', target, 'postfix', e.const)
                return E(f'{e.at("postfix")}.addr() as {target[1]}', target, 'as', e.const)
            e = self.as_int(e)
            if e.typ == target:
                return e
            if e.typ[0] == 'lit' and e.prec == PREC['atom']:
                return self.cast(e, target)
            return E(f'{e.at("as")} as {target[1]}', target, 'as', e.const)
        if target[0] == 'ptr':
            if self.closure_mode:
                if e.typ[0] == 'arr':
                    e = self.decay(e)
                if e.typ[0] in ('poff', 'poff2'):
                    return self._cast_poff(e, target)
                if e.typ[0] in ('ptab', 'sptr', 'sptr_arr'):
                    if target[1][0] == 'void' or target[1] == e.typ[2 if e.typ[0] == 'ptab' else 3]:
                        return e
                if e.typ[0] == 'dptr':
                    _, bid, elem_t, is_c, isb, di_var = e.typ
                    t2, c2 = target[1], target[2]
                    if t2[0] == 'void' or t2 == elem_t or (elem_size(elem_t) is not None and elem_size(elem_t) == elem_size(t2)):
                        return E(e.code, ('dptr', bid, elem_t if t2[0] == 'void' else t2, c2, isb, di_var), 'atom' if e.prec == PREC['atom'] else 'low', e.const)
                    s1 = elem_size(elem_t)
                    if s1 is not None and elem_size(t2) is not None:
                        code = e.code if (isb or s1 == 1 or e.code == '0_isize') else f'{e.at("*")} * {s1}_isize'
                        return E(code, ('dptr', bid, t2, c2, True, di_var), 'atom' if code == '0_isize' else 'low', e.const)
                raise _ClosureBail(f'ptr cast of {e.typ}')
            if e.typ[0] in ('arr', 'slice'):
                e = self.decay(e)
            return E(f'{e.at("as")} as {rust_type(target)}', target, 'as')
        if target[0] == 'float':
            e = self.as_int(e)
            if e.typ == target:
                return e
            return E(f'{e.at("as")} as {target[1]}', target, 'as', e.const)
        raise Unsupported(f'cast to {target}')

    def x_BinaryOp(self, n):
        op = n.op
        a, b = self.expr(n.left), self.expr(n.right)
        if op in ('&&', '||'):
            a, b = self.boolean(a), self.boolean(b)
            return E(f'{a.at(op)} {op} {b.at(op)}' if True else '', ('bool',), op, a.const and b.const)
        if op in ('+', '-') and a.typ[0] in ('ptr', 'poff', 'poff2', 'poffn', 'ptab', 'sptr', 'sptr_arr', 'dptr', 'arr', 'slice'):
            if a.typ[0] in ('arr', 'slice'):
                a = self.decay(a)
            if a.typ[0] in ('poff2', 'poffn', 'ptab', 'sptr', 'sptr_arr', 'dptr'):
                if op == '-' and b.typ[0] == a.typ[0]:
                    raise _ClosureBail('poff2/ptab/sptr sub')
                return self.ptr_offset(a, self.as_int(b), op == '-')
            if a.typ[0] == 'poff':
                if b.typ[0] == 'poff' and op == '-':
                    if a.typ[1] != b.typ[1]:
                        raise _ClosureBail('poff sub different bases')
                    if not a.typ[4] and not b.typ[4] and a.typ[2] == b.typ[2]:
                        return E(f'{a.at("-")} - {b.at("*")}', ('int', 'isize'), '-')
                    sz = elem_size(a.typ[2])
                    if sz is None:
                        raise _ClosureBail('poff sub unknown elem size')
                    ba, bb = self._poff_to_bytes(a), self._poff_to_bytes(b)
                    diff = f'({ba} - {bb})'
                    return E(diff if sz == 1 else f'{diff} / {sz}_isize', ('int', 'isize'), '/')
                return self.ptr_offset(a, self.as_int(b), op == '-')
            if b.typ[0] == 'ptr' and op == '-':
                self.used_unsafe = True
                return E(f'{a.at("postfix")}.offset_from({b.code})', ('int', 'isize'), 'postfix')
            return self.ptr_offset(a, self.as_int(b), op == '-')
        if op == '+' and b.typ[0] in ('ptr', 'poff', 'arr', 'slice'):
            if b.typ[0] in ('arr', 'slice'):
                b = self.decay(b)
            return self.ptr_offset(b, self.as_int(a))
        if op in ('==', '!=') and (a.typ[0] == 'poff' or b.typ[0] == 'poff'):
            x, y = (a, b) if a.typ[0] == 'poff' else (b, a)
            if y.typ[0] == 'lit' and y.code == '0':
                nm = self._reg_null_check(x.typ[1])
                neg = '' if op == '==' else '!'
                return E(f'{neg}{nm}', ('bool',), 'unary' if neg else 'atom')
            if a.typ[0] == 'poff' and b.typ[0] == 'poff' and a.typ[1] == b.typ[1]:
                if a.typ[4] == b.typ[4] and (a.typ[4] or a.typ[2] == b.typ[2]):
                    return E(f'{a.at("&")} {op} {b.at("&")}', ('bool',), op)
                return E(f'{self._poff_to_bytes(a)} {op} {self._poff_to_bytes(b)}', ('bool',), op)
            raise _ClosureBail(f'poff cmp {a.typ} {op} {b.typ}')
        if op in ('<', '>', '<=', '>=') and a.typ[0] == 'poff' and b.typ[0] == 'poff':
            if a.typ[1] != b.typ[1]:
                raise _ClosureBail('poff rel cmp different bases')
            if a.typ[4] == b.typ[4] and (a.typ[4] or a.typ[2] == b.typ[2]):
                return E(f'{a.at("&")} {op} {b.at("&")}', ('bool',), op)
            return E(f'{self._poff_to_bytes(a)} {op} {self._poff_to_bytes(b)}', ('bool',), op)
        if op in ('==', '!=') and (a.typ[0] in ('ptr', 'fnptr') or b.typ[0] in ('ptr', 'fnptr')):
            x, y = (a, b) if a.typ[0] in ('ptr', 'fnptr') else (b, a)
            if y.typ[0] == 'lit' and y.code == '0':
                test = 'is_null' if x.typ[0] == 'ptr' else 'is_none'
                neg = '' if op == '==' else '!'
                return E(f'{neg}{x.at("postfix")}.{test}()', ('bool',), 'unary' if neg else 'postfix')
            return E(f'{a.at("&")} {op} {self.cast(b, a.typ).at("&")}', ('bool',), op)
        if op in ('<', '>', '<=', '>=') and a.typ[0] == 'ptr' and b.typ[0] == 'ptr':
            return E(f'{a.at("&")} {op} {self.cast(b, a.typ).at("&")}', ('bool',), op)
        a, b = self.as_int(a), self.as_int(b)
        if a.typ[0] in ('float', 'flit') or b.typ[0] in ('float', 'flit'):
            if op not in ('+', '-', '*', '/', '==', '!=', '<', '>', '<=', '>='):
                raise Unsupported(f'floating point {op}')
            t = common(a.typ, b.typ)
            if t == ('flit',):
                t = ('float', 'f64')
            ac, bc = self.cast(a, t), self.cast(b, t)
            if op in ('==', '!=', '<', '>', '<=', '>='):
                left = ac.code if ac.prec > PREC['as'] else f'({ac.code})'
                return E(f'{left} {op} {bc.at("&")}', ('bool',), op)
            right = bc.code if bc.prec > PREC[op] else f'({bc.code})'
            return E(f'{ac.at(op)} {op} {right}', t, op)
        if op in ('<<', '>>'):
            t = promote(a.typ)
            ac = self.cast(a, t) if t[0] != 'lit' else a
            bc = b if b.typ[0] != 'bool' else self.as_int(b)
            left = ac.code if ac.prec > PREC['as'] else f'({ac.code})'
            right = bc.code if bc.prec >= PREC['as'] else f'({bc.code})'
            return E(f'{left} {op} {right}', t, op, a.const and b.const)
        t = common(a.typ, b.typ)
        ac = a if t[0] == 'lit' else self.cast(a, t)
        bc = b if t[0] == 'lit' else self.cast(b, t)
        if op in ('==', '!=', '<', '>', '<=', '>='):
            # Rust comparisons are non-associative: parenthesize operands of equal precedence.
            left = ac.code if ac.prec > PREC['as'] or (ac.prec >= PREC['&'] and ac.prec < PREC['as']) else f'({ac.code})'
            if ac.prec == PREC['as'] and op in ('<', '<='):
                left = f'({ac.code})'
            return E(f'{left} {op} {bc.at("&")}', ('bool',), op, a.const and b.const)
        if op not in ('+', '-', '*', '/', '%', '&', '|', '^'):
            raise Unsupported(f'binary {op}')
        # Left associative: the right operand needs a strictly higher precedence.
        if op in ('&', '|', '^'):
            left = ac.code if ac.prec >= PREC['as'] else f'({ac.code})'
            right = bc.code if bc.prec >= PREC['as'] else f'({bc.code})'
        else:
            left = ac.at(op)
            right = bc.code if bc.prec > PREC[op] else f'({bc.code})'
        return E(f'{left} {op} {right}', t, op, a.const and b.const)

    def x_TernaryOp(self, n):
        c = self.boolean(self.expr(n.cond))
        a, b = self.expr(n.iftrue), self.expr(n.iffalse)
        if is_int(a.typ) and is_int(b.typ):
            a, b = self.as_int(a), self.as_int(b)
            t = common(a.typ, b.typ)
            if t[0] != 'lit':
                a, b = self.cast(a, t), self.cast(b, t)
        elif {a.typ[0], b.typ[0]} & {'float', 'flit'} and {a.typ[0], b.typ[0]} <= {'float', 'flit', 'int', 'lit'}:
            t = common(self.as_int(a).typ, self.as_int(b).typ)
            if t == ('flit',):
                t = ('float', 'f64')
            a, b = self.cast(a, t), self.cast(b, t)
        elif a.typ[0] == 'poff2' and b.typ[0] == 'sptr_arr' and not a.typ[5] and not b.typ[5] and a.typ[3] == b.typ[3]:
            bases = (a.typ[1], a.typ[2], ('sptr_arr', b.typ[1], b.typ[2]))
            t = ('poffn', bases, a.typ[3], True, False, b.typ[6])
            return E(f'if {c.code} {{ let _p = {a.code}; (if _p.0 {{ 1_u8 }} else {{ 0_u8 }}, _p.1) }} else {{ (2_u8, {b.code}) }}', t, 'low')
        elif a.typ[0] == 'sptr_arr' and b.typ[0] == 'poff2' and not a.typ[5] and not b.typ[5] and a.typ[3] == b.typ[3]:
            bases = (b.typ[1], b.typ[2], ('sptr_arr', a.typ[1], a.typ[2]))
            t = ('poffn', bases, b.typ[3], True, False, a.typ[6])
            return E(f'if {c.code} {{ (2_u8, {a.code}) }} else {{ let _p = {b.code}; (if _p.0 {{ 1_u8 }} else {{ 0_u8 }}, _p.1) }}', t, 'low')
        elif a.typ[0] == 'poff' and b.typ[0] == 'poff':
            if a.typ[1] != b.typ[1]:
                if a.typ[4] == b.typ[4] and (a.typ[4] or a.typ[2] == b.typ[2]):
                    t = ('poff2', a.typ[1], b.typ[1], a.typ[2], a.typ[3] or b.typ[3], a.typ[4])
                    return E(f'if {c.code} {{ (false, {a.code}) }} else {{ (true, {b.code}) }}', t, 'low')
                t = ('poff2', a.typ[1], b.typ[1], a.typ[2], a.typ[3] or b.typ[3], True)
                return E(f'if {c.code} {{ (false, {self._poff_to_bytes(a)}) }} else {{ (true, {self._poff_to_bytes(b)}) }}', t, 'low')
            if a.typ[4] == b.typ[4] and (a.typ[4] or a.typ[2] == b.typ[2]):
                t = a.typ
            else:
                t = ('poff', a.typ[1], a.typ[2], a.typ[3] or b.typ[3], True)
                a = E(self._poff_to_bytes(a), t, 'low')
                b = E(self._poff_to_bytes(b), t, 'low')
        else:
            t = a.typ
            b = self.cast(b, t)
        return E(f'if {c.code} {{ {a.code} }} else {{ {b.code} }}', t, 'low', a.const and b.const and c.const)

    def x_Assignment(self, n):
        # `(p += s)` as an operand (avg_intrin_sse2.c loads row after row this
        # way): a block that advances the pointer and yields its new value.
        lhs = self.expr(n.lvalue)
        if n.op in ('+=', '-=') and lhs.typ[0] in ('ptr', 'poff') and isinstance(n.lvalue, c_ast.ID):
            p = self.ptr_offset(lhs, self.as_int(self.expr(n.rvalue)), n.op == '-=')
            return E(f'{{ {lhs.code} = {p.code}; {lhs.code} }}', lhs.typ, 'atom')
        raise Unsupported(f'assignment inside an expression at {n.coord}')

    def x_FuncCall(self, n):
        args = n.args.exprs if n.args else []
        if isinstance(n.name, c_ast.ID):
            name = n.name.name
            if name in self.macros:
                mac = self.macros[name]
                if name in ('mm_storelu', 'mm_storehu'):
                    if self.closure_mode:
                        d = self.expr(args[0])
                        v = self.expr(args[1])
                        if d.typ[0] == 'dptr':
                            _, bid, _, _, isb, di_var = d.typ
                            base_e = self._poff_ptr_expr(bid, 'di', False)
                            orig_inner = self.closure_bases[bid][1][1]
                            meth = 'byte_offset' if (isb and elem_size(orig_inner) != 1) else 'offset'
                            pe = f'(*{base_e}).{meth}(o)'
                            op = self._reg_op(('macro_dptr', name, bid, isb),
                                              'impl Fn(isize, isize, __m128i)',
                                              f'|di, o, v| unsafe {{ {name}!({pe}, v) }}')
                            return E(f'{op}({di_var}, {d.code}, {v.code})', ('void',), 'postfix')
                        if d.typ[0] in ('poff', 'poff2'):
                            val_code = (f'_mm_cvtsi128_si64({v.code})' if name == 'mm_storelu'
                                        else f'_mm_cvtsi128_si64(_mm_srli_si128::<8>({v.code}))')
                            d64 = (E(d.code, ('poff', d.typ[1], ('int', 'i64'), False, d.typ[4]), 'low', d.const)
                                   if d.typ[0] == 'poff'
                                   else E(d.code, ('poff2', d.typ[1], d.typ[2], ('int', 'i64'), False, d.typ[5]), 'low', d.const))
                            return E(self._closure_write(d64, val_code, '=', unaligned=True), ('void',), 'postfix')
                        raise _ClosureBail(f'{name} non-poff dst')
                    self.used_unsafe = True
                arg_es = [self.expr(a) for a in args]
                if self.closure_mode and any(e.code.startswith('_op') for e in arg_es):
                    raise _ClosureBail(f'macro {name} with closure op arg')
                parts = [e.code for e in arg_es] + list(mac.get('implicit', []))
                rt = ftype_parse(mac['type']) if isinstance(mac, dict) and 'type' in mac else ('void',)
                return E(f'{name}!({", ".join(parts)})', rt, 'postfix')
            if name == 'CONVERT_TO_SHORTPTR':
                # aom_ports/mem.h: ((uint16_t *)(((uintptr_t)(x)) << 1))
                x = self.expr(args[0])
                if self.closure_mode:
                    if x.typ[0] == 'poff' and (x.code == '0_isize' or elem_size(x.typ[2]) == 1):
                        base_id = x.typ[1]
                        dkey = ('shortptr', base_id)
                        if dkey not in self.closure_derived_map:
                            shim_expr, _, _ = self.closure_bases[base_id]
                            dbid = f'_b_{len(self.closure_bases)}'
                            self.closure_shim_setup.append(f'let {dbid}: *mut u16 = ({shim_expr}.addr() << 1) as *mut u16;')
                            self.closure_bases[dbid] = (dbid, ('int', 'u16'), False)
                            self.closure_derived_map[dkey] = dbid
                        return E(x.code, ('poff', self.closure_derived_map[dkey], ('int', 'u16'), False, False), 'atom' if x.code == '0_isize' else 'low', x.const)
                    raise _ClosureBail('CONVERT_TO_SHORTPTR on non-zero poff')
                return E(f'({x.at("postfix")}.addr() << 1) as *mut u16', ('ptr', ('int', 'u16'), False), 'as')
            if name == 'CONVERT_TO_BYTEPTR':
                x = self.expr(args[0])
                if self.closure_mode:
                    if x.typ[0] == 'poff' and x.code == '0_isize':
                        base_id = x.typ[1]
                        dkey = ('byteptr', base_id)
                        if dkey not in self.closure_derived_map:
                            shim_expr, _, _ = self.closure_bases[base_id]
                            dbid = f'_b_{len(self.closure_bases)}'
                            self.closure_shim_setup.append(f'let {dbid}: *mut u8 = ({shim_expr}.addr() >> 1) as *mut u8;')
                            self.closure_bases[dbid] = (dbid, ('int', 'u8'), False)
                            self.closure_derived_map[dkey] = dbid
                        return E('0_isize', ('poff', self.closure_derived_map[dkey], ('int', 'u8'), False, False), 'atom', const=True)
                    raise _ClosureBail('CONVERT_TO_BYTEPTR on non-zero poff')
                return E(f'({x.at("postfix")}.addr() >> 1) as *mut u8', ('ptr', ('int', 'u8'), False), 'as')
            if name == '_MM_SHUFFLE':
                # xmmintrin.h: (((z) << 6) | ((y) << 4) | ((x) << 2) | (w))
                z, y, x, w = (self.as_int(self.expr(a)) for a in args)
                return E(f'(({z.code}) << 6) | (({y.code}) << 4) | (({x.code}) << 2) | ({w.code})', ('lit',), '|', True)
            if name in ('LIKELY', 'UNLIKELY'):
                # aom_dsp/aom_dsp_common.h: __builtin_expect(v, 1), a hint only.
                return self.expr(args[0])
            if name in ('memcpy', 'memset'):
                if self.closure_mode:
                    if name == 'memcpy':
                        def _unwrap_addr_local(an):
                            u = an
                            while isinstance(u, c_ast.Cast):
                                u = u.expr
                            if isinstance(u, c_ast.UnaryOp) and u.op == '&' and isinstance(u.expr, c_ast.ID):
                                vt = self.lookup(u.expr.name)
                                if vt[0] in ('int', 'float', 'vec') and elem_size(vt) is not None:
                                    return u.expr.name, vt
                            return None, None
                        def _const_bytes(nn):
                            if isinstance(nn, c_ast.Constant) and nn.value.rstrip('uUlL').isdigit():
                                return int(nn.value.rstrip('uUlL'))
                            if isinstance(nn, c_ast.UnaryOp) and nn.op == 'sizeof':
                                st = self.ctype(nn.expr.type) if isinstance(nn.expr, c_ast.Typename) else self.expr(nn.expr).typ
                                return elem_size(st)
                            return None
                        nb = _const_bytes(args[2])
                        dn, dt = _unwrap_addr_local(args[0])
                        if dn is not None and nb == elem_size(dt):
                            src_e = self.expr(args[1])
                            if src_e.typ[0] in ('arr', 'slice'):
                                src_e = self.decay(src_e)
                            if src_e.typ[0] in ('poff', 'poff2'):
                                src_c = self._cast_poff(src_e, ('ptr', dt, True))
                                rd_e = self._closure_read(src_c, unaligned=True)
                                return E(f'{rename(dn)} = {rd_e.code}', ('void',), 'low')
                        sn, st = _unwrap_addr_local(args[1])
                        if sn is not None and nb == elem_size(st):
                            dst_e = self.expr(args[0])
                            if dst_e.typ[0] in ('arr', 'slice'):
                                dst_e = self.decay(dst_e)
                            if dst_e.typ[0] in ('poff', 'poff2'):
                                dst_c = self._cast_poff(dst_e, ('ptr', st, False))
                                return E(self._closure_write(dst_c, rename(sn), '=', unaligned=True), ('void',), 'low')
                    d, x, n_ = (self.expr(a) for a in args)
                    if d.typ[0] in ('arr', 'slice'):
                        d = self.decay(d)
                    if d.typ[0] != 'poff':
                        raise _ClosureBail(f'{name} non-poff dst')
                    n_code = self.cast(self.as_int(n_), ('int', 'usize')).code
                    _, dbid, _, _, dbytes = d.typ
                    dptr = self._poff_ptr_expr(dbid, 'o', dbytes, ('ptr', ('int', 'u8'), False), infer_ok=True)
                    if name == 'memset':
                        v_code = self.cast(self.as_int(x), ('int', 'u8')).code
                        se_d, oelem_d, sc_d = self.closure_bases[dbid]
                        use_b_d = dbytes and elem_size(oelem_d) != 1
                        m_clos = f'_wbytes({se_d})' if (not use_b_d and not sc_d) else f'|o, v, n| unsafe {{ core::ptr::write_bytes({dptr}, v, n) }}'
                        op = self._reg_op(('memset', dbid, dbytes), 'impl Fn(isize, u8, usize)', m_clos,
                                          desc=('memset', dbid, dbytes))
                        return E(f'{op}({d.code}, {v_code}, {n_code})', ('void',), 'postfix')
                    if x.typ[0] in ('arr', 'slice'):
                        x = self.decay(x)
                    if x.typ[0] != 'poff':
                        raise _ClosureBail('memcpy non-poff src')
                    _, sbid, _, _, sbytes = x.typ
                    sptr = self._poff_ptr_expr(sbid, 'so', sbytes, ('ptr', ('int', 'u8'), True), infer_ok=True)
                    dptr2 = self._poff_ptr_expr(dbid, 'do_', dbytes, ('ptr', ('int', 'u8'), False), infer_ok=True)
                    op = self._reg_op(('memcpy', dbid, dbytes, sbid, sbytes), 'impl Fn(isize, isize, usize)',
                                      f'|do_, so, n| unsafe {{ core::ptr::copy_nonoverlapping({sptr}, {dptr2}, n) }}')
                    return E(f'{op}({d.code}, {x.code}, {n_code})', ('void',), 'postfix')
                self.used_unsafe = True
                d, x, n_ = (self.expr(a) for a in args)
                if d.typ[0] in ('arr', 'slice'):
                    d = self.decay(d)
                if name == 'memset':
                    return E(f'core::ptr::write_bytes({d.at("as")} as *mut u8, {self.cast(self.as_int(x), ("int", "u8")).code}, '
                             f'{self.cast(self.as_int(n_), ("int", "usize")).code})', ('void',), 'postfix')
                if x.typ[0] in ('arr', 'slice'):
                    x = self.decay(x)
                return E(f'core::ptr::copy_nonoverlapping({x.at("as")} as *const u8, {d.at("as")} as *mut u8, '
                         f'{self.cast(self.as_int(n_), ("int", "usize")).code})', ('void',), 'postfix')
            if name == 'static_assert':
                return E(f'const _: () = assert!({self.boolean(self.expr(args[0])).code})', ('void',), 'low')
            if name == 'assert':
                a0 = args[0]
                if isinstance(a0, c_ast.BinaryOp) and a0.op == '&&' and isinstance(a0.right, c_ast.Constant) \
                        and a0.right.type == 'string':
                    return E(f'debug_assert!({self.boolean(self.expr(a0.left)).code}, {a0.right.value})',
                             ('void',), 'postfix')
                return E(f'debug_assert!({self.boolean(self.expr(a0)).code})', ('void',), 'postfix')
            if name in INTRIN and name not in self.funcs:
                return self.intrinsic(name, args, n)
            target = self.lookup(name)
            if target[0] == 'fn':
                if name in ('LoadUnaligned16', 'xx_loadu_128', 'xx_load_128', 'yy_loadu_256', 'yy_load_256') and len(args) == 1:
                    safe_load = self.try_safe_table_load(name, args[0])
                    if safe_load is not None:
                        return safe_load
                if name == 'cospi_arr' and len(args) == 1:
                    a0 = self.cast(self.as_int(self.expr(args[0])), ('int', 'i32'))
                    return E(f'cospi_slice({a0.code})', ('slice', ('int', 'i32'), True, '64'), 'postfix')
                if name == 'sinpi_arr' and len(args) == 1:
                    a0 = self.cast(self.as_int(self.expr(args[0])), ('int', 'i32'))
                    return E(f'sinpi_slice({a0.code})', ('slice', ('int', 'i32'), True, '5'), 'postfix')
                if name == 'get_flip_cfg' and len(args) == 3:
                    pl_ud = self.place_from_addr(args[1])
                    pl_lr = self.place_from_addr(args[2])
                    if pl_ud is not None and pl_lr is not None and pl_ud.typ == ('int', 'i32') and pl_lr.typ == ('int', 'i32'):
                        a0 = self.cast(self.as_int(self.expr(args[0])), target[2][0][1])
                        return E(f'{{ let (_ud, _lr) = crate::av1::common::av1_txfm::flip_cfg({a0.code}); {pl_ud.code} = _ud; {pl_lr.code} = _lr; }}', ('void',), 'atom')
                if name in ('get_eobx_eoby_scan_default', 'get_eobx_eoby_scan_h_identity', 'get_eobx_eoby_scan_v_identity') and len(args) == 4:
                    pl_x = self.place_from_addr(args[0])
                    pl_y = self.place_from_addr(args[1])
                    if pl_x is not None and pl_y is not None and pl_x.typ == ('int', 'i32') and pl_y.typ == ('int', 'i32'):
                        a2 = self.cast(self.as_int(self.expr(args[2])), ('int', 'u8'))
                        a3 = self.cast(self.as_int(self.expr(args[3])), ('int', 'i32'))
                        return E(f'{{ let (_ex, _ey) = crate::simd::av1__common__x86__av1_inv_txfm_ssse3::{name}_val({a2.code}, {a3.code}); {pl_x.code} = _ex; {pl_y.code} = _ey; }}', ('void',), 'atom')
                if name in ('xx_storel_64', 'xx_storel_32', 'Store4', 'StoreLo8') and len(args) == 2:
                    pl_d = self.place_from_addr(args[0])
                    if pl_d is not None and pl_d.typ[0] == 'int':
                        if name in ('xx_storel_64', 'StoreLo8') and pl_d.typ[1] in ('i64', 'u64'):
                            v = self.expr(args[1])
                            rhs = f'_mm_cvtsi128_si64({v.code})'
                            if pl_d.typ[1] != 'i64':
                                rhs = f'{rhs} as {pl_d.typ[1]}'
                            return E(f'{{ {pl_d.code} = {rhs}; }}', ('void',), 'atom')
                        if name in ('xx_storel_32', 'Store4') and pl_d.typ[1] in ('i32', 'u32'):
                            v = self.expr(args[1])
                            rhs = f'_mm_cvtsi128_si32({v.code})'
                            if pl_d.typ[1] != 'i32':
                                rhs = f'{rhs} as {pl_d.typ[1]}'
                            return E(f'{{ {pl_d.code} = {rhs}; }}', ('void',), 'atom')
                if self.closure_mode:
                    _hl_loads = {
                        'xx_loadu_128': (('vec', '__m128i'), True, None),
                        'xx_load_128': (('vec', '__m128i'), False, None),
                        'LoadUnaligned16': (('vec', '__m128i'), True, None),
                        'yy_loadu_256': (('vec', '__m256i'), True, None),
                        'yy_load_256': (('vec', '__m256i'), False, None),
                        'xx_loadl_64': (('int', 'i64'), True, '_mm_cvtsi64_si128'),
                        'LoadLo8': (('int', 'i64'), True, '_mm_cvtsi64_si128'),
                        'xx_loadl_32': (('int', 'i32'), True, '_mm_cvtsi32_si128'),
                        'Load4': (('int', 'i32'), True, '_mm_cvtsi32_si128'),
                    }
                    _hl_stores = {
                        'xx_storeu_128': (('vec', '__m128i'), True, None),
                        'xx_store_128': (('vec', '__m128i'), False, None),
                        'StoreUnaligned16': (('vec', '__m128i'), True, None),
                        'yy_storeu_256': (('vec', '__m256i'), True, None),
                        'yy_store_256': (('vec', '__m256i'), False, None),
                        'xx_storel_64': (('int', 'i64'), True, '_mm_cvtsi128_si64'),
                        'StoreLo8': (('int', 'i64'), True, '_mm_cvtsi128_si64'),
                        'xx_storel_32': (('int', 'i32'), True, '_mm_cvtsi128_si32'),
                        'Store4': (('int', 'i32'), True, '_mm_cvtsi128_si32'),
                    }
                    if name in _hl_loads and len(args) == 1:
                        p = self._try_poff_arg(args[0])
                        if p is not None:
                            elem_t, unal, wrap_fn = _hl_loads[name]
                            pc = (E(p.code, ('poff', p.typ[1], elem_t, True, p.typ[4]), 'low', p.const)
                                  if p.typ[0] == 'poff'
                                  else E(p.code, ('poff2', p.typ[1], p.typ[2], elem_t, True, p.typ[5]), 'low', p.const))
                            re_e = self._closure_read(pc, unaligned=unal)
                            if wrap_fn:
                                return E(f'{wrap_fn}({re_e.code})', ('vec', '__m128i'), 'postfix')
                            return re_e
                    if name in _hl_stores and len(args) == 2:
                        p = self._try_poff_arg(args[0])
                        if p is not None:
                            v = self.expr(args[1])
                            elem_t, unal, wrap_fn = _hl_stores[name]
                            pc = (E(p.code, ('poff', p.typ[1], elem_t, False, p.typ[4]), 'low', p.const)
                                  if p.typ[0] == 'poff'
                                  else E(p.code, ('poff2', p.typ[1], p.typ[2], elem_t, False, p.typ[5]), 'low', p.const))
                            vc = f'{wrap_fn}({v.code})' if wrap_fn else v.code
                            return E(self._closure_write(pc, vc, '=', unaligned=unal), ('void',), 'postfix')
                if name == 'flip_buf_sse2' and len(args) == 3 and self.closure_mode:
                    def _flip_arg(arg_n):
                        p = self._try_poff_arg(arg_n)
                        if p is not None:
                            return ('poff', p)
                        ua = arg_n
                        while isinstance(ua, c_ast.Cast):
                            ua = ua.expr
                        if isinstance(ua, c_ast.BinaryOp) and ua.op == '+':
                            saved_s = (list(self.closure_ops), dict(self.closure_op_map), dict(self.closure_bases),
                                       list(self.closure_shim_setup), dict(self.closure_derived_map))
                            try:
                                ba = self.expr(ua.left)
                                oa = self.cast(self.as_int(self.expr(ua.right)), ('int', 'isize'))
                                if ba.typ[0] in ('arr', 'slice') and ba.typ[1] == ('vec', '__m128i'):
                                    return ('arr', ba.code, oa.code)
                            except Exception:
                                self.closure_ops, self.closure_op_map, self.closure_bases, self.closure_shim_setup, self.closure_derived_map = saved_s
                        saved_s = (list(self.closure_ops), dict(self.closure_op_map), dict(self.closure_bases),
                                   list(self.closure_shim_setup), dict(self.closure_derived_map))
                        try:
                            ba = self.expr(ua)
                            if ba.typ[0] in ('arr', 'slice') and ba.typ[1] == ('vec', '__m128i'):
                                return ('arr', ba.code, '0_isize')
                        except Exception:
                            self.closure_ops, self.closure_op_map, self.closure_bases, self.closure_shim_setup, self.closure_derived_map = saved_s
                        return None
                    in_f = _flip_arg(args[0])
                    out_f = _flip_arg(args[1])
                    if in_f is not None and out_f is not None:
                        sz_e = self.cast(self.as_int(self.expr(args[2])), ('int', 'isize'))
                        if in_f[0] == 'poff':
                            in_p = in_f[1]
                            in_v = (E(f'({in_p.code}) + _fi', ('poff', in_p.typ[1], ('vec', '__m128i'), True, in_p.typ[4]), 'low')
                                    if in_p.typ[0] == 'poff'
                                    else E(f'({in_p.code}.0, ({in_p.code}.1) + _fi)', ('poff2', in_p.typ[1], in_p.typ[2], ('vec', '__m128i'), True, in_p.typ[5]), 'low'))
                            rd_code = self._closure_read(in_v, unaligned=False).code
                        else:
                            _, arr_c, off_c = in_f
                            idx_c = '_fi as usize' if off_c == '0_isize' else f'(({off_c}) + _fi) as usize'
                            rd_code = f'{arr_c}[{idx_c}]'
                        if out_f[0] == 'poff':
                            out_p = out_f[1]
                            out_v = (E(f'({out_p.code}) + _fsz - _fi - 1', ('poff', out_p.typ[1], ('vec', '__m128i'), False, out_p.typ[4]), 'low')
                                     if out_p.typ[0] == 'poff'
                                     else E(f'({out_p.code}.0, ({out_p.code}.1) + _fsz - _fi - 1)', ('poff2', out_p.typ[1], out_p.typ[2], ('vec', '__m128i'), False, out_p.typ[5]), 'low'))
                            wr_s = self._closure_write(out_v, rd_code, '=', unaligned=False)
                        else:
                            _, arr_c, off_c = out_f
                            idx_c = '(_fsz - _fi - 1) as usize' if off_c == '0_isize' else f'(({off_c}) + _fsz - _fi - 1) as usize'
                            wr_s = f'{arr_c}[{idx_c}] = {rd_code}'
                        return E(f'{{ let _fsz = {sz_e.code}; for _fi in 0.._fsz {{ {wr_s}; }} }}', ('void',), 'atom')
                if self.closure_mode:
                    btwin = self._try_body_twin_expr(n)
                    if btwin is not None:
                        return btwin
                twin = self.try_core_twin_expr(n)
                if twin is not None:
                    return twin
                if self.closure_mode and (name not in self.safe_callees or any(p[1][0] == 'ptr' for p in target[2])):
                    return self._closure_call_unsafe(name, target, args)
                if name not in self.safe_callees:
                    self.used_unsafe = True
                return self.call(name, target, args)
            if target[0] == 'fnptr':
                sig = self.fnptrs[target[1]]
                if self.closure_mode:
                    if name in self.globals and not any(name in sc for sc in self.scopes):
                        return self._closure_call_unsafe(f'{rename(name)}.unwrap()', sig, args)
                    return self._closure_call_unsafe(target[1], sig, args, fnptr_e=E(rename(name), target))
                self.used_unsafe = True
                return self.call(f'{rename(name)}.unwrap()', sig, args)
            raise Unsupported(f'call of {name}: {target}')
        callee = self.expr(n.name)
        if callee.typ[0] == 'fnptr':
            sig = self.fnptrs[callee.typ[1]]
            if self.closure_mode:
                return self._closure_call_unsafe(callee.typ[1], sig, args, fnptr_e=callee)
            self.used_unsafe = True
            return self.call(f'{callee.at("postfix")}.unwrap()', sig, args)
        raise Unsupported(f'call through {callee.typ}')

    def call(self, code, sig, args):
        _, ret, params, _ = sig
        if len(params) != len(args):
            raise Unsupported(f'{code}: {len(args)} arguments for {len(params)} parameters')
        parts = [self.cast(self.as_int(self.expr(a)) if is_int(p[1]) else self.expr(a), p[1]).code
                 for a, p in zip(args, params)]
        return E(f'{code}({", ".join(parts)})', ret, 'postfix')

    def try_safe_table_load(self, name, arg):
        """Convert vector loads from a known static/local integer array (`[u8|i8|u16|i16|u32|i32; N]`)
        into safe `_mm[256]_setr_epi(8|16|32)(...)`, which LLVM folds into a single aligned load.
        Only applied inside safe / outlined contexts (`not self.allow_outline`) and only with
        constant offsets so zero runtime bounds checks are added."""
        if self.allow_outline:
            return None
        is_256 = name.startswith('_mm256') or name.startswith('yy_')
        nbytes = 32 if is_256 else 16
        inner = arg
        while isinstance(inner, c_ast.Cast):
            inner = inner.expr
        base_node, off_expr = None, None
        if isinstance(inner, c_ast.BinaryOp) and inner.op == '+':
            base_node, off_expr = inner.left, inner.right
        elif isinstance(inner, c_ast.UnaryOp) and inner.op == '&' and isinstance(inner.expr, c_ast.ArrayRef):
            base_node, off_expr = inner.expr.name, inner.expr.subscript
        else:
            base_node, off_expr = inner, None
        saved_u = self.used_unsafe
        self.used_unsafe = False
        try:
            base = self.expr(base_node)
        except Exception:
            self.used_unsafe = saved_u
            return None
        elem_info = {
            ('int', 'u8'): (1, 'epi8', ' as i8'),
            ('int', 'i8'): (1, 'epi8', ''),
            ('int', 'u16'): (2, 'epi16', ' as i16'),
            ('int', 'i16'): (2, 'epi16', ''),
            ('int', 'u32'): (4, 'epi32', ' as i32'),
            ('int', 'i32'): (4, 'epi32', ''),
            ('float', 'f32'): (4, 'ps', ''),
        }
        if self.used_unsafe or base.typ[0] != 'arr' or base.typ[1] not in elem_info:
            self.used_unsafe = saved_u
            return None
        is_ps = name.endswith('_ps')
        if is_ps != (base.typ[1] == ('float', 'f32')):
            self.used_unsafe = saved_u
            return None
        ebytes, suffix, cast_s = elem_info[base.typ[1]]
        count = nbytes // ebytes
        arr_len = int(base.typ[2]) if base.typ[2] is not None and base.typ[2].isdigit() else None
        if off_expr is None:
            if arr_len is not None and count > arr_len:
                self.used_unsafe = saved_u
                return None
            base_off = 0
        else:
            off = self.as_int(self.expr(off_expr))
            if self.used_unsafe or not (off.typ[0] == 'lit' and off.code.isdigit()):
                self.used_unsafe = saved_u
                return None
            base_off = int(off.code)
            if arr_len is not None and base_off + count > arr_len:
                self.used_unsafe = saved_u
                return None
        self.used_unsafe = saved_u
        fn = f'_mm256_setr_{suffix}' if is_256 else f'_mm_setr_{suffix}'
        ret = (('vec', '__m256') if is_256 else ('vec', '__m128')) if is_ps else (('vec', '__m256i') if is_256 else ('vec', '__m128i'))
        if '[' in base.code:
            elems = [f'_a[{base_off + k}]{cast_s}' for k in range(count)]
            return E(f'{{ let _a = &{base.at("postfix")}; {fn}({", ".join(elems)}) }}', ret, 'atom')
        elems = [f'{base.at("postfix")}[{base_off + k}]{cast_s}' for k in range(count)]
        return E(f'{fn}({", ".join(elems)})', ret, 'postfix')

    def intrinsic(self, name, args, n):
        if name in ('_mm_load_si128', '_mm_loadu_si128', '_mm256_load_si256', '_mm256_loadu_si256', '_mm_loadu_ps', '_mm256_loadu_ps') and len(args) == 1:
            safe_load = self.try_safe_table_load(name, args[0])
            if safe_load is not None:
                return safe_load
        if name in PTR_INTRINS:
            if name == '_mm_storel_epi64' and len(args) == 2:
                pl_d = self.place_from_addr(args[0])
                if pl_d is not None and pl_d.typ[0] == 'int' and pl_d.typ[1] in ('i64', 'u64'):
                    v = self.expr(args[1])
                    rhs = f'_mm_cvtsi128_si64({v.code})'
                    if pl_d.typ[1] != 'i64':
                        rhs = f'{rhs} as {pl_d.typ[1]}'
                    return E(f'{{ {pl_d.code} = {rhs}; }}', ('void',), 'atom')
            if self.closure_mode:
                _in_loads = {
                    '_mm_loadu_si128': (('vec', '__m128i'), True, None),
                    '_mm_load_si128': (('vec', '__m128i'), False, None),
                    '_mm256_loadu_si256': (('vec', '__m256i'), True, None),
                    '_mm256_load_si256': (('vec', '__m256i'), False, None),
                    '_mm_loadu_ps': (('vec', '__m128'), True, None),
                    '_mm256_loadu_ps': (('vec', '__m256'), True, None),
                    '_mm_loadl_epi64': (('int', 'i64'), True, '_mm_cvtsi64_si128'),
                }
                _in_stores = {
                    '_mm_storeu_si128': (('vec', '__m128i'), True, None),
                    '_mm_store_si128': (('vec', '__m128i'), False, None),
                    '_mm256_storeu_si256': (('vec', '__m256i'), True, None),
                    '_mm256_store_si256': (('vec', '__m256i'), False, None),
                    '_mm_storeu_ps': (('vec', '__m128'), True, None),
                    '_mm256_storeu_ps': (('vec', '__m256'), True, None),
                    '_mm_storel_epi64': (('int', 'i64'), True, '_mm_cvtsi128_si64'),
                }
                if name in _in_loads and len(args) == 1:
                    elem_t, unal, wrap_fn = _in_loads[name]
                    if wrap_fn is None:
                        ua_l = args[0]
                        if isinstance(ua_l, c_ast.ID):
                            re_l = self._try_expr_no_bail(ua_l)
                            if re_l is not None and re_l.typ[0] == 'ref' and re_l.typ[1] == elem_t:
                                return E(f'*{re_l.code}', elem_t, 'unary')
                    p = self._try_poff_arg(args[0])
                    if p is not None:
                        pc = (E(p.code, ('poff', p.typ[1], elem_t, True, p.typ[4]), 'low', p.const)
                              if p.typ[0] == 'poff'
                              else E(p.code, ('poff2', p.typ[1], p.typ[2], elem_t, True, p.typ[5]), 'low', p.const))
                        re_e = self._closure_read(pc, unaligned=unal)
                        if wrap_fn:
                            return E(f'{wrap_fn}({re_e.code})', ('vec', '__m128i'), 'postfix')
                        return re_e
                    dp = self._try_expr_no_bail(args[0])
                    if dp is not None and dp.typ[0] == 'dptr':
                        _, bid, _, _, isb, di_var = dp.typ
                        orig_inner = self.closure_bases[bid][1][1]
                        use_b = isb and elem_size(orig_inner) != 1
                        se_d, el_d, sc_d = self.closure_bases[bid]
                        pa_d = se_d if sc_d else f'{se_d}.cast_const()'
                        if unal and not use_b and el_d[0] == 'ptr' and el_d[2]:
                            rt = rust_type(elem_t)
                            op_fn = self._reg_op(('dptr_read', bid, rt, False, True),
                                                 f'impl Fn(isize, isize) -> {rt}', f'_drdu({pa_d})',
                                                 desc=('dptr_read', bid, elem_t, False, True))
                            code_r = f'{op_fn}({di_var}, {dp.code})'
                            if wrap_fn:
                                return E(f'{wrap_fn}({code_r})', ('vec', '__m128i'), 'postfix')
                            return E(code_r, elem_t, 'postfix')
                if name in _in_stores and len(args) == 2:
                    elem_t, unal, wrap_fn = _in_stores[name]
                    if wrap_fn is None and isinstance(args[0], c_ast.ID):
                        re_s = self._try_expr_no_bail(args[0])
                        if re_s is not None and re_s.typ[0] == 'ref' and not re_s.typ[2] and re_s.typ[1] == elem_t:
                            v = self.expr(args[1])
                            return E(f'*{re_s.code} = {v.code}', ('void',), 'low')
                    p = self._try_poff_arg(args[0])
                    if p is not None:
                        v = self.expr(args[1])
                        pc = (E(p.code, ('poff', p.typ[1], elem_t, False, p.typ[4]), 'low', p.const)
                              if p.typ[0] == 'poff'
                              else E(p.code, ('poff2', p.typ[1], p.typ[2], elem_t, False, p.typ[5]), 'low', p.const))
                        vc = f'{wrap_fn}({v.code})' if wrap_fn else v.code
                        return E(self._closure_write(pc, vc, '=', unaligned=unal), ('void',), 'postfix')
                    dp = self._try_expr_no_bail(args[0])
                    if dp is not None and dp.typ[0] == 'dptr':
                        _, bid, _, _, isb, di_var = dp.typ
                        orig_inner = self.closure_bases[bid][1][1]
                        use_b = isb and elem_size(orig_inner) != 1
                        se_d, el_d, sc_d = self.closure_bases[bid]
                        pa_d = se_d if sc_d else f'{se_d}.cast_const()'
                        if unal and not use_b and el_d[0] == 'ptr' and not el_d[2]:
                            v = self.expr(args[1])
                            vc = f'{wrap_fn}({v.code})' if wrap_fn else v.code
                            rt = rust_type(elem_t)
                            op_fn = self._reg_op(('dptr_write', '=', bid, rt, False, True),
                                                 f'impl Fn(isize, isize, {rt})', f'_dwru({pa_d})',
                                                 desc=('dptr_write', '=', bid, elem_t, False, True))
                            return E(f'{op_fn}({di_var}, {dp.code}, {vc})', ('void',), 'postfix')
                if name == '_mm_loadh_pi':
                    a = self.cast(self.expr(args[0]), ('vec', '__m128'))
                    p = self.expr(args[1])
                    if p.typ[0] != 'poff':
                        raise _ClosureBail('_mm_loadh_pi non-poff')
                    _, base_id, _, _, is_bytes = p.typ
                    ptr_e = self._poff_ptr_expr(base_id, 'o', is_bytes, ('ptr', ('float', 'f64'), True), infer_ok=True)
                    op = self._reg_op(('intrin', name, base_id, is_bytes),
                                      'impl Fn(__m128, isize) -> __m128',
                                      f'|a, o| unsafe {{ _mm_castpd_ps(_mm_loadh_pd(_mm_castps_pd(a), &core::ptr::read_unaligned({ptr_e}))) }}')
                    return E(f'{op}({a.code}, {p.code})', ('vec', '__m128'), 'postfix')
                info = INTRIN[name]
                es = [self.expr(a) for a in args]
                if info['macro']:
                    imm = self.as_int(es[-1])
                    if not imm.const:
                        raise _ClosureBail(f'{name}: non-const imm')
                    imm_code = imm.code if imm.prec == PREC['atom'] else f'{{ {imm.code} }}'
                    ret = MACRO_RET.get(name) or (('vec', '__m256i') if name.startswith('_mm256') else ('vec', '__m128i'))
                    key_parts = ['intrin_m', name, imm_code]
                    fn_types, cparams, cargs, bargs = [], [], [], []
                    for idx_i, e in enumerate(es[:-1]):
                        if e.typ[0] == 'arr':
                            e = self.decay(e)
                        if e.typ[0] == 'poff':
                            _, bid, _, _, isb = e.typ
                            on = f'o{idx_i}'
                            key_parts.append(('poff', bid, isb))
                            fn_types.append('isize')
                            cparams.append(on)
                            bargs.append(e.code)
                            cargs.append(self._poff_ptr_expr(bid, on, isb, ('ptr', ('int', 'i32'), True), infer_ok=True))
                        else:
                            ve = self.cast(self.as_int(e), ('int', 'i32')) if is_int(e.typ) else e
                            vn = f'a{idx_i}'
                            key_parts.append(('val', rust_type(ve.typ)))
                            fn_types.append(rust_type(ve.typ))
                            cparams.append(vn)
                            bargs.append(ve.code)
                            cargs.append(vn)
                    ret_s = '' if ret[0] == 'void' else f' -> {rust_type(ret)}'
                    im_ty = f'impl Fn({", ".join(fn_types)}){ret_s}'
                    im_clos = f'|{", ".join(cparams)}| unsafe {{ {name}::<{imm_code}>({", ".join(cargs)}) }}'
                    im_desc = (('passthrough', tuple(key_parts), im_ty, im_clos)
                               if all(kp[0] != 'poff' or kp[1].startswith('_g_') for kp in key_parts[3:]) else None)
                    op = self._reg_op(tuple(key_parts), im_ty, im_clos, desc=im_desc)
                    return E(f'{op}({", ".join(bargs)})', ret, 'postfix')
                params = info['params']
                if len(params) != len(es):
                    raise _ClosureBail(f'{name}: arg count')
                ret = self.intrin_type(name, info['ret'])
                key_parts = ['intrin', name]
                fn_types, cparams, cargs, bargs = [], [], [], []
                for idx_i, (e, p) in enumerate(zip(es, params)):
                    pt = self.intrin_param(name, p)
                    if pt[0] == 'ptr':
                        if e.typ[0] in ('arr', 'slice'):
                            e = self.decay(e)
                        if e.typ[0] in ('ptab', 'sptr', 'sptr_arr', 'dptr'):
                            if e.typ[0] == 'ptab':
                                _, tab_expr, elem_t, is_c, ti_var = e.typ
                                tn, on = f'ti{idx_i}', f'o{idx_i}'
                                key_parts.append(('ptab', tab_expr, rust_type(pt)))
                                fn_types.extend(['usize', 'isize'])
                                cparams.extend([tn, on])
                                bargs.extend([ti_var, e.code])
                                pe = f'{tab_expr}[{tn}].offset({on})'
                            elif e.typ[0] == 'dptr':
                                _, bid, elem_t, is_c, isb, di_var = e.typ
                                dn, on = f'di{idx_i}', f'o{idx_i}'
                                key_parts.append(('dptr', bid, isb, rust_type(pt)))
                                fn_types.extend(['isize', 'isize'])
                                cparams.extend([dn, on])
                                bargs.extend([di_var, e.code])
                                base_e = self._poff_ptr_expr(bid, dn, False)
                                orig_inner = self.closure_bases[bid][1][1]
                                meth = 'byte_offset' if (isb and elem_size(orig_inner) != 1) else 'offset'
                                pe = f'(*{base_e}).{meth}({on})'
                            elif e.typ[0] == 'sptr_arr':
                                _, bid, fname, elem_t, is_c, isb, si_var = e.typ
                                sn, on = f'si{idx_i}', f'o{idx_i}'
                                key_parts.append(('sptr_arr', bid, fname, isb, rust_type(pt)))
                                fn_types.extend(['usize', 'isize'])
                                cparams.extend([sn, on])
                                bargs.extend([si_var, e.code])
                                pe = f'(*{self._poff_ptr_expr(bid, "0", isb)}).{fname}[{sn}].offset({on})'
                            else:
                                _, bid, fname, elem_t, is_c, isb = e.typ
                                on = f'o{idx_i}'
                                key_parts.append(('sptr', bid, fname, isb, rust_type(pt)))
                                fn_types.append('isize')
                                cparams.append(on)
                                bargs.append(e.code)
                                pe = f'(*{self._poff_ptr_expr(bid, "0", isb)}).{fname}.offset({on})'
                            if pt != ('ptr', elem_t, is_c):
                                pe = f'{pe} as {rust_type(pt)}' if name in RUST_REF else f'{pe} as {"*const _" if pt[2] else "*mut _"}'
                            cargs.append(f'&core::ptr::read_unaligned({pe})' if name in RUST_REF else pe)
                            continue
                        if e.typ[0] == 'poffn':
                            _, bases, _, _, isb, sa_var = e.typ
                            pn = f'p{idx_i}'
                            key_parts.append(('poffn', bases, isb, rust_type(pt)))
                            if sa_var is not None:
                                sn = f'si{idx_i}'
                                fn_types.extend(['(u8, isize)', 'usize'])
                                cparams.extend([pn, sn])
                                bargs.extend([e.code, sa_var])
                                ptr_e = self._poffn_ptr_expr(bases, f'{pn}.0', f'{pn}.1', isb, pt, sa_si_var=sn)
                            else:
                                fn_types.append('(u8, isize)')
                                cparams.append(pn)
                                bargs.append(e.code)
                                ptr_e = self._poffn_ptr_expr(bases, f'{pn}.0', f'{pn}.1', isb, pt)
                            cargs.append(f'&core::ptr::read_unaligned({ptr_e})' if name in RUST_REF else ptr_e)
                            continue
                        if e.typ[0] == 'poff2':
                            _, b0, b1, _, _, isb = e.typ
                            pn = f'p{idx_i}'
                            key_parts.append(('poff2', b0, b1, isb, rust_type(pt)))
                            fn_types.append('(bool, isize)')
                            cparams.append(pn)
                            bargs.append(e.code)
                            ptr_e = self._poff2_ptr_expr(b0, b1, f'{pn}.0', f'{pn}.1', isb, pt)
                            cargs.append(f'&core::ptr::read_unaligned({ptr_e})' if name in RUST_REF else ptr_e)
                            continue
                        if e.typ[0] != 'poff':
                            raise _ClosureBail(f'{name}: non-poff ptr arg {e.typ}')
                        _, bid, _, _, isb = e.typ
                        on = f'o{idx_i}'
                        key_parts.append(('poff', bid, isb, rust_type(pt)))
                        fn_types.append('isize')
                        cparams.append(on)
                        bargs.append(e.code)
                        ptr_e = self._poff_ptr_expr(bid, on, isb, pt, infer_ok=(name not in RUST_REF))
                        if name in RUST_REF:
                            cargs.append(f'&core::ptr::read_unaligned({ptr_e})')
                        else:
                            cargs.append(ptr_e)
                    else:
                        ve = self.cast(self.as_int(e) if is_int(e.typ) else e, pt)
                        vn = f'a{idx_i}'
                        key_parts.append(('val', rust_type(pt)))
                        fn_types.append(rust_type(pt))
                        cparams.append(vn)
                        bargs.append(ve.code)
                        cargs.append(vn)
                ret_s = '' if ret[0] == 'void' else f' -> {rust_type(ret)}'
                i_desc = None
                if all(kp[0] in ('poff', 'val') for kp in key_parts[2:]):
                    i_desc = ('intrin', name, ret, list(key_parts[2:]), [self.intrin_param(name, p) for p in params])
                op = self._reg_op(tuple(key_parts), f'impl Fn({", ".join(fn_types)}){ret_s}',
                                  f'|{", ".join(cparams)}| unsafe {{ {name}({", ".join(cargs)}) }}',
                                  desc=i_desc)
                return E(f'{op}({", ".join(bargs)})', ret, 'postfix')
            self.used_unsafe = True
        if name == '_mm_loadh_pi':
            # Rust has no MMX `__m64` intrinsics any more. MOVHPS and MOVHPD load
            # the same 64 bits into the upper half and keep the lower one, so the
            # double form gives the same bits; the pointer need not be aligned.
            a = self.cast(self.expr(args[0]), ('vec', '__m128'))
            p = self.expr(args[1])
            return E(f'_mm_castpd_ps(_mm_loadh_pd(_mm_castps_pd({a.code}), '
                     f'&core::ptr::read_unaligned({p.at("as")} as *const f64)))', ('vec', '__m128'), 'postfix')
        info = INTRIN[name]
        es = [self.expr(a) for a in args]
        m = IMM_SHIFTS.match(name)
        if m:
            count = self.as_int(es[1])
            if count.const:
                return E(f'{name}::<{{ {count.code} }}>({es[0].code})', es[0].typ, 'postfix')
            wide = '256' if m.group(1) else ''
            reg = f'_mm{wide}_{REG_SHIFT[m.group(2)]}_{m.group(3)}'
            c = self.cast(count, ('int', 'i32'))
            return E(f'{reg}({es[0].code}, _mm_cvtsi32_si128({c.code}))', es[0].typ, 'postfix')
        if info['macro']:
            imm = self.as_int(es[-1])
            if not imm.const:
                raise Unsupported(f'{name}: non-constant immediate at {n.coord}')
            rest = []
            for e in es[:-1]:
                if e.typ[0] == 'arr':  # a table passed to a gather decays to its first element
                    e = self.decay(e)
                rest.append(self.cast(self.as_int(e), ('int', 'i32')).code if is_int(e.typ) else e.code)
            ret = MACRO_RET.get(name) or (('vec', '__m256i') if name.startswith('_mm256') else ('vec', '__m128i'))
            imm_code = imm.code if imm.prec == PREC['atom'] else f'{{ {imm.code} }}'
            return E(f'{name}::<{imm_code}>({", ".join(rest)})', ret, 'postfix')
        params = info['params']
        if len(params) != len(es):
            raise Unsupported(f'{name}: argument count')
        parts = []
        for e, p in zip(es, params):
            c = self.cast(self.as_int(e) if is_int(e.typ) else e, self.intrin_param(name, p)).code
            if name in RUST_REF and p.strip().endswith('*'):
                # Rust takes `&T`; the C pointer need not be aligned for the
                # instruction, so the value is read unaligned first.
                c = f'&core::ptr::read_unaligned({c})'
            parts.append(c)
        return E(f'{name}({", ".join(parts)})', self.intrin_type(name, info['ret']), 'postfix')

    def intrin_param(self, name, p):
        p = p.strip()
        if p.endswith('*'):
            inner = p[:-1].strip()
            const = 'load' in name or 'lddqu' in name
            if name in RUST_PTR:
                return RUST_PTR[name]
            if inner == 'void':
                raise Unsupported(f'{name}: void pointer')
            return ('ptr', self.intrin_type(name, inner), const)
        return self.intrin_type(name, p)

    def intrin_type(self, name, p):
        if p in VECTORS:
            return ('vec', p)
        if p == 'void':
            return ('void',)
        if p in SCALAR:
            r = SCALAR[p]
            return ('float', r) if r in ('f32', 'f64') else ('int', r)
        raise Unsupported(f'{name}: intrinsic type {p}')

    # ---------------------------------------------------------------- statements
    def line(self, text):
        self.out.append('    ' * self.indent + text if text else '')

    def flush_comments(self, upto):
        if self.suppress_comments:
            return
        for ln in self.comment_lines:
            if ln >= upto:
                break
            if ln in self.emitted_comments:
                continue
            self.emitted_comments.add(ln)
            for c in self.comments[ln]:
                if c.startswith('\x00'):
                    c = c[1:]
                    if self.out and self.out[-1].strip() and not self.out[-1].strip().startswith('//') \
                            and not self.out[-1].rstrip().endswith('{'):
                        self.out[-1] += '  ' + c
                        continue
                self.line(c)

    def stmt(self, n):
        if n.coord is not None:
            self.flush_comments(n.coord.line + 1 if isinstance(n, (c_ast.Case, c_ast.Default)) else n.coord.line)
        if (self.closure_mode and self.closure_hoisted_memalign
                and isinstance(n, c_ast.FuncCall) and isinstance(n.name, c_ast.ID)
                and n.name.name == 'aom_free' and n.args and len(n.args.exprs) == 1
                and isinstance(n.args.exprs[0], c_ast.ID)
                and n.args.exprs[0].name in self.closure_hoisted_memalign):
            return
        m = getattr(self, 's_' + type(n).__name__, None)
        if m is None:
            e = self.expr(n)
            self.line(e.code + ';')
            return
        m(n)

    def block(self, items):
        self.scopes.append({})
        if self.allow_outline and items:
            self.emit_block_with_outlining(items)
        else:
            for s in items or []:
                self.stmt(s)
        self.scopes.pop()

    def _collect_free_vars(self, stmts, outer_vars):
        """Return (reads, writes, bad) over `outer_vars` referenced in `stmts`."""
        reads, writes = set(), set()
        bad = [False]
        macro_rw = {
            'btf_16_4p_sse2': ((0, 1, 2, 3), (4, 5)),
            'btf_16_sse2': ((0, 1, 2, 3), (4, 5)),
            'btf_16_ssse3': ((0, 1, 2), (3, 4)),
            'btf_16_w16_0_avx2': ((0, 1, 2), (3, 4)),
            'btf_16_adds_subs_sse2': ((0, 1), (0, 1)),
            'btf_16_subs_adds_sse2': ((0, 1), (0, 1)),
            'btf_16_adds_subs_out_sse2': ((2, 3), (0, 1)),
        }
        btf_rw = {
            'btf_16_w16_avx2': ((), (2, 3)),
            'btf_16_adds_subs_avx2': ((), (0, 1)),
            'btf_32_add_sub_avx2': ((), (0, 1)),
            'btf_16_adds_subs_out_avx2': ((), (0, 1)),
            'btf_32_add_sub_out_avx2': ((), (0, 1)),
            'btf_16_w4_sse2': ((0, 1, 4, 5), (6, 7)),
            'btf_32_avx2_type0': ((), (2, 3)),
            'btf_32_avx2_type1': ((), (2, 3)),
            'btf_32_avx2_type0_new': ((), (2, 3)),
            'btf_32_avx2_type1_new': ((), (2, 3)),
        }

        def base_id(node):
            while isinstance(node, (c_ast.ArrayRef, c_ast.StructRef)):
                node = node.name
            return node.name if isinstance(node, c_ast.ID) else None

        def visit(node, local_scopes, is_write=False):
            if node is None:
                return
            if isinstance(node, c_ast.Compound):
                local_scopes.append(set())
                for item in node.block_items or []:
                    visit(item, local_scopes)
                local_scopes.pop()
                return
            if isinstance(node, c_ast.For):
                local_scopes.append(set())
                visit(node.init, local_scopes)
                visit(node.cond, local_scopes)
                visit(node.next, local_scopes)
                visit(node.stmt, local_scopes)
                local_scopes.pop()
                return
            if isinstance(node, c_ast.Decl):
                visit(node.init, local_scopes)
                if node.name:
                    local_scopes[-1].add(node.name)
                return
            if isinstance(node, c_ast.DeclList):
                for d in node.decls:
                    visit(d, local_scopes)
                return
            if isinstance(node, c_ast.Assignment):
                visit(node.rvalue, local_scopes, False)
                if node.op != '=':
                    visit(node.lvalue, local_scopes, False)
                visit(node.lvalue, local_scopes, True)
                return
            if isinstance(node, c_ast.UnaryOp):
                if node.op in ('++', '--', 'p++', 'p--'):
                    visit(node.expr, local_scopes, False)
                    visit(node.expr, local_scopes, True)
                    return
                if node.op == '&':
                    # Taking address of an outer scalar/vec var (except in btf/core calls handled below)
                    nm = base_id(node.expr)
                    if nm and nm in outer_vars and not any(nm in sc for sc in local_scopes):
                        reads.add(nm)
                        writes.add(nm)
                    visit(node.expr, local_scopes, False)
                    return
                visit(node.expr, local_scopes, is_write if node.op == '*' else False)
                return
            if isinstance(node, c_ast.ArrayRef):
                visit(node.name, local_scopes, is_write)
                visit(node.subscript, local_scopes, False)
                return
            if isinstance(node, c_ast.StructRef):
                visit(node.name, local_scopes, is_write)
                return
            if isinstance(node, c_ast.FuncCall):
                if isinstance(node.name, c_ast.ID):
                    cname = node.name.name
                    cargs = node.args.exprs if node.args else []
                    if cname in self.macros:
                        mac = self.macros[cname]
                        for imp in mac.get('implicit', []):
                            if imp in outer_vars and not any(imp in sc for sc in local_scopes):
                                reads.add(imp)
                                writes.add(imp)
                        if cname in macro_rw:
                            r_i, w_i = macro_rw[cname]
                            for idx_i, a in enumerate(cargs):
                                if idx_i in r_i:
                                    visit(a, local_scopes, False)
                                if idx_i in w_i:
                                    visit(a, local_scopes, True)
                            return
                        for a in cargs:
                            visit(a, local_scopes, False)
                        return
                    if cname in btf_rw:
                        ro_i, rw_i = btf_rw[cname]
                        for idx_i, a in enumerate(cargs):
                            if idx_i in rw_i:
                                inner = a.expr if isinstance(a, c_ast.UnaryOp) and a.op == '&' else a
                                visit(inner, local_scopes, False)
                                visit(inner, local_scopes, True)
                            elif idx_i in ro_i:
                                inner = a.expr if isinstance(a, c_ast.UnaryOp) and a.op == '&' else a
                                visit(inner, local_scopes, False)
                            else:
                                visit(a, local_scopes, False)
                        return
                    if cname in self.core_twins:
                        _, twin_specs, _ = self.core_twins[cname]
                        if len(cargs) == len(twin_specs):
                            for a, sp in zip(cargs, twin_specs):
                                inner = a.expr if isinstance(a, c_ast.UnaryOp) and a.op == '&' else a
                                if sp['mode'] in ('single_rw', 'arr_rw'):
                                    visit(inner, local_scopes, False)
                                    visit(inner, local_scopes, True)
                                else:
                                    visit(inner, local_scopes, False)
                            return
                    for a in cargs:
                        visit(a, local_scopes, False)
                    return
                visit(node.name, local_scopes, False)
                for a in (node.args.exprs if node.args else []):
                    visit(a, local_scopes, False)
                return
            if isinstance(node, c_ast.ID):
                nm = node.name
                if nm in outer_vars and not any(nm in sc for sc in local_scopes):
                    if is_write:
                        writes.add(nm)
                    else:
                        reads.add(nm)
                return
            for _, ch in node.children():
                visit(ch, local_scopes, False)

        scopes = [set()]
        for s in stmts:
            visit(s, scopes)
        return reads, writes, bad[0]

    def _ids_used_in(self, stmts):
        """All variable names potentially referenced in `stmts` (conservative)."""
        used = set()
        for s in stmts:
            for node in walk(s):
                if isinstance(node, c_ast.ID):
                    used.add(node.name)
                elif isinstance(node, c_ast.FuncCall) and isinstance(node.name, c_ast.ID) and node.name.name in self.macros:
                    used.update(self.macros[node.name.name].get('implicit', []))
        return used

    def _can_capture_type(self, t):
        if t[0] in ('int', 'float', 'bool', 'vec'):
            return True
        if t[0] == 'arr':
            return t[1][0] in ('int', 'float', 'bool', 'vec', 'arr')
        if t[0] in ('slice', 'ref'):
            return t[1][0] in ('int', 'float', 'bool', 'vec')
        return False

    def emit_block_with_outlining(self, items):
        """Emit statements `items` inside an `unsafe fn`, outlining maximal contiguous pure-SIMD
        runs into safe `#[inline] #[target_feature]` helper functions."""
        i = 0
        n = len(items)
        while i < n:
            # Skip leading uninitialized declarations (`let mut x: T;`) so we don't outline
            # bare declaration lists only to hoist them right back into the caller.
            s0 = items[i]
            if (isinstance(s0, c_ast.Decl) and s0.init is None) or (
                    isinstance(s0, c_ast.DeclList) and all(d.init is None for d in s0.decls)):
                self.stmt(s0)
                i += 1
                continue
            # Build snapshot of currently visible local/param variables.
            outer_vars = {}
            for sc in self.scopes:
                outer_vars.update(sc)

            # Probe how far a pure-safe, non-escaping run extends starting at `i`.
            best_end = i
            best_info = None

            # Snapshot Printer state once before probing from `i`.
            snap_out = self.out
            snap_emitted = set(self.emitted_comments)
            snap_scopes = [dict(sc) for sc in self.scopes]
            snap_const = set(self.const_vars)
            snap_aligned = set(self.aligned_locals)
            snap_mut = set(self.mutable_vars)
            snap_allow = self.allow_outline
            snap_suppress = self.suppress_comments

            self.out = []
            self.allow_outline = False
            self.suppress_comments = True
            self.used_unsafe = False
            run_lines_by_idx = []
            top_decls = {}  # name -> (typ, has_init)
            j = i
            while j < n:
                s = items[j]
                if contains(s, (c_ast.Return, c_ast.Break, c_ast.Continue)):
                    break
                # Check top-level decl constraints
                s_decls = []
                if isinstance(s, c_ast.Decl):
                    s_decls = [s]
                elif isinstance(s, c_ast.DeclList):
                    s_decls = list(s.decls)
                decl_conflict = False
                for d in s_decls:
                    if d.name in outer_vars or d.name in top_decls or d.name in self.aligned:
                        decl_conflict = True
                        break
                if decl_conflict:
                    break
                mark = len(self.out)
                self.used_unsafe = False
                try:
                    self.stmt(s)
                except Exception:
                    break
                if self.used_unsafe:
                    break
                for d in s_decls:
                    dt = self.scopes[-1].get(d.name)
                    top_decls[d.name] = (dt, d.init is not None)
                run_lines_by_idx.append((j, self.out[mark:], dict(top_decls)))
                j += 1

            # Restore snapshot before deciding whether to outline.
            self.out = snap_out
            self.emitted_comments = snap_emitted
            self.scopes = snap_scopes
            self.const_vars = snap_const
            self.aligned_locals = snap_aligned
            self.mutable_vars = snap_mut
            self.allow_outline = snap_allow
            self.suppress_comments = snap_suppress
            self.used_unsafe = False

            # Pick the longest prefix items[i:hi] whose captures & escaping decls are valid.
            chosen = None
            for idx_k in range(len(run_lines_by_idx) - 1, -1, -1):
                hi = i + idx_k + 1
                decls_so_far = run_lines_by_idx[idx_k][2]
                rest_used = self._ids_used_in(items[hi:])
                escaping = []
                esc_ok = True
                for dname, (dt, has_init) in decls_so_far.items():
                    if dname in rest_used:
                        if dt is None or dt[0] not in ('int', 'float', 'bool', 'vec') or safe_zero(dt) is None:
                            esc_ok = False
                            break
                        escaping.append((dname, dt, has_init))
                if not esc_ok:
                    continue
                run_stmts = items[i:hi]
                reads, writes, bad = self._collect_free_vars(run_stmts, outer_vars)
                if bad:
                    continue
                all_caps = sorted(reads | writes)
                if not all(self._can_capture_type(outer_vars[v]) for v in all_caps):
                    continue
                if any(v in self.const_vars for v in writes):
                    continue
                # Also ensure every written outer variable is actually `mut` in Rust
                if any(v not in self.mutable_vars and outer_vars[v][0] not in ('slice', 'ref') for v in writes):
                    continue
                # Avoid immutable slice/ref being written
                if any(outer_vars[v][0] in ('slice', 'ref') and outer_vars[v][2] for v in writes):
                    continue
                n_params = len(all_caps) + len(escaping)
                if n_params > 48:
                    continue
                raw_code_lines = sum(
                    max(1, (len(l.strip()) + 84) // 85)
                    for k2 in range(idx_k + 1) for l in run_lines_by_idx[k2][1]
                    if l.strip() and not l.strip().startswith('//')
                )
                # Accurately estimate formatted lines in the unsafe caller (accounting for packing and rustfmt wrapping).
                n_ro128 = sum(1 for v in all_caps if v not in writes and outer_vars[v] == ('vec', '__m128i'))
                n_ro256 = sum(1 for v in all_caps if v not in writes and outer_vars[v] == ('vec', '__m256i'))
                n_rw128 = sum(1 for v in all_caps if v in writes and outer_vars[v] == ('vec', '__m128i'))
                n_rw256 = sum(1 for v in all_caps if v in writes and outer_vars[v] == ('vec', '__m256i'))
                n_e128 = sum(1 for _, dt, _ in escaping if dt == ('vec', '__m128i'))
                n_e256 = sum(1 for _, dt, _ in escaping if dt == ('vec', '__m256i'))
                n_e_other = len(escaping) - (n_e128 if n_e128 >= 3 else 0) - (n_e256 if n_e256 >= 3 else 0)
                n_other_caps = len(all_caps) - (n_ro128 if n_ro128 >= 3 else 0) - (n_ro256 if n_ro256 >= 3 else 0) \
                    - (n_rw128 if n_rw128 >= 3 else 0) - (n_rw256 if n_rw256 >= 3 else 0)
                packed_arg_count = n_other_caps + n_e_other + int(n_ro128 >= 3) + int(n_ro256 >= 3) \
                    + int(n_rw128 >= 3) + int(n_rw256 >= 3) + int(n_e128 >= 3) + int(n_e256 >= 3)
                est_call_width = 4 * self.indent + len(self.current_fn_name) + 10 + 13 * packed_arg_count
                call_lines = 1 if est_call_width <= 96 else (packed_arg_count + 2)
                wrap_lines = (2 if n_rw128 >= 3 else 0) + (2 if n_rw256 >= 3 else 0) \
                    + (2 if n_e128 >= 3 else 0) + (2 if n_e256 >= 3 else 0) + n_e_other
                call_cost = call_lines + wrap_lines
                if raw_code_lines - call_cost >= 2:
                    chosen = (hi, all_caps, reads, writes, escaping)
                    break

            if chosen is None:
                self.stmt(items[i])
                i += 1
                continue

            hi, all_caps, reads, writes, escaping = chosen
            run_stmts = items[i:hi]

            # Build the safe outlined helper's signature & scope.
            # Pack >= 3 read-only or read-write `__m128i` / `__m256i` captures into fixed arrays
            # so rustfmt keeps the unsafe call site compact (2-4 lines instead of 20+ lines).
            helper_params = []
            helper_scope = {}
            call_args = []
            caller_pre = []
            caller_post = []
            prolog = []
            epilog = []
            helper_aligned = set()
            helper_const = set()
            helper_mut = set()

            ro_v128 = [v for v in all_caps if v not in writes and outer_vars[v] == ('vec', '__m128i')]
            ro_v256 = [v for v in all_caps if v not in writes and outer_vars[v] == ('vec', '__m256i')]
            rw_v128 = [v for v in all_caps if v in writes and outer_vars[v] == ('vec', '__m128i')]
            rw_v256 = [v for v in all_caps if v in writes and outer_vars[v] == ('vec', '__m256i')]
            pack_ro128 = len(ro_v128) >= 3
            pack_ro256 = len(ro_v256) >= 3
            pack_rw128 = len(rw_v128) >= 3
            pack_rw256 = len(rw_v256) >= 3
            packed_set = set()
            if pack_ro128:
                packed_set.update(ro_v128)
            if pack_ro256:
                packed_set.update(ro_v256)
            if pack_rw128:
                packed_set.update(rw_v128)
            if pack_rw256:
                packed_set.update(rw_v256)

            for v in all_caps:
                if v in packed_set:
                    continue
                t = outer_vars[v]
                rv = rename(v)
                is_w = v in writes
                if t[0] == 'arr':
                    st = ('slice', t[1], not is_w, t[2])
                    helper_params.append(f'{rv}: {rust_type(st)}')
                    helper_scope[v] = st
                    arg_expr = f'{rv}.0' if v in self.aligned_locals else rv
                    call_args.append(f'&mut {arg_expr}' if is_w else f'&{arg_expr}')
                elif t[0] in ('slice', 'ref'):
                    helper_params.append(f'{rv}: {rust_type(t)}')
                    helper_scope[v] = t
                    call_args.append(rv)
                elif is_w:
                    helper_params.append(f'{rv}_out: &mut {rust_type(t)}')
                    helper_scope[v] = t
                    helper_mut.add(v)
                    prolog.append(f'    let mut {rv}: {rust_type(t)} = *{rv}_out;')
                    epilog.append(f'    *{rv}_out = {rv};')
                    call_args.append(f'&mut {rv}')
                else:
                    helper_params.append(f'{rv}: {rust_type(t)}')
                    helper_scope[v] = t
                    helper_const.add(v)
                    call_args.append(rv)

            if pack_ro128:
                k = len(ro_v128)
                helper_params.append(f'_in128: [__m128i; {k}]')
                prolog.append(f'    let [{", ".join(rename(v) for v in ro_v128)}] = _in128;')
                for v in ro_v128:
                    helper_scope[v] = ('vec', '__m128i')
                    helper_const.add(v)
                call_args.append(f'[{", ".join(rename(v) for v in ro_v128)}]')
            if pack_ro256:
                k = len(ro_v256)
                helper_params.append(f'_in256: [__m256i; {k}]')
                prolog.append(f'    let [{", ".join(rename(v) for v in ro_v256)}] = _in256;')
                for v in ro_v256:
                    helper_scope[v] = ('vec', '__m256i')
                    helper_const.add(v)
                call_args.append(f'[{", ".join(rename(v) for v in ro_v256)}]')
            if pack_rw128:
                k = len(rw_v128)
                helper_params.append(f'_rw128: &mut [__m128i; {k}]')
                prolog.append(f'    let [{", ".join("mut " + rename(v) for v in rw_v128)}] = *_rw128;')
                epilog.append(f'    *_rw128 = [{", ".join(rename(v) for v in rw_v128)}];')
                for v in rw_v128:
                    helper_scope[v] = ('vec', '__m128i')
                    helper_mut.add(v)
                caller_pre.append(f'let mut _rw128 = [{", ".join(rename(v) for v in rw_v128)}];')
                caller_post.append(f'[{", ".join(rename(v) for v in rw_v128)}] = _rw128;')
                call_args.append('&mut _rw128')
            if pack_rw256:
                k = len(rw_v256)
                helper_params.append(f'_rw256: &mut [__m256i; {k}]')
                prolog.append(f'    let [{", ".join("mut " + rename(v) for v in rw_v256)}] = *_rw256;')
                epilog.append(f'    *_rw256 = [{", ".join(rename(v) for v in rw_v256)}];')
                for v in rw_v256:
                    helper_scope[v] = ('vec', '__m256i')
                    helper_mut.add(v)
                caller_pre.append(f'let mut _rw256 = [{", ".join(rename(v) for v in rw_v256)}];')
                caller_post.append(f'[{", ".join(rename(v) for v in rw_v256)}] = _rw256;')
                call_args.append('&mut _rw256')

            esc_v128 = [(d, dt, hi_) for d, dt, hi_ in escaping if dt == ('vec', '__m128i')]
            esc_v256 = [(d, dt, hi_) for d, dt, hi_ in escaping if dt == ('vec', '__m256i')]
            pack_esc128 = len(esc_v128) >= 3
            pack_esc256 = len(esc_v256) >= 3
            packed_esc_names = set()
            if pack_esc128:
                packed_esc_names.update(d for d, _, _ in esc_v128)
            if pack_esc256:
                packed_esc_names.update(d for d, _, _ in esc_v256)
            esc_other = [(d, dt, hi_) for d, dt, hi_ in escaping if d not in packed_esc_names]
            if pack_esc128:
                k = len(esc_v128)
                helper_params.append(f'_esc128: &mut [__m128i; {k}]')
                epilog.append(f'    *_esc128 = [{", ".join(rename(d) for d, _, _ in esc_v128)}];')
                call_args.append('&mut _esc128')
            if pack_esc256:
                k = len(esc_v256)
                helper_params.append(f'_esc256: &mut [__m256i; {k}]')
                epilog.append(f'    *_esc256 = [{", ".join(rename(d) for d, _, _ in esc_v256)}];')
                call_args.append('&mut _esc256')
            for dname, dt, _ in esc_other:
                rd = rename(dname)
                helper_params.append(f'{rd}_out: &mut {rust_type(dt)}')
                epilog.append(f'    *{rd}_out = {rd};')
                call_args.append(f'&mut {rd}')

            # Re-emit `run_stmts` cleanly inside the helper's scope (preserving comments!).
            saved_out = self.out
            saved_indent = self.indent
            saved_scopes = self.scopes
            saved_const = self.const_vars
            saved_aligned = self.aligned_locals
            saved_mut = self.mutable_vars
            saved_allow = self.allow_outline
            saved_emitted = set(self.emitted_comments)

            self.out = []
            self.indent = 1
            self.scopes = [helper_scope, {}]
            self.const_vars = helper_const
            self.aligned_locals = helper_aligned
            self.mutable_vars = helper_mut
            self.allow_outline = False
            self.used_unsafe = False
            saved_fzi = self.force_zero_init
            self.force_zero_init = True
            try:
                for s in run_stmts:
                    self.stmt(s)
                helper_body = self.out
                helper_safe = not self.used_unsafe
                helper_emitted = self.emitted_comments
            except Exception:
                helper_body = []
                helper_safe = False
                helper_emitted = saved_emitted
            self.force_zero_init = saved_fzi

            self.out = saved_out
            self.indent = saved_indent
            self.scopes = saved_scopes
            self.const_vars = saved_const
            self.aligned_locals = saved_aligned
            self.mutable_vars = saved_mut
            self.allow_outline = saved_allow

            if not helper_safe:
                self.emitted_comments = saved_emitted
                self.stmt(items[i])
                i += 1
                continue

            full_body = prolog + helper_body + epilog
            sig_str = ', '.join(helper_params)
            canon = (self.feature, sig_str, '\n'.join(l.strip() for l in full_body if l.strip() and not l.strip().startswith('//')))

            if not self.current_fn_shared and canon in self.module_outlined:
                helper_name = self.module_outlined[canon]
                self.emitted_comments = helper_emitted
            elif not self.current_fn_shared and canon in GLOBAL_OUTLINED_KEYS:
                # Skip cross-module duplicate helper to keep `aom-unsafe` copies == 0.
                self.emitted_comments = saved_emitted
                self.stmt(items[i])
                i += 1
                continue
            else:
                self.outline_counter += 1
                helper_name = f'{self.current_fn_name}_simd_{self.outline_counter}'
                self.emitted_comments = helper_emitted
                self.pending_helpers.append('#[inline]')
                self.pending_helpers.append(f'#[target_feature(enable = "{self.feature}")]')
                self.pending_helpers.append(f'fn {helper_name}({sig_str}) {{')
                self.pending_helpers.extend(full_body)
                self.pending_helpers.append('}')
                self.pending_helpers.append('')
                if not self.current_fn_shared:
                    self.module_outlined[canon] = helper_name
                    GLOBAL_OUTLINED_KEYS.add(canon)

            # Emit hoisted escaping declarations + single call to the safe helper.
            if pack_esc128:
                self.line(f'let mut _esc128 = [_mm_setzero_si128(); {len(esc_v128)}];')
            if pack_esc256:
                self.line(f'let mut _esc256 = [_mm256_setzero_si256(); {len(esc_v256)}];')
            for dname, dt, _ in esc_other:
                rd = rename(dname)
                self.line(f'let mut {rd}: {rust_type(dt)} = {safe_zero(dt)};')
                self.scopes[-1][dname] = dt
                self.mutable_vars.add(dname)
                self.const_vars.discard(dname)
            for pl in caller_pre:
                self.line(pl)
            self.line(f'{helper_name}({", ".join(call_args)});')
            for pl in caller_post:
                self.line(pl)
            if pack_esc128:
                self.line(f'let [{", ".join("mut " + rename(d) for d, _, _ in esc_v128)}] = _esc128;')
                for dname, dt, _ in esc_v128:
                    self.scopes[-1][dname] = dt
                    self.mutable_vars.add(dname)
                    self.const_vars.discard(dname)
            if pack_esc256:
                self.line(f'let [{", ".join("mut " + rename(d) for d, _, _ in esc_v256)}] = _esc256;')
                for dname, dt, _ in esc_v256:
                    self.scopes[-1][dname] = dt
                    self.mutable_vars.add(dname)
                    self.const_vars.discard(dname)
            i = hi

    def s_Compound(self, n):
        self.line('{')
        self.indent += 1
        self.block(n.block_items)
        if n.coord is not None:
            pass
        self.indent -= 1
        self.line('}')

    def s_EmptyStatement(self, n):
        pass

    def s_Decl(self, n):
        t = self.ctype(n.type)
        if t[0] == 'fn':
            raise Unsupported(f'local function declaration {n.name}')
        const = isinstance(n.type, c_ast.TypeDecl) and 'const' in n.type.quals
        name = rename(n.name)
        if n.init is not None and any(isinstance(c, c_ast.ID) and c.name == n.name for c in walk(n.init)):
            # C puts the declarator in scope in its own initializer (`T *p = f(sizeof(*p))`).
            self.scopes[-1][n.name] = t
        if const:
            self.const_vars.add(n.name)
            self.mutable_vars.discard(n.name)
        else:
            self.const_vars.discard(n.name)
            self.mutable_vars.add(n.name)
        if self.closure_mode and t[0] == 'arr' and n.name in self.closure_hoisted_arrs:
            bid = f'_p_{name}'
            self.scopes[-1][n.name] = ('poff', bid, t[1], False, False)
            self.closure_zero_poffs.add(n.name)
            return
        if self.closure_mode and t[0] == 'ptr':
            if n.name in self.closure_hoisted_memalign:
                rn_m, elem_m = self.closure_hoisted_memalign[n.name]
                self.scopes[-1][n.name] = ('poff', rn_m, elem_m, False, False)
                self.closure_zero_poffs.add(n.name)
                return
            is_null_init = (
                n.init is None
                or (isinstance(n.init, c_ast.Constant) and n.init.value.rstrip('uUlL') == '0')
                or (isinstance(n.init, c_ast.ID) and n.init.name == 'NULL')
            )
            if is_null_init:
                spec = self.closure_uninit_ptrs.get(n.name)
                if spec is None:
                    raise _ClosureBail(f'uninit local ptr {n.name}')
                if spec[0] == 'single':
                    bid = spec[1]
                    if bid not in self.closure_bases:
                        raise _ClosureBail(f'uninit ptr base {bid} not in bases')
                    b_elem = self.closure_bases[bid][1]
                    is_b = (b_elem != t[1]) and (elem_size(b_elem) != elem_size(t[1]))
                    self.line(f'let mut {name}: isize = 0;')
                    self.scopes[-1][n.name] = ('poff', bid, t[1], t[2], is_b)
                    self.mutable_vars.add(n.name)
                    return
                if spec[0] == 'pair':
                    b0, b1 = spec[1], spec[2]
                    if b0 not in self.closure_bases or b1 not in self.closure_bases:
                        raise _ClosureBail(f'uninit ptr pair {b0},{b1} not in bases')
                    e0, e1 = self.closure_bases[b0][1], self.closure_bases[b1][1]
                    is_b = ((e0 != t[1] and elem_size(e0) != elem_size(t[1]))
                            or (e1 != t[1] and elem_size(e1) != elem_size(t[1])))
                    self.line(f'let mut {name}: (bool, isize) = (false, 0);')
                    self.scopes[-1][n.name] = ('poff2', b0, b1, t[1], t[2], is_b)
                    self.mutable_vars.add(n.name)
                    return
                raise _ClosureBail(f'uninit local ptr {n.name}')
            e = self.expr(n.init)
            if e.typ[0] == 'ref' and e.typ[1] == t[1] and e.typ[2] and not assigns(self.fn_body, n.name):
                self.mutable_vars.discard(n.name)
                self.const_vars.add(n.name)
                self.line(f'let {name}: {rust_type(e.typ)} = {e.code};')
                self.scopes[-1][n.name] = e.typ
                return
            if e.typ[0] == 'slice' and t[1] == e.typ[1] and t[2] == e.typ[2] and not assigns(self.fn_body, n.name):
                t = e.typ
                self.mutable_vars.discard(n.name)
                self.const_vars.add(n.name)
                self.line(f'let {name}: {rust_type(t)} = {e.code};')
                self.scopes[-1][n.name] = t
                return
            if e.typ[0] == 'arr':
                e = self.decay(e)
            if e.typ[0] == 'ptab':
                _, tab_expr, elem_t, is_c, idx_e = e.typ
                ti_var = f'_{name}_ti'
                self.line(f'let {ti_var}: usize = {idx_e};')
                self.line(f'let {"" if const else "mut "}{name}: isize = {e.code};')
                self.scopes[-1][n.name] = ('ptab', tab_expr, elem_t, is_c, ti_var)
                return
            if e.typ[0] == 'dptr':
                _, bid, elem_t, is_c, isb, idx_e = e.typ
                di_var = f'_{name}_di'
                self.line(f'let {di_var}: isize = {idx_e};')
                self.line(f'let {"" if const else "mut "}{name}: isize = {e.code};')
                self.scopes[-1][n.name] = ('dptr', bid, elem_t, is_c, isb, di_var)
                return
            if e.typ[0] == 'sptr_arr':
                _, bid, fname, elem_t, is_c, isb, idx_e = e.typ
                si_var = f'_{name}_si'
                self.line(f'let {si_var}: usize = {idx_e};')
                self.line(f'let {"" if const else "mut "}{name}: isize = {e.code};')
                self.scopes[-1][n.name] = ('sptr_arr', bid, fname, elem_t, is_c, isb, si_var)
                return
            if e.typ[0] == 'sptr':
                self.line(f'let {"" if const else "mut "}{name}: isize = {e.code};')
                self.scopes[-1][n.name] = e.typ
                return
            if e.typ[0] == 'poffn':
                e = self._cast_poff(e, t)
                self.line(f'let {"" if const else "mut "}{name}: (u8, isize) = {e.code};')
                self.scopes[-1][n.name] = e.typ
                return
            if e.typ[0] == 'poff2':
                e = self._cast_poff(e, t)
                self.line(f'let {"" if const else "mut "}{name}: (bool, isize) = {e.code};')
                self.scopes[-1][n.name] = e.typ
                return
            if e.typ[0] != 'poff':
                raise _ClosureBail(f'local ptr init {e.typ}')
            spec = self.closure_uninit_ptrs.get(n.name)
            if spec is not None and spec[0] == 'pair':
                b0, b1 = spec[1], spec[2]
                if b0 in self.closure_bases and b1 in self.closure_bases and e.typ[1] in (b0, b1):
                    e0, e1 = self.closure_bases[b0][1], self.closure_bases[b1][1]
                    is_b = ((e0 != t[1] and elem_size(e0) != elem_size(t[1]))
                            or (e1 != t[1] and elem_size(e1) != elem_size(t[1])))
                    sel_b = 'false' if e.typ[1] == b0 else 'true'
                    off_c = self._poff_to_bytes(e) if is_b else (e.code if not e.typ[4] else e.code)
                    if is_b or not e.typ[4]:
                        self.line(f'let mut {name}: (bool, isize) = ({sel_b}, {off_c});')
                        self.scopes[-1][n.name] = ('poff2', b0, b1, t[1], t[2], is_b)
                        self.mutable_vars.add(n.name)
                        return
            e = self._cast_poff(e, t)
            self.line(f'let {"" if const else "mut "}{name}: isize = {e.code};')
            self.scopes[-1][n.name] = e.typ
            return
        if t[0] == 'arr' and n.name in self.aligned and n.init is None:
            # DECLARE_ALIGNED(N, ...): the C alignment, through a wrapper.
            z = safe_zero(t)
            if z is not None:
                self.line(f'let mut {name}: Aligned{self.aligned[n.name]}<{rust_type(t)}> = Aligned{self.aligned[n.name]}({z});')
            else:
                self.used_unsafe = True
                self.line(f'let mut {name}: Aligned{self.aligned[n.name]}<{rust_type(t)}> = core::mem::zeroed();')
            self.scopes[-1][n.name] = t
            self.aligned_locals.add(n.name)
            self.mutable_vars.add(n.name)
            return
        if t[0] == 'arr':
            if n.init is None:
                z = safe_zero(t)
                if z is not None:
                    self.line(f'let mut {name}: {rust_type(t)} = {z};')
                else:
                    self.used_unsafe = True
                    self.line(f'let mut {name}: {rust_type(t)} = core::mem::zeroed();')
                self.mutable_vars.add(n.name)
            else:
                init = self.initializer(n.init, t)
                self.line(f'let {"" if const else "mut "}{name}: {rust_type(t)} = {init};')
        else:
            if n.init is None:
                self.mutable_vars.add(n.name)
                if t[0] in ('int', 'bool'):
                    self.line(f'let mut {name}: {rust_type(t)} = {"false" if t[0] == "bool" else 0};')
                elif address_taken(self.fn_body, n.name) or n.name in self.cfg.get('zero_init', []) or self.allow_outline or self.force_zero_init:
                    # Written through `&name` by a callee, zero_init, or may be borrowed `&mut` by an outlined safe helper.
                    z = safe_zero(t)
                    if z is not None:
                        self.line(f'let mut {name}: {rust_type(t)} = {z};')
                    else:
                        self.used_unsafe = True
                        self.line(f'let mut {name}: {rust_type(t)} = core::mem::zeroed();')
                else:
                    self.line(f'let mut {name}: {rust_type(t)};')
            else:
                e = self.expr(n.init)
                if t[0] == 'ptr' and e.typ[0] == 'slice' and t[1] == e.typ[1] and t[2] == e.typ[2] and not assigns(self.fn_body, n.name):
                    t = e.typ
                    self.mutable_vars.discard(n.name)
                    self.const_vars.add(n.name)
                    self.line(f'let {name}: {rust_type(t)} = {e.code};')
                else:
                    e = self.cast(self.as_int(e) if t[0] == 'int' else e, t)
                    self.line(f'let {"" if const else "mut "}{name}: {rust_type(t)} = {e.code};')
        self.scopes[-1][n.name] = t

    def initializer(self, init, t):
        if isinstance(init, c_ast.InitList):
            if t[0] != 'arr':
                raise Unsupported('struct initializer')
            items = [self.initializer(x, t[1]) for x in init.exprs]
            size = t[2]
            if size is not None and size.isdigit() and len(items) < int(size):
                items += [zero_value(t[1])] * (int(size) - len(items))
            return '[' + ', '.join(items) + ']'
        e = self.expr(init)
        return self.cast(self.as_int(e) if t[0] == 'int' else e, t).code

    def s_DeclList(self, n):
        for d in n.decls:
            self.s_Decl(d)

    def s_Assignment(self, n):
        if isinstance(n.rvalue, c_ast.Assignment) and n.op == '=':
            # `a = b = v`: the inner assignment first, then `a = b`.
            self.s_Assignment(n.rvalue)
            n = c_ast.Assignment('=', n.lvalue, n.rvalue.lvalue, n.coord)
        if self.closure_mode:
            lv = n.lvalue
            if isinstance(lv, c_ast.UnaryOp) and lv.op == '*':
                p = self.expr(lv.expr)
                if p.typ[0] == 'ref' and not p.typ[2]:
                    et = p.typ[1]
                    rhs = self.expr(n.rvalue)
                    r = self.cast(self.as_int(rhs) if et[0] == 'int' else rhs, et)
                    self.line(f'*{p.code} {n.op} {r.code};')
                    return
                if p.typ[0] in ('poff', 'poff2', 'dptr'):
                    et = p.typ[2] if p.typ[0] in ('poff', 'dptr') else p.typ[3]
                    rhs = self.expr(n.rvalue)
                    r = self.cast(self.as_int(rhs) if et[0] == 'int' else rhs, et)
                    unaligned = isinstance(lv.expr, c_ast.Cast) and et[0] == 'int'
                    if unaligned and n.op != '=':
                        raise _ClosureBail('compound unaligned write')
                    self.line(self._closure_write(p, r.code, n.op, unaligned=unaligned) + ';')
                    return
            elif isinstance(lv, c_ast.ArrayRef):
                if isinstance(lv.name, c_ast.StructRef) and lv.name.type == '->':
                    sbase = self.expr(lv.name.name)
                    if sbase.typ[0] == 'poff':
                        sname = sbase.typ[2][1]
                        ftype = ftype_parse(self.structs[sname][lv.name.field.name])
                        if ftype[0] != 'arr':
                            raise _ClosureBail('struct field arr write on non-arr')
                        idx = self.index_value(lv.subscript)
                        icode = idx.code if idx.typ == ('int', 'usize') else f'{idx.at("as")} as usize'
                        rhs = self.expr(n.rvalue)
                        r = self.cast(self.as_int(rhs) if ftype[1][0] == 'int' else rhs, ftype[1])
                        _, bid, _, _, isb = sbase.typ
                        ptr_e = self._poff_ptr_expr(bid, 'o', isb)
                        rt = rust_type(ftype[1])
                        op_fn = self._reg_op(('farwrite', n.op, bid, lv.name.field.name, isb),
                                             f'impl Fn(isize, usize, {rt})',
                                             f'|o, i, v| unsafe {{ (*{ptr_e}).{lv.name.field.name}[i] {n.op} v }}')
                        self.line(f'{op_fn}({sbase.code}, {icode}, {r.code});')
                        return
                base = self.expr(lv.name)
                if base.typ[0] in ('poff', 'poff2', 'dptr'):
                    et = base.typ[2] if base.typ[0] in ('poff', 'dptr') else base.typ[3]
                    idx = self.index_value(lv.subscript)
                    p = self.ptr_offset(base, idx)
                    rhs = self.expr(n.rvalue)
                    r = self.cast(self.as_int(rhs) if et[0] == 'int' else rhs, et)
                    unaligned = isinstance(lv.name, c_ast.Cast) and et[0] == 'int'
                    if unaligned and n.op != '=':
                        raise _ClosureBail('compound unaligned array write')
                    self.line(self._closure_write(p, r.code, n.op, unaligned=unaligned) + ';')
                    return
            elif isinstance(lv, c_ast.StructRef) and lv.type == '->':
                base = self.expr(lv.name)
                if base.typ[0] == 'poff':
                    sname = base.typ[2][1]
                    ftype = ftype_parse(self.structs[sname][lv.field.name])
                    rhs = self.expr(n.rvalue)
                    r = self.cast(self.as_int(rhs) if ftype[0] == 'int' else rhs, ftype)
                    self.line(self._closure_field_write(base, lv.field.name, ftype, r.code, n.op) + ';')
                    return
        lhs = self.expr(n.lvalue)
        rhs = self.expr(n.rvalue)
        op = n.op
        if lhs.typ[0] in ('ptr', 'poff', 'poff2', 'poffn', 'dptr', 'sptr', 'sptr_arr', 'ptab') and op in ('+=', '-='):
            p = self.ptr_offset(lhs, self.as_int(rhs), op == '-=')
            self.line(f'{lhs.code} = {p.code};')
            return
        if op == '=':
            r = self.cast(self.as_int(rhs) if lhs.typ[0] == 'int' else rhs, lhs.typ)
            if getattr(lhs, 'unaligned', None):
                self.used_unsafe = True
                self.line(f'core::ptr::write_unaligned({lhs.unaligned}, {r.code});')
                return
            self.line(f'{lhs.code} = {r.code};')
            return
        if getattr(lhs, 'unaligned', None):
            raise Unsupported('compound assignment through an unaligned pointer')
        if op in ('<<=', '>>='):
            self.line(f'{lhs.code} {op} {self.as_int(rhs).code};')
            return
        r = self.cast(self.as_int(rhs), lhs.typ)
        self.line(f'{lhs.code} {op} {r.code};')

    def s_UnaryOp(self, n):
        if n.op in ('p++', '++', 'p--', '--'):
            if self.closure_mode and isinstance(n.expr, (c_ast.UnaryOp, c_ast.ArrayRef)):
                # e.g. `(*p)++` or `p[i]++`
                raise _ClosureBail('inc/dec on deref')
            e = self.expr(n.expr)
            d = '+=' if '+' in n.op else '-='
            if e.typ[0] in ('poff', 'dptr', 'sptr', 'sptr_arr', 'ptab'):
                is_b = e.typ[4] if e.typ[0] in ('poff', 'dptr') else (e.typ[5] if e.typ[0] in ('sptr', 'sptr_arr') else False)
                et_u = e.typ[2] if e.typ[0] in ('poff', 'dptr', 'ptab') else e.typ[3]
                step = elem_size(et_u) if is_b else 1
                if step is None:
                    raise _ClosureBail('poff inc/dec unknown elem size')
                self.line(f'{e.code} {d} {step};')
                return
            if e.typ[0] == 'ptr':
                self.used_unsafe = True
                self.line(f'{e.code} = {e.at("postfix")}.offset({1 if d == "+=" else -1});')
            else:
                self.line(f'{e.code} {d} 1;')
            return
        self.line(self.expr(n).code + ';')

    def place_from_addr(self, arg):
        """If `arg` is a safe address of a place (`&x[i]`, `x + i`, `x`, `&v`) where
        the underlying storage is an array, slice, ref, or local variable (not a raw ptr),
        return its expression `E(..., place=True)`; otherwise None."""
        while isinstance(arg, c_ast.Cast):
            arg = arg.expr
        if isinstance(arg, c_ast.UnaryOp) and arg.op == '&':
            if isinstance(arg.expr, c_ast.ArrayRef):
                saved = self.used_unsafe
                self.used_unsafe = False
                e = self.expr(arg.expr)
                u = self.used_unsafe
                self.used_unsafe = saved
                return e if (not u and e.place) else None
            if isinstance(arg.expr, c_ast.ID):
                saved = self.used_unsafe
                self.used_unsafe = False
                e = self.expr(arg.expr)
                u = self.used_unsafe
                self.used_unsafe = saved
                return e if (not u and e.place) else None
            return None
        if isinstance(arg, c_ast.BinaryOp) and arg.op == '+':
            saved = self.used_unsafe
            self.used_unsafe = False
            base = self.expr(arg.left)
            if base.typ[0] in ('arr', 'slice'):
                idx = self.index_value(arg.right)
                u = self.used_unsafe
                self.used_unsafe = saved
                if u:
                    return None
                if idx.typ[0] == 'lit' and idx.code.isdigit():
                    i = idx.code
                elif idx.typ == ('int', 'usize'):
                    i = idx.code
                else:
                    i = f'{idx.at("as")} as usize'
                return E(f'{base.at("postfix")}[{i}]', base.typ[1], 'postfix', place=True)
            self.used_unsafe = saved
            return None
        if isinstance(arg, c_ast.ID):
            saved = self.used_unsafe
            self.used_unsafe = False
            base = self.expr(arg)
            u = self.used_unsafe
            self.used_unsafe = saved
            if not u and base.typ[0] in ('arr', 'slice'):
                return E(f'{base.at("postfix")}[0]', base.typ[1], 'postfix', place=True)
            return None
        return None

    def try_safe_btf_call(self, n):
        """Rewrite pointer-taking butterfly calls to safe value-returning `_val` helpers."""
        if not isinstance(n.name, c_ast.ID):
            return False
        name = n.name.name
        args = n.args.exprs if n.args else []
        if name == 'btf_16_w16_avx2' and len(args) == 6:
            p0, p1 = self.place_from_addr(args[2]), self.place_from_addr(args[3])
            if p0 and p1:
                w0 = self.expr(args[0]).code
                w1 = self.expr(args[1]).code
                r = self.expr(args[4]).code
                cb = self.cast(self.as_int(self.expr(args[5])), ('int', 'i32')).code
                self.line(f'({p0.code}, {p1.code}) = btf_16_w16_avx2_val({w0}, {w1}, {p0.code}, {p1.code}, {r}, {cb});')
                return True
        if name in ('btf_16_adds_subs_avx2', 'btf_32_add_sub_avx2') and len(args) == 2:
            p0, p1 = self.place_from_addr(args[0]), self.place_from_addr(args[1])
            if p0 and p1:
                self.line(f'({p0.code}, {p1.code}) = {name}_val({p0.code}, {p1.code});')
                return True
        if name in ('btf_16_adds_subs_out_avx2', 'btf_32_add_sub_out_avx2') and len(args) == 4:
            p0, p1 = self.place_from_addr(args[0]), self.place_from_addr(args[1])
            if p0 and p1:
                i0, i1 = self.expr(args[2]).code, self.expr(args[3]).code
                val_fn = 'btf_16_adds_subs_avx2_val' if '16' in name else 'btf_32_add_sub_avx2_val'
                self.line(f'({p0.code}, {p1.code}) = {val_fn}({i0}, {i1});')
                return True
        if name == 'btf_16_w4_sse2' and len(args) == 8:
            w0 = self.place_from_addr(args[0])
            w1 = self.place_from_addr(args[1])
            i0 = self.place_from_addr(args[4])
            i1 = self.place_from_addr(args[5])
            o0 = self.place_from_addr(args[6])
            o1 = self.place_from_addr(args[7])
            if w0 and w1 and i0 and i1 and o0 and o1:
                rnd = self.expr(args[2]).code
                cb = self.cast(self.as_int(self.expr(args[3])), ('int', 'i8')).code
                self.line(f'({o0.code}, {o1.code}) = btf_16_w4_sse2_val({w0.code}, {w1.code}, {rnd}, {cb}, {i0.code}, {i1.code});')
                return True
        if name in ('btf_32_avx2_type0', 'btf_32_avx2_type1', 'btf_32_avx2_type0_new', 'btf_32_avx2_type1_new') and len(args) == 6:
            p0, p1 = self.place_from_addr(args[2]), self.place_from_addr(args[3])
            if p0 and p1 and (name + '_val') in self.safe_callees:
                a0 = self.expr(args[0])
                a1 = self.expr(args[1])
                if not name.endswith('_new'):
                    a0 = self.cast(self.as_int(a0), ('int', 'i32'))
                    a1 = self.cast(self.as_int(a1), ('int', 'i32'))
                r = self.expr(args[4]).code
                cb = self.cast(self.as_int(self.expr(args[5])), ('int', 'i32')).code
                self.line(f'({p0.code}, {p1.code}) = {name}_val({a0.code}, {a1.code}, {p0.code}, {p1.code}, {r}, {cb});')
                return True
        if name in ('highbd_transpose4x8_8x4_low_sse2', 'highbd_transpose4x8_8x4_high_sse2') and len(args) == 8:
            ins = [self.place_from_addr(args[k]) for k in range(4)]
            outs = [self.place_from_addr(args[k]) for k in range(4, 8)]
            if all(ins) and all(outs) and (name + '_val') in self.safe_callees:
                self.line(f'[{", ".join(o.code for o in outs)}] = {name}_val({", ".join(x.code for x in ins)});')
                return True
        if name == 'highbd_transpose4x8_8x4_sse2' and len(args) == 12:
            ins = [self.place_from_addr(args[k]) for k in range(4)]
            outs = [self.place_from_addr(args[k]) for k in range(4, 12)]
            if all(ins) and all(outs) and (name + '_val') in self.safe_callees:
                self.line(f'[{", ".join(o.code for o in outs)}] = {name}_val([{", ".join(x.code for x in ins)}]);')
                return True
        if name in ('highbd_transpose8x8_low_sse2', 'highbd_transpose8x8_high_sse2') and len(args) == 12:
            ins = [self.place_from_addr(args[k]) for k in range(8)]
            outs = [self.place_from_addr(args[k]) for k in range(8, 12)]
            if all(ins) and all(outs) and (name + '_val') in self.safe_callees:
                self.line(f'[{", ".join(o.code for o in outs)}] = {name}_val([{", ".join(x.code for x in ins)}]);')
                return True
        if name == 'highbd_transpose8x8_sse2' and len(args) == 16:
            ins = [self.place_from_addr(args[k]) for k in range(8)]
            outs = [self.place_from_addr(args[k]) for k in range(8, 16)]
            if all(ins) and all(outs) and (name + '_val') in self.safe_callees:
                self.line(f'[{", ".join(o.code for o in outs)}] = {name}_val([{", ".join(x.code for x in ins)}]);')
                return True
        return False

    def _prepare_core_twin(self, n, allow_spill=False):
        """Prepare a call to a safe `_core` (or promoted `_ref`) twin.
        Returns `(core_name, rendered, ret_type, is_promoted_unsafe, spills)` or None."""
        if not isinstance(n.name, c_ast.ID):
            return None
        name = n.name.name
        if name not in self.core_twins:
            return None
        core_name, param_specs, ret_type = self.core_twins[name]
        args = n.args.exprs if n.args else []
        if len(args) != len(param_specs):
            return None
        saved_u = self.used_unsafe
        self.used_unsafe = False
        rendered = []
        mut_roots = []
        non_single_mut_roots = []
        read_roots = []
        single_rw_info = []  # (arg_idx, pl_place, elem, is_read, root)
        ok = True
        for arg_idx, (arg, spec) in enumerate(zip(args, param_specs)):
            mode = spec['mode']
            if mode == 'plain':
                t = spec['type']
                e = self.cast(self.as_int(self.expr(arg)) if is_int(t) else self.expr(arg), t)
                rendered.append(e.code)
                continue
            unwrapped = arg
            while isinstance(unwrapped, c_ast.Cast):
                unwrapped = unwrapped.expr
            if mode == 'single_ro':
                if isinstance(unwrapped, c_ast.ID) and unwrapped.name in self.by_val_deref_params:
                    rendered.append(rename(unwrapped.name))
                elif isinstance(unwrapped, c_ast.ID):
                    e = self.expr(unwrapped)
                    if e.typ[0] == 'ref' and e.typ[1] == spec['elem']:
                        rendered.append(f'*{e.code}')
                    elif e.typ[0] in ('arr', 'slice') and e.typ[1] == spec['elem']:
                        rendered.append(f'{e.code}[0]')
                    else:
                        ok = False
                        break
                else:
                    pl = self.place_from_addr(unwrapped)
                    if pl is None or pl.typ != spec['elem']:
                        ok = False
                        break
                    rendered.append(pl.code)
            elif mode == 'single_rw':
                if isinstance(unwrapped, c_ast.ID):
                    e = self.expr(unwrapped)
                    if e.typ[0] == 'ref' and not e.typ[2] and e.typ[1] == spec['elem']:
                        root = e.code.split('[')[0]
                        mut_roots.append(root)
                        single_rw_info.append((arg_idx, f'*{e.code}', spec['elem'], spec['read'], root))
                        rendered.append(e.code)
                    elif e.typ[0] in ('arr', 'slice') and e.typ[1] == spec['elem'] and (e.typ[0] == 'arr' or not e.typ[2]):
                        root = e.code.split('[')[0]
                        mut_roots.append(root)
                        single_rw_info.append((arg_idx, f'{e.code}[0]', spec['elem'], spec['read'], root))
                        rendered.append(f'&mut {e.code}[0]')
                    else:
                        ok = False
                        break
                else:
                    pl = self.place_from_addr(unwrapped)
                    if pl is None or pl.typ != spec['elem']:
                        ok = False
                        break
                    root = pl.code.split('[')[0].lstrip('*')
                    mut_roots.append(root)
                    single_rw_info.append((arg_idx, pl.code, spec['elem'], spec['read'], root))
                    rendered.append(f'&mut {pl.code}')
            elif mode in ('arr_ro', 'arr_rw'):
                if not isinstance(unwrapped, c_ast.ID):
                    ok = False
                    break
                e = self.expr(unwrapped)
                n_len = spec['len']
                if (self.closure_mode
                        and e.typ[0] == 'poff' and e.typ[2] == spec['elem']):
                    rendered.append(('__poff_arr__', e, mode, spec['elem'], n_len))
                    continue
                if e.typ[0] == 'arr' and e.typ[1] == spec['elem'] and e.typ[2] is not None and e.typ[2].isdigit() and int(e.typ[2]) >= n_len:
                    root = e.code.split('[')[0]
                    exact = int(e.typ[2]) == n_len
                    if mode == 'arr_ro':
                        read_roots.append(root)
                        rendered.append(f'&{e.code}' if exact else f'(&{e.code}[..{n_len}]).try_into().unwrap()')
                    else:
                        mut_roots.append(root)
                        non_single_mut_roots.append(root)
                        rendered.append(f'&mut {e.code}' if exact else f'(&mut {e.code}[..{n_len}]).try_into().unwrap()')
                elif e.typ[0] == 'slice' and e.typ[1] == spec['elem'] and e.typ[3] is not None and e.typ[3].isdigit() and int(e.typ[3]) >= n_len:
                    root = e.code.split('[')[0]
                    exact = int(e.typ[3]) == n_len
                    if mode == 'arr_ro':
                        read_roots.append(root)
                        if exact:
                            rendered.append(e.code if e.typ[2] else f'&*{e.code}')
                        else:
                            rendered.append(f'(&{e.code}[..{n_len}]).try_into().unwrap()')
                    elif not e.typ[2]:
                        mut_roots.append(root)
                        non_single_mut_roots.append(root)
                        rendered.append(e.code if exact else f'(&mut {e.code}[..{n_len}]).try_into().unwrap()')
                    else:
                        ok = False
                        break
                else:
                    ok = False
                    break
            elif mode in ('slice_ro', 'slice_rw'):
                if not isinstance(unwrapped, c_ast.ID):
                    ok = False
                    break
                e = self.expr(unwrapped)
                if e.typ[0] == 'arr' and e.typ[1] == spec['elem']:
                    root = e.code.split('[')[0]
                    if mode == 'slice_ro':
                        read_roots.append(root)
                        rendered.append(f'&{e.code}')
                    else:
                        mut_roots.append(root)
                        non_single_mut_roots.append(root)
                        rendered.append(f'&mut {e.code}')
                elif e.typ[0] == 'slice' and e.typ[1] == spec['elem']:
                    root = e.code.split('[')[0]
                    if mode == 'slice_ro':
                        read_roots.append(root)
                        rendered.append(e.code if e.typ[2] else f'&*{e.code}')
                    elif not e.typ[2]:
                        mut_roots.append(root)
                        non_single_mut_roots.append(root)
                        rendered.append(e.code)
                    else:
                        ok = False
                        break
                else:
                    ok = False
                    break
            else:
                ok = False
                break
        u = self.used_unsafe
        self.used_unsafe = saved_u
        is_promoted_unsafe = core_name in self.promoted_unsafe_fns
        if not ok or (u and not is_promoted_unsafe):
            return None
        spills = []
        if len(mut_roots) != len(set(mut_roots)) or (set(mut_roots) & set(read_roots)):
            if not allow_spill or ret_type[0] != 'void':
                return None
            if len(non_single_mut_roots) != len(set(non_single_mut_roots)) or (set(non_single_mut_roots) & set(read_roots)):
                return None
            # Spill colliding `single_rw` places into local temps so simultaneous `&mut` borrows stay disjoint.
            for arg_idx, pl_place, elem, is_read, root in single_rw_info:
                if mut_roots.count(root) > 1 or root in read_roots:
                    z = safe_zero(elem)
                    if not is_read and z is None:
                        return None
                    tmp = f'_rw_{arg_idx}'
                    init_expr = pl_place if is_read else z
                    rendered[arg_idx] = f'&mut {tmp}'
                    spills.append((tmp, init_expr, pl_place))
        has_poff_arr = any(isinstance(r, tuple) and r[0] == '__poff_arr__' for r in rendered)
        if is_promoted_unsafe or (self.closure_mode and has_poff_arr):
            if self.closure_mode:
                # Wrap call to promoted `_ref` unsafe helper in a closure so `{name}_body` stays 100% safe.
                key_parts = ['ref_twin', core_name]
                fn_types, cparams, cargs, bargs = [], [], [], []
                for idx_i, (arg, spec, rend) in enumerate(zip(args, param_specs, rendered)):
                    if isinstance(rend, tuple) and rend[0] == '__poff_arr__':
                        _, ae, amode, aelem, alen = rend
                        _, bid, _, _, isb = ae.typ
                        on = f'o{idx_i}'
                        key_parts.append(('poff_arr', bid, isb, amode, rust_type(aelem), alen))
                        fn_types.append('isize')
                        cparams.append(on)
                        bargs.append(ae.code)
                        pe = self._poff_ptr_expr(bid, on, isb)
                        if amode == 'arr_ro':
                            cargs.append(f'&*({pe} as *const [{rust_type(aelem)}; {alen}])')
                        else:
                            cargs.append(f'&mut *({pe} as *mut [{rust_type(aelem)}; {alen}])')
                    elif spec['mode'] == 'plain' and spec['type'][0] == 'ptr':
                        pt = spec['type']
                        ua = arg
                        while isinstance(ua, c_ast.Cast):
                            ua = ua.expr
                        if isinstance(ua, c_ast.UnaryOp) and ua.op == '&' and isinstance(ua.expr, c_ast.ID):
                            vname = ua.expr.name
                            vt = self.lookup(vname)
                            if vt[0] in ('int', 'float', 'bool', 'vec'):
                                if not pt[2] and vname not in self.mutable_vars:
                                    raise _ClosureBail('non-mut local passed as *mut to ref_twin')
                                ref_t = ('ref', vt, pt[2])
                                rname = f'a{idx_i}'
                                key_parts.append(('ref_local', rust_type(ref_t), rust_type(pt)))
                                fn_types.append(rust_type(ref_t))
                                cparams.append(rname)
                                bargs.append(f'{"&" if pt[2] else "&mut "}{rename(vname)}')
                                if pt[1] == vt:
                                    cargs.append(f'{rname} as {"*const _" if pt[2] else "*mut _"}')
                                else:
                                    cargs.append(f'{rname} as *{"const" if pt[2] else "mut"} {rust_type(vt)} as {rust_type(pt)}')
                                continue
                        e = self.expr(arg)
                        if e.typ[0] == 'arr':
                            e = self.decay(e)
                        if e.typ[0] == 'sptr':
                            _, bid, fname, elem_t, is_c, isb = e.typ
                            on = f'o{idx_i}'
                            key_parts.append(('sptr', bid, fname, isb, rust_type(pt)))
                            fn_types.append('isize')
                            cparams.append(on)
                            bargs.append(e.code)
                            base_e = self._poff_ptr_expr(bid, '0', isb)
                            pe = f'(*{base_e}).{fname}.offset({on})'
                            cargs.append(pe if pt == ('ptr', elem_t, is_c) else f'{pe} as {"*const _" if pt[2] else "*mut _"}')
                        elif e.typ[0] == 'dptr':
                            _, bid, elem_t, is_c, isb, di_var = e.typ
                            dn, on = f'di{idx_i}', f'o{idx_i}'
                            key_parts.append(('dptr', bid, isb, rust_type(pt)))
                            fn_types.extend(['isize', 'isize'])
                            cparams.extend([dn, on])
                            bargs.extend([di_var, e.code])
                            base_e = self._poff_ptr_expr(bid, dn, False)
                            orig_inner = self.closure_bases[bid][1][1]
                            meth = 'byte_offset' if (isb and elem_size(orig_inner) != 1) else 'offset'
                            pe = f'(*{base_e}).{meth}({on})'
                            cargs.append(pe if pt == ('ptr', elem_t, is_c) else f'{pe} as {"*const _" if pt[2] else "*mut _"}')
                        elif e.typ[0] == 'sptr_arr':
                            _, bid, fname, elem_t, is_c, isb, si_var = e.typ
                            sn, on = f'si{idx_i}', f'o{idx_i}'
                            key_parts.append(('sptr_arr', bid, fname, isb, rust_type(pt)))
                            fn_types.extend(['usize', 'isize'])
                            cparams.extend([sn, on])
                            bargs.extend([si_var, e.code])
                            base_e = self._poff_ptr_expr(bid, '0', isb)
                            pe = f'(*{base_e}).{fname}[{sn}].offset({on})'
                            cargs.append(pe if pt == ('ptr', elem_t, is_c) else f'{pe} as {"*const _" if pt[2] else "*mut _"}')
                        elif e.typ[0] == 'poffn':
                            _, bases, _, _, isb, sa_var = e.typ
                            pn = f'p{idx_i}'
                            key_parts.append(('poffn', bases, isb, rust_type(pt)))
                            if sa_var is not None:
                                sn = f'si{idx_i}'
                                fn_types.extend(['(u8, isize)', 'usize'])
                                cparams.extend([pn, sn])
                                bargs.extend([e.code, sa_var])
                                cargs.append(self._poffn_ptr_expr(bases, f'{pn}.0', f'{pn}.1', isb, pt, infer_ok=True, sa_si_var=sn))
                            else:
                                fn_types.append('(u8, isize)')
                                cparams.append(pn)
                                bargs.append(e.code)
                                cargs.append(self._poffn_ptr_expr(bases, f'{pn}.0', f'{pn}.1', isb, pt, infer_ok=True))
                        elif e.typ[0] == 'poff2':
                            _, b0, b1, _, _, isb = e.typ
                            pn = f'p{idx_i}'
                            key_parts.append(('poff2', b0, b1, isb, rust_type(pt)))
                            fn_types.append('(bool, isize)')
                            cparams.append(pn)
                            bargs.append(e.code)
                            cargs.append(self._poff2_ptr_expr(b0, b1, f'{pn}.0', f'{pn}.1', isb, pt, infer_ok=True))
                        elif e.typ[0] == 'poff':
                            _, bid, _, _, isb = e.typ
                            on = f'o{idx_i}'
                            key_parts.append(('poff', bid, isb, rust_type(pt)))
                            fn_types.append('isize')
                            cparams.append(on)
                            bargs.append(e.code)
                            cargs.append(self._poff_ptr_expr(bid, on, isb, pt, infer_ok=True))
                        else:
                            raise _ClosureBail(f'ref_twin non-poff ptr arg {e.typ}')
                    else:
                        rt_s = rust_type(spec['type'])
                        vn = f'a{idx_i}'
                        key_parts.append(('val', rt_s))
                        fn_types.append(rt_s)
                        cparams.append(vn)
                        bargs.append(rend)
                        cargs.append(vn)
                ret_s = '' if ret_type[0] == 'void' else f' -> {rust_type(ret_type)}'
                rt_clos = f'|{", ".join(cparams)}| unsafe {{ {core_name}({", ".join(cargs)}) }}'
                rt_desc = None
                if has_poff_arr:
                    kps_rt = key_parts[2:]
                    if (len(kps_rt) == 3 and kps_rt[0][0] == 'poff' and not kps_rt[0][2]
                            and kps_rt[1][0] == 'val'
                            and kps_rt[2][0] == 'poff_arr' and not kps_rt[2][2] and kps_rt[2][3] == 'arr_rw'
                            and param_specs[0]['type'][2]):
                        b0, b2 = kps_rt[0][1], kps_rt[2][1]
                        se0, _, sc0 = self.closure_bases[b0]
                        se2, _, sc2 = self.closure_bases[b2]
                        if not sc2:
                            p0 = se0 if sc0 else f'{se0}.cast_const()'
                            rt_clos = f'_c1a1_rm({p0}, {se2}, {core_name})'
                    elif (len(kps_rt) == 4 and kps_rt[0][0] == 'poff' and not kps_rt[0][2]
                            and kps_rt[1][0] == 'val'
                            and kps_rt[2][0] == 'poff_arr' and not kps_rt[2][2] and kps_rt[2][3] == 'arr_rw'
                            and kps_rt[3][0] == 'val'
                            and param_specs[0]['type'][2]):
                        b0, b2 = kps_rt[0][1], kps_rt[2][1]
                        se0, _, sc0 = self.closure_bases[b0]
                        se2, _, sc2 = self.closure_bases[b2]
                        if not sc2:
                            p0 = se0 if sc0 else f'{se0}.cast_const()'
                            rt_clos = f'_c1a1_rm_a1({p0}, {se2}, {core_name})'
                    elif (len(kps_rt) == 4 and kps_rt[0][0] == 'poff' and not kps_rt[0][2]
                            and kps_rt[1][0] == 'poff_arr' and not kps_rt[1][2] and kps_rt[1][3] == 'arr_rw'
                            and kps_rt[2][0] == 'val' and kps_rt[3][0] == 'val'
                            and param_specs[0]['type'][2]):
                        b0, b1 = kps_rt[0][1], kps_rt[1][1]
                        se0, _, sc0 = self.closure_bases[b0]
                        se1, _, sc1 = self.closure_bases[b1]
                        if not sc1:
                            p0 = se0 if sc0 else f'{se0}.cast_const()'
                            rt_clos = f'_c1rm_a2({p0}, {se1}, {core_name})'
                elif all(kp[0] in ('poff', 'val', 'ref_local') for kp in key_parts[2:]):
                    rt_kps = []
                    for kp, spec in zip(key_parts[2:], param_specs):
                        if kp[0] == 'ref_local':
                            pt_r = spec['type']
                            rt_kps.append(('ref_local', kp[1], kp[2], True, kp[1].split()[-1]))
                        else:
                            rt_kps.append(kp)
                    rt_desc = ('call_simple', core_name, ret_type, rt_kps, [sp['type'] for sp in param_specs], None)
                op = self._reg_op(tuple(key_parts), f'impl Fn({", ".join(fn_types)}){ret_s}',
                                  rt_clos,
                                  desc=rt_desc)
                return (op, bargs, ret_type, False, spills)
            self.used_unsafe = True
        return (core_name, rendered, ret_type, is_promoted_unsafe, spills)

    def _try_body_twin_expr(self, n):
        """When `closure_mode` is active and `n` calls a private `static` helper registered in
        `self.body_twins`, call its safe `{name}_body` directly by forwarding safe closures."""
        if not isinstance(n.name, c_ast.ID):
            return None
        cname = n.name.name
        if cname not in self.body_twins:
            return None
        info = self.body_twins[cname]
        args = n.args.exprs if n.args else []
        params = info['params']
        if len(args) != len(params):
            return None

        # Evaluate all arguments cleanly; bail back to None if any pointer arg isn't a simple `poff`.
        saved_ops = list(self.closure_ops)
        saved_op_map = dict(self.closure_op_map)
        saved_bases = dict(self.closure_bases)
        saved_setup = list(self.closure_shim_setup)
        saved_derived = dict(self.closure_derived_map)
        def _try_safe_arr_base(node):
            """Look up a non-hoisted local/global array or slice without decaying it in closure_mode."""
            while isinstance(node, c_ast.Cast):
                node = node.expr
            if isinstance(node, c_ast.ID):
                nm = node.name
                if nm not in self.closure_hoisted_arrs:
                    for sc in reversed(self.scopes):
                        if nm in sc:
                            t_a = sc[nm]
                            if t_a[0] in ('arr', 'slice'):
                                code_a = f'{rename(nm)}.0' if nm in self.aligned_locals else rename(nm)
                                return (code_a, t_a[1])
                            return None
                    if nm in self.globals and self.globals[nm][0] == 'arr':
                        code_a = f'{rename(nm)}.0' if nm in self.aligned_globals else rename(nm)
                        return (code_a, self.globals[nm][1])
            return None

        try:
            ptr_arg_map = {}  # helper_param_rn -> (c_bid, c_off_code, c_elem, c_is_bytes, h_elem)
            val_arg_codes = []
            poff_ref_spills = []  # (tmp_name, rd_code, wr_code_fn)
            ref_params_map = info.get('ref_params', {})
            for arg_idx, (a, (pn, pt)) in enumerate(zip(args, params)):
                rn = rename(pn)
                if pn in ref_params_map:
                    rt_p = ref_params_map[pn]
                    ua = a
                    while isinstance(ua, c_ast.Cast):
                        ua = ua.expr
                    pl = self.place_from_addr(ua)
                    if pl is not None and pl.typ == rt_p[1]:
                        val_arg_codes.append(f'{"&" if rt_p[2] else "&mut "}{pl.code}')
                        continue
                    ae_r = self._try_expr_no_bail(ua)
                    if ae_r is not None and ae_r.typ[0] == 'ref' and ae_r.typ[1] == rt_p[1] and (rt_p[2] or not ae_r.typ[2]):
                        val_arg_codes.append(f'&*{ae_r.code}' if (rt_p[2] and not ae_r.typ[2]) else ae_r.code)
                        continue
                    ae = self._try_poff_arg(ua)
                    if ae is not None and ae.typ[0] == 'poff' and ae.typ[2] == rt_p[1]:
                        if rt_p[2]:
                            val_arg_codes.append(f'&({self._closure_read(ae, unaligned=False).code})')
                            continue
                        tmp_nm = f'_prw_{arg_idx}'
                        init_code = self._closure_read(ae, unaligned=False).code
                        wr_s = self._closure_write(ae, tmp_nm, '=', unaligned=False)
                        poff_ref_spills.append((tmp_nm, init_code, wr_s))
                        val_arg_codes.append(f'&mut {tmp_nm}')
                        continue
                    raise _ClosureBail('body_twin non-place ref_param')
                if pt[0] == 'ptr':
                    ae_p = self._try_poff_arg(a)
                    if ae_p is not None and '{' not in ae_p.code:
                        if ae_p.typ[0] == 'poff':
                            _, c_bid, c_elem, _, c_is_bytes = ae_p.typ
                            ptr_arg_map[rn] = ('poff', c_bid, ae_p.code, c_elem, c_is_bytes, pt[1])
                            continue
                        elif ae_p.typ[0] == 'poff2':
                            _, cb0, cb1, c_elem, _, c_is_bytes = ae_p.typ
                            ptr_arg_map[rn] = ('poff2', cb0, cb1, ae_p.code, c_elem, c_is_bytes, pt[1])
                            continue
                    ae_sp = self._try_expr_no_bail(a)
                    if ae_sp is not None:
                        if ae_sp.typ[0] == 'poffn':
                            _, cbases, c_elem, _, c_is_bytes, c_sav = ae_sp.typ
                            ptr_arg_map[rn] = ('poffn', cbases, ae_sp.code, c_elem, c_is_bytes, c_sav, pt[1])
                            continue
                        if ae_sp.typ[0] == 'sptr_arr' and '{' not in ae_sp.code:
                            _, c_bid, c_fn, c_elem, _, c_is_bytes, c_siv = ae_sp.typ
                            ptr_arg_map[rn] = ('sptr_arr', c_bid, c_fn, ae_sp.code, c_elem, c_is_bytes, c_siv, pt[1])
                            continue
                        if ae_sp.typ[0] == 'sptr' and '{' not in ae_sp.code:
                            _, c_bid, c_fn, c_elem, c_ic, c_is_bytes = ae_sp.typ
                            ptr_arg_map[rn] = ('sptr', c_bid, c_fn, ae_sp.code, c_elem, c_ic, c_is_bytes, pt[1])
                            continue
                    ua = a
                    while isinstance(ua, c_ast.Cast):
                        ua = ua.expr
                    if isinstance(ua, c_ast.UnaryOp) and ua.op == '&' and isinstance(ua.expr, c_ast.ArrayRef):
                        sa = _try_safe_arr_base(ua.expr.name)
                        if sa is not None:
                            oa_s = self.cast(self.as_int(self.expr(ua.expr.subscript)), ('int', 'isize'))
                            ptr_arg_map[rn] = ('safe_arr', sa[0], sa[1], oa_s.code, pt[1])
                            continue
                        ba_s = self._try_expr_no_bail(ua.expr.name)
                        if ba_s is not None and ba_s.typ[0] in ('arr', 'slice') and '{' not in ba_s.code:
                            oa_s = self.cast(self.as_int(self.expr(ua.expr.subscript)), ('int', 'isize'))
                            ptr_arg_map[rn] = ('safe_arr', ba_s.code, ba_s.typ[1], oa_s.code, pt[1])
                            continue
                    if isinstance(ua, c_ast.BinaryOp) and ua.op == '+':
                        sa = _try_safe_arr_base(ua.left)
                        if sa is not None:
                            oa_s = self.cast(self.as_int(self.expr(ua.right)), ('int', 'isize'))
                            ptr_arg_map[rn] = ('safe_arr', sa[0], sa[1], oa_s.code, pt[1])
                            continue
                        ba_s = self._try_expr_no_bail(ua.left)
                        if ba_s is not None and ba_s.typ[0] in ('arr', 'slice') and '{' not in ba_s.code:
                            oa_s = self.cast(self.as_int(self.expr(ua.right)), ('int', 'isize'))
                            ptr_arg_map[rn] = ('safe_arr', ba_s.code, ba_s.typ[1], oa_s.code, pt[1])
                            continue
                    sa = _try_safe_arr_base(ua)
                    if sa is not None:
                        ptr_arg_map[rn] = ('safe_arr', sa[0], sa[1], '0_isize', pt[1])
                        continue
                    ae = self._try_expr_no_bail(ua)
                    if ae is not None and ae.typ[0] in ('arr', 'slice') and '{' not in ae.code:
                        ptr_arg_map[rn] = ('safe_arr', ae.code, ae.typ[1], '0_isize', pt[1])
                        continue
                    # Single-value closure lowering is ONLY sound for true scalar local variables (`&local`),
                    # NEVER for array elements (`&arr[k]`) which callees may index at offsets > 0.
                    if isinstance(ua, c_ast.UnaryOp) and ua.op == '&' and isinstance(ua.expr, c_ast.ID):
                        pl_v = self.place_from_addr(ua)
                        if pl_v is not None and '{' not in pl_v.code:
                            assert '[' not in pl_v.code, f'refusing safe_val lowering on indexed place {pl_v.code}'
                            ptr_arg_map[rn] = ('safe_val', pl_v.code, pl_v.typ, pt[1])
                            continue
                    raise _ClosureBail('body_twin non-poff arg')
                elif pt[0] == 'ref':
                    # Promoted `_ref` helper parameter (`&mut __m128i` or `&mut u32`)
                    ua = a
                    while isinstance(ua, c_ast.Cast):
                        ua = ua.expr
                    pl = self.place_from_addr(ua)
                    if pl is not None and pl.typ == pt[1]:
                        val_arg_codes.append(f'&mut {pl.code}')
                    else:
                        ae_ref = self._try_expr_no_bail(ua)
                        if ae_ref is not None and ae_ref.typ == pt:
                            val_arg_codes.append(ae_ref.code)
                        else:
                            ae = self._try_poff_arg(ua)
                            if ae is not None and ae.typ[0] == 'poff' and ae.typ[2] == pt[1] and not pt[2]:
                                tmp_nm = f'_prw_{arg_idx}'
                                if pn in info.get('wo_refs', ()) and safe_zero(pt[1]) is not None:
                                    init_code = safe_zero(pt[1])
                                else:
                                    init_code = self._closure_read(ae, unaligned=False).code
                                wr_s = self._closure_write(ae, tmp_nm, '=', unaligned=False)
                                poff_ref_spills.append((tmp_nm, init_code, wr_s))
                                val_arg_codes.append(f'&mut {tmp_nm}')
                            else:
                                raise _ClosureBail('body_twin non-place ref')
                elif pt[0] == 'slice':
                    ua = a
                    while isinstance(ua, c_ast.Cast):
                        ua = ua.expr
                    if isinstance(ua, c_ast.BinaryOp) and ua.op == '+':
                        base_a = self.expr(ua.left)
                        off_a = self.as_int(self.expr(ua.right))
                        if base_a.typ[0] in ('arr', 'slice') and base_a.typ[1] == pt[1] and (pt[2] or not (base_a.typ[0] == 'slice' and base_a.typ[2])):
                            amp = '&' if pt[2] else '&mut '
                            if pt[3] is not None:
                                sl = f'({amp}{base_a.code}[({off_a.code}) as usize..({off_a.code}) as usize + {pt[3]}]).try_into().unwrap()'
                            else:
                                sl = f'{amp}{base_a.code}[({off_a.code}) as usize..]'
                            val_arg_codes.append(sl)
                            continue
                    ae = self.expr(ua)
                    if ae.typ[0] == 'arr' and ae.typ[1] == pt[1]:
                        amp = '&' if pt[2] else '&mut '
                        if pt[3] is not None and ae.typ[2] != pt[3]:
                            val_arg_codes.append(f'({amp}{ae.code}[..{pt[3]}]).try_into().unwrap()')
                        else:
                            val_arg_codes.append(f'{amp}{ae.code}')
                    elif ae.typ[0] == 'slice' and ae.typ[1] == pt[1]:
                        val_arg_codes.append(ae.code if (pt[2] == ae.typ[2]) else f'&*{ae.code}')
                    else:
                        raise _ClosureBail('body_twin non-slice arg')
                else:
                    ua = a
                    while isinstance(ua, c_ast.Cast):
                        ua = ua.expr
                    pl = self.place_from_addr(ua)
                    if pl is not None and pl.typ == pt:
                        val_arg_codes.append(pl.code)
                    else:
                        ae = self.cast(self.as_int(self.expr(a)) if is_int(pt) else self.expr(a), pt)
                        val_arg_codes.append(ae.code)

            def _map_offset(h_bid, h_is_bytes, o_var):
                """Return (c_bid, c_is_bytes_needed, caller_off_expr_using_o_var)."""
                if h_bid not in ptr_arg_map:
                    # Derived base (e.g. CONVERT_TO_SHORTPTR of a helper param)
                    if h_bid in info.get('derived_bases', {}):
                        dkind, src_rn = info['derived_bases'][h_bid]
                        ent_s = ptr_arg_map.get(src_rn)
                        if not ent_s or ent_s[0] != 'poff' or ent_s[2] != '0_isize':
                            raise _ClosureBail(f'body_twin derived base {h_bid}')
                        c_src_bid = ent_s[1]
                        dkey = (dkind, c_src_bid)
                        if dkey not in self.closure_derived_map:
                            se_s, _, _ = self.closure_bases[c_src_bid]
                            dbid = f'_b_{len(self.closure_bases)}'
                            if dkind == 'shortptr':
                                self.closure_shim_setup.append(f'let {dbid} = ({se_s}.addr() << 1) as *mut u16;')
                                self.closure_bases[dbid] = (dbid, ('int', 'u16'), False)
                            else:
                                self.closure_shim_setup.append(f'let {dbid} = ({se_s}.addr() >> 1) as *mut u8;')
                                self.closure_bases[dbid] = (dbid, ('int', 'u8'), False)
                            self.closure_derived_map[dkey] = dbid
                        c_dbid = self.closure_derived_map[dkey]
                        return c_dbid, h_is_bytes, o_var
                    # Static global `_g_*` base
                    if h_bid in info['static_bases']:
                        self.closure_bases.setdefault(h_bid, info['static_bases'][h_bid])
                        return h_bid, h_is_bytes, o_var
                    raise _ClosureBail(f'body_twin unknown base {h_bid}')
                ent = ptr_arg_map[h_bid]
                if ent[0] == 'safe_arr':
                    raise _ClosureBail(f'array decay of {ent[1]}')
                if ent[0] != 'poff':
                    raise _ClosureBail('body_twin poff2 in non-rw op')
                _, c_bid, c_off, c_elem, c_is_bytes, h_elem = ent
                c_base_elem = self.closure_bases[c_bid][1]
                h_sz = 1 if h_is_bytes else elem_size(h_elem)
                c_sz = 1 if c_is_bytes else elem_size(c_base_elem)
                if h_sz is None or c_sz is None:
                    raise _ClosureBail('body_twin unknown elem_size')
                if h_sz == c_sz:
                    need_bytes = c_is_bytes
                    if o_var == '0':
                        return c_bid, need_bytes, c_off
                    if c_off == '0_isize':
                        return c_bid, need_bytes, o_var
                    return c_bid, need_bytes, f'({c_off}) + {o_var}'
                # Convert both to byte offsets!
                c_off_b = c_off if (c_is_bytes or c_off == '0_isize' or c_sz == 1) else f'({c_off}) * {c_sz}_isize'
                if o_var == '0':
                    return c_bid, True, c_off_b
                o_b = o_var if h_sz == 1 else f'({o_var}) * {h_sz}_isize'
                if c_off_b == '0_isize':
                    return c_bid, True, o_b
                return c_bid, True, f'({c_off_b}) + {o_b}'

            def _map_poff2_rw(h_bid, h_is_bytes):
                ent = ptr_arg_map.get(h_bid)
                if not ent or ent[0] != 'poff2':
                    return None
                _, cb0, cb1, c_code, c_elem, c_is_bytes, h_elem = ent
                h_sz = 1 if h_is_bytes else elem_size(h_elem)
                s0 = 1 if c_is_bytes else elem_size(self.closure_bases[cb0][1])
                s1 = 1 if c_is_bytes else elem_size(self.closure_bases[cb1][1])
                if h_sz is None or s0 is None or s1 is None or s0 != s1:
                    raise _ClosureBail('body_twin poff2 elem mismatch')
                if h_sz == s0:
                    return cb0, cb1, c_is_bytes, c_code, 'o'
                o_b = 'o' if h_sz == 1 else f'(o) * {h_sz}_isize'
                return cb0, cb1, True, c_code, o_b

            fwd_clos_args = []
            safe_arr_reads = set()
            safe_arr_writes = set()
            for desc in info['ops_descs']:
                kind = desc[0]
                if kind == 'read':
                    _, h_bid, elem_t, h_isb, unaligned = desc
                    ent_h = ptr_arg_map.get(h_bid)
                    if ent_h is not None and ent_h[0] == 'safe_arr':
                        _, arr_c, c_elem, off_c, h_elem = ent_h
                        if arr_c in safe_arr_writes:
                            raise _ClosureBail(f'aliased read/write safe_arr {arr_c}')
                        if not h_isb and elem_t == c_elem and elem_size(h_elem) == elem_size(c_elem):
                            safe_arr_reads.add(arr_c)
                            idx_e = 'o as usize' if off_c == '0_isize' else f'(({off_c}) + o) as usize'
                            fwd_clos_args.append(f'|o: isize| {arr_c}[{idx_e}]')
                            continue
                        raise _ClosureBail(f'array decay of {arr_c}')
                    if ent_h is not None and ent_h[0] == 'safe_val':
                        _, val_c, c_elem, h_elem = ent_h
                        assert '[' not in val_c, f'refusing offset-0 safe_val closure on indexed expression {val_c}'
                        if val_c in safe_arr_writes:
                            raise _ClosureBail(f'aliased read/write safe_val {val_c}')
                        if not h_isb and elem_t == c_elem and elem_size(h_elem) == elem_size(c_elem):
                            safe_arr_reads.add(val_c)
                            fwd_clos_args.append(f'|o: isize| {{ debug_assert_eq!(o, 0); {val_c} }}')
                            continue
                        raise _ClosureBail(f'body_twin safe_val mismatch {val_c}')
                    if ent_h is not None and ent_h[0] == 'poffn':
                        _, cbases, c_code, c_elem, c_isb, c_sav, h_elem = ent_h
                        if c_sav is not None or c_isb != h_isb or elem_size(h_elem) != elem_size(c_elem):
                            raise _ClosureBail('body_twin poffn read mismatch')
                        rt = rust_type(elem_t)
                        k_rn = ('readn', cbases, rt, c_isb, unaligned)
                        if unaligned and not c_isb and len(cbases) == 3 and all(isinstance(b, str) for b in cbases):
                            els = [self.closure_bases[b][1] for b in cbases]
                            if len(set(els)) == 1:
                                ps_c = [e if c else f'{e}.cast_const()' for e, _, c in (self.closure_bases[b] for b in cbases)]
                                cl_n = f'_rdu_sel3([{", ".join(ps_c)}])'
                            else:
                                pe_n = self._poffn_ptr_expr(cbases, 's', 'o', c_isb, ('ptr', elem_t, True))
                                cl_n = f'|(s, o)| unsafe {{ core::ptr::read_unaligned({pe_n}) }}'
                        else:
                            pe_n = self._poffn_ptr_expr(cbases, 's', 'o', c_isb, ('ptr', elem_t, True))
                            cl_n = f'|(s, o)| unsafe {{ core::ptr::read_unaligned({pe_n}) }}' if unaligned else f'|(s, o)| unsafe {{ *({pe_n}) }}'
                        c_op = self._reg_op(k_rn, f'impl Fn((u8, isize)) -> {rt}', cl_n)
                        fwd_clos_args.append(f'|o| {{ let _p = {c_code}; {c_op}((_p.0, _p.1 + o)) }}')
                        continue
                    if ent_h is not None and ent_h[0] == 'sptr_arr':
                        _, c_bid, c_fn, c_off, c_elem, c_isb, c_siv, h_elem = ent_h
                        if c_isb != h_isb or elem_size(h_elem) != elem_size(c_elem):
                            raise _ClosureBail('body_twin sptr_arr read mismatch')
                        rt = rust_type(elem_t)
                        k_sa = ('sptr_arr_read', c_bid, c_fn, rt, c_isb, unaligned)
                        b_se, b_el, _ = self.closure_bases[c_bid]
                        is_arr_field = (b_el[0] == 'struct' and ftype_parse(self.structs[b_el[1]][c_fn])[0] == 'arr')
                        if not c_isb and is_arr_field:
                            if unaligned:
                                cl_s = f'_rdu_tab(&raw const (*{b_se}).{c_fn})'
                            elif elem_t == c_elem:
                                cl_s = f'_rd_tab(&raw const (*{b_se}).{c_fn})'
                            else:
                                pe_s = f'(*{self._poff_ptr_expr(c_bid, "0", c_isb)}).{c_fn}[si].offset(o) as *const {rt}'
                                cl_s = f'|si, o| unsafe {{ *({pe_s}) }}'
                        else:
                            pe_s = f'(*{self._poff_ptr_expr(c_bid, "0", c_isb)}).{c_fn}[si].offset(o)'
                            if elem_t != c_elem:
                                pe_s = f'{pe_s} as *const {rt}'
                            cl_s = f'|si, o| unsafe {{ core::ptr::read_unaligned({pe_s}) }}' if unaligned else f'|si, o| unsafe {{ *({pe_s}) }}'
                        c_op = self._reg_op(k_sa, f'impl Fn(usize, isize) -> {rt}', cl_s)
                        oe = 'o' if c_off == '0_isize' else f'({c_off}) + o'
                        fwd_clos_args.append(f'|o| {c_op}({c_siv}, {oe})')
                        continue
                    if ent_h is not None and ent_h[0] == 'sptr':
                        _, c_bid, c_fn, c_off, c_elem, c_ic, c_isb, h_elem = ent_h
                        if c_isb != h_isb or elem_size(h_elem) != elem_size(c_elem):
                            raise _ClosureBail('body_twin sptr read mismatch')
                        rt = rust_type(elem_t)
                        se_s = self.closure_bases[c_bid][0]
                        fp_c = f'(*{se_s}).{c_fn}'
                        if not c_ic:
                            fp_c = f'{fp_c}.cast_const()'
                        if not c_isb and not unaligned and elem_t == c_elem:
                            cl_sp = f'_rd({fp_c})'
                        elif not c_isb and unaligned:
                            cl_sp = f'_rdu({fp_c})'
                        else:
                            raise _ClosureBail('body_twin sptr byte read')
                        c_op = self._reg_op(('fpread_ref', c_bid, c_fn, rt, unaligned), f'impl Fn(isize) -> {rt}', cl_sp)
                        fwd_clos_args.append(f'&{c_op}' if c_off == '0_isize' else f'|o| {c_op}(({c_off}) + o)')
                        continue
                    p2 = _map_poff2_rw(h_bid, h_isb)
                    if p2 is not None:
                        cb0, cb1, c_isb, c_code, o_e = p2
                        rt = rust_type(elem_t)
                        def _mk_rd2(cb):
                            k_r = ('read', cb, rt, c_isb, unaligned)
                            if unaligned:
                                pe_r = self._poff_ptr_expr(cb, 'o', c_isb, ('ptr', elem_t, True), infer_ok=True)
                                cl_r = f'|o| unsafe {{ core::ptr::read_unaligned({pe_r}) }}'
                            else:
                                pe_r = self._poff_ptr_expr(cb, 'o', c_isb, ('ptr', elem_t, True), infer_ok=False)
                                cl_r = f'|o| unsafe {{ *({pe_r}) }}' if ' as ' in pe_r else f'|o| unsafe {{ *{pe_r} }}'
                            return self._reg_op(k_r, f'impl Fn(isize) -> {rt}', cl_r,
                                                desc=('read', cb, elem_t, c_isb, unaligned))
                        op0, op1 = _mk_rd2(cb0), _mk_rd2(cb1)
                        c_off_e = f'({c_code}.1)' if (c_isb == ptr_arg_map[h_bid][5] or elem_size(self.closure_bases[cb0][1]) == 1) else f'({c_code}.1) * {elem_size(self.closure_bases[cb0][1])}_isize'
                        if op0 == op1:
                            fwd_clos_args.append(f'|o| {op0}({c_off_e} + {o_e})')
                        else:
                            fwd_clos_args.append(f'|o| if {c_code}.0 {{ {op1}({c_off_e} + {o_e}) }} else {{ {op0}({c_off_e} + {o_e}) }}')
                        continue
                    c_bid, c_isb, off_e = _map_offset(h_bid, h_isb, 'o')
                    rt = rust_type(elem_t)
                    key = ('read', c_bid, rt, c_isb, unaligned)
                    if unaligned:
                        pe = self._poff_ptr_expr(c_bid, 'o', c_isb, ('ptr', elem_t, True), infer_ok=True)
                        clos = f'|o| unsafe {{ core::ptr::read_unaligned({pe}) }}'
                    else:
                        pe = self._poff_ptr_expr(c_bid, 'o', c_isb, ('ptr', elem_t, True), infer_ok=False)
                        clos = f'|o| unsafe {{ *({pe}) }}' if ' as ' in pe else f'|o| unsafe {{ *{pe} }}'
                    c_op = self._reg_op(key, f'impl Fn(isize) -> {rt}', clos,
                                        desc=('read', c_bid, elem_t, c_isb, unaligned))
                    fwd_clos_args.append(f'&{c_op}' if off_e == 'o' else f'|o| {c_op}({off_e})')
                elif kind == 'write':
                    _, op_str, h_bid, elem_t, h_isb, unaligned = desc
                    ent_h = ptr_arg_map.get(h_bid)
                    if ent_h is not None and ent_h[0] == 'safe_arr' and info.get('mut_writes'):
                        _, arr_c, c_elem, off_c, h_elem = ent_h
                        if arr_c in safe_arr_reads or arr_c in safe_arr_writes:
                            raise _ClosureBail(f'aliased write safe_arr {arr_c}')
                        if not h_isb and elem_t == c_elem and elem_size(h_elem) == elem_size(c_elem):
                            safe_arr_writes.add(arr_c)
                            idx_e = 'o as usize' if off_c == '0_isize' else f'(({off_c}) + o) as usize'
                            fwd_clos_args.append(f'|o: isize, v| {arr_c}[{idx_e}] {op_str} v')
                            continue
                        raise _ClosureBail(f'array decay of {arr_c}')
                    if ent_h is not None and ent_h[0] == 'safe_val' and info.get('mut_writes'):
                        _, val_c, c_elem, h_elem = ent_h
                        assert '[' not in val_c, f'refusing offset-0 safe_val write on indexed expression {val_c}'
                        if val_c in safe_arr_reads or val_c in safe_arr_writes:
                            raise _ClosureBail(f'aliased write safe_val {val_c}')
                        if not h_isb and elem_t == c_elem and elem_size(h_elem) == elem_size(c_elem):
                            safe_arr_writes.add(val_c)
                            fwd_clos_args.append(f'|o: isize, v| {{ debug_assert_eq!(o, 0); {val_c} {op_str} v; }}')
                            continue
                        raise _ClosureBail(f'body_twin safe_val write mismatch {val_c}')
                    if ent_h is not None and ent_h[0] == 'poffn':
                        _, cbases, c_code, c_elem, c_isb, c_sav, h_elem = ent_h
                        if c_sav is not None or c_isb != h_isb or elem_size(h_elem) != elem_size(c_elem):
                            raise _ClosureBail('body_twin poffn read mismatch')
                        rt = rust_type(elem_t)
                        k_rn = ('readn', cbases, rt, c_isb, unaligned)
                        if unaligned and not c_isb and len(cbases) == 3 and all(isinstance(b, str) for b in cbases):
                            els = [self.closure_bases[b][1] for b in cbases]
                            if len(set(els)) == 1:
                                ps_c = [e if c else f'{e}.cast_const()' for e, _, c in (self.closure_bases[b] for b in cbases)]
                                cl_n = f'_rdu_sel3([{", ".join(ps_c)}])'
                            else:
                                pe_n = self._poffn_ptr_expr(cbases, 's', 'o', c_isb, ('ptr', elem_t, True))
                                cl_n = f'|(s, o)| unsafe {{ core::ptr::read_unaligned({pe_n}) }}'
                        else:
                            pe_n = self._poffn_ptr_expr(cbases, 's', 'o', c_isb, ('ptr', elem_t, True))
                            cl_n = f'|(s, o)| unsafe {{ core::ptr::read_unaligned({pe_n}) }}' if unaligned else f'|(s, o)| unsafe {{ *({pe_n}) }}'
                        c_op = self._reg_op(k_rn, f'impl Fn((u8, isize)) -> {rt}', cl_n)
                        fwd_clos_args.append(f'|o| {{ let _p = {c_code}; {c_op}((_p.0, _p.1 + o)) }}')
                        continue
                    if ent_h is not None and ent_h[0] == 'sptr_arr':
                        _, c_bid, c_fn, c_off, c_elem, c_isb, c_siv, h_elem = ent_h
                        if c_isb != h_isb or elem_size(h_elem) != elem_size(c_elem):
                            raise _ClosureBail('body_twin sptr_arr read mismatch')
                        rt = rust_type(elem_t)
                        k_sa = ('sptr_arr_read', c_bid, c_fn, rt, c_isb, unaligned)
                        b_se, b_el, _ = self.closure_bases[c_bid]
                        is_arr_field = (b_el[0] == 'struct' and ftype_parse(self.structs[b_el[1]][c_fn])[0] == 'arr')
                        if not c_isb and is_arr_field:
                            if unaligned:
                                cl_s = f'_rdu_tab(&raw const (*{b_se}).{c_fn})'
                            elif elem_t == c_elem:
                                cl_s = f'_rd_tab(&raw const (*{b_se}).{c_fn})'
                            else:
                                pe_s = f'(*{self._poff_ptr_expr(c_bid, "0", c_isb)}).{c_fn}[si].offset(o) as *const {rt}'
                                cl_s = f'|si, o| unsafe {{ *({pe_s}) }}'
                        else:
                            pe_s = f'(*{self._poff_ptr_expr(c_bid, "0", c_isb)}).{c_fn}[si].offset(o)'
                            if elem_t != c_elem:
                                pe_s = f'{pe_s} as *const {rt}'
                            cl_s = f'|si, o| unsafe {{ core::ptr::read_unaligned({pe_s}) }}' if unaligned else f'|si, o| unsafe {{ *({pe_s}) }}'
                        c_op = self._reg_op(k_sa, f'impl Fn(usize, isize) -> {rt}', cl_s)
                        oe = 'o' if c_off == '0_isize' else f'({c_off}) + o'
                        fwd_clos_args.append(f'|o| {c_op}({c_siv}, {oe})')
                        continue
                    if ent_h is not None and ent_h[0] == 'sptr':
                        _, c_bid, c_fn, c_off, c_elem, c_ic, c_isb, h_elem = ent_h
                        if c_isb != h_isb or elem_size(h_elem) != elem_size(c_elem):
                            raise _ClosureBail('body_twin sptr read mismatch')
                        rt = rust_type(elem_t)
                        se_s = self.closure_bases[c_bid][0]
                        fp_c = f'(*{se_s}).{c_fn}'
                        if not c_ic:
                            fp_c = f'{fp_c}.cast_const()'
                        if not c_isb and not unaligned and elem_t == c_elem:
                            cl_sp = f'_rd({fp_c})'
                        elif not c_isb and unaligned:
                            cl_sp = f'_rdu({fp_c})'
                        else:
                            raise _ClosureBail('body_twin sptr byte read')
                        c_op = self._reg_op(('fpread_ref', c_bid, c_fn, rt, unaligned), f'impl Fn(isize) -> {rt}', cl_sp)
                        fwd_clos_args.append(f'&{c_op}' if c_off == '0_isize' else f'|o| {c_op}(({c_off}) + o)')
                        continue
                    p2 = _map_poff2_rw(h_bid, h_isb)
                    if p2 is not None:
                        cb0, cb1, c_isb, c_code, o_e = p2
                        rt = rust_type(elem_t)
                        def _mk_wr2(cb):
                            k_w = ('write', op_str, cb, rt, c_isb, unaligned)
                            if unaligned and op_str == '=':
                                pe_w = self._poff_ptr_expr(cb, 'o', c_isb, ('ptr', elem_t, False), infer_ok=True)
                                cl_w = f'|o, v| unsafe {{ core::ptr::write_unaligned({pe_w}, v) }}'
                            else:
                                pe_w = self._poff_ptr_expr(cb, 'o', c_isb, ('ptr', elem_t, False), infer_ok=False)
                                dr_w = f'*({pe_w})' if ' as ' in pe_w else f'*{pe_w}'
                                cl_w = f'|o, v| unsafe {{ {dr_w} {op_str} v }}'
                            return self._reg_op(k_w, f'impl Fn(isize, {rt})', cl_w,
                                                desc=('write', op_str, cb, elem_t, c_isb, unaligned))
                        op0, op1 = _mk_wr2(cb0), _mk_wr2(cb1)
                        c_off_e = f'({c_code}.1)' if (c_isb == ptr_arg_map[h_bid][5] or elem_size(self.closure_bases[cb0][1]) == 1) else f'({c_code}.1) * {elem_size(self.closure_bases[cb0][1])}_isize'
                        if op0 == op1:
                            fwd_clos_args.append(f'|o, v| {op0}({c_off_e} + {o_e}, v)')
                        else:
                            fwd_clos_args.append(f'|o, v| if {c_code}.0 {{ {op1}({c_off_e} + {o_e}, v) }} else {{ {op0}({c_off_e} + {o_e}, v) }}')
                        continue
                    c_bid, c_isb, off_e = _map_offset(h_bid, h_isb, 'o')
                    rt = rust_type(elem_t)
                    key = ('write', op_str, c_bid, rt, c_isb, unaligned)
                    if unaligned and op_str == '=':
                        pe = self._poff_ptr_expr(c_bid, 'o', c_isb, ('ptr', elem_t, False), infer_ok=True)
                        clos = f'|o, v| unsafe {{ core::ptr::write_unaligned({pe}, v) }}'
                    else:
                        pe = self._poff_ptr_expr(c_bid, 'o', c_isb, ('ptr', elem_t, False), infer_ok=False)
                        deref = f'*({pe})' if ' as ' in pe else f'*{pe}'
                        clos = f'|o, v| unsafe {{ {deref} {op_str} v }}'
                    c_op = self._reg_op(key, f'impl Fn(isize, {rt})', clos,
                                        desc=('write', op_str, c_bid, elem_t, c_isb, unaligned))
                    fwd_clos_args.append(f'&{c_op}' if off_e == 'o' else f'|o, v| {c_op}({off_e}, v)')
                elif kind == 'memset':
                    _, h_bid, h_isb = desc
                    c_bid, c_isb, off_e = _map_offset(h_bid, h_isb, 'o')
                    se_d, oelem_d, sc_d = self.closure_bases[c_bid]
                    use_b_d = c_isb and elem_size(oelem_d) != 1
                    dptr = self._poff_ptr_expr(c_bid, 'o', c_isb, ('ptr', ('int', 'u8'), False), infer_ok=True)
                    m_clos = f'_wbytes({se_d})' if (not use_b_d and not sc_d) else f'|o, v, n| unsafe {{ core::ptr::write_bytes({dptr}, v, n) }}'
                    c_op = self._reg_op(('memset', c_bid, c_isb), 'impl Fn(isize, u8, usize)', m_clos,
                                        desc=('memset', c_bid, c_isb))
                    fwd_clos_args.append(f'&{c_op}' if off_e == 'o' else f'|o, v, n| {c_op}({off_e}, v, n)')
                elif kind == 'macro':
                    _, mname, h_bid, h_isb = desc
                    c_bid, c_isb, off_e = _map_offset(h_bid, h_isb, 'o')
                    pe = self._poff_ptr_expr(c_bid, 'o', c_isb)
                    c_op = self._reg_op(('macro', mname, c_bid, c_isb), 'impl Fn(isize, __m128i)',
                                        f'|o, v| unsafe {{ {mname}!({pe}, v) }}',
                                        desc=('macro', mname, c_bid, c_isb))
                    fwd_clos_args.append(f'&{c_op}' if off_e == 'o' else f'|o, v| {c_op}({off_e}, v)')
                elif kind == 'intrin':
                    _, iname, iret, arg_kps, param_ts = desc
                    new_kps, fn_ts, cparams, cargs, fwd_params, fwd_call_args = ['intrin', iname], [], [], [], [], []
                    exact_pass = True
                    for idx_i, (kp, pt) in enumerate(zip(arg_kps, param_ts)):
                        if kp[0] == 'poff':
                            _, h_bid, h_isb, pt_s = kp
                            on = f'o{idx_i}'
                            ent_in = ptr_arg_map.get(h_bid)
                            if ent_in is not None and ent_in[0] == 'poffn' and ent_in[5] is None and not h_isb and not ent_in[4]:
                                _, cbases, c_code, _, _, _, _ = ent_in
                                pn = f'p{idx_i}'
                                new_kps.append(('poffn', cbases, False, pt_s))
                                fn_ts.append('(u8, isize)')
                                cparams.append(pn)
                                fwd_params.append(on)
                                fwd_call_args.append(f'{{ let _p = {c_code}; (_p.0, _p.1 + {on}) }}')
                                exact_pass = False
                                pe = self._poffn_ptr_expr(cbases, f'{pn}.0', f'{pn}.1', False, pt)
                                cargs.append(f'&core::ptr::read_unaligned({pe})' if iname in RUST_REF else pe)
                                continue
                            if ent_in is not None and ent_in[0] == 'sptr_arr' and not h_isb and not ent_in[5]:
                                _, c_bid, c_fn, c_off, _, _, c_siv, _ = ent_in
                                sn = f'si{idx_i}'
                                new_kps.append(('sptr_arr', c_bid, c_fn, False, pt_s))
                                fn_ts.extend(['usize', 'isize'])
                                cparams.extend([sn, on])
                                fwd_params.append(on)
                                oe = on if c_off == '0_isize' else f'({c_off}) + {on}'
                                fwd_call_args.extend([c_siv, oe])
                                exact_pass = False
                                pe = f'(*{self._poff_ptr_expr(c_bid, "0", False)}).{c_fn}[{sn}].offset({on})'
                                cargs.append(f'&core::ptr::read_unaligned({pe})' if iname in RUST_REF else pe)
                                continue
                            c_bid, c_isb, off_e = _map_offset(h_bid, h_isb, on)
                            new_kps.append(('poff', c_bid, c_isb, pt_s))
                            fn_ts.append('isize')
                            cparams.append(on)
                            fwd_params.append(on)
                            fwd_call_args.append(off_e)
                            if off_e != on:
                                exact_pass = False
                            pe = self._poff_ptr_expr(c_bid, on, c_isb, pt, infer_ok=(iname not in RUST_REF))
                            cargs.append(f'&core::ptr::read_unaligned({pe})' if iname in RUST_REF else pe)
                        else:
                            vn = f'a{idx_i}'
                            new_kps.append(kp)
                            fn_ts.append(kp[1])
                            cparams.append(vn)
                            fwd_params.append(vn)
                            fwd_call_args.append(vn)
                            cargs.append(vn)
                    ret_s = '' if iret[0] == 'void' else f' -> {rust_type(iret)}'
                    c_op = self._reg_op(tuple(new_kps), f'impl Fn({", ".join(fn_ts)}){ret_s}',
                                        f'|{", ".join(cparams)}| unsafe {{ {iname}({", ".join(cargs)}) }}',
                                        desc=('intrin', iname, iret, list(new_kps[2:]), param_ts))
                    fwd_clos_args.append(f'&{c_op}' if exact_pass else f'|{", ".join(fwd_params)}| {c_op}({", ".join(fwd_call_args)})')
                elif kind == 'passthrough':
                    _, pkey, pty, pclos = desc
                    c_op = self._reg_op(pkey, pty, pclos, desc=desc)
                    fwd_clos_args.append(f'&{c_op}')
                elif kind == 'read2':
                    _, hb0, hb1, elem_t, h_isb, unaligned = desc
                    c_bid0, c_isb0, off_e0 = _map_offset(hb0, h_isb, 'o')
                    c_bid1, c_isb1, off_e1 = _map_offset(hb1, h_isb, 'o')
                    rt = rust_type(elem_t)
                    def _reg_rd(cb, cisb):
                        k_r = ('read', cb, rt, cisb, unaligned)
                        if unaligned:
                            pe_r = self._poff_ptr_expr(cb, 'o', cisb, ('ptr', elem_t, True), infer_ok=True)
                            cl_r = f'|o| unsafe {{ core::ptr::read_unaligned({pe_r}) }}'
                        else:
                            pe_r = self._poff_ptr_expr(cb, 'o', cisb, ('ptr', elem_t, True), infer_ok=False)
                            cl_r = f'|o| unsafe {{ *({pe_r}) }}' if ' as ' in pe_r else f'|o| unsafe {{ *{pe_r} }}'
                        return self._reg_op(k_r, f'impl Fn(isize) -> {rt}', cl_r,
                                            desc=('read', cb, elem_t, cisb, unaligned))
                    op0 = _reg_rd(c_bid0, c_isb0)
                    op1 = _reg_rd(c_bid1, c_isb1)
                    if op0 == op1:
                        fwd_clos_args.append(f'|(s, o)| {op0}(if s {{ {off_e1} }} else {{ {off_e0} }})')
                    else:
                        fwd_clos_args.append(f'|(s, o)| if s {{ {op1}({off_e1}) }} else {{ {op0}({off_e0}) }}')
                elif kind == 'write2':
                    _, op_str, hb0, hb1, elem_t, h_isb, unaligned = desc
                    c_bid0, c_isb0, off_e0 = _map_offset(hb0, h_isb, 'o')
                    c_bid1, c_isb1, off_e1 = _map_offset(hb1, h_isb, 'o')
                    rt = rust_type(elem_t)
                    def _reg_wr(cb, cisb):
                        k_w = ('write', op_str, cb, rt, cisb, unaligned)
                        if unaligned and op_str == '=':
                            pe_w = self._poff_ptr_expr(cb, 'o', cisb, ('ptr', elem_t, False), infer_ok=True)
                            cl_w = f'|o, v| unsafe {{ core::ptr::write_unaligned({pe_w}, v) }}'
                        else:
                            pe_w = self._poff_ptr_expr(cb, 'o', cisb, ('ptr', elem_t, False), infer_ok=False)
                            dr_w = f'*({pe_w})' if ' as ' in pe_w else f'*{pe_w}'
                            cl_w = f'|o, v| unsafe {{ {dr_w} {op_str} v }}'
                        return self._reg_op(k_w, f'impl Fn(isize, {rt})', cl_w,
                                            desc=('write', op_str, cb, elem_t, cisb, unaligned))
                    op0 = _reg_wr(c_bid0, c_isb0)
                    op1 = _reg_wr(c_bid1, c_isb1)
                    if op0 == op1:
                        fwd_clos_args.append(f'|(s, o), v| {op0}(if s {{ {off_e1} }} else {{ {off_e0} }}, v)')
                    else:
                        fwd_clos_args.append(f'|(s, o), v| if s {{ {op1}({off_e1}, v) }} else {{ {op0}({off_e0}, v) }}')
                elif kind == 'call_simple':
                    _, sub_name, sub_ret, arg_kps, param_ts, fnptr_ty = desc
                    new_kps = [sub_name, fnptr_ty is not None]
                    fn_ts, cparams, cargs, fwd_params, fwd_call_args = [], [], [], [], []
                    exact_pass = True
                    if fnptr_ty is not None:
                        fn_ts.append(fnptr_ty)
                        cparams.append('f')
                        fwd_params.append('f')
                        fwd_call_args.append('f')
                    for idx_i, (kp, pt) in enumerate(zip(arg_kps, param_ts)):
                        if kp[0] in ('poff', 'poff0'):
                            h_bid = kp[1]
                            h_isb = kp[2] if kp[0] == 'poff' else False
                            on = f'o{idx_i}'
                            ent_cs = ptr_arg_map.get(h_bid)
                            if ent_cs is not None and ent_cs[0] == 'safe_arr' and not h_isb:
                                _, arr_c, c_elem, off_c, h_elem = ent_cs
                                if pt[2] and arr_c in safe_arr_writes:
                                    raise _ClosureBail(f'aliased call_simple safe_arr {arr_c}')
                                if not pt[2] and (arr_c in safe_arr_reads or arr_c in safe_arr_writes):
                                    raise _ClosureBail(f'aliased mut call_simple safe_arr {arr_c}')
                                if pt[2]:
                                    safe_arr_reads.add(arr_c)
                                else:
                                    safe_arr_writes.add(arr_c)
                                sl_ty = f'&[{rust_type(c_elem)}]' if pt[2] else f'&mut [{rust_type(c_elem)}]'
                                ptr_meth = 'as_ptr' if pt[2] else 'as_mut_ptr'
                                amp = '&' if pt[2] else '&mut '
                                an = f'a{idx_i}'
                                same_e = (pt[1] == c_elem)
                                new_kps.append(('arr_off', sl_ty, rust_type(pt), ptr_meth, same_e))
                                fn_ts.extend([sl_ty, 'isize'])
                                cparams.extend([an, on])
                                exact_pass = False
                                if kp[0] == 'poff0':
                                    fwd_call_args.extend([f'{amp}{arr_c}[..]', off_c])
                                else:
                                    fwd_params.append(on)
                                    oe_s = on if off_c == '0_isize' else f'({off_c}) + {on}'
                                    fwd_call_args.extend([f'{amp}{arr_c}[..]', oe_s])
                                pe = f'{an}.{ptr_meth}().offset({on})'
                                cargs.append(pe if same_e else f'{pe} as {"*const _" if pt[2] else "*mut _"}')
                                continue
                            if kp[0] == 'poff0':
                                c_bid, c_isb, off_e = _map_offset(h_bid, False, '0')
                                exact_pass = False
                            else:
                                c_bid, c_isb, off_e = _map_offset(h_bid, h_isb, on)
                                fwd_params.append(on)
                                if off_e != on:
                                    exact_pass = False
                            new_kps.append(('poff', c_bid, c_isb, rust_type(pt)))
                            fn_ts.append('isize')
                            cparams.append(on)
                            fwd_call_args.append(off_e)
                            cargs.append(self._poff_ptr_expr(c_bid, on, c_isb, pt, infer_ok=True))
                        elif kp[0] == 'null':
                            new_kps.append(kp)
                            cargs.append('core::ptr::null()' if kp[1] else 'core::ptr::null_mut()')
                        elif kp[0] == 'arr_off':
                            _, sl_ty, pt_s, ptr_meth, same_elem = kp
                            an, on = f'a{idx_i}', f'o{idx_i}'
                            new_kps.append(kp)
                            fn_ts.extend([sl_ty, 'isize'])
                            cparams.extend([an, on])
                            fwd_params.extend([an, on])
                            fwd_call_args.extend([an, on])
                            pe = f'{an}.{ptr_meth}().offset({on})'
                            cargs.append(pe if same_elem else f'{pe} as {"*const _" if pt[2] else "*mut _"}')
                        elif kp[0] == 'ref_local':
                            _, ref_ty, pt_s, same_elem, vt_s = kp
                            rn_l = f'a{idx_i}'
                            new_kps.append(kp)
                            fn_ts.append(ref_ty)
                            cparams.append(rn_l)
                            fwd_params.append(rn_l)
                            fwd_call_args.append(rn_l)
                            if same_elem:
                                cargs.append(f'{rn_l} as {"*const _" if pt[2] else "*mut _"}')
                            else:
                                cargs.append(f'{rn_l} as *{"const" if pt[2] else "mut"} {vt_s} as {pt_s}')
                        else:
                            vn = f'a{idx_i}'
                            new_kps.append(kp)
                            fn_ts.append(kp[1])
                            cparams.append(vn)
                            fwd_params.append(vn)
                            fwd_call_args.append(vn)
                            cargs.append(vn)
                    ret_s = '' if sub_ret[0] == 'void' else f' -> {rust_type(sub_ret)}'
                    callee_call = 'f.unwrap()' if fnptr_ty is not None else sub_name
                    c_op = self._reg_op(('call', tuple(new_kps)), f'impl Fn({", ".join(fn_ts)}){ret_s}',
                                        f'|{", ".join(cparams)}| unsafe {{ {callee_call}({", ".join(cargs)}) }}',
                                        desc=('call_simple', sub_name, sub_ret, list(new_kps[2:]), param_ts, fnptr_ty))
                    fwd_clos_args.append(f'&{c_op}' if exact_pass else f'|{", ".join(fwd_params)}| {c_op}({", ".join(fwd_call_args)})')
                else:
                    raise _ClosureBail(f'body_twin unsupported op {kind}')

            call_args = []
            if info['val_packed']:
                call_args.append(f'({", ".join(val_arg_codes)})')
            else:
                call_args.extend(val_arg_codes)
            call_args.extend(fwd_clos_args)
            call_code = f'{info["body_name"]}({", ".join(call_args)})'
            if poff_ref_spills:
                inits = ' '.join(f'let mut {tn} = {rdc};' for tn, rdc, _ in poff_ref_spills)
                wbs = ' '.join(f'{wrs};' for _, _, wrs in poff_ref_spills)
                if info['ret'][0] == 'void':
                    return E(f'{{ {inits} {call_code}; {wbs} }}', info['ret'], 'atom')
                return E(f'{{ {inits} let _br = {call_code}; {wbs} _br }}', info['ret'], 'atom')
            return E(call_code, info['ret'], 'postfix')
        except Exception:
            self.closure_ops = saved_ops
            self.closure_op_map = saved_op_map
            self.closure_bases = saved_bases
            self.closure_shim_setup = saved_setup
            self.closure_derived_map = saved_derived
            return None

    def try_core_twin_expr(self, n):
        """If `n` calls a function that has a safe `_core` twin, and all arguments
        can be passed safely (slices/arrays/values), return `E(core_call, ret_type)`."""
        res = self._prepare_core_twin(n, allow_spill=False)
        if res is None:
            return None
        core_name, rendered, ret_type, _, _ = res
        return E(f'{core_name}({", ".join(rendered)})', ret_type, 'postfix')

    def try_core_twin_call(self, n):
        res = self._prepare_core_twin(n, allow_spill=True)
        if res is None:
            return False
        core_name, rendered, _, _, spills = res
        if not spills:
            self.line(f'{core_name}({", ".join(rendered)});')
            return True
        self.line('{')
        self.indent += 1
        for tmp, init_expr, _ in spills:
            self.line(f'let mut {tmp} = {init_expr};')
        self.line(f'{core_name}({", ".join(rendered)});')
        for tmp, _, pl_place in spills:
            self.line(f'{pl_place} = {tmp};')
        self.indent -= 1
        self.line('}')
        return True

    def s_FuncCall(self, n):
        if self.try_safe_btf_call(n):
            return
        if self.closure_mode:
            btwin = self._try_body_twin_expr(n)
            if btwin is not None:
                self.line(btwin.code + ';')
                return
        if self.try_core_twin_call(n):
            return
        e = self.expr(n)
        self.line(e.code + ';')

    def s_Cast(self, n):
        e = self.expr(n)
        self.line(e.code + ';')

    def s_Return(self, n):
        if n.expr is None or (self.closure_mode and getattr(self, 'closure_ret_ptr_param', None) is not None):
            self.line('return;')
            return
        e = self.expr(n.expr)
        e = self.cast(self.as_int(e) if self.fn_ret[0] == 'int' else e, self.fn_ret)
        self.line(f'return {e.code};')

    def s_If(self, n, prefix='if'):
        if self.closure_mode and self.closure_hoisted_memalign and n.iffalse is None:
            cond = n.cond
            while isinstance(cond, c_ast.UnaryOp) and cond.op == '!' and isinstance(cond.expr, c_ast.UnaryOp) and cond.expr.op == '!':
                cond = cond.expr.expr
            if isinstance(cond, c_ast.UnaryOp) and cond.op == '!' and isinstance(cond.expr, c_ast.ID) and cond.expr.name in self.closure_hoisted_memalign:
                return
        c = self.boolean(self.expr(n.cond))
        self.line(f'{prefix} {c.code} {{')
        self.body(n.iftrue)
        node = n.iffalse
        while isinstance(node, c_ast.If):
            if node.coord is not None:
                self.flush_comments(node.coord.line)
            c = self.boolean(self.expr(node.cond))
            self.line(f'}} else if {c.code} {{')
            self.body(node.iftrue)
            node = node.iffalse
        if node is not None:
            self.line('} else {')
            self.body(node)
        self.line('}')

    def body(self, n):
        self.indent += 1
        if isinstance(n, c_ast.Compound):
            self.block(n.block_items)
        else:
            self.block([n])
        self.indent -= 1

    def s_While(self, n):
        c = self.boolean(self.expr(n.cond))
        self.line(f'while {c.code} {{')
        self.loop_next.append(None)
        self.body(n.stmt)
        self.loop_next.pop()
        self.line('}')

    def s_DoWhile(self, n):
        self.line('loop {')
        self.loop_next.append('dowhile')
        self.body(n.stmt)
        self.loop_next.pop()
        self.indent += 1
        cond = n.cond
        if isinstance(cond, c_ast.UnaryOp) and cond.op in ('++', '--') and isinstance(cond.expr, c_ast.ID):
            self.s_UnaryOp(cond)
            cond = cond.expr
        elif isinstance(cond, c_ast.BinaryOp) and isinstance(cond.left, c_ast.Assignment):
            # `while ((p += n) < end)`: the assignment, then the test of the new value.
            self.s_Assignment(cond.left)
            cond = c_ast.BinaryOp(cond.op, cond.left.lvalue, cond.right, cond.coord)
        elif isinstance(cond, c_ast.BinaryOp) and isinstance(cond.left, c_ast.UnaryOp) and \
                cond.left.op in ('++', '--') and isinstance(cond.left.expr, c_ast.ID):
            # `while (++i < n)`: the increment, then the test of the new value.
            self.s_UnaryOp(cond.left)
            cond = c_ast.BinaryOp(cond.op, cond.left.expr, cond.right, cond.coord)
        c = self.boolean(self.expr(cond))
        self.line(f'if !{c.at("unary")} {{')
        self.line('    break;')
        self.line('}')
        self.indent -= 1
        self.line('}')

    def s_For(self, n):
        self.scopes.append({})
        simple = self.simple_for(n)
        if simple:
            var, start, stop, inclusive, step = simple
            rng = f'{start}..{"=" if inclusive else ""}{stop}'
            if step != 1:
                rng = f'({rng}).step_by({step})'
            self.line(f'for {rename(var)} in {rng} {{')
            self.loop_next.append(None)
            self.body(n.stmt)
            self.loop_next.pop()
            self.line('}')
        else:
            self.line('{')
            self.indent += 1
            if n.init is not None:
                self.stmt(n.init)
            c = self.boolean(self.expr(n.cond)) if n.cond is not None else E('true', ('bool',))
            self.line(f'while {c.code} {{')
            self.indent += 1
            # `continue` runs the increment first, as C's `for` does.
            self.loop_next.append(n.next)
            self.block(n.stmt.block_items if isinstance(n.stmt, c_ast.Compound) else [n.stmt])
            self.loop_next.pop()
            if n.next is not None:
                if isinstance(n.next, c_ast.ExprList):
                    for x in n.next.exprs:
                        self.stmt(x)
                else:
                    self.stmt(n.next)
            self.indent -= 1
            self.line('}')
            self.indent -= 1
            self.line('}')
        self.scopes.pop()

    def simple_for(self, n):
        init = n.init
        if isinstance(init, c_ast.DeclList) and len(init.decls) == 1:
            d = init.decls[0]
            var, t, start = d.name, self.ctype(d.type), d.init
            declared = True
        elif isinstance(init, c_ast.Assignment) and init.op == '=' and isinstance(init.lvalue, c_ast.ID):
            var, start = init.lvalue.name, init.rvalue
            t = self.lookup(var)
            declared = False
        else:
            return None
        if t[0] != 'int' or start is None:
            return None
        cond = n.cond
        if not (isinstance(cond, c_ast.BinaryOp) and cond.op in ('<', '<=') and isinstance(cond.left, c_ast.ID)
                and cond.left.name == var):
            return None
        nx = n.next
        if isinstance(nx, c_ast.UnaryOp) and nx.op in ('p++', '++') and isinstance(nx.expr, c_ast.ID) \
                and nx.expr.name == var:
            step = 1
        elif isinstance(nx, c_ast.Assignment) and nx.op == '+=' and isinstance(nx.lvalue, c_ast.ID) and \
                nx.lvalue.name == var and isinstance(nx.rvalue, c_ast.Constant):
            step = nx.rvalue.value if int(nx.rvalue.value, 0) != 1 else 1
        else:
            return None
        if assigns(n.stmt, var) or not declared:
            return None
        # The range bound is evaluated once: it must not change in the body.
        bound_ids = [c.name for c in walk(cond.right) if isinstance(c, c_ast.ID)]
        if any(assigns(n.stmt, b) for b in bound_ids) or any(isinstance(c, (c_ast.FuncCall, c_ast.UnaryOp))
                                                           and getattr(c, 'op', '') != '-' for c in walk(cond.right)
                                                           if not isinstance(c, c_ast.ID)):
            return None
        self.scopes[-1][var] = t
        s = self.cast(self.as_int(self.expr(start)), t)
        e = self.cast(self.as_int(self.expr(cond.right)), t)
        return var, s.at('+'), e.at('+'), cond.op == '<=', step

    def s_Switch(self, n):
        v = self.as_int(self.expr(n.cond))
        v = self.cast(v, promote(v.typ)) if v.typ[0] != 'lit' else v
        self.line(f'match {v.code} {{')
        self.indent += 1
        groups = []  # [labels, body]
        for item in n.stmt.block_items or []:
            if isinstance(item, (c_ast.Case, c_ast.Default)):
                labels, node = [], item
                while True:
                    labels.append(None if isinstance(node, c_ast.Default) else node.expr)
                    stmts = node.stmts or []
                    if stmts and isinstance(stmts[0], (c_ast.Case, c_ast.Default)):
                        if len(stmts) != 1:
                            raise Unsupported(f'case label with code at {n.coord}')
                        node = stmts[0]
                        continue
                    break
                if groups and not groups[-1][1]:
                    groups[-1][0] += labels  # `case A:` directly followed by `case B:`
                    groups[-1][1] = list(stmts)
                else:
                    groups.append([labels, list(stmts)])
            else:
                if not groups:
                    raise Unsupported(f'statement before the first case at {n.coord}')
                groups[-1][1].append(item)
        has_default = False
        for k, (labels, body) in enumerate(groups):
            last = k == len(groups) - 1
            body, terminated = strip_break(body)
            if not terminated and not last:
                raise Unsupported(f'switch fallthrough at {n.coord}')
            if contains_list(body, c_ast.Break):
                raise Unsupported(f'break inside a case body at {n.coord}')
            if None in labels:
                has_default = True
                pats = ['_']
            else:
                pats = [self.expr(l).code for l in labels]
            self.line(f'{" | ".join(pats)} => {{')
            self.indent += 1
            self.block(body)
            self.indent -= 1
            self.line('}')
        if not has_default:
            self.line('_ => {}')
        self.indent -= 1
        self.line('}')

    def s_Break(self, n):
        self.line('break;')

    def s_Continue(self, n):
        nxt = self.loop_next[-1] if self.loop_next else None
        if nxt == 'dowhile':
            raise Unsupported(f'continue in do-while at {n.coord}')
        if nxt is not None:
            for x in (nxt.exprs if isinstance(nxt, c_ast.ExprList) else [nxt]):
                self.stmt(x)
        self.line('continue;')

    def safety_comment(self, name, params, extra=None):
        ptrs = [f'`{rename(p)}`' for p, t in params if t[0] == 'ptr']
        feat = self.feature
        if extra:
            return f'// SAFETY: Caller guarantees x86-64 `{feat}` is available and {extra}'
        if ptrs:
            plist = ', '.join(ptrs)
            return (f'// SAFETY: Caller guarantees x86-64 `{feat}` is available and pointer arguments '
                    f'({plist}) are valid for the region and alignment accessed by `{name}`.')
        return f'// SAFETY: Caller guarantees x86-64 `{feat}` is available and all invariants of `{name}` hold.'

    def analyze_vec_core(self, fd, params, allow_mixed=False):
        """Analyze whether `fd` can have its body emitted with vector/scalar pointer parameters
        promoted to safe values/references/fixed-size slices. When `allow_mixed=True`, non-vector
        raw pointers stay raw (`mode = 'plain'`) so private helpers can still outline all pure-SIMD
        computation on their promoted vector params."""
        name = fd.decl.name
        if not params or not any(t[0] == 'ptr' for _, t in params):
            return None
        plain_int_params = {p for p, t in params if t[0] == 'int'}
        # Only consider functions whose pointer params are vector pointers, cospi/sinpi, or single scalars.
        ptr_params = {}
        for p, t in params:
            if t[0] == 'ptr':
                if t[1][0] == 'vec' and t[1][1] in ('__m128i', '__m256i', '__m128', '__m256'):
                    ptr_params[p] = {'elem': t[1], 'const': t[2], 'indices': set(), 'uncond_indices': set(),
                                     'uncond_write_indices': set(), 'deref': False, 'read': False, 'write': False,
                                     'bad': False, 'read_after_write': False}
                elif t[1] == ('int', 'i32') and t[2] and p in ('cospi', 'sinpi'):
                    ptr_params[p] = {'elem': t[1], 'const': True, 'fixed_slice': 64 if p == 'cospi' else 5,
                                     'indices': set(), 'uncond_indices': set(), 'uncond_write_indices': set(),
                                     'deref': False, 'read': False, 'write': False, 'bad': False}
                elif (not allow_mixed and t[1][0] in ('int', 'float')) or (allow_mixed and not t[2] and t[1][0] in ('int', 'float')):
                    ptr_params[p] = {'elem': t[1], 'const': t[2], 'single_only': True, 'indices': set(),
                                     'uncond_indices': set(), 'uncond_write_indices': set(), 'deref': False,
                                     'read': False, 'write': False, 'bad': False, 'read_after_write': False}
                elif allow_mixed:
                    continue
                else:
                    return None
        if not ptr_params:
            return None

        # Collect constant or param-bounded loop bounds `for (i = start; i < bound; i++)`.
        loop_bounds = {}

        def const_int(node):
            if isinstance(node, c_ast.Constant) and 'int' in node.type:
                return int(node.value.rstrip('uUlL'), 0)
            if isinstance(node, c_ast.UnaryOp) and node.op == '-':
                v = const_int(node.expr)
                return -v if v is not None else None
            if isinstance(node, c_ast.ID) and node.name in self.consts:
                return None
            return None

        def is_param_offset(node):
            if isinstance(node, c_ast.ID) and node.name in plain_int_params:
                return True
            if isinstance(node, c_ast.BinaryOp) and node.op == '+' \
                    and isinstance(node.left, c_ast.ID) and node.left.name in plain_int_params \
                    and const_int(node.right) is not None and const_int(node.right) >= 0:
                return True
            return False

        # Track writes to any pointer param to detect aliasing read-after-write hazards.
        written_any_ptr = [False]
        written_indices = {}  # param -> set of indices written (or None if dynamic)
        seen_return = [False]

        def mark_written(pname, idx=None):
            written_any_ptr[0] = True
            if idx is None:
                written_indices[pname] = None
            elif pname not in written_indices:
                written_indices[pname] = {idx}
            elif written_indices[pname] is not None:
                written_indices[pname].add(idx)

        def check_node(node, in_lvalue=False, in_btf_addr=False, cond_depth=0):
            if node is None:
                return
            if isinstance(node, c_ast.Return):
                check_node(node.expr, cond_depth=cond_depth)
                seen_return[0] = True
                return
            if isinstance(node, c_ast.For):
                # Check simple `for (int i = S; i < M; i++)` or `for (i = S; i < M; i++)`
                bound = None
                var = None
                start_v = None
                start_is_param = False
                if isinstance(node.init, c_ast.DeclList) and len(node.init.decls) == 1:
                    d = node.init.decls[0]
                    s = const_int(d.init) if d.init is not None else None
                    if s is not None and s >= 0:
                        var, start_v = d.name, s
                    elif d.init is not None and is_param_offset(d.init):
                        var, start_v, start_is_param = d.name, 0, True
                elif isinstance(node.init, c_ast.Assignment) and node.init.op == '=' \
                        and isinstance(node.init.lvalue, c_ast.ID):
                    s = const_int(node.init.rvalue)
                    if s is not None and s >= 0:
                        var, start_v = node.init.lvalue.name, s
                    elif is_param_offset(node.init.rvalue):
                        var, start_v, start_is_param = node.init.lvalue.name, 0, True
                if var is not None and isinstance(node.cond, c_ast.BinaryOp) and node.cond.op == '<' \
                        and isinstance(node.cond.left, c_ast.ID) and node.cond.left.name == var:
                    b = const_int(node.cond.right)
                    if b is not None and b > start_v and not start_is_param:
                        bound = ('const', start_v, b)
                    elif isinstance(node.cond.right, c_ast.ID) and node.cond.right.name in plain_int_params:
                        bound = ('param', start_v, node.cond.right.name)
                if var is not None and bound is not None:
                    loop_bounds[var] = bound
                check_node(node.init, cond_depth=cond_depth)
                check_node(node.cond, cond_depth=cond_depth)
                check_node(node.stmt, cond_depth=cond_depth + (0 if bound is not None else 1))
                check_node(node.next, cond_depth=cond_depth)
                if var is not None and bound is not None:
                    loop_bounds.pop(var, None)
                return
            if isinstance(node, (c_ast.If, c_ast.Switch, c_ast.While, c_ast.DoWhile, c_ast.TernaryOp)):
                for cname, ch in node.children():
                    check_node(ch, cond_depth=cond_depth + (0 if cname == 'cond' else 1))
                return
            if isinstance(node, c_ast.Assignment):
                check_node(node.rvalue, in_lvalue=False, cond_depth=cond_depth)
                if node.op != '=':
                    check_node(node.lvalue, in_lvalue=False, cond_depth=cond_depth)
                check_node(node.lvalue, in_lvalue=True, cond_depth=cond_depth)
                return
            if isinstance(node, c_ast.UnaryOp):
                if node.op in ('++', '--', 'p++', 'p--'):
                    check_node(node.expr, in_lvalue=False, cond_depth=cond_depth)
                    check_node(node.expr, in_lvalue=True, cond_depth=cond_depth)
                    return
                if node.op == '*' and isinstance(node.expr, c_ast.ID) and node.expr.name in ptr_params:
                    info = ptr_params[node.expr.name]
                    info['deref'] = True
                    if cond_depth == 0 and not seen_return[0]:
                        info['uncond_indices'].add(0)
                    if in_lvalue:
                        info['write'] = True
                        if cond_depth == 0 and not seen_return[0]:
                            info['uncond_write_indices'].add(0)
                        mark_written(node.expr.name, 0)
                    else:
                        info['read'] = True
                        if written_any_ptr[0]:
                            for other, wset in written_indices.items():
                                if other != node.expr.name and (wset is None or 0 in wset):
                                    info['read_after_write'] = True
                    return
                if node.op == '&' and isinstance(node.expr, c_ast.ArrayRef) \
                        and isinstance(node.expr.name, c_ast.ID) and node.expr.name.name in ptr_params:
                    if not in_btf_addr:
                        ptr_params[node.expr.name.name]['bad'] = True
                        return
                    k = const_int(node.expr.subscript)
                    if k is None or k < 0:
                        ptr_params[node.expr.name.name]['bad'] = True
                        return
                    info = ptr_params[node.expr.name.name]
                    info['indices'].add(k)
                    if cond_depth == 0 and not seen_return[0]:
                        info['uncond_indices'].add(k)
                    if in_lvalue:
                        info['write'] = True
                        if cond_depth == 0 and not seen_return[0]:
                            info['uncond_write_indices'].add(k)
                        mark_written(node.expr.name.name, k)
                    else:
                        info['read'] = True
                    return
                if node.op == '&' and isinstance(node.expr, c_ast.ID) and node.expr.name in ptr_params:
                    ptr_params[node.expr.name]['bad'] = True
                    return
            if isinstance(node, c_ast.ArrayRef) and isinstance(node.name, c_ast.ID) and node.name.name in ptr_params:
                info = ptr_params[node.name.name]
                sub = node.subscript
                k = const_int(sub)
                written_range = None
                if k is not None and k >= 0:
                    info['indices'].add(k)
                    if cond_depth == 0 and not seen_return[0]:
                        info['uncond_indices'].add(k)
                    written_range = (k,)
                elif isinstance(sub, c_ast.ID) and sub.name in loop_bounds:
                    bk, sv, bv = loop_bounds[sub.name]
                    if bk == 'const':
                        info['indices'].update(range(sv, bv))
                        if cond_depth == 0 and not seen_return[0]:
                            info['uncond_indices'].update(range(sv, bv))
                        written_range = range(sv, bv)
                    else:
                        info['dyn_bound'] = bv
                elif isinstance(sub, c_ast.BinaryOp) and sub.op == '-' \
                        and isinstance(sub.left, c_ast.ID) and sub.left.name in loop_bounds \
                        and const_int(sub.right) is not None:
                    dk = const_int(sub.right)
                    bk, sv, bv = loop_bounds[sub.left.name]
                    if dk >= 0 and sv - dk >= 0:
                        if bk == 'const':
                            info['indices'].update(range(sv - dk, bv - dk))
                            if cond_depth == 0 and not seen_return[0]:
                                info['uncond_indices'].update(range(sv - dk, bv - dk))
                            written_range = range(sv - dk, bv - dk)
                        else:
                            info['dyn_bound'] = bv
                    else:
                        info['bad'] = True
                        return
                elif is_param_offset(sub):
                    info['needs_dyn_bound'] = True
                else:
                    info['bad'] = True
                    return
                if in_lvalue:
                    info['write'] = True
                    if cond_depth == 0 and not seen_return[0] and written_range is not None:
                        info['uncond_write_indices'].update(written_range)
                    mark_written(node.name.name, k)
                else:
                    info['read'] = True
                    if written_any_ptr[0]:
                        # Check if another param already wrote index k (or dynamic)
                        for other, wset in written_indices.items():
                            if other != node.name.name:
                                if wset is None or k is None or k in wset:
                                    info['read_after_write'] = True
                return
            if isinstance(node, c_ast.FuncCall) and isinstance(node.name, c_ast.ID):
                cname = node.name.name
                cargs = node.args.exprs if node.args else []
                # Safe butterfly rewrites accept `&p[k]` / `p + k` / `p`
                btf_rw = {
                    'btf_16_w16_avx2': ((), (2, 3)),
                    'btf_16_adds_subs_avx2': ((), (0, 1)),
                    'btf_32_add_sub_avx2': ((), (0, 1)),
                    'btf_16_adds_subs_out_avx2': ((), (0, 1)),
                    'btf_32_add_sub_out_avx2': ((), (0, 1)),
                    'btf_16_w4_sse2': ((0, 1, 4, 5), (6, 7)),
                    'btf_32_avx2_type0': ((), (2, 3)),
                    'btf_32_avx2_type1': ((), (2, 3)),
                    'btf_32_avx2_type0_new': ((), (2, 3)),
                    'btf_32_avx2_type1_new': ((), (2, 3)),
                }
                if cname in btf_rw:
                    ro_idx, rw_idx = btf_rw[cname]
                    # Evaluate all reads first, then all writes (matches C evaluation order).
                    for phase in ('read', 'write'):
                        for idx_i, a in enumerate(cargs):
                            if idx_i in ro_idx or idx_i in rw_idx:
                                is_w = idx_i in rw_idx
                                is_r = idx_i in ro_idx or ('out' not in cname and cname != 'btf_16_w4_sse2')
                                if phase == 'read' and not is_r:
                                    continue
                                if phase == 'write' and not is_w:
                                    continue
                                if isinstance(a, c_ast.UnaryOp) and a.op == '&':
                                    check_node(a, in_lvalue=(phase == 'write'), in_btf_addr=True, cond_depth=cond_depth)
                                elif isinstance(a, c_ast.BinaryOp) and a.op == '+' and isinstance(a.left, c_ast.ID) and a.left.name in ptr_params:
                                    k = const_int(a.right)
                                    if k is None or k < 0:
                                        ptr_params[a.left.name]['bad'] = True
                                    else:
                                        info = ptr_params[a.left.name]
                                        info['indices'].add(k)
                                        if cond_depth == 0 and not seen_return[0]:
                                            info['uncond_indices'].add(k)
                                        if phase == 'read':
                                            info['read'] = True
                                            if written_any_ptr[0]:
                                                for other, wset in written_indices.items():
                                                    if other != a.left.name and (wset is None or k in wset):
                                                        info['read_after_write'] = True
                                        else:
                                            info['write'] = True
                                            if cond_depth == 0 and not seen_return[0]:
                                                info['uncond_write_indices'].add(k)
                                            mark_written(a.left.name, k)
                                elif isinstance(a, c_ast.ID) and a.name in ptr_params:
                                    info = ptr_params[a.name]
                                    info['indices'].add(0)
                                    if cond_depth == 0 and not seen_return[0]:
                                        info['uncond_indices'].add(0)
                                    if phase == 'read':
                                        info['read'] = True
                                        if written_any_ptr[0]:
                                            for other, wset in written_indices.items():
                                                if other != a.name and (wset is None or 0 in wset):
                                                    info['read_after_write'] = True
                                    else:
                                        info['write'] = True
                                        if cond_depth == 0 and not seen_return[0]:
                                            info['uncond_write_indices'].add(0)
                                        mark_written(a.name, 0)
                                elif phase == 'read':
                                    check_node(a, cond_depth=cond_depth)
                            elif phase == 'read':
                                check_node(a, cond_depth=cond_depth)
                    return
                # Safe core_twins call passing a whole vector-array param directly (e.g., `output`)
                if cname in self.core_twins:
                    _, twin_specs, _ = self.core_twins[cname]
                    if len(cargs) == len(twin_specs):
                        for a, sp in zip(cargs, twin_specs):
                            ua = a
                            while isinstance(ua, c_ast.Cast):
                                ua = ua.expr
                            if isinstance(ua, c_ast.ID) and ua.name in ptr_params and sp['mode'] in ('arr_ro', 'arr_rw'):
                                info = ptr_params[ua.name]
                                info['indices'].update(range(sp['len']))
                                if cond_depth == 0 and not seen_return[0]:
                                    info['uncond_indices'].update(range(sp['len']))
                                if sp['mode'] == 'arr_ro':
                                    info['read'] = True
                                else:
                                    info['write'] = True
                                    info['read'] = True
                                    if cond_depth == 0 and not seen_return[0] and sp.get('uncond_full_write'):
                                        info['uncond_write_indices'].update(range(sp['len']))
                                    written_any_ptr[0] = True
                                    written_indices[ua.name] = None
                            elif isinstance(ua, c_ast.ID) and ua.name in ptr_params and sp['mode'] in ('slice_ro', 'slice_rw'):
                                info = ptr_params[ua.name]
                                bp = sp.get('bound_param')
                                b_idx = next((idx_b for idx_b, sp2 in enumerate(twin_specs) if sp2['name'] == bp), None)
                                b_val = const_int(cargs[b_idx]) if b_idx is not None else None
                                if b_val is not None and b_val > 0:
                                    info['indices'].update(range(b_val))
                                    if cond_depth == 0 and not seen_return[0]:
                                        info['uncond_indices'].update(range(b_val))
                                else:
                                    info['dyn_bound'] = bp
                                if sp['mode'] == 'slice_ro':
                                    info['read'] = True
                                else:
                                    info['write'] = True
                                    info['read'] = True
                                    written_any_ptr[0] = True
                                    written_indices[ua.name] = None
                            elif isinstance(ua, c_ast.ID) and ua.name in ptr_params and sp['mode'] == 'single_ro':
                                ptr_params[ua.name]['deref'] = True
                                if cond_depth == 0 and not seen_return[0]:
                                    ptr_params[ua.name]['uncond_indices'].add(0)
                                ptr_params[ua.name]['read'] = True
                            elif isinstance(ua, c_ast.ID) and ua.name in ptr_params and sp['mode'] == 'single_rw':
                                ptr_params[ua.name]['deref'] = True
                                if cond_depth == 0 and not seen_return[0]:
                                    ptr_params[ua.name]['uncond_indices'].add(0)
                                    if sp.get('uncond_full_write'):
                                        ptr_params[ua.name]['uncond_write_indices'].add(0)
                                ptr_params[ua.name]['write'] = True
                                ptr_params[ua.name]['read'] = True
                                written_any_ptr[0] = True
                            elif isinstance(ua, c_ast.UnaryOp) and ua.op == '&' and isinstance(ua.expr, c_ast.ArrayRef) \
                                    and isinstance(ua.expr.name, c_ast.ID) and ua.expr.name.name in ptr_params \
                                    and sp['mode'] in ('single_ro', 'single_rw'):
                                k = const_int(ua.expr.subscript)
                                if k is None or k < 0:
                                    ptr_params[ua.expr.name.name]['bad'] = True
                                else:
                                    info = ptr_params[ua.expr.name.name]
                                    info['indices'].add(k)
                                    if cond_depth == 0 and not seen_return[0]:
                                        info['uncond_indices'].add(k)
                                    if sp['mode'] == 'single_ro':
                                        info['read'] = True
                                    else:
                                        info['write'] = True
                                        info['read'] = True
                                        if cond_depth == 0 and not seen_return[0] and sp.get('uncond_full_write'):
                                            info['uncond_write_indices'].add(k)
                                        mark_written(ua.expr.name.name, k)
                            elif isinstance(ua, c_ast.BinaryOp) and ua.op == '+' \
                                    and isinstance(ua.left, c_ast.ID) and ua.left.name in ptr_params \
                                    and sp['mode'] in ('single_ro', 'single_rw'):
                                k = const_int(ua.right)
                                if k is None or k < 0:
                                    ptr_params[ua.left.name]['bad'] = True
                                else:
                                    info = ptr_params[ua.left.name]
                                    info['indices'].add(k)
                                    if cond_depth == 0 and not seen_return[0]:
                                        info['uncond_indices'].add(k)
                                    if sp['mode'] == 'single_ro':
                                        info['read'] = True
                                    else:
                                        info['write'] = True
                                        info['read'] = True
                                        if cond_depth == 0 and not seen_return[0] and sp.get('uncond_full_write'):
                                            info['uncond_write_indices'].add(k)
                                        mark_written(ua.left.name, k)
                            else:
                                check_node(a, cond_depth=cond_depth)
                        return
                # Safe macro call (btf_16_*) may read/write `*p` or `p[k]`.
                if cname in self.macros and cname not in ('mm_storelu', 'mm_storehu'):
                    macro_rw = {
                        'btf_16_4p_sse2': ((0, 1, 2, 3), (4, 5)),
                        'btf_16_sse2': ((0, 1, 2, 3), (4, 5)),
                        'btf_16_ssse3': ((0, 1, 2), (3, 4)),
                        'btf_16_w16_0_avx2': ((0, 1, 2), (3, 4)),
                        'btf_16_adds_subs_sse2': ((0, 1), (0, 1)),
                        'btf_16_subs_adds_sse2': ((0, 1), (0, 1)),
                        'btf_16_adds_subs_out_sse2': ((2, 3), (0, 1)),
                    }
                    if cname in macro_rw:
                        r_idxs, w_idxs = macro_rw[cname]
                        for idx_i, a in enumerate(cargs):
                            if idx_i in r_idxs:
                                check_node(a, in_lvalue=False, cond_depth=cond_depth)
                        for idx_i, a in enumerate(cargs):
                            if idx_i in w_idxs:
                                check_node(a, in_lvalue=True, cond_depth=cond_depth)
                    else:
                        for a in cargs:
                            check_node(a, cond_depth=cond_depth)
                    return
            if isinstance(node, c_ast.ID) and node.name in ptr_params:
                # Raw use of pointer outside `*p` or `p[k]` -> bail!
                ptr_params[node.name]['bad'] = True
                return
            for _, ch in node.children():
                check_node(ch, cond_depth=cond_depth)

        check_node(fd.body)

        specs = []
        disjoint_params = name in self.disjoint_static_fns or name in ('transpose4x8_8x4_low_sse2', 'transpose8x8_low_sse2')
        multi_ptr = len(ptr_params) > 1 and not disjoint_params
        promoted_any = False
        for p, t in params:
            if p not in ptr_params:
                specs.append({'name': p, 'mode': 'plain', 'type': t})
                continue
            info = ptr_params[p]
            if info['bad'] or (info.get('needs_dyn_bound') and not info.get('dyn_bound')):
                if allow_mixed:
                    specs.append({'name': p, 'mode': 'plain', 'type': t})
                    continue
                return None
            if 'fixed_slice' in info:
                sz = info['fixed_slice']
                if info['indices'] and max(info['indices']) >= sz:
                    return None
                specs.append({'name': p, 'mode': 'arr_ro', 'elem': info['elem'], 'len': sz,
                              'type': ('slice', info['elem'], True, str(sz))})
                promoted_any = True
                continue
            if info.get('dyn_bound') and not info.get('single_only'):
                if multi_ptr and info['read_after_write']:
                    if allow_mixed:
                        specs.append({'name': p, 'mode': 'plain', 'type': t})
                        continue
                    return None
                if info['write']:
                    specs.append({'name': p, 'mode': 'slice_rw', 'elem': info['elem'],
                                  'bound_param': info['dyn_bound'], 'read': info['read'],
                                  'type': ('slice', info['elem'], False, None)})
                else:
                    specs.append({'name': p, 'mode': 'slice_ro', 'elem': info['elem'],
                                  'bound_param': info['dyn_bound'],
                                  'type': ('slice', info['elem'], True, None)})
                promoted_any = True
                continue
            if info['deref'] and not info['indices']:
                if multi_ptr and info['read_after_write']:
                    if allow_mixed:
                        specs.append({'name': p, 'mode': 'plain', 'type': t})
                        continue
                    return None
                if info['write']:
                    full_w = 0 in info['uncond_write_indices']
                    # NB4: reject write-back promotion for conditionally-written outputs unless read-before-write.
                    if not full_w and not info['read']:
                        if allow_mixed:
                            specs.append({'name': p, 'mode': 'plain', 'type': t})
                            continue
                        return None
                    specs.append({'name': p, 'mode': 'single_rw', 'elem': info['elem'],
                                  'read': info['read'], 'uncond_full_write': full_w,
                                  'type': ('ref', info['elem'], False)})
                else:
                    specs.append({'name': p, 'mode': 'single_ro', 'elem': info['elem'],
                                  'type': info['elem']})
                promoted_any = True
                continue
            if info['indices'] and not info.get('single_only'):
                if info['deref']:
                    info['indices'].add(0)
                n_len = max(info['indices']) + 1
                cond_exceeds_uncond = (not info['uncond_indices']) or (max(info['indices']) > max(info['uncond_indices']))
                if n_len > 64 or cond_exceeds_uncond:
                    if allow_mixed:
                        specs.append({'name': p, 'mode': 'plain', 'type': t})
                        continue
                    return None
                if multi_ptr and info['read_after_write']:
                    if allow_mixed:
                        specs.append({'name': p, 'mode': 'plain', 'type': t})
                        continue
                    return None
                if info['write']:
                    full_w = set(range(n_len)).issubset(info['uncond_write_indices'])
                    specs.append({'name': p, 'mode': 'arr_rw', 'elem': info['elem'], 'len': n_len,
                                  'read': info['read'], 'uncond_full_write': full_w,
                                  'type': ('slice', info['elem'], False, str(n_len))})
                else:
                    specs.append({'name': p, 'mode': 'arr_ro', 'elem': info['elem'], 'len': n_len,
                                  'type': ('slice', info['elem'], True, str(n_len))})
                promoted_any = True
                continue
            if allow_mixed:
                specs.append({'name': p, 'mode': 'plain', 'type': t})
                continue
            # Unused pointer param (e.g. neither deref nor indexed) -> bail so we don't invent length
            return None
        # B2: Refuse slice promotion when a wrapper would simultaneously form `&[T]` + `&mut [T]`,
        # multiple `&mut [T]` slices, or `&[T]` + `&mut [T; N]` from potentially aliasing raw pointers.
        n_slice_ro = sum(1 for sp in specs if sp['mode'] == 'slice_ro')
        n_slice_rw = sum(1 for sp in specs if sp['mode'] == 'slice_rw')
        n_arr_rw = sum(1 for sp in specs if sp['mode'] == 'arr_rw')
        if ((n_slice_rw > 0 and (n_slice_ro > 0 or n_slice_rw > 1)) or (n_slice_ro > 0 and n_arr_rw > 0)) and not disjoint_params:
            if allow_mixed:
                pmap = dict(params)
                specs = [
                    {'name': sp['name'], 'mode': 'plain', 'type': pmap[sp['name']]}
                    if sp['mode'] in ('slice_ro', 'slice_rw') else sp
                    for sp in specs
                ]
                promoted_any = any(sp['mode'] != 'plain' for sp in specs)
            else:
                return None
        # NB4: Refuse multi-array write-back promotion if any write-only `arr_rw` has sparse or conditional writes.
        mut_arr_cnt = sum(1 for sp in specs if sp['mode'] in ('arr_rw', 'slice_rw'))
        if mut_arr_cnt > 1:
            for sp in specs:
                if sp['mode'] == 'arr_rw' and not sp.get('read') and not sp.get('uncond_full_write'):
                    if allow_mixed:
                        pmap = dict(params)
                        specs = [
                            {'name': s['name'], 'mode': 'plain', 'type': pmap[s['name']]}
                            if (s['mode'] == 'arr_rw' and not s.get('read') and not s.get('uncond_full_write')) else s
                            for s in specs
                        ]
                        promoted_any = any(s['mode'] != 'plain' for s in specs)
                        break
                    return None
        return specs if promoted_any else None

    def _is_zero_init(self, node):
        if node is None:
            return True
        if isinstance(node, c_ast.InitList):
            return all(self._is_zero_init(x) for x in (node.exprs or []))
        if isinstance(node, c_ast.Constant):
            return node.value.rstrip('uUlLfF') in ('0', '0.0', '0x0')
        return False

    def _find_hoistable_arrays(self, fd, wanted_names):
        """Find unique-name constant-size zero/uninitialized local array declarations anywhere in
        `fd.body` whose names are in `wanted_names` and can be safely hoisted into the `unsafe` shim."""
        hoist = []
        param_names = {p for p, _ in self.funcs[fd.decl.name][2]} if fd.decl.name in self.funcs else set()
        decl_counts = {}
        all_locals = set()
        decls_list = []
        for node in walk(fd.body):
            if isinstance(node, c_ast.Decl) and node.name:
                decl_counts[node.name] = decl_counts.get(node.name, 0) + 1
                all_locals.add(node.name)
                decls_list.append(node)
        seen_out = set()
        for d in decls_list:
            if d.name in wanted_names and d.name not in seen_out and decl_counts.get(d.name, 0) == 1 and self._is_zero_init(d.init):
                try:
                    t = self.ctype(d.type)
                except Exception:
                    t = None
                if t is not None and t[0] == 'arr' and t[2] is not None:
                    ids_in_sz = set(re.findall(r'\b[A-Za-z_]\w*\b', str(t[2]))) - {'as', 'usize'}
                    if not (ids_in_sz & (param_names | all_locals)):
                        z = safe_zero(t)
                        if z is not None:
                            hoist.append((d.name, t, z))
                            seen_out.add(d.name)
        return hoist

    def _prescan_uninit_ptrs(self, fd, params, hoisted_names):
        """Pre-scan local pointer declarations initialized to uninit/NULL and map them to
        1 or 2 pointer bases (recording any local arrays they reference so they get hoisted)."""
        ptr_param_names = {p for p, t in params if t[0] == 'ptr'}
        local_arr_names = set()
        uninit_ptrs = set()
        init_ptrs = {}
        decl_counts = {}
        for node in walk(fd.body):
            if isinstance(node, c_ast.Decl) and node.name:
                decl_counts[node.name] = decl_counts.get(node.name, 0) + 1
                if isinstance(node.type, c_ast.ArrayDecl) and self._is_zero_init(node.init):
                    local_arr_names.add(node.name)
                elif isinstance(node.type, c_ast.PtrDecl):
                    is_null = (
                        node.init is None
                        or (isinstance(node.init, c_ast.Constant) and node.init.value.rstrip('uUlL') == '0')
                        or (isinstance(node.init, c_ast.ID) and node.init.name == 'NULL')
                    )
                    if is_null:
                        uninit_ptrs.add(node.name)
                    else:
                        init_ptrs[node.name] = node.init
        if not uninit_ptrs and not init_ptrs:
            return {}, set(), set()

        def rhs_root(expr):
            while isinstance(expr, c_ast.Cast):
                expr = expr.expr
            if isinstance(expr, c_ast.FuncCall) and isinstance(expr.name, c_ast.ID) and expr.name.name == 'CONVERT_TO_SHORTPTR':
                args = expr.args.exprs if expr.args else []
                if len(args) == 1:
                    inner = rhs_root(args[0])
                    if isinstance(inner, str):
                        return ('shortptr', inner)
                return None
            if isinstance(expr, c_ast.FuncCall) and isinstance(expr.name, c_ast.ID) and expr.name.name == 'CONVERT_TO_BYTEPTR':
                return None
            if isinstance(expr, c_ast.UnaryOp) and expr.op == '&':
                expr = expr.expr
            if isinstance(expr, c_ast.ArrayRef):
                return rhs_root(expr.name)
            if isinstance(expr, c_ast.BinaryOp) and expr.op in ('+', '-'):
                r = rhs_root(expr.left)
                return r if r is not None else rhs_root(expr.right)
            if isinstance(expr, c_ast.TernaryOp):
                r1 = rhs_root(expr.iftrue)
                r2 = rhs_root(expr.iffalse)
                if r1 is not None and r2 is not None:
                    return ('ternary', r1, r2)
                return None
            if isinstance(expr, c_ast.ID):
                return expr.name
            return None

        def _flatten_roots(r):
            if r is None:
                return []
            if isinstance(r, tuple) and r[0] == 'ternary':
                return _flatten_roots(r[1]) + _flatten_roots(r[2])
            return [r]

        assigns_by = {q: [] for q in (uninit_ptrs | set(init_ptrs.keys()) | ptr_param_names) if decl_counts.get(q, 0) <= 1}
        for q in ptr_param_names:
            if q in assigns_by:
                assigns_by[q].append(q)
        for q, init_n in init_ptrs.items():
            if q in assigns_by:
                for r in _flatten_roots(rhs_root(init_n)):
                    if r and r != q and r != 'NULL':
                        assigns_by[q].append(r)
        for node in walk(fd.body):
            if isinstance(node, c_ast.Assignment) and node.op == '=' and isinstance(node.lvalue, c_ast.ID) and node.lvalue.name in assigns_by:
                for r in _flatten_roots(rhs_root(node.rvalue)):
                    if r and r != node.lvalue.name and r != 'NULL':
                        assigns_by[node.lvalue.name].append(r)
        local_ptr_init = {}
        for node in walk(fd.body):
            if isinstance(node, c_ast.Decl) and node.name and isinstance(node.type, c_ast.PtrDecl) and node.init is not None:
                rr = _flatten_roots(rhs_root(node.init))
                if rr:
                    local_ptr_init[node.name] = rr
        for q, roots in assigns_by.items():
            expanded = []
            for r in roots:
                if isinstance(r, str) and r in local_ptr_init:
                    expanded.extend(local_ptr_init[r])
                else:
                    expanded.append(r)
            assigns_by[q] = expanded

        mapping = {}
        need_hoist = set()
        need_shortptr = set()
        for q, roots in assigns_by.items():
            uniq = []
            ok = bool(roots)
            for r in roots:
                if isinstance(r, tuple) and r[0] == 'shortptr' and r[1] in ptr_param_names:
                    bid = ('shortptr', rename(r[1]))
                elif isinstance(r, str) and r in ptr_param_names:
                    bid = rename(r)
                elif isinstance(r, str) and r in local_arr_names:
                    bid = f'_p_{rename(r)}'
                else:
                    ok = False
                    break
                if bid not in uniq:
                    uniq.append(bid)
            if not ok:
                continue
            if q in ptr_param_names:
                if len(uniq) >= 3:
                    for r in roots:
                        if isinstance(r, str) and r in local_arr_names:
                            need_hoist.add(r)
                    mapping[q] = ('multi', tuple(uniq))
                continue
            if q in init_ptrs and len(uniq) != 2:
                continue
            for r in roots:
                if isinstance(r, tuple) and r[0] == 'shortptr' and r[1] in ptr_param_names:
                    need_shortptr.add(r[1])
                elif isinstance(r, str) and r in local_arr_names:
                    need_hoist.add(r)
            if len(uniq) == 1:
                mapping[q] = ('single', uniq[0])
            elif len(uniq) == 2:
                mapping[q] = ('pair', uniq[0], uniq[1])
        return mapping, need_hoist, need_shortptr

    def try_closure_safe_body(self, fd, name, ret, params, orig_unsafe_lines, by_val_deref=None, force_body_twin=False, pub_body=False):
        """Try splitting an `unsafe fn` into a 100% safe `#[target_feature]` `{name}_body`
        (taking zero raw pointers, using safe `isize` offsets and `impl Fn` closures) plus a
        compact `unsafe` shim keeping the exact signature and 1 `unsafe` region.
        Returns `(body_fn_lines, shim_body_lines, new_emitted_comments, twin_info_or_None)` or None."""
        ret_ptr_param = None
        if ret[0] == 'ptr':
            # Allow lifting pointer-returning helpers (e.g. `memset_zero_avx_ref`) when every `return`
            # statement simply returns a pointer parameter verbatim (optionally cast): `_body` returns `()`,
            # and the shim returns `p as <ret>`.
            rets = [nd for nd in walk(fd.body) if isinstance(nd, c_ast.Return)]
            pnames_ptr = {p for p, t in params if t[0] == 'ptr'}
            if rets:
                cand = None
                ok_rp = True
                for rn_nd in rets:
                    ex = rn_nd.expr
                    while isinstance(ex, c_ast.Cast):
                        ex = ex.expr
                    if isinstance(ex, c_ast.ID) and ex.name in pnames_ptr and not assigned_param(fd.body, ex.name):
                        if cand is None:
                            cand = ex.name
                        elif cand != ex.name:
                            ok_rp = False
                            break
                    else:
                        ok_rp = False
                        break
                if ok_rp and cand is not None:
                    ret_ptr_param = cand
            if ret_ptr_param is None:
                return None
        if orig_unsafe_lines < 4 and not force_body_twin:
            return None

        uninit_map, pre_hoist, pre_shortptr = self._prescan_uninit_ptrs(fd, params, set())
        wanted_hoist = set(pre_hoist)
        hoisted_spec = self._find_hoistable_arrays(fd, wanted_hoist) if wanted_hoist else []
        for attempt in range(6):
            saved_out = self.out
            saved_emitted = set(self.emitted_comments)
            saved_indent = self.indent
            saved_scopes = self.scopes
            saved_const = set(self.const_vars)
            saved_mut = set(self.mutable_vars)
            saved_aligned = set(self.aligned_locals)
            saved_byval = set(self.by_val_deref_params)
            saved_allow = self.allow_outline
            saved_fzi = self.force_zero_init

            self.out = []
            self.indent = 1
            self.used_unsafe = False
            self.allow_outline = False
            self.force_zero_init = False
            self.closure_mode = True
            self.closure_bases = {}
            self.closure_shim_setup = []
            self.closure_ops = []
            self.closure_op_map = {}
            self.closure_null_checks = {}
            self.closure_zero_poffs = set()
            self.closure_hoisted_arrs = {h[0] for h in hoisted_spec}
            self.closure_escaped_arrs = set()
            self.closure_derived_map = {}
            self.closure_sel_helpers = {}
            self.closure_hoisted_memalign = {}
            self.closure_outer_const_params = {}
            self.closure_outer_ro_structs = set()
            self.fn_ret = ('void',) if ret_ptr_param is not None else ret
            self.closure_ret_ptr_param = ret_ptr_param
            self.fn_body = fd.body
            self.by_val_deref_params = set(by_val_deref or ())

            # Hoist top-level `let buf = aom_memalign(align, const_size); if !buf { return c; } ... aom_free(buf);`
            # into the unsafe shim so the entire body (e.g., `av1_selfguided_restoration_*`) stays 100% safe.
            memalign_free_rn = None
            top_items = fd.body.block_items or []
            for ti_idx, item in enumerate(top_items):
                if isinstance(item, c_ast.Decl) and item.name and isinstance(item.type, c_ast.PtrDecl) and item.init is not None:
                    uinit = item.init
                    while isinstance(uinit, c_ast.Cast):
                        uinit = uinit.expr
                    if (isinstance(uinit, c_ast.FuncCall) and isinstance(uinit.name, c_ast.ID)
                            and uinit.name.name == 'aom_memalign' and uinit.args and len(uinit.args.exprs) == 2):
                        mname = item.name
                        # Check for matching `if (!buf) return <const>;` right after and a single `aom_free(buf);`
                        next_it = top_items[ti_idx + 1] if ti_idx + 1 < len(top_items) else None
                        null_ret = None
                        if isinstance(next_it, c_ast.If) and next_it.iffalse is None:
                            cond = next_it.cond
                            while True:
                                if isinstance(cond, c_ast.FuncCall) and isinstance(cond.name, c_ast.ID) and cond.name.name in ('LIKELY', 'UNLIKELY') and cond.args and len(cond.args.exprs) == 1:
                                    cond = cond.args.exprs[0]
                                elif isinstance(cond, c_ast.UnaryOp) and cond.op == '!' and isinstance(cond.expr, c_ast.UnaryOp) and cond.expr.op == '!':
                                    cond = cond.expr.expr
                                elif isinstance(cond, c_ast.BinaryOp) and cond.op == '!=' and isinstance(cond.right, c_ast.Constant) and cond.right.value == '0':
                                    cond = cond.left
                                else:
                                    break
                            is_null_chk = (
                                (isinstance(cond, c_ast.UnaryOp) and cond.op == '!' and isinstance(cond.expr, c_ast.ID) and cond.expr.name == mname)
                                or (isinstance(cond, c_ast.BinaryOp) and cond.op == '=='
                                    and ((isinstance(cond.left, c_ast.ID) and cond.left.name == mname and isinstance(cond.right, c_ast.Constant) and cond.right.value == '0')
                                         or (isinstance(cond.right, c_ast.ID) and cond.right.name == mname and isinstance(cond.left, c_ast.Constant) and cond.left.value == '0')))
                            )
                            if is_null_chk:
                                tbr = next_it.iftrue
                                if isinstance(tbr, c_ast.Compound) and tbr.block_items and len(tbr.block_items) == 1:
                                    tbr = tbr.block_items[0]
                                if isinstance(tbr, c_ast.Return) and tbr.expr is not None:
                                    null_ret = tbr.expr
                        free_nodes = [
                            nd for nd in walk(fd.body)
                            if isinstance(nd, c_ast.FuncCall) and isinstance(nd.name, c_ast.ID)
                            and nd.name.name == 'aom_free' and nd.args and len(nd.args.exprs) == 1
                            and isinstance(nd.args.exprs[0], c_ast.ID) and nd.args.exprs[0].name == mname
                        ]
                        if null_ret is not None and len(free_nodes) == 1 and not assigns(fd.body, mname):
                            # Ensure no local/param IDs in align/size exprs (ignoring `sizeof(*buf)`)
                            all_syms = {p for p, _ in params} | {nd.name for nd in walk(fd.body) if isinstance(nd, c_ast.Decl) and nd.name}
                            align_n, size_n = uinit.args.exprs
                            def _ids_outside_sizeof(nd):
                                if isinstance(nd, c_ast.UnaryOp) and nd.op == 'sizeof':
                                    return set()
                                if isinstance(nd, c_ast.ID):
                                    return {nd.name}
                                out_ids = set()
                                for _, ch in nd.children():
                                    out_ids |= _ids_outside_sizeof(ch)
                                return out_ids
                            used_ids = _ids_outside_sizeof(align_n) | _ids_outside_sizeof(size_n)
                            if not (used_ids & all_syms):
                                try:
                                    mt = self.ctype(item.type)
                                    if mt[0] == 'ptr':
                                        rn_m = rename(mname)
                                        self.scopes = [{mname: mt}]
                                        self.closure_mode = False
                                        al_e = self.cast(self.as_int(self.expr(align_n)), ('int', 'usize'))
                                        sz_e = self.cast(self.as_int(self.expr(size_n)), ('int', 'usize'))
                                        nr_e = self.cast(self.as_int(self.expr(null_ret)), ret)
                                        self.closure_mode = True
                                        self.used_unsafe = False
                                        self.closure_shim_setup.append(
                                            f'let {rn_m}: {rust_type(mt)} = aom_memalign({al_e.code}, {sz_e.code}) as {rust_type(mt)};'
                                        )
                                        self.closure_shim_setup.append(f'if {rn_m}.is_null() {{ return {nr_e.code}; }}')
                                        self.closure_bases[rn_m] = (rn_m, mt[1], False)
                                        self.closure_hoisted_memalign[mname] = (rn_m, mt[1])
                                        memalign_free_rn = rn_m
                                except Exception:
                                    self.closure_mode = True
                                    self.used_unsafe = False
                        break

            # Emit hoisted local arrays in the shim and register their raw-pointer bases.
            unaligned_hoist = []
            for aname, atype, azero in hoisted_spec:
                rn = rename(aname)
                is_2d = atype[1][0] == 'arr'
                elem_t = atype[1][1] if is_2d else atype[1]
                ptr_expr = f'{rn}.0.as_mut_ptr()' if aname in self.aligned else f'{rn}.as_mut_ptr()'
                if is_2d:
                    ptr_expr = f'{ptr_expr} as *mut {rust_type(elem_t)}'
                if aname in self.aligned:
                    al = self.aligned[aname]
                    self.closure_shim_setup.append(f'let mut {rn}: Aligned{al}<{rust_type(atype)}> = Aligned{al}({azero});')
                    self.closure_shim_setup.append(f'let _p_{rn} = {ptr_expr};')
                else:
                    unaligned_hoist.append((rn, atype, azero, ptr_expr))
                self.closure_bases[f'_p_{rn}'] = (f'_p_{rn}', elem_t, False)
            if len(unaligned_hoist) >= 3:
                # Factor repeated identical zero-initializers (e.g. `_mm256_setzero_si256()`) into `let _z = ...;`
                # so 3-4 stack buffer declarations pack onto a single rustfmt line.
                m_elems = [re.match(r'^\[(.+);\s*(.+)\]$', az) for _, _, az, _ in unaligned_hoist]
                if all(m_elems) and len({m.group(1) for m in m_elems}) == 1 and len(m_elems[0].group(1)) >= 12:
                    zval = m_elems[0].group(1)
                    lhs = ', '.join(f'mut {rn}' for rn, _, _, _ in unaligned_hoist)
                    rhs = ', '.join(f'[_z; {m.group(2)}]' for m in m_elems)
                    l1 = f'let ({lhs}) = ({rhs});'
                    if len(l1) <= 92:
                        self.closure_shim_setup.append(f'let _z = {zval};')
                        self.closure_shim_setup.append(l1)
                    else:
                        for rn, atype, azero, _ in unaligned_hoist:
                            self.closure_shim_setup.append(f'let mut {rn} = {azero};')
                else:
                    for rn, atype, azero, _ in unaligned_hoist:
                        self.closure_shim_setup.append(f'let mut {rn} = {azero};')
                for rn, _, _, pe in unaligned_hoist:
                    self.closure_shim_setup.append(f'let _p_{rn} = {pe};')
            elif len(unaligned_hoist) == 2:
                lhs = ', '.join(f'mut {rn}' for rn, _, _, _ in unaligned_hoist)
                rhs = ', '.join(azero for _, _, azero, _ in unaligned_hoist)
                plhs = ', '.join(f'_p_{rn}' for rn, _, _, _ in unaligned_hoist)
                prhs = ', '.join(pe for _, _, _, pe in unaligned_hoist)
                l1 = f'let ({lhs}) = ({rhs});'
                l2 = f'let ({plhs}) = ({prhs});'
                if len(l1) <= 86:
                    self.closure_shim_setup.append(l1)
                else:
                    for rn, atype, azero, _ in unaligned_hoist:
                        self.closure_shim_setup.append(f'let mut {rn} = {azero};')
                if len(l2) <= 74:
                    self.closure_shim_setup.append(l2)
                else:
                    for rn, _, _, pe in unaligned_hoist:
                        self.closure_shim_setup.append(f'let _p_{rn} = {pe};')
            else:
                for rn, atype, azero, ptr_expr in unaligned_hoist:
                    self.closure_shim_setup.append(f'let mut {rn} = {azero};')
                    self.closure_shim_setup.append(f'let _p_{rn} = {ptr_expr};')

            init_scope = {}
            val_params = []
            ro_struct_params = set()
            offset0_ref_params = {}  # p -> ('ref', inner_t, is_const)
            # Promote read-only `*const Struct` params (never assigned/offset/null-checked) to `&Struct`
            # (`&*p` in the shim) so scalar field reads need zero closures while pointer fields still work via `sptr`.
            for p, t in params:
                if t[0] == 'ptr' and t[1][0] == 'struct' and t[2] and not assigned_param(fd.body, p):
                    safe_ro = True
                    for nd in walk(fd.body):
                        if isinstance(nd, c_ast.BinaryOp) and nd.op in ('+', '-', '==', '!=') and (
                                (isinstance(nd.left, c_ast.ID) and nd.left.name == p)
                                or (isinstance(nd.right, c_ast.ID) and nd.right.name == p)):
                            safe_ro = False
                            break
                        if isinstance(nd, c_ast.UnaryOp) and nd.op in ('!', '*', '&') and isinstance(nd.expr, c_ast.ID) and nd.expr.name == p:
                            safe_ro = False
                            break
                        if isinstance(nd, c_ast.ArrayRef) and isinstance(nd.name, c_ast.ID) and nd.name.name == p:
                            safe_ro = False
                            break
                        if isinstance(nd, c_ast.Cast) and isinstance(nd.expr, c_ast.ID) and nd.expr.name == p:
                            safe_ro = False
                            break
                    if safe_ro:
                        ro_struct_params.add(p)
            # Promote offset-0-only `*const`/`*mut` vector params on non-export helpers to `&T`/`&mut T`
            # (zero closures, zero aliasing issues on `&T`, and strictly <= 2 `&mut` vector params on known disjoint helpers).
            if force_body_twin:
                _vec_load_fns = {
                    '__m128i': {'_mm_load_si128', '_mm_loadu_si128'},
                    '__m256i': {'_mm256_load_si256', '_mm256_loadu_si256'},
                    '__m128': {'_mm_loadu_ps'},
                    '__m256': {'_mm256_loadu_ps'},
                }
                _vec_store_fns = {
                    '__m128i': {'_mm_store_si128', '_mm_storeu_si128'},
                    '__m256i': {'_mm256_store_si256', '_mm256_storeu_si256'},
                    '__m128': {'_mm_storeu_ps'},
                    '__m256': {'_mm256_storeu_ps'},
                }
                parent_map = {}
                for nd in walk(fd.body):
                    for _, ch in nd.children():
                        parent_map[id(ch)] = nd
                mut_ref_cnt = 0
                for p, t in params:
                    if t[0] == 'ptr' and t[1][0] == 'vec' and not assigned_param(fd.body, p):
                        vt_nm = t[1][1]
                        ok_fns = _vec_load_fns.get(vt_nm, set()) | (set() if t[2] else _vec_store_fns.get(vt_nm, set()))
                        uses = [nd for nd in walk(fd.body) if isinstance(nd, c_ast.ID) and nd.name == p]
                        if not uses:
                            continue
                        ok_o0 = True
                        written_o0 = False
                        for u in uses:
                            par = parent_map.get(id(u))
                            if isinstance(par, c_ast.UnaryOp) and par.op == '*':
                                gpar = parent_map.get(id(par))
                                if isinstance(gpar, c_ast.Assignment) and gpar.lvalue is par:
                                    written_o0 = True
                                continue
                            if isinstance(par, c_ast.ExprList):
                                gpar = parent_map.get(id(par))
                                if (isinstance(gpar, c_ast.FuncCall) and isinstance(gpar.name, c_ast.ID)
                                        and gpar.name.name in ok_fns and par.exprs and par.exprs[0] is u):
                                    if gpar.name.name in _vec_store_fns.get(vt_nm, set()):
                                        written_o0 = True
                                    continue
                            ok_o0 = False
                            break
                        if ok_o0:
                            is_ro_o0 = t[2] or not written_o0
                            if not is_ro_o0:
                                if mut_ref_cnt >= 2 or (pub_body and not name.startswith('av1_nn_propagate_')):
                                    continue
                                mut_ref_cnt += 1
                            offset0_ref_params[p] = ('ref', t[1], is_ro_o0)
            self.mutable_vars = set()
            self.const_vars = set()
            for p, t in params:
                rn = rename(p)
                if p in ro_struct_params:
                    self.closure_bases[rn] = (rn, t[1], True)
                    ref_t = ('ref', t[1], True)
                    val_params.append((p, ref_t))
                    init_scope[p] = ref_t
                    self.const_vars.add(p)
                elif p in offset0_ref_params:
                    ref_t = offset0_ref_params[p]
                    val_params.append((p, ref_t))
                    init_scope[p] = ref_t
                    self.const_vars.add(p)
                elif t[0] == 'ptr':
                    flat_t = t[1]
                    while flat_t[0] == 'arr':
                        flat_t = flat_t[1]
                    base_expr = f'{rn}.cast::<{rust_type(flat_t)}>()' if flat_t != t[1] else rn
                    self.closure_bases[rn] = (base_expr, flat_t, t[2])
                    mspec = uninit_map.get(p)
                    if mspec is not None and mspec[0] == 'multi':
                        poff_t = ('poffn', mspec[1], t[1], t[2], False, None)
                        init_scope[p] = poff_t
                        self.line(f'let mut {rn}: (u8, isize) = (0, 0);')
                        self.mutable_vars.add(p)
                    else:
                        poff_t = ('poff', rn, t[1], t[2], False)
                        init_scope[p] = poff_t
                        if assigned_param(fd.body, p):
                            self.line(f'let mut {rn}: isize = 0;')
                            self.mutable_vars.add(p)
                        else:
                            self.closure_zero_poffs.add(p)
                            self.const_vars.add(p)
                else:
                    val_params.append((p, t))
                    init_scope[p] = t
                    if t[0] not in ('ref', 'slice') and assigned_param(fd.body, p):
                        self.mutable_vars.add(p)
                    else:
                        self.const_vars.add(p)
            # Pre-register derived CONVERT_TO_SHORTPTR bases needed by uninit local ptrs.
            for sp_p in sorted(pre_shortptr):
                rn = rename(sp_p)
                dkey = ('shortptr', rn)
                if dkey not in self.closure_derived_map and rn in self.closure_bases:
                    dbid = f'_b_{len(self.closure_bases)}'
                    self.closure_shim_setup.append(f'let {dbid}: *mut u16 = ({rn}.addr() << 1) as *mut u16;')
                    self.closure_bases[dbid] = (dbid, ('int', 'u16'), False)
                    self.closure_derived_map[dkey] = dbid
            resolved_uninit = {}
            for q, spec in uninit_map.items():
                if spec[0] == 'single':
                    b = self.closure_derived_map.get(spec[1], spec[1]) if isinstance(spec[1], tuple) else spec[1]
                    resolved_uninit[q] = ('single', b)
                elif spec[0] == 'pair':
                    b0 = self.closure_derived_map.get(spec[1], spec[1]) if isinstance(spec[1], tuple) else spec[1]
                    b1 = self.closure_derived_map.get(spec[2], spec[2]) if isinstance(spec[2], tuple) else spec[2]
                    resolved_uninit[q] = ('pair', b0, b1)
            self.closure_uninit_ptrs = resolved_uninit
            self.closure_outer_const_params = (
                {p: t for p, t in params if t[0] in ('int', 'float', 'bool') and not assigned_param(fd.body, p)}
                if (not force_body_twin or bool(ro_struct_params)) else {}
            )
            self.closure_outer_ro_structs = set(ro_struct_params) if (not force_body_twin or bool(ro_struct_params)) else set()
            self.scopes = [init_scope]

            ok = False
            escaped_now = set()
            try:
                self.block(fd.body.block_items)
                self.flush_comments(fd.body.end_coord.line if getattr(fd.body, 'end_coord', None) else fd.decl.coord.line)
                ok = not self.used_unsafe
                body_lines = self.out
                new_emitted = set(self.emitted_comments)
                ops = list(self.closure_ops)
                null_checks = dict(self.closure_null_checks)
                shim_setup = list(self.closure_shim_setup)
                bases_snap = dict(self.closure_bases)
                static_bases_snap = {k: v for k, v in self.closure_bases.items() if k.startswith('_g_')}
                derived_snap = {dbid: dk for dk, dbid in self.closure_derived_map.items()}
                n_sel_helpers = len(self.closure_sel_helpers)
            except _ClosureBail:
                ok = False
                escaped_now = set(self.closure_escaped_arrs)
                body_lines, new_emitted, ops, null_checks, shim_setup, bases_snap, static_bases_snap, derived_snap, n_sel_helpers = [], saved_emitted, [], {}, [], {}, {}, {}, 0
            except Exception:
                ok = False
                body_lines, new_emitted, ops, null_checks, shim_setup, bases_snap, static_bases_snap, derived_snap, n_sel_helpers = [], saved_emitted, [], {}, [], {}, {}, {}, 0

            # Restore printer state
            self.closure_mode = False
            self.closure_bases = {}
            self.closure_shim_setup = []
            self.closure_ops = []
            self.closure_op_map = {}
            self.closure_null_checks = {}
            self.closure_zero_poffs = set()
            self.closure_hoisted_arrs = set()
            self.closure_escaped_arrs = set()
            self.closure_derived_map = {}
            self.closure_uninit_ptrs = {}
            self.closure_sel_helpers = {}
            self.closure_hoisted_memalign = {}
            self.closure_outer_const_params = {}
            self.closure_outer_ro_structs = set()
            self.out = saved_out
            self.emitted_comments = saved_emitted
            self.indent = saved_indent
            self.scopes = saved_scopes
            self.const_vars = saved_const
            self.mutable_vars = saved_mut
            self.aligned_locals = saved_aligned
            self.by_val_deref_params = saved_byval
            self.allow_outline = saved_allow
            self.force_zero_init = saved_fzi
            self.used_unsafe = False

            if ok:
                body_name = f'{name}_body'
                twin_info = None
                param_rns = {rename(p) for p, t in params if t[0] == 'ptr'}
                only_derived_setup = (
                    len(shim_setup) == len(derived_snap) + n_sel_helpers
                    and all(dk[0] in ('shortptr', 'byteptr') and dk[1] in param_rns for dk in derived_snap.values())
                )
                if (force_body_twin and only_derived_setup and not null_checks and ops
                        and not ro_struct_params
                        and all(d is not None for _, _, _, d in ops)):
                    # Allow `FnMut` for write closures on non-public leaf twins whose write ops are never forwarded into closures.
                    can_mut_writes = (not pub_body and name not in self.public and not self.cfg.get('public_all')
                        and not any(
                            re.search(rf'(?:&|\|[^|]*\|\s*[^;]*)\b{re.escape(onm)}\b', bl)
                            for onm, _, _, d in ops if d and d[0] == 'write'
                            for bl in body_lines if not bl.lstrip().startswith('//')
                        ))
                    if can_mut_writes:
                        ops = [
                            (onm, fn_ty.replace('impl Fn(', 'impl FnMut(', 1), clos, d)
                            if (d and d[0] == 'write' and fn_ty.startswith('impl Fn('))
                            else (onm, fn_ty, clos, d)
                            for onm, fn_ty, clos, d in ops
                        ]
                    twin_info = {
                        'body_name': body_name,
                        'params': params,
                        'val_packed': len(val_params) >= 2,
                        'ops_descs': [d for _, _, _, d in ops],
                        'ret': ret,
                        'static_bases': static_bases_snap,
                        'derived_bases': derived_snap,
                        'ref_params': offset0_ref_params,
                        'mut_writes': can_mut_writes,
                    }

                # Merge closures sharing the same op template across different same-type pointer bases
                # into one indexed closure `|i: usize, ...| unsafe { op([p0, p1, ...][i].offset(o)...) }`.
                # LLVM constant-folds constant `i = 0, 1, ...` away completely (zero overhead, zero bounds checks).
                if twin_info is None and len(ops) >= 2:
                    def _merge_key(desc):
                        if desc is None:
                            return None
                        k = desc[0]
                        if k == 'read':
                            _, bid, elem_t, isb, unal = desc
                            if bid not in bases_snap:
                                return None
                            _, oelem, _ = bases_snap[bid]
                            return (('read', rust_type(oelem), rust_type(elem_t), isb, unal), bid)
                        if k == 'write':
                            _, op_s, bid, elem_t, isb, unal = desc
                            if bid not in bases_snap:
                                return None
                            _, oelem, oc = bases_snap[bid]
                            if oc:
                                return None
                            return (('write', op_s, rust_type(oelem), rust_type(elem_t), isb, unal), bid)
                        if k in ('intrin', 'call_simple'):
                            if k == 'call_simple':
                                _, cname, ret_t, arg_kps, param_ts, fnptr_ty = desc
                            else:
                                _, cname, ret_t, arg_kps, param_ts = desc
                                fnptr_ty = None
                            poff_idxs = [ii for ii, kp in enumerate(arg_kps) if kp[0] in ('poff', 'poff0')]
                            if not poff_idxs or not all(kp[0] in ('poff', 'poff0', 'val', 'null') for kp in arg_kps):
                                return None
                            bids_here = {arg_kps[ii][1] for ii in poff_idxs}
                            if len(bids_here) != 1:
                                return None
                            bid = next(iter(bids_here))
                            if bid not in bases_snap:
                                return None
                            _, oelem, oc = bases_snap[bid]
                            if any((not param_ts[ii][2]) and oc for ii in poff_idxs):
                                return None
                            norm_kps = tuple(
                                ('SLOT', kp[2] if kp[0] == 'poff' else False, kp[3] if kp[0] == 'poff' else kp[2], kp[0])
                                if ii in poff_idxs else kp
                                for ii, kp in enumerate(arg_kps)
                            )
                            return ((k, cname, fnptr_ty, tuple(poff_idxs), rust_type(oelem), norm_kps), bid)
                        return None

                    groups = {}
                    key_per_idx = []
                    for idx_o, (_, _, _, d) in enumerate(ops):
                        mk = _merge_key(d)
                        key_per_idx.append(mk)
                        if mk is not None:
                            groups.setdefault(mk[0], []).append(idx_o)

                    # Only merge groups with >= 2 ops
                    new_ops = []
                    rewrites = {}  # old_op_name -> (new_op_name, idx_in_group)
                    consumed = set()
                    for idx_o, (op_nm, fn_ty, clos, d) in enumerate(ops):
                        if idx_o in consumed:
                            continue
                        mk = key_per_idx[idx_o]
                        if mk is None or len(groups[mk[0]]) < 2:
                            new_ops.append((op_nm, fn_ty, clos, d))
                            continue
                        gidxs = groups[mk[0]]
                        for gi in gidxs:
                            consumed.add(gi)
                        bids = [key_per_idx[gi][1] for gi in gidxs]
                        oelem = bases_snap[bids[0]][1]
                        assert oelem[0] != 'arr', f'array pointee in merged closure {bids} ({oelem})'
                        all_same_c = len({bases_snap[b][2] for b in bids}) == 1
                        arr_elems = []
                        for bi, b in enumerate(bids):
                            se, _, sc = bases_snap[b]
                            if all_same_c:
                                arr_elems.append(se)
                            else:
                                arr_elems.append(f'{se} as *const {rust_type(oelem)}' if (not sc and bi == 0) else (f'{se} as *const _' if not sc else se))
                        arr_s = f'[{", ".join(arr_elems)}][i]'
                        arr_const = True if not all_same_c else bases_snap[bids[0]][2]

                        def _arr_ptr(off_var, isb, target_ptr_t=None, infer_ok=False):
                            if isb and elem_size(oelem) != 1:
                                ba = f'{arr_s}.byte_offset({off_var})'
                            else:
                                ba = f'{arr_s}.offset({off_var})'
                            if target_ptr_t is None or target_ptr_t == ('ptr', oelem, arr_const):
                                return ba
                            if infer_ok and target_ptr_t[0] == 'ptr':
                                return f'{ba} as {"*const _" if target_ptr_t[2] else "*mut _"}'
                            return f'{ba} as {rust_type(target_ptr_t)}'

                        kind = d[0]
                        if kind == 'read':
                            _, _, elem_t, isb, unal = d
                            rt = rust_type(elem_t)
                            use_b = isb and elem_size(oelem) != 1
                            all_mut = all(not bases_snap[b][2] for b in bids)
                            if all_mut and not unal and not use_b and elem_t == oelem:
                                arr_c = f'[{", ".join(bases_snap[b][0] for b in bids)}]'
                                m_clos = f'_rdm_n({arr_c})'
                            else:
                                c_elems = [se if sc else f'{se}.cast_const()' for se, _, sc in (bases_snap[b] for b in bids)]
                                arr_c = f'[{", ".join(c_elems)}]'
                                if not unal and not use_b and elem_t == oelem:
                                    m_clos = f'_rd_n({arr_c})'
                                elif unal:
                                    m_clos = f'_rdu_bn({arr_c})' if use_b else f'_rdu_n({arr_c})'
                                else:
                                    m_clos = f'_rda_bn({arr_c})' if use_b else f'_rda_n({arr_c})'
                            m_ty = f'impl Fn(usize, isize) -> {rt}'
                        elif kind == 'write':
                            _, op_s, _, elem_t, isb, unal = d
                            rt = rust_type(elem_t)
                            use_b = isb and elem_size(oelem) != 1
                            if op_s == '=':
                                arr_m = f'[{", ".join(bases_snap[b][0] for b in bids)}]'
                                if not unal and not use_b and elem_t == oelem:
                                    m_clos = f'_wr_n({arr_m})'
                                elif unal:
                                    m_clos = f'_wru_bn({arr_m})' if use_b else f'_wru_n({arr_m})'
                                else:
                                    m_clos = f'_wra_bn({arr_m})' if use_b else f'|i: usize, o, v| unsafe {{ core::ptr::write({arr_s}.offset(o) as *mut _, v) }}'
                            else:
                                pe = _arr_ptr('o', isb, ('ptr', elem_t, False), infer_ok=False)
                                deref = f'*({pe})' if ' as ' in pe else f'*{pe}'
                                m_clos = f'|i: usize, o, v| unsafe {{ {deref} {op_s} v }}'
                            m_ty = f'impl Fn(usize, isize, {rt})'
                        else:
                            if kind == 'call_simple':
                                _, cname, ret_t, arg_kps, param_ts, fnptr_ty = d
                            else:
                                _, cname, ret_t, arg_kps, param_ts = d
                                fnptr_ty = None
                            poff_set = set(mk[0][3])
                            m_fn_ts = ['usize']
                            m_cparams = ['i: usize']
                            if fnptr_ty is not None:
                                m_fn_ts.append(fnptr_ty)
                                m_cparams.append('f')
                            m_cargs = []
                            for ai, (kp, pt) in enumerate(zip(arg_kps, param_ts)):
                                if ai in poff_set:
                                    if kp[0] == 'poff0':
                                        pe = arr_s if pt == ('ptr', oelem, arr_const) else f'{arr_s} as {"*const _" if pt[2] else "*mut _"}'
                                        m_cargs.append(pe)
                                    else:
                                        on = f'o{ai}'
                                        isb = kp[2]
                                        m_fn_ts.append('isize')
                                        m_cparams.append(on)
                                        pe = _arr_ptr(on, isb, pt, infer_ok=(kind != 'intrin' or cname not in RUST_REF))
                                        m_cargs.append(f'&core::ptr::read_unaligned({pe})' if (kind == 'intrin' and cname in RUST_REF) else pe)
                                elif kp[0] == 'null':
                                    m_cargs.append('core::ptr::null()' if kp[1] else 'core::ptr::null_mut()')
                                else:
                                    vn = f'a{ai}'
                                    m_fn_ts.append(kp[1])
                                    m_cparams.append(vn)
                                    m_cargs.append(vn)
                            ret_s = '' if ret_t[0] == 'void' else f' -> {rust_type(ret_t)}'
                            m_ty = f'impl Fn({", ".join(m_fn_ts)}){ret_s}'
                            callee_m = 'f.unwrap()' if fnptr_ty is not None else cname
                            m_clos = f'|{", ".join(m_cparams)}| unsafe {{ {callee_m}({", ".join(m_cargs)}) }}'
                            if (kind == 'call_simple' and fnptr_ty is None and ret_t[0] == 'void'
                                    and not arr_const and len(arg_kps) in (4, 5)
                                    and arg_kps[0][0] == 'poff0' and arg_kps[1][0] == 'poff0'
                                    and arg_kps[0][1] == arg_kps[1][1]
                                    and all(kp[0] == 'val' for kp in arg_kps[2:])
                                    and not param_ts[1][2]
                                    and cname not in self.exports
                                    and cname not in self.cfg.get('extern_c', [])
                                    and not re.match(self.cfg.get('extern_c_regex', '$^'), cname)):
                                arr_m = f'[{", ".join(bases_snap[b][0] for b in bids)}]'
                                if param_ts[0][2]:
                                    m_clos = f'_cn_a{len(arg_kps) - 2}({arr_m}, {cname})'
                                else:
                                    m_clos = f'_cnm_a{len(arg_kps) - 2}({arr_m}, {cname})'
                            if (kind == 'call_simple' and fnptr_ty is None and ret_t[0] == 'void'
                                    and not arr_const and len(arg_kps) == 3
                                    and arg_kps[0][0] == 'poff' and not arg_kps[0][2]
                                    and arg_kps[1][0] == 'val' and arg_kps[2][0] == 'val'
                                    and not param_ts[0][2]
                                    and cname not in self.exports
                                    and cname not in self.cfg.get('extern_c', [])
                                    and not re.match(self.cfg.get('extern_c_regex', '$^'), cname)):
                                arr_m = f'[{", ".join(bases_snap[b][0] for b in bids)}]'
                                m_clos = f'_cn_o1a2({arr_m}, {cname})'
                            if (kind == 'call_simple' and fnptr_ty is not None and ret_t[0] == 'void'
                                    and not arr_const and len(arg_kps) in (2, 3)
                                    and arg_kps[0][0] == 'poff' and not arg_kps[0][2]
                                    and arg_kps[1][0] == 'poff' and not arg_kps[1][2]
                                    and param_ts[0][2] and not param_ts[1][2]
                                    and param_ts[0][1] == oelem and param_ts[1][1] == oelem):
                                arr_m = f'[{", ".join(bases_snap[b][0] for b in bids)}]'
                                if len(arg_kps) == 2:
                                    m_clos = f'_fn_tx2_n({arr_m})'
                                elif arg_kps[2][0] == 'val':
                                    m_clos = f'_fn_tx3_n({arr_m})'

                        new_ops.append((op_nm, m_ty, m_clos, None))
                        for slot_i, gi in enumerate(gidxs):
                            rewrites[ops[gi][0]] = (op_nm, slot_i)

                    if rewrites:
                        # Map each old op_name to its parameter count so `&_opK` can be rewritten
                        # to `|_a0, ...| _opM(slot, _a0, ...)` when forwarded to a `body_twin`.
                        op_arity = {}
                        for gi_o, (onm, _, cstr, _) in enumerate(ops):
                            if onm in rewrites:
                                p_hdr = cstr.split('|', 2)[1] if cstr.startswith('|') else ''
                                op_arity[onm] = len([x for x in p_hdr.split(',') if x.strip()])
                        ops = new_ops
                        pat_rw = re.compile(r'&(' + '|'.join(re.escape(k) for k in rewrites) + r')\b|\b(' + '|'.join(re.escape(k) for k in rewrites) + r')\(')
                        def _sub_op(m):
                            if m.group(1) is not None:
                                k = m.group(1)
                                t_op, slot_i = rewrites[k]
                                ar = op_arity[k]
                                ps = ', '.join(f'_r{j}' for j in range(ar))
                                return f'|{ps}| {t_op}({slot_i}, {ps})' if ps else f'|| {t_op}({slot_i})'
                            t_op, slot_i = rewrites[m.group(2)]
                            return f'{t_op}({slot_i}, '
                        new_body_lines = []
                        for bl in body_lines:
                            # Don't touch pure comment lines
                            if bl.lstrip().startswith('//'):
                                new_body_lines.append(bl)
                            else:
                                new_body_lines.append(pat_rw.sub(_sub_op, bl))
                        body_lines = new_body_lines

                raw_items = []  # (bpat, bty, sarg, is_clos)
                if len(val_params) >= 2:
                    pats = []
                    tys = []
                    vexprs = []
                    for p, t in val_params:
                        rn = rename(p)
                        m_kw = 'mut ' if (t[0] not in ('ref', 'slice') and assigned_param(fd.body, p)) else ''
                        pats.append(f'{m_kw}{rn}')
                        tys.append(rust_type(t))
                        vexprs.append(f'&*{rn}' if (p in ro_struct_params or (p in offset0_ref_params and offset0_ref_params[p][2])) else (f'&mut *{rn}' if p in offset0_ref_params else rn))
                    raw_items.append((f'({", ".join(pats)})', f'({", ".join(tys)})', f'({", ".join(vexprs)})', False))
                else:
                    for p, t in val_params:
                        rn = rename(p)
                        m_kw = 'mut ' if (t[0] not in ('ref', 'slice') and assigned_param(fd.body, p)) else ''
                        sarg_v = f'&*{rn}' if (p in ro_struct_params or (p in offset0_ref_params and offset0_ref_params[p][2])) else (f'&mut *{rn}' if p in offset0_ref_params else rn)
                        raw_items.append((f'{m_kw}{rn}', rust_type(t), sarg_v, False))
                for bid, nm in null_checks.items():
                    raw_items.append((nm, 'bool', f'{bid}.is_null()', False))
                # Compact single-pointer read/write closures into `ptr_ops` factory calls.
                def _compact_op_clos(clos, desc):
                    if desc is None:
                        return clos
                    k = desc[0]
                    if k == 'read':
                        _, bid, elem_t, isb, unal = desc
                        if bid not in bases_snap:
                            return clos
                        se, oelem, sc = bases_snap[bid]
                        assert oelem[0] != 'arr', f'array pointee in _compact_op_clos read {bid} ({oelem})'
                        use_b = isb and elem_size(oelem) != 1
                        pa = se if sc else f'{se}.cast_const()'
                        if not unal and not use_b and elem_t == oelem:
                            return f'_rd({pa})'
                        if unal:
                            return f'_rdu_b({pa})' if use_b else f'_rdu({pa})'
                        return f'_rda_b({pa})' if use_b else f'_rda({pa})'
                    if k == 'write':
                        _, op_s, bid, elem_t, isb, unal = desc
                        if bid not in bases_snap:
                            return clos
                        se, oelem, sc = bases_snap[bid]
                        assert oelem[0] != 'arr', f'array pointee in _compact_op_clos write {bid} ({oelem})'
                        if sc:
                            return clos
                        use_b = isb and elem_size(oelem) != 1
                        if op_s == '+=':
                            if not unal and not use_b and elem_t == oelem:
                                return f'_wr_add({se})'
                            return clos
                        if op_s != '=':
                            return clos
                        if not unal and not use_b and elem_t == oelem:
                            return f'_wr({se})'
                        if unal:
                            return f'_wru_b({se})' if use_b else f'_wru({se})'
                        return f'_wra_b({se})' if use_b else f'_wra({se})'
                    if k == 'intrin':
                        _, iname, iret, arg_kps, param_ts = desc
                        if (iname == '_mm_loadh_pd' and len(arg_kps) == 2
                                and arg_kps[0] == ('val', '__m128d') and arg_kps[1][0] == 'poff' and arg_kps[1][2]):
                            bid = arg_kps[1][1]
                            if bid in bases_snap:
                                se, _, sc = bases_snap[bid]
                                pa = se if sc else f'{se}.cast_const()'
                                return f'_ldh_pd({pa})'
                        return clos
                    if k == 'call_simple':
                        _, cname, ret_t, arg_kps, param_ts, fnptr_ty = desc
                        is_extern_fn = (fnptr_ty is None and (
                            cname in self.exports
                            or cname in self.cfg.get('extern_c', [])
                            or bool(re.match(self.cfg.get('extern_c_regex', '$^'), cname))
                        ))
                        if is_extern_fn or cname == 'av1_decode_xq':
                            if (len(arg_kps) == 3 and arg_kps[0][0] == 'poff' and not arg_kps[0][2]
                                    and arg_kps[1][0] == 'arr_off' and arg_kps[1][3] == 'as_mut_ptr'
                                    and arg_kps[2][0] in ('ref_local', 'ref_val') and arg_kps[2][1].startswith('&') and not arg_kps[2][1].startswith('&mut') and arg_kps[2][3]
                                    and param_ts[0][2] and not param_ts[1][2] and param_ts[2][2]):
                                b0 = arg_kps[0][1]
                                if b0 in bases_snap:
                                    se0, _, sc0 = bases_snap[b0]
                                    p0 = se0 if sc0 else f'{se0}.cast_const()'
                                    return f'_c1s1r({p0}, {cname})'
                        is_non_extern_fn = (fnptr_ty is None and not is_extern_fn
                                            and cname != 'av1_decode_xq'
                                            and not cname.endswith('_c')
                                            and (cname in getattr(self, 'local_rust_fns', ())
                                                 or not cname.startswith(('av1_lowbd_', 'aom_', 'cfl_'))))
                        if is_non_extern_fn:
                            if (len(arg_kps) == 4 and arg_kps[0][0] == 'poff' and not arg_kps[0][2]
                                    and arg_kps[1][0] == 'val'
                                    and arg_kps[2][0] == 'poff' and arg_kps[2][2]
                                    and arg_kps[3][0] == 'val'
                                    and param_ts[0][2] and not param_ts[2][2]):
                                b0, b2 = arg_kps[0][1], arg_kps[2][1]
                                if b0 in bases_snap and b2 in bases_snap:
                                    se0, _, sc0 = bases_snap[b0]
                                    se2, _, sc2 = bases_snap[b2]
                                    if not sc2:
                                        p0 = se0 if sc0 else f'{se0}.cast_const()'
                                        return f'_c1a1p1b_a1({p0}, {se2}, {cname})'
                            if (len(arg_kps) == 10 and ret_t[0] == 'void'
                                    and arg_kps[0][0] == 'poff0' and arg_kps[1][0] == 'val' and arg_kps[2][0] == 'val' and arg_kps[3][0] == 'val'
                                    and arg_kps[4][0] == 'ref_val' and arg_kps[5][0] == 'poff0'
                                    and all(kp[0] == 'val' for kp in arg_kps[6:])
                                    and not param_ts[0][2] and param_ts[4][2] and not param_ts[5][2]):
                                b0, b5 = arg_kps[0][1], arg_kps[5][1]
                                lc_b = next((rn_s for rn_s in ro_struct_params if rn_s in bases_snap), None)
                                if b0 in bases_snap and b5 in bases_snap and lc_b is not None:
                                    se0, el0, _ = bases_snap[b0]
                                    se5, el5, _ = bases_snap[b5]
                                    if el0[0] == 'ptr' and el0[2] and el5[0] == 'ptr' and not el5[2]:
                                        return f'_c_cnn10({se0}, {rename(lc_b)}, {se5}, {cname})'
                            if (len(arg_kps) == 8 and ret_t[0] == 'void'
                                    and arg_kps[0][0] == 'poff0' and arg_kps[1][0] == 'val'
                                    and arg_kps[2][0] == 'ref_val' and arg_kps[3][0] == 'poff0'
                                    and all(kp[0] == 'val' for kp in arg_kps[4:])
                                    and not param_ts[0][2] and param_ts[2][2] and not param_ts[3][2]):
                                b0, b3 = arg_kps[0][1], arg_kps[3][1]
                                lc_b = next((rn_s for rn_s in ro_struct_params if rn_s in bases_snap), None)
                                if b0 in bases_snap and b3 in bases_snap and lc_b is not None:
                                    se0, el0, _ = bases_snap[b0]
                                    se3, el3, _ = bases_snap[b3]
                                    if el0[0] == 'ptr' and el0[2] and el3[0] == 'ptr' and not el3[2]:
                                        return f'_c_cnn8({se0}, {rename(lc_b)}, {se3}, {cname})'
                            if (len(arg_kps) in (5, 6) and arg_kps[0][0] == 'poff0' and arg_kps[1][0] == 'poff0'
                                    and all(kp[0] == 'val' for kp in arg_kps[2:])
                                    and param_ts[0][2] and not param_ts[1][2]):
                                b0, b1 = arg_kps[0][1], arg_kps[1][1]
                                if b0 in bases_snap and b1 in bases_snap:
                                    se0, _, sc0 = bases_snap[b0]
                                    se1, _, sc1 = bases_snap[b1]
                                    if not sc1:
                                        p0 = se0 if sc0 else f'{se0}.cast_const()'
                                        return f'_c0p2_a{len(arg_kps) - 2}({p0}, {se1}, {cname})'
                            if (len(arg_kps) == 2 and arg_kps[0][0] == 'arr_off' and arg_kps[0][3] == 'as_mut_ptr'
                                    and arg_kps[1][0] == 'arr_off' and arg_kps[1][3] == 'as_mut_ptr'
                                    and not param_ts[0][2] and not param_ts[1][2]):
                                return f'_c_ss({cname})'
                            if (len(arg_kps) == 6 and arg_kps[0][0] == 'val'
                                    and arg_kps[1][0] == 'arr_off' and arg_kps[1][3] == 'as_mut_ptr'
                                    and arg_kps[2][0] == 'val'
                                    and arg_kps[3][0] == 'poff' and not arg_kps[3][2]
                                    and arg_kps[4][0] == 'val' and arg_kps[5][0] == 'val'
                                    and not param_ts[1][2] and param_ts[3][2]):
                                b3 = arg_kps[3][1]
                                if b3 in bases_snap:
                                    se3, _, sc3 = bases_snap[b3]
                                    p3 = se3 if sc3 else f'{se3}.cast_const()'
                                    return f'_c_drz1({p3}, {cname})'
                            if (len(arg_kps) == 6 and arg_kps[0][0] == 'arr_off' and arg_kps[0][3] == 'as_ptr'
                                    and arg_kps[1][0] == 'val'
                                    and arg_kps[2][0] == 'poff' and not arg_kps[2][2]
                                    and arg_kps[3][0] == 'val' and arg_kps[4][0] == 'val' and arg_kps[5][0] == 'val'
                                    and param_ts[0][2] and not param_ts[2][2]):
                                b2 = arg_kps[2][1]
                                if b2 in bases_snap:
                                    se2, _, sc2 = bases_snap[b2]
                                    if not sc2:
                                        return f'_c_tr({se2}, {cname})'
                            if (len(arg_kps) == 9 and arg_kps[0][0] == 'val'
                                    and arg_kps[1][0] == 'poff0' and arg_kps[2][0] == 'val'
                                    and arg_kps[3][0] == 'poff0' and arg_kps[4][0] == 'poff0'
                                    and all(kp[0] == 'val' for kp in arg_kps[5:])
                                    and not param_ts[1][2] and param_ts[3][2] and param_ts[4][2]):
                                b1, b3, b4 = arg_kps[1][1], arg_kps[3][1], arg_kps[4][1]
                                if b1 in bases_snap and b3 in bases_snap and b4 in bases_snap:
                                    se1, _, sc1 = bases_snap[b1]
                                    se3, _, sc3 = bases_snap[b3]
                                    se4, _, sc4 = bases_snap[b4]
                                    if not sc1:
                                        p3 = se3 if sc3 else f'{se3}.cast_const()'
                                        p4 = se4 if sc4 else f'{se4}.cast_const()'
                                        return f'_c_drz2a({se1}, {p3}, {p4}, {cname})'
                            if (len(arg_kps) == 10 and arg_kps[0][0] == 'val' and arg_kps[1][0] == 'val'
                                    and arg_kps[2][0] == 'poff0' and arg_kps[3][0] == 'val'
                                    and arg_kps[4][0] == 'poff0' and arg_kps[5][0] == 'poff0'
                                    and all(kp[0] == 'val' for kp in arg_kps[6:])
                                    and not param_ts[2][2] and param_ts[4][2] and param_ts[5][2]):
                                b2, b4, b5 = arg_kps[2][1], arg_kps[4][1], arg_kps[5][1]
                                if b2 in bases_snap and b4 in bases_snap and b5 in bases_snap:
                                    se2, _, sc2 = bases_snap[b2]
                                    se4, _, sc4 = bases_snap[b4]
                                    se5, _, sc5 = bases_snap[b5]
                                    if not sc2:
                                        p4 = se4 if sc4 else f'{se4}.cast_const()'
                                        p5 = se5 if sc5 else f'{se5}.cast_const()'
                                        return f'_c_drz2b({se2}, {p4}, {p5}, {cname})'
                            if (len(arg_kps) == 4 and arg_kps[0][0] == 'poff0'
                                    and arg_kps[1][0] == 'val' and arg_kps[2][0] == 'poff0'
                                    and arg_kps[3][0] == 'val'
                                    and param_ts[0][2] and not param_ts[2][2]):
                                b0, b2 = arg_kps[0][1], arg_kps[2][1]
                                if b0 in bases_snap and b2 in bases_snap:
                                    se0, _, sc0 = bases_snap[b0]
                                    se2, _, sc2 = bases_snap[b2]
                                    if not sc2:
                                        p0 = se0 if sc0 else f'{se0}.cast_const()'
                                        return f'_c0p2({p0}, {se2}, {cname})'
                            if (len(arg_kps) == 4 and arg_kps[0][0] == 'val' and arg_kps[1][0] == 'val'
                                    and arg_kps[2][0] == 'poff' and not arg_kps[2][2]
                                    and arg_kps[3][0] == 'arr_off' and arg_kps[3][3] == 'as_mut_ptr'
                                    and not param_ts[2][2] and not param_ts[3][2]):
                                b2 = arg_kps[2][1]
                                if b2 in bases_snap:
                                    se2, _, sc2 = bases_snap[b2]
                                    if not sc2:
                                        return f'_c_a2p1s({se2}, {cname})'
                            if (len(arg_kps) == 8
                                    and arg_kps[0][0] == 'arr_off' and arg_kps[0][3] == 'as_mut_ptr'
                                    and arg_kps[1][0] == 'arr_off' and arg_kps[1][3] == 'as_mut_ptr'
                                    and arg_kps[2][0] == 'ref_local' and arg_kps[2][1].startswith('&') and not arg_kps[2][1].startswith('&mut') and arg_kps[2][3]
                                    and arg_kps[3][0] == 'arr_off' and arg_kps[3][3] == 'as_ptr'
                                    and arg_kps[4][0] == 'val' and arg_kps[5][0] == 'val'
                                    and arg_kps[6][0] == 'poff' and not arg_kps[6][2]
                                    and arg_kps[7][0] == 'poff' and not arg_kps[7][2]
                                    and not param_ts[0][2] and not param_ts[1][2] and param_ts[2][2] and param_ts[3][2]
                                    and not param_ts[6][2] and not param_ts[7][2]):
                                b6, b7 = arg_kps[6][1], arg_kps[7][1]
                                if b6 in bases_snap and b7 in bases_snap:
                                    se6, _, sc6 = bases_snap[b6]
                                    se7, _, sc7 = bases_snap[b7]
                                    if not sc6 and not sc7:
                                        return f'_c_qphase2({se6}, {se7}, {cname})'
                            if (len(arg_kps) == 4 and arg_kps[0][0] == 'val' and arg_kps[1][0] == 'val'
                                    and arg_kps[2][0] == 'poff' and not arg_kps[2][2]
                                    and arg_kps[3][0] == 'poff' and not arg_kps[3][2]
                                    and not param_ts[2][2] and not param_ts[3][2]):
                                b2, b3 = arg_kps[2][1], arg_kps[3][1]
                                if b2 in bases_snap and b3 in bases_snap:
                                    se2, _, sc2 = bases_snap[b2]
                                    se3, _, sc3 = bases_snap[b3]
                                    if not sc2 and not sc3:
                                        return f'_c_a2p2({se2}, {se3}, {cname})'
                            if (len(arg_kps) == 5 and arg_kps[0][0] == 'poff' and not arg_kps[0][2]
                                    and arg_kps[1][0] == 'poff' and not arg_kps[1][2]
                                    and arg_kps[0][1] == arg_kps[1][1]
                                    and arg_kps[2][0] == 'val'
                                    and arg_kps[3][0] == 'poff' and not arg_kps[3][2]
                                    and arg_kps[4][0] == 'val'
                                    and not param_ts[0][2] and not param_ts[1][2] and not param_ts[3][2]):
                                b0, b3 = arg_kps[0][1], arg_kps[3][1]
                                if b0 in bases_snap and b3 in bases_snap:
                                    se0, _, sc0 = bases_snap[b0]
                                    se3, _, sc3 = bases_snap[b3]
                                    if not sc0 and not sc3:
                                        return f'_c2p1a2({se0}, {se3}, {cname})'
                            if (len(arg_kps) == 2 and arg_kps[0][0] == 'poff' and arg_kps[1][0] == 'poff'
                                    and not arg_kps[0][2] and not arg_kps[1][2]):
                                b0, b1 = arg_kps[0][1], arg_kps[1][1]
                                if b0 in bases_snap and b1 in bases_snap:
                                    se0, _, sc0 = bases_snap[b0]
                                    se1, _, sc1 = bases_snap[b1]
                                    if param_ts[0][2] and not param_ts[1][2] and not sc1:
                                        p0 = se0 if sc0 else f'{se0}.cast_const()'
                                        return f'_c2({p0}, {se1}, {cname})'
                            if (len(arg_kps) == 3 and arg_kps[0][0] == 'poff' and arg_kps[1][0] == 'poff'
                                    and arg_kps[2][0] == 'val' and not arg_kps[0][2] and not arg_kps[1][2]):
                                b0, b1 = arg_kps[0][1], arg_kps[1][1]
                                if b0 in bases_snap and b1 in bases_snap:
                                    se0, _, sc0 = bases_snap[b0]
                                    se1, _, sc1 = bases_snap[b1]
                                    if param_ts[0][2] and not param_ts[1][2] and not sc1:
                                        p0 = se0 if sc0 else f'{se0}.cast_const()'
                                        return f'_c2ca({p0}, {se1}, {cname})'
                            if (len(arg_kps) in (5, 6) and arg_kps[0][0] == 'poff0' and arg_kps[1][0] == 'poff0'
                                    and all(kp[0] == 'val' for kp in arg_kps[2:])
                                    and param_ts[0][2] and not param_ts[1][2]):
                                b0, b1 = arg_kps[0][1], arg_kps[1][1]
                                if b0 in bases_snap and b1 in bases_snap:
                                    se0, _, sc0 = bases_snap[b0]
                                    se1, _, sc1 = bases_snap[b1]
                                    if not sc1:
                                        p0 = se0 if sc0 else f'{se0}.cast_const()'
                                        return f'_c0p2_a{len(arg_kps) - 2}({p0}, {se1}, {cname})'
                            if (len(arg_kps) == 2 and arg_kps[0][0] == 'arr_off' and arg_kps[0][3] == 'as_mut_ptr'
                                    and arg_kps[1][0] == 'arr_off' and arg_kps[1][3] == 'as_mut_ptr'
                                    and not param_ts[0][2] and not param_ts[1][2]):
                                return f'_c_ss({cname})'
                            if (len(arg_kps) == 6 and arg_kps[0][0] == 'val'
                                    and arg_kps[1][0] == 'arr_off' and arg_kps[1][3] == 'as_mut_ptr'
                                    and arg_kps[2][0] == 'val'
                                    and arg_kps[3][0] == 'poff' and not arg_kps[3][2]
                                    and arg_kps[4][0] == 'val' and arg_kps[5][0] == 'val'
                                    and not param_ts[1][2] and param_ts[3][2]):
                                b3 = arg_kps[3][1]
                                if b3 in bases_snap:
                                    se3, _, sc3 = bases_snap[b3]
                                    p3 = se3 if sc3 else f'{se3}.cast_const()'
                                    return f'_c_drz1({p3}, {cname})'
                            if (len(arg_kps) == 6 and arg_kps[0][0] == 'arr_off' and arg_kps[0][3] == 'as_ptr'
                                    and arg_kps[1][0] == 'val'
                                    and arg_kps[2][0] == 'poff' and not arg_kps[2][2]
                                    and arg_kps[3][0] == 'val' and arg_kps[4][0] == 'val' and arg_kps[5][0] == 'val'
                                    and param_ts[0][2] and not param_ts[2][2]):
                                b2 = arg_kps[2][1]
                                if b2 in bases_snap:
                                    se2, _, sc2 = bases_snap[b2]
                                    if not sc2:
                                        return f'_c_tr({se2}, {cname})'
                            if (len(arg_kps) == 9 and arg_kps[0][0] == 'val'
                                    and arg_kps[1][0] == 'poff0' and arg_kps[2][0] == 'val'
                                    and arg_kps[3][0] == 'poff0' and arg_kps[4][0] == 'poff0'
                                    and all(kp[0] == 'val' for kp in arg_kps[5:])
                                    and not param_ts[1][2] and param_ts[3][2] and param_ts[4][2]):
                                b1, b3, b4 = arg_kps[1][1], arg_kps[3][1], arg_kps[4][1]
                                if b1 in bases_snap and b3 in bases_snap and b4 in bases_snap:
                                    se1, _, sc1 = bases_snap[b1]
                                    se3, _, sc3 = bases_snap[b3]
                                    se4, _, sc4 = bases_snap[b4]
                                    if not sc1:
                                        p3 = se3 if sc3 else f'{se3}.cast_const()'
                                        p4 = se4 if sc4 else f'{se4}.cast_const()'
                                        return f'_c_drz2a({se1}, {p3}, {p4}, {cname})'
                            if (len(arg_kps) == 10 and arg_kps[0][0] == 'val' and arg_kps[1][0] == 'val'
                                    and arg_kps[2][0] == 'poff0' and arg_kps[3][0] == 'val'
                                    and arg_kps[4][0] == 'poff0' and arg_kps[5][0] == 'poff0'
                                    and all(kp[0] == 'val' for kp in arg_kps[6:])
                                    and not param_ts[2][2] and param_ts[4][2] and param_ts[5][2]):
                                b2, b4, b5 = arg_kps[2][1], arg_kps[4][1], arg_kps[5][1]
                                if b2 in bases_snap and b4 in bases_snap and b5 in bases_snap:
                                    se2, _, sc2 = bases_snap[b2]
                                    se4, _, sc4 = bases_snap[b4]
                                    se5, _, sc5 = bases_snap[b5]
                                    if not sc2:
                                        p4 = se4 if sc4 else f'{se4}.cast_const()'
                                        p5 = se5 if sc5 else f'{se5}.cast_const()'
                                        return f'_c_drz2b({se2}, {p4}, {p5}, {cname})'
                            if (len(arg_kps) == 3 and arg_kps[0][0] == 'poff' and not arg_kps[0][2]
                                    and arg_kps[1][0] == 'val' and arg_kps[2][0] == 'val'
                                    and not param_ts[0][2]):
                                b0 = arg_kps[0][1]
                                if b0 in bases_snap:
                                    se0, _, sc0 = bases_snap[b0]
                                    if not sc0:
                                        return f'_c1a2({se0}, {cname})'
                            if (len(arg_kps) == 3 and arg_kps[0][0] == 'poff' and arg_kps[1][0] == 'poff'
                                    and arg_kps[2][0] == 'poff' and not arg_kps[0][2] and not arg_kps[1][2] and not arg_kps[2][2]
                                    and param_ts[0][2] and param_ts[1][2] and not param_ts[2][2]):
                                b0, b1, b2 = arg_kps[0][1], arg_kps[1][1], arg_kps[2][1]
                                if b0 in bases_snap and b1 in bases_snap and b2 in bases_snap:
                                    se0, _, sc0 = bases_snap[b0]
                                    se1, _, sc1 = bases_snap[b1]
                                    se2, _, sc2 = bases_snap[b2]
                                    if not sc2:
                                        p0 = se0 if sc0 else f'{se0}.cast_const()'
                                        p1 = se1 if sc1 else f'{se1}.cast_const()'
                                        return f'_c3({p0}, {p1}, {se2}, {cname})'
                            if (len(arg_kps) == 4 and arg_kps[0][0] == 'poff' and not arg_kps[0][2]
                                    and arg_kps[1][0] == 'val' and arg_kps[2][0] == 'poff0'
                                    and arg_kps[3][0] == 'val'
                                    and param_ts[0][2] and not param_ts[2][2]):
                                b0, b2 = arg_kps[0][1], arg_kps[2][1]
                                if b0 in bases_snap and b2 in bases_snap:
                                    se0, _, sc0 = bases_snap[b0]
                                    se2, _, sc2 = bases_snap[b2]
                                    if not sc2:
                                        p0 = se0 if sc0 else f'{se0}.cast_const()'
                                        return f'_c1p2({p0}, {se2}, {cname})'
                            if (len(arg_kps) == 5 and arg_kps[0][0] == 'poff' and not arg_kps[0][2]
                                    and arg_kps[1][0] == 'poff' and not arg_kps[1][2]
                                    and arg_kps[2][0] == 'val' and arg_kps[3][0] == 'val' and arg_kps[4][0] == 'val'
                                    and not param_ts[0][2] and not param_ts[1][2]):
                                b0, b1 = arg_kps[0][1], arg_kps[1][1]
                                if b0 in bases_snap and b1 in bases_snap:
                                    se0, _, sc0 = bases_snap[b0]
                                    se1, _, sc1 = bases_snap[b1]
                                    if not sc0 and not sc1:
                                        return f'_c2a3({se0}, {se1}, {cname})'
                            if (len(arg_kps) in (5, 6) and arg_kps[0][0] == 'poff0' and arg_kps[1][0] == 'poff0'
                                    and all(kp[0] == 'val' for kp in arg_kps[2:])
                                    and param_ts[0][2] and not param_ts[1][2]):
                                b0, b1 = arg_kps[0][1], arg_kps[1][1]
                                if b0 in bases_snap and b1 in bases_snap:
                                    se0, _, sc0 = bases_snap[b0]
                                    se1, _, sc1 = bases_snap[b1]
                                    if not sc1:
                                        p0 = se0 if sc0 else f'{se0}.cast_const()'
                                        return f'_c0p2_a{len(arg_kps) - 2}({p0}, {se1}, {cname})'
                            if (len(arg_kps) == 2 and arg_kps[0][0] == 'arr_off' and arg_kps[0][3] == 'as_mut_ptr'
                                    and arg_kps[1][0] == 'arr_off' and arg_kps[1][3] == 'as_mut_ptr'
                                    and not param_ts[0][2] and not param_ts[1][2]):
                                return f'_c_ss({cname})'
                            if (len(arg_kps) == 6 and arg_kps[0][0] == 'val'
                                    and arg_kps[1][0] == 'arr_off' and arg_kps[1][3] == 'as_mut_ptr'
                                    and arg_kps[2][0] == 'val'
                                    and arg_kps[3][0] == 'poff' and not arg_kps[3][2]
                                    and arg_kps[4][0] == 'val' and arg_kps[5][0] == 'val'
                                    and not param_ts[1][2] and param_ts[3][2]):
                                b3 = arg_kps[3][1]
                                if b3 in bases_snap:
                                    se3, _, sc3 = bases_snap[b3]
                                    p3 = se3 if sc3 else f'{se3}.cast_const()'
                                    return f'_c_drz1({p3}, {cname})'
                            if (len(arg_kps) == 6 and arg_kps[0][0] == 'arr_off' and arg_kps[0][3] == 'as_ptr'
                                    and arg_kps[1][0] == 'val'
                                    and arg_kps[2][0] == 'poff' and not arg_kps[2][2]
                                    and arg_kps[3][0] == 'val' and arg_kps[4][0] == 'val' and arg_kps[5][0] == 'val'
                                    and param_ts[0][2] and not param_ts[2][2]):
                                b2 = arg_kps[2][1]
                                if b2 in bases_snap:
                                    se2, _, sc2 = bases_snap[b2]
                                    if not sc2:
                                        return f'_c_tr({se2}, {cname})'
                            if (len(arg_kps) == 9 and arg_kps[0][0] == 'val'
                                    and arg_kps[1][0] == 'poff0' and arg_kps[2][0] == 'val'
                                    and arg_kps[3][0] == 'poff0' and arg_kps[4][0] == 'poff0'
                                    and all(kp[0] == 'val' for kp in arg_kps[5:])
                                    and not param_ts[1][2] and param_ts[3][2] and param_ts[4][2]):
                                b1, b3, b4 = arg_kps[1][1], arg_kps[3][1], arg_kps[4][1]
                                if b1 in bases_snap and b3 in bases_snap and b4 in bases_snap:
                                    se1, _, sc1 = bases_snap[b1]
                                    se3, _, sc3 = bases_snap[b3]
                                    se4, _, sc4 = bases_snap[b4]
                                    if not sc1:
                                        p3 = se3 if sc3 else f'{se3}.cast_const()'
                                        p4 = se4 if sc4 else f'{se4}.cast_const()'
                                        return f'_c_drz2a({se1}, {p3}, {p4}, {cname})'
                            if (len(arg_kps) == 10 and arg_kps[0][0] == 'val' and arg_kps[1][0] == 'val'
                                    and arg_kps[2][0] == 'poff0' and arg_kps[3][0] == 'val'
                                    and arg_kps[4][0] == 'poff0' and arg_kps[5][0] == 'poff0'
                                    and all(kp[0] == 'val' for kp in arg_kps[6:])
                                    and not param_ts[2][2] and param_ts[4][2] and param_ts[5][2]):
                                b2, b4, b5 = arg_kps[2][1], arg_kps[4][1], arg_kps[5][1]
                                if b2 in bases_snap and b4 in bases_snap and b5 in bases_snap:
                                    se2, _, sc2 = bases_snap[b2]
                                    se4, _, sc4 = bases_snap[b4]
                                    se5, _, sc5 = bases_snap[b5]
                                    if not sc2:
                                        p4 = se4 if sc4 else f'{se4}.cast_const()'
                                        p5 = se5 if sc5 else f'{se5}.cast_const()'
                                        return f'_c_drz2b({se2}, {p4}, {p5}, {cname})'
                            if (len(arg_kps) == 3 and arg_kps[0][0] == 'poff' and not arg_kps[0][2]
                                    and arg_kps[1][0] == 'arr_off' and arg_kps[1][3] == 'as_mut_ptr'
                                    and arg_kps[2][0] == 'val'
                                    and not param_ts[0][2] and not param_ts[1][2]):
                                b0 = arg_kps[0][1]
                                if b0 in bases_snap:
                                    se0, _, sc0 = bases_snap[b0]
                                    if not sc0:
                                        return f'_c1s1a({se0}, {cname})'
                            if (len(arg_kps) == 2 and arg_kps[0][0] == 'arr_off' and arg_kps[0][3] == 'as_ptr'
                                    and arg_kps[1][0] == 'poff' and not arg_kps[1][2]
                                    and param_ts[0][2] and not param_ts[1][2]):
                                b1 = arg_kps[1][1]
                                if b1 in bases_snap:
                                    se1, _, sc1 = bases_snap[b1]
                                    if not sc1:
                                        return f'_cs1p({se1}, {cname})'
                            if (len(arg_kps) == 1 and arg_kps[0][0] == 'poff' and not arg_kps[0][2]
                                    and param_ts[0][2]):
                                b0 = arg_kps[0][1]
                                if b0 in bases_snap:
                                    se0, _, sc0 = bases_snap[b0]
                                    p0 = se0 if sc0 else f'{se0}.cast_const()'
                                    return f'_c1_r({p0}, {cname})'
                            if (len(arg_kps) == 2 and arg_kps[0][0] == 'val'
                                    and arg_kps[1][0] == 'poff' and not arg_kps[1][2]
                                    and not param_ts[1][2]):
                                b1 = arg_kps[1][1]
                                if b1 in bases_snap:
                                    se1, _, sc1 = bases_snap[b1]
                                    if not sc1:
                                        return f'_c1v({se1}, {cname})'
                            if (len(arg_kps) == 4 and arg_kps[0][0] == 'poff' and arg_kps[0][2]
                                    and all(kp[0] == 'val' for kp in arg_kps[1:])
                                    and param_ts[0][2]):
                                b0 = arg_kps[0][1]
                                if b0 in bases_snap:
                                    se0, _, sc0 = bases_snap[b0]
                                    p0 = se0 if sc0 else f'{se0}.cast_const()'
                                    return f'_c1b_a3({p0}, {cname})'
                        if fnptr_ty is not None and ret_t[0] == 'void':
                            if (len(arg_kps) in (2, 3) and arg_kps[0][0] == 'poff' and arg_kps[1][0] == 'poff'
                                    and arg_kps[0][1] == arg_kps[1][1] and not arg_kps[0][2] and not arg_kps[1][2]
                                    and param_ts[0][2] and not param_ts[1][2]):
                                bid = arg_kps[0][1]
                                if bid in bases_snap:
                                    se, oelem, sc = bases_snap[bid]
                                    if not sc and param_ts[0][1] == oelem and param_ts[1][1] == oelem:
                                        if len(arg_kps) == 2:
                                            return f'_fn_tx2({se})'
                                        if arg_kps[2][0] == 'val':
                                            return f'_fn_tx3({se})'
                            if (len(arg_kps) == 6 and arg_kps[0][0] == 'poff' and not arg_kps[0][2]
                                    and arg_kps[1] == ('val', 'i32')
                                    and arg_kps[2][0] == 'poff' and not arg_kps[2][2]
                                    and arg_kps[3] == ('val', 'i32')
                                    and arg_kps[4][0] == 'ref_local' and arg_kps[4][1] == '&mut u32' and arg_kps[4][3]
                                    and arg_kps[5][0] == 'ref_local' and arg_kps[5][1] == '&mut i32' and arg_kps[5][3]):
                                b0, b2 = arg_kps[0][1], arg_kps[2][1]
                                if b0 in bases_snap and b2 in bases_snap:
                                    se0, _, sc0 = bases_snap[b0]
                                    se2, _, sc2 = bases_snap[b2]
                                    p0 = se0 if sc0 else f'{se0}.cast_const()'
                                    p2 = se2 if sc2 else f'{se2}.cast_const()'
                                    return f'_fn_var({p0}, {p2})'
                    return clos

                for op_nm, fn_ty, clos, desc in ops:
                    op_pat = f'mut {op_nm}' if fn_ty.startswith('impl FnMut(') else op_nm
                    raw_items.append((op_pat, fn_ty, _compact_op_clos(clos, desc), True))

                # For non-twin bodies whose call wraps onto multiple lines, flatten value params and
                # greedily pack short non-closure args into <= 56-char flat tuples (rustfmt's
                # fn_call_width = 60 keeps <= 56-char flat tuples on a SINGLE line!).
                bparams = []
                sargs = []
                generics = []
                raw_call_s = f'{body_name}({", ".join(x[2] for x in raw_items)})'
                if twin_info is None and len(raw_call_s) > 95:
                    flat_items = []
                    for p, t in val_params:
                        rn = rename(p)
                        m_kw = 'mut ' if (t[0] not in ('ref', 'slice') and assigned_param(fd.body, p)) else ''
                        sarg_v = f'&*{rn}' if (p in ro_struct_params or (p in offset0_ref_params and offset0_ref_params[p][2])) else (f'&mut *{rn}' if p in offset0_ref_params else rn)
                        flat_items.append((f'{m_kw}{rn}', rust_type(t), sarg_v, False))
                    for bid, nm in null_checks.items():
                        flat_items.append((nm, 'bool', f'{bid}.is_null()', False))
                    for op_nm, fn_ty, clos, desc in ops:
                        flat_items.append((op_nm, fn_ty, _compact_op_clos(clos, desc), True))
                    def _is_packable(it):
                        _, bty, sa, is_c = it
                        if sa.startswith('|') or sa.startswith('move |') or len(sa) > 54:
                            return False
                        if is_c and not bty.startswith('impl '):
                            return False
                        return True
                    packable = [it for it in flat_items if _is_packable(it)]
                    unpackable = [it for it in flat_items if not _is_packable(it)]
                    # Best-fit bin packing into <= 56-char flat tuples (1 single formatted line each!).
                    bins = []  # list of (cur_len, [items])
                    for it in sorted(packable, key=lambda x: -len(x[2])):
                        w = len(it[2])
                        placed = False
                        for bi in range(len(bins)):
                            clen, bitems = bins[bi]
                            if clen + 2 + w <= 56:
                                bins[bi] = (clen + 2 + w, bitems + [it])
                                placed = True
                                break
                        if not placed:
                            bins.append((2 + w, [it]))
                    fi = 0
                    for _, bitems in bins:
                        if len(bitems) >= 2:
                            gpats, gtys, gargs = [], [], []
                            for bp, bt, sa, is_c in bitems:
                                gpats.append(bp)
                                if is_c:
                                    gnm = f'_F{fi}'
                                    fi += 1
                                    generics.append(f'{gnm}: {bt[5:]}')
                                    gtys.append(gnm)
                                else:
                                    gtys.append(bt)
                                gargs.append(sa)
                            bparams.append(f'({", ".join(gpats)}): ({", ".join(gtys)})')
                            sargs.append(f'({", ".join(gargs)})')
                        else:
                            bp, bt, sa, _ = bitems[0]
                            bparams.append(f'{bp}: {bt}')
                            sargs.append(sa)
                    for bp, bt, sa, _ in unpackable:
                        bparams.append(f'{bp}: {bt}')
                        sargs.append(sa)
                else:
                    for bp, bt, sa, _ in raw_items:
                        bparams.append(f'{bp}: {bt}')
                        sargs.append(sa)

                def _est_clos_lines(c):
                    if len(c) <= 84:
                        return 1
                    inner = c.split('{', 1)[1] if '{' in c else c
                    if '(' in inner and len(inner) > 72 and inner.count(',') >= 2:
                        return (4 if inner.count(',') >= 6 else 2) + inner.count(',')
                    return 2

                call_s = f'{body_name}({", ".join(sargs)})'
                if len(call_s) <= 95:
                    est_call = 1
                else:
                    est_call = 2 + sum(_est_clos_lines(c) for c in sargs)
                est_shim = len(shim_setup) + est_call

                use_shim = (orig_unsafe_lines - est_shim >= 2)
                if not use_shim and twin_info is None:
                    return None

                body_ret = ('void',) if ret_ptr_param is not None else ret
                r = '' if body_ret[0] == 'void' else f' -> {rust_type(body_ret)}'
                bvis = 'pub(crate) ' if pub_body else ''
                gen_s = f'<{", ".join(generics)}>' if generics else ''
                body_fn = [
                    '#[inline]',
                    f'#[target_feature(enable = "{self.feature}")]',
                    f'{bvis}fn {body_name}{gen_s}({", ".join(bparams)}){r} {{',
                ] + body_lines + ['}', '']
                shim_lines = None
                if use_shim:
                    # Greedily pack consecutive simple `let ... = ...;` setup bindings into <= 86-char tuples.
                    packed_setup = []
                    def _flush_group(grp, prefix):
                        i = 0
                        while i < len(grp):
                            j = i + 1
                            while j < len(grp):
                                lhs = ', '.join(x[0] for x in grp[i:j + 1])
                                rhs = ', '.join(x[1] for x in grp[i:j + 1])
                                if len(f'let ({lhs}) = ({rhs});') <= 74:
                                    j += 1
                                else:
                                    break
                            if j - i >= 2:
                                lhs = ', '.join(x[0] for x in grp[i:j])
                                rhs = ', '.join(x[1] for x in grp[i:j])
                                packed_setup.append(f'let ({lhs}) = ({rhs});')
                            else:
                                packed_setup.append(f'let {grp[i][0]} = {grp[i][1]};')
                            i = j
                    # Drop any `_sK` selector helpers that ended up unused after `_w_sel`/`_wru_sel`/`_rdu_sel3` compaction.
                    all_sargs_txt = ' '.join(sargs)
                    used_setup = []
                    for sl in shim_setup:
                        m_sel = re.match(r'^let (_s\d+) = ', sl)
                        if m_sel and not re.search(rf'\b{m_sel.group(1)}\b', all_sargs_txt):
                            continue
                        used_setup.append(sl)
                    cur_grp = []
                    cur_kind = None
                    for sl in used_setup:
                        m_bd = re.match(r'^let (_b_\d+): \*mut u(?:8|16) = (.+);$', sl)
                        m_mut = re.match(r'^let (mut [A-Za-z0-9_]+) = (\[.+; \d+\]);$', sl)
                        m_ptr = re.match(r'^let (_p_[A-Za-z0-9_]+) = ([A-Za-z0-9_]+\.as_mut_ptr\(\));$', sl)
                        if m_bd:
                            k, pair = 'bd', (m_bd.group(1), m_bd.group(2))
                        elif m_mut:
                            k, pair = 'mut', (m_mut.group(1), m_mut.group(2))
                        elif m_ptr:
                            k, pair = 'ptr', (m_ptr.group(1), m_ptr.group(2))
                        else:
                            k, pair = None, None
                        if k is not None and k == cur_kind:
                            cur_grp.append(pair)
                        else:
                            if cur_grp:
                                _flush_group(cur_grp, cur_kind)
                                cur_grp = []
                            cur_kind = k
                            if k is not None:
                                cur_grp.append(pair)
                            else:
                                packed_setup.append(sl)
                    if cur_grp:
                        _flush_group(cur_grp, cur_kind)
                    shim_lines = ['    ' + sl for sl in packed_setup]
                    if memalign_free_rn is not None:
                        if ret[0] == 'void':
                            shim_lines.append(f'    {call_s};')
                            shim_lines.append(f'    aom_free({memalign_free_rn} as *mut core::ffi::c_void);')
                        else:
                            shim_lines.append(f'    let _ret = {call_s};')
                            shim_lines.append(f'    aom_free({memalign_free_rn} as *mut core::ffi::c_void);')
                            shim_lines.append('    return _ret;')
                    elif ret_ptr_param is not None:
                        shim_lines.append(f'    {call_s};')
                        shim_lines.append(f'    return {rename(ret_ptr_param)} as {rust_type(ret)};')
                    elif ret[0] == 'void':
                        shim_lines.append(f'    {call_s};')
                    else:
                        shim_lines.append(f'    return {call_s};')
                return (body_fn, shim_lines, new_emitted, twin_info)

            if escaped_now - wanted_hoist:
                wanted_hoist |= escaped_now
                new_spec = self._find_hoistable_arrays(fd, wanted_hoist)
                if len(new_spec) > len(hoisted_spec):
                    hoisted_spec = new_spec
                    continue
            return None
        return None

    # ---------------------------------------------------------------- top level
    def function(self, fd):
        decl = fd.decl
        name = decl.name
        sig = self.funcs[name]
        _, ret, params, _ = sig
        storage = decl.storage
        self.flush_comments(decl.coord.line)
        is_export = name in self.exports
        is_extern_c = name in self.cfg.get('extern_c', []) or bool(re.match(self.cfg.get('extern_c_regex', '$^'), name))
        is_pub = is_export or is_extern_c or not ('static' in storage and name not in self.public and not self.cfg.get('public_all'))
        vis = 'pub ' if is_pub else ''
        args = ', '.join(f'{"mut " if assigned_param(fd.body, p) else ""}{rename(p)}: {rust_type(t)}'
                         for p, t in params)
        r = '' if ret[0] == 'void' else f' -> {rust_type(ret)}'

        # Try emitting a safe `_core` twin for vector-pointer functions (non-extern).
        if not is_export and not is_extern_c:
            core_specs = self.analyze_vec_core(fd, params)
            if core_specs is not None:
                # Trial-emit the core body with promoted safe parameter types.
                saved_out = self.out
                saved_emitted = set(self.emitted_comments)
                saved_indent = self.indent
                saved_const_vars = set(self.const_vars)
                saved_aligned_locals = set(self.aligned_locals)
                self.out = []
                self.indent = 1
                self.used_unsafe = False
                self.fn_ret = ret
                self.fn_body = fd.body
                self.by_val_deref_params = {sp['name'] for sp in core_specs if sp['mode'] == 'single_ro'}
                self.scopes = [{sp['name']: sp['type'] for sp in core_specs}]
                try:
                    self.block(fd.body.block_items)
                    core_safe = not self.used_unsafe
                    core_lines = self.out
                    core_emitted = self.emitted_comments
                except Exception:
                    core_safe = False
                    core_lines = []
                    core_emitted = saved_emitted
                self.by_val_deref_params = set()
                self.out = saved_out
                self.indent = saved_indent
                self.const_vars = saved_const_vars
                self.aligned_locals = saved_aligned_locals

                if core_safe and len([l for l in core_lines if l.strip() and not l.strip().startswith('//')]) >= 1:
                    self.emitted_comments = core_emitted
                    core_name = f'{name}_core'
                    core_args = ', '.join(
                        f'{"mut " if (sp["mode"] == "plain" and assigned_param(fd.body, sp["name"])) else ""}{rename(sp["name"])}: {rust_type(sp["type"])}'
                        for sp in core_specs
                    )
                    pub_core = is_pub and self.cfg.get('output', '') in (
                        'lpf_common_sse2_h.rs', 'intrapred_x86_h.rs', 'quantize_x86_h.rs',
                        'convolve_avx2_h.rs',
                    )
                    core_vis = 'pub(crate) ' if pub_core else ''
                    self.line('#[inline]')
                    self.line(f'#[target_feature(enable = "{self.feature}")]')
                    self.line(f'{core_vis}fn {core_name}({core_args}){r} {{')
                    self.out.extend(core_lines)
                    self.flush_comments(fd.body.end_coord.line if getattr(fd.body, 'end_coord', None) else decl.coord.line)
                    self.line('}')
                    self.line('')
                    self.safe_callees.add(core_name)
                    self.core_twins[name] = (core_name, core_specs, ret)
                    if pub_core:
                        SAFE_FUNCS.add(core_name)
                        PUBLIC_CORE_TWINS[name] = (core_name, core_specs, ret)

                    # Emit the thin aliasing-safe `unsafe fn` wrapper.
                    wrap_start = len(self.out)
                    if 'static' in storage or 'inline' in (decl.funcspec or []):
                        self.line('#[inline]')
                    self.line(f'#[target_feature(enable = "{self.feature}")]')
                    self.line(f'{vis}unsafe fn {name}({args}){r} {{')
                    self.indent += 1
                    buf_descs = []
                    for sp in core_specs:
                        rn = rename(sp['name'])
                        if sp['mode'] in ('arr_ro', 'arr_rw'):
                            buf_descs.append(f'`{rn}` (>= {sp["len"]} `{rust_type(sp["elem"])}`)')
                        elif sp['mode'] in ('slice_ro', 'slice_rw'):
                            buf_descs.append(f'`{rn}` (>= `{rename(sp["bound_param"])}` `{rust_type(sp["elem"])}`)')
                        elif sp['mode'] in ('single_ro', 'single_rw'):
                            buf_descs.append(f'`{rn}` (valid `{rust_type(sp["elem"])}`)')
                    self.line(self.safety_comment(name, params, 'pointer arguments point to valid, aligned buffers: ' + ', '.join(buf_descs) + '.'))
                    # Read all inputs first (before creating any `&mut` reference!) for aliasing soundness.
                    call_args = []
                    writebacks = []
                    mut_arr_count = sum(1 for sp in core_specs if sp['mode'] in ('arr_rw', 'slice_rw'))
                    single_ro_sps = [sp for sp in core_specs if sp['mode'] == 'single_ro']
                    single_rw_zero_sps = [sp for sp in core_specs if sp['mode'] == 'single_rw' and not sp['read']]
                    single_rw_read_sps = [sp for sp in core_specs if sp['mode'] == 'single_rw' and sp['read']]
                    def _emit_tuple_chunks(items, fmt_lhs, fmt_rhs, kw='let '):
                        i = 0
                        while i < len(items):
                            j = i + 1
                            while j < len(items):
                                lhs = ', '.join(fmt_lhs(x) for x in items[i:j + 1])
                                rhs = ', '.join(fmt_rhs(x) for x in items[i:j + 1])
                                if len(f'{kw}({lhs}) = ({rhs});') <= 88:
                                    j += 1
                                else:
                                    break
                            if j - i >= 2:
                                lhs = ', '.join(fmt_lhs(x) for x in items[i:j])
                                rhs = ', '.join(fmt_rhs(x) for x in items[i:j])
                                self.line(f'{kw}({lhs}) = ({rhs});')
                            else:
                                self.line(f'{kw}{fmt_lhs(items[i])} = {fmt_rhs(items[i])};')
                            i = j
                    if len(single_ro_sps) >= 2:
                        _emit_tuple_chunks(single_ro_sps, lambda s: f'{rename(s["name"])}_v', lambda s: f'*{rename(s["name"])}')
                    if len(single_rw_read_sps) >= 2:
                        _emit_tuple_chunks(single_rw_read_sps, lambda s: f'mut {rename(s["name"])}_v', lambda s: f'*{rename(s["name"])}')
                    if len(single_rw_zero_sps) >= 2 and len({rust_type(sp['elem']) for sp in single_rw_zero_sps}) == 1:
                        z = safe_zero(single_rw_zero_sps[0]['elem'])
                        i = 0
                        while i < len(single_rw_zero_sps):
                            j = i + 1
                            while j < len(single_rw_zero_sps):
                                lhs = ', '.join(f'mut {rename(s["name"])}_v' for s in single_rw_zero_sps[i:j + 1])
                                if len(f'let [{lhs}] = [{z}; {j + 1 - i}];') <= 88:
                                    j += 1
                                else:
                                    break
                            if j - i >= 2:
                                lhs = ', '.join(f'mut {rename(s["name"])}_v' for s in single_rw_zero_sps[i:j])
                                self.line(f'let [{lhs}] = [{z}; {j - i}];')
                            else:
                                self.line(f'let mut {rename(single_rw_zero_sps[i]["name"])}_v = {z};')
                            i = j
                    for sp in core_specs:
                        rn = rename(sp['name'])
                        if sp['mode'] == 'plain':
                            call_args.append(rn)
                        elif sp['mode'] == 'single_ro':
                            if len(single_ro_sps) < 2:
                                self.line(f'let {rn}_v = *{rn};')
                            call_args.append(f'{rn}_v')
                        elif sp['mode'] == 'single_rw':
                            if sp['read']:
                                if len(single_rw_read_sps) < 2:
                                    self.line(f'let mut {rn}_v = *{rn};')
                            else:
                                if not (len(single_rw_zero_sps) >= 2 and len({rust_type(s['elem']) for s in single_rw_zero_sps}) == 1):
                                    self.line(f'let mut {rn}_v = {safe_zero(sp["elem"])};')
                            call_args.append(f'&mut {rn}_v')
                            writebacks.append((rn, f'{rn}_v', 'single'))
                        elif sp['mode'] == 'arr_ro':
                            # Copy into a local array before any `&mut` borrow so input==output is UB-free.
                            if mut_arr_count > 0:
                                self.line(f'let {rn}_v: [{rust_type(sp["elem"])}; {sp["len"]}] = core::ptr::read({rn} as *const [{rust_type(sp["elem"])}; {sp["len"]}]);')
                                call_args.append(f'&{rn}_v')
                            else:
                                self.line(f'let {rn}_v: &[{rust_type(sp["elem"])}; {sp["len"]}] = &*({rn} as *const [{rust_type(sp["elem"])}; {sp["len"]}]);')
                                call_args.append(f'{rn}_v')
                        elif sp['mode'] == 'arr_rw':
                            if mut_arr_count > 1:
                                # Multiple mutable vector buffers: copy locally so potential aliasing stays UB-free.
                                if sp['read']:
                                    self.line(f'let mut {rn}_v: [{rust_type(sp["elem"])}; {sp["len"]}] = core::ptr::read({rn} as *const [{rust_type(sp["elem"])}; {sp["len"]}]);')
                                else:
                                    self.line(f'let mut {rn}_v: [{rust_type(sp["elem"])}; {sp["len"]}] = [{safe_zero(sp["elem"])}; {sp["len"]}];')
                                call_args.append(f'&mut {rn}_v')
                                writebacks.append((rn, f'{rn}_v', ('arr', sp['elem'], sp['len'])))
                            else:
                                call_args.append(f'&mut *({rn} as *mut [{rust_type(sp["elem"])}; {sp["len"]}])')
                        elif sp['mode'] == 'slice_ro':
                            bp = rename(sp['bound_param'])
                            call_args.append(f'core::slice::from_raw_parts({rn}, {bp} as usize)')
                        elif sp['mode'] == 'slice_rw':
                            bp = rename(sp['bound_param'])
                            call_args.append(f'core::slice::from_raw_parts_mut({rn}, {bp} as usize)')
                    call_expr = f'{core_name}({", ".join(call_args)})'
                    def _emit_writebacks(wbs):
                        single_wbs = [(rn, vn) for rn, vn, k in wbs if k == 'single']
                        other_wbs = [(rn, vn, k) for rn, vn, k in wbs if k != 'single']
                        if len(single_wbs) >= 2:
                            _emit_tuple_chunks(single_wbs, lambda x: f'*{x[0]}', lambda x: x[1], kw='')
                        else:
                            for rn, vn in single_wbs:
                                self.line(f'*{rn} = {vn};')
                        for rn, vn, (_, elem, sz) in other_wbs:
                            self.line(f'core::ptr::write({rn} as *mut [{rust_type(elem)}; {sz}], {vn});')
                    if ret[0] == 'void':
                        self.line(f'{call_expr};')
                        _emit_writebacks(writebacks)
                    else:
                        if writebacks:
                            self.line(f'let _ret = {call_expr};')
                            _emit_writebacks(writebacks)
                            self.line('return _ret;')
                        else:
                            self.line(f'return {call_expr};')
                    self.indent -= 1
                    self.line('}')
                    self.line('')
                    if not is_pub and name not in self.cfg.get('shared', {}) and name not in self.addr_taken_fns:
                        self.private_wrappers.append((name, wrap_start, len(self.out), False))
                    # Also emit a safe `{name}_body` twin for buffer-array/slice `_core` helpers so
                    # closure-lifted callers passing hoisted raw buffers call it directly with `_rd`/`_wr`!
                    if (name not in self.cfg.get('shared', {})
                            and any(sp['mode'] in ('arr_ro', 'arr_rw', 'slice_ro', 'slice_rw') for sp in core_specs)):
                        _pub_mods = {
                            'av1_txfm_sse2.h': 'crate::simd::av1__common__x86__av1_txfm_sse2',
                            'intrapred_x86.h': 'crate::simd::aom_dsp__x86__intrapred_x86',
                            'av1_fwd_txfm_sse2.h': 'crate::simd::av1__encoder__x86__av1_fwd_txfm_sse2',
                            'av1_fwd_txfm_avx2.h': 'crate::simd::av1__encoder__x86__av1_fwd_txfm2d_avx2',
                        }
                        _src_base = Path(self.cfg.get('source', '')).name
                        pub_mod_path = _pub_mods.get(_src_base) if (is_pub and not name.startswith('fidentity')) else None
                        saved_em_b = set(self.emitted_comments)
                        cb_res = self.try_closure_safe_body(
                            fd, name, ret, params, 100, force_body_twin=True, pub_body=(pub_mod_path is not None)
                        )
                        self.emitted_comments = saved_em_b
                        if cb_res is not None and cb_res[3] is not None:
                            b_start = len(self.out)
                            self.out.extend(cb_res[0])
                            self.body_twins[name] = cb_res[3]
                            if pub_mod_path is not None:
                                pub_bi = dict(cb_res[3])
                                pub_bi['body_name'] = f'{pub_mod_path}::{cb_res[3]["body_name"]}'
                                PUBLIC_BODY_TWINS[name] = pub_bi
                            else:
                                self.optional_core_bodies.append((cb_res[3]['body_name'], b_start, len(self.out)))
                    return
                else:
                    self.emitted_comments = saved_emitted

        # Upgrade C: for private static helpers that mix raw byte/pixel pointers with vector
        # pointers (`*mut __m128i` / `*mut __m256i`), promote the vector pointer parameters to
        # safe references/fixed arrays so pure-SIMD computations inside the helper outline cleanly.
        if (not is_pub and not is_export and not is_extern_c
                and name not in self.cfg.get('shared', {})
                and name not in self.addr_taken_fns
                and not name.startswith('iidentity_row_')
                and self.private_call_sites.get(name)):
            mixed_specs = self.analyze_vec_core(fd, params, allow_mixed=True)
            if mixed_specs is not None:
                # Verify every call site in this file passes safe local var/array/cast args for promoted params,
                # and that the promoted params have disjoint roots at every call site.
                sites = self.private_call_sites[name]
                prom_idxs = [k for k, sp in enumerate(mixed_specs) if sp['mode'] != 'plain']
                all_sites_ok = True
                for s_args in sites:
                    if len(s_args) != len(mixed_specs):
                        all_sites_ok = False
                        break
                    site_roots = []
                    for k in prom_idxs:
                        ua = s_args[k]
                        while isinstance(ua, c_ast.Cast):
                            ua = ua.expr
                        mode = mixed_specs[k]['mode']
                        root_k = None
                        if mode in ('single_ro', 'single_rw'):
                            if isinstance(ua, c_ast.ID):
                                root_k = ua.name
                            elif isinstance(ua, c_ast.UnaryOp) and ua.op == '&':
                                inner_a = ua.expr
                                if isinstance(inner_a, c_ast.ID):
                                    root_k = inner_a.name
                                elif isinstance(inner_a, c_ast.ArrayRef) and isinstance(inner_a.name, c_ast.ID) and isinstance(inner_a.subscript, c_ast.Constant):
                                    root_k = inner_a.name.name
                        elif mode in ('arr_ro', 'arr_rw', 'slice_ro', 'slice_rw'):
                            if isinstance(ua, c_ast.ID):
                                root_k = ua.name
                        if root_k is None or root_k in site_roots:
                            all_sites_ok = False
                            break
                        site_roots.append(root_k)
                    if not all_sites_ok:
                        break
                if all_sites_ok:
                    # Emit promoted `unsafe fn {name}_ref` with safe outlining enabled!
                    self.current_fn_name = name
                    self.current_fn_shared = False
                    self.outline_counter = 0
                    self.pending_helpers = []
                    saved_out = self.out
                    saved_emitted = set(self.emitted_comments)
                    saved_indent = self.indent
                    saved_const_vars = set(self.const_vars)
                    saved_aligned_locals = set(self.aligned_locals)
                    saved_mod_out_ref = dict(self.module_outlined)
                    saved_glob_out_ref = set(GLOBAL_OUTLINED_KEYS)
                    self.out = []
                    self.indent = 1
                    self.used_unsafe = False
                    self.allow_outline = True
                    self.fn_ret = ret
                    self.fn_body = fd.body
                    self.by_val_deref_params = {sp['name'] for sp in mixed_specs if sp['mode'] == 'single_ro'}
                    self.scopes = [{sp['name']: sp['type'] for sp in mixed_specs}]
                    init_mut_m = {sp['name'] for sp in mixed_specs if sp['mode'] == 'plain' and assigned_param(fd.body, sp['name'])}
                    self.mutable_vars = set(init_mut_m)
                    self.const_vars = {sp['name'] for sp in mixed_specs if sp['mode'] == 'plain' and sp['name'] not in init_mut_m}
                    try:
                        self.block(fd.body.block_items)
                        self.flush_comments(fd.body.end_coord.line if getattr(fd.body, 'end_coord', None) else decl.coord.line)
                        ref_body = self.out
                        ref_ok = True
                        ref_emitted = self.emitted_comments
                    except Exception:
                        ref_body = []
                        ref_ok = False
                        ref_emitted = saved_emitted
                    self.by_val_deref_params = set()
                    self.allow_outline = False
                    self.out = saved_out
                    self.indent = saved_indent
                    self.const_vars = saved_const_vars
                    self.aligned_locals = saved_aligned_locals
                    if ref_ok and (self.pending_helpers or any(sp['mode'] in ('single_ro', 'single_rw', 'arr_rw', 'slice_rw') for sp in mixed_specs)):
                        ref_name = f'{name}_ref'
                        ref_u_lines = sum(
                            max(1, (len(l.strip()) + 88) // 89)
                            for l in ref_body
                            if l.strip() and not l.strip().startswith('//')
                        )
                        ref_params = [(sp['name'], sp['type']) for sp in mixed_specs]
                        ref_byval = {sp['name'] for sp in mixed_specs if sp['mode'] == 'single_ro'}
                        saved_emitted_ref_after = set(ref_emitted)
                        self.emitted_comments = saved_emitted
                        clifted_ref = self.try_closure_safe_body(
                            fd, ref_name, ret, ref_params, ref_u_lines, by_val_deref=ref_byval, force_body_twin=True
                        )
                        ref_twin_info = None
                        if clifted_ref is not None:
                            ref_body_fn, ref_shim, new_ref_emitted, ref_twin_info = clifted_ref
                            if ref_shim is not None:
                                self.emitted_comments = new_ref_emitted
                                self.module_outlined = saved_mod_out_ref
                                GLOBAL_OUTLINED_KEYS.clear()
                                GLOBAL_OUTLINED_KEYS.update(saved_glob_out_ref)
                                self.pending_helpers = ref_body_fn
                                ref_body = ref_shim
                            else:
                                self.emitted_comments = saved_emitted_ref_after
                                self.pending_helpers = ref_body_fn + self.pending_helpers
                        else:
                            self.emitted_comments = saved_emitted_ref_after
                        if self.pending_helpers:
                            self.out.extend(self.pending_helpers)
                            self.pending_helpers = []
                        ref_wrap_start = len(self.out)
                        ref_args = ', '.join(
                            f'{"mut " if (sp["mode"] == "plain" and assigned_param(fd.body, sp["name"])) else ""}{rename(sp["name"])}: {rust_type(sp["type"])}'
                            for sp in mixed_specs
                        )
                        self.line('#[inline]')
                        self.line(f'#[target_feature(enable = "{self.feature}")]')
                        self.line(f'unsafe fn {ref_name}({ref_args}){r} {{')
                        self.line('    ' + self.safety_comment(ref_name, [(sp['name'], sp['type']) for sp in mixed_specs]))
                        self.out.extend(ref_body)
                        self.line('}')
                        self.line('')
                        if ref_twin_info is not None:
                            ref_twin_info['wo_refs'] = {sp['name'] for sp in mixed_specs if sp['mode'] == 'single_rw' and not sp['read']}
                            self.body_twins[name] = ref_twin_info
                            self.private_wrappers.append((ref_name, ref_wrap_start, len(self.out), True))
                        self.core_twins[name] = (ref_name, mixed_specs, ret)
                        self.promoted_unsafe_fns.add(ref_name)

                        # Emit fallback wrapper (auto-deleted by Upgrade B when all callers redirect).
                        wrap_start = len(self.out)
                        self.line('#[inline]')
                        self.line(f'#[target_feature(enable = "{self.feature}")]')
                        self.line(f'unsafe fn {name}({args}){r} {{')
                        self.indent += 1
                        self.line(self.safety_comment(name, params))
                        call_args = []
                        writebacks = []
                        mut_arr_count = sum(1 for sp in mixed_specs if sp['mode'] in ('arr_rw', 'slice_rw'))
                        for sp in mixed_specs:
                            rn = rename(sp['name'])
                            if sp['mode'] == 'plain':
                                call_args.append(rn)
                            elif sp['mode'] == 'single_ro':
                                self.line(f'let {rn}_v = *{rn};')
                                call_args.append(f'{rn}_v')
                            elif sp['mode'] == 'single_rw':
                                if sp['read']:
                                    self.line(f'let mut {rn}_v = *{rn};')
                                else:
                                    self.line(f'let mut {rn}_v = {safe_zero(sp["elem"])};')
                                call_args.append(f'&mut {rn}_v')
                                writebacks.append((rn, f'{rn}_v', 'single'))
                            elif sp['mode'] == 'arr_ro':
                                if mut_arr_count > 0:
                                    self.line(f'let {rn}_v: [{rust_type(sp["elem"])}; {sp["len"]}] = core::ptr::read({rn} as *const [{rust_type(sp["elem"])}; {sp["len"]}]);')
                                    call_args.append(f'&{rn}_v')
                                else:
                                    call_args.append(f'&*({rn} as *const [{rust_type(sp["elem"])}; {sp["len"]}])')
                            elif sp['mode'] == 'arr_rw':
                                if mut_arr_count > 1:
                                    if sp['read']:
                                        self.line(f'let mut {rn}_v: [{rust_type(sp["elem"])}; {sp["len"]}] = core::ptr::read({rn} as *const [{rust_type(sp["elem"])}; {sp["len"]}]);')
                                    else:
                                        self.line(f'let mut {rn}_v: [{rust_type(sp["elem"])}; {sp["len"]}] = [{safe_zero(sp["elem"])}; {sp["len"]}];')
                                    call_args.append(f'&mut {rn}_v')
                                    writebacks.append((rn, f'{rn}_v', ('arr', sp['elem'], sp['len'])))
                                else:
                                    call_args.append(f'&mut *({rn} as *mut [{rust_type(sp["elem"])}; {sp["len"]}])')
                            elif sp['mode'] == 'slice_ro':
                                call_args.append(f'core::slice::from_raw_parts({rn}, {rename(sp["bound_param"])} as usize)')
                            elif sp['mode'] == 'slice_rw':
                                call_args.append(f'core::slice::from_raw_parts_mut({rn}, {rename(sp["bound_param"])} as usize)')
                        call_expr = f'{ref_name}({", ".join(call_args)})'
                        if ret[0] == 'void':
                            self.line(f'{call_expr};')
                            for rn, vname, kind in writebacks:
                                if kind == 'single':
                                    self.line(f'*{rn} = {vname};')
                                else:
                                    _, elem, sz = kind
                                    self.line(f'core::ptr::write({rn} as *mut [{rust_type(elem)}; {sz}], {vname});')
                        else:
                            if writebacks:
                                self.line(f'let _ret = {call_expr};')
                                for rn, vname, kind in writebacks:
                                    if kind == 'single':
                                        self.line(f'*{rn} = {vname};')
                                    else:
                                        _, elem, sz = kind
                                        self.line(f'core::ptr::write({rn} as *mut [{rust_type(elem)}; {sz}], {vname});')
                                self.line('return _ret;')
                            else:
                                self.line(f'return {call_expr};')
                        self.indent -= 1
                        self.line('}')
                        self.line('')
                        self.private_wrappers.append((name, wrap_start, len(self.out), True))
                        return
                    else:
                        self.emitted_comments = saved_emitted
                        self.pending_helpers = []

        # Normal emission: buffer body first so we know if the function is completely safe!
        self.current_fn_name = name
        self.current_fn_shared = name in self.cfg.get('shared', {})
        self.outline_counter = 0
        self.pending_helpers = []
        has_ptr_param = any(t[0] == 'ptr' for _, t in params)
        init_mut = {p for p, _ in params if assigned_param(fd.body, p)}

        # First pass (no outlining) for non-extern, no-ptr-param functions to detect pure-safe fns.
        can_be_safe = False
        body_lines = []
        if not is_export and not is_extern_c and not has_ptr_param:
            saved_out = self.out
            saved_emitted = set(self.emitted_comments)
            self.out = []
            self.indent = 1
            self.used_unsafe = False
            self.allow_outline = False
            self.fn_ret = ret
            self.closure_ret_ptr_param = None
            self.fn_body = fd.body
            self.scopes = [{p: t for p, t in params}]
            self.mutable_vars = set(init_mut)
            self.const_vars = {p for p, _ in params if p not in init_mut}
            self.block(fd.body.block_items)
            self.flush_comments(fd.body.end_coord.line if getattr(fd.body, 'end_coord', None) else decl.coord.line)
            body_lines = self.out
            can_be_safe = not self.used_unsafe
            self.out = saved_out
            self.indent = 0
            if not can_be_safe:
                self.emitted_comments = saved_emitted

        if not can_be_safe:
            saved_out = self.out
            saved_emitted_normal = set(self.emitted_comments)
            saved_mod_outlined = dict(self.module_outlined)
            saved_global_outlined = set(GLOBAL_OUTLINED_KEYS)
            self.out = []
            self.indent = 1
            self.used_unsafe = False
            self.allow_outline = True
            self.fn_ret = ret
            self.closure_ret_ptr_param = None
            self.fn_body = fd.body
            self.scopes = [{p: t for p, t in params}]
            self.mutable_vars = set(init_mut)
            self.const_vars = {p for p, _ in params if p not in init_mut}
            self.block(fd.body.block_items)
            self.flush_comments(fd.body.end_coord.line if getattr(fd.body, 'end_coord', None) else decl.coord.line)
            body_lines = self.out
            self.allow_outline = False
            self.out = saved_out
            self.indent = 0

            # Phase L9.5-x86-c2r-v2: try lifting the entire unsafe body into a 100% safe
            # closure-backed `{name}_body` fn + thin `unsafe` shim (0 new unsafe regions!).
            def _est_fmt_lines(lines):
                tot = 0
                for l in lines:
                    s = l.strip()
                    if not s or s.startswith('//'):
                        continue
                    if len(s) <= 84:
                        tot += 1
                    elif '(' in s and s.count(',') >= 2:
                        tot += 2 + s.count(',')
                    else:
                        tot += max(1, (len(s) + 75) // 76)
                return tot
            orig_u_lines = _est_fmt_lines(body_lines)
            saved_emitted_after = set(self.emitted_comments)
            self.emitted_comments = saved_emitted_normal
            is_priv_helper = (not is_pub and not is_export and not is_extern_c
                              and name not in self.cfg.get('shared', {})
                              and name not in self.addr_taken_fns)
            _pub_mods_n = {
                'av1_txfm_sse2.h': 'crate::simd::av1__common__x86__av1_txfm_sse2',
                'intrapred_x86.h': 'crate::simd::aom_dsp__x86__intrapred_x86',
                'intrapred_utils.h': 'crate::simd::aom_dsp__x86__intrapred_utils',
                'quantize_x86.h': 'crate::simd::aom_dsp__x86__quantize_x86',
                'ml_sse3.c': 'crate::simd::av1__encoder__x86__ml_sse3',
                'av1_fwd_txfm_sse2.h': 'crate::simd::av1__encoder__x86__av1_fwd_txfm_sse2',
                'av1_fwd_txfm_avx2.h': 'crate::simd::av1__encoder__x86__av1_fwd_txfm2d_avx2',
            }
            _src_base_n = Path(self.cfg.get('source', '')).name
            pub_mod_n = _pub_mods_n.get(_src_base_n) if (is_pub and not is_export and not is_extern_c and not name.startswith('fidentity')) else None
            allow_twin = (not is_export and not is_extern_c and name not in self.cfg.get('shared', {}))
            clifted = self.try_closure_safe_body(
                fd, name, ret, params, orig_u_lines,
                force_body_twin=allow_twin, pub_body=(pub_mod_n is not None),
            )
            norm_twin_info = None
            if clifted is not None:
                body_fn_lines, shim_lines, new_emitted, norm_twin_info = clifted
                if not is_priv_helper and shim_lines is None:
                    # Public helper too tiny for a shim: only keep body twin if cross-module header.
                    if pub_mod_n is None:
                        norm_twin_info = None
                        body_fn_lines = None
                if shim_lines is not None:
                    self.emitted_comments = new_emitted
                    self.module_outlined = saved_mod_outlined
                    GLOBAL_OUTLINED_KEYS.clear()
                    GLOBAL_OUTLINED_KEYS.update(saved_global_outlined)
                    self.pending_helpers = body_fn_lines
                    body_lines = shim_lines
                elif body_fn_lines is not None:
                    self.emitted_comments = saved_emitted_after
                    self.pending_helpers = body_fn_lines + self.pending_helpers
                else:
                    self.emitted_comments = saved_emitted_after
                if pub_mod_n is not None and norm_twin_info is not None:
                    pub_info = dict(norm_twin_info)
                    pub_info['body_name'] = f'{pub_mod_n}::{norm_twin_info["body_name"]}'
                    PUBLIC_BODY_TWINS[name] = pub_info
                if norm_twin_info is not None:
                    self.body_twins[name] = norm_twin_info
            else:
                self.emitted_comments = saved_emitted_after

        if self.pending_helpers:
            self.out.extend(self.pending_helpers)
            self.pending_helpers = []

        fn_emit_start = len(self.out)
        if is_export:
            self.line(f'#[target_feature(enable = "{self.feature}")]')
            self.line(f'pub unsafe extern "C-unwind" fn {name}({args}){r} {{')
            self.line('    ' + self.safety_comment(name, params))
        elif is_extern_c:
            if 'static' in storage or 'inline' in (decl.funcspec or []):
                self.line('#[inline]')
            self.line(f'#[target_feature(enable = "{self.feature}")]')
            self.line(f'pub unsafe extern "C-unwind" fn {name}({args}){r} {{')
            self.line('    ' + self.safety_comment(name, params))
        else:
            if 'static' in storage or 'inline' in (decl.funcspec or []):
                self.line('#[inline]')
            self.line(f'#[target_feature(enable = "{self.feature}")]')
            if can_be_safe:
                self.line(f'{vis}fn {name}({args}){r} {{')
                self.safe_callees.add(name)
                if is_pub:
                    SAFE_FUNCS.add(name)
            else:
                self.line(f'{vis}unsafe fn {name}({args}){r} {{')
                self.line('    ' + self.safety_comment(name, params))
        self.out.extend(body_lines)
        self.line('}')
        self.line('')
        if not can_be_safe and is_priv_helper and norm_twin_info is not None:
            self.private_wrappers.append((name, fn_emit_start, len(self.out), False))

    def global_decl(self, d):
        self.flush_comments(d.coord.line)
        t = self.ctype(d.type)
        if t[0] == 'fn':
            return
        if t[0] == 'arr' and t[2] is None and isinstance(d.init, c_ast.InitList):
            t = ('arr', t[1], str(len(d.init.exprs)))
        name = d.name
        self.globals[name] = t
        if d.init is None:
            raise Unsupported(f'global without initializer {name}')
        init = self.initializer(d.init, t)
        if name in self.aligned:
            self.aligned_globals.add(name)
            a = self.aligned[name]
            vis = 'pub ' if self.cfg.get('public_all') else ''
            self.line(f'{vis}static {name}: Aligned{a}<{rust_type(t)}> = Aligned{a}({init});')
            self.line('')
            return
        vis = 'pub ' if self.cfg.get('public_all') or name in self.public else ''
        self.line(f'{vis}static {name}: {rust_type(t)} = {init};')
        self.line('')


MACRO_RET = {'_mm_extract_epi16': ('int', 'i32'), '_mm_extract_epi32': ('int', 'i32'),
             '_mm_extract_epi8': ('int', 'i32'), '_mm_extract_epi64': ('int', 'i64'),
             '_mm256_extract_epi32': ('int', 'i32'), '_mm256_extract_epi16': ('int', 'i32'),
             '_mm256_extract_epi8': ('int', 'i32'), '_mm256_extracti128_si256': ('vec', '__m128i'),
             '_mm256_extractf128_si256': ('vec', '__m128i'), '_mm_shuffle_ps': ('vec', '__m128'),
             '_mm256_extractf128_ps': ('vec', '__m128'), '_mm256_permute2f128_ps': ('vec', '__m256')}
RUST_PTR = {'_mm_storeu_si32': ('ptr', ('int', 'u8'), False), '_mm_loadu_si32': ('ptr', ('int', 'u8'), True),
            '_mm_storeu_si16': ('ptr', ('int', 'u8'), False), '_mm_loadu_si16': ('ptr', ('int', 'u8'), True),
            '_mm_storeu_si64': ('ptr', ('int', 'u8'), False), '_mm_loadu_si64': ('ptr', ('int', 'u8'), True)}
RUST_REF = {'_mm256_broadcast_pd', '_mm256_broadcast_ps', '_mm256_broadcast_ss', '_mm_broadcast_ss',
            '_mm256_broadcast_sd'}
RENAMES = {'in': 'in_', 'type': 'type_', 'match': 'match_', 'loop': 'loop_', 'mod': 'mod_', 'ref': 'ref_',
           'fn': 'fn_', 'impl': 'impl_', 'move': 'move_', 'use': 'use_', 'where': 'where_', 'box': 'box_',
           'final': 'final_', 'override': 'override_'}


def rename(name):
    return RENAMES.get(name, name)


def zero_value(t):
    if t[0] in ('int', 'lit'):
        return '0'
    if t[0] == 'float':
        return '0.0'
    if t[0] == 'fnptr':
        return 'None'
    if t[0] == 'arr':
        return f'[{zero_value(t[1])}; {t[2]}]'
    raise Unsupported(f'zero of {t}')


def ftype_parse(text):
    """'i32' / 'u8' / '*const i32' / '__m128i' / '[i8; 12]' -> internal type."""
    text = text.strip()
    m = re.fullmatch(r'\[(.+);\s*(\d+)\]', text)
    if m:
        return ('arr', ftype_parse(m.group(1)), m.group(2))
    if text.startswith('*const '):
        return ('ptr', ftype_parse(text[7:]), True)
    if text.startswith('*mut '):
        return ('ptr', ftype_parse(text[5:]), False)
    if text in VECTORS:
        return ('vec', text)
    if text == '()':
        return ('void',)
    if text == 'bool':
        return ('bool',)
    if re.fullmatch(r'[iu](8|16|32|64|size)', text):
        return ('int', text)
    if text in ('f32', 'f64'):
        return ('float', text)
    return ('struct', text)


def contains(node, kind):
    if isinstance(node, kind):
        return True
    if isinstance(node, (c_ast.For, c_ast.While, c_ast.DoWhile, c_ast.Switch)) and kind in (c_ast.Continue,
                                                                                          c_ast.Break):
        return False
    return any(contains(c, kind) for _, c in node.children())


def strip_break(body):
    """(body without its terminating `break`s, whether it cannot fall through)."""
    if not body:
        return body, False
    last = body[-1]
    if isinstance(last, c_ast.Break):
        return body[:-1], True
    if isinstance(last, c_ast.Return):
        return body, True
    if isinstance(last, c_ast.Compound):
        inner, t = strip_break(list(last.block_items or []))
        return body[:-1] + [c_ast.Compound(inner, last.coord)], t
    if isinstance(last, c_ast.If) and last.iffalse is not None:
        a, ta = strip_break([last.iftrue])
        b, tb = strip_break([last.iffalse])
        if ta and tb:
            mk = lambda x: x[0] if len(x) == 1 else c_ast.Compound(x, last.coord)
            return body[:-1] + [c_ast.If(last.cond, mk(a) if a else c_ast.Compound([], last.coord),
                                         mk(b) if b else c_ast.Compound([], last.coord), last.coord)], True
    return body, False


def contains_list(nodes, kind):
    return any(contains(n, kind) for n in nodes or [])


def assigns(node, var):
    for _, c in node.children():
        if isinstance(c, c_ast.Assignment) and isinstance(c.lvalue, c_ast.ID) and c.lvalue.name == var:
            return True
        if isinstance(c, c_ast.UnaryOp) and c.op in ('p++', '++', 'p--', '--') and \
                isinstance(c.expr, c_ast.ID) and c.expr.name == var:
            return True
        if isinstance(c, c_ast.UnaryOp) and c.op == '&' and isinstance(c.expr, c_ast.ID) and c.expr.name == var:
            return True
        if assigns(c, var):
            return True
    return False


def walk(node):
    yield node
    for _, c in node.children():
        yield from walk(c)


# What each configuration printed, by configuration and name, the values of its
# object-like macros, and the items that a configuration leaves to another one
# (`shared`).
PRINTED = {}
CONSTS = {}
SHARED = []


def check_shared():
    """Fail unless each shared item is the same as the one that stays.

    What an item refers to is compared as well where both files define it."""
    def code(text):
        text = re.sub(r'//[^\n]*', '', text)
        return re.sub(r'\bpub\s+', '', re.sub(r'\s+', ' ', text)).strip()

    def difference(config, keeper, name, seen):
        if name in seen:
            return None
        seen.add(name)
        for known in (CONSTS, PRINTED):
            if (config, name) in known and (keeper, name) in known:
                mine, kept = code(known[config, name]), code(known[keeper, name])
                if mine != kept:
                    return name
                for used in re.findall(r'[A-Za-z_]\w*', mine):
                    found = difference(config, keeper, used, seen)
                    if found:
                        return found
        return None

    bad = []
    left = {(config, name) for config, name, _ in SHARED}
    for config, name, keeper in SHARED:
        if (config, name) not in PRINTED:
            bad.append(f'{config}: no {name} to compare')
        elif (keeper, name) in left or (keeper, name) not in PRINTED:
            bad.append(f'{config}: {keeper} does not keep {name}')
        else:
            found = difference(config, keeper, name, set())
            if found:
                bad.append(f'{config}: {name} differs from the one of {keeper}' + (f' in {found}' if found != name else ''))
    if bad:
        raise SystemExit('shared items: ' + '; '.join(bad))


def end_line(lines, start):
    """The line where the function or table that starts at line `start` ends."""
    depth, opened = 0, False
    for number in range(start, len(lines) + 1):
        for c in lines[number - 1]:
            if c in '{(':
                depth += 1
                opened |= c == '{'
            elif c in '})':
                depth -= 1
            if depth == 0 and (c == ';' or c == '}' and opened):
                return number
    return len(lines)


def address_taken(node, var):
    if node is None:
        return False
    for _, c in node.children():
        if isinstance(c, c_ast.UnaryOp) and c.op == '&' and isinstance(c.expr, c_ast.ID) and c.expr.name == var:
            return True
        if address_taken(c, var):
            return True
    return False


def assigned_param(body, name):
    return assigns(body, name)


CONFIG = {'CONFIG_REALTIME_ONLY': 0, 'CONFIG_AV1_DECODER': 1, 'CONFIG_AV1_ENCODER': 1,
          'CONFIG_AV1_HIGHBITDEPTH': 1, 'CONFIG_EXCLUDE_SIMD_MISMATCH': 0, 'AOM_ARCH_X86_64': 1,
          'AOM_ARCH_X86': 0, 'HAVE_SSE2': 1, 'HAVE_SSSE3': 1, 'HAVE_SSE4_1': 1, 'HAVE_AVX2': 1,
          'HAVE_AVX512': 0, 'CONFIG_MULTITHREAD': 1, '__cplusplus': 0, 'NDEBUG': 1}


DEFINES = {}


def eval_cond(kind, cond):
    if kind == 'ifdef':
        return cond in CONFIG and cond != '__cplusplus' or cond.startswith('AOM_')
    if kind == 'ifndef':
        # Include guards are taken.
        return True if cond.startswith('AOM_') else cond not in CONFIG
    expr = re.sub(r'defined\s*\(?\s*(\w+)\s*\)?', lambda m: '1' if m.group(1) in CONFIG else '0', cond)
    def name(m):
        n = m.group(0)
        if n.isdigit():
            return n
        if n not in CONFIG:
            raise SystemExit(f'#if with unknown name {n}: {cond}')
        return str(CONFIG[n])
    expr = re.sub(r'\b[A-Za-z_]\w*\b', name, expr)
    expr = expr.replace('||', ' or ').replace('&&', ' and ').replace('!', ' not ').replace(' not =', '!=')
    return bool(eval(expr))


def clean_source(text):
    """Blank comments and preprocessor lines, keeping line numbers. Returns (clean, comments by line)."""
    comments = {}
    out = []
    i, line = 0, 1
    n = len(text)
    buf = []
    while i < n:
        if text.startswith('//', i):
            j = text.find('\n', i)
            j = n if j < 0 else j
            start = text.rfind('\n', 0, i) + 1
            body = text[i:j].rstrip()
            if text[start:i].strip():
                body = '\x00' + body  # trailing comment
            comments.setdefault(line, []).append(body)
            buf.append(' ' * (j - i))
            i = j
        elif text.startswith('/*', i):
            j = text.index('*/', i) + 2
            chunk = text[i:j]
            lines = chunk.split('\n')
            if lines[0].startswith('/*') and len(lines) == 1:
                comments.setdefault(line, []).append('// ' + chunk[2:-2].strip())
            else:
                raw = [l.strip() for l in lines]
                raw[0] = raw[0][2:].lstrip('*') if raw[0].startswith('/*') else raw[0]
                raw[-1] = raw[-1][:-2].rstrip('*') if raw[-1].endswith('*/') else raw[-1]
                body = [l.lstrip('*').rstrip() for l in raw]
                if body and not body[0].strip():
                    body = body[1:]
                if body and not body[-1].strip():
                    body = body[:-1]
                comments.setdefault(line, []).extend('//' + (' ' + b.strip() if b.strip() else '')
                                                     for b in body if True)
            buf.append(''.join('\n' if ch == '\n' else ' ' for ch in chunk))
            line += chunk.count('\n')
            i = j
        elif text.startswith('"', i):
            j = i + 1
            while text[j] != '"':
                j += 2 if text[j] == '\\' else 1
            buf.append(text[i:j + 1])
            i = j + 1
        else:
            ch = text[i]
            if ch == '\n':
                line += 1
            buf.append(ch)
            i += 1
    clean = ''.join(buf)
    lines = clean.split('\n')
    pre = []
    k = 0
    while k < len(lines):
        if lines[k].lstrip().startswith('#'):
            start = k
            while lines[k].rstrip().endswith('\\'):
                lines[k] = ''
                k += 1
            pre.append((start + 1, ' '.join(lines[start:k + 1])))
            lines[k] = ''
        k += 1
    # Conditional compilation with the reference configuration.
    stack = []  # (taking, any_taken)
    raw = text.split('\n')
    for k, l in enumerate(raw):
        d = l.strip()
        m = re.match(r'#\s*(if|ifdef|ifndef|elif|else|endif)\b(.*)', d)
        active = all(t for t, _ in stack)
        if m:
            kind, cond = m.group(1), re.sub(r'//.*|/\*.*?\*/', '', m.group(2)).strip()
            if kind in ('if', 'ifdef', 'ifndef'):
                v = eval_cond(kind, cond)
                stack.append((v, v))
            elif kind == 'elif':
                t, anyt = stack.pop()
                v = (not anyt) and eval_cond('if', cond)
                stack.append((v, anyt or v))
            elif kind == 'else':
                t, anyt = stack.pop()
                stack.append((not anyt, True))
            else:
                stack.pop()
            lines[k] = ''
        elif not active:
            lines[k] = ''
        elif d.startswith('#') and re.match(r'#\s*define\s+(\w+)(\s|$)', d):
            md = re.match(r'#\s*define\s+(\w+)\s*(.*)', d)
            if not md.group(1).startswith('AOM_'):
                DEFINES[md.group(1)] = (k + 1, re.sub(r'//.*|/\*.*?\*/', '', md.group(2)).strip())
    k = 0
    while k < len(lines):
        if text.split('\n')[k].strip().startswith('#ifdef __cplusplus'):
            j = k
            while not text.split('\n')[j].strip().startswith('#endif'):
                lines[j] = ''
                j += 1
            lines[j] = ''
            k = j
        k += 1
    return '\n'.join(lines), comments, pre


def declare_aligned(text):
    """(alignment, type, declarator, start, end) of every DECLARE_ALIGNED(n, type, decl),
    with balanced parentheses in the declarator."""
    out = []
    for m in re.finditer(r'DECLARE_ALIGNED\(\s*(\d+)\s*,\s*', text):
        depth, k = 1, m.end()
        while depth:
            depth += {'(': 1, ')': -1}.get(text[k], 0)
            k += 1
        inner = text[m.end():k - 1]
        typ, decl = inner.split(',', 1) if ',' in inner else (inner, '')
        out.append((int(m.group(1)), typ.strip(), decl.strip().split('[')[0].strip(), m.start(), k))
    return out


def strip_declare_aligned(text, keep_lines=False):
    """Replace DECLARE_ALIGNED(n, type, decl) by `type decl`. With keep_lines
    the line breaks inside the macro call follow the declaration, so that the
    source keeps its line numbers and every comment its place."""
    for align, typ, name, start, end in reversed(declare_aligned(text)):
        inner = text[text.index('(', start) + 1:end - 1]
        typ, decl = inner.split(',', 1)[1].split(',', 1)
        breaks = '\n' * text[start:end].count('\n') if keep_lines else ''
        text = text[:start] + typ.strip() + ' ' + decl.strip() + breaks + text[end:]
    return text


def macro_blocks(text, pattern):
    """The `#define NAME...` blocks (with continuation lines) whose NAME matches."""
    out, lines, k = [], text.split('\n'), 0
    while k < len(lines):
        m = re.match(r'\s*#\s*define\s+(\w+)', lines[k])
        start = k
        while lines[k].rstrip().endswith('\\'):
            k += 1
        if m and re.match(pattern, m.group(1)):
            out.append((start, k))
        k += 1
    return out


def cpp_expand(text, spec):
    """Expand the function-generating macros of `spec['headers']` (and the
    source's own matching macros) with the C preprocessor; everything else of
    the source is kept, #include lines are dropped, and the reference
    configuration (CONFIG) is defined. Used for the CfL wrapper macros."""
    import subprocess
    defs = []
    for header in spec['headers']:
        h = (ROOT / header).read_text().split('\n')
        keep = set()
        for a, b in macro_blocks('\n'.join(h), spec['macros']):
            keep |= set(range(a, b + 1))
        # The conditional directives too, so that a macro defined twice under
        # `#if CONFIG_...` / `#else` takes the reference configuration's form.
        keep |= {k for k, l in enumerate(h) if re.match(r'\s*#\s*(if|ifdef|ifndef|elif|else|endif)\b', l)}
        defs.append('\n'.join(h[k] for k in sorted(keep)))
    src = text.split('\n')
    src = [l if not re.match(r'\s*#\s*include\b', l) else '' for l in src]
    full = '\n'.join(defs) + '\n' + '\n'.join(src)
    # No -P: the line markers place every output line on the line it comes
    # from, so the expanded source keeps the original's line numbers whatever
    # blank lines the preprocessor would collapse (GCC and Clang collapse
    # differently under -P). -nostdinc: GCC otherwise pre-includes glibc's
    # stdc-predef.h, whose comments -C would carry into the output; the
    # sources' own #include lines are dropped above, so no header is needed.
    args = (['cc', '-E', '-C', '-nostdinc', '-x', 'c', '-'] + [f'-D{k}={v}' for k, v in CONFIG.items() if k != '__cplusplus']
            + [f'-D{d}' for d in spec.get('defines', [])])
    r = subprocess.run(args, input=full, capture_output=True, text=True)
    if r.returncode:
        raise SystemExit(f'cpp failed: {r.stderr[:2000]}')
    offset = full.count('\n') - text.count('\n')  # lines of `defs` before the source
    out, current, line = {}, None, 0
    for row in r.stdout.split('\n'):
        m = re.match(r'#\s*(?:line\s+)?(\d+)\s+"([^"]*)"', row)
        if m:
            line, current = int(m.group(1)), m.group(2)
            continue
        if current in ('<stdin>', '-') and line > offset:
            out.setdefault(line - offset, []).append(row)
        line += 1
    last = max(out) if out else 0
    return '\n'.join(' '.join(out.get(k, [''])) for k in range(1, last + 1)) + '\n'


ROOT = Path(__file__).resolve().parents[2]
HERE = Path(__file__).resolve().parent


_MACRO_FIXED_WORDS = frozenset({
    'let', 'mut', 'return', 'if', 'else', 'unsafe', 'as', 'const', 'ref', 'true', 'false',
    'for', 'in', 'while', 'loop', 'break', 'continue', 'match', 'fn', 'pub', 'impl', 'move',
    'where', 'self', 'Self', 'crate', 'super', 'raw', 'extern', 'static', 'struct', 'enum',
    'type', 'use', 'mod', 'trait', 'core', 'ptr', 'mem', 'ffi', 'c_void', 'Some', 'None',
    'i8', 'u8', 'i16', 'u16', 'i32', 'u32', 'i64', 'u64', 'isize', 'usize', 'f32', 'f64', 'bool',
    '__m128i', '__m256i', '__m128', '__m256', '__m128d', '__m256d',
})
_MACRO_TOK_RE = re.compile(r'::|->|[A-Za-z_]\w*|\d+(?:_[A-Za-z]\w*)?|\s+|.')


_MACRO_KERNEL_RE = re.compile(r'_(?:c|neon|mmx|sse|sse2|sse3|ssse3|sse4_1|sse4_2|avx|avx2)$')


def _compact_wrapper_macros(lines, cfg, shared):
    """Group repetitive same-shape `unsafe fn` wrappers/shims in `lines` into `macro_rules!`,
    mirroring upstream C wrapper macros (`CFL_*`, `VARIANCE_*`, `INTRA_PRED_*`, etc.) and the
    hand-written NEON modules (`cfl_neon.rs`, `variance_neon.rs`, `intrapred_neon.rs`)."""
    hdr_re = re.compile(
        r'^(?P<vis>(?:pub(?:\([^)]*\))?\s+)?)unsafe\s+(?P<abi>(?:extern\s+"[^"]+"\s+)?)'
        r'fn\s+(?P<name>[A-Za-z_]\w*)\((?P<params>[^)]*)\)(?P<ret>[^{]*)\{$'
    )
    rtcd_set = set(cfg.get('rtcd', []))
    for cp in (Path(__file__).resolve().parent / 'configs').glob('*.json'):
        try:
            rtcd_set.update(json.loads(cp.read_text()).get('rtcd', []))
        except Exception:
            pass
    def _is_dispatch_kernel(tk):
        return tk in rtcd_set or (tk.endswith('_c') and tk.startswith(('aom_', 'av1_', 'cfl_')))

    fn_spans = []
    idx = 0
    n = len(lines)
    while idx < n:
        m = hdr_re.match(lines[idx])
        if not m:
            idx += 1
            continue
        name = m.group('name')
        s_idx = idx
        while s_idx > 0 and lines[s_idx - 1].startswith('#['):
            s_idx -= 1
        depth = 0
        e_idx = idx
        seen = False
        while e_idx < n:
            for ch in lines[e_idx]:
                if ch == '{':
                    depth += 1
                    seen = True
                elif ch == '}':
                    depth -= 1
            e_idx += 1
            if seen and depth == 0:
                break
        body_raw = lines[idx + 1:e_idx - 1]
        # Skip shared items, empty bodies, very large bodies, or bodies with nested items/macros/strings/dispatched-kernel refs.
        code_lines = [l for l in body_raw if l.strip() and not l.strip().startswith('//')]
        if (name not in shared and 1 <= len(code_lines) <= 40
                and not any(re.search(r'\b(static|fn|struct|macro_rules)\b|"', l) for l in code_lines)
                and not any(_is_dispatch_kernel(tk) for l in code_lines for tk in re.findall(r'\b[A-Za-z_]\w*\b', l))):
            attrs = tuple(lines[s_idx:idx])
            vis, abi, params_s, ret_s = m.group('vis'), m.group('abi'), m.group('params'), m.group('ret')
            # Normalize `mut ` and extract parameter names & types so `*const u8`/`*const u16` families can share a macro.
            p_parts = [p.strip() for p in params_s.split(',') if p.strip()]
            p_norm = []
            p_tys = []
            param_names = set()
            for pp in p_parts:
                pm = re.match(r'^(mut\s+)?([A-Za-z_]\w*)\s*:\s*(.+)$', pp)
                if pm:
                    has_mut, pnm, pty = bool(pm.group(1)), pm.group(2), pm.group(3).strip()
                    param_names.add(pnm)
                    p_norm.append((pnm, has_mut))
                    p_tys.append(pty)
                else:
                    p_norm = None
                    break
            if p_norm is None:
                idx = e_idx
                continue
            ret_ty = ret_s.strip()
            has_ret = ret_ty.startswith('->')
            ret_t = ret_ty[2:].strip() if has_ret else ''
            body_text = '\n'.join(code_lines)
            toks = _MACRO_TOK_RE.findall(body_text)
            # Build structural skeleton key and record abstractable token positions.
            skel = []
            slots = []  # (tok_idx, kind: 'ident'|'lit', raw_tok)
            prev_non_ws = ''
            for ti, tk in enumerate(toks):
                if tk.isspace():
                    skel.append(' ')
                    continue
                nxt_non_ws = ''
                for tj in range(ti + 1, len(toks)):
                    if not toks[tj].isspace():
                        nxt_non_ws = toks[tj]
                        break
                is_after_dot_or_path = prev_non_ws in ('.', '::')
                if (not is_after_dot_or_path and nxt_non_ws not in ('!', '::')
                        and re.fullmatch(r'[A-Za-z_]\w*', tk)
                        and tk not in _MACRO_FIXED_WORDS and tk not in param_names
                        and not _is_dispatch_kernel(tk)):
                    skel.append('<ID>')
                    slots.append((ti, 'ident', tk))
                elif not is_after_dot_or_path and re.fullmatch(r'\d+(?:_[A-Za-z]\w*)?', tk):
                    skel.append('<LIT>')
                    slots.append((ti, 'lit', tk))
                else:
                    skel.append(tk)
                prev_non_ws = tk
            key = (attrs, vis, abi, tuple(pnm for pnm, _ in p_norm), has_ret, ''.join(skel))
            fn_spans.append({
                's': s_idx, 'e': e_idx, 'name': name, 'attrs': attrs,
                'vis': vis, 'abi': abi, 'p_norm': p_norm, 'p_tys': p_tys,
                'has_ret': has_ret, 'ret_t': ret_t,
                'toks': toks, 'slots': slots, 'key': key,
            })
        idx = e_idx

    groups = {}
    for fi, info in enumerate(fn_spans):
        groups.setdefault(info['key'], []).append(fi)

    stem = re.sub(r'\W+', '_', Path(cfg.get('output', 'm')).stem)
    feat = cfg.get('feature', 'sse2')
    replacements = {}  # fn_spans_idx -> list of replacement lines
    mac_id = 0
    for key, g_idxs in groups.items():
        if len(g_idxs) < 2:
            continue
        members = [fn_spans[gi] for gi in g_idxs]
        # Identify varying parameter/return types across members.
        m0 = members[0]
        ty_params = []  # [(param_name, [vals_per_member])]
        ty_sig_map = {}
        def _reg_ty(col_vals):
            if len(set(col_vals)) == 1:
                return col_vals[0]
            if col_vals in ty_sig_map:
                return ty_sig_map[col_vals]
            tnm = f'$t{len(ty_params)}'
            ty_sig_map[col_vals] = tnm
            ty_params.append((tnm, col_vals))
            return tnm
        tmpl_params = []
        for pi, (pnm, _) in enumerate(m0['p_norm']):
            any_mut = any(m['p_norm'][pi][1] for m in members)
            ty_s = _reg_ty(tuple(m['p_tys'][pi] for m in members))
            tmpl_params.append(f'{"mut " if any_mut else ""}{pnm}: {ty_s}')
        tmpl_params_s = ', '.join(tmpl_params)
        tmpl_ret_s = f' -> {_reg_ty(tuple(m["ret_t"] for m in members))} ' if m0['has_ret'] else ' '

        # Identify slot positions that actually differ across members.
        n_slots = len(m0['slots'])
        varying_cols = []  # [(slot_pos, kind)]
        for sp in range(n_slots):
            vals = [m['slots'][sp][2] for m in members]
            if len(set(vals)) > 1:
                kind = m0['slots'][sp][1]
                # Ensure all members share the same kind and no ident is a reserved keyword.
                if any(m['slots'][sp][1] != kind for m in members):
                    varying_cols = None
                    break
                varying_cols.append((sp, kind))
        if varying_cols is None:
            continue
        # Deduplicate varying columns that always carry identical values across every member.
        dedup_cols = []  # [(param_name, frag_spec, [slot_positions])]
        col_sig_map = {}
        for sp, kind in varying_cols:
            col_vals = tuple(m['slots'][sp][2] for m in members)
            if col_vals in col_sig_map:
                dedup_cols[col_sig_map[col_vals]][2].append(sp)
            else:
                pnm = f'$a{len(dedup_cols)}'
                frag = 'ident' if kind == 'ident' else 'literal'
                col_sig_map[col_vals] = len(dedup_cols)
                dedup_cols.append((pnm, frag, [sp]))

        # Build the macro template from member 0's token stream, substituting varying slots.
        tok_map = {}
        for pnm, _, sps in dedup_cols:
            for sp in sps:
                tok_map[m0['slots'][sp][0]] = pnm
        tmpl_toks = [tok_map.get(ti, tk) for ti, tk in enumerate(m0['toks'])]
        tmpl_body = ''.join(tmpl_toks)

        mac_name = f'_w_{stem}_{mac_id}'
        mac_id += 1
        mac_params = ', '.join(
            ['$name:ident']
            + [f'{tnm}:ty' for tnm, _ in ty_params]
            + [f'{pnm}:{frag}' for pnm, frag, _ in dedup_cols]
        )
        mac_def = [
            f'macro_rules! {mac_name} {{',
            f'    ({mac_params}) => {{',
        ]
        for attr in m0['attrs']:
            mac_def.append(f'        {attr}')
        mac_def.append(f'        {m0["vis"]}unsafe {m0["abi"]}fn $name({tmpl_params_s}){tmpl_ret_s}{{')
        mac_def.append(
            f'            // SAFETY: Caller guarantees x86-64 `{feat}` is available and pointer arguments are valid for the region and alignment accessed by `$name`.'
        )
        for bl in tmpl_body.split('\n'):
            mac_def.append(f'            {bl.strip()}')
        mac_def.extend([
            '        }',
            '    };',
            '}',
        ])

        for mi, gi in enumerate(g_idxs):
            mem = fn_spans[gi]
            call_args = (
                [mem['name']]
                + [vals[mi] for _, vals in ty_params]
                + [mem['slots'][sps[0]][2] for _, _, sps in dedup_cols]
            )
            inv = f'{mac_name}!({", ".join(call_args)});'
            replacements[gi] = (mac_def + [inv]) if mi == 0 else [inv]

    if not replacements:
        return
    for gi in sorted(replacements, reverse=True):
        s_idx, e_idx = fn_spans[gi]['s'], fn_spans[gi]['e']
        lines[s_idx:e_idx] = replacements[gi]


def _compact_thin_shim_macros(lines, cfg, shared):
    """Group `>= 2` thin `unsafe fn` shims that share the exact same signature and ONLY delegate to a
    safe `*_body(...)` (optionally with stack buffer declarations and zero inline `unsafe {` blocks)
    into one transparent per-signature entry macro, mirroring `fwd_txfm2d_sse4_entry!` in
    `highbd_fwd_txfm_sse4.hand.rs`."""
    hdr_re = re.compile(
        r'^(?P<vis>(?:pub(?:\([^)]*\))?\s+)?)unsafe\s+(?P<abi>(?:extern\s+"[^"]+"\s+)?)'
        r'fn\s+(?P<name>[A-Za-z_]\w*)\((?P<params>[^)]*)\)(?P<ret>[^{]*)\{$'
    )
    rtcd_set = set(cfg.get('rtcd', []))
    for cp in (Path(__file__).resolve().parent / 'configs').glob('*.json'):
        try:
            rtcd_set.update(json.loads(cp.read_text()).get('rtcd', []))
        except Exception:
            pass
    def _is_dispatch_kernel(tk):
        return tk in rtcd_set or (tk.endswith('_c') and tk.startswith(('aom_', 'av1_', 'cfl_')))

    fn_spans = []
    idx = 0
    n = len(lines)
    while idx < n:
        m = hdr_re.match(lines[idx])
        if not m:
            idx += 1
            continue
        name = m.group('name')
        s_idx = idx
        while s_idx > 0 and lines[s_idx - 1].startswith('#['):
            s_idx -= 1
        depth = 0
        e_idx = idx
        seen = False
        while e_idx < n:
            for ch in lines[e_idx]:
                if ch == '{':
                    depth += 1
                    seen = True
                elif ch == '}':
                    depth -= 1
            e_idx += 1
            if seen and depth == 0:
                break
        body_raw = lines[idx + 1:e_idx - 1]
        code_lines = [l.strip() for l in body_raw if l.strip() and not l.strip().startswith('//')]
        body_txt = '\n'.join(code_lines)
        # Strictly require: thin `*_body(` delegation, ZERO `unsafe {`, ZERO `{` or `}` blocks,
        # ZERO control-flow/loops/nested items, ZERO `_c` or RTCD kernel tokens.
        if (name not in shared and code_lines
                and '{' not in body_txt and '}' not in body_txt
                and 'unsafe' not in body_txt and '"' not in body_txt
                and not re.search(r'\b(if|while|for|loop|match|static|fn|struct|macro_rules)\b', body_txt)
                and not any(_is_dispatch_kernel(tk) for tk in re.findall(r'\b[A-Za-z_]\w*\b', body_txt))):
            last = code_lines[-1]
            # Last line must be `[return ]<ident>_body(...);`
            m_call = re.match(r'^(return\s+)?([A-Za-z_]\w*_body\(.+\));$', last)
            if m_call:
                setup = code_lines[:-1]
                # Check two clean setup forms:
                # 1) No setup at all (`kind == 'direct'`)
                # 2) Stack array declarations + `.as_mut_ptr()` bindings (`kind == 'bufs'`)
                kind = None
                buf_z = None
                buf_decls = []  # [(bname, pname, z_expr, count_expr)]
                abuf_decls = []  # [(bname, pname, align_nm, align_ty, z_expr, count_expr)]
                if not setup:
                    kind = 'unified'
                else:
                    # Parse optional `let _z = ...;`, `let (mut b0, ...) = (...);` / `let mut b = [...; N];`,
                    # `let mut b: AlignedN<...> = AlignedN([...; N]);`, and `.as_mut_ptr()` bindings.
                    z_map = {}
                    arrs = {}  # bname -> (z_expr, n_expr, align_ty_or_None)
                    ptrs = {}  # bname -> (pname, pexpr)
                    ok_s = True
                    for sl in setup:
                        mz = re.match(r'^let (_z) = (.+);$', sl)
                        if mz:
                            z_map[mz.group(1)] = mz.group(2)
                            continue
                        mal = re.match(r'^let mut ([A-Za-z_]\w*): (Aligned\d+<.+>) = Aligned\d+\(\[([^;]+);\s*(.+)\]\);$', sl)
                        if mal:
                            zv = z_map.get(mal.group(3).strip(), mal.group(3).strip())
                            arrs[mal.group(1)] = (zv, mal.group(4).strip(), mal.group(2).strip())
                            continue
                        ma1 = re.match(r'^let mut ([A-Za-z_]\w*) = \[([^;]+);\s*(.+)\];$', sl)
                        if ma1:
                            zv = z_map.get(ma1.group(2).strip(), ma1.group(2).strip())
                            arrs[ma1.group(1)] = (zv, ma1.group(3).strip(), None)
                            continue
                        mat = re.match(r'^let \(([^)]+)\) = \((.+)\);$', sl)
                        if mat:
                            lhss = [x.strip() for x in mat.group(1).split(',')]
                            rhss = [x.strip() for x in mat.group(2).split(',')]
                            if len(lhss) == len(rhss):
                                if all(l.startswith('mut ') for l in lhss):
                                    for l, r in zip(lhss, rhss):
                                        ma = re.match(r'^\[([^;]+);\s*(.+)\]$', r)
                                        if not ma:
                                            ok_s = False
                                            break
                                        zv = z_map.get(ma.group(1).strip(), ma.group(1).strip())
                                        arrs[l[4:].strip()] = (zv, ma.group(2).strip(), None)
                                    continue
                                if all(r.endswith('.as_mut_ptr()') for r in rhss):
                                    for l, r in zip(lhss, rhss):
                                        ptrs[r[:-13]] = (l, r)
                                    continue
                        mp1 = re.match(r'^let ([A-Za-z_]\w*) = ([A-Za-z_]\w*)(?:\.0)?\.as_mut_ptr\(\)(?: as \*mut [A-Za-z0-9_]+)?;$', sl)
                        if mp1:
                            ptrs[mp1.group(2)] = (mp1.group(1), sl.split(' = ', 1)[1][:-1])
                            continue
                        ok_s = False
                        break
                    if ok_s and arrs and set(arrs.keys()) == set(ptrs.keys()):
                        all_ok_b = True
                        for bn, (zv, ne, alty) in arrs.items():
                            pnm, pexpr = ptrs[bn]
                            if alty is None:
                                if pexpr != f'{bn}.as_mut_ptr()':
                                    all_ok_b = False
                                    break
                                buf_decls.append((bn, pnm, zv, ne))
                            else:
                                m_al = re.match(r'^(Aligned\d+)<.+>$', alty)
                                if not m_al or pexpr != f'{bn}.0.as_mut_ptr()':
                                    all_ok_b = False
                                    break
                                abuf_decls.append((bn, pnm, m_al.group(1), alty, zv, ne))
                        if all_ok_b:
                            kind = 'unified'
                if kind is not None:
                    attrs = tuple(lines[s_idx:idx])
                    vis, abi, params_s, ret_s = m.group('vis'), m.group('abi'), m.group('params'), m.group('ret')
                    p_parts = [p.strip() for p in params_s.split(',') if p.strip()]
                    p_norm, p_tys = [], []
                    ok_p = True
                    for pp in p_parts:
                        pm = re.match(r'^(mut\s+)?([A-Za-z_]\w*)\s*:\s*(.+)$', pp)
                        if not pm:
                            ok_p = False
                            break
                        p_norm.append((pm.group(2), bool(pm.group(1))))
                        p_tys.append(pm.group(3).strip())
                    if ok_p:
                        has_ret = ret_s.strip().startswith('->')
                        ret_t = ret_s.strip()[2:].strip() if has_ret else ''
                        ret_kw = bool(m_call.group(1))
                        call_expr = m_call.group(2)
                        key = (attrs, abi)
                        fn_spans.append({
                            's': s_idx, 'e': e_idx, 'name': name,
                            'attrs': attrs, 'vis': vis, 'abi': abi,
                            'p_norm': p_norm, 'p_tys': p_tys, 'has_ret': has_ret, 'ret_t': ret_t,
                            'ret_kw': ret_kw, 'call_expr': call_expr,
                            'buf_decls': buf_decls, 'abuf_decls': abuf_decls, 'key': key,
                        })
        idx = e_idx

    groups = {}
    for fi, info in enumerate(fn_spans):
        groups.setdefault(info['key'], []).append(fi)

    stem = re.sub(r'\W+', '_', Path(cfg.get('output', 'm')).stem)
    feat = cfg.get('feature', 'sse2')
    replacements = {}
    mac_id = 0
    for key, g_idxs in groups.items():
        if len(g_idxs) < 2:
            continue
        members = [fn_spans[gi] for gi in g_idxs]
        m0 = members[0]
        mac_name = f'_e_{stem}_{mac_id}'
        mac_id += 1
        any_buf = any(m['buf_decls'] for m in members)
        any_abuf = any(m['abuf_decls'] for m in members)
        b_pat = ', [$(($b:ident, $p:ident, $z:expr, $n:expr)),*]' if any_buf else ''
        ab_pat = ', [$(($ab:ident, $ap:ident, $al:ident, $at:ty, $az:expr, $an:expr)),*]' if any_abuf else ''
        mac_def = [
            f'macro_rules! {mac_name} {{',
            f'    ($vis:vis fn $name:ident($($pn:ident: $pt:ty),*) $(-> $ret:ty)?{b_pat}{ab_pat}, $call:expr) => {{',
        ]
        for attr in m0['attrs']:
            mac_def.append(f'        {attr}')
        mac_def.append(f'        $vis unsafe {m0["abi"]}fn $name($(mut $pn: $pt),*) $(-> $ret)? {{')
        mac_def.append(
            f'            // SAFETY: Caller guarantees x86-64 `{feat}` is available and pointer arguments are valid for the region and alignment accessed by `$name`.'
        )
        if any_buf:
            mac_def.append('            $(let mut $b = [$z; $n]; let $p = $b.as_mut_ptr();)*')
        if any_abuf:
            mac_def.append('            $(let mut $ab: $at = $al([$az; $an]); let $ap = $ab.0.as_mut_ptr();)*')
        mac_def.append('            $call')
        mac_def.extend(['        }', '    };', '}'])
        for mi, gi in enumerate(g_idxs):
            mem = fn_spans[gi]
            psig = ', '.join(f'{pn}: {pt}' for (pn, _), pt in zip(mem['p_norm'], mem['p_tys']))
            ret_a = f' -> {mem["ret_t"]}' if mem['has_ret'] else ''
            b_arg = f', [{", ".join(f"({bn}, {pn}, {ze}, {ne})" for bn, pn, ze, ne in mem["buf_decls"])}]' if any_buf else ''
            ab_arg = f', [{", ".join(f"({bn}, {pn}, {al}, {at}, {ze}, {ne})" for bn, pn, al, at, ze, ne in mem["abuf_decls"])}]' if any_abuf else ''
            inv = f'{mac_name}!({mem["vis"]}fn {mem["name"]}({psig}){ret_a}{b_arg}{ab_arg}, {mem["call_expr"]});'
            replacements[gi] = (mac_def + [inv]) if mi == 0 else [inv]

    if not replacements:
        return
    for gi in sorted(replacements, reverse=True):
        s_idx, e_idx = fn_spans[gi]['s'], fn_spans[gi]['e']
        lines[s_idx:e_idx] = replacements[gi]


def translate(config_path, work=None):
    """Translate one config; returns the Rust text (also written to WORK/output)."""
    DEFINES.clear()
    config_path = Path(config_path)
    if not config_path.is_absolute() and not config_path.exists():
        config_path = HERE / config_path
    cfg = json.loads(config_path.read_text())
    base = HERE
    src_path = ROOT / cfg['source']
    text = src_path.read_text()
    if cfg.get('cpp'):
        text = cpp_expand(text, cfg['cpp'])
    for a, b in cfg.get('replace', []):
        if a not in text:
            raise SystemExit(f'replace target not found: {a[:60]}')
        text = text.replace(a, b)
    clean, comments, pre = clean_source(text)
    clean = re.sub(r'\bAOM_FORCE_INLINE\b', 'inline', clean)
    object_consts = []
    for dname, (dline, value) in DEFINES.items():
        if dname in cfg.get('macros', {}):
            continue
        if value in ('', 'restrict', '__restrict'):
            clean = re.sub(r'\b' + dname + r'\b', '', clean)
        elif re.fullmatch(r'[\w\s\(\)\+\-\*<>]+', value) and not re.match(r'\w+\(', value):
            object_consts.append((dname, value, dline))
            cfg.setdefault('consts', {})[dname] = 'i32'
        else:
            if os.environ.get('C2R_VERBOSE'):
                print(f'note: function-like or complex #define {dname} {value}', file=sys.stderr)
    aligned = {name: align for align, _, name, _, _ in declare_aligned(clean)}
    clean = strip_declare_aligned(clean, cfg.get('keep_lines', False))
    if cfg.get('only'):
        # File-scope invocations of function-generating macros (AOM_VAR_*, VAR_FN,
        # ...) define functions outside `only`; they are blanked before parsing.
        clean = re.sub(r'(?m)^[A-Z][A-Z0-9_]*\([^;{}\n]*\)[ \t]*;?[ \t]*$', '', clean)
    for skip in cfg.get('skip_ranges', []):
        lines = clean.split('\n')
        for k in range(skip[0] - 1, skip[1]):
            lines[k] = ''
        clean = '\n'.join(lines)
    prelude = (base / cfg['prelude']).read_text()
    full = '# 1 "prelude"\n' + prelude + f'\n# 1 "{src_path.name}"\n' + clean
    ast = c_parser.CParser().parse(full, filename=src_path.name)
    p = Printer(cfg, comments, text.split('\n'))
    p.aligned = aligned
    p.emitted_comments.update(l for l in p.comment_lines if l < cfg.get('comment_start', 0))
    for d in [x for x in pre if not re.match(r'#\s*(include|ifndef AOM_|define AOM_|endif\s*$|endif\s*//)', x[1])]:
        if os.environ.get('C2R_VERBOSE'):
            print(f'note: preprocessor line {d[0]}: {d[1]}', file=sys.stderr)
    # First pass: typedefs, prototypes, signatures.
    p.local_rust_fns = set()
    _extern_c_set = set(cfg.get('extern_c', []))
    _extern_c_re = re.compile(cfg.get('extern_c_regex', '$^'))
    for ext in ast.ext:
        if isinstance(ext, c_ast.Typedef):
            t = ext.type
            if isinstance(t, c_ast.PtrDecl) and isinstance(t.type, c_ast.FuncDecl):
                p.fnptrs[ext.name] = p.functype(t.type, ext.name)
            elif isinstance(t, c_ast.TypeDecl) and isinstance(t.type, c_ast.Struct):
                pass
            continue
        decl = ext.decl if isinstance(ext, c_ast.FuncDef) else ext
        if isinstance(decl, c_ast.Decl) and isinstance(decl.type, c_ast.FuncDecl):
            p.funcs[decl.name] = p.functype(decl.type, decl.name)
            if (isinstance(ext, c_ast.FuncDef) and ext.coord is not None and ext.coord.file == src_path.name
                    and decl.name not in p.exports and decl.name not in _extern_c_set
                    and not _extern_c_re.match(decl.name)):
                p.local_rust_fns.add(decl.name)
        elif isinstance(decl, c_ast.Decl) and 'extern' in decl.storage:
            p.globals[decl.name] = p.ctype(decl.type)
    # Compute private (`static`, non-public, non-exported, never taken as fnptr) functions
    # whose every call site in this translation unit passes distinct roots for pointer args.
    _call_sites = {}
    _addr_taken_fns = set()
    _non_static = set(cfg.get('rtcd', [])) | set(cfg.get('public', [])) | set(cfg.get('extern_c', []))
    if not cfg.get('public_all'):
        def _scan_fn_refs(node, parent=None):
            if isinstance(node, c_ast.FuncCall) and isinstance(node.name, c_ast.ID):
                _call_sites.setdefault(node.name.name, []).append(node.args.exprs if node.args else [])
            if isinstance(node, c_ast.ID) and node.name in p.funcs:
                if not (isinstance(parent, c_ast.FuncCall) and parent.name is node):
                    _addr_taken_fns.add(node.name)
            for _, ch in node.children():
                _scan_fn_refs(ch, node)
        for ext in ast.ext:
            if ext.coord is not None and ext.coord.file == src_path.name:
                _scan_fn_refs(ext)

        # NB3: Map bare `x`, `&x[i]`, and `x +/- i` to the same base variable root so `f(x, &x[3])`
        # is never falsely treated as disjoint. Prove pairwise disjointness for mutable pointer params
        # by fixed-point induction: two distinct base names are disjoint if at least one is a
        # non-escaping local stack object in the caller, or both are distinct params of a caller
        # already proven disjoint (with at least one mutable param in the caller).
        _call_sites_scoped = {}
        _fn_param_mut = {}
        for ext in ast.ext:
            if isinstance(ext, c_ast.FuncDef) and ext.coord is not None and ext.coord.file == src_path.name:
                fn_nm = ext.decl.name
                if fn_nm in p.funcs:
                    _fn_param_mut[fn_nm] = {pn: (pt[0] == 'ptr' and not pt[2]) for pn, pt in p.funcs[fn_nm][2]}

        def _scan_fn_refs_scoped(node, caller_name=None, non_esc_locals=frozenset(), caller_params=frozenset()):
            if isinstance(node, c_ast.FuncDef):
                caller_name = node.decl.name
                loc_non_ptr = set()
                loc_ptr = set()
                for sub in walk(node.body):
                    if isinstance(sub, c_ast.Decl) and sub.name:
                        if isinstance(sub.type, c_ast.PtrDecl):
                            loc_ptr.add(sub.name)
                        else:
                            loc_non_ptr.add(sub.name)
                # Exclude any local whose address is assigned to a pointer variable.
                escaped = set()
                for sub in walk(node.body):
                    if isinstance(sub, c_ast.Decl) and sub.name in loc_ptr and sub.init is not None:
                        for id_n in walk(sub.init):
                            if isinstance(id_n, c_ast.ID) and id_n.name in loc_non_ptr:
                                escaped.add(id_n.name)
                    elif isinstance(sub, c_ast.Assignment) and isinstance(sub.lvalue, c_ast.ID) and sub.lvalue.name in loc_ptr:
                        for id_n in walk(sub.rvalue):
                            if isinstance(id_n, c_ast.ID) and id_n.name in loc_non_ptr:
                                escaped.add(id_n.name)
                non_esc_locals = frozenset(loc_non_ptr - escaped)
                caller_params = frozenset(_fn_param_mut.get(caller_name, {}).keys())
            if isinstance(node, c_ast.FuncCall) and isinstance(node.name, c_ast.ID) and caller_name is not None:
                _call_sites_scoped.setdefault(node.name.name, []).append(
                    (caller_name, node.args.exprs if node.args else [], non_esc_locals, caller_params)
                )
            for _, ch in node.children():
                _scan_fn_refs_scoped(ch, caller_name, non_esc_locals, caller_params)
        for ext in ast.ext:
            if ext.coord is not None and ext.coord.file == src_path.name:
                _scan_fn_refs_scoped(ext)

        def _arg_base(a):
            while isinstance(a, c_ast.Cast):
                a = a.expr
            if isinstance(a, c_ast.UnaryOp) and a.op == '&':
                a = a.expr
            if isinstance(a, c_ast.ID):
                return a.name
            if isinstance(a, c_ast.ArrayRef) and isinstance(a.name, c_ast.ID):
                return a.name.name
            if isinstance(a, c_ast.BinaryOp) and a.op in ('+', '-') and isinstance(a.left, c_ast.ID):
                return a.left.name
            return None

        _candidates = []
        for ext in ast.ext:
            if not isinstance(ext, c_ast.FuncDef) or ext.coord is None or ext.coord.file != src_path.name:
                continue
            fname = ext.decl.name
            if 'static' not in ext.decl.storage or fname in _non_static or fname in _addr_taken_fns:
                continue
            if re.match(cfg.get('extern_c_regex', '$^'), fname):
                continue
            sites = _call_sites_scoped.get(fname, [])
            if not sites or fname not in p.funcs:
                continue
            fparams = p.funcs[fname][2]
            ptr_idxs = [k for k, (_, pt) in enumerate(fparams) if pt[0] == 'ptr']
            if len(ptr_idxs) < 2:
                continue
            _candidates.append((fname, fparams, ptr_idxs, sites))

        changed = True
        while changed:
            changed = False
            for fname, fparams, ptr_idxs, sites in _candidates:
                if fname in p.disjoint_static_fns:
                    continue
                all_disjoint = True
                for caller_name, site_args, loc_set, cparams in sites:
                    if len(site_args) != len(fparams):
                        all_disjoint = False
                        break
                    bases = {}
                    for k in ptr_idxs:
                        b = _arg_base(site_args[k])
                        if b is None:
                            all_disjoint = False
                            break
                        bases[k] = b
                    if not all_disjoint:
                        break
                    caller_mut_map = _fn_param_mut.get(caller_name, {})
                    for idx_a in range(len(ptr_idxs)):
                        ka = ptr_idxs[idx_a]
                        for idx_b in range(idx_a + 1, len(ptr_idxs)):
                            kb = ptr_idxs[idx_b]
                            # Only pairs with at least one mutable pointer parameter can conflict.
                            if fparams[ka][1][2] and fparams[kb][1][2]:
                                continue
                            ba, bb = bases[ka], bases[kb]
                            if ba == bb:
                                all_disjoint = False
                                break
                            if ba in loc_set or bb in loc_set:
                                continue
                            if (caller_name in p.disjoint_static_fns and ba in cparams and bb in cparams
                                    and (caller_mut_map.get(ba, False) or caller_mut_map.get(bb, False))):
                                continue
                            all_disjoint = False
                            break
                        if not all_disjoint:
                            break
                    if not all_disjoint:
                        break
                if all_disjoint:
                    p.disjoint_static_fns.add(fname)
                    changed = True
        p.private_call_sites = _call_sites
        p.addr_taken_fns = _addr_taken_fns
    for name, sig in p.fnptrs.items():
        p.line(f'// {name}')
    p.out = []
    skip = set(cfg.get('skip', []))
    if cfg.get('only'):
        # Keep the named functions and everything of this file they reach.
        defs = {}
        for ext in ast.ext:
            if ext.coord is not None and ext.coord.file == src_path.name:
                if isinstance(ext, c_ast.FuncDef):
                    defs[ext.decl.name] = ext
                elif isinstance(ext, c_ast.Decl) and ext.name:
                    defs[ext.name] = ext
        keep, todo = set(), list(cfg['only'])
        while todo:
            name = todo.pop()
            if name in keep or name not in defs:
                continue
            keep.add(name)
            todo += [c.name for c in walk(defs[name]) if isinstance(c, c_ast.ID)]
        skip |= set(defs) - keep
    failed = []
    shared = cfg.get('shared', {})

    def item(name, ext, mark):
        # Record what was printed. An item that another module has does not
        # stay in this file; check_shared() compares the two copies.
        PRINTED[config_path.name, name] = '\n'.join(p.out[mark:])
        if name in shared:
            del p.out[mark:]
            p.emitted_comments.update(l for l in p.comment_lines if l <= end_line(source, ext.coord.line))

    SHARED.extend((config_path.name, name, keeper) for name, keeper in shared.items())
    CONSTS.update(((config_path.name, name), value) for name, value, _ in object_consts)
    source, before = clean.split('\n'), None
    for ext in ast.ext:
        if ext.coord is None or ext.coord.file != src_path.name:
            continue
        name = ext.decl.name if isinstance(ext, c_ast.FuncDef) else ext.name
        if name in shared:
            # The comments up to here belong to the item before.
            p.flush_comments(end_line(source, before.coord.line) + 1 if before else 0)
        before, mark = ext, len(p.out)
        if isinstance(ext, c_ast.FuncDef):
            if ext.decl.name in skip:
                p.emitted_comments.update(l for l in p.comment_lines if l < ext.decl.coord.line)
                continue
            try:
                p.function(ext)
                item(ext.decl.name, ext, mark)
            except (Unsupported, KeyError, IndexError, TypeError, AttributeError, ValueError) as err:
                print(f'error in {ext.decl.name}: {type(err).__name__} {err}', file=sys.stderr)
                failed.append(ext.decl.name)
                p.line(f'// UNSUPPORTED {ext.decl.name}: {err}')
                p.indent = 0
        elif isinstance(ext, c_ast.Decl):
            if isinstance(ext.type, c_ast.FuncDecl):
                continue
            if ext.name in skip:
                continue
            p.global_decl(ext)
            item(ext.name, ext, mark)
        elif isinstance(ext, c_ast.Typedef):
            continue
    p.flush_comments(10 ** 9)
    # Upgrade B: fixed-point pruning of dead private wrappers and orphaned private `_core` / `_simd_*` / `_body` helpers.
    protected = set(shared) | set(_addr_taken_fns) | set(p.exports) | set(p.public)
    wrapper_names = {wname for wname, _, _, _ in p.private_wrappers} | {bname for bname, _, _ in p.optional_core_bodies}
    fn_hdr_re = re.compile(r'^(unsafe\s+)?fn\s+([A-Za-z_]\w*)\b')
    changed = True
    while changed:
        changed = False
        # Find top-level private `fn` spans in `p.out`.
        spans = []
        idx_l = 0
        n_lines = len(p.out)
        while idx_l < n_lines:
            m_fn = fn_hdr_re.match(p.out[idx_l])
            if m_fn:
                fname = m_fn.group(2)
                is_prunable = (
                    (fname in wrapper_names and fname not in protected)
                    or (fname not in protected and (
                        fname.endswith('_core')
                        or fname.endswith('_body')
                        or '_simd_' in fname
                    ))
                )
                if is_prunable:
                    s_idx = idx_l
                    while s_idx > 0 and (p.out[s_idx - 1].startswith('#[') or p.out[s_idx - 1].startswith('//')):
                        if p.out[s_idx - 1].startswith('//'):
                            break
                        s_idx -= 1
                    depth = 0
                    e_idx = idx_l
                    seen_open = False
                    while e_idx < n_lines:
                        for ch in p.out[e_idx]:
                            if ch == '{':
                                depth += 1
                                seen_open = True
                            elif ch == '}':
                                depth -= 1
                        e_idx += 1
                        if seen_open and depth == 0:
                            break
                    while e_idx < n_lines and p.out[e_idx] == '':
                        e_idx += 1
                    spans.append((fname, s_idx, e_idx))
                    idx_l = e_idx
                    continue
            idx_l += 1
        for fname, s_idx, e_idx in reversed(spans):
            pat = re.compile(r'\b' + re.escape(fname) + r'\b')
            used_elsewhere = any(
                pat.search(line)
                for i_l, line in enumerate(p.out)
                if not (s_idx <= i_l < e_idx) and not line.lstrip().startswith('//')
            )
            if not used_elsewhere:
                del p.out[s_idx:e_idx]
                changed = True
    if object_consts:
        p.out[:0] = [f'const {n}: i32 = {v};' for n, v, _ in object_consts] + ['']
    _compact_thin_shim_macros(p.out, cfg, shared)
    _compact_wrapper_macros(p.out, cfg, shared)
    if failed:
        raise SystemExit(f'{config_path.name}: {len(failed)} functions not translated: {failed}')
    text = '\n'.join(p.out).rstrip() + '\n'
    work = Path(work) if work else ROOT / 'build/x86_c2r'
    work.mkdir(parents=True, exist_ok=True)
    (work / cfg['output']).write_text(text)
    return text


def main():
    translate(sys.argv[1], sys.argv[2] if len(sys.argv) > 2 else None)


if __name__ == '__main__':
    main()
