#!/usr/bin/env python3
"""Verify single-tree owned ferrisma-libavif production layout and build proof (issue #627)."""
from pathlib import Path
import re
import sys
import tempfile
import unittest

REPOSITORY = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(REPOSITORY / 'tools'))
import root_production as production


class OwnedLibavifLayout(unittest.TestCase):
    def test_retired_profile_trees_and_manifests_are_absent(self):
        self.assertFalse((REPOSITORY / 'src/profiles').exists())
        self.assertFalse((REPOSITORY / 'src/linux_profiles.rs').exists())
        self.assertFalse((REPOSITORY / 'tools/update_production_selection.py').exists())
        self.assertFalse((REPOSITORY / 'src/variants').exists())
        self.assertFalse((REPOSITORY / 'translations').exists())

    def test_crate_root_declares_every_module_once(self):
        text = (REPOSITORY / 'src/lib.rs').read_text()
        self.assertNotIn('include!(', text)
        self.assertNotIn('linux_profiles', text)
        libyuv = (REPOSITORY / 'src/libyuv/mod.rs').read_text()
        declared = re.findall(r'^(?:pub )?mod (\w+);$', text, re.M)
        declared += [f'libyuv/{name}' for name in re.findall(r'^pub mod (\w+);$', libyuv, re.M)]
        files = {path.relative_to(REPOSITORY / 'src').with_suffix('').as_posix()
                 for path in (REPOSITORY / 'src').rglob('*.rs')} - {'lib', 'libyuv/mod'} | {'libyuv'}
        self.assertEqual(sorted(declared), sorted(files))

    def test_translation_units_name_existing_sources(self):
        units = production.translation_units()
        self.assertEqual((len(units), len(set(units.values()))), (28, 28))
        for path in [*units, *units.values()]:
            self.assertTrue((REPOSITORY / path).is_file(), path)

    def test_no_os_specific_libc_symbols_remain_in_owned_tree(self):
        forbidden = (
            '_DefaultRuneLocale',
            '__maskrune',
            '__ctype_b_loc',
            'pub type FILE = __sFILE;',
            'pub type off_t = __darwin_off_t;',
            'pub type pthread_t = __darwin_pthread_t;',
            'pub type pthread_attr_t = __darwin_pthread_attr_t;',
            'pub type time_t = __darwin_time_t;',
            '-(35 as core::ffi::c_int)',
        )
        for path in sorted((REPOSITORY / 'src').rglob('*.rs')):
            if path.name == 'safe.rs':
                continue
            text = path.read_text()
            for token in forbidden:
                self.assertNotIn(token, text, f'{path.relative_to(REPOSITORY)} still contains {token!r}')


class OwnedProductionProof(unittest.TestCase):
    def make_compiled(self):
        compiled = {
            'src/lib.rs': 'root',
            'src/boxes.rs': 'boxes',
            'src/c_api.rs': 'C entry points',
            'src/cells.rs': 'cells',
            'src/codec.rs': 'codec',
            'src/decode.rs': 'decode',
            'src/decoder.rs': 'decoder',
            'src/encoder.rs': 'encoder',
            'src/finish.rs': 'finish',
            'src/fraction.rs': 'fraction',
            'src/image.rs': 'image',
            'src/input.rs': 'input',
            'src/item_properties.rs': 'item properties',
            'src/items.rs': 'items',
            'src/libyuv/mod.rs': 'libyuv',
            'src/payloads.rs': 'payloads',
            'src/plane.rs': 'plane',
            'src/platform.rs': 'platform',
            'src/read_sample_access.rs': 'owned',
            'src/safe.rs': 'safe',
            'src/source.rs': 'source',
            'src/tiles.rs': 'tiles',
            'src/tracks.rs': 'tracks',
            'src/types.rs': 'types',
        }
        for rel in sorted(production.translation_units().values()):
            compiled[rel] = f'hash-{rel}'
        return compiled

    def test_match_owned_sources_accepts_exact_units_and_rejects_substitutions(self):
        compiled = self.make_compiled()
        result = production.match_owned_sources(compiled, production.LINUX)
        self.assertEqual(result['units'], 28)
        self.assertEqual(result['selector'], 'src/lib.rs')

        # Another file in place of a unit is rejected although the count is the same.
        substituted = dict(compiled)
        substituted['src/other/read.rs'] = substituted.pop('src/read.rs')
        with self.assertRaisesRegex(SystemExit, 'mismatched units'):
            production.match_owned_sources(substituted, production.LINUX)

        for bad_kind in ('missing_selector', 'missing_owned', 'retired_profile', 'wrong_count'):
            with self.subTest(bad_kind=bad_kind):
                altered = dict(compiled)
                if bad_kind == 'missing_selector':
                    del altered['src/lib.rs']
                elif bad_kind == 'missing_owned':
                    del altered['src/safe.rs']
                elif bad_kind == 'retired_profile':
                    altered.pop('src/alpha.rs')
                    altered['src/profiles/linux/release/default/alpha.rs'] = 'retired'
                else:
                    altered.pop('src/alpha.rs')
                with self.assertRaises(SystemExit):
                    production.match_owned_sources(altered, production.LINUX)

    def test_verify_owned_build_requires_explicit_libavif_c_assertions_false(self):
        proof = dict(
            package='ferrisma-libavif',
            target=production.LINUX,
            rust_profile='debug',
            debug_assertions=True,
            libavif_c_assertions=True,
            artifacts={},
            compiled_sources={},
        )
        with self.assertRaisesRegex(SystemExit, 'owned production build proof differs'):
            production.verify_owned_build(proof, production.LINUX, 'debug')

    def test_dep_info_names_only_sources_below_src(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory).resolve()
            for name in ['src/lib.rs', 'src/a b.rs', 'crates/aom/src/lib.rs', 'build.rs']:
                (root / name).parent.mkdir(parents=True, exist_ok=True)
                (root / name).write_text(name)
            info = root / 'libavif.d'
            info.write_text(
                f'{root}/target/libavif.a {root}/target/libavif.so: {root}/build.rs \\\n'
                f' {root}/src/lib.rs {root}/src/a\\ b.rs {root}/crates/aom/src/lib.rs\n\n'
                f'{root}/src/lib.rs:\n'
            )
            self.assertEqual(list(production.dependency_sources(info, root)), ['src/a b.rs', 'src/lib.rs'])


if __name__ == '__main__':
    unittest.main()
