#!/usr/bin/env python3
"""Run Rust sanitizers, Miri, C ABI target checks, and fuzz smoke for ferrisma-libjxl (issue #94).

Supports:
- Rust nightly sanitizers against `ferrisma-libjxl` (unit tests, decoder & C ABI
  integration suites, and staticlib build of `decode_abi.rs` + `threads/abi.rs`):
  - `address` (`-Zsanitizer=address`, macOS ARM64 & Linux x86-64)
  - `leak` (`-Zsanitizer=leak`, Linux x86-64 only)
  - `thread` (`-Zsanitizer=thread`, macOS ARM64 & Linux x86-64)
  - `undefined` (`-Zub-checks=yes -Cforce-frame-pointers=yes`, macOS ARM64 & Linux x86-64)
- `miri` (`cargo miri test` with `JXL_DECODER_TARGET=scalar` and
  `MIRIFLAGS=-Zmiri-disable-isolation` to verify pure-Rust pointer provenance,
  aliasing, custom allocators, and multithreaded runner synchronization)
- `--check-c-abi-targets` cross-target compilation & compile-time layout verification
  beyond 64-bit Linux and macOS (Windows MSVC/GNU x86-64/ARM64, Linux ARM64/RISC-V64,
  and 32-bit ILP32/wasm32 blocker tracking)
- `--fuzz-smoke` bounded local/CI smoke check for the root `jxl_decode` target and
  `codecs/libjxl-rs/fuzz` driver tests.
"""
from __future__ import annotations

import argparse
from datetime import datetime, timezone
import json
import os
from pathlib import Path
import platform
import re
import shlex
import shutil
import subprocess
import sys
import time

TOOLS_DIR = Path(__file__).resolve().parent
CODEC_ROOT = TOOLS_DIR.parent
WORKSPACE_ROOT = CODEC_ROOT.parents[1]

ALL_SANITIZERS = ("address", "leak", "thread", "undefined", "miri")

SANITIZER_SPECS: dict[str, dict[str, object]] = {
    "address": {
        "display_name": "AddressSanitizer (ASan)",
        "kind": "sanitizer",
        "requires_build_std": True,
        "requires_miri": False,
        "env_var": "ASAN_OPTIONS",
        "env_values": {
            "macos": "detect_leaks=0:halt_on_error=1:abort_on_error=1",
            "linux": "detect_leaks=1:halt_on_error=1:abort_on_error=1",
        },
        "supported_hosts": ("macos", "linux"),
    },
    "leak": {
        "display_name": "LeakSanitizer (LSan)",
        "kind": "sanitizer",
        "requires_build_std": True,
        "requires_miri": False,
        "env_var": "LSAN_OPTIONS",
        "env_values": {
            "linux": "exitcode=23:print_suppressions=0",
        },
        "supported_hosts": ("linux",),
    },
    "thread": {
        "display_name": "ThreadSanitizer (TSan)",
        "kind": "sanitizer",
        "requires_build_std": True,
        "requires_miri": False,
        "env_var": "TSAN_OPTIONS",
        "env_values": {
            "macos": "halt_on_error=1:second_deadlock_stack=1",
            "linux": "halt_on_error=1:second_deadlock_stack=1",
        },
        "supported_hosts": ("macos", "linux"),
    },
    "undefined": {
        "display_name": "UndefinedBehaviorSanitizer (Rust -Zub-checks=yes)",
        "kind": "sanitizer",
        "requires_build_std": False,
        "requires_miri": False,
        "env_var": "UBSAN_OPTIONS",
        "env_values": {
            "macos": "halt_on_error=1:print_stacktrace=1:exitcode=25",
            "linux": "halt_on_error=1:print_stacktrace=1:exitcode=25",
        },
        "supported_hosts": ("macos", "linux"),
    },
    "miri": {
        "display_name": "Miri (Stacked Borrows, provenance, UB, and concurrency interpreter)",
        "kind": "miri",
        "requires_build_std": False,
        "requires_miri": True,
        "env_var": "MIRIFLAGS",
        "env_values": {
            "macos": "-Zmiri-disable-isolation",
            "linux": "-Zmiri-disable-isolation",
        },
        "supported_hosts": ("macos", "linux"),
    },
}

# Integration test targets selected for native sanitizers (excludes C++ oracle
# feature tests, which require building the external upstream C++ binary).
NATIVE_SMOKE_TEST_ARGS: tuple[str, ...] = (
    "--lib",
    "--test", "base",
    "--test", "box_content_decoder",
    "--test", "brotli_memory",
    "--test", "decoder_api",
    "--test", "decoder_input",
    "--test", "decoder_public",
    "--test", "decoder_state",
    "--test", "frame_owners",
    "--test", "retained_frame_owners",
    "--test", "headers",
    "--test", "thread_runners",
    "--test", "dispatch_scope",
)

NATIVE_FULL_EXTRA_TEST_ARGS: tuple[str, ...] = (
    "--test", "bitstream",
    "--test", "decode_frame",
    "--test", "decoder_effects",
    "--test", "decoder_geometry",
    "--test", "extra_channels",
    "--test", "float_output",
    "--test", "frame",
    "--test", "frame_buffers",
    "--test", "frame_output",
    "--test", "gain_map",
    "--test", "icc_codec",
    "--test", "icc_reader",
    "--test", "jpeg_metadata",
    "--test", "jpeg_reconstruction",
    "--test", "metadata",
    "--test", "modular_decode",
    "--test", "modular_frame",
    "--test", "modular_groups",
    "--test", "output_encoding",
    "--test", "output_stage",
    "--test", "patches",
    "--test", "splines",
    "--test", "spot_color",
    "--test", "toc",
    "--test", "vardct_image",
    "--test", "simd_public",
    "--test", "simd_threads",
)

