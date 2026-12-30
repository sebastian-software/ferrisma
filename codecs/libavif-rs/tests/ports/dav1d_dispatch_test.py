"""The owned dav1d tree selects its kernels where the original's HAVE_ASM code does (ADR 0062)."""
from itertools import groupby
from pathlib import Path
import re
import sys
import unittest

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / 'tools'))
from source_text import blank  # noqa: E402

CRATE = ROOT / 'crates/dav1d'
SRC = CRATE / 'src'
UPSTREAM = ROOT / 'upstream/dav1d/src'
ARCH_CFG = {'arm': '#[cfg(target_arch = "aarch64")]', 'x86': '#[cfg(target_arch = "x86_64")]'}
# family -> (init function of the unit, kernel init and its arguments)
FAMILIES = {
    'cdef': ('cdef', 'cdef_dsp_init', 'c'),
    'ipred': ('intra_pred', 'intra_pred_dsp_init', 'c'),
    'itx': ('itx', 'itx_dsp_init', 'c, bpc, &raw mut all_simd'),
    'loopfilter': ('loop_filter', 'loop_filter_dsp_init', 'c'),
    'looprestoration': ('loop_restoration', 'loop_restoration_dsp_init', 'c, bpc'),
}
MSAC_UNITS = (
    'decode_mode.rs',
    'decode_block.rs',
    'decode_tile.rs',
    'decode_frame.rs',
    'common/decode.rs',
    'common/coefs.rs',
    'recon.rs',
    'recon_dsp.rs',
    'common/msac.rs',
)
SYMBOL_ADAPT = re.compile(r'dav1d_msac_decode_symbol_adapt(4|8|16|##ns)\(')
OS_SPECIFIC = ('__stderrp', '__stdoutp', '__error(', 'sysctlbyname', 'pthread_setname_np', 'pthread_once(',
               'pub type va_list = __darwin_va_list;')


def code(source, literals=False):
    """The source without comments and blank lines, and optionally without literals."""
    return '\n'.join(line.rstrip() for line in blank(source, literals).splitlines() if line.strip()) + '\n'


def function_body(source, name):
    if source.count(f'fn {name}(') != 1:
        raise AssertionError(f'Expected one definition of {name}')
    start = source.index(f'fn {name}(')
    return source[start:source.index('\n}\n', start) + 3]


def strip_cfg_test_modules(source):
    """Strip brace-balanced `#[cfg(test)] mod <name> { ... }` blocks from comment/literal-blanked code."""
    pattern = re.compile(r'^#\[cfg\(test\)\]\n(?:pub(?:\([^)]*\))?\s+)?mod\s+[A-Za-z_][A-Za-z0-9_]*\s*\{', re.M)
    out = []
    pos = 0
    while True:
        match = pattern.search(source, pos)
        if not match:
            out.append(source[pos:])
            return ''.join(out)
        out.append(source[pos:match.start()])
        depth = 0
        idx = match.end() - 1
        while idx < len(source):
            ch = source[idx]
            if ch == '{':
                depth += 1
            elif ch == '}':
                depth -= 1
                if depth == 0:
                    idx += 1
                    break
            idx += 1
        else:
            raise AssertionError('Unbalanced braces in #[cfg(test)] module')
        pos = idx


def kernel_init_problems(source, name, calls, total_simd_calls=None):
    """Whether the function `name` makes exactly the (cfg, call) kernel initializations."""
    stripped = code(source)
    body = function_body(stripped, name)
    # Each pair follows a finished statement, so no further attribute applies to it.
    problems = [
        call
        for cfg, call in calls
        if not re.search(
            rf'[;}}]\n    {re.escape(cfg)}\n    (?:unsafe \{{\n        {re.escape(call)}\n    \}}|{re.escape(call)})\n',
            body,
        )
    ]
    non_test = strip_cfg_test_modules(code(source, literals=True))
    expected_total = len(calls) if total_simd_calls is None else total_simd_calls
    if non_test.count('simd::') != expected_total:
        problems.append('another use of a kernel module')
    return problems


