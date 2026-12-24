"""Unit tests for the complete AOM header-role, macro, indirect-call, and scalar audit."""
import json
from pathlib import Path
import re
import subprocess
import sys
import tempfile
import unittest
from unittest import mock

PORT_ROOT = Path(__file__).resolve().parents[2]
TOOLS_DIR = PORT_ROOT / 'tools'
if str(TOOLS_DIR) not in sys.path:
    sys.path.insert(0, str(TOOLS_DIR))

import audit_aom_header_roles  # noqa: E402
import check_aom_oracles  # noqa: E402
import source_text  # noqa: E402


class AomHeaderRoleHelpersTest(unittest.TestCase):
    def test_strip_c_comments_preserves_lines_and_strings(self):
        source = (
            'int a = 1; // half_btf()\n'
            '/* multiline\n'
            '   prepare_coeffs_6t()\n'
            '*/\n'
            'const char *s = "// not a comment /* nope */";\n'
            'int b = clamp(a, 0, 1);\n'
        )
        stripped = audit_aom_header_roles.strip_c_comments(source)
        self.assertEqual(len(stripped.splitlines()), len(source.splitlines()))
        self.assertNotIn('half_btf', stripped)
        self.assertNotIn('prepare_coeffs_6t', stripped)
        self.assertIn('"// not a comment /* nope */"', stripped)
        self.assertIn('clamp(a, 0, 1)', stripped)

    def test_local_function_definitions_finds_test_local_helpers(self):
        cpp = (
            'static void mem_put_le16(char *const mem, unsigned int val) {\n'
            '  mem[0] = val;\n'
            '}\n'
            'uint8_t clip_pixel(int x) { return x < 0 ? 0 : x; }\n'
            'TEST(av1_fwd_txfm1d, round_shift) {\n'
            '  round_shift(1, 1);\n'
            '}\n'
        )
        found = audit_aom_header_roles.local_function_definitions(cpp)
        self.assertIn('mem_put_le16', found)
        self.assertIn('clip_pixel', found)
        self.assertNotIn('TEST', found)
        self.assertNotIn('round_shift', found)

    def test_callback_targets_must_be_libaom_functions(self):
        def targets(text):
            return audit_aom_header_roles.callback_targets(text, {'known', 'other'}, 'unit.rs')

        self.assertEqual(targets('f = Some(known); g = Some(\n    other as unsafe extern "C-unwind" fn(),\n);'), {'known', 'other'})
        self.assertEqual(targets('match r { Some(value) => return value, None => {} }\nif let Some(routine) = func {}'), set())
        for unknown in ('f = Some(missing);', 'f(Some(\n    missing,\n));', 'f = Some(missing as unsafe extern "C-unwind" fn());',
                        'f = Some(missing as extern "C-unwind" fn());',
                        'extern "C-unwind" {\n    fn missing();\n}\nstatic F: F = Some(missing);',
                        'use crate::simd::missing;\nstatic F: F = Some(missing);'):
            with self.assertRaisesRegex(SystemExit, 'unit.rs: missing'):
                targets('f = Some(known);\n' + unknown)

    def test_parse_rtcd_perl_manifest_extracts_symbols(self):
        with tempfile.TemporaryDirectory() as tmp:
            manifest = Path(tmp) / 'sample.pl'
            manifest.write_text('# comment\nmy %ported = map { $_ => 1 } qw/\n  foo_bar\n  baz_qux\n/;\n')
            self.assertEqual(
                audit_aom_header_roles.parse_rtcd_perl_manifest(manifest),
                {'foo_bar', 'baz_qux'},
            )

    def test_parse_rtcd_perl_manifest_rejects_malformed_file(self):
        with tempfile.TemporaryDirectory() as tmp:
            manifest = Path(tmp) / 'bad.pl'
            manifest.write_text('no qw block here\n')
            with self.assertRaises(SystemExit):
                audit_aom_header_roles.parse_rtcd_perl_manifest(manifest)


# The controls of `aomcx.h` whose argument type has never had a name in `aom::raw`.
UNNAMED_CONTROLS = '''
    AOME_USE_REFERENCE AOME_SET_ROI_MAP AOME_SET_ACTIVEMAP AOME_SET_SCALEMODE AOME_SET_SPATIAL_LAYER_ID
    AOME_GET_LAST_QUANTIZER AOME_GET_LAST_QUANTIZER_64 AOME_SET_NUMBER_SPATIAL_LAYERS AV1E_GET_ACTIVEMAP
    AV1E_SET_RENDER_SIZE AV1E_GET_SEQ_LEVEL_IDX AV1E_SET_ENABLE_DIST_8X8 AV1E_SET_SVC_LAYER_ID
    AV1E_SET_SVC_PARAMS AV1E_SET_SVC_REF_FRAME_CONFIG AV1E_GET_BASELINE_GF_INTERVAL
    AV1E_SET_SVC_REF_FRAME_COMP_PRED AOME_GET_LOOPFILTER_LEVEL AV1E_SET_FP_MT_UNIT_TEST
    AV1E_GET_TARGET_SEQ_LEVEL_IDX AV1E_GET_NUM_OPERATING_POINTS AV1E_GET_LUMA_CDEF_STRENGTH
    AV1E_GET_HIGH_MOTION_CONTENT_SCREEN_RTC AV1E_GET_GOP_INFO
'''.split()


