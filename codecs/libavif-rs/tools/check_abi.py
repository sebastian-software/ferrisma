#!/usr/bin/env python3
"""Compare translated record sizes, alignment, field offsets, and bitfields with Clang.

Probes every complete `pub struct` and `pub union` in the translated libavif
units against Clang's original C layout: named records, anonymous nested records
(`C2RustUnnamed*`) resolved through their enclosing C record (`__typeof__`),
C11 unnamed anonymous members (`c2rust_unnamed*`), file-scope static anonymous
records, and `c2rust-bitfields` bitfield structs (verifying total size,
alignment, non-bitfield field offsets, bit ranges, and C-vs-Rust write/read
byte roundtrips).

Toolchain baseline of the recorded libavif runs: libavif 1.4.2
(9b07a9d7a874b159bb4e14b80a6f08bb469d06f7) on macOS Apple silicon
(aarch64-apple-darwin), Release static library, AppleClang 21, CMake 4.4.5,
Ninja, GoogleTest v1.17.0 (52eb8108c5bdec04579160ae17225d66034bd723),
libargparse ee74d1b53bd680748af14e737378de57e2a0a954, and the PNG, JPEG, and
libxml2 gain-map applications enabled. The primary C references use
`-ffp-contract=off` (ADR 0024); the Rust side uses the nightly pinned in
`rust-toolchain.toml`. The AOM, dav1d, and SharpYUV references are the pinned
portable C builds from this repository, not system packages.
"""
import argparse
import json
import os
from pathlib import Path
import platform
import re
import shlex
import subprocess

from abi_probe import (
    build_unit_probes,
    compiler_flags,
    dump_record_layouts,
    emit_rust_unit_checks,
    evaluate_c_probes,
    index_ast,
    parse_rust_records,
    parse_rust_statics,
    resolve_records,
    walk,
)

