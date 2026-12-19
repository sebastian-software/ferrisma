#!/usr/bin/env python3
"""Prove which translation the production root package compiled (ADR 0054)."""
import hashlib
from pathlib import Path
import platform

ROOT = Path(__file__).resolve().parents[1]
LINUX = 'x86_64-unknown-linux-gnu'
MACOS = 'aarch64-apple-darwin'
# All supported targets compile the single owned portable Rust tree via
# `src/modules.rs` (issue #627).
SELECTORS = {LINUX: 'src/modules.rs', MACOS: 'src/modules.rs'}
# Project-owned code that every selector composes into a translated module and
# that is therefore compiled beside the profile's units. It is not a
# translation: it is excluded from the translation equality by name, must be
# compiled, and its digest stays in the proof's compiled sources. The `read`
# module joins the unchanged generated read.rs with this consumer seam
# (tools/transpile_root.py, tools/update_modules.py), because the seam calls the
# file-local `avifDecoderPrepareSample`.
OWNED = ['src/read_sample_access.rs']
# Project-owned crate-root modules declared directly in `src/lib.rs` (not
# composed into a translated module by the profile selectors). They contain no
# translated implementation and wrap the C ABI safely.
ROOT_MODULES = ['src/platform.rs', 'src/safe.rs']


def digest(path):
    return hashlib.sha256(Path(path).read_bytes()).hexdigest()


def native_target():
    system, machine = platform.system(), platform.machine()
    return (LINUX if (system, machine) == ('Linux', 'x86_64')
            else MACOS if (system, machine) == ('Darwin', 'arm64') else None)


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


def match_profile(compiled, record, target):
    """Require the production sources to be exactly the generated profile's units.

    On GNU Linux the package compiles the profile files themselves. The macOS
    package retains its existing source tree, whose units must be the same
    bytes as the generated macOS profile used for the comparison.
    """
    if record.get('generation_target') != target or target not in SELECTORS:
        raise SystemExit('The production package and native profile name different targets')
    compiled = dict(compiled)
    for fixed in ['src/lib.rs', SELECTORS[target]]:
        if compiled.pop(fixed, None) is None:
            raise SystemExit(f'The production package did not compile its selector: {fixed}')
    units = record['units']
    all_owned = [*OWNED, *ROOT_MODULES]
    if any(unit['rust'] in all_owned for unit in units):
        raise SystemExit('A declared owned source is also a generated profile unit')
    for owned in all_owned:
        if compiled.pop(owned, None) is None:
            raise SystemExit(f'The production package did not compile its declared owned source: {owned}')
    if target == LINUX:
        if compiled.pop(record['selector'], None) != record['selector_sha256']:
            raise SystemExit('The production package did not compile the generated profile selector')
        expected = {unit['rust']: unit['rust_sha256'] for unit in units}
        if compiled != expected:
            raise SystemExit('The production package compiled a different translation than the native profile')
    elif sorted(compiled.values()) != sorted(unit['rust_sha256'] for unit in units):
        raise SystemExit('The production package units differ from the generated native profile')
    if len(compiled) != record['original_translation_units']:
        raise SystemExit('The production package lacks the complete native profile closure')
    return dict(units=len(compiled), selector=record['selector'] if target == LINUX else SELECTORS[target],
                exact_profile_paths=target == LINUX, owned_sources=all_owned)


def record_build(target_dir, rust_profile, features, command, manifest, target):
    """Record the production package's actual artifacts and compiled source closure."""
    from check_root_profile import validate_profile
    record = validate_profile(Path(manifest).resolve(), target)
    variant = '-'.join(features) or 'default'
    if record['variant'] != variant:
        raise SystemExit('The production features differ from the generated native profile')
    if record['preprocessing_profile'] != rust_profile:
        raise SystemExit('The production Rust profile differs from the native profile preprocessing')
    output = Path(target_dir) / rust_profile
    suffix = '.so' if target == LINUX else '.dylib'
    artifacts = {name: dict(path=str(output / name), sha256=digest(output / name))
                 for name in ['libavif.a', 'libavif.rlib', 'libavif' + suffix]}
    compiled = dependency_sources(output / 'libavif.d')
    return dict(package='ferrisma-libavif', target=target, rust_profile=rust_profile,
                debug_assertions=rust_profile == 'debug', features=list(features), variant=variant,
                command=[str(value) for value in command], artifacts=artifacts, compiled_sources=compiled,
                root_profile=dict(manifest=str(Path(manifest).resolve().relative_to(ROOT)),
                                  manifest_sha256=digest(manifest),
                                  preprocessing_profile=record['preprocessing_profile'],
                                  **match_profile(compiled, record, target)))


def verify_build(proof, manifest, target):
    """Recheck a recorded production build against current files and the profile."""
    from check_root_profile import validate_profile
    record = validate_profile(Path(manifest).resolve(), target)
    if (proof.get('package') != 'ferrisma-libavif' or proof.get('target') != target
            or proof.get('rust_profile') != record['preprocessing_profile']
            or proof.get('debug_assertions') != (record['preprocessing_profile'] == 'debug')
            or proof['root_profile'].get('preprocessing_profile') != record['preprocessing_profile']
            or proof['root_profile']['manifest_sha256'] != digest(manifest) or proof['variant'] != record['variant']):
        raise SystemExit('The production build proof differs from the current native profile')
    for item in proof['artifacts'].values():
        if digest(item['path']) != item['sha256']:
            raise SystemExit('The production root artifact changed after its build')
    current = {name: digest(ROOT / name) for name in proof['compiled_sources']}
    if current != proof['compiled_sources']:
        raise SystemExit('A compiled production source changed after its build')
    match_profile(current, record, target)
    return record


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
