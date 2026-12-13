#!/usr/bin/env python3
"""Validate the pinned source, Rust port, and original C++ differential oracle."""

import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess

from brotli_check_support import prepare as prepare_brotli_observers

ROOT = Path(__file__).resolve().parent.parent


def run(*args, env=None):
    print("+ " + " ".join(map(str, args)), flush=True)
    subprocess.run(list(map(str, args)), cwd=ROOT, env=env, check=True)


def git(*args):
    return subprocess.check_output(["git", *map(str, args)], cwd=ROOT, text=True).strip()


def check_codegen():
    # The gate builds what ships (ADR 0002, 2026-11-16): the engine and every
    # dependent build this crate from the workspace root, where a Cargo
    # configuration in this directory does not apply. Rustflags here would
    # make the gate compile code that nobody ships.
    for name in ("config.toml", "config"):
        if (ROOT / ".cargo" / name).exists():
            raise SystemExit(f".cargo/{name}: the port takes no Cargo configuration of its own; "
                             "the gate must build with the code generation that ships")
    for name in ("RUSTFLAGS", "CARGO_ENCODED_RUSTFLAGS", "CARGO_BUILD_RUSTFLAGS"):
        if os.environ.get(name):
            print(f"Note: {name} is set; this run does not build what ships", flush=True)


def check_source():
    check_codegen()
    pin = json.loads((ROOT / "upstream.json").read_text())
    source = ROOT / pin["path"]
    revision = git("-C", source, "rev-parse", "HEAD")
    if revision != pin["revision"]:
        raise SystemExit(f"Upstream revision mismatch: {revision} != {pin['revision']}")
    entry = git("ls-files", "--stage", "--", pin["path"]).split()
    if len(entry) < 3 or entry[0] != "160000" or entry[1] != pin["revision"]:
        raise SystemExit("The Git submodule entry does not match upstream.json")
    dirty = git("-C", source, "status", "--porcelain", "--untracked-files=normal", "--ignore-submodules=none")
    if dirty:
        raise SystemExit(f"Upstream source must stay unmodified:\n{dirty}")
    highway = source / "third_party/highway"
    expected = git("-C", source, "ls-tree", "HEAD", "third_party/highway").split()[2]
    if not (highway / "hwy/base.h").is_file():
        raise SystemExit("Initialize upstream's third_party/highway submodule; see CONTRIBUTING.md")
    if git("-C", highway, "rev-parse", "HEAD") != expected:
        raise SystemExit("Highway revision does not match upstream's submodule pin")
    brotli = source / "third_party/brotli"
    expected = git("-C", source, "ls-tree", "HEAD", "third_party/brotli").split()[2]
    if not (brotli / "c/include/brotli/encode.h").is_file():
        raise SystemExit("Initialize upstream's third_party/brotli submodule; see CONTRIBUTING.md")
    if git("-C", brotli, "rev-parse", "HEAD") != expected:
        raise SystemExit("Brotli revision does not match upstream's submodule pin")
    skcms = source / "third_party/skcms"
    expected = git("-C", source, "ls-tree", "HEAD", "third_party/skcms").split()[2]
    if not (skcms / "skcms.h").is_file():
        raise SystemExit("Initialize upstream's third_party/skcms submodule; see CONTRIBUTING.md")
    if git("-C", skcms, "rev-parse", "HEAD") != expected:
        raise SystemExit("skcms revision does not match upstream's submodule pin")
    for name in ("LICENSE", "PATENTS"):
        if (ROOT / name).read_bytes() != (source / name).read_bytes():
            raise SystemExit(f"{name} differs from the pinned upstream notice")
    if (ROOT / "licenses/HIGHWAY-BSD-3-Clause.txt").read_bytes() != (highway / "LICENSE-BSD3").read_bytes():
        raise SystemExit("The translated Highway helper's notice differs from upstream")
    if (ROOT / "licenses/SKCMS-BSD-3-Clause.txt").read_bytes() != (skcms / "LICENSE").read_bytes():
        raise SystemExit("The translated skcms notice differs from upstream")
    if (ROOT / "licenses/BROTLI-MIT.txt").read_bytes() != (brotli / "LICENSE").read_bytes():
        raise SystemExit("The translated Brotli notice differs from upstream")
    sort_reference = ROOT / "tools/reference/libcxx"
    sort_pin = json.loads((sort_reference / "source.json").read_text())
    for name, expected in sort_pin["files"].items():
        if hashlib.sha256((sort_reference / name).read_bytes()).hexdigest() != expected:
            raise SystemExit(f"libc++ reference snapshot mismatch: {name}")
    print(f"Pinned source and notices verified: {revision}", flush=True)


def check_docs():
    documents = [ROOT / name for name in ("README.md", "CONTRIBUTING.md", "AGENTS.md")]
    documents.extend((ROOT / "docs").rglob("*.md"))
    for document in documents:
        for target in re.findall(r"\[[^\]]*\]\(([^)]+)\)", document.read_text()):
            if "://" in target or target.startswith("#"):
                continue
            path = target.split("#", 1)[0]
            if not (document.parent / path).exists():
                raise SystemExit(f"Broken local link in {document.relative_to(ROOT)}: {target}")
    print("Local documentation links verified", flush=True)


def lint_toolchain():
    # The one Rust version Clippy runs at, in CI and locally: tools/lint-toolchain
    # at the repository root (ADR-0027, amendment 2026-11-15). Raise it only as a
    # deliberate change together with the lint fixes it needs.
    return (ROOT.parent.parent / "tools" / "lint-toolchain").read_text().strip()


def rust_version():
    return re.search(r'^rust-version = "([^"]+)"$', (ROOT / "Cargo.toml").read_text(), re.M)[1]


def release_only_tests():
    # Tests compiled only without debug assertions are absent from the checked
    # profile, so their whole binaries also run in an ordinary release build.
    return sorted(path.stem for path in (ROOT / "tests").glob("*.rs")
                  if "cfg(not(debug_assertions))" in path.read_text())


# The library and the C ABI crate in abi/ (owner decision 2026-11-08, issue #496).
# Formatting, Clippy, MSRV and release builds cover both packages together.
PACKAGES = ["ferrisma-libjxl", "ferrisma-libjxl-abi"]
SELECT = [argument for package in PACKAGES for argument in ("-p", package)]


def check_static(msrv):
    check_docs()
    # The tiers, partitions and hosted plan of the test stage (ADR-0027).
    run("python3", "tools/check_test.py")
    run("cargo", "fmt", *SELECT, "--", "--check")
    run("cargo", f"+{lint_toolchain()}", "clippy", "--locked", "--offline", *SELECT, "--all-targets", "--all-features", "--", "-D", "warnings")
    if msrv:
        run("cargo", f"+{rust_version()}", "check", "--locked", "--offline", *SELECT, "--all-targets", "--all-features")
    run("cargo", "build", "--locked", "--offline", "--release", *SELECT, "--all-targets", "--all-features")
    for name in release_only_tests():
        run("cargo", "test", "--locked", "--offline", "--release", "-p", "ferrisma-libjxl", "--all-features", "--test", name)
    # codegen check
    check_attribute_context()
    # end codegen check


# codegen check: one attribute context per kernel on x86-64 (ADR 0004).
# Port functions that call a core::arch x86 intrinsic out of line (or libm's
# fmaf) run their vector operations outside the AVX2 attribute context. The
# port's skcms engines (jxl::skcms) are held to zero too since the HSW
# helpers were brought into the engine's context (ADR 0004, "The skcms HSW
# engine in its attribute context").
CODEGEN_EXAMPLES = ["encode_lossy", "encode_lossless", "conformance_decode"]