# Curated Miri invocations running on the scalar path (JXL_DECODER_TARGET=scalar).
# Smoke stays under ~90s; full expands to frame ownership, decoder state,
# additional public C-API captures, and bounded thread-runner tests while
# excluding multi-thousand-second pure-compute suites (gain_map, toc,
# bitstream::random_sequence_million_patches) and SIMD intrinsic tests.
MIRI_SMOKE_INVOCATIONS: tuple[dict[str, object], ...] = (
    {
        "label": "lib-and-core-owners",
        "cargo_args": (
            "--lib",
            "--test", "base",
            "--test", "box_content_decoder",
            "--test", "brotli_memory",
            "--test", "decoder_api",
            "--test", "headers",
            "--test", "retained_frame_owners",
        ),
        "test_args": (),
    },
    {
        "label": "decoder-input-pointers",
        "cargo_args": ("--test", "decoder_input"),
        "test_args": (),
    },
    {
        "label": "decoder-public-smoke",
        "cargo_args": ("--test", "decoder_public"),
        "test_args": (
            "raw_codestream_header_events_with_byte_chunks",
            "kept_orientation_gray_basic_info",
            "subscription_and_input_misuse",
            "input_copy_allocation_failure",
        ),
    },
)

MIRI_FULL_EXTRA_INVOCATIONS: tuple[dict[str, object], ...] = (
    {
        "label": "frame-owners-and-state",
        "cargo_args": ("--test", "frame_owners", "--test", "decoder_state"),
        "test_args": (),
    },
    {
        "label": "decoder-public-extended",
        "cargo_args": ("--test", "decoder_public"),
        "test_args": (
            "embedded_icc_profile_getters_and_undersized_output",
            "container_boxes_with_decompressed_brob_and_small_buffers",
            "extra_channel_names_orientation_and_partial_codestream",
            "box_api_misuse_and_rewind_of_level_box_file",
        ),
    },
    {
        "label": "thread-runners-core",
        "cargo_args": ("--test", "thread_runners"),
        "test_args": (
            "thread_parallel_runner_memory_manager",
            "thread_parallel_runner_reentry",
            "runner_error_propagation",
            "runner_init_thread_counts",
            "runner_body_panics_resume_on_the_caller",
            "runner_thread_count_suggestions",
            "exclusive_runs_keep_the_schedule",
        ),
    },
)

# Decoder C ABI cross-target audit matrix beyond 64-bit Linux x86-64 and macOS.
C_ABI_TARGET_SPECS: tuple[dict[str, object], ...] = (
    {
        "target": "x86_64-unknown-linux-gnu",
        "tier": "64-bit LP64",
        "expected_status": "pass",
        "expected_error_marker": None,
        "notes": "Baseline 64-bit Linux x86-64; all 61 C ABI exports and 16 struct layout assertions.",
    },
    {
        "target": "aarch64-apple-darwin",
        "tier": "64-bit LP64",
        "expected_status": "pass",
        "expected_error_marker": None,
        "notes": "Baseline 64-bit macOS ARM64; all 61 C ABI exports and 16 struct layout assertions.",
    },
    {
        "target": "x86_64-apple-darwin",
        "tier": "64-bit LP64",
        "expected_status": "pass",
        "expected_error_marker": None,
        "notes": "64-bit macOS x86-64; all 61 C ABI exports and 16 struct layout assertions.",
    },
    {
        "target": "aarch64-unknown-linux-gnu",
        "tier": "64-bit LP64",
        "expected_status": "pass",
        "expected_error_marker": None,
        "notes": "64-bit Linux ARM64 (unsigned c_char, NEON SIMD); all 16 struct layout assertions.",
    },
    {
        "target": "x86_64-pc-windows-msvc",
        "tier": "64-bit LLP64",
        "expected_status": "pass",
        "expected_error_marker": None,
        "notes": "64-bit Windows MSVC (c_long=32b, size_t=64b); all 16 struct layout assertions.",
    },
    {
        "target": "x86_64-pc-windows-gnu",
        "tier": "64-bit LLP64",
        "expected_status": "pass",
        "expected_error_marker": None,
        "notes": "64-bit Windows MinGW (LLP64); needs prebuilt rust-std or mingw dlltool.",
    },
    {
        "target": "aarch64-pc-windows-msvc",
        "tier": "64-bit LLP64",
        "expected_status": "pass",
        "expected_error_marker": None,
        "notes": "64-bit Windows ARM64 MSVC (LLP64, NEON SIMD); all 16 struct layout assertions.",
    },
    {
        "target": "riscv64gc-unknown-linux-gnu",
        "tier": "64-bit LP64",
        "expected_status": "pass",
        "expected_error_marker": None,
        "notes": "64-bit Linux RISC-V (scalar-only, unsigned c_char); all 16 struct layout assertions.",
    },
    {
        "target": "i686-unknown-linux-gnu",
        "tier": "32-bit ILP32",
        "expected_status": "known-blocker",
        "expected_error_marker": "LARGE_BOX_CONTENT_SIZE_THRESHOLD",
        "notes": "32-bit Linux x86 (SysV i386, f64 align=4): blocked by E0080 at encode_internal.rs:767.",
    },
    {
        "target": "armv7-unknown-linux-gnueabihf",
        "tier": "32-bit ILP32",
        "expected_status": "known-blocker",
        "expected_error_marker": "LARGE_BOX_CONTENT_SIZE_THRESHOLD",
        "notes": "32-bit Linux ARMv7 (ARM EABI, f64 align=8): blocked by E0080 at encode_internal.rs:767.",
    },
    {
        "target": "wasm32-unknown-unknown",
        "tier": "32-bit wasm32",
        "expected_status": "known-blocker",
        "expected_error_marker": "LARGE_BOX_CONTENT_SIZE_THRESHOLD",
        "notes": "32-bit WebAssembly (f64 align=8): blocked by E0080 at encode_internal.rs:767.",
    },
)

C_ABI_TARGET_BY_NAME: dict[str, dict[str, object]] = {
    str(spec["target"]): spec for spec in C_ABI_TARGET_SPECS
}


