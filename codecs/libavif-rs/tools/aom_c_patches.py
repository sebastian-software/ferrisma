#!/usr/bin/env python3
"""Manage ordered C patches for the declared libaom reference (ADR 0059).

Under ADR 0059, the bit-exact reference for `crates/aom` is the pinned upstream
`libaom 3.15.2` snapshot (`upstream/aom`, verified against
`provenance/aom-source.json`) plus any upstream commits ported to Ferrisma,
applied in C. The pinned snapshot is never mutated in place: this tool stages a
fresh verified copy into an isolated temporary or work directory, applies the
ordered `NNNN-short-description.patch` series with zero fuzz, records each
patch's filename and SHA-256 digest in golden provenance, can build the
portable non-contracting C reference (`libaom.a`, `libavif_internal.a`, and
`encode_still_c`), and renders reviewable golden diffs.

    python3 tools/aom_c_patches.py list [--patches-dir DIR] [--json]
    python3 tools/aom_c_patches.py apply --dest DIR [--patches-dir DIR]
    python3 tools/aom_c_patches.py build --work-dir DIR [--patches-dir DIR]
    python3 tools/aom_c_patches.py diff --golden PATH --observed PATH
"""
from __future__ import annotations

import argparse
from dataclasses import dataclass
import hashlib
import json
import os
from pathlib import Path
import platform
import re
import shlex
import shutil
import subprocess
import sys
from typing import Callable, Sequence

ROOT = Path(__file__).resolve().parents[1]
DEFAULT_PATCHES_DIR = ROOT / 'crates/aom/patches'
AOM_SOURCE_MANIFEST = ROOT / 'provenance/aom-source.json'
UPSTREAM_DIR = ROOT / 'upstream'
PATCH_FILENAME_RE = re.compile(r'^([0-9]{4})-([a-z0-9][a-z0-9._-]*)\.patch$')
LIBRARY_UNITS = 166
RTCD_HEADERS = ['config/aom_dsp_rtcd.h', 'config/aom_scale_rtcd.h', 'config/av1_rtcd.h']
REQUIRED_AOM_CONFIG = (
    'CONFIG_AV1_ENCODER 1',
    'CONFIG_AV1_DECODER 1',
    'CONFIG_AV1_HIGHBITDEPTH 1',
    'CONFIG_MULTITHREAD 1',
    'CONFIG_DENOISE 1',
    'CONFIG_QUANT_MATRIX 1',
    'CONFIG_REALTIME_ONLY 0',
    'CONFIG_TUNE_VMAF 0',
)
SIMD_HAVE_MARKERS = ('NEON', 'SVE', 'SSE', 'AVX', 'MMX', 'VSX', 'RVV', 'ARM_CRC')


class PatchError(RuntimeError):
    """Base error for invalid patch metadata, staging, or clean application."""


class PatchDiscoveryError(PatchError):
    """Raised when a patch directory or patch filename violates the contract."""


class PatchApplyError(PatchError):
    """Raised when a patch fails strict zero-fuzz application."""


@dataclass(frozen=True)
class PatchEntry:
    """One ordered C patch discovered in a patches directory."""

    sequence: int
    file: str
    sha256: str
    path: Path

    def to_provenance(self) -> dict[str, str]:
        return {'file': self.file, 'sha256': self.sha256}