def check_attribute_context():
    import platform
    machine = platform.machine()
    if machine in ("x86_64", "AMD64"):
        target = None
    elif platform.system() == "Darwin":
        target = "x86_64-apple-darwin"
    else:
        print("Attribute-context check skipped: no x86-64 build on this host", flush=True)
        return
    build = ["cargo", "build", "--locked", "--offline", "--release", "-p", "ferrisma-libjxl"]
    for name in CODEGEN_EXAMPLES:
        build += ["--example", name]
    if target is not None:
        build += ["--target", target]
    run(*build)
    metadata = json.loads(subprocess.check_output(
        ["cargo", "metadata", "--format-version", "1", "--no-deps", "--offline"], cwd=ROOT, text=True))
    out = Path(metadata["target_directory"]) / (target or "") / "release" / "examples"
    failures = []
    for name in CODEGEN_EXAMPLES:
        disassembly = subprocess.check_output(
            ["objdump", "-d", "--no-show-raw-insn", "-C", str(out / name)], text=True)
        counts = {}
        function = ""
        for line in disassembly.splitlines():
            header = re.match(r"^[0-9a-f]+ <(.*)>:$", line)
            if header:
                function = header[1]
                continue
            if not re.search(r"\bcall", line):
                continue
            if "core_arch::x86::" in line or re.search(r"\bfmaf\b", line):
                module = "::".join(function.lstrip("<").split("::")[:3])
                counts[module] = counts.get(module, 0) + 1
        port = {m: n for m, n in counts.items() if m.startswith(("jxl::jxl::", "jxl::skcms::"))}
        print(f"{name}: out-of-line x86 intrinsic and fmaf calls per module: {counts or 'none'}", flush=True)
        if port:
            failures.append(f"{name}: {port}")
    if failures:
        raise SystemExit("Kernel code outside the AVX2 attribute context (port ADR 0004, "
                         "\"One attribute context per kernel on x86-64\"): " + "; ".join(failures))
# end codegen check


def cross_processor(arch, build):
    """CMake arguments that make an Apple cross build see the target processor.

    O9 (owner decision 2026-11-15, port ADR 0004): upstream's
    third_party/skcms.cmake compiles skcms's HSW (and SKX) engine only when
    CMAKE_SYSTEM_PROCESSOR is x86_64. On an ARM64 Mac CMake sets it to the
    host's arm64 and ignores a -DCMAKE_SYSTEM_PROCESSOR given without a
    CMAKE_SYSTEM_NAME (it is a cross-compilation setting), so the cross
    build left both engines out. CMAKE_APPLE_SILICON_PROCESSOR is CMake's
    own switch for this case: it makes the host processor, and therefore
    CMAKE_SYSTEM_PROCESSOR, x86_64 without entering cross-compiling mode,
    as on a native x86-64 Mac. The original's source is untouched. CMake
    records the processor once per build directory, so a directory
    configured before is configured afresh.
    """
    for recorded in build.glob("CMakeFiles/*/CMakeSystem.cmake"):
        if f'set(CMAKE_SYSTEM_PROCESSOR "{arch}")' not in recorded.read_text():
            shutil.rmtree(build / "CMakeFiles")
            (build / "CMakeCache.txt").unlink(missing_ok=True)
            break
    return [f"-DCMAKE_APPLE_SILICON_PROCESSOR={arch}"]


def require_processor(arch, build):
    """Fail unless the configured cross build recorded the target processor.

    O9 holds only while CMake honors cross_processor's switch: a build that
    still records the host's arm64 compiles skcms without its HSW and SKX
    engines and passes silently. Checked after each configure step.
    """
    recorded = [path.read_text() for path in build.glob("CMakeFiles/*/CMakeSystem.cmake")]
    if not recorded or any(f'set(CMAKE_SYSTEM_PROCESSOR "{arch}")' not in text for text in recorded):
        raise SystemExit(f"{build}: CMake did not record CMAKE_SYSTEM_PROCESSOR {arch} (O9, port ADR 0004)")
    print(f"{build.name}: CMAKE_SYSTEM_PROCESSOR is {arch} (O9)", flush=True)


# --toolchain: the Rust toolchain of the oracle and test stages (port ADR 0002,
# "Results that depend on the Rust compiler", 2026-11-15). None keeps
# rust-toolchain.toml's pinned nightly and Cargo's default target directory.
# Another toolchain runs every Cargo command of those stages, including the
# Rust library that the oracle's jxl_abi_rust links, with RUSTUP_TOOLCHAIN in
# target/rust-<toolchain>, so its builds never replace the pinned nightly's.
RUST_TOOLCHAIN = None


def rust_target_dir():
    return ROOT / "target" / f"rust-{RUST_TOOLCHAIN}" if RUST_TOOLCHAIN else ROOT / "target"


def use_toolchain(name):
    global RUST_TOOLCHAIN
    RUST_TOOLCHAIN = name
    os.environ["RUSTUP_TOOLCHAIN"] = name
    os.environ["CARGO_TARGET_DIR"] = str(rust_target_dir())
    version = subprocess.check_output(["rustc", "-vV"], text=True)
    print(f"Rust toolchain {name}: " + "; ".join(line for line in version.splitlines()
                                                 if line.startswith(("release:", "LLVM version:"))), flush=True)


def cross_arguments(target, build):
    """CMake arguments for an oracle of another Apple architecture (run under Rosetta)."""
    if target is None:
        return []
    arch = {"x86_64-apple-darwin": "x86_64"}[target]
    # Compiler wrappers also carry -arch into the helper links that
    # tools/*_reference.py derive from compile_commands.json.
    build.mkdir(parents=True, exist_ok=True)
    wrappers = []
    for name in ("clang", "clang++"):
        wrapper = build / f"{arch}-{name}"
        compiler = subprocess.check_output(["xcrun", "-f", name], text=True).strip()
        wrapper.write_text(f'#!/bin/sh\ncase " $* " in *" -arch "*) exec "{compiler}" "$@";; esac\n'
                           f'exec "{compiler}" -arch {arch} "$@"\n')
        wrapper.chmod(0o755)
        wrappers.append(wrapper)
    return [f"-DCMAKE_OSX_ARCHITECTURES={arch}", *cross_processor(arch, build), f"-DORACLE_RUST_TARGET={target}",
            f"-DCMAKE_C_COMPILER={wrappers[0]}", f"-DCMAKE_CXX_COMPILER={wrappers[1]}"]


def build_reference_variant(target):
    """The second scalar reference of D8/O1: the oracle without its per-TU numeric pins."""
    suffix = "" if target is None else "-" + target.split("-")[0]
    build = ROOT / "target" / f"oracle-o3{suffix}"
    run("cmake", "-S", "tools/oracle", "-B", build, "-DCMAKE_BUILD_TYPE=Release",
        "-DORACLE_SANITIZERS=OFF", "-DORACLE_REFERENCE_PINS=OFF", *cross_arguments(target, build),
        f"-DORACLE_RUST_TARGET_DIR={rust_target_dir()}")
    if target is not None:
        require_processor(target.split("-")[0], build)
    run("cmake", "--build", build, "--target", "jxl_oracle", "--parallel", "4")
    return build / "jxl_oracle"


def build_oracle(sanitizers, target=None):
    suffix = "" if target is None else "-" + target.split("-")[0]
    build = ROOT / "target" / (("oracle-asan" if sanitizers else "oracle") + suffix)
    run("cmake", "-S", "tools/oracle", "-B", build, "-DCMAKE_BUILD_TYPE=Release",
        f"-DORACLE_SANITIZERS={'ON' if sanitizers else 'OFF'}", "-DORACLE_REFERENCE_PINS=ON",
        *cross_arguments(target, build), f"-DORACLE_RUST_TARGET_DIR={rust_target_dir()}")
    if target is not None:
        require_processor(target.split("-")[0], build)
    run("cmake", "--build", build, "--target", "jxl_oracle", "--parallel", "4")
    variant = build_reference_variant(target)
    from skcms_fitting_reference import build_private as build_fitting_private
    from skcms_parser_reference import build_private as build_parser_private
    from skcms_transform_reference import build_private as build_transform_private
    from default_cms_reference import build_contexts as build_default_cms_contexts
    transform_helper = build_transform_private(build)
    helper = build_fitting_private(build)
    build_parser_private(build)
    default_cms_public, default_cms_private = build_default_cms_contexts(build)
    env = dict(os.environ, JXL_CPP_ORACLE=str(build / "jxl_oracle"),
               JXL_CPP_ORACLE_O3=str(variant),
               JXL_SKCMS_FITTING_ORACLE=str(helper),
               JXL_SKCMS_TRANSFORM_ORACLE=str(transform_helper),
               JXL_DEFAULT_CMS_ORACLE=str(default_cms_public),
               JXL_DEFAULT_CMS_PRIVATE_ORACLE=str(default_cms_private),
               JXL_DEFAULT_CMS_CAPTURE=str(build / "default-cms-corpus"),
               JXL_DECODER_PUBLIC_CAPTURE=str(build / "decoder-public-corpus"))
    env.update(prepare_brotli_observers(sanitizers, None if target is None else target.split("-")[0]))
    return env