ROOT = Path(__file__).resolve().parents[1]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--build", type=Path, default=ROOT / "build/baseline")
    parser.add_argument("--features", default="", help="Comma-separated Cargo features matching the C reference configuration")
    parser.add_argument('--root-profile', type=Path, help='Native generated profile used by the isolated consumer build')
    parser.add_argument('--production-profile', type=Path,
                        help='Probe the production package, which compiles this generated native profile')
    parser.add_argument('--production', action='store_true',
                        help='Probe the single owned production package directly (issue #627)')
    parser.add_argument('--profile', choices=['release', 'debug'], default='release',
                        help='Rust compilation profile when using --production')
    args = parser.parse_args()
    entries = [entry for entry in json.loads((args.build / "compile_commands.json").read_text())
               if "avif_obj.dir" in entry["command"]]
    manifest = {unit["source"]: unit for unit in json.loads((ROOT / "TRANSLATION.json").read_text())["units"]}
    features = [feature for feature in args.features.split(",") if feature]
    rust_package, rust_root, rust_profile = 'ferrisma-libavif', ROOT, 'release'
    profile = "-".join(feature for feature in ["mini", "extended-pixi", "avm"] if feature in features)
    if profile:
        manifest.update({unit["source"]: unit for unit in json.loads((ROOT / "translations" / f"{profile}.json").read_text())["units"]})
    if any(feature in features for feature in ["libgav1", "rav1e", "svt", "libyuv"]):
        for unit in json.loads((ROOT / "translations/optional-av1.json").read_text())["units"]:
            if Path(unit["source"]).stem.startswith("codec_") or "libyuv" in features:
                manifest[unit["source"]] = unit
    work = ROOT / "build/abi"
    if sum(bool(flag) for flag in (args.root_profile, args.production_profile, args.production)) > 1:
        parser.error('Probe either an isolated native profile, a production profile, or owned --production')
    production_target = None
    if args.production:
        from root_production import cargo_target, native_target
        target = native_target()
        variant = '-'.join(features) or 'default'
        rust_profile = args.profile
        work = ROOT / f'build/abi-production-{target}-{rust_profile}-{variant}'
        production_target = cargo_target(features)
        os.environ.setdefault('LIBAVIF_RS_NATIVE_DEPENDENCY_ROOT', str(ROOT))
    if args.production_profile:
        from check_root_profile import validate_profile
        from root_production import cargo_target, native_target
        target = native_target()
        generated = validate_profile(args.production_profile.resolve(), target)
        if generated['variant'] != ('-'.join(features) or 'default'):
            parser.error('ABI probe features must match the production native profile')
        manifest = {unit['source']: unit for unit in generated['units']}
        # The probe consumes the production package; on Linux its Cargo
        # profile selects the matching Debug or Release native translation.
        rust_profile = generated['preprocessing_profile']
        work = ROOT / f'build/abi-production-{target}-{rust_profile}-{generated["variant"]}'
        production_target = cargo_target(features)
        os.environ.setdefault('LIBAVIF_RS_NATIVE_DEPENDENCY_ROOT', str(ROOT))
    if args.root_profile:
        from check_root_profile import validate_profile, profile_work, profile_target
        target = ('aarch64-apple-darwin' if platform.system() == 'Darwin' and platform.machine() == 'arm64'
                  else 'x86_64-unknown-linux-gnu' if platform.system() == 'Linux' and platform.machine() == 'x86_64'
                  else None)
        generated = validate_profile(args.root_profile.resolve(), target)
        if generated['variant'] != ('-'.join(features) or 'default'):
            parser.error('ABI probe features must match the generated native root profile')
        manifest = {unit['source']: unit for unit in generated['units']}
        rust_package, rust_root = 'libavif-native-root-profile', profile_work(generated)
        if not (rust_root / 'Cargo.toml').is_file():
            parser.error('Build the isolated native root profile before probing its ABI')
        rust_profile = generated['preprocessing_profile']
        work = ROOT / f'build/abi-{target}-{rust_profile}-{generated["variant"]}'
    if args.root_profile or args.production_profile or args.production:
        expected_build_type = 'Debug' if rust_profile == 'debug' else 'Release'
        cache_path = args.build / 'CMakeCache.txt'
        if not cache_path.is_file():
            raise SystemExit(f'Missing original C reference CMakeCache.txt: {cache_path}')
        cache = dict(re.findall(r'^([^#\s:][^\n:]*):[^\n=]+=(.*)$', cache_path.read_text(), re.M))
        if cache.get('CMAKE_BUILD_TYPE') != expected_build_type:
            raise SystemExit(
                f'ABI probe C reference CMAKE_BUILD_TYPE ({cache.get("CMAKE_BUILD_TYPE")}) '
                f'differs from the {rust_profile} profile ({expected_build_type})'
            )
        for entry in entries:
            entry_flags = shlex.split(entry['command'])[1:]
            if '-ffp-contract=off' not in entry_flags:
                raise SystemExit(f'ABI probe C reference lacks -ffp-contract=off: {entry["file"]}')
            if ('-DNDEBUG' in entry_flags) != (rust_profile == 'release'):
                raise SystemExit(
                    f'ABI probe C reference preprocessor flags disagree with {rust_profile} (NDEBUG mismatch): '
                    f'{entry["file"]}'
                )
    work.mkdir(parents=True, exist_ok=True)
    expected, rust_fns, skipped = [], [], []
    checked_records = anonymous_records = bitfield_records = bitfield_checks = 0
    bf_counter = [0]
    probe_fn_names = []
    for index, entry in enumerate(entries):
        source = Path(entry["file"])
        unit = manifest[str(source.relative_to(ROOT))]
        translation = (ROOT / unit["rust"]).read_text()
        rust_records = parse_rust_records(translation)
        if not rust_records:
            continue
        rust_statics = parse_rust_statics(translation)
        flags = compiler_flags(entry)
        ast = json.loads(subprocess.check_output(
            flags + ["-Xclang", "-ast-dump=json", "-fsyntax-only", str(source)],
            cwd=entry["directory"], stderr=subprocess.PIPE,
        ))
        ast_index = index_ast(ast)
        resolved = resolve_records(rust_records, ast_index, rust_statics=rust_statics)
        module = "avif::" + ("libyuv::" if '/third_party/libyuv/' in unit['source'] else "") + Path(unit["rust"]).stem
        plan = build_unit_probes(
            module=module,
            unit_label=unit["rust"],
            rust_records=rust_records,
            resolved_map=resolved,
            ast_index=ast_index,
            layout_dump_loader=lambda force_types, f=flags, s=source, d=entry["directory"]: dump_record_layouts(f, s, d, force_types),
            complete_layout_dump_loader=lambda f=flags, s=source, d=entry["directory"]: dump_record_layouts(f, s, d, complete=True),
            bf_counter=bf_counter,
        )
        skipped.extend(plan["skipped"])
        checked_records += plan["checked_records"]
        anonymous_records += plan["anonymous_records"]
        bitfield_records += plan["bitfield_records"]
        scalar_values, bitfield_results = [], []
        if plan["c_values"] or plan["bitfield_cases"]:
            scalar_values, bitfield_results = evaluate_c_probes(
                flags=flags,
                source=source,
                cwd=entry["directory"],
                probe_c_path=work / f"probe-{index}.c",
                probe_ir_path=work / f"probe-{index}.ll",
                symbol_name="libavif_rs_abi_values",
                c_values=plan["c_values"],
                bitfield_cases=plan["bitfield_cases"],
            )
        unit_expected, unit_rust, unit_bf_checks = emit_rust_unit_checks(
            plan["c_scalar_checks"], scalar_values, plan["direct_checks"], bitfield_results
        )
        expected.extend(unit_expected)
        bitfield_checks += unit_bf_checks
        if unit_rust:
            fn_name = f"probe_{index}"
            probe_fn_names.append(fn_name)
            rust_fns.append(f"fn {fn_name}() {{")
            rust_fns.extend(unit_rust)
            rust_fns.append("}")
    rust_fns.append("fn main() { " + " ".join(f"{name}();" for name in probe_fn_names) + " }")
    probe = work / "probe.rs"
    probe.write_text("\n".join(rust_fns) + "\n")
    # Use Cargo rather than assuming a particular compiler metadata/deps layout.
    (work / "Cargo.toml").write_text(
        '[package]\nname = "libavif-rs-abi-probe"\nversion = "0.0.0"\nedition = "2021"\n'
        '[workspace]\n[[bin]]\nname = "probe"\npath = "probe.rs"\n'
        f'[dependencies]\navif = {{ package = {json.dumps(rust_package)}, path = {json.dumps(str(rust_root))}, features = {json.dumps(features)} }}\n'
        '[profile.dev]\npanic = "unwind"\noverflow-checks = false\n'
        '[profile.release]\npanic = "unwind"\noverflow-checks = false\n'
        # The workspace's dev setting for dav1d's fearless_simd kernels (root
        # Cargo.toml): unoptimized they need megabyte stack frames.
        '[profile.dev.package.ferrisma-dav1d-kernels]\nopt-level=1\ndebug="line-tables-only"\n[profile.dev.package.fearless_simd]\nopt-level=1\ndebug="line-tables-only"\n'
    )
    # The probe is a Rust consumer of an rlib, so it owns the runtime search
    # path for the same locally built AVM dylib that CMake consumers link.
    local_avm = ROOT / "build/deps/avm-build"
    links = [f"cargo:rustc-link-arg=-Wl,-rpath,{local_avm}"] if "avm" in features and local_avm.exists() else []
    if args.root_profile or args.production_profile or args.production:
        # Selected shared optional engines likewise resolve through the probe.
        from root_variants import native_links
        probe_variant = generated['variant'] if (args.root_profile or args.production_profile) else variant
        links += [f"cargo:rustc-link-arg=-Wl,-rpath,{path}" for path in native_links(probe_variant)[1]]
    (work / "build.rs").write_text(
        "fn main() {" + "".join(f" println!({json.dumps(link)});" for link in links) + " }\n"
    )
    command = ["cargo", "run", "--offline", "--quiet", "--manifest-path", str(work / "Cargo.toml"),
               "--target-dir", str(profile_target(generated) if args.root_profile
                                   else production_target or ROOT.parents[1] / 'target')]
    if rust_profile == 'release':
        command.append('--release')
    actual = [int(line) for line in subprocess.check_output(command, cwd=ROOT, text=True).splitlines()]
    if len(actual) != len(expected):
        raise SystemExit("Layout probes returned different numbers of checks")
    differences = [f"{name}: C={c}, Rust={value}" for (name, c), value in zip(expected, actual) if c != value]
    if differences:
        raise SystemExit("ABI layout mismatch:\n" + "\n".join(differences))
    report = {
        "profile": rust_profile,
        "cmake_build_type": "Debug" if rust_profile == "debug" else "Release",
        "records": checked_records,
        "anonymous_records": anonymous_records,
        "bitfield_records": bitfield_records,
        "bitfield_checks": bitfield_checks,
        "checks": len(expected),
        "skipped": skipped,
    }
    (work / "summary.json").write_text(json.dumps(report, indent=2) + "\n")
    print(f"ABI layouts match: {checked_records} record instances "
          f"({anonymous_records} anonymous, {bitfield_records} bitfield), "
          f"{len(expected)} size/alignment/field-offset/bitfield checks")
    print(f"Explicitly excluded anonymous/bitfield records: {len(skipped)} (see {work / 'summary.json'})")


if __name__ == "__main__":
    main()
