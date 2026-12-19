#!/usr/bin/env python3
"""Verify single-tree owned ferrisma-libavif production layout and build proof (issue #627)."""
from pathlib import Path
import sys
import tempfile
import unittest

REPOSITORY = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(REPOSITORY / 'tools'))
import root_production as production
import root_variants


class OwnedLibavifLayout(unittest.TestCase):
    def test_retired_profile_trees_and_manifests_are_absent(self):
        self.assertFalse((REPOSITORY / 'src/profiles').exists())
        self.assertFalse((REPOSITORY / 'src/linux_profiles.rs').exists())
        self.assertFalse((REPOSITORY / 'tools/update_production_selection.py').exists())
        self.assertEqual(list((REPOSITORY / 'translations').glob('root-*.json')), [])

    def test_crate_root_includes_single_modules_tree_and_guards_linux_engines(self):
        text = (REPOSITORY / 'src/lib.rs').read_text()
        self.assertIn('\ninclude!("modules.rs");\n', text)
        self.assertNotIn('linux_profiles.rs', text)
        self.assertNotIn('profiles/linux', text)
        self.assertIn('On Linux, optional external engine features must either all be disabled or', text)

    def test_modules_selector_composes_owned_read_sample_access(self):
        text = (REPOSITORY / 'src/modules.rs').read_text()
        for owned in production.OWNED:
            self.assertIn(f'include!(concat!(env!("CARGO_MANIFEST_DIR"), "/{owned}"));', text)

    def test_expected_owned_sources_exist_for_every_admitted_variant(self):
        for variant in root_variants.LINUX_PRODUCTION:
            with self.subTest(variant=variant):
                paths = production.expected_owned_sources(variant)
                self.assertEqual(len(paths), len(root_variants.sources(variant)))
                for rel in paths:
                    self.assertTrue((REPOSITORY / rel).is_file(), f'{variant}: missing {rel}')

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
    def make_compiled(self, variant='default'):
        compiled = {
            'src/lib.rs': 'root',
            'src/modules.rs': 'selector',
            'src/platform.rs': 'platform',
            'src/read_sample_access.rs': 'owned',
            'src/safe.rs': 'safe',
        }
        for rel in sorted(production.expected_owned_sources(variant)):
            compiled[rel] = f'hash-{rel}'
        return compiled

    def test_match_owned_sources_accepts_exact_variant_and_rejects_substitutions(self):
        compiled = self.make_compiled('mini-extended-pixi')
        result = production.match_owned_sources(compiled, 'mini-extended-pixi', production.LINUX)
        self.assertEqual(result['units'], 28)
        self.assertEqual(result['selector'], 'src/modules.rs')

        # Same-count substitution: default's 28 files must NOT pass as mini-extended-pixi.
        default_compiled = self.make_compiled('default')
        self.assertEqual(len(default_compiled), len(compiled))
        with self.assertRaisesRegex(SystemExit, 'mismatched units'):
            production.match_owned_sources(default_compiled, 'mini-extended-pixi', production.LINUX)

        for bad_kind in ('missing_selector', 'missing_owned', 'retired_profile', 'wrong_count'):
            with self.subTest(bad_kind=bad_kind):
                altered = dict(compiled)
                if bad_kind == 'missing_selector':
                    del altered['src/modules.rs']
                elif bad_kind == 'missing_owned':
                    del altered['src/safe.rs']
                elif bad_kind == 'retired_profile':
                    altered.pop('src/alpha.rs')
                    altered['src/profiles/linux/release/default/alpha.rs'] = 'retired'
                else:
                    altered.pop('src/alpha.rs')
                with self.assertRaises(SystemExit):
                    production.match_owned_sources(altered, 'mini-extended-pixi', production.LINUX)

    def test_verify_owned_build_requires_explicit_libavif_c_assertions_false(self):
        proof = dict(
            package='ferrisma-libavif',
            target=production.LINUX,
            rust_profile='debug',
            debug_assertions=True,
            libavif_c_assertions=True,
            variant='default',
            artifacts={},
            compiled_sources={},
        )
        with self.assertRaisesRegex(SystemExit, 'owned production build proof differs'):
            production.verify_owned_build(proof, production.LINUX, 'debug', 'default')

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