def build_simd_oracle(rust_target=None):
    # The NEON (AArch64) or AVX2 (x86-64) variant of the original for the
    # SIMD paths (ADR 0004); the SIMD_TESTS binaries read JXL_CPP_ORACLE_SIMD.
    # x86-64 under Rosetta 2 reports AVX2 only with ROSETTA_ADVERTISE_AVX=1;
    # check_tests sets it for the SIMD_TESTS binaries alone.
    import platform
    machine = "x86_64" if rust_target and rust_target.startswith("x86_64") else platform.machine()
    target = {"arm64": "NEON", "aarch64": "NEON", "x86_64": "AVX2", "AMD64": "AVX2"}.get(machine)
    if target is None:
        raise SystemExit(f"No SIMD oracle target for {machine}")
    build = ROOT / "target" / f"oracle-{target.lower()}"
    cross = (["-DCMAKE_OSX_ARCHITECTURES=x86_64", *cross_processor("x86_64", build)]
             if machine == "x86_64" and platform.machine() != "x86_64" else [])
    run("cmake", "-S", "tools/oracle", "-B", build, "-DCMAKE_BUILD_TYPE=Release", f"-DORACLE_HWY_TARGET={target}", *cross)
    if cross:
        require_processor("x86_64", build)
    run("cmake", "--build", build, "--target", "jxl_oracle", "--parallel", "4")
    return {"JXL_CPP_ORACLE_SIMD": str(build / "jxl_oracle")}


# The SIMD parity binaries (ADR 0004), which need the SIMD oracle and, under
# Rosetta 2, ROSETTA_ADVERTISE_AVX.
SIMD_TESTS = ["simd_parity", "simd_render", "simd_vardct"]
# public gate: whole decodes through the public decoder (ADR 0004 condition (b)).
SIMD_TESTS += ["simd_public"]
# end public gate
# modular
SIMD_TESTS += ["simd_modular"]
# end modular
# stages2
SIMD_TESTS += ["simd_stages2"]
# end stages2
# color
SIMD_TESTS += ["simd_color"]
# end color
# threads: worker-count independence of whole public decodes (ADR 0003).
SIMD_TESTS += ["simd_threads"]
# end threads
# encoder simd: the encoder's SIMD kernels (ADR 0004, "Encoder path").
SIMD_TESTS += ["simd_encoder"]
# end encoder simd
# encoder acs: the encoder's AC strategy search (ADR 0004, "Encoder path").
SIMD_TESTS += ["simd_encoder_acs"]
# end encoder acs
# encoder cfl: the encoder's chroma-from-luma SIMD kernels (ADR 0004, "Encoder path").
SIMD_TESTS += ["simd_encoder_cfl"]
# end encoder cfl
# encoder entropy: the encoder's smaller SIMD exports (ADR 0004, "Encoder path").
SIMD_TESTS += ["simd_encoder_entropy"]
# end encoder entropy
# encoder aq: the SIMD AdaptiveQuantizationMap (ADR 0004, "Encoder path").
SIMD_TESTS += ["simd_encoder_aq"]
# end encoder aq
# encoder selection: whole encodes with the encoder's SIMD target forced (ADR 0004, "Encoder selection").
SIMD_TESTS += ["simd_encoder_public"]
# end encoder selection
SIMD_TEST_ARGS = [argument for name in SIMD_TESTS for argument in ("--test", name)]


def check_tests(env, partition, filter, target=None, keep_going=False, tier=None, record=None, list_only=False):
    # public gate: ADR 0004 "Decoder path" condition (c). The scalar gate
    # forces the scalar decoder path, whatever hwy::DECODER_SELECTS_SIMD
    # says; the oracle test builds read it (hwy::scalar_forced_by_environment)
    # and only an explicit set_decoder_simd_for_test, as in the SIMD
    # binaries, selects a SIMD target.
    env = dict(env, JXL_DECODER_TARGET="scalar")
    # end public gate
    # encoder selection: ADR 0004 "Encoder path" condition (d). The scalar
    # gate forces the scalar encoder path, whatever hwy::ENCODER_SELECTS_SIMD
    # says (hwy::encoder_scalar_forced_by_environment); the SIMD binaries
    # select their target with set_encoder_simd_for_test, which wins.
    env = dict(env, JXL_ENCODER_TARGET="scalar")
    # end encoder selection
    test = ["cargo", "test", "--locked", "--offline", "--profile", "checked", "--all-features"]
    if target is not None:
        test += ["--target", target]
    if keep_going:
        test.append("--no-fail-fast")

    def listing(*selection):
        print(f"+ {' '.join([*test, *selection])} -- --list --format terse", flush=True)
        listing = subprocess.run([*test, *selection, "--", "--list", "--format", "terse"], cwd=ROOT, env=env,
                                 stdout=subprocess.PIPE, text=True, check=True).stdout
        # One line per test and binary: a name that several binaries share
        # occurs once per binary.
        return [line.removesuffix(": test") for line in listing.splitlines() if line.endswith(": test")]

    def listed(*selection):
        return sorted(set(listing(*selection)))

    # The SIMD parity binaries (SIMD_TESTS) run as their own invocation, with
    # --no-fail-fast, after the other tests and even when those fail: cargo
    # otherwise stops at the first failing test binary, and the later SIMD
    # binaries would report nothing (hosted AVX2 run of 2026-11-14). The
    # stage still fails when any test fails. A test of the same name in
    # another binary would move with the SIMD group.
    # Under Rosetta 2 the SIMD parity tests also need AVX2 reported to their
    # own process; every other test runs without it, so port and original
    # both select skcms's baseline engine there. The cross-built references
    # contain the HSW engine since O9 (cross_processor), so setting
    # ROSETTA_ADVERTISE_AVX=1 for the whole stage compares HSW with HSW as a
    # native x86-64 run does; it is not the default because Rosetta 2
    # mis-executes some AVX code (port ADR 0004, "The skcms HSW engine in its
    # attribute context").
    simd_occurrences = listing(*SIMD_TEST_ARGS)
    simd = sorted(set(simd_occurrences))
    simd_env = dict(env, ROSETTA_ADVERTISE_AVX="1")
    simd_test = test if keep_going else [*test, "--no-fail-fast"]
    skip = [argument for name in simd for argument in ("--skip", name)]
    failures = []
    reported = [0, 0]

    def attempt(*args, env, count=False):
        try:
            if count:
                passed, ignored, returncode = run_counted(*args, env=env)
                reported[0] += passed
                reported[1] += ignored
                if returncode:
                    raise subprocess.CalledProcessError(returncode, args)
            else:
                run(*args, env=env)
        except subprocess.CalledProcessError as error:
            failures.append(error)

    if filter is not None:
        attempt(*test, "--", "--nocapture", filter, *skip, env=env)
        if any(filter in name for name in simd):
            attempt(*simd_test, *SIMD_TEST_ARGS, "--", "--nocapture", filter, env=simd_env)
    elif partition is None and tier is None:
        # --exact makes each --skip match one whole test name.
        attempt(*test, "--", "--nocapture", "--exact", *skip, env=env)
        if simd:
            attempt(*simd_test, *SIMD_TEST_ARGS, "--", "--nocapture", env=simd_env)
    else:
        index, count = partition or (1, 1)
        # Every listed name belongs to exactly one partition. A name shared by
        # several test binaries runs in each of them within that partition.
        occurrences = listing()
        names = sorted(set(occurrences))
        check_named_tests(names)
        chosen = tier_names(names, tier or "all", simd)
        selected = partition_names(chosen, index, count)
        print(f"Tier {tier or 'all'}: {len(chosen)} of {len(names)} test names; "
              f"partition {index}/{count}: {len(selected)}", flush=True)
        if list_only:
            for name in selected:
                print(f"  {name}{' (SIMD)' if name in simd else ''}")
            return
        scalar_selected = [name for name in selected if name not in simd]
        simd_selected = [name for name in selected if name in simd]
        # Fail closed: every selected test must report a result. A scalar
        # name runs in each binary that has it; a SIMD name runs in the SIMD
        # binaries only.
        expected = (sum(occurrences.count(name) for name in scalar_selected)
                    + sum(simd_occurrences.count(name) for name in simd_selected))
        if scalar_selected:
            # Each runner gate runs C++ and Rust concurrently with up to 8
            # worker threads each; running them serially prevents 16 GiB Linux
            # runner OOM kills while keeping all cores busy (issues #360-#365).
            runner_set = set(RUNNER_GATE_TESTS)
            plain_scalar = [name for name in scalar_selected if name not in runner_set]
            runner_scalar = [name for name in scalar_selected if name in runner_set]
            if plain_scalar:
                plain_threads = ["--test-threads=2"] if tier == "deep" else []
                attempt(*test, "--", "--nocapture", *plain_threads, "--exact", *plain_scalar, env=env, count=True)
            if runner_scalar:
                attempt(*test, "--", "--nocapture", "--test-threads=1", "--exact", *runner_scalar, env=env, count=True)
        if simd_selected:
            attempt(*simd_test, *SIMD_TEST_ARGS, "--", "--nocapture", "--exact", *simd_selected, env=simd_env,
                    count=True)
        passed, ignored = reported
        print(f"Selection accounted: {passed} passed and {ignored} ignored of {expected} expected", flush=True)
        if not failures and passed + ignored != expected:
            raise SystemExit(f"The selection ran {passed + ignored} tests, expected {expected}: "
                             "a selected test is missing or was filtered out")
        if record is not None and not failures:
            write_record(*record, tier or "all", (index, count), chosen, selected, passed, ignored, expected)
    if failures:
        raise SystemExit(f"{len(failures)} test invocation(s) failed: "
                         + "; ".join(f"exit {error.returncode}" for error in failures))