class AomRawApiTest(unittest.TestCase):
    def test_control_types_follow_the_public_header(self):
        header = audit_aom_header_roles.strip_c_comments((PORT_ROOT / 'upstream/aom/aom/aomcx.h').read_text())
        rust = {'int': 'core::ffi::c_int', 'unsigned int': 'core::ffi::c_uint', 'const char *': '*const core::ffi::c_char',
                'aom_ext_part_funcs_t *': '*mut aom_ext_part_funcs_t', 'aom_rc_funcs_t *': '*mut aom_rc_funcs_t'}
        original = {name: rust.get(' '.join(kind.split()))
                    for name, kind in re.findall(r'(?m)^AOM_CTRL_USE_TYPE\(\s*(\w+)\s*,\s*([^)]*?)\s*\)', header)}
        aliases = re.findall(r'pub type aom_codec_control_type_(\w+) = ([^;]+);',
                             source_text.blank((PORT_ROOT / 'crates/aom/src/api.rs').read_text(), literals=True))
        self.assertEqual(len(aliases), 140)
        self.assertEqual(len(UNNAMED_CONTROLS), 24)
        self.assertEqual({name: kind for name, kind in original.items() if name not in UNNAMED_CONTROLS}, dict(aliases))


class AomHeaderRoleAuditContractTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.report = audit_aom_header_roles.build_audit_report(PORT_ROOT)

    def test_review_flags_and_fixture_doc_sync(self):
        self.assertTrue(self.report['direct_header_role_review_complete'])
        self.assertTrue(self.report['complete_included_template_and_indirect_role_review'])
        self.assertFalse(self.report['execution_coverage_claimed_by_this_review'])
        audit_aom_header_roles.check_fixture_and_doc_sync(PORT_ROOT)

        header_review = json.loads(
            (PORT_ROOT / 'tests/ports/fixtures/aom-header-role-review.json').read_text()
        )
        self.assertTrue(header_review['direct_header_role_review_complete'])
        self.assertTrue(header_review['complete_included_template_and_indirect_role_review'])
        self.assertFalse(header_review['execution_coverage_claimed_by_this_review'])

    def test_inline_and_included_template_counts(self):
        inline = self.report['inline_and_template_roles']
        self.assertEqual(inline['original_test_cc_inputs'], 149)
        self.assertEqual(inline['verified_included_test_headers'], 20)
        self.assertEqual(inline['direct_inline_functions'], 40)
        self.assertEqual(inline['direct_inline_bindings'], 170)
        self.assertEqual(inline['included_template_and_header_inline_functions'], 41)
        self.assertEqual(inline['included_template_and_header_static_sites'], 751)
        self.assertEqual(inline['rust_inline_bridge_subjects'], 12)
        self.assertEqual(inline['rust_inline_bridge_exports_verified_in_libaom'], 12)
        self.assertEqual(inline['indirect_references_to_production_inlines'], 0)
        self.assertEqual(inline['unreviewed_production_inlines'], 0)
        self.assertEqual(
            sorted(inline['target_guarded_harness_inlines']),
            ['x86_simd_caps', 'x87_set_double_precision'],
        )

    def test_macro_subjects_classification(self):
        macros = self.report['macro_subjects']
        self.assertEqual(macros['invoked_production_macros'], 23)
        self.assertEqual(macros['unclassified_production_macros'], 0)
        self.assertEqual(macros['category_counts']['rust_macro_subject'], 1)
        self.assertEqual(macros['category_counts']['forwarding_to_rust_inline_bridge'], 1)
        self.assertEqual(macros['category_counts']['forwarding_to_rust_codec_global'], 4)
        self.assertEqual(macros['category_counts']['native_oracle_arithmetic_macro'], 2)
        self.assertEqual(macros['category_counts']['native_fixture_or_abi_macro'], 15)

    def test_indirect_helper_calls_across_libaom(self):
        indirect = self.report['indirect_helper_calls']
        self.assertEqual(indirect['translated_libaom_units_audited'], 169)
        self.assertEqual(indirect['rtcd_function_pointers'], 633)
        self.assertEqual(indirect['rtcd_scalar_default_targets_verified'], 633)
        self.assertEqual(indirect['rtcd_aarch64_neon_targets_verified'], 631)
        self.assertEqual(indirect['rtcd_x86_64_simd_targets_verified'], 542)
        self.assertEqual(indirect['non_rtcd_function_pointer_targets_verified'], 1829)
        self.assertEqual(indirect['unresolved_indirect_codec_targets'], 0)
        self.assertEqual(indirect['rust_indirect_call_sites_total'], 631)
        self.assertEqual(
            indirect['rust_indirect_calls_rtcd_dispatch'] + indirect['rust_indirect_calls_table_or_callback'],
            indirect['rust_indirect_call_sites_total'],
        )

    def test_scalar_self_comparisons_closed(self):
        scalar = self.report['scalar_self_comparisons']
        self.assertEqual(scalar['scalar_reference_sources_total'], 36)
        self.assertEqual(scalar['registered_scalar_sources'], 20)
        self.assertEqual(scalar['zero_registration_scalar_sources'], 16)
        self.assertEqual(scalar['zero_registration_sources_with_oracle_or_golden'], 16)
        self.assertEqual(scalar['simd_guarded_lexical_scalar_sources'], 10)
        self.assertEqual(scalar['unreviewed_scalar_self_comparisons'], 0)
        self.assertEqual(scalar['check_aom_oracles_suites_total'], 24)

    def test_new_oracle_suites_match_upstream_sites_and_augmentations(self):
        aom_root = PORT_ROOT / 'upstream/aom'
        new_suites = [
            'avg-quad',
            'av1-scale',
            'comp-mask-pred',
            'frame-resize',
            'pickrst',
            'reconinter',
            'warp-affine-highbd',
        ]
        for suite_name in new_suites:
            suite = check_aom_oracles.SUITES[suite_name]
            original = (aom_root / suite['source']).read_text()
            lexemes = check_aom_oracles.tokens(original)
            oracle_sites = suite['sites']
            matched = {name: [] for name in oracle_sites}
            for idx, token in enumerate(lexemes[:-1]):
                if token[0] not in oracle_sites:
                    continue
                line = original.count('\n', 0, token.start()) + 1
                if line in oracle_sites[token[0]] and (
                    lexemes[idx + 1][0] == '(' or suite.get('identifier_oracles')
                ):
                    matched[token[0]].append(line)
            self.assertEqual(matched, oracle_sites, msg=f'Oracle sites drifted for {suite_name}')
            if suite.get('supplementary'):
                aug = check_aom_oracles.supplementary_registrations(original, suite_name, 'port_aom_reference_')
                self.assertIn('PortScalar', aug)
                for subject in suite['subjects']:
                    self.assertIn(subject, aug)

    def test_audit_detects_unclassified_macro_drift(self):
        reduced = dict(audit_aom_header_roles.MACRO_ROLES)
        reduced.pop('OD_DIVU_SMALL')
        defined = audit_aom_header_roles.collect_defined_rust_fns(PORT_ROOT / 'crates/aom/src/libaom')
        with mock.patch.object(audit_aom_header_roles, 'MACRO_ROLES', reduced):
            with self.assertRaises(SystemExit) as ctx:
                audit_aom_header_roles.audit_macro_subjects(PORT_ROOT, defined)
        self.assertIn('OD_DIVU_SMALL', str(ctx.exception))

    def test_macro_subject_must_be_exported_code(self):
        name = 'port_aom_macro_OD_DIVU_SMALL'
        source = (PORT_ROOT / 'crates/aom/src/test_macros.rs').read_text()
        self.assertTrue(audit_aom_header_roles.exports_function(source, name))
        commented = ''.join(f'// {line}\n' for line in source.splitlines())
        export = '#[cfg_attr(feature = "c-abi", no_mangle)]\n'
        for broken in (commented, f'/*\n{source}*/\n', f'/* /* */\n{source}*/\n',
                       source.replace(export, '#[cfg(test)]\n' + export),
                       source.replace(export, '#[cfg(test)]\n\n' + export),
                       source.replace(export, '#[cfg(test)]\n// A comment.\n\n' + export),
                       source.replace(export, '#[cfg(test)] // A comment.\n' + export),
                       source.replace(export, '#[cfg(any(\n    test,\n))]\n' + export),
                       source.replace(export, export + '#[cfg(test)]\n'),
                       source.replace('pub extern', '#[cfg(test)]\npub extern'),
                       '#![cfg(test)]\n' + source, source.replace(', no_mangle)', ', inline)'),
                       source.replace(f'fn {name}(', 'fn other(')):
            self.assertFalse(audit_aom_header_roles.exports_function(broken, name))

    def test_audit_detects_missing_rust_rtcd_target(self):
        defined = audit_aom_header_roles.collect_defined_rust_fns(PORT_ROOT / 'crates/aom/src/libaom')
        defined.remove('av1_apply_selfguided_restoration_c')
        with self.assertRaises(SystemExit) as ctx:
            audit_aom_header_roles.audit_indirect_calls(PORT_ROOT, defined)
        self.assertIn('av1_apply_selfguided_restoration_c', str(ctx.exception))

    def test_cli_check_modes_pass(self):
        for script in ('tools/review_aom_header_roles.py', 'tools/audit_aom_header_roles.py'):
            result = subprocess.run(
                [sys.executable, str(PORT_ROOT / script), '--check'],
                capture_output=True,
                text=True,
            )
            self.assertEqual(result.returncode, 0, msg=result.stderr or result.stdout)


if __name__ == '__main__':
    unittest.main()
