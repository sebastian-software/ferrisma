"""Verify dav1d SIMD dispatch and single-tree portability invariants (ADR 0062, issue #627)."""
from pathlib import Path
import re
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / 'tools'))
import enable_dav1d_dispatch as dispatch  # noqa: E402

CRATE = dispatch.ROOT / 'crates/dav1d'
SRC = CRATE / 'src'
ARCH_CFG = {
    'arm': '#[cfg(target_arch = "aarch64")]',
    'x86': '#[cfg(target_arch = "x86_64")]',
}


class Dav1dDispatchAndPortabilityTest(unittest.TestCase):
    def test_single_portable_tree_without_profile_duplicates(self):
        for retired in (
            'release',
            'linux',
            'modules-release.rs',
            'modules-linux.rs',
            'modules-linux-release.rs',
        ):
            self.assertFalse((SRC / retired).exists(), f'retired profile path still present: {retired}')
        for retired_manifest in (
            'TRANSLATION-release.json',
            'TRANSLATION-linux.json',
            'TRANSLATION-linux-release.json',
        ):
            self.assertFalse((CRATE / retired_manifest).exists(),
                             f'retired manifest still present: {retired_manifest}')

    def test_init_cpu_reads_the_native_flags(self):
        text = (SRC / 'common/cpu.rs').read_text()
        self.assertIn(
            'dav1d_cpu_flags = crate::simd::cpu::dav1d_get_cpu_flags_native(); // dav1d-dispatch',
            text,
        )
        self.assertNotIn('dav1d_init_cpu() {}', text)

    def test_every_listed_dsp_entry_is_cfg_dispatched_in_the_single_tree(self):
        entries = dispatch.read_list()
        self.assertGreater(len(entries), 0)
        for entry in entries:
            family, bpc, arch = dispatch.parse_entry(entry)
            if family == 'msac':
                continue
            unit_name, _, _ = dispatch.FAMILIES[family]
            path = SRC / f'b{bpc}' / unit_name
            text = path.read_text()
            call = dispatch.CALLS[family].format(arch=arch, bpc=bpc)
            expected = f'    {ARCH_CFG[arch]}\n    {call} {dispatch.MARKER}'
            self.assertIn(expected, text, f'{entry} missing cfg-gated dispatch in {path}')

    def test_msac_calls_use_arch_reexport_and_match_original_symbol_sizes(self):
        size_re = re.compile(r'crate::simd::msac::dav1d_msac_decode_symbol_adapt(4|8|16)\(')
        for unit, expected_sizes in dispatch.SYMBOL_ADAPT.items():
            path = SRC / unit
            text = path.read_text()
            self.assertNotIn('crate::simd::arm::msac::', text, unit)
            self.assertNotIn('crate::simd::x86::msac::', text, unit)
            found = [int(m[1]) for m in size_re.finditer(text)]
            self.assertEqual(found, expected_sizes, unit)

    def test_symbol_adapt_sizes_are_the_original_macros(self):
        source = dispatch.ROOT / 'upstream/dav1d/src'
        if not (source / 'decode.c').exists():
            raise unittest.SkipTest('upstream/dav1d is not checked out')
        call = re.compile(r'dav1d_msac_decode_symbol_adapt(4|8|16|##ns)\(')
        decode = [int(m[1]) for m in call.finditer((source / 'decode.c').read_text())]
        self.assertEqual(decode, dispatch.SYMBOL_ADAPT['common/decode.rs'])
        recon = (source / 'recon_tmpl.c').read_text()
        cases = [int(ns) for ns in re.findall(r'^\s*case_sz\(\s*\d+,\s*\d+,\s*(\d+),', recon, re.M)]
        define = recon.index('#define DECODE_COEFS_CLASS')
        body_end = recon.index('const uint16_t *scan;', define)
        body = [int(m[1]) for m in call.finditer(recon[define:body_end])]
        classes = len(re.findall(r'^\s*DECODE_COEFS_CLASS\(TX_CLASS_\w+\);', recon, re.M))
        expanded = []
        for match in call.finditer(recon):
            if match[1] == '##ns':
                expanded += cases
            elif define <= match.start() < body_end:
                if match.start() == define + recon[define:body_end].index(match[0]):
                    expanded += body * classes
            else:
                expanded.append(int(match[1]))
        for unit in ['b8/recon_tmpl.rs', 'b16/recon_tmpl.rs']:
            self.assertEqual(expanded, dispatch.SYMBOL_ADAPT[unit], unit)
        hi_tok = (source / 'msac.c').read_text().split('dav1d_msac_decode_hi_tok_c(', 1)[1].split('\n}', 1)[0]
        self.assertEqual([int(m[1]) for m in call.finditer(hi_tok)], dispatch.SYMBOL_ADAPT['common/msac.rs'])

    def test_cli_check_passes_on_owned_tree(self):
        dispatch.check()

    def test_cli_check_rejects_incomplete_or_missing_manifest(self):
        entries = dispatch.read_list()
        with self.assertRaises(SystemExit):
            dispatch.check([e for e in entries if e != 'cdef_16bpc_arm'])
        with self.assertRaises(SystemExit):
            dispatch.check([e for e in entries if e != 'msac_arm'])
        orig_list = dispatch.LIST
        try:
            dispatch.LIST = dispatch.CRATE / 'nonexistent-dispatch.txt'
            with self.assertRaises(SystemExit):
                dispatch.check()
        finally:
            dispatch.LIST = orig_list

    def test_no_os_specific_libc_symbols_remain_in_owned_units(self):
        forbidden = (
            '__stderrp',
            '__stdoutp',
            '__error(',
            'sysctlbyname',
            'pthread_setname_np',
            'pthread_once(',
            'pub type va_list = __darwin_va_list;',
        )
        for group in ('common', 'b8', 'b16'):
            for path in sorted((SRC / group).glob('*.rs')):
                text = path.read_text()
                for token in forbidden:
                    self.assertNotIn(token, text, f'{path.relative_to(CRATE)} still references {token!r}')


if __name__ == '__main__':
    unittest.main()