def detect_host_target(
    system: str | None = None,
    machine: str | None = None,
) -> tuple[str, str]:
    host_system = platform.system() if system is None else system
    host_machine = platform.machine() if machine is None else machine
    if (host_system, host_machine) == ("Darwin", "arm64"):
        return "macos", "aarch64-apple-darwin"
    if (host_system, host_machine) == ("Darwin", "x86_64"):
        return "macos", "x86_64-apple-darwin"
    if (host_system, host_machine) == ("Linux", "x86_64"):
        return "linux", "x86_64-unknown-linux-gnu"
    if (host_system, host_machine) == ("Linux", "aarch64"):
        return "linux", "aarch64-unknown-linux-gnu"
    raise ValueError(
        f"Unsupported native host {host_system}/{host_machine}; "
        "libjxl-rs sanitizer checks require macOS (arm64/x86_64) or GNU Linux (x86_64/aarch64)"
    )


def _expand_csv_items(
    raw_items: list[str] | None,
    allowed: tuple[str, ...],
    label: str,
) -> list[str]:
    if not raw_items:
        return list(allowed)
    parsed: list[str] = []
    for raw in raw_items:
        for part in raw.split(","):
            token = part.strip().lower()
            if not token:
                continue
            if token == "all":
                parsed.extend(allowed)
            elif token in allowed:
                parsed.append(token)
            else:
                raise ValueError(
                    f"Unknown {label} {token!r}; expected one of: {', '.join((*allowed, 'all'))}"
                )
    deduped = list(dict.fromkeys(parsed))
    if not deduped:
        raise ValueError(f"No {label} selected")
    return deduped


def resolve_sanitizers(requested: list[str] | None = None) -> list[str]:
    return _expand_csv_items(requested, ALL_SANITIZERS, "sanitizer")


def resolve_c_abi_targets(requested: list[str] | None = None) -> list[str]:
    all_targets = tuple(str(spec["target"]) for spec in C_ABI_TARGET_SPECS)
    if not requested:
        return list(all_targets)
    parsed: list[str] = []
    for raw in requested:
        for part in raw.split(","):
            token = part.strip()
            if not token:
                continue
            if token.lower() == "all":
                parsed.extend(all_targets)
            elif token in C_ABI_TARGET_BY_NAME:
                parsed.append(token)
            else:
                raise ValueError(
                    f"Unknown C ABI target {token!r}; expected one of: {', '.join((*all_targets, 'all'))}"
                )
    deduped = list(dict.fromkeys(parsed))
    if not deduped:
        raise ValueError("No C ABI targets selected")
    return deduped


def sanitizer_supported_on_host(host_name: str, sanitizer: str) -> tuple[bool, str | None]:
    if sanitizer not in SANITIZER_SPECS:
        raise ValueError(f"Unknown sanitizer: {sanitizer}")
    supported_hosts = SANITIZER_SPECS[sanitizer]["supported_hosts"]
    if host_name in supported_hosts:
        return True, None
    return (
        False,
        f"rustc -Zsanitizer={sanitizer} is only supported on GNU Linux "
        f"(x86_64-unknown-linux-gnu); {host_name} nightly rejects this target",
    )


def build_rustflags(sanitizer: str, host_name: str) -> list[str]:
    supported, reason = sanitizer_supported_on_host(host_name, sanitizer)
    if not supported:
        raise ValueError(reason or f"{sanitizer} is unsupported on {host_name}")
    if sanitizer == "address":
        return ["-Zsanitizer=address", "-Cforce-frame-pointers=yes"]
    if sanitizer == "leak":
        return ["-Zsanitizer=leak", "-Cforce-frame-pointers=yes"]
    if sanitizer == "thread":
        return ["-Zsanitizer=thread", "-Cforce-frame-pointers=yes"]
    if sanitizer == "undefined":
        return ["-Zub-checks=yes", "-Cforce-frame-pointers=yes"]
    if sanitizer == "miri":
        return []
    raise ValueError(f"Unsupported sanitizer: {sanitizer}")


def build_env_options(sanitizer: str, host_name: str) -> dict[str, str]:
    supported, reason = sanitizer_supported_on_host(host_name, sanitizer)
    if not supported:
        raise ValueError(reason or f"{sanitizer} is unsupported on {host_name}")
    spec = SANITIZER_SPECS[sanitizer]
    env_var = str(spec["env_var"])
    env_values: dict[str, str] = spec["env_values"]  # type: ignore[assignment]
    options: dict[str, str] = {
        env_var: env_values[host_name],
        "RUST_BACKTRACE": "1",
    }
    if sanitizer == "address":
        # ASan stack instrumentation on AArch64 can exceed libtest's default
        # thread stack in SIMD DCT tests (tests/dispatch_scope.rs).
        options["RUST_MIN_STACK"] = str(64 * 1024 * 1024)
    if sanitizer == "miri":
        # Execute the pure-Rust scalar path under Miri so pointer provenance,
        # aliasing, custom allocators, and concurrency are verified without
        # calling unsupported NEON/AVX2 intrinsics.
        options["JXL_DECODER_TARGET"] = "scalar"
    return options


def platform_capability_matrix(
    host_name: str,
    target_triple: str,
) -> dict[str, dict[str, object]]:
    matrix: dict[str, dict[str, object]] = {}
    for sanitizer in ALL_SANITIZERS:
        spec = SANITIZER_SPECS[sanitizer]
        supported, reason = sanitizer_supported_on_host(host_name, sanitizer)
        matrix[sanitizer] = {
            "display_name": spec["display_name"],
            "supported": supported,
            "target_triple": target_triple,
            "requires_build_std": bool(spec["requires_build_std"]),
            "requires_miri": bool(spec["requires_miri"]),
            "rustflags": build_rustflags(sanitizer, host_name) if supported else [],
            "env_options": build_env_options(sanitizer, host_name) if supported else {},
            "reason": reason,
        }
    return matrix


def default_build_dir(
    host_name: str,
    profile: str,
    codec_root: Path = CODEC_ROOT,
) -> Path:
    return codec_root / "build" / f"sanitizers-{host_name}-{profile}"