def run_counted(*args, env=None):
    """Run a cargo test invocation like `run`, passing its output through, and
    return libtest's passed and ignored counts along with the process status."""
    print("+ " + " ".join(map(str, args)), flush=True)
    passed = ignored = 0
    with subprocess.Popen(list(map(str, args)), cwd=ROOT, env=env, stdout=subprocess.PIPE, text=True,
                          errors="replace") as process:
        for line in process.stdout:
            print(line, end="", flush=True)
            result = RESULT_LINE.search(line)
            if result:
                passed += int(result[1])
                ignored += int(result[2])
    return passed, ignored, process.returncode


RESULT_LINE = re.compile(r"^test result: \w+\. (\d+) passed; \d+ failed; (\d+) ignored;")


def write_record(path, group, tier, partition, chosen, selected, passed, ignored, expected):
    path = Path(path)
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps({
        "group": group, "tier": tier, "partition": list(partition), "tier_names": chosen, "selected": selected,
        "passed": passed, "ignored": ignored, "expected": expected,
    }, indent=1) + "\n")


# The tests that take most of a shard's time: whole encodes of large images
# against the original (the encoder's gate sizes up to 4000x3000 and their
# streaming, output-processor and container variants), the SIMD whole-encode
# gates, whose binary runs its tests one at a time, and the longest decoder
# families. Heaviest first, from the hosted runs of 2026-11-16 and
# 2026-11-17 (sanitized oracle, the slowest): a 4000x3000 history, then the
# families with many large histories, the pairs at 2049x2049 and 2048x1536,
# and the SIMD gates.
# They are dealt out before the other tests, so that each partition gets its
# share: a round robin over the sorted names put three of the largest into
# one shard, which then ran past the job's time limit. The list only orders
# the partitions; every listed test still runs in exactly one of them, and a
# name that no test has any more fails the stage, so the list stays current.
HEAVY_TESTS = [
    "encoder_public::encoder_container::public_encoder_output_mode_2_gate_4000x3000_h0_matches_original",
    "encoder_public::encoder_container::public_encoder_output_mode_2_gate_4000x3000_h1_matches_original",
    "encoder_public::encoder_container::public_encoder_output_mode_2_gate_4000x3000_h2_matches_original",
    "encoder_public::encoder_container::public_encoder_output_mode_2_gate_4000x3000_h3_matches_original",
    "encoder_public::public_encoder_streaming_gate_4000x3000_h4_matches_original",
    "encoder_public::public_encoder_streaming_gate_4000x3000_h5_matches_original",
    "encoder_public::public_encoder_streaming_gate_4000x3000_h6_matches_original",
    "encoder_public::public_encoder_streaming_gate_4000x3000_h7_matches_original",
    "encoder_public::public_encoder_streaming_gate_4000x3000_h0_matches_original",
    "encoder_public::public_encoder_streaming_gate_4000x3000_h1_matches_original",
    "encoder_public::public_encoder_streaming_gate_4000x3000_h2_matches_original",
    "encoder_public::public_encoder_streaming_gate_4000x3000_h3_matches_original",
    "encoder_public::encoder_container::public_encoder_output_mode_2_matches_original",
    "encoder_public::public_encoder_lossy_vardct_alpha_streaming_matches_original",
    "encoder_public::public_encoder_chunked_frame_matches_original",
    "encoder_public::encoder_container::public_encoder_streaming_suite_container_instances_match_original",
    "encoder_public::encoder_container::public_encoder_output_mode_2_gate_1024_matches_original",
    "encoder_public::public_encoder_streaming_suite_instances_match_original",
    "encoder_public::public_encoder_lossy_vardct_alpha_variants_match_original",
    "encoder_public::public_encoder_output_processor_matches_original",
    "encoder_public::public_encoder_streaming_gate_2049_h6_h7_matches_original",
    "encoder_public::public_encoder_streaming_gate_2049_h4_h5_matches_original",
    "encoder_public::public_encoder_streaming_gate_1024_matches_original",
    "encoder_public::encoder_container::public_encoder_output_mode_2_gate_768_matches_original",
    "encoder_public::public_encoder_streaming_gate_2049_h0_h1_matches_original",
    "encoder_public::public_encoder_streaming_gate_2049_h2_h3_matches_original",
    "encoder_public::public_encoder_lossy_vardct_streaming_matches_original",
    "encoder_public::encoder_container::public_encoder_output_mode_2_gate_2049_h0_h1_matches_original",
    "encoder_public::encoder_container::public_encoder_output_mode_2_gate_2049_h2_h3_matches_original",
    "encoder_public::encoder_container::public_encoder_output_mode_2_gate_2049_h4_h5_matches_original",
    "encoder_public::encoder_container::public_encoder_output_mode_2_gate_2049_h6_h7_matches_original",
    "enc_public_streaming_gate_4000x3000_matches_the_original_target",
    "enc_public_lossy_small_large_and_settings_match_the_original_target",
    "encoder_ar::encoder_ar_chain_matches_distances_and_large_images",
    "encoder_public::encoder_container::public_encoder_container_single_frame_matches_original",
    "decoder_public::public_decoder_custom_manager_logs_match_original",
    "encoder_public::encoder_container::public_encoder_container_output_processor_matches_original",
    "encoder_public::public_encoder_lossy_vardct_large_sizes_match_original",
    "encoder_public::encoder_container::public_encoder_output_mode_2_gate_2048x1536_h0_h1_matches_original",
    "encoder_public::encoder_container::public_encoder_output_mode_2_gate_2048x1536_h2_h3_matches_original",
    "encoder_public::encoder_container::public_encoder_output_mode_2_gate_2048x1536_h4_h5_matches_original",
    "encoder_public::encoder_container::public_encoder_output_mode_2_gate_2048x1536_h6_h7_matches_original",
    "encoder_public::public_encoder_streaming_gate_2048x1536_h0_h1_matches_original",
    "encoder_public::public_encoder_streaming_gate_2048x1536_h2_h3_matches_original",
    "encoder_public::public_encoder_streaming_gate_2048x1536_h4_h5_matches_original",
    "encoder_public::public_encoder_streaming_gate_2048x1536_h6_h7_matches_original",
    "encoder_public::public_encoder_streaming_gate_768_matches_original",
    "decoder_public::public_decoder_progressive_allocation_failures_match_original",
    "enc_public_output_processor_and_chunked_input_match_the_original_target",
    "enc_public_engine_profile_d1_d2_matches_the_original_target",
    "encoder_public::public_encoder_lossy_vardct_patches_off_matches_original",
    "encoder_public::public_encoder_lossy_vardct_extra_channel_types_match_original",
    "encoder_public::public_encoder_lossy_vardct_d05_and_settings_match_original",
    "enc_public_streaming_gate_sizes_match_the_original_target",
    "encoder_public::encoder_lossless::public_encoder_lossless_gate_4000x3000_matches_original",
    "encoder_public::encoder_lossless::public_encoder_lossless_gate_sizes_match_original",
    "encoder_public::encoder_lossless::public_encoder_lossless_gate_2049_matches_original",
    "encoder_public::public_encoder_lossy_vardct_alpha_settings_match_original",
    "encoder_public::public_encoder_streaming_gate_2049x257_matches_original",
    "encoder_public::public_encoder_streaming_gate_257x2049_matches_original",
    "encoder_public::encoder_container::public_encoder_output_mode_2_gate_2049x257_matches_original",
    "encoder_public::encoder_container::public_encoder_output_mode_2_gate_257x2049_matches_original",
    "enc_public_streaming_gate_2049x257_matches_the_original_target",
    "enc_public_streaming_gate_257x2049_matches_the_original_target",
    "encoder_public::encoder_streaming::public_encoder_streaming_buffering_product_768_matches_original",
    "encoder_public::encoder_streaming::public_encoder_streaming_buffering_product_1024_matches_original",
    "encoder_public::encoder_streaming::public_encoder_streaming_buffering_product_2049x257_matches_original",
    "encoder_public::encoder_streaming::public_encoder_streaming_buffering_product_257x2049_matches_original",
    "encoder_public::encoder_streaming::upstream_jxl_test_vardct_streaming_same_pixels_match_original",
    "enc_public_streaming_step2_gate_matches_the_original_target",
    "encoder_public::encoder_progressive::upstream_passes_and_jxl_test_progressive_large_match_original",
    "encoder_public::encoder_progressive::public_encoder_progressive_dc_levels_match_original",
    "encoder_public::encoder_progressive::public_encoder_progressive_ac_and_qprogressive_efforts_match_original",
    "enc_public_progressive_matches_the_original_target",
    "encoder_public::encoder_animation::upstream_step10_encode_roundtrip_jxl_and_preview_tests_match_original",
    "encoder_public::encoder_animation::public_encoder_animation_and_layers_match_original",
    "enc_public_animation_matches_the_original_target",
    "encoder_public::encoder_jpeg::upstream_jxl_test_roundtrip_jpeg_recompression_all_17_match_original",
    "encoder_public::encoder_jpeg::public_encoder_jpeg_corpus_options_and_multiframe_match_original",
    "enc_public_brob_and_jpeg_recompression_matches_the_original_target",
    "encoder_public::encoder_step13::public_encoder_step13_upstream_mt_and_out_of_order_match_original",
    "enc_public_step13_runner_alloc_stats_debug_match_the_original_target",
]

