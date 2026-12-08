"""Unit tests for the patched libaom C reference tooling (issue #127, ADR 0059)."""
from __future__ import annotations

import hashlib
import json
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest

TOOLS_DIR = Path(__file__).resolve().parents[2] / 'tools'
sys.path.insert(0, str(TOOLS_DIR))
import aom_c_patches as patches_mod
import check_aom_golden as golden_mod


def _sha256_bytes(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


class PatchDiscoveryTest(unittest.TestCase):
    def test_committed_default_patches_dir_is_empty(self):
        discovered = patches_mod.discover_patches()
        self.assertEqual(discovered, [])
        self.assertEqual(patches_mod.provenance_entries(discovered), [])
        self.assertTrue((patches_mod.DEFAULT_PATCHES_DIR / 'README.md').is_file())

    def test_discovers_ordered_patches_and_hashes(self):
        with tempfile.TemporaryDirectory() as tmp:
            pdir = Path(tmp)
            (pdir / 'README.md').write_text('# docs\n', encoding='utf-8')
            p2 = pdir / '0002-second-change.patch'
            p1 = pdir / '0001-first-change.patch'
            p10 = pdir / '0010-tenth-change.patch'
            p1.write_text('--- a/a.c\n+++ b/a.c\n@@ -1 +1 @@\n-a\n+b\n', encoding='utf-8')
            p2.write_text('--- a/a.c\n+++ b/a.c\n@@ -1 +1 @@\n-b\n+c\n', encoding='utf-8')
            p10.write_text('--- a/a.c\n+++ b/a.c\n@@ -1 +1 @@\n-c\n+d\n', encoding='utf-8')

            discovered = patches_mod.discover_patches(pdir)
            self.assertEqual([p.file for p in discovered], [
                '0001-first-change.patch',
                '0002-second-change.patch',
                '0010-tenth-change.patch',
            ])
            self.assertEqual([p.sequence for p in discovered], [1, 2, 10])
            provenance = patches_mod.provenance_entries(discovered)
            self.assertEqual(provenance, [
                {'file': '0001-first-change.patch', 'sha256': _sha256_bytes(p1.read_bytes())},
                {'file': '0002-second-change.patch', 'sha256': _sha256_bytes(p2.read_bytes())},
                {'file': '0010-tenth-change.patch', 'sha256': _sha256_bytes(p10.read_bytes())},
            ])

    def test_rejects_missing_directory(self):
        with tempfile.TemporaryDirectory() as tmp:
            missing = Path(tmp) / 'does-not-exist'
            with self.assertRaises(patches_mod.PatchDiscoveryError):
                patches_mod.discover_patches(missing)

    def test_rejects_invalid_patch_filenames(self):
        for bad_name in ('unnumbered.patch', '01-two-digits.patch', '0001-UpperCase.patch', '0001-.patch'):
            with self.subTest(bad_name=bad_name):
                with tempfile.TemporaryDirectory() as tmp:
                    pdir = Path(tmp)
                    (pdir / bad_name).write_text('--- a/a.c\n+++ b/a.c\n@@ -1 +1 @@\n-a\n+b\n', encoding='utf-8')
                    with self.assertRaises(patches_mod.PatchDiscoveryError):
                        patches_mod.discover_patches(pdir)

    def test_rejects_duplicate_sequence_numbers(self):
        with tempfile.TemporaryDirectory() as tmp:
            pdir = Path(tmp)
            body = '--- a/a.c\n+++ b/a.c\n@@ -1 +1 @@\n-a\n+b\n'
            (pdir / '0001-alpha.patch').write_text(body, encoding='utf-8')
            (pdir / '0001-beta.patch').write_text(body, encoding='utf-8')
            with self.assertRaises(patches_mod.PatchDiscoveryError):
                patches_mod.discover_patches(pdir)

    def test_rejects_empty_patch_file(self):
        with tempfile.TemporaryDirectory() as tmp:
            pdir = Path(tmp)
            (pdir / '0001-empty.patch').write_text('   \n', encoding='utf-8')
            with self.assertRaises(patches_mod.PatchDiscoveryError):
                patches_mod.discover_patches(pdir)


class StagingAndApplyTest(unittest.TestCase):
    def _make_fake_upstream(self, base: Path) -> tuple[Path, Path]:
        upstream = base / 'fake-upstream'
        (upstream / 'aom').mkdir(parents=True)
        src_c = upstream / 'aom/sample.c'
        src_c.write_text(
            '/* libaom sample */\n'
            'int line_one(void) { return 1; }\n'
            'int line_two(void) { return 2; }\n'
            'int line_three(void) { return 3; }\n'
            'int line_four(void) { return 4; }\n'
            'int line_five(void) { return 5; }\n',
            encoding='utf-8',
        )
        manifest = base / 'manifest.json'
        manifest.write_text(json.dumps({
            'component': 'libaom 3.15.2 (test)',
            'revision': 'deadbeef',
            'tag': 'v3.15.2',
            'source_root': str(upstream),
            'files': {
                'aom/sample.c': _sha256_bytes(src_c.read_bytes()),
            },
        }), encoding='utf-8')
        return upstream, manifest

    def test_stage_and_apply_series_leaves_upstream_untouched(self):
        backends = [tool for tool in ('git', 'patch') if shutil.which(tool)]
        self.assertTrue(backends, 'expected at least git or patch on PATH')

        for backend in backends:
            with self.subTest(backend=backend):
                with tempfile.TemporaryDirectory() as tmp:
                    base = Path(tmp)
                    upstream, manifest = self._make_fake_upstream(base)
                    original_bytes = (upstream / 'aom/sample.c').read_bytes()

                    pdir = base / 'patches'
                    pdir.mkdir()
                    (pdir / '0001-edit-two.patch').write_text(
                        '--- a/aom/sample.c\n'
                        '+++ b/aom/sample.c\n'
                        '@@ -1,5 +1,5 @@\n'
                        ' /* libaom sample */\n'
                        ' int line_one(void) { return 1; }\n'
                        '-int line_two(void) { return 2; }\n'
                        '+int line_two(void) { return 20; }\n'
                        ' int line_three(void) { return 3; }\n'
                        ' int line_four(void) { return 4; }\n',
                        encoding='utf-8',
                    )
                    (pdir / '0002-edit-two-again.patch').write_text(
                        '--- a/aom/sample.c\n'
                        '+++ b/aom/sample.c\n'
                        '@@ -1,5 +1,5 @@\n'
                        ' /* libaom sample */\n'
                        ' int line_one(void) { return 1; }\n'
                        '-int line_two(void) { return 20; }\n'
                        '+int line_two(void) { return 200; }\n'
                        ' int line_three(void) { return 3; }\n'
                        ' int line_four(void) { return 4; }\n',
                        encoding='utf-8',
                    )

                    dest = base / 'staged'
                    staged_meta = patches_mod.stage_aom_source(dest, manifest_path=manifest, upstream_root=upstream)
                    self.assertEqual(staged_meta['file_count'], 1)

                    discovered = patches_mod.discover_patches(pdir)
                    applied = patches_mod.apply_patches(dest, discovered, tool=backend)
                    self.assertEqual(len(applied), 2)
                    self.assertEqual(applied[0]['file'], '0001-edit-two.patch')
                    self.assertEqual(applied[1]['file'], '0002-edit-two-again.patch')

                    patched_text = (dest / 'aom/sample.c').read_text(encoding='utf-8')
                    self.assertIn('return 200;', patched_text)
                    # Original upstream file must be byte-for-byte unchanged.
                    self.assertEqual((upstream / 'aom/sample.c').read_bytes(), original_bytes)

    def test_stage_rejects_modified_upstream_file_and_overlap(self):
        with tempfile.TemporaryDirectory() as tmp:
            base = Path(tmp)
            upstream, manifest = self._make_fake_upstream(base)
            # Refuses staging into upstream itself.
            with self.assertRaises(patches_mod.PatchError):
                patches_mod.stage_aom_source(upstream, manifest_path=manifest, upstream_root=upstream)
            # Tamper upstream file -> checksum verification fails.
            (upstream / 'aom/sample.c').write_text('tampered\n', encoding='utf-8')
            with self.assertRaises(patches_mod.PatchError):
                patches_mod.stage_aom_source(base / 'staged', manifest_path=manifest, upstream_root=upstream)

    def test_apply_rejects_fuzzy_and_broken_patches(self):
        backends = [tool for tool in ('git', 'patch') if shutil.which(tool)]
        for backend in backends:
            with self.subTest(backend=backend):
                with tempfile.TemporaryDirectory() as tmp:
                    base = Path(tmp)
                    upstream, manifest = self._make_fake_upstream(base)
                    dest = base / 'staged'
                    patches_mod.stage_aom_source(dest, manifest_path=manifest, upstream_root=upstream)

                    # Fuzzy patch: line 1 context mismatches, even though target line 3 matches.
                    fuzzy_dir = base / 'fuzzy'
                    fuzzy_dir.mkdir()
                    (fuzzy_dir / '0001-fuzzy.patch').write_text(
                        '--- a/aom/sample.c\n'
                        '+++ b/aom/sample.c\n'
                        '@@ -1,5 +1,5 @@\n'
                        ' /* WRONG HEADER COMMENT */\n'
                        ' int line_one(void) { return 1; }\n'
                        '-int line_two(void) { return 2; }\n'
                        '+int line_two(void) { return 99; }\n'
                        ' int line_three(void) { return 3; }\n'
                        ' int line_four(void) { return 4; }\n',
                        encoding='utf-8',
                    )
                    with self.assertRaises(patches_mod.PatchApplyError):
                        patches_mod.apply_patches(dest, patches_mod.discover_patches(fuzzy_dir), tool=backend)
                    # File remains uncorrupted.
                    self.assertIn('return 2;', (dest / 'aom/sample.c').read_text(encoding='utf-8'))

                    # Broken target file (missing file).
                    missing_dir = base / 'missing'
                    missing_dir.mkdir()
                    (missing_dir / '0001-missing-target.patch').write_text(
                        '--- a/aom/nonexistent.c\n'
                        '+++ b/aom/nonexistent.c\n'
                        '@@ -1,2 +1,2 @@\n'
                        '-old\n'
                        '+new\n',
                        encoding='utf-8',
                    )
                    with self.assertRaises(patches_mod.PatchApplyError):
                        patches_mod.apply_patches(dest, patches_mod.discover_patches(missing_dir), tool=backend)

    def test_apply_rejects_path_traversal_and_no_hunk_patches(self):
        with tempfile.TemporaryDirectory() as tmp:
            base = Path(tmp)
            upstream, manifest = self._make_fake_upstream(base)
            dest = base / 'staged'
            patches_mod.stage_aom_source(dest, manifest_path=manifest, upstream_root=upstream)

            traversal_dir = base / 'traversal'
            traversal_dir.mkdir()
            (traversal_dir / '0001-escape.patch').write_text(
                '--- a/../escape.c\n'
                '+++ b/../escape.c\n'
                '@@ -1 +1 @@\n'
                '-a\n'
                '+b\n',
                encoding='utf-8',
            )
            with self.assertRaises(patches_mod.PatchApplyError):
                patches_mod.apply_patches(dest, patches_mod.discover_patches(traversal_dir))

            no_hunk_dir = base / 'nohunk'
            no_hunk_dir.mkdir()
            (no_hunk_dir / '0001-comment-only.patch').write_text(
                'Subject: only prose, no unified diff\n',
                encoding='utf-8',
            )
            with self.assertRaises(patches_mod.PatchApplyError):
                patches_mod.apply_patches(dest, patches_mod.discover_patches(no_hunk_dir))

    def test_apply_refuses_real_upstream_directory(self):
        with self.assertRaises(patches_mod.PatchError):
            patches_mod.apply_patches(patches_mod.UPSTREAM_DIR / 'aom', [])


class GoldenDiffTest(unittest.TestCase):
    def _sample_golden(self, applied_patches=None) -> dict:
        c_ref = {
            'macos-aarch64-release': {
                'harness': 'tools/encode_still.c',
            }
        }
        if applied_patches is not None:
            c_ref['macos-aarch64-release']['applied_patches'] = applied_patches
        return {
            'c_reference': c_ref,
            'cases': [
                {
                    'image': 'paris-403x302',
                    'speed': 6,
                    'depth': 8,
                    'yuv444': False,
                    'quality': 56,
                    'threads': 1,
                    'alpha': False,
                    'bytes': 12442,
                    'avif_sha256': '1111' * 16,
                    'c_reference_sha256': '1111' * 16,
                },
                {
                    'image': 'abc-512x256',
                    'speed': 6,
                    'depth': 10,
                    'yuv444': True,
                    'quality': 60,
                    'threads': 1,
                    'alpha': True,
                    'bytes': 2000,
                    'avif_sha256': '2222' * 16,
                    'c_reference_sha256': '2222' * 16,
                },
            ],
        }

    def test_identical_goldens_with_legacy_record_without_applied_patches(self):
        expected = self._sample_golden(applied_patches=None)
        observed = [dict(case) for case in expected['cases']]
        patch_entry = {'file': '0001-noop-banner.patch', 'sha256': 'abcd' * 16}

        diff = patches_mod.compute_golden_diff(
            expected,
            observed,
            profile='macos-aarch64-release',
            implementation='c',
            observed_patches=[patch_entry],
            label_fn=golden_mod.label,
        )
        self.assertEqual(diff['unchanged_count'], 2)
        self.assertEqual(diff['changed_count'], 0)
        self.assertEqual(diff['added_count'], 0)
        self.assertEqual(diff['removed_count'], 0)
        self.assertEqual(diff['patches']['recorded'], [])
        self.assertEqual(diff['patches']['observed'], [patch_entry])
        self.assertEqual(diff['patches']['added'], [patch_entry])
        self.assertTrue(diff['patches']['changed'])

        rendered = patches_mod.format_golden_diff(diff, golden_path='crates/aom/golden/release.json')
        self.assertIn('2 unchanged, 0 changed, 0 added, 0 removed', rendered)
        self.assertIn('+ 0001-noop-banner.patch', rendered)
        self.assertIn('abcd' * 16, rendered)
        self.assertIn('(no case hash differences)', rendered)

    def test_changed_added_removed_cases_and_patch_modifications(self):
        old_patch = {'file': '0001-tune.patch', 'sha256': 'aaaa' * 16}
        removed_patch = {'file': '0002-old.patch', 'sha256': 'bbbb' * 16}
        new_patch = {'file': '0001-tune.patch', 'sha256': 'cccc' * 16}
        expected = self._sample_golden(applied_patches=[old_patch, removed_patch])

        observed = [
            {
                'image': 'paris-403x302',
                'speed': 6,
                'depth': 8,
                'yuv444': False,
                'quality': 56,
                'threads': 1,
                'alpha': False,
                'bytes': 12390,
                'avif_sha256': '9999' * 16,
            },
            {
                'image': 'kodim03-768x512',
                'speed': 6,
                'depth': 8,
                'yuv444': False,
                'quality': 56,
                'threads': 1,
                'alpha': False,
                'bytes': 19321,
                'avif_sha256': '3333' * 16,
            },
        ]

        diff = patches_mod.compute_golden_diff(
            expected,
            observed,
            profile='macos-aarch64-release',
            implementation='c',
            observed_patches=[new_patch],
            label_fn=golden_mod.label,
        )
        self.assertEqual(diff['unchanged_count'], 0)
        self.assertEqual(diff['changed_count'], 1)
        self.assertEqual(diff['added_count'], 1)
        self.assertEqual(diff['removed_count'], 1)
        self.assertEqual(diff['changed'][0]['byte_delta'], -52)
        self.assertEqual(len(diff['patches']['modified']), 1)
        self.assertEqual(len(diff['patches']['removed']), 1)

        rendered = patches_mod.format_golden_diff(diff, golden_path='crates/aom/golden/release.json')
        self.assertIn('0 unchanged, 1 changed, 1 added, 1 removed', rendered)
        self.assertIn('-52 bytes', rendered)
        self.assertIn('Changed (1):', rendered)
        self.assertIn('Added (1):', rendered)
        self.assertIn('Removed (1):', rendered)
        self.assertIn('~ 0001-tune.patch', rendered)
        self.assertIn('- 0002-old.patch', rendered)

    def test_backward_compatibility_with_committed_release_json(self):
        release_json = json.loads((patches_mod.ROOT / 'crates/aom/golden/release.json').read_text(encoding='utf-8'))
        diff = patches_mod.compute_golden_diff(
            release_json,
            release_json['cases'],
            profile='macos-aarch64-release',
            implementation='c',
            observed_patches=[],
            label_fn=golden_mod.label,
        )
        self.assertEqual(diff['unchanged_count'], len(release_json['cases']))
        self.assertEqual(diff['changed_count'], 0)
        self.assertFalse(diff['patches']['changed'])


class CliSmokeTest(unittest.TestCase):
    def test_list_cli_json_on_default_empty_dir(self):
        result = subprocess.run(
            [sys.executable, str(TOOLS_DIR / 'aom_c_patches.py'), 'list', '--json'],
            capture_output=True,
            text=True,
            check=True,
        )
        payload = json.loads(result.stdout)
        self.assertEqual(payload['applied_patches'], [])

    def test_check_aom_golden_rejects_patches_dir_with_rust(self):
        result = subprocess.run(
            [
                sys.executable,
                str(TOOLS_DIR / 'check_aom_golden.py'),
                '--implementation',
                'rust',
                '--patches-dir',
                str(patches_mod.DEFAULT_PATCHES_DIR),
            ],
            capture_output=True,
            text=True,
        )
        self.assertNotEqual(result.returncode, 0)
        self.assertIn('--patches-dir', result.stderr)


if __name__ == '__main__':
    unittest.main()