def format_linux_invocation(
    sanitizer: str,
    *,
    profile: str = "release",
    mode: str = "smoke",
) -> str:
    return shlex.join(
        [
            "python3",
            "codecs/libjxl-rs/tools/run_sanitizers.py",
            "--sanitizer",
            sanitizer,
            "--profile",
            profile,
            "--mode",
            mode,
            "--strict-platform",
        ]
    )


def build_native_test_commands(
    *,
    sanitizer: str,
    profile: str,
    mode: str,
    target_triple: str,
    target_dir: Path,
    jobs: int,
    workspace_root: Path = WORKSPACE_ROOT,
) -> list[dict[str, object]]:
    requires_build_std = bool(SANITIZER_SPECS[sanitizer]["requires_build_std"])
    test_args = list(NATIVE_SMOKE_TEST_ARGS)
    if mode == "full":
        test_args.extend(NATIVE_FULL_EXTRA_TEST_ARGS)

    cmd = [
        "cargo",
        "test",
        "--manifest-path",
        str(workspace_root / "Cargo.toml"),
        "-p",
        "ferrisma-libjxl",
        *test_args,
        "--locked",
        "--target",
        target_triple,
        "--target-dir",
        str(target_dir),
        "-j",
        str(jobs),
    ]
    if profile == "release":
        cmd.append("--release")
    if requires_build_std:
        cmd.append("-Zbuild-std")

    staticlib_cmd = [
        "cargo",
        "rustc",
        "--manifest-path",
        str(workspace_root / "Cargo.toml"),
        "-p",
        "ferrisma-libjxl",
        "--lib",
        "--crate-type",
        "staticlib",
        "--locked",
        "--target",
        target_triple,
        "--target-dir",
        str(target_dir),
        "-j",
        str(jobs),
    ]
    if profile == "release":
        staticlib_cmd.append("--release")
    if requires_build_std:
        staticlib_cmd.append("-Zbuild-std")

    return [
        {
            "label": f"ferrisma-libjxl-{mode}-tests",
            "kind": "cargo-test",
            "command": cmd,
            "requires_build_std": requires_build_std,
        },
        {
            "label": "ferrisma-libjxl-c-abi-staticlib",
            "kind": "cargo-rustc",
            "command": staticlib_cmd,
            "requires_build_std": requires_build_std,
        },
    ]


def build_miri_commands(
    *,
    mode: str,
    target_dir: Path,
    jobs: int,
    workspace_root: Path = WORKSPACE_ROOT,
) -> list[dict[str, object]]:
    invocations = list(MIRI_SMOKE_INVOCATIONS)
    if mode == "full":
        invocations.extend(MIRI_FULL_EXTRA_INVOCATIONS)

    commands: list[dict[str, object]] = []
    for item in invocations:
        cmd = [
            "cargo",
            "miri",
            "test",
            "--manifest-path",
            str(workspace_root / "Cargo.toml"),
            "-p",
            "ferrisma-libjxl",
            *[str(a) for a in item["cargo_args"]],  # type: ignore[union-attr]
            "--locked",
            "--target-dir",
            str(target_dir),
            "-j",
            str(jobs),
        ]
        test_args = [str(a) for a in item["test_args"]]  # type: ignore[union-attr]
        if test_args:
            cmd.append("--")
            cmd.extend(test_args)
        commands.append(
            {
                "label": str(item["label"]),
                "kind": "cargo-miri-test",
                "command": cmd,
                "requires_build_std": False,
            }
        )
    return commands


def target_std_installed(sysroot: Path, target_triple: str) -> bool:
    lib_dir = sysroot / "lib" / "rustlib" / target_triple / "lib"
    if not lib_dir.is_dir():
        return False
    return any(lib_dir.glob("libstd-*.rlib"))


def build_c_abi_target_command(
    *,
    target_triple: str,
    target_dir: Path,
    jobs: int,
    use_build_std: bool,
    workspace_root: Path = WORKSPACE_ROOT,
) -> list[str]:
    cmd = [
        "cargo",
        "check",
        "--manifest-path",
        str(workspace_root / "Cargo.toml"),
        "-p",
        "ferrisma-libjxl",
        "--lib",
        "--target",
        target_triple,
        "--locked",
        "--target-dir",
        str(target_dir),
        "-j",
        str(jobs),
    ]
    if use_build_std:
        cmd.append("-Zbuild-std=std")
    return cmd


def build_fuzz_smoke_commands(
    *,
    mode: str,
    corpus_dir: Path,
    workspace_root: Path = WORKSPACE_ROOT,
) -> list[dict[str, object]]:
    runs = 2000 if mode == "full" else 500
    return [
        {
            "label": "seed-jxl-decode-corpus",
            "kind": "seed",
            "cwd": workspace_root,
            "command": [
                sys.executable,
                str(workspace_root / "fuzz" / "scripts" / "seed_jxl_decode.py"),
                str(corpus_dir),
            ],
        },
        {
            "label": "jxl-port-fuzz-driver-tests",
            "kind": "cargo-test",
            "cwd": workspace_root,
            "command": [
                "cargo",
                "test",
                "--manifest-path",
                str(workspace_root / "codecs" / "libjxl-rs" / "fuzz" / "Cargo.toml"),
                "--lib",
                "--locked",
            ],
        },
        {
            "label": "jxl-decode-libfuzzer-smoke",
            "kind": "cargo-fuzz",
            "cwd": workspace_root,
            "command": [
                "cargo",
                "fuzz",
                "run",
                "jxl_decode",
                str(corpus_dir),
                "--",
                f"-runs={runs}",
                "-max_len=65536",
                "-timeout=10",
                "-rss_limit_mb=1024",
            ],
        },
    ]