def symbol_reader_problems(source, sizes):
    """Whether a unit calls the entropy-decoder kernels, and those with the original symbol sizes."""
    source = code(source, literals=True)
    problems = []
    kernel = r'crate::simd::msac::dav1d_msac_decode_(\w+)\('
    if [int(size) for size in re.findall(r'crate::simd::msac::dav1d_msac_decode_symbol_adapt(\d+)\(', source)] != sizes:
        problems.append('symbol sizes differ')
    # No kernel name comes from elsewhere, and no kernel is imported or bound to another name.
    other = re.sub(kernel, '', source)
    if re.search(r'\bsimd\b|symbol_adapt\d', other):
        problems.append('a kernel is used other than by a direct call')
    if re.search(r'(?<!fn )\bdav1d_msac_decode_\w+_c\b', source):
        problems.append('a scalar function is used')
    return problems


def original_symbol_sizes():
    """The symbol size of each `symbol_adapt` call in the original units, macros expanded.

    `decode_coefs` of recon_tmpl.c is common/coefs.rs. That unit reads the
    coefficients themselves, all of the 4-symbol calls, with `SymbolReader`
    and without a kernel, and has one call per size for the end-of-block bin.
    """
    decode = [int(size) for size in SYMBOL_ADAPT.findall((UPSTREAM / 'decode.c').read_text())]
    recon = (UPSTREAM / 'recon_tmpl.c').read_text()
    cases = [int(size) for size in re.findall(r'^\s*case_sz\(\s*\d+,\s*\d+,\s*(\d+),', recon, re.M)]
    classes = len(re.findall(r'^\s*DECODE_COEFS_CLASS\(TX_CLASS_\w+\);', recon, re.M))
    begin = recon.index('#define DECODE_COEFS_CLASS')
    end = recon.index('const uint16_t *scan;', begin)

    def sizes(text):
        return [size for found in SYMBOL_ADAPT.findall(text) for size in (cases if found == '##ns' else [int(found)])]
    expanded = sizes(recon[:begin]) + sizes(recon[begin:end]) * classes + sizes(recon[end:])
    hi_tok = (UPSTREAM / 'msac.c').read_text().split('dav1d_msac_decode_hi_tok_c(', 1)[1].split('\n}', 1)[0]
    first, last = expanded.index(4), len(expanded) - expanded[::-1].index(4)
    transform, bins, coefficients = expanded[:first - len(cases)], expanded[first - len(cases):first], expanded[first:last]
    if bins != cases or set(coefficients) != {4}:
        raise AssertionError('Unexpected order of the symbols in recon_tmpl.c')
    coefs = transform + [size for size, _ in groupby(cases)]
    return dict(zip(
        MSAC_UNITS,
        [decode[:4], decode[4:25], decode[25:], [], [], coefs, expanded[last:], [], sizes(hi_tok)],
    ))


