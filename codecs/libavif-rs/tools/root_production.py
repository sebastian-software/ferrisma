#!/usr/bin/env python3
"""Prove which sources the production root package compiled (ADR 0054)."""
import hashlib
import json
from pathlib import Path
import platform

ROOT = Path(__file__).resolve().parents[1]
LINUX = 'x86_64-unknown-linux-gnu'
MACOS = 'aarch64-apple-darwin'
# The shared C-ABI types of avif.h and internal.h, which `tools/check_abi.py` probes.
TYPES = 'src/types.rs'
# Modules without an original C unit.
OWNED = ['src/boxes.rs', 'src/c_api.rs', 'src/cells.rs', 'src/codec.rs', 'src/decode.rs', 'src/decoder.rs',
         'src/encoder.rs', 'src/finish.rs', 'src/fraction.rs', 'src/image.rs', 'src/input.rs',
         'src/item_properties.rs', 'src/items.rs', 'src/libyuv/mod.rs', 'src/payloads.rs', 'src/plane.rs',
         'src/platform.rs', 'src/read_sample_access.rs', 'src/safe.rs', 'src/source.rs', 'src/tiles.rs',
         'src/tracks.rs', TYPES]
# The one libavif configuration that the package contains, as `tools/build.py` sets it for the original C build.
CMAKE_OPTIONS = {'AVIF_CODEC_AOM': 'SYSTEM', 'AVIF_CODEC_AOM_DECODE': 'ON', 'AVIF_CODEC_AOM_ENCODE': 'ON',
                 'AVIF_CODEC_DAV1D': 'SYSTEM', 'AVIF_CODEC_LIBGAV1': 'OFF', 'AVIF_CODEC_RAV1E': 'OFF',
                 'AVIF_CODEC_SVT': 'OFF', 'AVIF_CODEC_AVM': 'OFF', 'AVIF_LIBSHARPYUV': 'SYSTEM', 'AVIF_LIBYUV': 'OFF',
                 'AVIF_ENABLE_EXPERIMENTAL_MINI': 'OFF', 'AVIF_ENABLE_EXPERIMENTAL_EXTENDED_PIXI': 'OFF'}
CARGO_TARGET = ROOT / 'build/aom-root-cargo-target'


def digest(path):
    return hashlib.sha256(Path(path).read_bytes()).hexdigest()


def native_target():
    system, machine = platform.system(), platform.machine()
    return (LINUX if (system, machine) == ('Linux', 'x86_64')
            else MACOS if (system, machine) == ('Darwin', 'arm64') else None)


def verify_root_references(directory, profile):
    """Return the pinned original dav1d and SharpYUV archives below `directory` after checking their record."""
    directory = Path(directory).resolve()
    record = json.loads((directory / 'reference-profile.json').read_text())
    if (record['target'] != native_target() or record['profile'] != profile
            or record['original_dav1d_units'] != 51 or record['original_sharpyuv_units'] != 7):
        raise SystemExit('Original root references have a different target, C profile, or source closure')
    archives = {'dav1d': directory / 'dav1d/src/libdav1d.a', 'sharpyuv': directory / 'sharpyuv/libsharpyuv.a'}
    for name, path in archives.items():
        item = record['references'][name]
        if Path(item['path']).resolve() != path or digest(path) != item['sha256']:
            raise SystemExit(f'Original root reference identity differs: {name}')
    for name, expected in record['source_manifests_sha256'].items():
        if digest(ROOT / name) != expected:
            raise SystemExit(f'Original root reference source changed: {name}')
    return archives


def dependency_sources(dep_info, root=ROOT):
    """Return the crate sources below src/ named by Cargo's uplifted dep-info."""
    text = Path(dep_info).read_text().replace('\\\n', ' ')
    rule = next(line for line in text.splitlines() if ': ' in line)
    names = rule.split(': ', 1)[1].replace('\\ ', '\0').split()
    sources = root.resolve() / 'src'
    selected = {}
    for name in names:
        path = Path(name.replace('\0', ' '))
        path = path if path.is_absolute() else root / path
        if path.resolve().is_relative_to(sources):
            selected[str(path.resolve().relative_to(root.resolve()))] = digest(path)
    if not selected:
        raise SystemExit(f'Cargo dep-info names no production root sources: {dep_info}')
    return dict(sorted(selected.items()))


def translation_units():
    """Return {original libavif C unit: Rust file}."""
    return {unit['source']: unit['rust'] for unit in json.loads((ROOT / 'TRANSLATION.json').read_text())['units']}


def match_owned_sources(compiled, target):
    """Verify that the owned production package compiled exactly the translated units and the owned modules."""
    compiled = dict(compiled)
    for required in ['src/lib.rs', *OWNED]:
        if compiled.pop(required, None) is None:
            raise SystemExit(f'The production package did not compile its required source: {required}')
    for name in compiled:
        if name.startswith('src/profiles/') or name == 'src/linux_profiles.rs':
            raise SystemExit(f'Retired profile source compiled into owned production package: {name}')
    expected = set(translation_units().values())
    actual = set(compiled)
    if actual != expected:
        missing = sorted(expected - actual)
        extra = sorted(actual - expected)
        raise SystemExit(
            'The owned production package compiled mismatched units: '
            f'missing={missing}, extra={extra}'
        )
    return dict(units=len(compiled), selector='src/lib.rs',
                exact_profile_paths=True, owned_sources=OWNED, target=target)


def record_owned_build(target_dir, rust_profile, command, target):
    """Record the owned single-tree production package's artifacts and compiled sources.

    The owned libavif C units use Release (`-DNDEBUG`) C preprocessing in both
    Debug and Release builds (`libavif_c_assertions=False`), while Rust
    `debug_assertions` remain active in `safe` and the companion codec crates.
    """
    output = Path(target_dir) / rust_profile
    suffix = '.dylib' if target and 'darwin' in target else '.so'
    artifacts = {name: dict(path=str(output / name), sha256=digest(output / name))
                 for name in ['libavif.a', 'libavif.rlib', 'libavif' + suffix]}
    compiled = dependency_sources(output / 'libavif.d')
    return dict(package='ferrisma-libavif', target=target, rust_profile=rust_profile,
                debug_assertions=rust_profile == 'debug', libavif_c_assertions=False,
                command=[str(value) for value in command], artifacts=artifacts, compiled_sources=compiled,
                owned_tree=match_owned_sources(compiled, target))


def verify_owned_build(proof, target, rust_profile):
    """Recheck a recorded owned production build against current files."""
    if (proof.get('package') != 'ferrisma-libavif' or proof.get('target') != target
            or proof.get('rust_profile') != rust_profile
            or proof.get('debug_assertions') != (rust_profile == 'debug')
            or proof.get('libavif_c_assertions') is not False):
        raise SystemExit('The owned production build proof differs from the requested configuration')
    for item in proof['artifacts'].values():
        if digest(item['path']) != item['sha256']:
            raise SystemExit('The production root artifact changed after its build')
    current = {name: digest(ROOT / name) for name in proof['compiled_sources']}
    if current != proof['compiled_sources']:
        raise SystemExit('A compiled production source changed after its build')
    match_owned_sources(current, target)
    return proof