def parse_cargo_test_counts(output: str) -> dict[str, int]:
    """Sum `test result: ... X passed; Y failed; Z ignored` lines from cargo test output."""
    totals = {"passed": 0, "failed": 0, "ignored": 0}
    pattern = re.compile(
        r"test result:\s+\w+\.\s+(\d+)\s+passed;\s+(\d+)\s+failed;\s+(\d+)\s+ignored;"
    )
    for match in pattern.finditer(output):
        totals["passed"] += int(match.group(1))
        totals["failed"] += int(match.group(2))
        totals["ignored"] += int(match.group(3))
    return totals


def inspect_toolchain() -> dict[str, object]:
    rustc_version = subprocess.check_output(["rustc", "-vV"], text=True).strip()
    sysroot = Path(subprocess.check_output(["rustc", "--print", "sysroot"], text=True).strip())
    rust_src_dir = sysroot / "lib" / "rustlib" / "src" / "rust" / "library"
    miri_installed = False
    miri_version = "unavailable"
    try:
        proc = subprocess.run(
            ["cargo", "miri", "--version"],
            capture_output=True,
            text=True,
            check=False,
        )
        if proc.returncode == 0 and proc.stdout.strip():
            miri_installed = True
            miri_version = proc.stdout.strip().splitlines()[0]
    except OSError:
        pass
    cargo_fuzz_path = shutil.which("cargo-fuzz")
    return {
        "rustc_version": rustc_version.splitlines()[0],
        "rustc_sysroot": str(sysroot),
        "rust_src_installed": rust_src_dir.is_dir(),
        "miri_installed": miri_installed,
        "miri_version": miri_version,
        "cargo_fuzz_installed": cargo_fuzz_path is not None,
    }


def _run_logged(
    command: list[str],
    *,
    env: dict[str, str],
    cwd: Path,
    timeout: int = 1200,
) -> subprocess.CompletedProcess[str]:
    print("+ " + shlex.join(command), flush=True)
    return subprocess.run(
        command,
        cwd=cwd,
        env=env,
        text=True,
        encoding="utf-8",
        errors="replace",
        stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT,
        timeout=timeout,
    )


def _ensure_within_workspace(path: Path, workspace_root: Path = WORKSPACE_ROOT) -> Path:
    resolved = path.resolve()
    root_resolved = workspace_root.resolve()
    try:
        resolved.relative_to(root_resolved)
    except ValueError as exc:
        raise ValueError(
            f"Path must stay inside repository checkout ({root_resolved}): {resolved}"
        ) from exc
    return resolved


def execute_sanitizer(
    *,
    sanitizer: str,
    args: argparse.Namespace,
    toolchain: dict[str, object],
) -> dict[str, object]:
    spec = SANITIZER_SPECS[sanitizer]
    supported, unsupported_reason = sanitizer_supported_on_host(args.host_name, sanitizer)
    linux_command = format_linux_invocation(
        sanitizer,
        profile=args.profile,
        mode=args.mode,
    )

    if not supported:
        return {
            "sanitizer": sanitizer,
            "display_name": spec["display_name"],
            "status": "skipped-platform",
            "supported_on_host": False,
            "requires_build_std": bool(spec["requires_build_std"]),
            "requires_miri": bool(spec["requires_miri"]),
            "reason": unsupported_reason,
            "linux_command": linux_command,
            "rustflags": [],
            "env_options": {},
            "invocations": [],
            "passed": 0,
            "failed": 0,
            "ignored": 0,
            "duration_seconds": 0.0,
        }

    rustflags = build_rustflags(sanitizer, args.host_name)
    env_options = build_env_options(sanitizer, args.host_name)
    san_work_dir = args.resolved_build_dir / sanitizer
    target_dir = san_work_dir / "target"
    logs_dir = san_work_dir / "logs"

    if sanitizer == "miri":
        plans = build_miri_commands(
            mode=args.mode,
            target_dir=target_dir,
            jobs=args.jobs,
        )
    else:
        plans = build_native_test_commands(
            sanitizer=sanitizer,
            profile=args.profile,
            mode=args.mode,
            target_triple=args.target_triple,
            target_dir=target_dir,
            jobs=args.jobs,
        )

    if args.dry_run:
        return {
            "sanitizer": sanitizer,
            "display_name": spec["display_name"],
            "status": "planned",
            "supported_on_host": True,
            "requires_build_std": bool(spec["requires_build_std"]),
            "requires_miri": bool(spec["requires_miri"]),
            "reason": None,
            "linux_command": linux_command,
            "rustflags": rustflags,
            "env_options": env_options,
            "invocations": [
                {"label": p["label"], "kind": p["kind"], "command": p["command"]}
                for p in plans
            ],
            "passed": 0,
            "failed": 0,
            "ignored": 0,
            "duration_seconds": 0.0,
        }

    if spec["requires_build_std"] and not bool(toolchain["rust_src_installed"]):
        raise SystemExit(
            f"Sanitizer {sanitizer!r} requires -Zbuild-std, which needs `rust-src`; "
            "install it with `rustup component add rust-src`"
        )
    if spec["requires_miri"] and not bool(toolchain["miri_installed"]):
        raise SystemExit(
            "Miri requested, but `cargo miri` is not installed; "
            "install it with `rustup component add miri rust-src`"
        )

    started = time.monotonic()
    logs_dir.mkdir(parents=True, exist_ok=True)
    env = os.environ.copy()
    env.pop("RUSTFLAGS", None)
    env.pop("CARGO_ENCODED_RUSTFLAGS", None)
    if rustflags:
        env["CARGO_ENCODED_RUSTFLAGS"] = "\x1f".join(rustflags)
    env.update(env_options)

    total_passed = 0
    total_failed = 0
    total_ignored = 0
    any_failed = False
    invocations: list[dict[str, object]] = []
    log_chunks: list[str] = []

    for plan in plans:
        cmd = list(plan["command"])  # type: ignore[arg-type]
        inv_start = time.monotonic()
        proc = _run_logged(cmd, env=env, cwd=WORKSPACE_ROOT)
        counts = (
            parse_cargo_test_counts(proc.stdout)
            if plan["kind"] in ("cargo-test", "cargo-miri-test")
            else {"passed": 0, "failed": 0, "ignored": 0}
        )
        total_passed += counts["passed"]
        total_failed += counts["failed"]
        total_ignored += counts["ignored"]
        log_chunks.append(f"=== {plan['label']} ===\n$ {shlex.join(cmd)}\n{proc.stdout}\n")
        if proc.returncode != 0:
            any_failed = True
        invocations.append(
            {
                "label": plan["label"],
                "kind": plan["kind"],
                "command": cmd,
                "exit_code": proc.returncode,
                "counts": counts,
                "duration_seconds": round(time.monotonic() - inv_start, 3),
            }
        )

    log_path = logs_dir / f"{sanitizer}.log"
    log_path.write_text("\n".join(log_chunks), encoding="utf-8")

    return {
        "sanitizer": sanitizer,
        "display_name": spec["display_name"],
        "status": "failed" if any_failed else "passed",
        "supported_on_host": True,
        "requires_build_std": bool(spec["requires_build_std"]),
        "requires_miri": bool(spec["requires_miri"]),
        "reason": None,
        "linux_command": linux_command,
        "rustflags": rustflags,
        "env_options": env_options,
        "invocations": invocations,
        "passed": total_passed,
        "failed": total_failed,
        "ignored": total_ignored,
        "log_path": str(log_path),
        "duration_seconds": round(time.monotonic() - started, 3),
    }


