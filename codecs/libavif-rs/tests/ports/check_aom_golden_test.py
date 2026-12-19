"""Unit tests for the fail-closed C-equivalence AOM golden gate (issue #502, ADR 0059)."""
from __future__ import annotations

import argparse
import contextlib
import copy
import io
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest import mock

TOOLS_DIR = Path(__file__).resolve().parents[2] / 'tools'
sys.path.insert(0, str(TOOLS_DIR))
import check_aom_golden as golden_mod


def _load_committed_golden() -> dict:
    return json.loads(
        (golden_mod.GOLDEN / 'release.json').read_text(encoding='utf-8')
    )


def _fake_prepare_for(golden_data: dict):
    """Return a fast stub for check_aom_golden.prepare matching golden_data['corpus']."""
    corpus = copy.deepcopy(golden_data['corpus'])

    def _prepare(work: Path):
        images = {item['name']: work / f'{item["name"]}.bmp' for item in corpus}
        return images, corpus

    return _prepare


def _fake_encode_from_map(digest_by_label: dict[str, tuple[str, int, str]]):
    """Return a fast stub for check_aom_golden.encode keyed by case label."""
    def _encode(_binary, image: Path, _output: Path, settings: dict):
        name = image.stem
        text = golden_mod.label(name, settings)
        return digest_by_label[text]

    return _encode


def _run_main(
    argv: list[str],
    golden_data: dict,
    digest_by_label: dict[str, tuple[str, int, str]],
) -> tuple[int, str, str]:
    """Execute check_aom_golden.main() in-process with stubbed corpus/encoder I/O."""
    stdout = io.StringIO()
    stderr = io.StringIO()
    exit_code = 0
    with (
        mock.patch.object(sys, 'argv', ['check_aom_golden.py', *argv]),
        mock.patch.object(golden_mod, 'prepare', side_effect=_fake_prepare_for(golden_data)),
        mock.patch.object(golden_mod, 'encode', side_effect=_fake_encode_from_map(digest_by_label)),
        contextlib.redirect_stdout(stdout),
        contextlib.redirect_stderr(stderr),
    ):
        try:
            golden_mod.main()
        except SystemExit as exc:
            code = exc.code
            if code is None:
                exit_code = 0
            elif isinstance(code, int):
                exit_code = code
            else:
                exit_code = 1
                stderr.write(f'{code}\n')
    return exit_code, stdout.getvalue(), stderr.getvalue()


class CheckAomGoldenGateTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.committed = _load_committed_golden()
        cls.all_labels = [
            golden_mod.label(item['image'], item) for item in cls.committed['cases']
        ]
        cls.rust_digests = {
            golden_mod.label(item['image'], item): (
                item['avif_sha256'],
                item['bytes'],
                'simd(neon)',
            )
            for item in cls.committed['cases']
        }
        cls.c_digests = {
            golden_mod.label(item['image'], item): (
                item['c_reference_sha256'],
                item['bytes'],
                'c',
            )
            for item in cls.committed['cases']
        }

    def test_committed_release_json_passes_rust_and_c_modes_with_empty_allowlist(self):
        self.assertEqual(len(self.committed['cases']), 68)
        self.assertTrue(golden_mod.DEFAULT_ALLOWLIST.is_file())
        self.assertEqual(golden_mod.load_allowlist(golden_mod.DEFAULT_ALLOWLIST), {})

        with tempfile.TemporaryDirectory() as tmp:
            fake_bin = Path(tmp) / 'fake_encoder'
            fake_bin.write_text('', encoding='utf-8')

            rc, out, err = _run_main(
                ['--implementation', 'rust', '--binary', str(fake_bin)],
                self.committed,
                self.rust_digests,
            )
            self.assertEqual(rc, 0, f'stdout={out}\nstderr={err}')
            self.assertIn('68 of 68 are C-confirmed', out)

            rc, out, err = _run_main(
                ['--implementation', 'c', '--binary', str(fake_bin)],
                self.committed,
                self.c_digests,
            )
            self.assertEqual(rc, 0, f'stdout={out}\nstderr={err}')
            self.assertIn('68 of 68 equal the Rust golden outputs (C-confirmed)', out)

    def test_rust_mode_fails_on_single_unconfirmed_case(self):
        with tempfile.TemporaryDirectory() as tmp:
            base = Path(tmp)
            fake_bin = base / 'fake_encoder'
            fake_bin.write_text('', encoding='utf-8')
            golden_data = copy.deepcopy(self.committed)
            target_case = golden_data['cases'][0]
            target_label = golden_mod.label(target_case['image'], target_case)
            diverging_hash = 'deadbeef' * 8
            # Simulate someone re-recording a diverging Rust output without C confirmation.
            target_case['avif_sha256'] = diverging_hash
            golden_path = base / 'release.json'
            golden_path.write_text(json.dumps(golden_data), encoding='utf-8')

            digests = dict(self.rust_digests)
            digests[target_label] = (diverging_hash, target_case['bytes'], 'simd(neon)')

            rc, out, err = _run_main(
                [
                    '--implementation', 'rust',
                    '--binary', str(fake_bin),
                    '--golden', str(golden_path),
                ],
                golden_data,
                digests,
            )
            self.assertNotEqual(rc, 0, f'expected failure on unconfirmed case; stdout={out}')
            self.assertIn(target_label, err)

    def test_rust_mode_fails_and_reports_all_cases_when_every_case_is_unconfirmed(self):
        with tempfile.TemporaryDirectory() as tmp:
            base = Path(tmp)
            fake_bin = base / 'fake_encoder'
            fake_bin.write_text('', encoding='utf-8')
            golden_data = copy.deepcopy(self.committed)
            digests = {}
            for idx, item in enumerate(golden_data['cases']):
                diverging_hash = f'{idx:064x}'
                item['avif_sha256'] = diverging_hash
                text = golden_mod.label(item['image'], item)
                digests[text] = (diverging_hash, item['bytes'], 'simd(neon)')
            golden_path = base / 'release.json'
            golden_path.write_text(json.dumps(golden_data), encoding='utf-8')

            rc, out, err = _run_main(
                [
                    '--implementation', 'rust',
                    '--binary', str(fake_bin),
                    '--golden', str(golden_path),
                ],
                golden_data,
                digests,
            )
            self.assertNotEqual(rc, 0, f'expected failure when all cases are unconfirmed; stdout={out}')
            self.assertIn('0 of 68 are C-confirmed', out)
            for text in self.all_labels:
                self.assertIn(text, err)

    def test_rust_mode_fails_on_missing_c_reference_sha256_even_if_allowlisted(self):
        with tempfile.TemporaryDirectory() as tmp:
            base = Path(tmp)
            fake_bin = base / 'fake_encoder'
            fake_bin.write_text('', encoding='utf-8')
            golden_data = copy.deepcopy(self.committed)
            target_case = golden_data['cases'][0]
            target_label = golden_mod.label(target_case['image'], target_case)
            del target_case['c_reference_sha256']
            golden_path = base / 'release.json'
            golden_path.write_text(json.dumps(golden_data), encoding='utf-8')

            # Unallowlisted: must fail.
            rc, _out, err = _run_main(
                [
                    '--implementation', 'rust',
                    '--binary', str(fake_bin),
                    '--golden', str(golden_path),
                ],
                golden_data,
                self.rust_digests,
            )
            self.assertNotEqual(rc, 0)
            self.assertIn(target_label, err)

            # Even if allowlisted: missing c_reference_sha256 is still a failure.
            allowlist_path = base / 'allowlist.txt'
            allowlist_path.write_text(
                f'{target_label} | intentional divergence still requires C reference\n',
                encoding='utf-8',
            )
            rc, _out, err = _run_main(
                [
                    '--implementation', 'rust',
                    '--binary', str(fake_bin),
                    '--golden', str(golden_path),
                    '--allowlist', str(allowlist_path),
                ],
                golden_data,
                self.rust_digests,
            )
            self.assertNotEqual(rc, 0)
            self.assertIn(target_label, err)

    def test_c_mode_fails_on_unallowlisted_differs_from_rust(self):
        with tempfile.TemporaryDirectory() as tmp:
            base = Path(tmp)
            fake_bin = base / 'fake_encoder'
            fake_bin.write_text('', encoding='utf-8')
            golden_data = copy.deepcopy(self.committed)
            target_case = golden_data['cases'][0]
            target_label = golden_mod.label(target_case['image'], target_case)
            # C matches c_reference_sha256, but Rust golden avif_sha256 diverged.
            target_case['avif_sha256'] = 'cafe0000' * 8
            golden_path = base / 'release.json'
            golden_path.write_text(json.dumps(golden_data), encoding='utf-8')

            rc, out, err = _run_main(
                [
                    '--implementation', 'c',
                    '--binary', str(fake_bin),
                    '--golden', str(golden_path),
                ],
                golden_data,
                self.c_digests,
            )
            self.assertNotEqual(rc, 0, f'expected C mode to fail on differs_from_rust; stdout={out}')
            self.assertIn(target_label, err)

    def test_c_mode_fails_when_every_case_differs_from_rust(self):
        with tempfile.TemporaryDirectory() as tmp:
            base = Path(tmp)
            fake_bin = base / 'fake_encoder'
            fake_bin.write_text('', encoding='utf-8')
            golden_data = copy.deepcopy(self.committed)
            for idx, item in enumerate(golden_data['cases']):
                item['avif_sha256'] = f'{idx + 1:064x}'
            golden_path = base / 'release.json'
            golden_path.write_text(json.dumps(golden_data), encoding='utf-8')

            rc, out, err = _run_main(
                [
                    '--implementation', 'c',
                    '--binary', str(fake_bin),
                    '--golden', str(golden_path),
                ],
                golden_data,
                self.c_digests,
            )
            self.assertNotEqual(rc, 0, f'expected C mode failure; stdout={out}')
            for text in self.all_labels:
                self.assertIn(text, err)

    def test_allowlist_permits_intentional_divergence_in_rust_and_c_modes(self):
        with tempfile.TemporaryDirectory() as tmp:
            base = Path(tmp)
            fake_bin = base / 'fake_encoder'
            fake_bin.write_text('', encoding='utf-8')
            golden_data = copy.deepcopy(self.committed)
            target_case = golden_data['cases'][0]
            target_label = golden_mod.label(target_case['image'], target_case)
            rust_hash = '1234abcd' * 8
            target_case['avif_sha256'] = rust_hash
            golden_path = base / 'release.json'
            golden_path.write_text(json.dumps(golden_data), encoding='utf-8')

            allowlist_path = base / 'allowlist.txt'
            allowlist_path.write_text(
                f'# Reviewed divergence\n{target_label} | ADR 0059 test divergence\n',
                encoding='utf-8',
            )

            rust_digests = dict(self.rust_digests)
            rust_digests[target_label] = (rust_hash, target_case['bytes'], 'simd(neon)')
            rust_report = base / 'rust-report.json'

            rc, out, err = _run_main(
                [
                    '--implementation', 'rust',
                    '--binary', str(fake_bin),
                    '--golden', str(golden_path),
                    '--allowlist', str(allowlist_path),
                    '--output', str(rust_report),
                ],
                golden_data,
                rust_digests,
            )
            self.assertEqual(rc, 0, f'stdout={out}\nstderr={err}')
            report_data = json.loads(rust_report.read_text(encoding='utf-8'))
            self.assertEqual(report_data['allowlisted_divergences'], [target_label])
            self.assertEqual(report_data['unconfirmed_failures'], [])
            self.assertEqual(report_data['stale_allowlist'], [])

            c_report = base / 'c-report.json'
            rc, out, err = _run_main(
                [
                    '--implementation', 'c',
                    '--binary', str(fake_bin),
                    '--golden', str(golden_path),
                    '--allowlist', str(allowlist_path),
                    '--output', str(c_report),
                ],
                golden_data,
                self.c_digests,
            )
            self.assertEqual(rc, 0, f'stdout={out}\nstderr={err}')
            c_report_data = json.loads(c_report.read_text(encoding='utf-8'))
            self.assertEqual(c_report_data['allowlisted_divergences'], [target_label])
            self.assertEqual(c_report_data['unallowlisted_divergences'], [])
            self.assertEqual(c_report_data['stale_allowlist'], [])

    def test_stale_allowlist_for_matching_case_fails_in_rust_and_c_modes(self):
        with tempfile.TemporaryDirectory() as tmp:
            base = Path(tmp)
            fake_bin = base / 'fake_encoder'
            fake_bin.write_text('', encoding='utf-8')
            target_label = self.all_labels[0]
            allowlist_path = base / 'allowlist.txt'
            allowlist_path.write_text(
                f'{target_label} | no longer diverging\n',
                encoding='utf-8',
            )

            for impl, digests in (('rust', self.rust_digests), ('c', self.c_digests)):
                with self.subTest(implementation=impl):
                    rc, _out, err = _run_main(
                        [
                            '--implementation', impl,
                            '--binary', str(fake_bin),
                            '--allowlist', str(allowlist_path),
                        ],
                        self.committed,
                        digests,
                    )
                    self.assertNotEqual(rc, 0)
                    self.assertIn(target_label, err)
                    self.assertIn('stale', err.lower())

    def test_stale_allowlist_for_nonexistent_case_fails_in_rust_and_c_modes(self):
        with tempfile.TemporaryDirectory() as tmp:
            base = Path(tmp)
            fake_bin = base / 'fake_encoder'
            fake_bin.write_text('', encoding='utf-8')
            bogus_label = 'nonexistent-100x100 speed=6 depth=8 420 quality=56 threads=1'
            allowlist_path = base / 'allowlist.txt'
            allowlist_path.write_text(
                f'{bogus_label} | removed case\n',
                encoding='utf-8',
            )

            for impl, digests in (('rust', self.rust_digests), ('c', self.c_digests)):
                with self.subTest(implementation=impl):
                    rc, _out, err = _run_main(
                        [
                            '--implementation', impl,
                            '--binary', str(fake_bin),
                            '--allowlist', str(allowlist_path),
                        ],
                        self.committed,
                        digests,
                    )
                    self.assertNotEqual(rc, 0)
                    self.assertIn(bogus_label, err)
                    self.assertIn('stale', err.lower())

    def test_rust_mode_still_fails_on_golden_mismatch(self):
        with tempfile.TemporaryDirectory() as tmp:
            fake_bin = Path(tmp) / 'fake_encoder'
            fake_bin.write_text('', encoding='utf-8')
            target_label = self.all_labels[0]
            digests = dict(self.rust_digests)
            digests[target_label] = ('00000000' * 8, 123, 'simd(neon)')

            rc, _out, err = _run_main(
                ['--implementation', 'rust', '--binary', str(fake_bin)],
                self.committed,
                digests,
            )
            self.assertNotEqual(rc, 0)
            self.assertIn(target_label, err)

    def test_c_mode_still_fails_on_c_reference_mismatch(self):
        with tempfile.TemporaryDirectory() as tmp:
            fake_bin = Path(tmp) / 'fake_encoder'
            fake_bin.write_text('', encoding='utf-8')
            target_label = self.all_labels[0]
            digests = dict(self.c_digests)
            digests[target_label] = ('ffffffff' * 8, 456, 'c')

            rc, _out, err = _run_main(
                ['--implementation', 'c', '--binary', str(fake_bin)],
                self.committed,
                digests,
            )
            self.assertNotEqual(rc, 0)
            self.assertIn(target_label, err)