# Test tiers (ADR-0027, amendment 2026-11-17; owner decisions D1 to D4 of
# 2026-11-17). `--tier nightly` runs every test except DEEP_TESTS, `--tier
# deep` runs DEEP_TESTS, `--tier all` runs everything (the macOS sanitized
# matrix, which moved to the deep tier as a whole). Without `--tier` the stage
# runs everything as before; that is the local binding gate (ADR-0041).
# The deep tests reach no code that the nightly tier misses (coverage of
# 2026-11-17); what they add is data at scale:
# - the 2048x1536 parts of the streaming and output-mode-2 gates (D2: moved,
#   not deleted; the 2049x2049 parts keep the 2x2 DC groups nightly);
# - the 4000x3000 lossy parts of both gates (photograph scale, 192 AC
#   groups, the largest allocations), with the ordinary and the sanitized
#   oracle; the lossless 4000x3000 gate and the SIMD 4000x3000 gate stay
#   nightly;
# - the SIMD photographs, which compare only when JXL_ENCODER_GATE_PHOTOS
#   names photographs (D3): `--tier deep` sets it (PHOTOGRAPHS).
# Every name must exist, and the tiers together are the whole suite
# (tools/check_test.py), so a renamed test fails both tiers instead of
# dropping out of them.
DEEP_TESTS = [
    *(f"encoder_public::public_encoder_streaming_gate_2048x1536_h{k}_h{k + 1}_matches_original" for k in (0, 2, 4, 6)),
    *(f"encoder_public::encoder_container::public_encoder_output_mode_2_gate_2048x1536_h{k}_h{k + 1}_matches_original"
      for k in (0, 2, 4, 6)),
    *(f"encoder_public::public_encoder_streaming_gate_4000x3000_h{k}_matches_original" for k in range(8)),
    *(f"encoder_public::encoder_container::public_encoder_output_mode_2_gate_4000x3000_h{k}_matches_original"
      for k in range(4)),
    # Upstream's 17 RoundtripJpegRecompression* photograph fixtures live in the
    # optional upstream/libjxl/testdata submodule (initialized in deep / all).
    "encoder_public::encoder_jpeg::upstream_jxl_test_roundtrip_jpeg_recompression_all_17_match_original",
    "enc_public_photographs_match_the_original_target",
]
# encoder runners (encoder step 13, issue #106). The runner gate of an
# encoding family repeats the family test under the same name in a `runners`
# module: every history with the original's and the port's thread and
# resizable runners at 1, 2, 4 and 8 threads, each against the original's
# runner-free bytes (tests/parity/encoder_public.rs, runner_gate). A gate
# takes about eight times its family's encodes on both sides, so all of them
# are data at scale and run in the deep tier; the nightly tier keeps the
# smoke tests, which reach every schedule with every runner configuration on
# small frames (public_encoder_runners_multi_group_smoke_matches_original,
# public_encoder_lossless_runners_multi_group_smoke_matches_original,
# public_encoder_parallel_runner_setter_matches_original, and
# tests/encoder_runners.rs without the oracle).
# The family tests with a runner gate, by their own names:
RUNNER_GATE_FAMILIES = [
    "encoder_public::public_encoder_output_processor_matches_original",
    "encoder_public::public_encoder_chunked_frame_matches_original",
    "encoder_public::encoder_container::public_encoder_container_output_processor_matches_original",
    "encoder_public::encoder_container::public_encoder_container_frame_index_matches_original",
    "encoder_public::encoder_container::upstream_encode_test_container_cases_match_original",
    "encoder_public::encoder_lossless::public_encoder_lossless_chunked_frame_matches_original",
    "encoder_public::public_encoder_lossy_vardct_small_sizes_match_original",
    "encoder_public::public_encoder_lossy_vardct_large_sizes_match_original",
    "encoder_public::public_encoder_lossy_vardct_d05_and_settings_match_original",
    "encoder_public::public_encoder_lossy_vardct_admissions_and_rejections_match_original",
    "encoder_public::public_encoder_lossy_vardct_streaming_matches_original",
    "encoder_public::public_encoder_lossy_vardct_smoke_matches_original",
    "encoder_public::public_encoder_lossy_vardct_alpha_small_sizes_match_original",
    "encoder_public::public_encoder_lossy_vardct_alpha_large_sizes_match_original",
    "encoder_public::public_encoder_lossy_vardct_alpha_streaming_matches_original",
    "encoder_public::public_encoder_lossy_vardct_alpha_variants_match_original",
    "encoder_public::public_encoder_lossy_vardct_alpha_settings_match_original",
    "encoder_public::public_encoder_lossy_vardct_patches_off_matches_original",
    "encoder_public::public_encoder_lossy_vardct_text_like_default_admission_matches_original",
    "encoder_public::public_encoder_lossy_vardct_extra_channel_types_match_original",
    "encoder_public::public_encoder_streaming_suite_instances_match_original",
    "encoder_public::public_encoder_streaming_gate_768_matches_original",
    "encoder_public::public_encoder_streaming_gate_1024_matches_original",
    "encoder_public::public_encoder_streaming_gate_2048x1536_h0_h1_matches_original",
    "encoder_public::public_encoder_streaming_gate_2048x1536_h2_h3_matches_original",
    "encoder_public::public_encoder_streaming_gate_2048x1536_h4_h5_matches_original",
    "encoder_public::public_encoder_streaming_gate_2048x1536_h6_h7_matches_original",
    "encoder_public::public_encoder_streaming_gate_2049_h0_h1_matches_original",
    "encoder_public::public_encoder_streaming_gate_2049_h2_h3_matches_original",
    "encoder_public::public_encoder_streaming_gate_2049_h4_h5_matches_original",
    "encoder_public::public_encoder_streaming_gate_2049_h6_h7_matches_original",
    "encoder_public::public_encoder_streaming_gate_4000x3000_h0_matches_original",
    "encoder_public::public_encoder_streaming_gate_4000x3000_h1_matches_original",
    "encoder_public::public_encoder_streaming_gate_4000x3000_h2_matches_original",
    "encoder_public::public_encoder_streaming_gate_4000x3000_h3_matches_original",
    "encoder_public::public_encoder_streaming_gate_4000x3000_h4_matches_original",
    "encoder_public::public_encoder_streaming_gate_4000x3000_h5_matches_original",
    "encoder_public::public_encoder_streaming_gate_4000x3000_h6_matches_original",
    "encoder_public::public_encoder_streaming_gate_4000x3000_h7_matches_original",
    "encoder_public::public_encoder_streaming_gate_2049x257_matches_original",
    "encoder_public::public_encoder_streaming_gate_257x2049_matches_original",
    "encoder_public::public_encoder_streaming_gate_4097x9_matches_original",
    "encoder_public::public_encoder_streaming_gate_9x4097_matches_original",
    "encoder_public::encoder_container::public_encoder_container_single_frame_matches_original",
    "encoder_public::encoder_container::public_encoder_output_mode_2_matches_original",
    "encoder_public::encoder_container::public_encoder_output_mode_2_gate_768_matches_original",
    "encoder_public::encoder_container::public_encoder_output_mode_2_gate_1024_matches_original",
    "encoder_public::encoder_container::public_encoder_output_mode_2_gate_2048x1536_h0_h1_matches_original",
    "encoder_public::encoder_container::public_encoder_output_mode_2_gate_2048x1536_h2_h3_matches_original",
    "encoder_public::encoder_container::public_encoder_output_mode_2_gate_2048x1536_h4_h5_matches_original",
    "encoder_public::encoder_container::public_encoder_output_mode_2_gate_2048x1536_h6_h7_matches_original",
    "encoder_public::encoder_container::public_encoder_output_mode_2_gate_2049_h0_h1_matches_original",
    "encoder_public::encoder_container::public_encoder_output_mode_2_gate_2049_h2_h3_matches_original",
    "encoder_public::encoder_container::public_encoder_output_mode_2_gate_2049_h4_h5_matches_original",
    "encoder_public::encoder_container::public_encoder_output_mode_2_gate_2049_h6_h7_matches_original",
    "encoder_public::encoder_container::public_encoder_output_mode_2_gate_4000x3000_h0_matches_original",
    "encoder_public::encoder_container::public_encoder_output_mode_2_gate_4000x3000_h1_matches_original",
    "encoder_public::encoder_container::public_encoder_output_mode_2_gate_4000x3000_h2_matches_original",
    "encoder_public::encoder_container::public_encoder_output_mode_2_gate_4000x3000_h3_matches_original",
    "encoder_public::encoder_container::public_encoder_output_mode_2_gate_2049x257_matches_original",
    "encoder_public::encoder_container::public_encoder_output_mode_2_gate_257x2049_matches_original",
    "encoder_public::encoder_container::public_encoder_output_mode_2_gate_4097x9_matches_original",
    "encoder_public::encoder_container::public_encoder_output_mode_2_gate_9x4097_matches_original",
    "encoder_public::encoder_container::public_encoder_streaming_suite_container_instances_match_original",
    "encoder_public::encoder_container::public_encoder_container_metadata_boxes_match_original",
    "encoder_public::encoder_container::public_encoder_alpha_16_bit_and_float_match_original",
    "encoder_public::encoder_container::upstream_roundtrip_test_extra_boxes_matches_original",
    "encoder_public::encoder_lossless::public_encoder_lossless_one_shot_matches_original",
    "encoder_public::encoder_lossless::public_encoder_lossless_streaming_matches_original",
    "encoder_public::encoder_lossless::public_encoder_lossless_gate_sizes_match_original",
    "encoder_public::encoder_lossless::public_encoder_lossless_gate_2049_matches_original",
    "encoder_public::encoder_lossless::public_encoder_lossless_gate_4000x3000_matches_original",
    "encoder_public::encoder_lossless::public_encoder_lossless_gate_2049x257_matches_original",
    "encoder_public::encoder_lossless::public_encoder_lossless_gate_257x2049_matches_original",
    "encoder_public::encoder_lossless::public_encoder_lossless_gate_4097x9_matches_original",
    "encoder_public::encoder_lossless::public_encoder_lossless_gate_9x4097_matches_original",
    "encoder_public::encoder_lossless::public_encoder_lossless_container_matches_original",
    "encoder_public::encoder_lossless::public_encoder_lossless_streaming_takes_the_original_streaming_path",
    "encoder_public::encoder_alpha_extra::public_encoder_vardct_dim_shift_and_ec_resampling_match_original",
    "encoder_public::encoder_alpha_extra::public_encoder_vardct_alpha_efforts_and_black_channel_match_original",
    "encoder_public::encoder_streaming::public_encoder_permute_groups_centerfirst_matches_original",
    "encoder_public::encoder_streaming::upstream_encode_test_output_mode_comparison_matches_original",
    "encoder_public::encoder_streaming::upstream_jxl_test_vardct_streaming_same_pixels_match_original",
    "encoder_public::encoder_streaming::public_encoder_streaming_suite_fast_lossless_and_bitdepth_match_original",
    "encoder_public::encoder_progressive::public_encoder_progressive_ac_and_qprogressive_efforts_match_original",
    "encoder_public::encoder_progressive::public_encoder_progressive_dc_levels_match_original",
    "encoder_public::encoder_progressive::public_encoder_progressive_center_group_orders_match_original",
    "encoder_public::encoder_progressive::public_encoder_progressive_responsive_vardct_extra_channels_match_original",
    "encoder_public::encoder_animation::public_encoder_animation_and_layers_match_original",
    "encoder_public::encoder_animation::public_encoder_cropped_blended_and_referenced_frames_match_original",
    "encoder_public::encoder_animation::public_encoder_mixed_settings_bitdepth_upsampling_and_jxli_match_original",
    "encoder_public::encoder_animation::public_encoder_animation_patches_and_error_paths_match_original",
    "encoder_public::encoder_jpeg::public_encoder_brob_boxes_match_original",
    "encoder_public::encoder_jpeg::public_encoder_jpeg_parallel_runner_gate_matches_original",
]


