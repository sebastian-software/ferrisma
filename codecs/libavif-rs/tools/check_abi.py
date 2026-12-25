#!/usr/bin/env python3
"""Compare translated record sizes, alignment, field offsets, and bitfields with Clang.

Probes every complete `pub struct` and `pub union` in the libavif units and in
the shared `src/types.rs` against Clang's original C layout: named records,
nested records that are unnamed in C, resolved through their enclosing C record
(`__typeof__`),
C11 unnamed anonymous members (`c2rust_unnamed*`), file-scope static anonymous
records, and `c2rust-bitfields` bitfield structs (verifying total size,
alignment, non-bitfield field offsets, bit ranges, and C-vs-Rust write/read
byte roundtrips). A shared record is probed in every C unit that defines it, and
at least one unit must define it. A record whose fields cannot be matched with C
fails the check.

A record that never leaves its module is a private `struct` in Rust. Its layout
is free, so it is not probed.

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
from pathlib import Path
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

from root_production import CARGO_TARGET, TYPES, native_target

ROOT = Path(__file__).resolve().parents[1]


def shared_records_in_unit(shared, ast_index):
    """Return the shared Rust records that the C unit defines completely."""
    aliased = {name for name, alias in ast_index["aliases"].items()
               if any((sub.get("decl", {}).get("id") or sub.get("ownedTagDecl", {}).get("id")) in ast_index["by_id"]
                      for sub in walk(alias))}
    return [record for record in shared if record.name in ast_index["tags"] or record.name in aliased]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--build", type=Path, default=ROOT / "build/baseline")
    parser.add_argument('--production', action='store_true',
                        help='Probe the single owned production package directly (issue #627)')
    parser.add_argument('--profile', choices=['release', 'debug'], default='release',
                        help='Rust compilation profile when using --production')
    args = parser.parse_args()
    entries = [entry for entry in json.loads((args.build / "compile_commands.json").read_text())
               if "avif_obj.dir" in entry["command"]]
    manifest = {unit["source"]: unit for unit in json.loads((ROOT / "TRANSLATION.json").read_text())["units"]}
    rust_profile = 'release'
    work = ROOT / "build/abi"
    production_target = None
    if args.production:
        target = native_target()
        rust_profile = args.profile
        work = ROOT / f'build/abi-production-{target}-{rust_profile}'
        production_target = CARGO_TARGET
    if args.production:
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
    shared = parse_rust_records((ROOT / TYPES).read_text())
    probed_shared = set()
    for index, entry in enumerate(entries):
        source = Path(entry["file"])
        unit = manifest[str(source.relative_to(ROOT))]
        translation = (ROOT / unit["rust"]).read_text()
        flags = compiler_flags(entry)
        ast = json.loads(subprocess.check_output(
            flags + ["-Xclang", "-ast-dump=json", "-fsyntax-only", str(source)],
            cwd=entry["directory"], stderr=subprocess.PIPE,
        ))
        ast_index = index_ast(ast)
        shared_here = shared_records_in_unit(shared, ast_index)
        probed_shared.update(record.name for record in shared_here)
        unit_module = "avif::" + ("libyuv::" if '/third_party/libyuv/' in unit['source'] else "") + Path(unit["rust"]).stem
        for part, (module, label, rust_records, rust_statics) in enumerate((
                (unit_module, unit["rust"], parse_rust_records(translation), parse_rust_statics(translation)),
                ("avif::types", f'{TYPES} in {unit["rust"]}', shared_here, {}))):
            if not rust_records:
                continue
            resolved = resolve_records(rust_records, ast_index, rust_statics=rust_statics)
            plan = build_unit_probes(
                module=module,
                unit_label=label,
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
                    probe_c_path=work / f"probe-{index}-{part}.c",
                    probe_ir_path=work / f"probe-{index}-{part}.ll",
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
                fn_name = f"probe_{index}_{part}"
                probe_fn_names.append(fn_name)
                rust_fns.append(f"fn {fn_name}() {{")
                rust_fns.extend(unit_rust)
                rust_fns.append("}")
    missing = sorted({record.name for record in shared} - probed_shared)
    if missing:
        raise SystemExit(f"No C unit defines these records of {TYPES}: {', '.join(missing)}")
    # A skipped record has no field offsets checked, so it does not count as probed.
    if skipped:
        raise SystemExit("Records without a complete layout check:\n" + "\n".join(skipped))
    rust_fns.append("fn main() { " + " ".join(f"{name}();" for name in probe_fn_names) + " }")
    probe = work / "probe.rs"
    probe.write_text("\n".join(rust_fns) + "\n")
    # Use Cargo rather than assuming a particular compiler metadata/deps layout.
    (work / "Cargo.toml").write_text(
        '[package]\nname = "libavif-rs-abi-probe"\nversion = "0.0.0"\nedition = "2021"\n'
        '[workspace]\n[[bin]]\nname = "probe"\npath = "probe.rs"\n'
        f'[dependencies]\navif = {{ package = "ferrisma-libavif", path = {json.dumps(str(ROOT))} }}\n'
        '[profile.dev]\npanic = "unwind"\noverflow-checks = false\n'
        '[profile.release]\npanic = "unwind"\noverflow-checks = false\n'
        # The workspace's dev setting for dav1d's fearless_simd kernels (root
        # Cargo.toml): unoptimized they need megabyte stack frames.
        '[profile.dev.package.ferrisma-dav1d-kernels]\nopt-level=1\ndebug="line-tables-only"\n[profile.dev.package.fearless_simd]\nopt-level=1\ndebug="line-tables-only"\n'
    )
    command = ["cargo", "run", "--offline", "--quiet", "--manifest-path", str(work / "Cargo.toml"),
               "--target-dir", str(production_target or ROOT.parents[1] / 'target')]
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
    }
    (work / "summary.json").write_text(json.dumps(report, indent=2) + "\n")
    print(f"ABI layouts match: {checked_records} record instances "
          f"({anonymous_records} anonymous, {bitfield_records} bitfield), "
          f"{len(expected)} size/alignment/field-offset/bitfield checks")


if __name__ == "__main__":
    main()