class AllowlistParserTest(unittest.TestCase):
    def test_parses_comments_blank_lines_and_entries(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / 'allowlist.txt'
            path.write_text(
                '# comment\n'
                '\n'
                '  # indented comment\n'
                'paris-403x302 speed=6 depth=8 420 quality=56 threads=1 | ADR 0059 test reason\n',
                encoding='utf-8',
            )
            entries = golden_mod.load_allowlist(path)
            self.assertEqual(
                entries,
                {'paris-403x302 speed=6 depth=8 420 quality=56 threads=1': 'ADR 0059 test reason'},
            )

    def test_rejects_malformed_duplicate_and_missing_files(self):
        with tempfile.TemporaryDirectory() as tmp:
            base = Path(tmp)
            with self.assertRaises(golden_mod.AllowlistError):
                golden_mod.load_allowlist(base / 'missing.txt')

            bad_cases = [
                'missing-pipe-delimiter\n',
                ' | empty case label\n',
                'paris-403x302 speed=6 depth=8 420 quality=56 threads=1 |   \n',
                (
                    'paris-403x302 speed=6 depth=8 420 quality=56 threads=1 | first\n'
                    'paris-403x302 speed=6 depth=8 420 quality=56 threads=1 | duplicate\n'
                ),
            ]
            for idx, text in enumerate(bad_cases):
                with self.subTest(case=idx):
                    path = base / f'bad-{idx}.txt'
                    path.write_text(text, encoding='utf-8')
                    with self.assertRaises(golden_mod.AllowlistError):
                        golden_mod.load_allowlist(path)

    def test_cli_rejects_missing_allowlist_file(self):
        result = subprocess.run(
            [
                sys.executable,
                str(TOOLS_DIR / 'check_aom_golden.py'),
                '--allowlist',
                '/nonexistent/c-divergence-allowlist.txt',
            ],
            capture_output=True,
            text=True,
        )
        self.assertNotEqual(result.returncode, 0)
        self.assertIn('allowlist file not found', result.stderr.lower())


class HostProfileTest(unittest.TestCase):
    def test_distinguishes_glibc_and_musl_linux_profiles(self):
        with mock.patch.object(golden_mod.platform, 'system', return_value='Linux'), \
                mock.patch.object(golden_mod.platform, 'machine', return_value='x86_64'), \
                mock.patch.object(golden_mod.platform, 'libc_ver', return_value=('glibc', '2.39')):
            self.assertEqual(golden_mod.host_profile('release'), 'linux-x86_64-release')

        with mock.patch.object(golden_mod.platform, 'system', return_value='Linux'), \
                mock.patch.object(golden_mod.platform, 'machine', return_value='aarch64'), \
                mock.patch.object(golden_mod.platform, 'libc_ver', return_value=('glibc', '2.39')):
            self.assertEqual(golden_mod.host_profile('release'), 'linux-aarch64-release')

        with mock.patch.object(golden_mod.platform, 'system', return_value='Linux'), \
                mock.patch.object(golden_mod.platform, 'machine', return_value='x86_64'), \
                mock.patch.object(golden_mod.platform, 'libc_ver', return_value=('', '')), \
                mock.patch.object(
                    golden_mod,
                    'tool_version',
                    return_value='rustc 1.99.0\nhost: x86_64-unknown-linux-musl\n',
                ):
            self.assertEqual(golden_mod.host_profile('release'), 'linux-x86_64-musl-release')

        with mock.patch.object(golden_mod.platform, 'system', return_value='Linux'), \
                mock.patch.object(golden_mod.platform, 'machine', return_value='aarch64'), \
                mock.patch.object(golden_mod.platform, 'libc_ver', return_value=('', '')), \
                mock.patch.object(
                    golden_mod,
                    'tool_version',
                    return_value='rustc 1.99.0\nhost: aarch64-unknown-linux-musl\n',
                ):
            self.assertEqual(golden_mod.host_profile('release'), 'linux-aarch64-musl-release')

    def test_build_c_encoder_rejects_unknown_triple_without_explicit_references(self):
        args = argparse.Namespace(c_baseline=None, c_aom=None, c_references=None)
        with self.assertRaises(SystemExit) as ctx:
            golden_mod.build_c_encoder(args, 'linux', None)
        self.assertIn('--c-references', str(ctx.exception))

    def test_windows_host_profile_and_encoder_binary_suffix(self):
        with mock.patch.object(golden_mod.platform, 'system', return_value='Windows'), \
                mock.patch.object(golden_mod.platform, 'machine', return_value='AMD64'):
            self.assertEqual(golden_mod.host_profile('release'), 'windows-x86_64-release')
            self.assertEqual(
                golden_mod.rust_encoder_binary(Path('/tmp/target')),
                Path('/tmp/target/release/examples/encode_still.exe'),
            )
        with mock.patch.object(golden_mod.platform, 'system', return_value='Linux'):
            self.assertEqual(
                golden_mod.rust_encoder_binary(Path('/tmp/target')),
                Path('/tmp/target/release/examples/encode_still'),
            )


if __name__ == '__main__':
    unittest.main()