def digest_bytes(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def digest_file(path: Path) -> str:
    return digest_bytes(path.read_bytes())


def discover_patches(patches_dir: Path | None = None) -> list[PatchEntry]:
    """Discover and validate ordered `NNNN-short-description.patch` files."""
    directory = (patches_dir if patches_dir is not None else DEFAULT_PATCHES_DIR).resolve()
    if not directory.exists() or not directory.is_dir():
        raise PatchDiscoveryError(f'Patches directory does not exist: {directory}')

    entries: list[PatchEntry] = []
    seen_sequences: dict[int, str] = {}

    for child in sorted(directory.iterdir(), key=lambda p: p.name):
        name = child.name
        if not name.endswith('.patch'):
            continue
        if not child.is_file():
            raise PatchDiscoveryError(f'Patch entry is not a regular file: {child}')
        match = PATCH_FILENAME_RE.match(name)
        if match is None:
            raise PatchDiscoveryError(
                f'Invalid patch filename {name!r} in {directory}: '
                'expected NNNN-short-description.patch (4 zero-padded digits, '
                'lowercase ASCII letters/digits/./_/-)'
            )
        sequence = int(match.group(1))
        if sequence in seen_sequences:
            raise PatchDiscoveryError(
                f'Duplicate patch sequence {match.group(1)} in {directory}: '
                f'{seen_sequences[sequence]!r} and {name!r}'
            )
        raw = child.read_bytes()
        if not raw.strip():
            raise PatchDiscoveryError(f'Patch file is empty: {child}')
        seen_sequences[sequence] = name
        entries.append(
            PatchEntry(
                sequence=sequence,
                file=name,
                sha256=digest_bytes(raw),
                path=child.resolve(),
            )
        )

    entries.sort(key=lambda item: (item.sequence, item.file))
    return entries


def provenance_entries(patches: Sequence[PatchEntry]) -> list[dict[str, str]]:
    """Return the deterministic golden provenance representation of `patches`."""
    return [entry.to_provenance() for entry in patches]


def _extract_diff_target_paths(patch_text: str) -> tuple[list[str], bool]:
    """Return target paths referenced by a unified diff and whether any hunk exists."""
    paths: list[str] = []
    has_hunk = False
    for line in patch_text.splitlines():
        if line.startswith('@@ ') and ' @@' in line[3:]:
            has_hunk = True
            continue
        if line.startswith('--- ') or line.startswith('+++ '):
            raw = line[4:].split('\t', 1)[0].strip()
            if raw == '/dev/null':
                continue
            if raw.startswith(('a/', 'b/')):
                raw = raw[2:]
            paths.append(raw)
        elif line.startswith(('rename from ', 'rename to ', 'copy from ', 'copy to ')):
            paths.append(line.split(' ', 2)[2].strip())
    return paths, has_hunk


def validate_patch_content(patch_path: Path) -> None:
    """Validate that a patch contains hunks and never escapes the target tree."""
    try:
        text = patch_path.read_text(encoding='utf-8')
    except UnicodeDecodeError as error:
        raise PatchApplyError(f'Patch {patch_path.name} is not valid UTF-8: {error}') from error

    paths, has_hunk = _extract_diff_target_paths(text)
    if not has_hunk:
        raise PatchApplyError(f'Patch {patch_path.name} contains no unified diff hunks')

    for raw in paths:
        if not raw or raw.startswith('/') or '\\' in raw:
            raise PatchApplyError(f'Patch {patch_path.name} targets an invalid path: {raw!r}')
        parts = Path(raw).parts
        if '..' in parts:
            raise PatchApplyError(
                f'Patch {patch_path.name} attempts path traversal outside the source tree: {raw!r}'
            )


def _assert_not_upstream(target: Path, upstream_root: Path | None = None) -> None:
    resolved = target.resolve()
    protected = [UPSTREAM_DIR.resolve()]
    if upstream_root is not None:
        protected.append(upstream_root.resolve())
    for root in protected:
        if resolved == root or resolved.is_relative_to(root) or root.is_relative_to(resolved):
            raise PatchError(
                f'Refusing to mutate or overlap pinned upstream directory {root} using target {resolved}'
            )


def stage_aom_source(
    dest_dir: Path,
    manifest_path: Path = AOM_SOURCE_MANIFEST,
    upstream_root: Path | None = None,
) -> dict:
    """Copy the verified pinned libaom snapshot into a clean isolated directory."""
    manifest = json.loads(manifest_path.read_text(encoding='utf-8'))
    source_root = (
        upstream_root.resolve()
        if upstream_root is not None
        else (ROOT / manifest['source_root']).resolve()
    )
    dest = dest_dir.resolve()
    _assert_not_upstream(dest, source_root)

    if dest.exists():
        shutil.rmtree(dest)
    dest.mkdir(parents=True, exist_ok=True)

    files: dict[str, str] = manifest['files']
    for rel_path, expected_sha in files.items():
        src_file = source_root / rel_path
        if not src_file.is_file():
            raise PatchError(f'Pinned upstream file is missing: {src_file}')
        data = src_file.read_bytes()
        actual_sha = digest_bytes(data)
        if actual_sha != expected_sha:
            raise PatchError(
                f'Pinned upstream file differs from {manifest_path.name}: {rel_path} '
                f'(actual {actual_sha}, expected {expected_sha})'
            )
        out_file = dest / rel_path
        out_file.parent.mkdir(parents=True, exist_ok=True)
        out_file.write_bytes(data)

    return {
        'component': manifest.get('component'),
        'revision': manifest.get('revision'),
        'tag': manifest.get('tag'),
        'manifest_sha256': digest_file(manifest_path),
        'file_count': len(files),
    }


def _sanitized_git_env(source_dir: Path) -> dict[str, str]:
    """Build an environment that prevents `git apply` from discovering parent repos."""
    env = {
        key: value
        for key, value in os.environ.items()
        if key not in (
            'GIT_DIR',
            'GIT_WORK_TREE',
            'GIT_INDEX_FILE',
            'GIT_OBJECT_DIRECTORY',
            'GIT_ALTERNATE_OBJECT_DIRECTORIES',
            'GIT_COMMON_DIR',
        )
    }
    env['GIT_CEILING_DIRECTORIES'] = str(source_dir.resolve().parent)
    return env


def _apply_one_git(source_dir: Path, patch: PatchEntry) -> None:
    env = _sanitized_git_env(source_dir)
    for check_flag in (['--check'], []):
        cmd = ['git', 'apply', *check_flag, '-p1', str(patch.path)]
        result = subprocess.run(
            cmd,
            cwd=source_dir,
            env=env,
            capture_output=True,
            text=True,
        )
        if result.returncode != 0:
            phase = 'check' if check_flag else 'apply'
            detail = (result.stderr or result.stdout).strip()
            raise PatchApplyError(
                f'Failed to cleanly {phase} patch {patch.file} with git apply '
                f'(exit {result.returncode}): {detail}'
            )


def _apply_one_patch_cmd(source_dir: Path, patch: PatchEntry) -> None:
    dry_cmd = [
        'patch', '-p1', '-F', '0', '--batch', '--forward', '--dry-run', '-i', str(patch.path)
    ]
    dry = subprocess.run(dry_cmd, cwd=source_dir, capture_output=True, text=True)
    dry_combined = f'{dry.stdout}\n{dry.stderr}'
    if dry.returncode != 0 or 'fuzz' in dry_combined.lower() or 'failed' in dry_combined.lower():
        raise PatchApplyError(
            f'Failed dry-run for patch {patch.file} with patch -F 0 '
            f'(exit {dry.returncode}): {dry_combined.strip()}'
        )
    before_rej = set(source_dir.rglob('*.rej'))
    apply_cmd = [
        'patch', '-p1', '-F', '0', '--batch', '--forward', '-r', os.devnull, '-i', str(patch.path)
    ]
    applied = subprocess.run(apply_cmd, cwd=source_dir, capture_output=True, text=True)
    combined = f'{applied.stdout}\n{applied.stderr}'
    after_rej = set(source_dir.rglob('*.rej'))
    if (
        applied.returncode != 0
        or 'fuzz' in combined.lower()
        or 'failed' in combined.lower()
        or after_rej != before_rej
    ):
        raise PatchApplyError(
            f'Failed to cleanly apply patch {patch.file} with patch -F 0 '
            f'(exit {applied.returncode}): {combined.strip()}'
        )


def apply_patches(
    source_dir: Path,
    patches: Sequence[PatchEntry],
    *,
    tool: str = 'auto',
) -> list[dict[str, str]]:
    """Apply `patches` in strict order with zero fuzz onto `source_dir`."""
    resolved = source_dir.resolve()
    if not resolved.is_dir():
        raise PatchError(f'Target source directory does not exist: {resolved}')
    _assert_not_upstream(resolved)

    if tool not in ('auto', 'git', 'patch'):
        raise ValueError(f'Unsupported patch tool: {tool!r}')

    if tool == 'auto':
        backend = 'git' if shutil.which('git') else 'patch'
    else:
        backend = tool
    if shutil.which(backend) is None:
        raise PatchApplyError(f'Required patch tool {backend!r} is not installed on PATH')

    for entry in patches:
        validate_patch_content(entry.path)
        if backend == 'git':
            _apply_one_git(resolved, entry)
        else:
            _apply_one_patch_cmd(resolved, entry)

    return provenance_entries(patches)


def _tool_version(command: list[str]) -> str | None:
    try:
        return subprocess.run(command, capture_output=True, text=True, check=True).stdout.strip()
    except (OSError, subprocess.CalledProcessError):
        return None


def _evidence() -> str:
    if os.environ.get('GITHUB_RUN_ID'):
        return (
            f'{os.environ.get("GITHUB_SERVER_URL", "https://github.com")}/'
            f'{os.environ.get("GITHUB_REPOSITORY")}/actions/runs/{os.environ["GITHUB_RUN_ID"]}'
        )
    return 'local'


def _relative_or_label(path: Path, isolated_root: Path | None = None) -> str:
    resolved = path.resolve()
    if resolved.is_relative_to(ROOT):
        return str(resolved.relative_to(ROOT))
    if isolated_root is not None and resolved.is_relative_to(isolated_root.resolve()):
        return f'<isolated>/{resolved.relative_to(isolated_root.resolve())}'
    return resolved.name


def _library_unit_count(build_dir: Path) -> int:
    """Counts the units of `libaom.a`. With Ninja, checks that all of them are C."""
    ninja_file = build_dir / 'build.ninja'
    compile_db = build_dir / 'compile_commands.json'
    if ninja_file.is_file() and compile_db.is_file():
        line = next(
            row for row in ninja_file.read_text(encoding='utf-8').splitlines()
            if row.startswith('build libaom.a:')
        )
        objects = shlex.split(line.split(' |')[0])[3:]
        database = json.loads(compile_db.read_text(encoding='utf-8'))
        entries = [
            entry for entry in database
            if str((Path(entry['directory']) / entry['output']).relative_to(build_dir)) in objects
        ]
        if len(entries) != len(objects) or not all(e['file'].endswith('.c') for e in entries):
            raise PatchError('Patched libaom.a archive closure does not match C compilation database')
        return len(entries)
    # The compilation database of Make does not say which objects the archive takes.
    members = subprocess.check_output(['ar', 't', str(build_dir / 'libaom.a')], text=True)
    return sum(member.endswith('.o') for member in members.splitlines())


def _verify_libavif_upstream() -> None:
    manifest_path = ROOT / 'UPSTREAM.json'
    manifest = json.loads(manifest_path.read_text(encoding='utf-8'))
    source = ROOT / manifest.get('source_root', 'upstream/libavif')
    for rel_path, expected_sha in manifest['files'].items():
        path = source / rel_path
        if not path.is_file() or digest_file(path) != expected_sha:
            raise PatchError(f'Pinned upstream libavif file differs from UPSTREAM.json: {rel_path}')


def build_patched_c_reference(
    patches: Sequence[PatchEntry],
    work_dir: Path,
    *,
    jobs: int = 8,
    profile: str = 'release',
    tool: str = 'auto',
) -> dict:
    """Stage, patch, and compile an isolated portable C reference + encode_still_c.

    Never mutates `upstream/aom`, `upstream/libavif`, or `build/aom-native-release`.
    Returns a dictionary containing `binary`, `aom_build_dir`, `libavif_build_dir`,
    `source_dir`, `applied_patches`, and `provenance` (matching `c_reference.<profile>`
    in `crates/aom/golden/release.json`).
    """
    if profile != 'release':
        raise PatchError('The C golden reference requires the release profile')
    if jobs < 1:
        raise ValueError('jobs must be positive')

    work = work_dir.resolve()
    _assert_not_upstream(work)
    work.mkdir(parents=True, exist_ok=True)

    _verify_libavif_upstream()

    source_dir = work / 'aom-source'
    staged = stage_aom_source(source_dir)
    applied = apply_patches(source_dir, patches, tool=tool)

    aom_build = work / 'aom-build'
    if aom_build.exists():
        shutil.rmtree(aom_build)
    flags = f'-ffp-contract=off -fmacro-prefix-map={source_dir}=upstream/aom'
    aom_options = [
        '-DAOM_TARGET_CPU=generic',
        '-DCONFIG_TUNE_VMAF=0',
        '-DCMAKE_POSITION_INDEPENDENT_CODE=ON',
        '-DENABLE_DOCS=OFF',
    ]
    use_ninja = shutil.which('ninja') is not None
    cmake_aom = [
        'cmake', '-S', str(source_dir), '-B', str(aom_build),
        *(['-G', 'Ninja'] if use_ninja else []),
        '-DCMAKE_BUILD_TYPE=Release',
        '-DCMAKE_EXPORT_COMPILE_COMMANDS=ON',
        f'-DCMAKE_C_FLAGS={flags}',
        f'-DCMAKE_CXX_FLAGS={flags}',
        *aom_options,
    ]
    subprocess.run(cmake_aom, check=True)
    if use_ninja:
        subprocess.run(['ninja', '-C', str(aom_build), '-j', str(jobs), 'libaom.a'], check=True)
    else:
        subprocess.run(
            ['cmake', '--build', str(aom_build), '--target', 'aom', '--parallel', str(jobs)],
            check=True,
        )

    config_path = aom_build / 'config/aom_config.h'
    config_text = config_path.read_text(encoding='utf-8')
    for setting in REQUIRED_AOM_CONFIG:
        if f'#define {setting}\n' not in config_text:
            raise PatchError(f'Missing required portable libaom configuration: {setting}')
    have: dict[str, int] = {}
    for line in config_text.splitlines():
        if line.startswith('#define HAVE_') and any(word in line for word in SIMD_HAVE_MARKERS):
            name, value = line.split()[1:3]
            have[name] = int(value)
            if value != '0':
                raise PatchError(f'Unexpected SIMD configuration in portable C reference: {line}')

    units = _library_unit_count(aom_build)
    if not applied and units != LIBRARY_UNITS:
        raise PatchError(f'Unexpected unpatched portable source closure: {units}')

    compiler = os.environ.get('CC', 'cc')
    compiler_version = (_tool_version([compiler, '--version']) or compiler).splitlines()[0]
    libaom_archive = aom_build / 'libaom.a'
    aom_profile = {
        'reference': (
            'libaom 3.15.2 complete portable C'
            if not applied
            else f'libaom 3.15.2 complete portable C (+{len(applied)} patch(es))'
        ),
        'profile': profile,
        'simd': 'generic',
        'fp_contract': 'off',
        'have': have,
        'rtcd_headers_sha256': {
            name: digest_file(aom_build / name)
            for name in RTCD_HEADERS
            if (aom_build / name).is_file()
        },
        'archive_sha256': digest_file(libaom_archive),
        'options': aom_options,
        'c_flags': flags.replace(str(source_dir), '<source>'),
        'compiler': compiler_version,
        'library_only_reference': True,
        'library_translation_units': units,
        'config_sha256': digest_bytes(config_text.encode('utf-8')),
        'upstream_source': staged,
        'applied_patches': applied,
    }
    (aom_build / 'reference-profile.json').write_text(
        json.dumps(aom_profile, indent=2) + '\n',
        encoding='utf-8',
    )

    # Build standalone C libavif against the staged (and possibly patched) libaom.
    libavif_build = work / 'libavif-build'
    if libavif_build.exists():
        shutil.rmtree(libavif_build)
    libavif_cmake = [
        'cmake', '-S', str(ROOT / 'upstream/libavif'), '-B', str(libavif_build),
        *(['-G', 'Ninja'] if use_ninja else []),
        '-DCMAKE_BUILD_TYPE=Release',
        '-DBUILD_SHARED_LIBS=OFF',
        '-DCMAKE_C_FLAGS=-ffp-contract=off',
        '-DAVIF_CODEC_AOM=SYSTEM',
        '-DAVIF_CODEC_AOM_ENCODE=ON',
        '-DAVIF_CODEC_AOM_DECODE=ON',
        '-DAVIF_CODEC_DAV1D=OFF',
        '-DAVIF_LIBYUV=OFF',
        '-DAVIF_LIBSHARPYUV=OFF',
        '-DAVIF_LIBXML2=OFF',
        '-DAVIF_BUILD_APPS=OFF',
        '-DAVIF_BUILD_TESTS=OFF',
        '-DAVIF_BUILD_EXAMPLES=OFF',
        f'-DAOM_INCLUDE_DIR={source_dir}',
        f'-DAOM_LIBRARY={libaom_archive}',
    ]
    subprocess.run(libavif_cmake, check=True)
    subprocess.run(
        ['cmake', '--build', str(libavif_build), '--target', 'avif', '--parallel', str(jobs)],
        check=True,
    )
    libavif_archive = libavif_build / 'libavif_internal.a'
    if not libavif_archive.is_file():
        libavif_archive = libavif_build / 'libavif.a'
    if not libavif_archive.is_file():
        raise PatchError(f'Built libavif archive not found under {libavif_build}')

    binary = work / 'encode_still_c'
    subprocess.run(
        [
            compiler, '-O2', '-ffp-contract=off',
            '-I', str(ROOT / 'upstream/libavif/include'),
            str(ROOT / 'tools/encode_still.c'),
            str(libavif_archive),
            str(libaom_archive),
            '-lm', '-lpthread',
            '-o', str(binary),
        ],
        check=True,
    )

    cache = libavif_build / 'CMakeCache.txt'
    libavif_options: dict[str, str] = {}
    if cache.is_file():
        for line in cache.read_text(encoding='utf-8').splitlines():
            name = line.split(':', 1)[0]
            if name.startswith(('AVIF_CODEC_', 'AVIF_LIB')) and '-' not in name and '=' in line:
                libavif_options[name] = line.split('=', 1)[1]

    provenance = {
        'harness': 'tools/encode_still.c',
        'harness_sha256': digest_file(ROOT / 'tools/encode_still.c'),
        'archives': {
            _relative_or_label(libavif_archive, work): digest_file(libavif_archive),
            _relative_or_label(libaom_archive, work): digest_file(libaom_archive),
        },
        'libavif_options': libavif_options,
        'libaom': {
            'options': aom_options,
            'c_flags': aom_profile['c_flags'],
            'compiler': compiler_version,
            'config_sha256': aom_profile['config_sha256'],
        },
        'applied_patches': applied,
        'compiler': compiler_version,
        'host': {'system': platform.platform(), 'machine': platform.machine()},
        'evidence': _evidence(),
    }

    return {
        'binary': binary,
        'source_dir': source_dir,
        'aom_build_dir': aom_build,
        'libavif_build_dir': libavif_build,
        'applied_patches': applied,
        'provenance': provenance,
    }


def default_case_label(name: str, settings: dict) -> str:
    alpha_quality = (
        f' alpha-quality={settings["alpha_quality"]}' if 'alpha_quality' in settings else ''
    )
    return (
        f'{name} speed={settings["speed"]} depth={settings["depth"]} '
        f'{"444" if settings["yuv444"] else "420"} quality={settings["quality"]} '
        f'threads={settings["threads"]}{" alpha" if settings["alpha"] else ""}{alpha_quality}'
    )


def compute_patch_provenance_diff(
    recorded_patches: Sequence[dict[str, str]],
    observed_patches: Sequence[dict[str, str]],
) -> dict:
    """Compare recorded vs observed `applied_patches` provenance lists."""
    recorded_list = [dict(file=item['file'], sha256=item['sha256']) for item in recorded_patches]
    observed_list = [dict(file=item['file'], sha256=item['sha256']) for item in observed_patches]

    recorded_by_file = {item['file']: item['sha256'] for item in recorded_list}
    observed_by_file = {item['file']: item['sha256'] for item in observed_list}

    added = [item for item in observed_list if item['file'] not in recorded_by_file]
    removed = [item for item in recorded_list if item['file'] not in observed_by_file]
    modified = [
        {
            'file': item['file'],
            'old_sha256': recorded_by_file[item['file']],
            'new_sha256': item['sha256'],
        }
        for item in observed_list
        if item['file'] in recorded_by_file and recorded_by_file[item['file']] != item['sha256']
    ]
    reordered = (
        not added
        and not removed
        and not modified
        and recorded_list != observed_list
    )

    return {
        'recorded': recorded_list,
        'observed': observed_list,
        'added': added,
        'removed': removed,
        'modified': modified,
        'reordered': reordered,
        'changed': recorded_list != observed_list,
    }


def compute_golden_diff(
    expected_record: dict | None,
    observed_cases: Sequence[dict],
    *,
    profile: str,
    implementation: str = 'c',
    observed_patches: Sequence[dict[str, str]] | None = None,
    label_fn: Callable[[str, dict], str] = default_case_label,
) -> dict:
    """Compute a structured reviewable diff between recorded and observed goldens."""
    recorded_cases = (expected_record or {}).get('cases', [])
    recorded_by_label = {label_fn(item['image'], item): item for item in recorded_cases}
    observed_by_label = {label_fn(item['image'], item): item for item in observed_cases}

    unchanged: list[str] = []
    changed: list[dict] = []
    added: list[dict] = []
    removed: list[dict] = []

    for item in observed_cases:
        case_label = label_fn(item['image'], item)
        want = recorded_by_label.get(case_label)
        if want is None:
            added.append({
                'label': case_label,
                'new_sha256': item['avif_sha256'],
                'new_bytes': item.get('bytes'),
            })
            continue
        target_sha = (
            want.get('c_reference_sha256', want['avif_sha256'])
            if implementation == 'c'
            else want['avif_sha256']
        )
        if item['avif_sha256'] == target_sha:
            unchanged.append(case_label)
        else:
            old_bytes = want.get('bytes')
            new_bytes = item.get('bytes')
            byte_delta = (
                new_bytes - old_bytes
                if isinstance(old_bytes, int) and isinstance(new_bytes, int)
                else None
            )
            entry = {
                'label': case_label,
                'old_sha256': target_sha,
                'new_sha256': item['avif_sha256'],
                'old_bytes': old_bytes,
                'new_bytes': new_bytes,
                'byte_delta': byte_delta,
            }
            if implementation == 'c':
                entry['rust_sha256'] = want.get('avif_sha256')
            changed.append(entry)

    for item in recorded_cases:
        case_label = label_fn(item['image'], item)
        if case_label not in observed_by_label:
            target_sha = (
                item.get('c_reference_sha256', item['avif_sha256'])
                if implementation == 'c'
                else item['avif_sha256']
            )
            removed.append({
                'label': case_label,
                'old_sha256': target_sha,
                'old_bytes': item.get('bytes'),
            })

    recorded_patches = (
        (expected_record or {})
        .get('c_reference', {})
        .get(profile, {})
        .get('applied_patches', [])
    )
    patch_diff = compute_patch_provenance_diff(
        recorded_patches,
        recorded_patches if observed_patches is None else observed_patches,
    )

    return {
        'profile': profile,
        'implementation': implementation,
        'total_recorded': len(recorded_cases),
        'total_observed': len(observed_cases),
        'unchanged_count': len(unchanged),
        'changed_count': len(changed),
        'added_count': len(added),
        'removed_count': len(removed),
        'unchanged': unchanged,
        'changed': changed,
        'added': added,
        'removed': removed,
        'patches': patch_diff,
    }


def format_golden_diff(diff: dict, *, golden_path: str | Path | None = None) -> str:
    """Format a `compute_golden_diff` result as human-reviewable text."""
    lines = ['=== Golden Diff Summary ===']
    if golden_path is not None:
        lines.append(f'Golden file: {golden_path}')
    lines.append(f'Profile: {diff["profile"]} (implementation: {diff["implementation"]})')
    lines.append(
        f'Cases: {diff["total_observed"]} observed / {diff["total_recorded"]} recorded — '
        f'{diff["unchanged_count"]} unchanged, {diff["changed_count"]} changed, '
        f'{diff["added_count"]} added, {diff["removed_count"]} removed'
    )

    patches = diff['patches']
    lines.append('')
    lines.append('--- Patch Provenance ---')
    lines.append(f'Recorded patches ({len(patches["recorded"])}):')
    if patches['recorded']:
        for item in patches['recorded']:
            lines.append(f'  = {item["file"]}  sha256={item["sha256"]}')
    else:
        lines.append('  (none; unmodified libaom 3.15.2)')

    lines.append(f'Observed patches ({len(patches["observed"])}):')
    if patches['observed']:
        for item in patches['observed']:
            lines.append(f'  * {item["file"]}  sha256={item["sha256"]}')
    else:
        lines.append('  (none; unmodified libaom 3.15.2)')

    if patches['changed']:
        lines.append('Patch changes:')
        for item in patches['added']:
            lines.append(f'  + {item["file"]}  sha256={item["sha256"]}')
        for item in patches['removed']:
            lines.append(f'  - {item["file"]}  sha256={item["sha256"]}')
        for item in patches['modified']:
            lines.append(
                f'  ~ {item["file"]}  old={item["old_sha256"]} -> new={item["new_sha256"]}'
            )
        if patches['reordered']:
            lines.append('  ! patch application order changed')
    else:
        lines.append('Patch changes: (none)')

    lines.append('')
    lines.append('--- Case Differences ---')
    if not diff['changed'] and not diff['added'] and not diff['removed']:
        lines.append('(no case hash differences)')
    else:
        if diff['changed']:
            lines.append(f'Changed ({len(diff["changed"])}):')
            for item in diff['changed']:
                delta = ''
                if item['byte_delta'] is not None:
                    sign = '+' if item['byte_delta'] >= 0 else ''
                    delta = f', {sign}{item["byte_delta"]} bytes'
                old_sz = f' ({item["old_bytes"]} bytes)' if item['old_bytes'] is not None else ''
                new_sz = (
                    f' ({item["new_bytes"]} bytes{delta})'
                    if item['new_bytes'] is not None
                    else ''
                )
                lines.append(f'  ~ {item["label"]}')
                lines.append(f'      recorded: {item["old_sha256"]}{old_sz}')
                lines.append(f'      observed: {item["new_sha256"]}{new_sz}')
        if diff['added']:
            lines.append(f'Added ({len(diff["added"])}):')
            for item in diff['added']:
                sz = f' ({item["new_bytes"]} bytes)' if item['new_bytes'] is not None else ''
                lines.append(f'  + {item["label"]}')
                lines.append(f'      observed: {item["new_sha256"]}{sz}')
        if diff['removed']:
            lines.append(f'Removed ({len(diff["removed"])}):')
            for item in diff['removed']:
                sz = f' ({item["old_bytes"]} bytes)' if item['old_bytes'] is not None else ''
                lines.append(f'  - {item["label"]}')
                lines.append(f'      recorded: {item["old_sha256"]}{sz}')

    return '\n'.join(lines)


def _cmd_list(args: argparse.Namespace) -> int:
    patches = discover_patches(args.patches_dir)
    entries = provenance_entries(patches)
    if args.json:
        print(json.dumps({'patches_dir': str((args.patches_dir or DEFAULT_PATCHES_DIR).resolve()),
                          'applied_patches': entries}, indent=2))
    else:
        if not entries:
            print(f'No patches in {(args.patches_dir or DEFAULT_PATCHES_DIR).resolve()} '
                  '(applied_patches: [])')
        else:
            for item in entries:
                print(f'{item["sha256"]}  {item["file"]}')
    return 0


def _cmd_apply(args: argparse.Namespace) -> int:
    patches = discover_patches(args.patches_dir)
    staged = stage_aom_source(args.dest)
    applied = apply_patches(args.dest, patches, tool=args.tool)
    summary = {
        'dest': str(args.dest.resolve()),
        'upstream_source': staged,
        'applied_patches': applied,
    }
    print(json.dumps(summary, indent=2))
    return 0


def _cmd_build(args: argparse.Namespace) -> int:
    patches = discover_patches(args.patches_dir)
    result = build_patched_c_reference(patches, args.work_dir, jobs=args.jobs, tool=args.tool)
    summary = {
        'binary': str(result['binary']),
        'aom_build_dir': str(result['aom_build_dir']),
        'libavif_build_dir': str(result['libavif_build_dir']),
        'applied_patches': result['applied_patches'],
        'provenance': result['provenance'],
    }
    print(json.dumps(summary, indent=2))
    return 0


def _cmd_diff(args: argparse.Namespace) -> int:
    expected = json.loads(args.golden.read_text(encoding='utf-8'))
    observed = json.loads(args.observed.read_text(encoding='utf-8'))
    profile = args.profile or observed.get('profile') or 'unknown'
    observed_patches = (
        observed.get('reference', {}).get('applied_patches')
        if args.implementation == 'c'
        else None
    )
    diff = compute_golden_diff(
        expected,
        observed.get('cases', []),
        profile=profile,
        implementation=args.implementation,
        observed_patches=observed_patches,
    )
    print(format_golden_diff(diff, golden_path=args.golden))
    return 0


def main(argv: Sequence[str] | None = None) -> int:
    parser = argparse.ArgumentParser(
        description=__doc__,
        formatter_class=argparse.RawDescriptionHelpFormatter,
    )
    subparsers = parser.add_subparsers(dest='command', required=True)

    p_list = subparsers.add_parser('list', help='List ordered patches and SHA-256 digests')
    p_list.add_argument('--patches-dir', type=Path, help='Patch directory (default: crates/aom/patches)')
    p_list.add_argument('--json', action='store_true', help='Emit JSON output')
    p_list.set_defaults(func=_cmd_list)

    p_apply = subparsers.add_parser(
        'apply', help='Stage pinned libaom 3.15.2 into --dest and apply patches strictly'
    )
    p_apply.add_argument('--dest', type=Path, required=True, help='Isolated destination directory')
    p_apply.add_argument('--patches-dir', type=Path, help='Patch directory (default: crates/aom/patches)')
    p_apply.add_argument('--tool', choices=['auto', 'git', 'patch'], default='auto')
    p_apply.set_defaults(func=_cmd_apply)

    p_build = subparsers.add_parser(
        'build', help='Stage, patch, and build the isolated portable C reference'
    )
    p_build.add_argument('--work-dir', type=Path, required=True, help='Isolated build directory')
    p_build.add_argument('--patches-dir', type=Path, help='Patch directory (default: crates/aom/patches)')
    p_build.add_argument('--jobs', type=int, default=os.cpu_count() or 4)
    p_build.add_argument('--tool', choices=['auto', 'git', 'patch'], default='auto')
    p_build.set_defaults(func=_cmd_build)

    p_diff = subparsers.add_parser(
        'diff', help='Render a reviewable golden diff between a golden file and an observed report'
    )
    p_diff.add_argument('--golden', type=Path, required=True)
    p_diff.add_argument('--observed', type=Path, required=True)
    p_diff.add_argument('--profile', help='Profile name (default: read from observed report)')
    p_diff.add_argument('--implementation', choices=['c', 'rust'], default='c')
    p_diff.set_defaults(func=_cmd_diff)

    args = parser.parse_args(argv)
    try:
        return args.func(args)
    except PatchError as error:
        raise SystemExit(str(error)) from error


if __name__ == '__main__':
    sys.exit(main())