class Dav1dDispatchTest(unittest.TestCase):
    def test_cpu_flags_come_from_the_native_probe(self):
        body = function_body(code((SRC / 'common/cpu.rs').read_text()), 'dav1d_init_cpu')
        self.assertEqual(body, 'fn dav1d_init_cpu() {\n'
                               '    dav1d_cpu_flags.store(crate::simd::cpu::dav1d_get_cpu_flags_native(), Relaxed);\n}\n')

    def test_every_family_calls_its_kernel_init_per_target(self):
        for family, (unit, init, arguments) in FAMILIES.items():
            dedup = SRC / f'{family}_dsp.rs'
            for bpc in (8, 16):
                source_path = dedup if dedup.exists() else SRC / f'b{bpc}/{family}_tmpl.rs'
                source = source_path.read_text()
                calls = [(cfg, f'crate::simd::{arch}::{family}::{init}_{arch}_{bpc}bpc({arguments});')
                         for arch, cfg in ARCH_CFG.items()
                         # The x86 loop-restoration kernels are not ported.
                         if (family, arch) != ('looprestoration', 'x86')]
                total_simd_calls = len(calls) * 2 if dedup.exists() else len(calls)
                with self.subTest(family=family, bpc=bpc):
                    self.assertEqual(
                        kernel_init_problems(source, f'dav1d_{unit}_dsp_init_{bpc}bpc', calls, total_simd_calls),
                        [],
                    )

    def test_changed_kernel_init_is_found(self):
        cfg, call = ARCH_CFG['arm'], 'crate::simd::arm::cdef::init(c);'
        source = f'fn init(c: C) {{\n    a = 1;\n    {cfg}\n    {call} // Kernels.\n}}\n'
        self.assertEqual(kernel_init_problems(source, 'init', [(cfg, call)]), [])
        for changed in (
            source.replace(f'    {cfg}', f'    #[cfg(debug_assertions)]\n    {cfg}'),
            source.replace(f'    {cfg}', f'    #[cfg(debug_assertions)]\n\n    // Comment.\n    {cfg}'),
            source.replace(f'    {call}', f'    #[cfg(debug_assertions)]\n    {call}'),
            source.replace(f'    {call}', f'    // {call}'),
            source.replace(f'    {cfg}\n    {call}', f'    /*\n    {cfg}\n    {call}\n    */'),
            source.replace('aarch64', 'x86_64'),
            source.replace(call, call + '\n    crate::simd::arm::cdef::other();'),
            source + '#[cfg(test)]\nmod tests {\n    fn t() { let _ = "{"; crate::simd::cpu::CPU_MASK_TEST_LOCK; }\n}\nfn after_tests() {\n    crate::simd::foo();\n}\n',
        ):
            self.assertNotEqual(changed, source)
            self.assertNotEqual(kernel_init_problems(changed, 'init', [(cfg, call)]), [], changed)
        with_tests_only = source + '#[cfg(test)]\nmod tests {\n    fn t() { let _ = "{"; crate::simd::cpu::CPU_MASK_TEST_LOCK; }\n}\n'
        self.assertEqual(kernel_init_problems(with_tests_only, 'init', [(cfg, call)]), [])

    def test_symbol_reader_uses_the_kernels_with_the_original_sizes(self):
        original = original_symbol_sizes()
        self.assertEqual({unit: len(sizes) for unit, sizes in original.items()},
                         dict(zip(MSAC_UNITS, [4, 21, 2, 0, 0, 6, 1, 0, 4])))
        for unit, sizes in original.items():
            with self.subTest(unit=unit):
                self.assertEqual(symbol_reader_problems((SRC / unit).read_text(), sizes), [])

    def test_changed_symbol_reader_is_found(self):
        call = 'crate::simd::msac::dav1d_msac_decode_symbol_adapt16(s, cdf, 10);'
        source = f'fn f() {{\n    {call}\n    log("dav1d_msac_decode_bool_c");\n}}\n'
        self.assertEqual(symbol_reader_problems(source, [16]), [])
        for changed in (
            source.replace('adapt16', 'adapt8'),
            source.replace(call, f'// {call}\n    let read = {call.split("(")[0].replace("16", "8")};\n    read(s, cdf, 10);'),
            source.replace(call, f'/* {call} */ read(s, cdf, 10);'),
            source.replace(call, f'{call}\n    dav1d_msac_decode_symbol_adapt_c (s, cdf, 10);'),
            source.replace(call, f'{call}\n    let read = dav1d_msac_decode_bool_c;'),
            'use crate::simd::msac::*;\n' + source,
            source.replace('crate::simd::msac', 'crate::common::msac'),
            source.replace('crate::simd::msac::', ''),
            source.replace('simd::msac', 'simd::arm::msac'),
        ):
            self.assertNotEqual(changed, source)
            self.assertNotEqual(symbol_reader_problems(changed, [16]), [], changed)

    def test_only_the_portable_tree_exists(self):
        """One tree serves every target and profile since issue #627."""
        self.assertEqual({path.name for path in SRC.iterdir() if path.is_dir()}, {'b16', 'b8', 'common', 'simd'})
        self.assertEqual([path.name for path in [*SRC.glob('modules-*.rs'), *CRATE.glob('TRANSLATION-*.json')]], [])

    def test_shared_units_use_no_symbol_of_one_operating_system(self):
        for path in (path for group in ('common', 'b8', 'b16') for path in sorted((SRC / group).glob('*.rs'))):
            source = path.read_text()
            for symbol in OS_SPECIFIC:
                self.assertNotIn(symbol, source, path.relative_to(CRATE))


if __name__ == '__main__':
    unittest.main()
