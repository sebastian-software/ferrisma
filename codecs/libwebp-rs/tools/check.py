#!/usr/bin/env python3
"""Run the repository checks: provenance, skeleton, formatting, Clippy and tests.

Stages:
  static  upstream pins and license copies, module skeleton, documentation
          links, `cargo fmt --check`, Clippy with -D warnings on all targets
  test    `cargo test` in the dev, release and checked profiles
  all     both (default)

--oracle runs the quality gate of ADR 0008 (Ferrisma decision D4): the port's
scalar build against the scalar original and the port's SIMD build against the
original's SIMD build at the same instruction-set level. It builds the C
oracle variants release and release-simd (tools/build_oracle.py, with the
consumer builds against the Rust static library), checks that the allowed
package references in tools/units.json cover the oracle's cross-unit references
(tools/unit_dependencies.py --check), sets LIBWEBP_ORACLE_DIR and enables the
`oracle` feature, so that differential tests fail instead of skipping when
they cannot run. The checks cover both packages of the port: the library
(ferrisma-libwebp) and the C ABI crate in abi/ (ferrisma-libwebp-abi, ADR
0004), whose static library the consumer builds link and whose tests compare
them with the oracle. Each `cargo test` run selects one package, so the
library is tested as it ships, without the `abi-internals` feature that the
C ABI crate enables. The features of both follow the variant:

  release, asan-ubsan, debug   --no-default-features: the scalar translation
  release-simd                 the default `simd` feature, once per SIMD mode
                               of the architecture, with LIBWEBP_SIMD_LEVEL set
                               for the port and the oracle alike:
                                 aarch64  neon
                                 x86_64   avx2, sse41, sse2

LIBWEBP_SIMD_LEVEL caps the CPU query on both sides (src/dsp/cpu.rs with the
`oracle` feature, tools/oracle/probe_support/simd_level.c), so avx2 is what an
AVX2 machine selects, including the SSE2 and SSE4.1 kernels it falls back to,
and sse41 and sse2 are what machines without AVX2 or SSE4.1 select.
tests/dispatch_features.rs fails if the level the host reports is lower than
the mode asks for. --oracle-variant runs one variant; --no-simd with --oracle
runs only the scalar variant. --baseline also runs tools/oracle_baseline.py
for the scalar variant.

--arch x86_64 checks the x86-64 build on an ARM64 Mac through Rosetta 2: Cargo
builds for x86_64-apple-darwin, the oracle is tools/build_oracle.py's --arch
x86_64 variant, and ROSETTA_ADVERTISE_AVX=1 lets Rosetta report AVX2.
--msrv adds a build and test run with the toolchain named by rust-version.

--partition K/N runs only the K-th of N disjoint shares of the test targets of
every `cargo test` invocation (tools/partition.py), so that the hosted oracle jobs
stay within the nightly tier's 60 minutes per job (engine ADR-0027, amendment
2026-11-17); the N partitions together run every test once, and each writes a
record under build/partitions/ that `tools/partition.py verify` checks for
completeness. With --baseline, tools/oracle_baseline.py runs in the last
partition only.
"""

import argparse
import os
from pathlib import Path
import re
import subprocess
import sys

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(Path(__file__).resolve().parent))

import build_oracle  # noqa: E402
import partition  # noqa: E402
import units  # noqa: E402

CARGO = ["--locked", "--offline"]
# The library and the C ABI crate in abi/ (ADR 0004). Formatting, Clippy and
# the rust-version check take both at once; the tests run per package.
PACKAGES = ["ferrisma-libwebp", build_oracle.ABI_PACKAGE]
SELECT = [argument for package in PACKAGES for argument in ("-p", package)]
PROFILES = [[], ["--release"], ["--profile", "checked"]]
# The SIMD modes of each architecture: the values of LIBWEBP_SIMD_LEVEL that
# the release-simd variant is compared in (ADR 0008).
SIMD_MODES = {"aarch64": ["neon"], "x86_64": ["avx2", "sse41", "sse2"]}
SIMD_VARIABLES = ["LIBWEBP_SIMD_LEVEL"]
# The slowest test targets of the hosted oracle jobs (nightly 44066960183,
# 2026-11-17: macOS with the asan-ubsan oracle, then Linux), slowest first.
# --partition deals them out before the other targets, so that no partition
# gets several of them; the list only orders the deal, and a target that no
# longer exists fails the stage (tools/partition.py).
HEAVY_TARGETS = [
    "test:wp13_tools",
    "test:wp12_tools",
    "test:wp16_animation",
    "test:wp15_tools",
    "test:wp7_decode",
    "test:wp16_incremental",
    "test:wp15_abi",
    "test:wp15_anim_encode",
    "test:wp12_decode",
    "test:wp12_incremental",
    "test:wp16_decode",
    "test:wp14_tools",
]