def execute_c_abi_targets(
    *,
    targets: list[str],
    args: argparse.Namespace,
    toolchain: dict[str, object],
) -> dict[str, object]:
    sysroot = Path(str(toolchain["rustc_sysroot"]))
    rust_src_installed = bool(toolchain["rust_src_installed"])
    logs_dir = args.resolved_build_dir / "c-abi-targets" / "logs"
    started = time.monotonic()

    records: list[dict[str, object]] = []
    any_unexpected_failure = False

    for target in targets:
        spec = C_ABI_TARGET_BY_NAME[target]
        has_std = target_std_installed(sysroot, target)
        use_build_std = (not has_std) and rust_src_installed and (not args.no_build_std_fallback)
        target_dir = args.resolved_build_dir / "c-abi-targets" / "target" / target
        cmd = build_c_abi_target_command(
            target_triple=target,
            target_dir=target_dir,
            jobs=args.jobs,
            use_build_std=use_build_std,
        )

        if args.dry_run:
            records.append(
                {
                    "target": target,
                    "tier": spec["tier"],
                    "expected_status": spec["expected_status"],
                    "status": "planned",
                    "prebuilt_std_installed": has_std,
                    "use_build_std": use_build_std,
                    "command": cmd,
                    "notes": spec["notes"],
                    "duration_seconds": 0.0,
                }
            )
            continue

        if not has_std and not use_build_std:
            records.append(
                {
                    "target": target,
                    "tier": spec["tier"],
                    "expected_status": spec["expected_status"],
                    "status": "skipped-missing-target",
                    "prebuilt_std_installed": False,
                    "use_build_std": False,
                    "command": cmd,
                    "notes": f"Target std missing; run `rustup target add {target}`",
                    "duration_seconds": 0.0,
                }
            )
            if args.strict_targets and spec["expected_status"] == "pass":
                any_unexpected_failure = True
            continue

        logs_dir.mkdir(parents=True, exist_ok=True)
        t_start = time.monotonic()
        env = os.environ.copy()
        env.pop("RUSTFLAGS", None)
        env.pop("CARGO_ENCODED_RUSTFLAGS", None)
        proc = _run_logged(cmd, env=env, cwd=WORKSPACE_ROOT, timeout=600)
        log_path = logs_dir / f"{target}.log"
        log_path.write_text(f"$ {shlex.join(cmd)}\n{proc.stdout}\n", encoding="utf-8")

        expected = str(spec["expected_status"])
        marker = spec["expected_error_marker"]
        warning_count = len(re.findall(r"^warning:", proc.stdout, flags=re.M))

        if proc.returncode == 0:
            status = "passed" if expected == "pass" else "unexpected-pass"
        elif expected == "known-blocker" and marker and str(marker) in proc.stdout:
            status = "known-blocker"
            if args.fail_on_known_blockers:
                any_unexpected_failure = True
        elif use_build_std and (
            "dlltool" in proc.stdout or "Couldn't resolve host name" in proc.stdout
        ):
            status = "skipped-missing-target"
            if args.strict_targets and expected == "pass":
                any_unexpected_failure = True
        else:
            status = "failed"
            any_unexpected_failure = True

        records.append(
            {
                "target": target,
                "tier": spec["tier"],
                "expected_status": expected,
                "status": status,
                "exit_code": proc.returncode,
                "warning_count": warning_count,
                "prebuilt_std_installed": has_std,
                "use_build_std": use_build_std,
                "command": cmd,
                "log_path": str(log_path),
                "notes": spec["notes"],
                "duration_seconds": round(time.monotonic() - t_start, 3),
            }
        )

    overall_status = (
        "planned"
        if args.dry_run
        else ("failed" if any_unexpected_failure else "passed")
    )
    return {
        "status": overall_status,
        "targets": records,
        "counts": {
            "total": len(records),
            "passed": sum(1 for r in records if r["status"] == "passed"),
            "known_blocker": sum(1 for r in records if r["status"] == "known-blocker"),
            "unexpected_pass": sum(1 for r in records if r["status"] == "unexpected-pass"),
            "skipped_missing_target": sum(
                1 for r in records if r["status"] == "skipped-missing-target"
            ),
            "failed": sum(1 for r in records if r["status"] == "failed"),
            "planned": sum(1 for r in records if r["status"] == "planned"),
        },
        "duration_seconds": round(time.monotonic() - started, 3),
    }