def runner_gate_name(family):
    """The runner gate of a family test: the same name in its file's `runners` module."""
    module, _, name = family.rpartition("::")
    return f"{module}::runners::{name}"


RUNNER_GATE_TESTS = [runner_gate_name(name) for name in RUNNER_GATE_FAMILIES]
DEEP_TESTS += RUNNER_GATE_TESTS
# The gates of the heavy families are heavier still: they are dealt out first.
HEAVY_TESTS = [*(runner_gate_name(name) for name in HEAVY_TESTS if name in RUNNER_GATE_FAMILIES), *HEAVY_TESTS]
# end encoder runners
TIERS = ["nightly", "deep", "all", "simd-nightly", "simd-deep"]


def check_named_tests(names):
    """Every name that HEAVY_TESTS and DEEP_TESTS give must be a test."""
    for label, listed in (("HEAVY_TESTS", HEAVY_TESTS), ("DEEP_TESTS", DEEP_TESTS)):
        missing = [name for name in listed if name not in names]
        if missing:
            raise SystemExit(f"{label} names tests that do not exist: {missing}")
    if len(set(DEEP_TESTS)) != len(DEEP_TESTS):
        raise SystemExit("DEEP_TESTS names a test twice")
    # encoder runners: a runner gate that RUNNER_GATE_FAMILIES does not list
    # would run with every nightly; a listed family without its gate is
    # caught above.
    unlisted = [name for name in names if "::runners::" in name and name not in RUNNER_GATE_TESTS]
    if unlisted:
        raise SystemExit(f"RUNNER_GATE_FAMILIES misses runner gates: {unlisted}")
    missing = [name for name in RUNNER_GATE_FAMILIES if name not in names]
    if missing:
        raise SystemExit(f"RUNNER_GATE_FAMILIES names family tests that do not exist: {missing}")


