#!/usr/bin/env python3
"""Unit tests for tools/check_owned_sources_replay.py (issue #501, ADR 0059)."""
from __future__ import annotations

import hashlib
import json
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest

PORT_ROOT = Path(__file__).resolve().parents[2]
TOOLS_DIR = PORT_ROOT / 'tools'
sys.path.insert(0, str(TOOLS_DIR))
import check_owned_sources_replay as replay  # noqa: E402
import aom_codec_features as codec_features  # noqa: E402
import enable_dav1d_dispatch as dav1d_dispatch  # noqa: E402

PRODUCTION_SPLIT = '\n#[cfg(feature = "port-test-bridges")]'


def sha256_text(text: str) -> str:
    return hashlib.sha256(text.encode('utf-8')).hexdigest()


def unit_digests(text: str) -> tuple[str, str]:
    prod = text.split(PRODUCTION_SPLIT, 1)[0]
    return sha256_text(text), sha256_text(prod)


def git(cwd: Path, *args: str) -> str:
    proc = subprocess.run(
        ['git', *args],
        cwd=cwd,
        capture_output=True,
        text=True,
    )
    if proc.returncode != 0:
        raise AssertionError(f'git {" ".join(args)} failed:\n{proc.stderr}')
    return proc.stdout.strip()


def write_text(path: Path, text: str) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text, encoding='utf-8')


def write_json(path: Path, obj: dict) -> None:
    write_text(path, json.dumps(obj, indent=2) + '\n')