def execute_fuzz_smoke(
    *,
    args: argparse.Namespace,
    toolchain: dict[str, object],
) -> dict[str, object]:
    corpus_dir = args.resolved_build_dir / "fuzz-smoke" / "corpus" / "jxl_decode"
    logs_dir = args.resolved_build_dir / "fuzz-smoke" / "logs"
    plans = build_fuzz_smoke_commands(mode=args.mode, corpus_dir=corpus_dir)

    if args.dry_run:
        return {
            "status": "planned",
            "corpus_dir": str(corpus_dir),
            "invocations": [
                {"label": p["label"], "kind": p["kind"], "command": p["command"]}
                for p in plans
            ],
            "duration_seconds": 0.0,
        }

    if not bool(toolchain["cargo_fuzz_installed"]):
        raise SystemExit(
            "Fuzz smoke requested, but `cargo-fuzz` is not in PATH; "
            "install it with `cargo install cargo-fuzz --version 0.13.2 --locked`"
        )

    started = time.monotonic()
    logs_dir.mkdir(parents=True, exist_ok=True)
    env = os.environ.copy()
    env.pop("RUSTFLAGS", None)
    env.pop("CARGO_ENCODED_RUSTFLAGS", None)

    invocations: list[dict[str, object]] = []
    log_chunks: list[str] = []
    any_failed = False

    for plan in plans:
        cmd = list(plan["command"])  # type: ignore[arg-type]
        cwd = Path(plan["cwd"])  # type: ignore[arg-type]
        step_env = env.copy()
        if plan["kind"] == "cargo-fuzz":
            # Prevent macOS ASan linker failures on libavif/dav1d INIT_ARRAY statics
            # (docs/fuzzing.md); cargo-fuzz appends its own ASan flags to RUSTFLAGS.
            step_env["RUSTFLAGS"] = "--cfg libavif_rs_asan"
        inv_start = time.monotonic()
        proc = _run_logged(cmd, env=step_env, cwd=cwd, timeout=900)
        log_chunks.append(f"=== {plan['label']} ===\n$ {shlex.join(cmd)}\n{proc.stdout}\n")
        invocations.append(
            {
                "label": plan["label"],
                "kind": plan["kind"],
                "command": cmd,
                "exit_code": proc.returncode,
                "duration_seconds": round(time.monotonic() - inv_start, 3),
            }
        )
        if proc.returncode != 0:
            any_failed = True
            break

    log_path = logs_dir / "fuzz-smoke.log"
    log_path.write_text("\n".join(log_chunks), encoding="utf-8")
    return {
        "status": "failed" if any_failed else "passed",
        "corpus_dir": str(corpus_dir),
        "invocations": invocations,
        "log_path": str(log_path),
        "duration_seconds": round(time.monotonic() - started, 3),
    }


def summarize_run(
    *,
    host_system: str,
    host_machine: str,
    host_name: str,
    target_triple: str,
    toolchain: dict[str, object],
    requested_sanitizers: list[str],
    profile: str,
    mode: str,
    dry_run: bool,
    strict_platform: bool,
    jobs: int,
    sanitizer_results: list[dict[str, object]],
    c_abi_record: dict[str, object] | None,
    fuzz_smoke_record: dict[str, object] | None,
    total_duration_seconds: float,
) -> dict[str, object]:
    return {
        "schema_version": 1,
        "generated_at_utc": datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
        "host": {
            "system": host_system,
            "machine": host_machine,
            "host_name": host_name,
            "target_triple": target_triple,
        },
        "toolchain": toolchain,
        "config": {
            "requested_sanitizers": list(requested_sanitizers),
            "profile": profile,
            "mode": mode,
            "dry_run": dry_run,
            "strict_platform": strict_platform,
            "jobs": jobs,
        },
        "platform_matrix": platform_capability_matrix(host_name, target_triple),
        "results": sanitizer_results,
        "c_abi_targets": c_abi_record,
        "fuzz_smoke": fuzz_smoke_record,
        "counts": {
            "sanitizers_requested": len(sanitizer_results),
            "sanitizers_passed": sum(1 for r in sanitizer_results if r["status"] == "passed"),
            "sanitizers_failed": sum(1 for r in sanitizer_results if r["status"] == "failed"),
            "sanitizers_skipped_platform": sum(
                1 for r in sanitizer_results if r["status"] == "skipped-platform"
            ),
            "sanitizers_planned": sum(1 for r in sanitizer_results if r["status"] == "planned"),
            "rust_tests_passed": sum(int(r.get("passed", 0)) for r in sanitizer_results),
            "rust_tests_failed": sum(int(r.get("failed", 0)) for r in sanitizer_results),
        },
        "total_duration_seconds": round(total_duration_seconds, 3),
    }


