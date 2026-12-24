"""The owned dav1d tree selects its kernels where the original's HAVE_ASM code does (ADR 0062)."""
from pathlib import Path
import re
import unittest

CRATE = Path(__file__).resolve().parents[2] / 'crates/dav1d'
SRC = CRATE / 'src'
UPSTREAM = CRATE.parents[1] / 'upstream/dav1d/src'
ARCH_CFG = {'arm': '#[cfg(target_arch = "aarch64")]', 'x86': '#[cfg(target_arch = "x86_64")]'}
# family -> (init function of the unit, kernel init and its arguments)
FAMILIES = {
    'cdef': ('cdef', 'cdef_dsp_init', 'c.cast()'),
    'ipred': ('intra_pred', 'intra_pred_dsp_init', 'c.cast()'),
    'itx': ('itx', 'itx_dsp_init', 'c.cast(), bpc, &raw mut all_simd'),
    'loopfilter': ('loop_filter', 'loop_filter_dsp_init', 'c.cast()'),
    'looprestoration': ('loop_restoration', 'loop_restoration_dsp_init', 'c.cast(), bpc'),
}
MSAC_UNITS = ('common/decode.rs', 'b8/recon_tmpl.rs', 'b16/recon_tmpl.rs', 'common/msac.rs')
SYMBOL_ADAPT = re.compile(r'dav1d_msac_decode_symbol_adapt(4|8|16|##ns)\(')
OS_SPECIFIC = ('__stderrp', '__stdoutp', '__error(', 'sysctlbyname', 'pthread_setname_np', 'pthread_once(',
               'pub type va_list = __darwin_va_list;')


def function_body(source, name):
    start = source.index(f'fn {name}(')
    return source[start:source.index('\n}\n', start)]


def original_symbol_sizes():
    """The symbol size of each `symbol_adapt` call in the original units, macros expanded."""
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
    return dict(zip(MSAC_UNITS, [decode, expanded, expanded, sizes(hi_tok)]))


class Dav1dDispatchTest(unittest.TestCase):
    def test_cpu_flags_come_from_the_native_probe(self):
        body = function_body((SRC / 'common/cpu.rs').read_text(), 'dav1d_init_cpu')
        self.assertIn('\n    dav1d_cpu_flags = crate::simd::cpu::dav1d_get_cpu_flags_native();', body)

    def test_every_family_calls_its_kernel_init_per_target(self):
        for family, (unit, init, arguments) in FAMILIES.items():
            for bpc in (8, 16):
                source = (SRC / f'b{bpc}/{family}_tmpl.rs').read_text()
                body = function_body(source, f'dav1d_{unit}_dsp_init_{bpc}bpc')
                expected = [
                    f'    {cfg}\n    crate::simd::{arch}::{family}::{init}_{arch}_{bpc}bpc({arguments});'
                    for arch, cfg in ARCH_CFG.items()
                    # The x86 loop-restoration kernels are not ported.
                    if (family, arch) != ('looprestoration', 'x86')
                ]
                with self.subTest(family=family, bpc=bpc):
                    for call in expected:
                        self.assertIn(call, body)
                    self.assertEqual(source.count('crate::simd::'), len(expected))

    def test_symbol_reader_uses_the_kernels_with_the_original_sizes(self):
        original = original_symbol_sizes()
        self.assertEqual({unit: len(sizes) for unit, sizes in original.items()},
                         dict(zip(MSAC_UNITS, [27, 20, 20, 4])))
        kernel = re.compile(r'crate::simd::msac::dav1d_msac_decode_symbol_adapt(4|8|16)\(')
        # A quote directly before the name is one of the assertion strings.
        scalar = re.compile(r'(?<![\w"])(?<!fn )dav1d_msac_decode_\w+_c\(')
        for unit, sizes in original.items():
            source = (SRC / unit).read_text()
            with self.subTest(unit=unit):
                self.assertEqual([int(size) for size in kernel.findall(source)], sizes)
                self.assertNotRegex(source, r'crate::simd::(?:arm|x86)::msac::')
                self.assertEqual([line for line in source.splitlines()
                                  if scalar.search(line) and '"' not in line], [])

    def test_shared_units_use_no_symbol_of_one_operating_system(self):
        for path in (path for group in ('common', 'b8', 'b16') for path in sorted((SRC / group).glob('*.rs'))):
            source = path.read_text()
            for symbol in OS_SPECIFIC:
                self.assertNotIn(symbol, source, path.relative_to(CRATE))


if __name__ == '__main__':
    unittest.main()
