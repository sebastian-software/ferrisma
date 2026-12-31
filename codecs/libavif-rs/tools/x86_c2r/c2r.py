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
}
# Public safe functions emitted across configs in the current assemble.py run.
SAFE_FUNCS = set(KNOWN_SAFE_EXTERNS)
# Public vector-core twins emitted across configs: name -> (core_name, param_modes, ret).
PUBLIC_CORE_TWINS = {}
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
        self.promoted_unsafe_fns = set()
        self.private_call_sites = {}
        self.addr_taken_fns = set()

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
        if target[0] == 'ptr':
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
            if isinstance(n.expr, c_ast.ArrayRef):
                base = self.expr(n.expr.name)
                idx = self.index_value(n.expr.subscript)
                if base.typ[0] in ('arr', 'slice'):
                    p = self.decay(base)
                elif base.typ[0] == 'ptr':
                    p = base
                else:
                    raise Unsupported(f'&[] of {base.typ}')
                return self.ptr_offset(p, idx)
            if e.typ[0] == 'fn':
                return e
            if isinstance(n.expr, c_ast.ID) and n.expr.name in self.const_vars:
                return E(f'&raw const {e.at("postfix")}', ('ptr', e.typ, True), 'unary')
            return E(f'&raw mut {e.at("postfix")}', ('ptr', e.typ, False), 'unary')
        raise Unsupported(f'unary {op}')

    def index_value(self, sub):
        return self.as_int(self.expr(sub))

    def ptr_offset(self, p, idx, negate=False):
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
        base = self.expr(n.name)
        idx = self.index_value(n.subscript)
        if base.typ[0] in ('arr', 'slice'):
            if idx.typ[0] == 'lit' and idx.code.isdigit():
                i = idx.code
            elif idx.typ == ('int', 'usize'):
                i = idx.code
            else:
                i = f'{idx.at("as")} as usize'
            return E(f'{base.at("postfix")}[{i}]', base.typ[1], 'postfix', place=True)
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
            e = self.as_int(e)
            if e.typ == target:
                return e
            if e.typ[0] == 'lit' and e.prec == PREC['atom']:
                return self.cast(e, target)
            return E(f'{e.at("as")} as {target[1]}', target, 'as', e.const)
        if target[0] == 'ptr':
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
        if op in ('+', '-') and a.typ[0] in ('ptr', 'arr', 'slice'):
            if a.typ[0] in ('arr', 'slice'):
                a = self.decay(a)
            if b.typ[0] == 'ptr' and op == '-':
                self.used_unsafe = True
                return E(f'{a.at("postfix")}.offset_from({b.code})', ('int', 'isize'), 'postfix')
            return self.ptr_offset(a, self.as_int(b), op == '-')
        if op == '+' and b.typ[0] in ('ptr', 'arr', 'slice'):
            if b.typ[0] in ('arr', 'slice'):
                b = self.decay(b)
            return self.ptr_offset(b, self.as_int(a))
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
        else:
            t = a.typ
            b = self.cast(b, t)
        return E(f'if {c.code} {{ {a.code} }} else {{ {b.code} }}', t, 'low', a.const and b.const and c.const)

    def x_Assignment(self, n):
        # `(p += s)` as an operand (avg_intrin_sse2.c loads row after row this
        # way): a block that advances the pointer and yields its new value.
        lhs = self.expr(n.lvalue)
        if n.op in ('+=', '-=') and lhs.typ[0] == 'ptr' and isinstance(n.lvalue, c_ast.ID):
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
                    self.used_unsafe = True
                parts = [self.expr(a).code for a in args] + list(mac.get('implicit', []))
                rt = ftype_parse(mac['type']) if isinstance(mac, dict) and 'type' in mac else ('void',)
                return E(f'{name}!({", ".join(parts)})', rt, 'postfix')
            if name == 'CONVERT_TO_SHORTPTR':
                # aom_ports/mem.h: ((uint16_t *)(((uintptr_t)(x)) << 1))
                x = self.expr(args[0])
                return E(f'(({x.at("as")} as usize) << 1) as *mut u16', ('ptr', ('int', 'u16'), False), 'as')
            if name == 'CONVERT_TO_BYTEPTR':
                x = self.expr(args[0])
                return E(f'(({x.at("as")} as usize) >> 1) as *mut u8', ('ptr', ('int', 'u8'), False), 'as')
            if name == '_MM_SHUFFLE':
                # xmmintrin.h: (((z) << 6) | ((y) << 4) | ((x) << 2) | (w))
                z, y, x, w = (self.as_int(self.expr(a)) for a in args)
                return E(f'(({z.code}) << 6) | (({y.code}) << 4) | (({x.code}) << 2) | ({w.code})', ('lit',), '|', True)
            if name in ('LIKELY', 'UNLIKELY'):
                # aom_dsp/aom_dsp_common.h: __builtin_expect(v, 1), a hint only.
                return self.expr(args[0])
            if name in ('memcpy', 'memset'):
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
                twin = self.try_core_twin_expr(n)
                if twin is not None:
                    return twin
                if name not in self.safe_callees:
                    self.used_unsafe = True
                return self.call(name, target, args)
            if target[0] == 'fnptr':
                self.used_unsafe = True
                sig = self.fnptrs[target[1]]
                return self.call(f'{rename(name)}.unwrap()', sig, args)
            raise Unsupported(f'call of {name}: {target}')
        callee = self.expr(n.name)
        if callee.typ[0] == 'fnptr':
            self.used_unsafe = True
            sig = self.fnptrs[callee.typ[1]]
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
        }
        if self.used_unsafe or base.typ[0] != 'arr' or base.typ[1] not in elem_info:
            self.used_unsafe = saved_u
            return None
        ebytes, suffix, cast_s = elem_info[base.typ[1]]
        count = nbytes // ebytes
        arr_len = int(base.typ[2]) if base.typ[2] is not None and base.typ[2].isdigit() else None
        if off_expr is None:
            if arr_len is not None and count > arr_len:
                self.used_unsafe = saved_u
                return None
            elems = [f'{base.at("postfix")}[{k}]{cast_s}' for k in range(count)]
        else:
            off = self.as_int(self.expr(off_expr))
            if self.used_unsafe or not (off.typ[0] == 'lit' and off.code.isdigit()):
                self.used_unsafe = saved_u
                return None
            base_off = int(off.code)
            if arr_len is not None and base_off + count > arr_len:
                self.used_unsafe = saved_u
                return None
            elems = [f'{base.at("postfix")}[{base_off + k}]{cast_s}' for k in range(count)]
        self.used_unsafe = saved_u
        fn = f'_mm256_setr_{suffix}' if is_256 else f'_mm_setr_{suffix}'
        ret = ('vec', '__m256i') if is_256 else ('vec', '__m128i')
        return E(f'{fn}({", ".join(elems)})', ret, 'postfix')

    def intrinsic(self, name, args, n):
        if name in ('_mm_load_si128', '_mm_loadu_si128', '_mm256_load_si256', '_mm256_loadu_si256') and len(args) == 1:
            safe_load = self.try_safe_table_load(name, args[0])
            if safe_load is not None:
                return safe_load
        if name in PTR_INTRINS:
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
        lhs = self.expr(n.lvalue)
        rhs = self.expr(n.rvalue)
        op = n.op
        if lhs.typ[0] == 'ptr' and op in ('+=', '-='):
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
            e = self.expr(n.expr)
            d = '+=' if '+' in n.op else '-='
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
        if is_promoted_unsafe:
            self.used_unsafe = True
        return (core_name, rendered, ret_type, is_promoted_unsafe, spills)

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
        if self.try_core_twin_call(n):
            return
        e = self.expr(n)
        self.line(e.code + ';')

    def s_Cast(self, n):
        e = self.expr(n)
        self.line(e.code + ';')

    def s_Return(self, n):
        if n.expr is None:
            self.line('return;')
            return
        e = self.expr(n.expr)
        e = self.cast(self.as_int(e) if self.fn_ret[0] == 'int' else e, self.fn_ret)
        self.line(f'return {e.code};')

    def s_If(self, n, prefix='if'):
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
                elif not allow_mixed and t[1][0] in ('int', 'float'):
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
        disjoint_params = name in self.disjoint_static_fns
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
                    for sp in core_specs:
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
                    if not is_pub and name not in self.cfg.get('shared', {}) and name not in self.addr_taken_fns:
                        self.private_wrappers.append((name, wrap_start, len(self.out), False))
                    return
                else:
                    self.emitted_comments = saved_emitted

        # Upgrade C: for private static helpers that mix raw byte/pixel pointers with vector
        # pointers (`*mut __m128i` / `*mut __m256i`), promote the vector pointer parameters to
        # safe references/fixed arrays so pure-SIMD computations inside the helper outline cleanly.
        if (not is_pub and not is_export and not is_extern_c
                and name not in self.cfg.get('shared', {})
                and name not in self.addr_taken_fns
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
                    if ref_ok and (self.pending_helpers or any(sp['mode'] in ('single_rw', 'arr_rw', 'slice_rw') for sp in mixed_specs)):
                        self.emitted_comments = ref_emitted
                        if self.pending_helpers:
                            self.out.extend(self.pending_helpers)
                            self.pending_helpers = []
                        ref_name = f'{name}_ref'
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
            self.out = []
            self.indent = 1
            self.used_unsafe = False
            self.allow_outline = True
            self.fn_ret = ret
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

        if self.pending_helpers:
            self.out.extend(self.pending_helpers)
            self.pending_helpers = []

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
    # Upgrade B: delete dead private `unsafe fn` wrappers whose every caller redirected to `_core` / `_ref`.
    for wname, s_idx, e_idx, is_ref in reversed(p.private_wrappers):
        if wname in shared or wname in _addr_taken_fns or wname in p.exports or wname in p.public:
            continue
        pat = re.compile(r'\b' + re.escape(wname) + r'\b')
        used_elsewhere = any(
            pat.search(line)
            for idx_l, line in enumerate(p.out)
            if not (s_idx <= idx_l < e_idx) and not line.lstrip().startswith('//')
        )
        if not used_elsewhere:
            del p.out[s_idx:e_idx]
        elif is_ref and os.environ.get('C2R_VERBOSE'):
            print(f'note: {config_path.name}: fallback wrapper {wname} kept alongside {wname}_ref', file=sys.stderr)
    if object_consts:
        p.out[:0] = [f'const {n}: i32 = {v};' for n, v, _ in object_consts] + ['']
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