def parse_args(
    argv: list[str] | None = None,
    *,
    system: str | None = None,
    machine: str | None = None,
) -> argparse.Namespace:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--sanitizer",
        action="append",
        help=(
            "Sanitizer(s) to run: address, leak, thread, undefined, miri, or all "
            "(repeatable or comma-separated; default: all)"
        ),
    )
    parser.add_argument(
        "--skip-sanitizers",
        action="store_true",
        help="Skip sanitizer/Miri runs (useful with --check-c-abi-targets or --fuzz-smoke)",
    )
    parser.add_argument(
        "--mode",
        choices=("smoke", "full"),
        default="smoke",
        help="Test matrix breadth: smoke (PR/quick local) or full (weekly/deep)",
    )
    parser.add_argument(
        "--profile",
        choices=("release", "debug"),
        default="release",
        help="Cargo build profile for native sanitizers (default: release)",
    )
    parser.add_argument(
        "--check-c-abi-targets",
        action="store_true",
        help="Run cross-target `cargo check -p ferrisma-libjxl --lib --target <triple>` C ABI matrix",
    )
    parser.add_argument(
        "--c-abi-targets",
        action="append",
        help="Target triple(s) for --check-c-abi-targets (repeatable or comma-separated; default: all)",
    )
    parser.add_argument(
        "--no-build-std-fallback",
        action="store_true",
        help="Require prebuilt `rust-std` targets instead of falling back to `-Zbuild-std=std`",
    )
    parser.add_argument(
        "--strict-targets",
        action="store_true",
        help="Fail if any expected-pass C ABI target is skipped due to missing std/toolchain",
    )
    parser.add_argument(
        "--fail-on-known-blockers",
        action="store_true",
        help="Treat documented 32-bit known-blocker targets as failures",
    )
    parser.add_argument(
        "--fuzz-smoke",
        action="store_true",
        help="Seed and run bounded `jxl_decode` libFuzzer smoke plus `codecs/libjxl-rs/fuzz` unit tests",
    )
    parser.add_argument(
        "--build-dir",
        type=Path,
        help="Build and artifact directory inside the checkout (default: codecs/libjxl-rs/build/sanitizers-<host>-<profile>)",
    )
    parser.add_argument(
        "--summary-out",
        type=Path,
        help="Path for sanitizer-summary.json (default: <build-dir>/sanitizer-summary.json)",
    )
    parser.add_argument(
        "--jobs",
        type=int,
        default=min(4, os.cpu_count() or 2),
        help="Cargo build parallelism (default: min(4, CPU count))",
    )
    parser.add_argument(
        "--dry-run",
        action="store_true",
        help="Emit planned commands, platform gating, and sanitizer-summary.json without building or executing",
    )
    parser.add_argument(
        "--strict-platform",
        action="store_true",
        help="Exit non-zero if any requested sanitizer is unsupported on the current host",
    )

    args = parser.parse_args(argv)
    if args.jobs < 1:
        parser.error("--jobs must be >= 1")
    if args.c_abi_targets is not None:
        args.check_c_abi_targets = True
    if args.skip_sanitizers and not args.check_c_abi_targets and not args.fuzz_smoke:
        parser.error("--skip-sanitizers requires --check-c-abi-targets and/or --fuzz-smoke")

    try:
        args.host_name, args.target_triple = detect_host_target(system=system, machine=machine)
        args.host_system = platform.system() if system is None else system
        args.host_machine = platform.machine() if machine is None else machine
        args.sanitizers = [] if args.skip_sanitizers else resolve_sanitizers(args.sanitizer)
        args.resolved_c_abi_targets = (
            resolve_c_abi_targets(args.c_abi_targets) if args.check_c_abi_targets else []
        )
        build_dir = args.build_dir or default_build_dir(args.host_name, args.profile)
        args.resolved_build_dir = _ensure_within_workspace(build_dir)
        summary_out = args.summary_out or (args.resolved_build_dir / "sanitizer-summary.json")
        args.resolved_summary_out = _ensure_within_workspace(summary_out)
    except ValueError as exc:
        parser.error(str(exc))

    return args


def main(argv: list[str] | None = None) -> int:
    args = parse_args(argv)
    started = time.monotonic()
    toolchain = inspect_toolchain()

    sanitizer_results: list[dict[str, object]] = []
    for sanitizer in args.sanitizers:
        sanitizer_results.append(
            execute_sanitizer(sanitizer=sanitizer, args=args, toolchain=toolchain)
        )

    c_abi_record: dict[str, object] | None = None
    if args.check_c_abi_targets:
        c_abi_record = execute_c_abi_targets(
            targets=args.resolved_c_abi_targets,
            args=args,
            toolchain=toolchain,
        )

    fuzz_smoke_record: dict[str, object] | None = None
    if args.fuzz_smoke:
        fuzz_smoke_record = execute_fuzz_smoke(args=args, toolchain=toolchain)

    summary = summarize_run(
        host_system=args.host_system,
        host_machine=args.host_machine,
        host_name=args.host_name,
        target_triple=args.target_triple,
        toolchain=toolchain,
        requested_sanitizers=args.sanitizers,
        profile=args.profile,
        mode=args.mode,
        dry_run=args.dry_run,
        strict_platform=args.strict_platform,
        jobs=args.jobs,
        sanitizer_results=sanitizer_results,
        c_abi_record=c_abi_record,
        fuzz_smoke_record=fuzz_smoke_record,
        total_duration_seconds=time.monotonic() - started,
    )

    args.resolved_summary_out.parent.mkdir(parents=True, exist_ok=True)
    args.resolved_summary_out.write_text(json.dumps(summary, indent=2) + "\n", encoding="utf-8")

    if args.dry_run:
        print(json.dumps(summary, indent=2))
    else:
        for rec in sanitizer_results:
            if rec["status"] == "skipped-platform":
                print(
                    f"[SKIP-PLATFORM] {rec['sanitizer']}: {rec['reason']}\n"
                    f"  Run on Linux x86-64: {rec['linux_command']}",
                    flush=True,
                )
            else:
                print(
                    f"[{str(rec['status']).upper()}] {rec['sanitizer']} "
                    f"({rec['passed']} passed, {rec['failed']} failed, {rec['duration_seconds']}s)",
                    flush=True,
                )
        if c_abi_record is not None:
            c_counts = c_abi_record["counts"]
            print(
                f"[C-ABI-TARGETS:{str(c_abi_record['status']).upper()}] "
                f"passed={c_counts['passed']} known_blocker={c_counts['known_blocker']} "
                f"skipped={c_counts['skipped_missing_target']} failed={c_counts['failed']}",
                flush=True,
            )
        if fuzz_smoke_record is not None:
            print(
                f"[FUZZ-SMOKE:{str(fuzz_smoke_record['status']).upper()}] "
                f"({fuzz_smoke_record['duration_seconds']}s)",
                flush=True,
            )
        print(f"Summary written to {args.resolved_summary_out}", flush=True)

    counts = summary["counts"]
    if counts["sanitizers_failed"] > 0:
        return 1
    if c_abi_record is not None and c_abi_record["status"] == "failed":
        return 1
    if fuzz_smoke_record is not None and fuzz_smoke_record["status"] == "failed":
        return 1
    if args.strict_platform and counts["sanitizers_skipped_platform"] > 0:
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
