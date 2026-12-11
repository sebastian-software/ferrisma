#!/usr/bin/env python3
"""Unit tests for tools/prefix_c_abi_symbols.py (issue #497, ADR 0059)."""
from __future__ import annotations

import hashlib
import json
import sys
import tempfile
import unittest
from pathlib import Path

PORT_ROOT = Path(__file__).resolve().parents[2]
TOOLS_DIR = PORT_ROOT / 'tools'
sys.path.insert(0, str(TOOLS_DIR))
import prefix_c_abi_symbols as tool  # noqa: E402


def sha256_text(text: str) -> str:
    return hashlib.sha256(text.encode('utf-8')).hexdigest()


def write_text(path: Path, text: str) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text, encoding='utf-8')


def write_json(path: Path, obj: dict) -> None:
    write_text(path, json.dumps(obj, indent=2) + '\n')


class PrefixCAbiSymbolsTest(unittest.TestCase):
    def build_fixture(self, root: Path) -> None:
        avif_rs = (
            'extern "C" {\n'
            '    fn malloc(sz: usize) -> *mut u8;\n'
            '    fn aom_codec_version() -> i32;\n'
            '    fn dav1d_open(ctx: *mut u8) -> i32;\n'
            '    fn SharpYuvInit(cpu: *const u8);\n'
            '}\n'
            '#[no_mangle]\n'
            'pub unsafe extern "C" fn avifDecoderCreate() -> *mut u8 {\n'
            '    core::ptr::null_mut()\n'
            '}\n'
            '#[no_mangle]\n'
            'pub static mut avifGlobalFlag: i32 = 0;\n'
        )
        aom_rs = (
            'extern "C-unwind" {\n'
            '    fn memcpy(dst: *mut u8, src: *const u8, n: usize) -> *mut u8;\n'
            '    fn aom_v_predictor_4x4_neon(dst: *mut u8);\n'
            '    fn aom_highbd_8_mse8x8_neon(dst: *mut u8);\n'
            '    fn cfl_get_luma_subsampling_420_lbd_neon(tx: u8) -> usize;\n'
            '    fn cfl_subsample_lbd_420_4x4_neon(src: *const u8);\n'
            '    fn aom_is_corner_list_valid(p: *mut u8) -> bool;\n'
            '}\n'
            '#[no_mangle]\n'
            'pub unsafe extern "C-unwind" fn aom_codec_version() -> i32 { 1 }\n'
            '#[cfg_attr(debug_assertions, no_mangle)]\n'
            'pub unsafe extern "C-unwind" fn aom_is_corner_list_valid(_p: *mut u8) -> bool { true }\n'
            '\n#[cfg(feature = "port-test-bridges")]\n'
            '#[no_mangle]\n'
            'pub unsafe extern "C-unwind" fn port_aom_inline_round_shift(v: i64) -> i32 { v as i32 }\n'
        )
        aom_simd_neon = (
            'macro_rules! pred_fn {\n'
            '    ($name:ident, $h:literal) => {\n'
            '        #[no_mangle]\n'
            '        pub unsafe extern "C-unwind" fn $name(_dst: *mut u8) {}\n'
            '    };\n'
            '}\n'
            'pred_fn!(aom_v_predictor_4x4_neon, 4);\n'
            'macro_rules! highbd_mse_wxh_neon {\n'
            '    ($name8:ident, $name10:ident, $name12:ident, $w:literal, $h:literal) => {\n'
            '        #[no_mangle]\n'
            '        pub unsafe extern "C-unwind" fn $name8(_dst: *mut u8) {}\n'
            '        #[no_mangle]\n'
            '        pub unsafe extern "C-unwind" fn $name10(_dst: *mut u8) {}\n'
            '        #[no_mangle]\n'
            '        pub unsafe extern "C-unwind" fn $name12(_dst: *mut u8) {}\n'
            '    };\n'
            '}\n'
            'highbd_mse_wxh_neon!(aom_highbd_8_mse8x8_neon, aom_highbd_10_mse8x8_neon, aom_highbd_12_mse8x8_neon, 8, 8);\n'
            'macro_rules! cfl_subsample {\n'
            '    ($name:ident, $w:literal) => {\n'
            '        #[no_mangle]\n'
            '        pub unsafe extern "C-unwind" fn $name(_src: *const u8) {}\n'
            '    };\n'
            '}\n'
            'macro_rules! cfl_subsample_functions {\n'
            '    ($getter:ident, [$n4x4:ident]) => {\n'
            '        cfl_subsample!($n4x4, 4);\n'
            '        #[no_mangle]\n'
            '        pub unsafe extern "C-unwind" fn $getter(_tx: u8) -> usize { 0 }\n'
            '    };\n'
            '}\n'
            'cfl_subsample_functions!(cfl_get_luma_subsampling_420_lbd_neon, [cfl_subsample_lbd_420_4x4_neon]);\n'
        )
        aom_simd_x86_wrapped = (
            '#[cfg_attr(feature = "c-abi", no_mangle)]\n'
            '#[cfg_attr(\n'
            '    not(feature = "c-abi"),\n'
            '    export_name = "ferrisma_av1_cnn_convolve_no_maxpool_padding_valid_avx2"\n'
            ')]\n'
            'pub unsafe extern "C-unwind" fn av1_cnn_convolve_no_maxpool_padding_valid_avx2() {}\n'
        )
        dav1d_rs = (
            '#[no_mangle]\n'
            'pub unsafe extern "C" fn dav1d_open(_ctx: *mut u8) -> i32 { 0 }\n'
        )
        dav1d_msac = (
            '#[cfg(feature = "port-test-bridges")]\n'
            'mod bridges {\n'
            '    macro_rules! bridge {\n'
            '        ($($accessor:ident => $kernel:ident),* $(,)?) => {$(\n'
            '            #[no_mangle]\n'
            '            pub extern "C" fn $accessor() -> usize { 0 }\n'
            '        )*};\n'
            '    }\n'
            '    bridge! {\n'
            '        port_table_dav1d_msac_decode_bool_neon => dav1d_msac_decode_bool_neon,\n'
            '    }\n'
            '}\n'
        )
        sharpyuv_rs = (
            'extern "C" {\n'
            '    #[cfg_attr(sharpyuv_test_allocator, link_name = "sharp_test_malloc")]\n'
            '    fn malloc(sz: usize) -> *mut u8;\n'
            '}\n'
            '#[no_mangle]\n'
            'pub unsafe extern "C" fn SharpYuvInit(_cpu: *const u8) {}\n'
        )
        test_macro_extern = (
            'macro_rules! extern_pairs {\n'
            '    ($(($fwd:ident, $inv:ident)),*) => {\n'
            '        extern "C-unwind" {\n'
            '            $(\n'
            '                fn $fwd();\n'
            '                fn $inv();\n'
            '            )*\n'
            '            fn aom_codec_version() -> i32;\n'
            '        }\n'
            '    };\n'
            '}\n'
        )

        write_text(root / 'src/read.rs', avif_rs)
        write_text(root / 'crates/aom/src/libaom/aom.rs', aom_rs)
        write_text(root / 'crates/aom/src/simd/neon.rs', aom_simd_neon)
        write_text(root / 'crates/aom/src/simd/x86_wrapped.rs', aom_simd_x86_wrapped)
        write_text(root / 'crates/dav1d/src/common/lib.rs', dav1d_rs)
        write_text(root / 'crates/dav1d/src/simd/arm/msac.rs', dav1d_msac)
        write_text(root / 'crates/sharpyuv/src/sharpyuv.rs', sharpyuv_rs)
        write_text(root / 'crates/aom/tests/simd/macro_ext.rs', test_macro_extern)

        aom_full, aom_prod = tool.digests(aom_rs)
        write_json(
            root / 'TRANSLATION.json',
            {'units': [{'rust': 'src/read.rs', 'rust_sha256': sha256_text(avif_rs)}]},
        )
        write_json(
            root / 'crates/aom/TRANSLATION.json',
            {
                'units': [
                    {
                        'rust': 'crates/aom/src/libaom/aom.rs',
                        'rust_sha256': aom_full,
                        'production_rust_sha256': aom_prod,
                    }
                ]
            },
        )
        write_json(
            root / 'crates/dav1d/TRANSLATION.json',
            {'units': [{'rust': 'crates/dav1d/src/common/lib.rs', 'rust_sha256': sha256_text(dav1d_rs)}]},
        )
        write_json(
            root / 'crates/sharpyuv/TRANSLATION.json',
            {'units': [{'rust': 'crates/sharpyuv/src/sharpyuv.rs', 'rust_sha256': sha256_text(sharpyuv_rs)}]},
        )

    def test_apply_is_complete_idempotent_and_preserves_external_symbols(self) -> None:
        with tempfile.TemporaryDirectory(prefix='prefix-c-abi-test-') as tmp:
            root = Path(tmp)
            self.build_fixture(root)

            before_syms = tool.collect_defined_symbols(root)
            self.assertIn('avifDecoderCreate', before_syms)
            self.assertIn('avifGlobalFlag', before_syms)
            self.assertIn('aom_codec_version', before_syms)
            self.assertIn('aom_is_corner_list_valid', before_syms)
            self.assertIn('aom_v_predictor_4x4_neon', before_syms)
            self.assertIn('aom_highbd_8_mse8x8_neon', before_syms)
            self.assertIn('aom_highbd_10_mse8x8_neon', before_syms)
            self.assertIn('aom_highbd_12_mse8x8_neon', before_syms)
            self.assertIn('cfl_get_luma_subsampling_420_lbd_neon', before_syms)
            self.assertIn('cfl_subsample_lbd_420_4x4_neon', before_syms)
            self.assertIn('av1_cnn_convolve_no_maxpool_padding_valid_avx2', before_syms)
            self.assertIn('port_table_dav1d_msac_decode_bool_neon', before_syms)
            self.assertIn('port_aom_inline_round_shift', before_syms)
            self.assertNotIn('malloc', before_syms)
            self.assertNotIn('memcpy', before_syms)

            applied = tool.run(root, check=False)
            self.assertEqual(len(applied['updated_manifests']), 4)
            self.assertNotIn('crates/aom/src/simd/x86_wrapped.rs', applied['changed_files'])

            after_syms = tool.collect_defined_symbols(root)
            self.assertEqual(before_syms, after_syms)

            # Check transformed contents.
            read_text = (root / 'src/read.rs').read_text(encoding='utf-8')
            self.assertIn('#[cfg_attr(feature = "c-abi", no_mangle)]\n#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifDecoderCreate")]', read_text)
            self.assertIn('#[cfg_attr(feature = "c-abi", no_mangle)]\n#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifGlobalFlag")]', read_text)
            self.assertIn('#[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_codec_version")]\n    fn aom_codec_version', read_text)
            self.assertIn('#[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_dav1d_open")]\n    fn dav1d_open', read_text)
            self.assertIn('#[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_SharpYuvInit")]\n    fn SharpYuvInit', read_text)
            # System libc symbols must NEVER be prefixed.
            self.assertNotIn('ferrisma_malloc', read_text)
            self.assertIn('    fn malloc(sz: usize) -> *mut u8;\n', read_text)

            aom_text = (root / 'crates/aom/src/libaom/aom.rs').read_text(encoding='utf-8')
            self.assertIn('#[cfg_attr(all(debug_assertions, feature = "c-abi"), no_mangle)]', aom_text)
            self.assertIn('#[cfg_attr(all(debug_assertions, not(feature = "c-abi")), export_name = "ferrisma_aom_is_corner_list_valid")]', aom_text)
            self.assertIn('#[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_v_predictor_4x4_neon")]', aom_text)
            self.assertIn('#[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_cfl_subsample_lbd_420_4x4_neon")]', aom_text)
            self.assertNotIn('ferrisma_memcpy', aom_text)

            neon_text = (root / 'crates/aom/src/simd/neon.rs').read_text(encoding='utf-8')
            self.assertIn('export_name = concat!("ferrisma_", stringify!($name))', neon_text)
            self.assertIn('export_name = concat!("ferrisma_", stringify!($getter))', neon_text)

            macro_ext = (root / 'crates/aom/tests/simd/macro_ext.rs').read_text(encoding='utf-8')
            self.assertIn('link_name = concat!("ferrisma_", stringify!($fwd))', macro_ext)
            self.assertIn('link_name = concat!("ferrisma_", stringify!($inv))', macro_ext)
            self.assertIn('link_name = "ferrisma_aom_codec_version"', macro_ext)

            sharp_text = (root / 'crates/sharpyuv/src/sharpyuv.rs').read_text(encoding='utf-8')
            self.assertIn('link_name = "sharp_test_malloc"', sharp_text)
            self.assertNotIn('ferrisma_malloc', sharp_text)

            # Idempotency and --check pass.
            second = tool.run(root, check=False)
            self.assertEqual(second['changed_files'], [])
            self.assertEqual(second['stale_digests'], [])
            self.assertEqual(tool.main(['--port-root', str(root), '--check']), 0)

    def test_check_fails_closed_on_stray_no_mangle_or_stale_manifest(self) -> None:
        with tempfile.TemporaryDirectory(prefix='prefix-c-abi-fail-') as tmp:
            root = Path(tmp)
            self.build_fixture(root)
            tool.run(root, check=False)

            # 1. Introduce an unguarded #[no_mangle].
            extra = root / 'src/handwritten.rs'
            write_text(extra, '#[no_mangle]\npub extern "C" fn stray() {}\n')
            with self.assertRaises(SystemExit):
                tool.main(['--port-root', str(root), '--check'])
            extra.unlink()

            # 2. Tamper manifest digest.
            mpath = root / 'TRANSLATION.json'
            data = json.loads(mpath.read_text(encoding='utf-8'))
            data['units'][0]['rust_sha256'] = '0' * 64
            write_json(mpath, data)
            with self.assertRaises(SystemExit):
                tool.main(['--port-root', str(root), '--check'])


if __name__ == '__main__':
    unittest.main()