def run(*args, env=None):
    print("+ " + " ".join(map(str, args)), flush=True)
    subprocess.run(list(map(str, args)), cwd=ROOT, env=env, check=True)


def lint_toolchain():
    # The one Rust version Clippy runs at, in CI and locally: tools/lint-toolchain
    # at the repository root (ADR-0027, amendment 2026-11-15). Raise it only as a
    # deliberate change together with the lint fixes it needs.
    return (ROOT.parent.parent / "tools" / "lint-toolchain").read_text().strip()


def rust_version():
    return re.search(r'^rust-version = "([^"]+)"$', (ROOT / "Cargo.toml").read_text(), re.M)[1]


def check_provenance():
    run("cargo", "run", "--frozen", "-p", "ferrisma-xtask", "--", "provenance", "--codec", "webp")
    problems = units.verify(units.load())
    if problems:
        raise SystemExit("\n".join(problems))
    print("Upstream pins, license copies and module skeleton verified", flush=True)


def check_docs():
    documents = [ROOT / name for name in ("README.md", "CONTRIBUTING.md", "AGENTS.md")]
    documents.extend(sorted((ROOT / "docs").rglob("*.md")))
    for document in documents:
        for target in re.findall(r"\[[^\]]*\]\(([^)\s]+)\)", document.read_text()):
            if "://" in target or target.startswith("#"):
                continue
            path = target.split("#", 1)[0]
            if not (document.parent / path).exists():
                raise SystemExit(f"Broken local link in {document.relative_to(ROOT)}: {target}")
    print("Local documentation links verified", flush=True)


def check_static(msrv, arch=None):
    check_provenance()
    check_docs()
    target = build_oracle.cargo_target(arch)
    run(sys.executable, "-I", ROOT / "tools/partition_test.py")
    run("cargo", "fmt", *SELECT, "--", "--check")
    run("cargo", f"+{lint_toolchain()}", "clippy", *CARGO, *SELECT, *target, "--all-targets", "--all-features",
        "--", "-D", "warnings")
    if msrv:
        run("cargo", f"+{rust_version()}", "check", *CARGO, *SELECT, *target, "--all-targets",
            "--all-features")


