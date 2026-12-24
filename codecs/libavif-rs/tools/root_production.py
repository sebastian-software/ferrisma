#!/usr/bin/env python3
"""Prove which sources the production root package compiled (ADR 0054)."""
import hashlib
import json
from pathlib import Path
import platform

ROOT = Path(__file__).resolve().parents[1]
LINUX = 'x86_64-unknown-linux-gnu'
MACOS = 'aarch64-apple-darwin'
# Code without an original C unit. `src/modules.rs` joins it with read.rs in
# one module, because it calls the file-local `avifDecoderPrepareSample`.
OWNED = ['src/read_sample_access.rs']
# Modules without an original C unit that `src/lib.rs` declares.
ROOT_MODULES = ['src/platform.rs', 'src/safe.rs']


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


def cargo_target(features):
    """Keep each production feature configuration's archives separate."""
    variant = '-'.join(features)
    return ROOT / ('build/aom-root-cargo-target' + ('-' + variant if variant else ''))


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


def expected_owned_sources(variant):
    """Return the exact set of src/*.rs translation units selected by src/modules.rs."""
    import json
    import root_variants

    selected = set(root_variants.features(variant))
    base = [unit['rust'] for unit in json.loads((ROOT / 'TRANSLATION.json').read_text())['units']]
    paths = set(base)
    if 'libyuv' in selected:
        paths = {p for p in paths if not p.startswith('src/libyuv/')}
        paths.discard('src/reformat_libyuv.rs')
        paths.discard('src/scale.rs')
        paths.add('src/variants/libyuv/reformat_libyuv.rs')
        paths.add('src/variants/libyuv/scale.rs')
    combo = '-'.join(name for name in ('mini', 'extended-pixi', 'avm') if name in selected)
    if combo:
        paths.discard('src/read.rs')
        paths.add(f'src/variants/{combo}/read.rs')
        paths.discard('src/write.rs')
        paths.add(f'src/variants/{combo}/write.rs')
        if 'mini' in selected:
            paths.discard('src/exif.rs')
            paths.add(f'src/variants/{combo}/exif.rs')
        if 'avm' in selected:
            paths.discard('src/avif.rs')
            paths.add(f'src/variants/{combo}/avif.rs')
            paths.discard('src/obu.rs')
            paths.add(f'src/variants/{combo}/obu.rs')
    for codec in ('libgav1', 'rav1e', 'svt', 'avm'):
        if codec in selected:
            paths.add(f'src/codec_{codec}.rs')
    return paths


def match_owned_sources(compiled, variant, target):
    """Verify that the owned production package compiled the exact single-tree paths for `variant`."""
    compiled = dict(compiled)
    for required in ['src/lib.rs', 'src/modules.rs', *OWNED, *ROOT_MODULES]:
        if compiled.pop(required, None) is None:
            raise SystemExit(f'The production package did not compile its required source: {required}')
    for name in compiled:
        if name.startswith('src/profiles/') or name == 'src/linux_profiles.rs':
            raise SystemExit(f'Retired profile source compiled into owned production package: {name}')
    expected = expected_owned_sources(variant)
    actual = set(compiled)
    if actual != expected:
        missing = sorted(expected - actual)
        extra = sorted(actual - expected)
        raise SystemExit(
            f'The owned production package compiled mismatched units for {variant}: '
            f'missing={missing}, extra={extra}'
        )
    return dict(units=len(compiled), selector='src/modules.rs',
                exact_profile_paths=True, owned_sources=[*OWNED, *ROOT_MODULES], target=target)


def record_owned_build(target_dir, rust_profile, features, command, target):
    """Record the owned single-tree production package's artifacts and compiled sources.

    The owned libavif C units use Release (`-DNDEBUG`) C preprocessing in both
    Debug and Release builds (`libavif_c_assertions=False`), while Rust
    `debug_assertions` remain active in `safe` and the companion codec crates.
    """
    variant = '-'.join(features) or 'default'
    output = Path(target_dir) / rust_profile
    suffix = '.dylib' if target and 'darwin' in target else '.so'
    artifacts = {name: dict(path=str(output / name), sha256=digest(output / name))
                 for name in ['libavif.a', 'libavif.rlib', 'libavif' + suffix]}
    compiled = dependency_sources(output / 'libavif.d')
    return dict(package='ferrisma-libavif', target=target, rust_profile=rust_profile,
                debug_assertions=rust_profile == 'debug', libavif_c_assertions=False,
                features=list(features), variant=variant,
                command=[str(value) for value in command], artifacts=artifacts, compiled_sources=compiled,
                owned_tree=match_owned_sources(compiled, variant, target))


def verify_owned_build(proof, target, rust_profile, variant):
    """Recheck a recorded owned production build against current files."""
    if (proof.get('package') != 'ferrisma-libavif' or proof.get('target') != target
            or proof.get('rust_profile') != rust_profile
            or proof.get('debug_assertions') != (rust_profile == 'debug')
            or proof.get('libavif_c_assertions') is not False
            or proof.get('variant') != variant):
        raise SystemExit('The owned production build proof differs from the requested configuration')
    for item in proof['artifacts'].values():
        if digest(item['path']) != item['sha256']:
            raise SystemExit('The production root artifact changed after its build')
    current = {name: digest(ROOT / name) for name in proof['compiled_sources']}
    if current != proof['compiled_sources']:
        raise SystemExit('A compiled production source changed after its build')
    match_owned_sources(current, variant, target)
    return proof
