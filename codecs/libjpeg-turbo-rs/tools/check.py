#!/usr/bin/env python3
"""Run the repository checks: provenance, skeleton, links, formatting, Clippy, tests.

Stages:
  static  upstream pin, module skeleton (tools/units.py), pool inventory
          (tools/pools.py), documentation links, `cargo fmt --check`, Clippy
          with -D warnings on all targets, with all features and without the
          default ones
  test    `cargo test` in the dev, release and checked profiles
  all     both (default)

--oracle builds the C oracle (tools/build_oracle.py), verifies the bit-test
inventory and runs the in-scope djpeg bit tests against it
(tools/bittests.py), fetches the ISO/IEC 10918-2 compliance data
(tools/fetch_t83.py, which reuses a verified zip in build/t83), then sets
LIBJPEG_ORACLE_DIR and LIBJPEG_T83_DIR and enables the `oracle` Cargo
feature, so that differential and conformance tests fail instead of skipping
when they cannot run. --oracle-variant picks the variant (default: release)
and implies --oracle. --msrv adds a build and test run with the toolchain named by
rust-version.

The crate's features follow the oracle (ADR 0007): the reference variants
test the crate without default features, the reference configuration; the
simd variant tests it with the default `simd` feature in each SIMD mode of
the architecture (ADR 0008), with the same environment for the port and the
oracle, and sets LIBJPEG_EXPECT_SIMD to the instruction set that the dispatch
test must find selected:

  aarch64  neon; none (JSIMD_FORCENONE=1)
  x86_64   avx2; sse2 (JSIMD_FORCESSE2=1); none (JSIMD_FORCENONE=1)

Without an oracle, the tests run with the default features, plus once without
them in the dev profile; the conformance tests run if build/t83 holds the data
and skip otherwise.

--arch x86_64 checks the x86-64 build on an ARM64 Mac through Rosetta 2: Cargo
builds for x86_64-apple-darwin, the oracle is tools/build_oracle.py's
--arch x86_64 variant, and ROSETTA_ADVERTISE_AVX=1 lets Rosetta report AVX2.

--partition K/N runs only the K-th of N disjoint shares of the test targets of
every `cargo test` invocation (`cargo xtask partition`), so that the hosted oracle jobs
stay within the nightly tier's 60 minutes per job (engine ADR-0027, amendment
2026-11-17); the N partitions together run every test once, and each writes a
record under build/partitions/ that `cargo xtask partition verify --granularity target`
checks for completeness. Every partition runs the in-scope bit tests
(tools/bittests.py --check --run): they write bittests-port.txt, the input of
tests/wp7_bittests.rs.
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
import fetch_t83  # noqa: E402
import pools  # noqa: E402
import units  # noqa: E402

CARGO = ["--locked", "--offline"]
PROFILES = [[], ["--release"], ["--profile", "checked"]]
# The SIMD modes of each architecture: the value of LIBJPEG_EXPECT_SIMD and
# the variables that select the mode in the port and the oracle.
SIMD_MODES = {
    "aarch64": [("neon", {}), ("none", {"JSIMD_FORCENONE": "1"})],
    "x86_64": [("avx2", {}), ("sse2", {"JSIMD_FORCESSE2": "1"}),
               ("none", {"JSIMD_FORCENONE": "1"})],
}
SIMD_VARIABLES = ["JSIMD_FORCENONE", "JSIMD_FORCESSE2", "LIBJPEG_EXPECT_SIMD"]
# The slowest test targets of the hosted oracle jobs (nightly 44066960183,
# 2026-11-17, macOS with the asan-ubsan oracle), slowest first. --partition
# deals them out before the other targets, so that no partition gets several
# of them; the list only orders the deal, and a target that no longer exists
# fails the stage (`cargo xtask partition check-heavy`).
HEAVY_TARGETS = [
    "test:wp2_header",
    "test:wp6_api",
    "test:wp9_simd",
    "test:wp4_coefidct",
    "test:wp4_idct",
    "test:wp3_entropy",
    "test:wp5_decode",
    "test:wp8_decode",
]


def run(*args, env=None):
    print("+ " + " ".join(map(str, args)), flush=True)
    subprocess.run(list(map(str, args)), cwd=ROOT, env=env, check=True)


def output(*args):
    return subprocess.run(list(map(str, args)), cwd=ROOT, check=True,
                          stdout=subprocess.PIPE, universal_newlines=True).stdout


def xtask_env():
    env = dict(os.environ)
    env.pop("RUSTUP_TOOLCHAIN", None)
    return env


def rust_version():
    return subprocess.check_output(
        ["cargo", "run", "--frozen", "-p", "ferrisma-xtask", "--", "lint", "--codec", "jpeg", "--print-msrv"],
        cwd=ROOT,
        env=xtask_env(),
        text=True,
    ).strip()


def check_upstream():
    """The submodule sits at the pinned commit and is unmodified."""
    run("cargo", "run", "--frozen", "-p", "ferrisma-xtask", "--", "provenance", "--codec", "jpeg")


def check_skeleton():
    problems = units.verify(units.load())
    if problems:
        raise SystemExit("\n".join(problems))
    print("Module skeleton verified", flush=True)


def check_pools():
    problems, count = pools.verify()
    if problems:
        raise SystemExit("\n".join(problems))
    print(f"Pool inventory verified: {count} allocation calls", flush=True)


def check_docs():
    run("cargo", "run", "--frozen", "-p", "ferrisma-xtask", "--", "docs-links", "--codec", "jpeg", env=xtask_env())


def cargo_target(arch):
    """Cargo's --target for tools/build_oracle.py's --arch, if any."""
    if arch is None:
        return []
    return ["--target", build_oracle.CROSS_ARCHES[arch]["rust_target"]]


def check_static(msrv, arch):
    check_upstream()
    check_skeleton()
    check_pools()
    check_docs()
    target = cargo_target(arch)
    run(
        "cargo", "run", "--frozen", "-p", "ferrisma-xtask", "--",
        "lint", "--codec", "jpeg", *(["--msrv"] if msrv else []), *target,
        env=xtask_env(),
    )


def check_tests(oracle_variant, msrv, arch, part=None):
    env = dict(os.environ)
    for name in SIMD_VARIABLES:
        env.pop(name, None)
    target = cargo_target(arch)
    if arch is not None:
        env["ROSETTA_ADVERTISE_AVX"] = "1"
    features = []
    modes = [(None, env)]
    shard_group = None
    shard_runs = 0
    if part is not None:
        shard_group = (oracle_variant or "no-oracle") + (f"-{arch}" if arch else "")
    if oracle_variant:
        jobs = str(os.cpu_count() or 4)
        directory = build_oracle.build(oracle_variant, jobs, fresh=False, arch=arch)
        run(sys.executable, ROOT / "tools/bittests.py", "--check", "--run",
            "--variant", oracle_variant, "--jobs", jobs,
            *(["--arch", arch] if arch is not None else []), env=env)
        env["LIBJPEG_ORACLE_DIR"] = str(directory)
        env["LIBJPEG_T83_DIR"] = str(fetch_t83.fetch(fetch_t83.DEFAULT_DIR))
        if build_oracle.VARIANTS[oracle_variant]["simd"]:
            features = ["--features", "oracle"]
            modes = [(expected, {**env, **variables, "LIBJPEG_EXPECT_SIMD": expected})
                     for expected, variables in SIMD_MODES[build_oracle.target_arch(arch)]]
        else:
            features = ["--no-default-features", "--features", "oracle"]
    else:
        env.pop("LIBJPEG_ORACLE_DIR", None)
        env.pop("LIBJPEG_T83_DIR", None)
    problems = []

    def test(label, cargo_args, run_env):
        nonlocal shard_runs
        if part is None:
            run("cargo", "test", *cargo_args, env=run_env)
            return
        index, count = part
        cmd = [
            "cargo", "run", "--frozen", "-p", "ferrisma-xtask", "--",
            "partition", "run", "--granularity", "target",
            "--partition", f"{index}/{count}",
            "--group", shard_group,
            "--label", label,
            "--rotation", str(shard_runs),
            "--root", str(ROOT),
            *(["--append"] if shard_runs > 0 else []),
            *[arg for target_name in HEAVY_TARGETS for arg in ("--heavy", target_name)],
            "--", *cargo_args,
        ]
        shard_runs += 1
        print("+ " + " ".join(map(str, cmd)), flush=True)
        result = subprocess.run(cmd, cwd=ROOT, env=run_env, check=False)
        if result.returncode != 0:
            problems.append(f"{label}: partition {index}/{count} failed")

    for expected, mode in modes:
        settings = []
        if expected is not None:
            settings = [f"{name}={mode[name]}" for name in SIMD_VARIABLES if name in mode]
            print("+ SIMD mode: " + " ".join(settings), flush=True)
        for profile in PROFILES:
            label = ", ".join([*settings, " ".join(profile) or "dev profile"])
            test(label, [*CARGO, *target, *profile, *features], mode)
    if not oracle_variant:
        test("no default features, dev profile", [*CARGO, *target, "--no-default-features"], env)
    if part is not None:
        index, count = part
        if shard_runs > 0:
            run(
                "cargo", "run", "--frozen", "-p", "ferrisma-xtask", "--",
                "partition", "check-heavy",
                "--root", str(ROOT),
                "--group", shard_group,
                "--partition", f"{index}/{count}",
                *[arg for target_name in HEAVY_TARGETS for arg in ("--heavy", target_name)],
                env=xtask_env(),
            )
        if problems:
            raise SystemExit("Partition failed:\n" + "\n".join(problems))
    if msrv:
        toolchain = f"+{rust_version()}"
        run("cargo", toolchain, "build", *CARGO, *target, "--all-targets", *features)
        run("cargo", toolchain, "test", *CARGO, *target, *features, env=modes[0][1])


def partition_argument(value):
    match = re.fullmatch(r"([1-9][0-9]*)/([1-9][0-9]*)", value)
    if not match or int(match[1]) > int(match[2]):
        raise argparse.ArgumentTypeError(f"expected K/N with 1 <= K <= N, not {value!r}")
    return int(match[1]), int(match[2])


def main():
    parser = argparse.ArgumentParser(description=__doc__,
                                     formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--stage", choices=["all", "static", "test"], default="all")
    parser.add_argument("--oracle", action="store_true",
                        help="build the oracle, run the bit tests and require the oracle in tests")
    parser.add_argument("--oracle-variant", choices=list(build_oracle.VARIANTS),
                        help="oracle variant for --oracle (default: release); implies --oracle")
    parser.add_argument("--msrv", action="store_true",
                        help="also build and test with the toolchain named by rust-version")
    parser.add_argument("--arch", choices=list(build_oracle.CROSS_ARCHES),
                        help="check this architecture on an ARM64 Mac (Rosetta 2)")
    parser.add_argument("--partition", type=partition_argument, metavar="K/N",
                        help="test stage: run only the K-th of N disjoint shares of the tests "
                             "(cargo xtask partition)")
    args = parser.parse_args()
    if args.partition is not None and (args.msrv or args.stage != "test"):
        parser.error("--partition applies to --stage test without --msrv")
    oracle_variant = None
    if args.oracle or args.oracle_variant:
        oracle_variant = args.oracle_variant or "release"
    if args.stage in ("all", "static"):
        check_static(args.msrv, args.arch)
    else:
        check_upstream()
        check_skeleton()
    if args.stage in ("all", "test"):
        check_tests(oracle_variant, args.msrv, args.arch, args.partition)
    run("git", "diff", "--check")
    run("git", "diff", "--cached", "--check")


if __name__ == "__main__":
    main()