def build_fixture_repo(repo_root: Path, *, monorepo: bool = True) -> Path:
    """Create a realistic isolated Git repo with all four AVIF port manifests."""
    port = repo_root / 'codecs/libavif-rs' if monorepo else repo_root
    port.mkdir(parents=True, exist_ok=True)

    # Copy the real committed writing tools and their helper modules under tools/.
    (port / 'tools').mkdir(parents=True, exist_ok=True)
    for src_py in sorted(TOOLS_DIR.glob('*.py')):
        if src_py.name == 'optimize_aom_overheads.py':
            continue
        shutil.copy2(src_py, port / 'tools' / src_py.name)
    write_json(port / 'tools/stable_rust_edits.json', {'edits': []})

    # Include a minimal optimize_aom_overheads.py that exercises real bitfield
    # rewriting without requiring all 166 upstream libaom units.
    write_text(
        port / 'tools/optimize_aom_overheads.py',
        '''#!/usr/bin/env python3
import hashlib, json, sys
from pathlib import Path
ROOT = Path(__file__).resolve().parents[1]
EDITS = []
def main():
    manifest_path = ROOT / 'crates/aom/TRANSLATION.json'
    record = json.loads(manifest_path.read_text())
    dirty = False
    for unit in record.get('units', []):
        p = ROOT / unit['rust']
        text = p.read_text()
        new = text
        for rel, old, repl in EDITS:
            if unit['rust'] == rel and old in new:
                new = new.replace(old, repl, 1)
        if new != text:
            p.write_text(new)
            dirty = True
        full = hashlib.sha256(new.encode()).hexdigest()
        prod = hashlib.sha256(new.split('\\n#[cfg(feature = "port-test-bridges")]', 1)[0].encode()).hexdigest()
        if unit.get('rust_sha256') != full or unit.get('production_rust_sha256') != prod:
            unit['rust_sha256'] = full
            unit['production_rust_sha256'] = prod
            dirty = True
    if dirty:
        manifest_path.write_text(json.dumps(record, indent=2) + '\\n')
if __name__ == '__main__':
    main()
''',
    )

    # 1. Root libavif units + profile copy under src/profiles/linux/release/default/
    avif_rs = 'static mut availableCodecs = [\n' + codec_features.AVIF_AOM_NEW + '\n];\n'
    codec_aom_rs = (
        codec_features.DESTROY_NEW
        + codec_features.GET_NEXT_IMAGE_NEW
        + '    // decode\n}\n'
        + codec_features.ENCODE_IMAGE_NEW
        + '    // encode\n}\n'
        + codec_features.ENCODE_FINISH_NEW
        + '    // finish\n}\n'
        + 'pub unsafe extern "C" fn avifCodecCreateAOM() -> *mut avifCodec {\n'
        + codec_features.CREATE_AOM_NEW
        + '\n}\n'
    )
    read_rs = 'pub unsafe extern "C" fn avifDecoderRead() -> i32 {\n    0\n}\n'

    write_text(port / 'src/avif.rs', avif_rs)
    write_text(port / 'src/codec_aom.rs', codec_aom_rs)
    write_text(port / 'src/read.rs', read_rs)
    write_text(port / 'src/profiles/linux/release/default/avif.rs', avif_rs)
    write_text(port / 'src/profiles/linux/release/default/codec_aom.rs', codec_aom_rs)
    write_text(port / 'src/profiles/linux/release/default/read.rs', read_rs)
    write_text(port / 'src/handwritten.rs', 'pub fn helper() -> u32 { 1 }\n')

    write_json(
        port / 'TRANSLATION.json',
        {
            'translator': 'c2rust',
            'units': [
                {'source': 'upstream/libavif/src/avif.c', 'rust': 'src/avif.rs', 'rust_sha256': sha256_text(avif_rs)},
                {
                    'source': 'upstream/libavif/src/codec_aom.c',
                    'rust': 'src/codec_aom.rs',
                    'rust_sha256': sha256_text(codec_aom_rs),
                },
                {'source': 'upstream/libavif/src/read.c', 'rust': 'src/read.rs', 'rust_sha256': sha256_text(read_rs)},
            ],
        },
    )
    write_json(
        port / 'translations/root-linux-release-default.json',
        {
            'translator': 'c2rust',
            'units': [
                {
                    'source': 'upstream/libavif/src/avif.c',
                    'rust': 'src/profiles/linux/release/default/avif.rs',
                    'rust_sha256': sha256_text(avif_rs),
                },
                {
                    'source': 'upstream/libavif/src/codec_aom.c',
                    'rust': 'src/profiles/linux/release/default/codec_aom.rs',
                    'rust_sha256': sha256_text(codec_aom_rs),
                },
                {
                    'source': 'upstream/libavif/src/read.c',
                    'rust': 'src/profiles/linux/release/default/read.rs',
                    'rust_sha256': sha256_text(read_rs),
                },
            ],
        },
    )
    write_json(
        port / 'translations/codec-registry.json',
        {
            'source': 'upstream/libavif/src/avif.c',
            'raw_sha256': '0' * 64,
            'array_type': 'AvailableCodec',
            'table': 'static mut availableCodecs = [\n' + codec_features.AVIF_AOM_NEW + '\n];\n',
            'declarations': [],
        },
    )

    # 2. libaom unit + manifest + RTCD overlays
    aom_unit = (
        'pub unsafe extern "C-unwind" fn av1_encode_sample(x: i32) -> i32 {\n'
        '    x + 1\n'
        '}\n'
    )
    aom_full, aom_prod = unit_digests(aom_unit)
    write_text(port / 'crates/aom/src/libaom/av1/encoder/encoder.rs', aom_unit)
    write_json(
        port / 'crates/aom/TRANSLATION.json',
        {
            'translator': 'c2rust',
            'units': [
                {
                    'source': 'upstream/aom/av1/encoder/encoder.c',
                    'rust': 'crates/aom/src/libaom/av1/encoder/encoder.rs',
                    'rust_sha256': aom_full,
                    'production_rust_sha256': aom_prod,
                }
            ],
        },
    )
    write_text(
        port / 'crates/aom/rtcd/arm64.pl',
        '# test neon overlay\nmy %ported_neon = map { $_ => 1 } qw/\n  aom_sample_fn\n/;\n',
    )
    write_text(
        port / 'crates/aom/rtcd/x86_64.pl',
        '# test x86 overlay\nmy %ported_x86 = map { $_ => 1 } qw/\n  aom_sample_fn_sse2\n/;\n',
    )
    write_text(port / 'crates/aom/reference/one-source/macos/dispatch/config/aom_dsp_rtcd.h', '/* macos */\n')
    write_text(port / 'crates/aom/reference/one-source/linux/dispatch/config/aom_dsp_rtcd.h', '/* linux */\n')

    # 3. dav1d units + manifests + dispatch.txt (all four profiles)
    cpu_rs = dav1d_dispatch.INIT_CPU + '\n'
    cdef_8_rs = 'pub unsafe extern "C" fn dav1d_cdef_dsp_init_8bpc(c: *mut c_void) {\n    let _ = c;\n}\n'
    write_text(port / 'crates/dav1d/dispatch.txt', dav1d_dispatch.list_text([]))
    for profile_prefix, (manifest_name, _) in dav1d_dispatch.PROFILES.items():
        cpu_rel = f'crates/dav1d/src/{profile_prefix}common/cpu.rs'
        cdef_rel = f'crates/dav1d/src/{profile_prefix}b8/cdef_tmpl.rs'
        write_text(port / cpu_rel, cpu_rs)
        write_text(port / cdef_rel, cdef_8_rs)
        write_json(
            port / 'crates/dav1d' / manifest_name,
            {
                'translator': 'c2rust',
                'units': [
                    {'source': 'upstream/dav1d/src/cpu.c', 'rust': cpu_rel, 'rust_sha256': sha256_text(cpu_rs)},
                    {
                        'source': 'upstream/dav1d/src/cdef_tmpl.c',
                        'rust': cdef_rel,
                        'rust_sha256': sha256_text(cdef_8_rs),
                    },
                ],
            },
        )

    # 4. sharpyuv unit + manifest
    sharp_rs = 'pub unsafe extern "C" fn SharpYuvConvert() -> i32 { 1 }\n'
    write_text(port / 'crates/sharpyuv/src/sharpyuv.rs', sharp_rs)
    write_json(
        port / 'crates/sharpyuv/TRANSLATION.json',
        {
            'translator': 'c2rust',
            'units': [
                {
                    'source': 'upstream/libwebp/sharpyuv/sharpyuv.c',
                    'rust': 'crates/sharpyuv/src/sharpyuv.rs',
                    'rust_sha256': sha256_text(sharp_rs),
                }
            ],
        },
    )

    git(repo_root, 'init', '-q')
    git(repo_root, 'config', 'commit.gpgsign', 'false')
    git(repo_root, 'config', 'user.name', 'Test')
    git(repo_root, 'config', 'user.email', 'test@example.invalid')
    git(repo_root, 'add', '.')
    git(repo_root, 'commit', '-qm', 'base snapshot')
    return port