def check_tests(oracle_variants, baseline, msrv, no_simd=False, arch=None, part=None):
    env = dict(os.environ)
    for name in SIMD_VARIABLES:
        env.pop(name, None)
    target = build_oracle.cargo_target(arch)
    if arch is not None:
        env["ROSETTA_ADVERTISE_AVX"] = "1"
    # Runs: (description, features, environment). Without an oracle, --no-simd
    # tests the scalar translation (ADR 0008), and the default the SIMD build
    # at the level the host reports.
    runs = []
    shard = None
    if part is not None:
        group = "+".join(oracle_variants) or "no-oracle"
        group += ("-no-simd" if no_simd else "") + (f"-{arch}" if arch else "")
        shard = partition.Partition(*part, HEAVY_TARGETS, ROOT, group)
    if oracle_variants:
        jobs = str(os.cpu_count() or 4)
        for variant in oracle_variants:
            simd = build_oracle.VARIANTS[variant].get("simd", False)
            rust_lib = build_oracle.rust_staticlib(arch, simd=simd)
            directory = build_oracle.build(variant, jobs, fresh=False, rust_lib=rust_lib,
                                           arch=arch)
            run(sys.executable, ROOT / "tools/unit_dependencies.py", "--check", "--variant",
                directory.name)
            if baseline and not simd and (shard is None or shard.index == shard.count):
                run(sys.executable, ROOT / "tools/oracle_baseline.py", "--variant", directory.name)
            variant_env = {**env, "LIBWEBP_ORACLE_DIR": str(directory)}
            if simd:
                for level in SIMD_MODES[build_oracle.target_arch(arch)]:
                    runs.append((f"{variant}, SIMD mode LIBWEBP_SIMD_LEVEL={level}",
                                 ["--features", "oracle"],
                                 {**variant_env, "LIBWEBP_SIMD_LEVEL": level}))
            else:
                runs.append((f"{variant}, scalar build",
                             ["--no-default-features", "--features", "oracle"], variant_env))
    else:
        env.pop("LIBWEBP_ORACLE_DIR", None)
        runs.append(("no oracle", ["--no-default-features"] if no_simd else [], env))
    problems = []
    for description, features, run_env in runs:
        print(f"+ Gate run: {description}", flush=True)
        for profile in PROFILES:
            for package in PACKAGES:
                arguments = [*CARGO, "-p", package, *target, *profile, *features]
                if shard is None:
                    run("cargo", "test", *arguments, env=run_env)
                else:
                    label = f"{description}, {' '.join(profile) or 'dev profile'}, {package}"
                    problems += shard.test(label, arguments, run_env)
    if shard is not None:
        shard.check_heavy()
        if problems:
            raise SystemExit("Partition failed:\n" + "\n".join(problems))
    if msrv:
        toolchain = f"+{rust_version()}"
        _, features, run_env = runs[0]
        for package in PACKAGES:
            run("cargo", toolchain, "build", *CARGO, "-p", package, *target, "--all-targets", *features)
            run("cargo", toolchain, "test", *CARGO, "-p", package, *target, *features, env=run_env)


def partition_argument(value):
    try:
        return partition.parse(value)
    except ValueError as error:
        raise argparse.ArgumentTypeError(str(error)) from None


def main():
    parser = argparse.ArgumentParser(description=__doc__,
                                     formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--stage", choices=["all", "static", "test"], default="all")
    parser.add_argument("--oracle", action="store_true",
                        help="build the oracle and require it in the differential tests")
    parser.add_argument("--oracle-variant", choices=list(build_oracle.VARIANTS),
                        help="run only this oracle variant (default for --oracle: release and "
                             "release-simd); implies --oracle")
    parser.add_argument("--baseline", action="store_true",
                        help="also run tools/oracle_baseline.py; implies --oracle")
    parser.add_argument("--arch", choices=list(build_oracle.CROSS_ARCHES),
                        help="check this architecture on an ARM64 Mac (Rosetta 2)")
    parser.add_argument("--msrv", action="store_true",
                        help="also build and test with the toolchain named by rust-version")
    parser.add_argument("--partition", type=partition_argument, metavar="K/N",
                        help="test stage: run only the K-th of N disjoint shares of the tests "
                             "(tools/partition.py)")
    parser.add_argument("--no-simd", action="store_true",
                        help="test only the scalar translation without the SIMD modules "
                             "(--no-default-features, ADR 0008); with --oracle, only the "
                             "scalar variant")
    args = parser.parse_args()
    if args.partition is not None and (args.msrv or args.stage != "test"):
        parser.error("--partition applies to --stage test without --msrv")
    oracle_variants = []
    if args.oracle_variant:
        oracle_variants = [args.oracle_variant]
    elif args.oracle or args.baseline:
        oracle_variants = ["release"] if args.no_simd else ["release", "release-simd"]
    if args.no_simd and any(build_oracle.VARIANTS[v].get("simd") for v in oracle_variants):
        raise SystemExit("--no-simd cannot run a SIMD oracle variant")
    if args.stage in ("all", "static"):
        check_static(args.msrv, args.arch)
    else:
        check_provenance()
    if args.stage in ("all", "test"):
        check_tests(oracle_variants, args.baseline, args.msrv, args.no_simd, args.arch, args.partition)
    run("git", "diff", "--check")
    run("git", "diff", "--cached", "--check")


if __name__ == "__main__":
    main()