def tier_names(names, tier, simd=None):
    """The test names of `tier` among `names`, in their order."""
    if tier == "deep":
        return [name for name in names if name in DEEP_TESTS]
    if tier == "nightly":
        return [name for name in names if name not in DEEP_TESTS]
    if tier == "all":
        return list(names)
    if tier in ("simd-nightly", "simd-deep"):
        if simd is None:
            raise SystemExit(f"Tier {tier!r} requires the SIMD test name set")
        simd_set = set(simd)
        if tier == "simd-deep":
            return [name for name in names if name in simd_set and name in DEEP_TESTS]
        return [name for name in names if name in simd_set and name not in DEEP_TESTS]
    raise SystemExit(f"Unknown tier {tier!r}; expected one of {TIERS}")


def partition_names(names, index, count):
    """The names of partition `index` of `count`: the HEAVY_TESTS among
    `names` in their order, then the other names, dealt out in alternating
    direction (1..count, count..1, ...)."""
    order = [*(name for name in HEAVY_TESTS if name in names), *(name for name in names if name not in HEAVY_TESTS)]
    selected = []
    for position, name in enumerate(order):
        slot = position % count
        if (position // count) % 2:
            slot = count - 1 - slot
        if slot == index - 1:
            selected.append(name)
    return selected


# The photographs of the deep tier (D3): pinned files of the libjxl
# testdata submodule, recorded with their hashes and licenses in
# tests/data/photographs/photographs.json (see tests/data/README.md). PNG
# sources are decoded with tools/encoder_step1_fixtures.py's standard-library
# decoder; the test reads binary 8-bit RGB PPM files.
PHOTOGRAPHS = ROOT / "tests/data/photographs/photographs.json"


def prepare_photographs():
    """Verify the recorded photographs and write them as PPM files; return
    their paths. Fails when the testdata submodule is missing or a file
    differs from its record."""
    from encoder_step1_fixtures import decode
    manifest = json.loads(PHOTOGRAPHS.read_text())
    pin = json.loads((ROOT / "upstream.json").read_text())
    source = ROOT / pin["path"]
    testdata = source / "testdata"
    entry = git("-C", source, "ls-tree", "HEAD", "testdata").split()
    if len(entry) < 3 or entry[2] != manifest["testdata_revision"]:
        raise SystemExit("The recorded testdata revision differs from upstream's submodule pin")
    if not (testdata / "LICENSE").is_file():
        raise SystemExit("Initialize upstream's testdata submodule for the photographs: "
                         "git -C upstream/libjxl submodule update --init --depth 1 testdata")
    if git("-C", testdata, "rev-parse", "HEAD") != manifest["testdata_revision"]:
        raise SystemExit("The testdata checkout differs from upstream's submodule pin")
    output = ROOT / "target" / "photographs"
    output.mkdir(parents=True, exist_ok=True)
    paths = []
    for photo in manifest["photographs"]:
        data = (testdata / photo["source"]).read_bytes()
        if hashlib.sha256(data).hexdigest() != photo["source_sha256"]:
            raise SystemExit(f"Photograph {photo['source']} differs from its record")
        width, height = photo["size"]
        header = b"P6\n%d %d\n255\n" % (width, height)
        if photo["source"].endswith(".png"):
            xsize, ysize, channels, rows, _ = decode(data)
            if (xsize, ysize, channels) != (width, height, 3):
                raise SystemExit(f"Photograph {photo['source']} is not {width}x{height} RGB")
            pixels = b"".join(rows)
        elif data.startswith(header):
            pixels = data[len(header):]
        else:
            raise SystemExit(f"Photograph {photo['source']} is not a {width}x{height} binary PPM")
        if hashlib.sha256(pixels).hexdigest() != photo["pixels_sha256"]:
            raise SystemExit(f"Photograph {photo['source']}: samples differ from the record")
        path = output / f"{photo['name']}.ppm"
        path.write_bytes(header + pixels)
        paths.append(str(path))
    print(f"Photographs verified: {', '.join(photo['name'] for photo in manifest['photographs'])}", flush=True)
    return paths


# The hosted shards per tier (.github/workflows/jxl-check.yml reads them with
# --plan): (runner, oracle, tier of tests/check.py, partitions).
# ADR-0027 (amendment 2026-12-08, owner lean-macOS decision & issues #360-#365):
# - Linux x86-64 (ubuntu-latest) carries the complete scalar + sanitized +
#   audit matrices across nightly and deep; deep uses 4 ordinary and 8
#   sanitized shards after the 77 runner-gate tests joined DEEP_TESTS.
# - Linux ARM64 (ubuntu-24.04-arm) carries the hosted NEON SIMD parity suite
#   (simd-nightly daily, simd-deep weekly) without macOS runner cost.
# - macOS (macos-latest) runs the lean OS/ABI/NEON diff by default (simd-nightly
#   daily, simd-deep weekly, plus static checks); the full macOS scalar,
#   sanitized and audit matrices stay opt-in via --macos-full for pre-RC runs
#   (alongside local Apple Silicon validation per ADR-0041).
CI_PARITY = {
    "nightly": [
        ("ubuntu-latest", "ordinary", "nightly", 4),
        ("ubuntu-latest", "sanitized", "nightly", 12),
        ("ubuntu-24.04-arm", "ordinary", "simd-nightly", 2),
        ("macos-latest", "ordinary", "simd-nightly", 2),
    ],
    "deep": [
        ("ubuntu-latest", "ordinary", "deep", 4),
        ("ubuntu-latest", "sanitized", "deep", 8),
        ("ubuntu-24.04-arm", "ordinary", "simd-deep", 1),
        ("macos-latest", "ordinary", "simd-deep", 1),
    ],
}
CI_PARITY_MACOS_FULL = {
    "nightly": [
        ("macos-latest", "ordinary", "nightly", 6),
    ],
    "deep": [
        ("macos-latest", "ordinary", "deep", 4),
        ("macos-latest", "sanitized", "all", 8),
    ],
}
# The audit groups per tier. Linux runs every audit group nightly; the macOS
# audit groups run only with --macos-full (pre-RC / manual).
AUDIT_GROUPS = ["decoder", "decoder-state", "public-decoder", "extra-channels", "geometry", "components", "brotli",
                "diagnostics"]
CI_AUDIT = {
    "nightly": [("ubuntu-latest", group) for group in AUDIT_GROUPS],
    "deep": [],
}
CI_AUDIT_MACOS_FULL = {
    "nightly": [("macos-latest", group) for group in AUDIT_GROUPS
                if group not in ("decoder", "public-decoder", "diagnostics")],
    "deep": [("macos-latest", "decoder"), ("macos-latest", "public-decoder")],
}


def ci_plan(tier, macos, macos_full=False):
    """The parity and audit matrices of one hosted tier."""
    if tier not in CI_PARITY:
        raise SystemExit(f"Unknown hosted tier {tier!r}; expected one of {sorted(CI_PARITY)}")
    include_macos = macos or macos_full or tier == "deep"
    parity_rows = [row for row in CI_PARITY[tier] if row[0] != "macos-latest"]
    if include_macos:
        if macos_full:
            parity_rows += CI_PARITY_MACOS_FULL[tier]
        else:
            parity_rows += [row for row in CI_PARITY[tier] if row[0] == "macos-latest"]
    parity = [{"os": runner, "oracle": oracle, "tier": selection, "shard": shard, "shards": count,
               "group": f"{runner}-{oracle}"}
              for runner, oracle, selection, count in parity_rows
              for shard in range(1, count + 1)]
    audit_rows = list(CI_AUDIT[tier])
    if include_macos and macos_full:
        audit_rows += CI_AUDIT_MACOS_FULL[tier]
    audit = [{"os": runner, "group": group} for runner, group in audit_rows]
    # The decoder and public-decoder audits' request corpora, captured per
    # graph in jobs of their own (jxl-check.yml, capture).
    runners = sorted({job["os"] for job in audit if job["group"] in ("decoder", "public-decoder")})
    capture = [{"os": runner, "oracle": oracle} for runner in runners for oracle in ("ordinary", "sanitized")]
    return {"parity": parity, "audit": audit, "capture": capture}


def verify_records(directory, tier, macos, macos_full=False):
    """The selection records of one hosted run: each planned group has every
    partition, all of them saw the same tier, and together they ran it."""
    records = {}
    for path in sorted(Path(directory).rglob("*.json")):
        record = json.loads(path.read_text())
        key = (record["group"], record["partition"][0], record["partition"][1])
        if key in records:
            raise SystemExit(f"Two selection records for {key}")
        records[key] = record
    problems = []
    groups = {}
    for job in ci_plan(tier, macos, macos_full=macos_full)["parity"]:
        groups.setdefault(job["group"], (job["tier"], job["shards"]))
    for group, (selection, count) in groups.items():
        parts = [records.pop((group, index, count), None) for index in range(1, count + 1)]
        if None in parts:
            problems.append(f"{group}: partitions without a record: "
                            f"{[index + 1 for index, part in enumerate(parts) if part is None]}")
            continue
        names = parts[0]["tier_names"]
        if any(part["tier"] != selection or part["tier_names"] != names for part in parts):
            problems.append(f"{group}: the partitions disagree on the tier or its names")
            continue
        ran = [name for part in parts for name in part["selected"]]
        if sorted(ran) != sorted(names):
            problems.append(f"{group}: the partitions ran {len(ran)} names, the tier has {len(names)}")
        if any(part["passed"] + part["ignored"] != part["expected"] for part in parts):
            problems.append(f"{group}: a partition did not account for every selected test")
        print(f"{group}: tier {selection}, {len(names)} names in {count} partitions, "
              f"{sum(part['passed'] for part in parts)} passed, {sum(part['ignored'] for part in parts)} ignored",
              flush=True)
    if records:
        problems.append(f"Records outside the plan: {sorted(records)}")
    if problems:
        raise SystemExit("Selection records do not cover the tier:\n" + "\n".join(problems))


def partition(value):
    match = re.fullmatch(r"([1-9][0-9]*)/([1-9][0-9]*)", value)
    if not match or int(match[1]) > int(match[2]):
        raise argparse.ArgumentTypeError("expected K/N with 1 <= K <= N")
    return int(match[1]), int(match[2])


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--sanitizers", action="store_true", help="Instrument the original C++ oracle with ASan and UBSan")
    parser.add_argument("--msrv", action="store_true",
                        help="Also compile all targets with the already-installed rust-version toolchain")
    parser.add_argument("--stage", choices=["all", "static", "oracle", "test"], default="all",
                        help="static: pins, notices, links, fmt, Clippy, MSRV, and release builds; "
                             "oracle: build the selected C++ reference only; test: oracle and checked-profile tests")
    parser.add_argument("--partition", type=partition, metavar="K/N",
                        help="Run only the K-th of N disjoint subsets of test names")
    parser.add_argument("--filter", metavar="NAME",
                        help="Run only the tests whose names contain NAME, for example to write an audit's capture")
    parser.add_argument("--target", choices=["x86_64-apple-darwin"],
                        help="oracle and test stages only: build both scalar references for this Apple "
                             "architecture, with the Brotli observers, and run the tests for it "
                             "(under Rosetta 2 on an ARM64 host)")
    parser.add_argument("--toolchain", metavar="NAME",
                        help="oracle and test stages only: build and run the Rust side with this installed "
                             "rustup toolchain (for example 1.100.0 or stable) instead of the pinned nightly, "
                             "in target/rust-NAME; the C++ references do not depend on it")
    parser.add_argument("--no-fail-fast", action="store_true",
                        help="test stage: run every test binary even after a failure (diagnosis)")
    parser.add_argument("--tier", choices=TIERS,
                        help="test stage: run only the tests of this tier (nightly: all but DEEP_TESTS; deep: "
                             "DEEP_TESTS, with the photographs; all: every test) and fail unless each selected "
                             "test reports a result")
    parser.add_argument("--list-selection", action="store_true",
                        help="test stage with --tier: list the selected tests and run none")
    parser.add_argument("--record", metavar="PATH",
                        help="test stage with --tier: write the selection and its result counts here")
    parser.add_argument("--record-group", metavar="NAME", help="the job group named in --record's file")
    parser.add_argument("--plan", choices=sorted(CI_PARITY),
                        help="print the hosted matrices of this tier as GitHub outputs and exit")
    parser.add_argument("--macos", choices=["true", "false"], default="false",
                        help="with --plan or --verify-records: include the macOS jobs of the nightly tier")
    parser.add_argument("--macos-full", choices=["true", "false"], default="false",
                        help="with --plan or --verify-records: run the full macOS scalar/sanitized/audit matrix "
                             "instead of the lean NEON/ABI diff (for pre-RC runs)")
    parser.add_argument("--verify-records", metavar="DIR",
                        help="with --plan: check that the selection records in DIR cover the tier, and exit")
    args = parser.parse_args()
    if args.plan is not None:
        macos = args.macos == "true"
        macos_full = args.macos_full == "true"
        if args.verify_records is not None:
            verify_records(args.verify_records, args.plan, macos, macos_full=macos_full)
            return
        for key, value in ci_plan(args.plan, macos, macos_full=macos_full).items():
            print(f"{key}={json.dumps(value, separators=(',', ':'))}")
        return
    if args.verify_records is not None:
        parser.error("--verify-records requires --plan")
    if (args.record is None) != (args.record_group is None):
        parser.error("--record and --record-group go together")
    if args.record is not None and args.tier is None:
        parser.error("--record requires --tier")
    if args.list_selection and args.tier is None:
        parser.error("--list-selection requires --tier")
    if args.tier is not None and args.filter is not None:
        parser.error("--tier and --filter are mutually exclusive")
    if args.tier is not None and args.stage != "test":
        parser.error("--tier applies to the test stage")
    if args.partition is not None and args.filter is not None:
        parser.error("--partition and --filter are mutually exclusive")
    if args.target is not None and args.stage in ("all", "static"):
        parser.error("--target applies to the oracle and test stages")
    if args.toolchain is not None and args.stage in ("all", "static"):
        parser.error("--toolchain applies to the oracle and test stages")
    check_source()
    if args.toolchain is not None:
        use_toolchain(args.toolchain)
    if args.stage in ("all", "static"):
        check_static(args.msrv)
    if args.stage in ("all", "oracle", "test"):
        env = build_oracle(args.sanitizers, args.target)
        # The SIMD variant has no sanitized twin (ADR 0004).
        env.update(build_simd_oracle(args.target))
    if args.stage in ("all", "test"):
        if args.tier in ("deep", "simd-deep"):
            env["JXL_ENCODER_GATE_PHOTOS"] = ":".join(prepare_photographs())
        record = None if args.record is None else (args.record, args.record_group)
        check_tests(env, args.partition, args.filter, args.target, args.no_fail_fast, args.tier, record,
                    args.list_selection)
    run("git", "diff", "--check")
    run("git", "diff", "--cached", "--check")


if __name__ == "__main__":
    main()