class OwnedSourcesReplayTest(unittest.TestCase):
    def setUp(self) -> None:
        self._tmp = tempfile.TemporaryDirectory(prefix='ferrisma-replay-test-')
        self.repo = Path(self._tmp.name)
        self.port = build_fixture_repo(self.repo, monorepo=True)
        self.base = git(self.repo, 'rev-parse', 'HEAD')

    def tearDown(self) -> None:
        self._tmp.cleanup()

    def commit_all(self, message: str) -> str:
        git(self.repo, 'add', '-A')
        git(self.repo, 'commit', '-qm', message)
        return git(self.repo, 'rev-parse', 'HEAD')

    def run_tool(self, *args: str) -> None:
        subprocess.run(
            [sys.executable, '-I', *args],
            cwd=self.port,
            check=True,
            capture_output=True,
            text=True,
        )

    def test_fast_path_when_no_translated_files_or_manifests_changed(self) -> None:
        write_text(self.port / 'src/handwritten.rs', 'pub fn helper() -> u32 { 2 }\n')
        head = self.commit_all('edit handwritten helper only')
        result = replay.verify_replay(self.port, self.base, head)
        self.assertEqual(result['status'], 'fast_path')
        self.assertEqual(result['changed_guarded'], [])
        self.assertEqual(result['ran_tools'], [])

    def test_force_replay_runs_all_tools_on_unchanged_tree_and_passes(self) -> None:
        result = replay.verify_replay(self.port, self.base, self.base, force_replay=True)
        self.assertEqual(result['status'], 'ok')
        self.assertEqual(result['mismatches'], [])
        self.assertEqual(tuple(result['ran_tools']), replay.DECLARED_TOOL_ORDER)

    def test_legitimate_stable_rust_tool_edit_replays_and_passes(self) -> None:
        write_json(
            self.port / 'tools/stable_rust_edits.json',
            {
                'edits': [
                    {
                        'file': 'crates/aom/src/libaom/av1/encoder/encoder.rs',
                        'why': 'test tool-driven edit on libaom',
                        'old': '    x + 1\n',
                        'new': '    x.wrapping_add(1)\n',
                    },
                    {
                        'file': 'src/profiles/linux/release/default/read.rs',
                        'why': 'test tool-driven edit on profile copy',
                        'old': '    0\n',
                        'new': '    0 as i32\n',
                    },
                ]
            },
        )
        self.run_tool('tools/stable_rust.py')
        head = self.commit_all('apply legitimate stable_rust_edits')
        result = replay.verify_replay(self.port, self.base, head)
        self.assertEqual(result['status'], 'ok', result['mismatches'])
        self.assertEqual(result['mismatches'], [])

    def test_legitimate_optimize_aom_overheads_edit_replays_and_passes(self) -> None:
        opt_path = self.port / 'tools/optimize_aom_overheads.py'
        opt_text = opt_path.read_text(encoding='utf-8').replace(
            'EDITS = []',
            "EDITS = [('crates/aom/src/libaom/av1/encoder/encoder.rs', 'x + 1', 'x.wrapping_add(1)')]",
        )
        write_text(opt_path, opt_text)
        self.run_tool('tools/optimize_aom_overheads.py')
        head = self.commit_all('apply legitimate overhead optimization')
        result = replay.verify_replay(self.port, self.base, head)
        self.assertEqual(result['status'], 'ok', result['mismatches'])

    def test_legitimate_dav1d_dispatch_addition_replays_and_passes(self) -> None:
        self.run_tool('tools/enable_dav1d_dispatch.py', 'cdef_8bpc_x86')
        head = self.commit_all('enable dav1d cdef 8bpc x86 dispatch')
        result = replay.verify_replay(self.port, self.base, head)
        self.assertEqual(result['status'], 'ok', result['mismatches'])

    def test_hand_edit_to_libaom_unit_fails_even_after_enable_aom_dispatch_rehash(self) -> None:
        unit = self.port / 'crates/aom/src/libaom/av1/encoder/encoder.rs'
        write_text(unit, unit.read_text(encoding='utf-8').replace('x + 1', 'x + 7'))
        self.run_tool('tools/enable_aom_dispatch.py', '--rehash')
        head = self.commit_all('hand edit libaom and rehash with enable_aom_dispatch')

        result = replay.verify_replay(self.port, self.base, head)
        self.assertEqual(result['status'], 'failed')
        joined = '\n'.join(result['mismatches'])
        self.assertIn('crates/aom/src/libaom/av1/encoder/encoder.rs', joined)
        self.assertIn('crates/aom/TRANSLATION.json', joined)

    def test_legitimate_aom_codec_features_edit_replays_and_passes(self) -> None:
        # Start a repo whose base has unguarded libavif units, then apply aom_codec_features.py.
        with tempfile.TemporaryDirectory(prefix='ferrisma-replay-features-') as tmp:
            repo = Path(tmp)
            port = build_fixture_repo(repo, monorepo=True)
            unguarded_avif = 'static mut availableCodecs = [\n' + codec_features.AVIF_AOM_OLD + '\n];\n'
            write_text(port / 'src/avif.rs', unguarded_avif)
            write_text(port / 'src/profiles/linux/release/default/avif.rs', unguarded_avif)
            reg = json.loads((port / 'translations/codec-registry.json').read_text(encoding='utf-8'))
            reg['table'] = unguarded_avif
            write_json(port / 'translations/codec-registry.json', reg)
            for manifest_rel, unit_rel in (
                ('TRANSLATION.json', 'src/avif.rs'),
                ('translations/root-linux-release-default.json', 'src/profiles/linux/release/default/avif.rs'),
            ):
                mpath = port / manifest_rel
                mdata = json.loads(mpath.read_text(encoding='utf-8'))
                for u in mdata['units']:
                    if u['rust'] == unit_rel:
                        u['rust_sha256'] = sha256_text(unguarded_avif)
                write_json(mpath, mdata)
            git(repo, 'add', '-A')
            git(repo, 'commit', '-qm', 'unguarded base')
            base = git(repo, 'rev-parse', 'HEAD')

            subprocess.run(
                [sys.executable, '-I', 'tools/aom_codec_features.py'],
                cwd=port,
                check=True,
                capture_output=True,
                text=True,
            )
            git(repo, 'add', '-A')
            git(repo, 'commit', '-qm', 'apply aom_codec_features')
            head = git(repo, 'rev-parse', 'HEAD')

            result = replay.verify_replay(port, base, head)
            self.assertEqual(result['status'], 'ok', result['mismatches'])

    def test_hand_edit_to_libaom_unit_fails_even_after_stable_rust_rehash(self) -> None:
        unit = self.port / 'crates/aom/src/libaom/av1/encoder/encoder.rs'
        write_text(unit, unit.read_text(encoding='utf-8').replace('x + 1', 'x + 2'))
        # Re-record manifest digests via stable_rust.py (issue #501 trigger).
        self.run_tool('tools/stable_rust.py')
        head = self.commit_all('hand edit libaom and rehash')

        result = replay.verify_replay(self.port, self.base, head)
        self.assertEqual(result['status'], 'failed')
        joined = '\n'.join(result['mismatches'])
        self.assertIn('crates/aom/src/libaom/av1/encoder/encoder.rs', joined)
        self.assertIn('crates/aom/TRANSLATION.json', joined)

    def test_hand_edit_to_profile_copy_fails_even_after_stable_rust_rehash(self) -> None:
        unit = self.port / 'src/profiles/linux/release/default/read.rs'
        write_text(unit, unit.read_text(encoding='utf-8').replace('0', '42'))
        self.run_tool('tools/stable_rust.py')
        head = self.commit_all('hand edit profile copy and rehash')

        result = replay.verify_replay(self.port, self.base, head)
        self.assertEqual(result['status'], 'failed')
        joined = '\n'.join(result['mismatches'])
        self.assertIn('src/profiles/linux/release/default/read.rs', joined)
        self.assertIn('translations/root-linux-release-default.json', joined)

    def test_hand_edit_to_sharpyuv_and_dav1d_fails_after_rehash(self) -> None:
        sharp = self.port / 'crates/sharpyuv/src/sharpyuv.rs'
        write_text(sharp, sharp.read_text(encoding='utf-8').replace('1', '2'))
        dav1d = self.port / 'crates/dav1d/src/b8/cdef_tmpl.rs'
        write_text(dav1d, dav1d.read_text(encoding='utf-8').replace('let _ = c;', 'let _ = c; // hand'))
        self.run_tool('tools/stable_rust.py')
        head = self.commit_all('hand edit sharpyuv and dav1d and rehash')

        result = replay.verify_replay(self.port, self.base, head)
        self.assertEqual(result['status'], 'failed')
        joined = '\n'.join(result['mismatches'])
        self.assertIn('crates/sharpyuv/src/sharpyuv.rs', joined)
        self.assertIn('crates/dav1d/src/b8/cdef_tmpl.rs', joined)

    def test_manifest_digest_tampering_without_tool_output_fails(self) -> None:
        manifest = self.port / 'crates/aom/TRANSLATION.json'
        data = json.loads(manifest.read_text(encoding='utf-8'))
        data['units'][0]['rust_sha256'] = 'f' * 64
        write_json(manifest, data)
        head = self.commit_all('tamper manifest digest')

        result = replay.verify_replay(self.port, self.base, head)
        self.assertEqual(result['status'], 'failed')
        joined = '\n'.join(result['mismatches'])
        self.assertIn('crates/aom/TRANSLATION.json', joined)
        self.assertIn('rust_sha256 mismatch', joined)

    def test_adding_manifest_unit_without_tool_reproduction_fails(self) -> None:
        extra = 'pub unsafe extern "C" fn extra() {}\n'
        write_text(self.port / 'crates/sharpyuv/src/extra.rs', extra)
        manifest = self.port / 'crates/sharpyuv/TRANSLATION.json'
        data = json.loads(manifest.read_text(encoding='utf-8'))
        data['units'].append(
            {
                'source': 'upstream/libwebp/sharpyuv/extra.c',
                'rust': 'crates/sharpyuv/src/extra.rs',
                'rust_sha256': sha256_text(extra),
            }
        )
        write_json(manifest, data)
        head = self.commit_all('add manifest unit by hand')

        result = replay.verify_replay(self.port, self.base, head)
        self.assertEqual(result['status'], 'failed')
        joined = '\n'.join(result['mismatches'])
        self.assertIn('crates/sharpyuv/src/extra.rs', joined)
        self.assertIn('unexpected unit(s) added', joined)

    def test_removing_manifest_unit_without_tool_reproduction_fails(self) -> None:
        manifest = self.port / 'TRANSLATION.json'
        data = json.loads(manifest.read_text(encoding='utf-8'))
        data['units'] = [u for u in data['units'] if u['rust'] != 'src/read.rs']
        write_json(manifest, data)
        head = self.commit_all('remove manifest unit by hand')

        result = replay.verify_replay(self.port, self.base, head)
        self.assertEqual(result['status'], 'failed')
        joined = '\n'.join(result['mismatches'])
        self.assertIn('src/read.rs', joined)
        self.assertIn('unit(s) removed', joined)

    def test_removing_aom_rtcd_overlay_entry_fails_closed(self) -> None:
        write_text(
            self.port / 'crates/aom/rtcd/arm64.pl',
            '# test neon overlay\nmy %ported_neon = map { $_ => 1 } qw/\n/;\n',
        )
        head = self.commit_all('remove rtcd entry')
        with self.assertRaises(SystemExit) as ctx:
            replay.verify_replay(self.port, self.base, head)
        self.assertIn('removed RTCD entries cannot be replayed', str(ctx.exception))

    def test_worktree_mode_catches_uncommitted_hand_edit_and_cli_exit_code(self) -> None:
        unit = self.port / 'crates/aom/src/libaom/av1/encoder/encoder.rs'
        write_text(unit, unit.read_text(encoding='utf-8').replace('x + 1', 'x + 99'))
        # Do NOT commit: default head_rev=None checks the live working tree.
        rc = replay.main(['--port-root', str(self.port), '--base', self.base])
        self.assertEqual(rc, 1)

    def test_hand_edit_to_dispatch_header_fails(self) -> None:
        header = self.port / 'crates/aom/reference/one-source/macos/dispatch/config/aom_dsp_rtcd.h'
        write_text(header, '/* tampered */\n')
        head = self.commit_all('tamper dispatch header')

        result = replay.verify_replay(self.port, self.base, head)
        self.assertEqual(result['status'], 'failed')
        joined = '\n'.join(result['mismatches'])
        self.assertIn('dispatch header mismatch', joined)
        self.assertIn('crates/aom/reference/one-source/macos/dispatch/config/aom_dsp_rtcd.h', joined)

    def test_adding_unexpected_manifest_file_fails(self) -> None:
        write_json(self.port / 'translations/extra-bogus.json', {'translator': 'c2rust', 'units': []})
        head = self.commit_all('add unexpected manifest file')

        result = replay.verify_replay(self.port, self.base, head)
        self.assertEqual(result['status'], 'failed')
        joined = '\n'.join(result['mismatches'])
        self.assertIn('unexpected manifest added', joined)
        self.assertIn('translations/extra-bogus.json', joined)

    def test_legitimate_prefix_c_abi_symbols_replays_from_no_mangle_base(self) -> None:
        with tempfile.TemporaryDirectory(prefix='ferrisma-replay-prefix-') as tmp:
            repo = Path(tmp)
            port = build_fixture_repo(repo, monorepo=True)
            unprefixed_read = (
                'extern "C" {\n'
                '    fn malloc(sz: usize) -> *mut u8;\n'
                '    fn SharpYuvConvert() -> i32;\n'
                '}\n'
                '#[no_mangle]\n'
                'pub unsafe extern "C" fn avifDecoderRead() -> i32 {\n'
                '    SharpYuvConvert()\n'
                '}\n'
            )
            unprefixed_sharp = '#[no_mangle]\npub unsafe extern "C" fn SharpYuvConvert() -> i32 { 1 }\n'
            write_text(port / 'src/read.rs', unprefixed_read)
            write_text(port / 'src/profiles/linux/release/default/read.rs', unprefixed_read)
            write_text(port / 'crates/sharpyuv/src/sharpyuv.rs', unprefixed_sharp)
            for manifest_rel, unit_rel, text in (
                ('TRANSLATION.json', 'src/read.rs', unprefixed_read),
                ('translations/root-linux-release-default.json', 'src/profiles/linux/release/default/read.rs', unprefixed_read),
                ('crates/sharpyuv/TRANSLATION.json', 'crates/sharpyuv/src/sharpyuv.rs', unprefixed_sharp),
            ):
                mpath = port / manifest_rel
                mdata = json.loads(mpath.read_text(encoding='utf-8'))
                for u in mdata['units']:
                    if u['rust'] == unit_rel:
                        u['rust_sha256'] = sha256_text(text)
                write_json(mpath, mdata)
            git(repo, 'add', '-A')
            git(repo, 'commit', '-qm', 'unprefixed no_mangle base')
            base = git(repo, 'rev-parse', 'HEAD')

            subprocess.run(
                [sys.executable, '-I', 'tools/prefix_c_abi_symbols.py'],
                cwd=port,
                check=True,
                capture_output=True,
                text=True,
            )
            git(repo, 'add', '-A')
            git(repo, 'commit', '-qm', 'apply prefix_c_abi_symbols')
            head = git(repo, 'rev-parse', 'HEAD')

            result = replay.verify_replay(port, base, head)
            self.assertEqual(result['status'], 'ok', result['mismatches'])
            self.assertIn('prefix_c_abi_symbols', result['ran_tools'])

            # Hand-editing a prefixed unit and rehashing must still fail closed.
            tampered = (port / 'src/read.rs').read_text(encoding='utf-8').replace(
                'ferrisma_avifDecoderRead',
                'custom_avifDecoderRead',
            )
            write_text(port / 'src/read.rs', tampered)
            subprocess.run(
                [sys.executable, '-I', 'tools/stable_rust.py'],
                cwd=port,
                check=True,
                capture_output=True,
                text=True,
            )
            bad_head = git(repo, 'rev-parse', 'HEAD')
            git(repo, 'add', '-A')
            git(repo, 'commit', '-qm', 'tamper prefixed export name')
            bad_head = git(repo, 'rev-parse', 'HEAD')
            bad_result = replay.verify_replay(port, base, bad_head)
            self.assertEqual(bad_result['status'], 'failed')
            self.assertIn('src/read.rs', '\n'.join(bad_result['mismatches']))

    def test_standalone_repo_layout_without_prefix_works(self) -> None:
        with tempfile.TemporaryDirectory(prefix='ferrisma-replay-standalone-') as tmp:
            standalone = Path(tmp)
            port = build_fixture_repo(standalone, monorepo=False)
            base = git(standalone, 'rev-parse', 'HEAD')
            result = replay.verify_replay(port, base, base, force_replay=True)
            self.assertEqual(result['status'], 'ok', result['mismatches'])
            self.assertEqual(result['dispatch_headers'], 2)


if __name__ == '__main__':
    unittest.main()
