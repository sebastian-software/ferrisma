#!/usr/bin/env python3
"""Run TSan, LSan, MSan, and UBSan checks across AVIF codec crates and plan VMAF instrumentation.

Extends AddressSanitizer coverage (ADR 0009, ADR 0052) with ThreadSanitizer
(`thread`), LeakSanitizer (`leak`), MemorySanitizer (`memory`), and Undefined
Behavior checks (`undefined`: Rust `-Zub-checks=yes` + Clang `-fsanitize=undefined`)
for:
- `aom` (`ferrisma-libaom` + `tests/ports/aom_roundtrip.c`)
- `dav1d` (`ferrisma-dav1d` + `tests/ports/dav1d_api.c` + `ferrisma-libavif` `safe_api`)
- `sharpyuv` (`ferrisma-libavif-sharpyuv` + `tests/sharpyuv/extraction_boundaries.c`)

Also provides native `libvmaf` Meson sanitizer instrumentation planning (and
optional Linux execution when `--vmaf-source` is supplied), while recording that
`ferrisma-libaom` builds with `CONFIG_TUNE_VMAF=0` per ADR 0057.
"""
from __future__ import annotations

import argparse
from datetime import datetime, timezone
import hashlib
import json
import os
from pathlib import Path
import platform
import re
import shlex
import shutil
import struct
import subprocess
import sys
import time

TOOLS_DIR = Path(__file__).resolve().parent
ROOT = TOOLS_DIR.parent
WORKSPACE_ROOT = ROOT.parents[1]

ALL_SANITIZERS = ("thread", "leak", "memory", "undefined")
ALL_CRATES = ("aom", "dav1d", "sharpyuv")

# Tracked upstream AVIF fixtures whose `mdat` carries a single AV1 OBU frame
# suitable for offline multi-frame IVF wrapping for `dav1d_api.c`.
DAV1D_AVIF_FIXTURES = (
    ("8bit-srgb", "upstream/libavif/tests/data/colors_sdr_srgb.avif"),
    ("10bit-p3", "upstream/libavif/tests/data/colors_hdr_p3.avif"),
    ("12bit-still", "upstream/libavif/tests/data/weld_sato_12B_8B_q0.avif"),
)

# Runtime metadata per sanitizer.
SANITIZER_SPECS: dict[str, dict[str, object]] = {
    "thread": {
        "display_name": "ThreadSanitizer (TSan)",
        "rust_sanitizer": "thread",
        "requires_build_std": True,
        "runtime_stem": "tsan",
        "init_symbol": "__tsan_init",
        "meson_b_sanitize": "thread",
        "env_var": "TSAN_OPTIONS",
        "env_value": "halt_on_error=1:second_deadlock_stack=1",
        "supported_hosts": ("macos", "linux"),
    },
    "leak": {
        "display_name": "LeakSanitizer (LSan)",
        "rust_sanitizer": "leak",
        "requires_build_std": True,
        "runtime_stem": "lsan",
        "init_symbol": "__lsan_init",
        "meson_b_sanitize": "leak",
        "env_var": "LSAN_OPTIONS",
        "env_value": "exitcode=23:print_suppressions=0",
        "supported_hosts": ("linux",),
    },
    "memory": {
        "display_name": "MemorySanitizer (MSan)",
        "rust_sanitizer": "memory",
        "requires_build_std": True,
        "runtime_stem": "msan",
        "init_symbol": "__msan_init",
        "meson_b_sanitize": "memory",
        "env_var": "MSAN_OPTIONS",
        "env_value": "halt_on_error=1:exitcode=24",
        "supported_hosts": ("linux",),
    },
    "undefined": {
        "display_name": "UndefinedBehaviorSanitizer (Rust UB checks + Clang UBSan)",
        "rust_sanitizer": None,
        "requires_build_std": False,
        "runtime_stem": None,
        "init_symbol": "__ubsan_handle_",
        "meson_b_sanitize": "undefined",
        "env_var": "UBSAN_OPTIONS",
        "env_value": "halt_on_error=1:print_stacktrace=1:exitcode=25",
        "supported_hosts": ("macos", "linux"),
    },
}

CRATE_SPECS: dict[str, dict[str, object]] = {
    "aom": {
        "package": "ferrisma-libaom",
        "archive_name": "libaom.a",
        "c_source": "tests/ports/aom_roundtrip.c",
        "c_std": "c11",
        "include_dir": "upstream/aom",
        "smoke_rust_tests": (
            {"package": "ferrisma-libaom", "args": ("--lib", "--test", "fault_sweeps", "--test", "feature_configs", "--test", "dispatch_scope")},
        ),
        "full_rust_tests": (
            {"package": "ferrisma-libaom", "args": ("--lib", "--test", "fault_sweeps", "--test", "feature_configs", "--test", "dispatch_scope", "--test", "dsp_golden")},
        ),
    },
    "dav1d": {
        "package": "ferrisma-dav1d",
        "archive_name": "libdav1d.a",
        "c_source": "tests/ports/dav1d_api.c",
        "c_std": "c99",
        "include_dir": "upstream/dav1d/include",
        "smoke_rust_tests": (
            {"package": "ferrisma-libavif", "args": ("--test", "safe_api")},
        ),
        "full_rust_tests": (
            {"package": "ferrisma-libavif", "args": ("--test", "safe_api", "--test", "aom_feature_configs")},
        ),
    },
    "sharpyuv": {
        "package": "ferrisma-libavif-sharpyuv",
        "archive_name": "libsharpyuv.a",
        "c_source": "tests/sharpyuv/extraction_boundaries.c",
        "c_std": "c11",
        "include_dir": "upstream/libwebp",
        "smoke_rust_tests": (
            {"package": "ferrisma-libavif-sharpyuv", "args": ("--lib", "--tests")},
        ),
        "full_rust_tests": (
            {"package": "ferrisma-libavif-sharpyuv", "args": ("--lib", "--tests")},
        ),
    },
}


def digest(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def detect_host_target(
    system: str | None = None,
    machine: str | None = None,
) -> tuple[str, str]:
    host_system = platform.system() if system is None else system
    host_machine = platform.machine() if machine is None else machine
    if (host_system, host_machine) == ("Darwin", "arm64"):
        return "macos", "aarch64-apple-darwin"
    if (host_system, host_machine) == ("Linux", "x86_64"):
        return "linux", "x86_64-unknown-linux-gnu"
    raise ValueError(
        f"Unsupported native host {host_system}/{host_machine}; "
        "libavif-rs sanitizer checks require macOS ARM64 or GNU Linux x86-64"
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


def resolve_crates(requested: list[str] | None = None) -> list[str]:
    return _expand_csv_items(requested, ALL_CRATES, "crate")


def sanitizer_supported_on_host(host_name: str, sanitizer: str) -> tuple[bool, str | None]:
    if sanitizer not in SANITIZER_SPECS:
        raise ValueError(f"Unknown sanitizer: {sanitizer}")
    supported_hosts = SANITIZER_SPECS[sanitizer]["supported_hosts"]
    if host_name in supported_hosts:
        return True, None
    return (
        False,
        f"rustc -Zsanitizer={sanitizer} is only supported on Linux x86-64 "
        f"(x86_64-unknown-linux-gnu); {host_name} nightly rejects this target",
    )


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
            "rustflags": build_rustflags(sanitizer, host_name) if supported else [],
            "meson_b_sanitize": spec["meson_b_sanitize"],
            "reason": reason,
        }
    return matrix


def runtime_library_path(
    sysroot: Path,
    target_triple: str,
    sanitizer: str,
) -> Path | None:
    stem = SANITIZER_SPECS[sanitizer]["runtime_stem"]
    if stem is None:
        return None
    if target_triple == "aarch64-apple-darwin":
        filename = f"librustc-nightly_rt.{stem}.dylib"
    elif target_triple == "x86_64-unknown-linux-gnu":
        filename = f"librustc-nightly_rt.{stem}.a"
    else:
        raise ValueError(f"Unsupported target triple for sanitizer runtime: {target_triple}")
    return sysroot / "lib" / "rustlib" / target_triple / "lib" / filename


def build_rustflags(sanitizer: str, host_name: str) -> list[str]:
    supported, reason = sanitizer_supported_on_host(host_name, sanitizer)
    if not supported:
        raise ValueError(reason or f"{sanitizer} is unsupported on {host_name}")
    if sanitizer == "thread":
        return ["-Zsanitizer=thread", "-Cforce-frame-pointers=yes"]
    if sanitizer == "leak":
        return ["-Zsanitizer=leak", "-Cforce-frame-pointers=yes"]
    if sanitizer == "memory":
        return [
            "-Zsanitizer=memory",
            "-Zsanitizer-memory-track-origins=2",
            "-Cforce-frame-pointers=yes",
        ]
    if sanitizer == "undefined":
        # Respect workspace Cargo.toml's C2Rust overflow-checks=false contract
        # while enabling Rust runtime UB checks (alignment, null deref, enum/bool
        # validity, unsafe precondition checks) plus full frame pointers.
        return ["-Zub-checks=yes", "-Cforce-frame-pointers=yes"]
    raise ValueError(f"Unsupported sanitizer: {sanitizer}")


def build_c_flags(
    sanitizer: str,
    host_name: str,
    runtime_path: Path | None = None,
) -> tuple[list[str], list[str]]:
    """Return `(compile_flags, link_flags)` for Clang C harnesses."""
    supported, reason = sanitizer_supported_on_host(host_name, sanitizer)
    if not supported:
        raise ValueError(reason or f"{sanitizer} is unsupported on {host_name}")

    native_libs = (
        ["-lm", "-lpthread", "-liconv", "-lresolv"]
        if host_name == "macos"
        else ["-lpthread", "-lrt", "-lm", "-ldl", "-lutil"]
    )

    if sanitizer == "undefined":
        ubsan = ["-fsanitize=undefined", "-fno-sanitize-recover=undefined"]
        return [*ubsan, "-fno-omit-frame-pointer"], [*ubsan, *native_libs]

    if runtime_path is None:
        raise ValueError(f"Sanitizer {sanitizer!r} requires a Rust nightly runtime path")

    if sanitizer == "thread":
        compile_flags = ["-fsanitize=thread", "-fno-omit-frame-pointer"]
        disable_flag = "-fno-sanitize=thread"
    elif sanitizer == "leak":
        # LSan is a link-time runtime only; omitting -fsanitize=leak during
        # compilation avoids Clang's unused-argument warning on `-c`.
        compile_flags = ["-fno-omit-frame-pointer"]
        disable_flag = "-fno-sanitize=leak"
    elif sanitizer == "memory":
        compile_flags = [
            "-fsanitize=memory",
            "-fsanitize-memory-track-origins=2",
            "-fno-omit-frame-pointer",
        ]
        disable_flag = "-fno-sanitize=memory"
    else:
        raise ValueError(f"Unsupported sanitizer: {sanitizer}")

    if host_name == "macos":
        stem = SANITIZER_SPECS[sanitizer]["runtime_stem"]
        link_flags = [
            disable_flag,
            f"-L{runtime_path.parent}",
            f"-lrustc-nightly_rt.{stem}",
            f"-Wl,-rpath,{runtime_path.parent}",
            *native_libs,
        ]
    else:
        link_flags = [
            disable_flag,
            "-Wl,--whole-archive",
            str(runtime_path),
            "-Wl,--no-whole-archive",
            *native_libs,
        ]
    return compile_flags, link_flags


def resolve_c_compiler(
    host_name: str,
    c_compiler: str | None = None,
    llvm_prefix: Path | None = None,
) -> tuple[str, dict[str, str]]:
    extra_env: dict[str, str] = {}
    if c_compiler and llvm_prefix is not None:
        raise ValueError("Pass either --c-compiler or --llvm-prefix, not both")
    if c_compiler:
        return c_compiler, extra_env
    if llvm_prefix is not None:
        compiler = str(llvm_prefix / "bin" / "clang")
        if host_name == "macos":
            extra_env["DYLD_LIBRARY_PATH"] = f"{llvm_prefix / 'lib'}:/opt/homebrew/lib"
        return compiler, extra_env
    return "clang", extra_env


def default_build_dir(
    host_name: str,
    profile: str,
    root: Path = ROOT,
) -> Path:
    return root / "build" / f"sanitizers-{host_name}-{profile}"


def format_linux_invocation(
    sanitizer: str,
    crates: list[str],
    profile: str = "release",
    mode: str = "smoke",
    include_vmaf: bool = False,
) -> str:
    parts = [
        "python3",
        "codecs/libavif-rs/tools/run_sanitizers.py",
        "--sanitizer",
        sanitizer,
        "--crate",
        ",".join(crates),
        "--profile",
        profile,
        "--mode",
        mode,
    ]
    if include_vmaf:
        parts.append("--vmaf")
    return shlex.join(parts)


def build_cargo_test_commands(
    *,
    crate: str,
    sanitizer: str,
    profile: str,
    mode: str,
    target_triple: str,
    target_dir: Path,
    jobs: int,
    root: Path = ROOT,
) -> list[dict[str, object]]:
    spec = CRATE_SPECS[crate]
    key = "full_rust_tests" if mode == "full" else "smoke_rust_tests"
    requires_build_std = bool(SANITIZER_SPECS[sanitizer]["requires_build_std"])
    commands: list[dict[str, object]] = []
    for entry in spec[key]:
        cmd = [
            "cargo",
            "test",
            "--manifest-path",
            str(root / "Cargo.toml"),
            "-p",
            str(entry["package"]),
            *entry["args"],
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
        commands.append(
            {
                "package": entry["package"],
                "command": cmd,
                "requires_build_std": requires_build_std,
            }
        )
    return commands


def build_cargo_staticlib_command(
    *,
    crate: str,
    sanitizer: str,
    profile: str,
    target_triple: str,
    target_dir: Path,
    jobs: int,
    root: Path = ROOT,
) -> list[str]:
    spec = CRATE_SPECS[crate]
    requires_build_std = bool(SANITIZER_SPECS[sanitizer]["requires_build_std"])
    cmd = [
        "cargo",
        "rustc",
        "--manifest-path",
        str(root / "Cargo.toml"),
        "-p",
        str(spec["package"]),
        "--lib",
        "--features",
        "c-abi",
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
        cmd.append("--release")
    if requires_build_std:
        cmd.append("-Zbuild-std")
    return cmd


def build_c_harness_plan(
    *,
    crate: str,
    sanitizer: str,
    host_name: str,
    compiler: str,
    archive_path: Path,
    work_dir: Path,
    runtime_path: Path | None,
    mode: str,
    root: Path = ROOT,
) -> dict[str, object]:
    spec = CRATE_SPECS[crate]
    compile_san_flags, link_san_flags = build_c_flags(
        sanitizer,
        host_name,
        runtime_path=runtime_path,
    )
    source_path = root / str(spec["c_source"])
    include_dir = root / str(spec["include_dir"])
    obj_path = work_dir / f"{crate}_{sanitizer}.o"
    bin_path = work_dir / f"{crate}_{sanitizer}"
    map_path = Path(str(bin_path) + ".map")
    map_flag = f"-Wl,-map,{map_path}" if host_name == "macos" else f"-Wl,-Map,{map_path}"

    compile_cmd = [
        compiler,
        f"-std={spec['c_std']}",
        "-O2",
        "-g",
        "-ffp-contract=off",
        *compile_san_flags,
        "-I",
        str(include_dir),
        "-c",
        str(source_path),
        "-o",
        str(obj_path),
    ]
    link_cmd = [
        compiler,
        str(obj_path),
        str(archive_path),
        *link_san_flags,
        map_flag,
        "-o",
        str(bin_path),
    ]

    cases: list[dict[str, object]] = []
    if crate == "aom":
        combos = (
            [(8, 420, 0), (10, 444, 0), (12, 420, 1)]
            if mode == "smoke"
            else [
                (depth, chroma, mono)
                for depth in (8, 10, 12)
                for chroma, mono in ((420, 0), (422, 0), (444, 0), (420, 1))
            ]
        )
        for depth, chroma, mono in combos:
            cases.append(
                {
                    "label": f"roundtrip-{depth}bpc-{chroma}-mono{mono}",
                    "args": [str(depth), str(chroma), str(mono)],
                }
            )
    elif crate == "dav1d":
        cases.append({"label": "invalid-inputs", "args": ["invalid"]})
        cases.append({"label": "logging-and-error-props", "args": ["logging"]})
        fixtures_dir = work_dir / "ivf-fixtures"
        selected_fixtures = DAV1D_AVIF_FIXTURES if mode == "full" else DAV1D_AVIF_FIXTURES
        for fixture_name, rel_avif in selected_fixtures:
            ivf_path = fixtures_dir / f"{fixture_name}.ivf"
            if mode == "smoke":
                if fixture_name == "12bit-still":
                    matrix_rows = [(4, 2, 1, 1, 0)]
                else:
                    matrix_rows = [(1, 1, 0, 0, 0), (2, 1, 1, 1, 0), (4, 2, 1, 1, 0), (2, 2, 1, 1, 1)]
            else:
                matrix_rows = [
                    (threads, delay, grain, custom, 0)
                    for threads, delay in ((1, 1), (2, 1), (2, 2), (4, 2))
                    for grain in (0, 1)
                    for custom in (0, 1)
                ] + [
                    (threads, delay, 1, 1, 1)
                    for threads, delay in ((1, 1), (2, 2), (4, 2))
                ]
            for threads, delay, grain, custom, fail in matrix_rows:
                cases.append(
                    {
                        "label": f"{fixture_name}-t{threads}-d{delay}-g{grain}-c{custom}-f{fail}",
                        "avif_source": str(root / rel_avif),
                        "ivf_path": str(ivf_path),
                        "args": [
                            str(ivf_path),
                            str(threads),
                            str(delay),
                            str(grain),
                            str(custom),
                            str(fail),
                        ],
                    }
                )
    elif crate == "sharpyuv":
        cases.append({"label": "extraction-boundaries-16-cases", "args": []})
    else:
        raise ValueError(f"Unsupported crate: {crate}")

    return {
        "crate": crate,
        "source": str(source_path),
        "object": str(obj_path),
        "binary": str(bin_path),
        "link_map": str(map_path),
        "compile_command": compile_cmd,
        "link_command": link_cmd,
        "cases": cases,
    }


def build_vmaf_plan(
    *,
    sanitizers: list[str],
    host_name: str,
    vmaf_source: Path | None,
    build_dir: Path,
    compiler: str,
) -> dict[str, object]:
    """Plan native `libvmaf` Meson sanitizer instrumentation (ADR 0057 aware)."""
    source_root = vmaf_source if vmaf_source is not None else Path("<vmaf-source>/libvmaf")
    if vmaf_source is not None and (vmaf_source / "libvmaf" / "meson.build").is_file():
        source_root = vmaf_source / "libvmaf"

    cxx_compiler = compiler.replace("clang", "clang++") if "clang" in Path(compiler).name else "clang++"
    plans: list[dict[str, object]] = []
    for sanitizer in sanitizers:
        meson_san = str(SANITIZER_SPECS[sanitizer]["meson_b_sanitize"])
        vmaf_build = build_dir / f"vmaf-{sanitizer}"
        c_args = ["-fno-omit-frame-pointer"]
        if sanitizer == "undefined":
            c_args.append("-fno-sanitize-recover=undefined")
        elif sanitizer == "memory":
            c_args.append("-fsanitize-memory-track-origins=2")
        setup_cmd = [
            "meson",
            "setup",
            str(vmaf_build),
            str(source_root),
            "--buildtype=release",
            "-Ddefault_library=static",
            "-Denable_asm=false",
            "-Denable_tests=true",
            f"-Db_sanitize={meson_san}",
            f"-Dc_args={','.join(c_args)}",
            f"-Dcpp_args={','.join(c_args)}",
        ]
        compile_cmd = ["meson", "compile", "-C", str(vmaf_build)]
        test_cmd = ["meson", "test", "-C", str(vmaf_build), "--print-errorlogs"]
        plans.append(
            {
                "sanitizer": sanitizer,
                "meson_b_sanitize": meson_san,
                "build_dir": str(vmaf_build),
                "env": {"CC": compiler, "CXX": cxx_compiler},
                "setup_command": setup_cmd,
                "compile_command": compile_cmd,
                "test_command": test_cmd,
            }
        )

    if vmaf_source is None:
        status = "skipped-disabled"
        reason = (
            "ADR 0057 builds ferrisma-libaom with CONFIG_TUNE_VMAF=0 and drops native libvmaf; "
            "pass --vmaf-source <dir> on Linux x86-64 if a consumer re-enables CONFIG_TUNE_VMAF=1"
        )
    elif host_name != "linux":
        status = "skipped-platform"
        reason = (
            "Instrumented native libvmaf execution targets GNU Linux x86-64 with Meson and Clang"
        )
    else:
        status = "planned"
        reason = None

    return {
        "adr": "ADR 0057",
        "config_tune_vmaf": 0,
        "status": status,
        "reason": reason,
        "source_dir": str(vmaf_source) if vmaf_source is not None else None,
        "plans": plans,
    }


def extract_avif_mdat_to_ivf(
    avif_path: Path,
    out_ivf_path: Path,
    *,
    repeat_frames: int = 3,
) -> dict[str, object]:
    """Extract the raw AV1 OBU payload from a single-item AVIF `mdat` box into an IVF stream."""
    data = avif_path.read_bytes()
    offset = 0
    mdat: bytes | None = None
    while offset + 8 <= len(data):
        size, box_type = struct.unpack_from(">I4s", data, offset)
        header_len = 8
        if size == 1:
            if offset + 16 > len(data):
                break
            size = struct.unpack_from(">Q", data, offset + 8)[0]
            header_len = 16
        elif size == 0:
            size = len(data) - offset
        if size < header_len or offset + size > len(data):
            break
        if box_type == b"mdat":
            mdat = data[offset + header_len : offset + size]
            break
        offset += size
    if not mdat:
        raise ValueError(f"Could not extract non-empty mdat box from {avif_path}")

    frames = b"".join(
        struct.pack("<IQ", len(mdat), index) + mdat for index in range(repeat_frames)
    )
    ivf_header = struct.pack(
        "<4sHH4sHHIIII",
        b"DKIF",
        0,
        32,
        b"AV01",
        64,
        64,
        1,
        1,
        repeat_frames,
        0,
    )
    out_ivf_path.parent.mkdir(parents=True, exist_ok=True)
    out_ivf_path.write_bytes(ivf_header + frames)
    return {
        "source_avif": str(avif_path),
        "ivf_path": str(out_ivf_path),
        "obu_bytes": len(mdat),
        "frames": repeat_frames,
        "ivf_sha256": digest(out_ivf_path),
    }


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


def _parse_macho_dynamic_info(binary_path: Path) -> tuple[list[str], list[str]]:
    rpaths: list[str] = []
    imports: list[str] = []
    output = subprocess.check_output(["otool", "-l", str(binary_path)], text=True)
    blocks = output.split("Load command ")
    for block in blocks[1:]:
        if "cmd LC_RPATH" in block:
            match = re.search(r"path\s+(\S+)\s+\(offset", block)
            if match:
                rpaths.append(match.group(1))
        elif "cmd LC_LOAD_DYLIB" in block:
            match = re.search(r"name\s+(\S+)\s+\(offset", block)
            if match:
                imports.append(match.group(1))
    return rpaths, imports


def _elf_dynamic_needed(binary_path: Path) -> list[str]:
    if shutil.which("readelf"):
        output = subprocess.check_output(["readelf", "-d", str(binary_path)], text=True)
        return re.findall(r"\(NEEDED\)\s+Shared library:\s+\[([^\]]+)\]", output)
    if shutil.which("ldd"):
        output = subprocess.check_output(["ldd", str(binary_path)], text=True)
        return [line.strip().split()[0] for line in output.splitlines() if line.strip()]
    return []


def verify_sanitizer_linkage(
    binary_path: Path,
    sanitizer: str,
    host_name: str,
    runtime_path: Path | None = None,
) -> dict[str, object]:
    """Verify sanitizer instrumentation and single-runtime linkage in a built executable."""
    binary = binary_path.resolve()
    if not binary.is_file():
        raise SystemExit(f"Missing sanitizer executable for linkage verification: {binary}")

    nm_output = subprocess.check_output(["nm", str(binary)], text=True, stderr=subprocess.DEVNULL)
    spec = SANITIZER_SPECS[sanitizer]
    expected_sym = str(spec["init_symbol"])

    if sanitizer == "undefined":
        ubsan_hits = re.findall(
            r"\s[TtUuWw]\s+_{2,3}ubsan_handle_[A-Za-z0-9_]+",
            nm_output,
        )
        if not ubsan_hits:
            raise SystemExit(
                f"UBSan executable {binary.name} contains no __ubsan_handle_* symbols"
            )
        return {
            "verified": True,
            "sanitizer": sanitizer,
            "ubsan_symbol_count": len(ubsan_hits),
            "runtime_path": None,
        }

    if runtime_path is None:
        raise ValueError(f"Runtime path required to verify {sanitizer} linkage")
    expected_runtime = runtime_path.resolve()
    stem = str(spec["runtime_stem"])

    if host_name == "macos":
        sym_pattern = re.compile(rf"\s[Uu]\s+_{re.escape(expected_sym)}$", re.M)
        if sym_pattern.search(nm_output) is None:
            raise SystemExit(
                f"Mach-O {sanitizer} executable {binary.name} is missing undefined import _{expected_sym}"
            )
        rpaths, imports = _parse_macho_dynamic_info(binary)
        san_imports = [name for name in imports if stem in Path(name).name.lower()]
        if not san_imports:
            raise SystemExit(
                f"Mach-O {sanitizer} executable {binary.name} declares no {stem} LC_LOAD_DYLIB"
            )
        exe_dir = str(binary.parent)
        expanded_rpaths = [
            value.replace("@loader_path", exe_dir).replace("@executable_path", exe_dir)
            for value in rpaths
        ]
        resolved_imports: list[str] = []
        for imp in san_imports:
            if imp.startswith("@rpath/"):
                rel = imp.removeprefix("@rpath/")
                candidates = [Path(prefix) / rel for prefix in expanded_rpaths]
            else:
                candidates = [
                    Path(imp.replace("@loader_path", exe_dir).replace("@executable_path", exe_dir))
                ]
            match = next((c.resolve() for c in candidates if c.is_file()), None)
            if match != expected_runtime:
                raise SystemExit(
                    f"Mach-O {sanitizer} runtime mismatch in {binary.name}: "
                    f"{imp} resolved to {match}, expected {expected_runtime}"
                )
            resolved_imports.append(str(match))
        return {
            "verified": True,
            "sanitizer": sanitizer,
            "symbol": f"_{expected_sym}",
            "runtime_path": str(expected_runtime),
            "resolved_dylibs": resolved_imports,
        }

    # GNU Linux x86-64 ELF static runtime verification.
    sym_pattern = re.compile(rf"\s[TtWw]\s+{re.escape(expected_sym)}$", re.M)
    if sym_pattern.search(nm_output) is None:
        raise SystemExit(
            f"ELF {sanitizer} executable {binary.name} does not define {expected_sym}"
        )
    needed = _elf_dynamic_needed(binary)
    conflicting = [lib for lib in needed if f"lib{stem}" in Path(lib).name.lower()]
    if conflicting:
        raise SystemExit(
            f"ELF {sanitizer} executable {binary.name} unexpectedly imports dynamic sanitizer "
            f"library {conflicting} alongside static {expected_runtime}"
        )
    return {
        "verified": True,
        "sanitizer": sanitizer,
        "symbol": expected_sym,
        "runtime_path": str(expected_runtime),
        "conflicting_dynamic_libs": [],
    }


def inspect_toolchain(compiler: str, compiler_env: dict[str, str]) -> dict[str, object]:
    rustc_version = subprocess.check_output(["rustc", "-vV"], text=True).strip()
    sysroot = Path(subprocess.check_output(["rustc", "--print", "sysroot"], text=True).strip())
    env = os.environ.copy()
    env.update(compiler_env)
    clang_version = "unavailable"
    try:
        clang_version = subprocess.check_output(
            [compiler, "--version"], env=env, text=True
        ).splitlines()[0]
    except (OSError, subprocess.CalledProcessError):
        pass
    rust_src_dir = sysroot / "lib" / "rustlib" / "src" / "rust" / "library"
    return {
        "rustc_version": rustc_version.splitlines()[0],
        "rustc_sysroot": str(sysroot),
        "clang_compiler": compiler,
        "clang_version": clang_version,
        "rust_src_installed": rust_src_dir.is_dir(),
    }


def _run_logged(
    command: list[str],
    *,
    env: dict[str, str],
    cwd: Path,
    timeout: int = 900,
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


def summarize_run(
    *,
    host_system: str,
    host_machine: str,
    host_name: str,
    target_triple: str,
    toolchain: dict[str, object],
    requested_sanitizers: list[str],
    requested_crates: list[str],
    profile: str,
    mode: str,
    include_vmaf: bool,
    dry_run: bool,
    strict_platform: bool,
    jobs: int,
    sanitizer_results: list[dict[str, object]],
    vmaf_record: dict[str, object] | None,
    total_duration_seconds: float,
) -> dict[str, object]:
    rust_passed = 0
    rust_failed = 0
    c_passed = 0
    c_failed = 0
    for san_rec in sanitizer_results:
        for crate_rec in san_rec.get("crates", []):
            rt = crate_rec.get("rust_tests") or {}
            rust_passed += int(rt.get("passed", 0))
            rust_failed += int(rt.get("failed", 0))
            ch = crate_rec.get("c_harness") or {}
            c_passed += int(ch.get("cases_passed", 0))
            c_failed += int(ch.get("cases_failed", 0))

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
            "requested_crates": list(requested_crates),
            "profile": profile,
            "mode": mode,
            "include_vmaf": include_vmaf,
            "dry_run": dry_run,
            "strict_platform": strict_platform,
            "jobs": jobs,
        },
        "platform_matrix": platform_capability_matrix(host_name, target_triple),
        "results": sanitizer_results,
        "vmaf": vmaf_record,
        "counts": {
            "sanitizers_requested": len(sanitizer_results),
            "sanitizers_passed": sum(1 for r in sanitizer_results if r["status"] == "passed"),
            "sanitizers_failed": sum(1 for r in sanitizer_results if r["status"] == "failed"),
            "sanitizers_skipped_platform": sum(
                1 for r in sanitizer_results if r["status"] == "skipped-platform"
            ),
            "sanitizers_planned": sum(1 for r in sanitizer_results if r["status"] == "planned"),
            "rust_tests_passed": rust_passed,
            "rust_tests_failed": rust_failed,
            "c_harness_cases_passed": c_passed,
            "c_harness_cases_failed": c_failed,
        },
        "total_duration_seconds": round(total_duration_seconds, 3),
    }


def _ensure_within_workspace(path: Path, workspace_root: Path = WORKSPACE_ROOT) -> Path:
    resolved = path.resolve()
    root_resolved = workspace_root.resolve()
    try:
        resolved.relative_to(root_resolved)
    except ValueError as exc:
        raise ValueError(f"Path must stay inside repository checkout ({root_resolved}): {resolved}") from exc
    return resolved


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
        help="Sanitizer(s) to run: thread, leak, memory, undefined, or all (repeatable or comma-separated; default: all)",
    )
    parser.add_argument(
        "--crate",
        action="append",
        help="Crate(s) to test: aom, dav1d, sharpyuv, or all (repeatable or comma-separated; default: all)",
    )
    parser.add_argument(
        "--vmaf",
        action="store_true",
        help="Include native libvmaf Meson sanitizer instrumentation plan (and run when --vmaf-source is provided on Linux)",
    )
    parser.add_argument(
        "--vmaf-source",
        type=Path,
        help="Optional path to a native libvmaf source tree for Linux Meson instrumentation",
    )
    parser.add_argument(
        "--profile",
        choices=("release", "debug"),
        default="release",
        help="Cargo build profile (default: release)",
    )
    parser.add_argument(
        "--mode",
        choices=("smoke", "full"),
        default="smoke",
        help="Test matrix breadth: smoke (PR/quick local) or full (weekly/deep)",
    )
    parser.add_argument(
        "--c-compiler",
        help="Explicit Clang C compiler binary (default: clang)",
    )
    parser.add_argument(
        "--llvm-prefix",
        type=Path,
        help="Optional LLVM installation prefix (e.g. /opt/homebrew/opt/llvm@16)",
    )
    parser.add_argument(
        "--build-dir",
        type=Path,
        help="Build and artifact directory inside the checkout (default: codecs/libavif-rs/build/sanitizers-<host>-<profile>)",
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
    parser.add_argument(
        "--skip-c-harnesses",
        action="store_true",
        help="Run only Cargo/Rust sanitizer tests and skip Clang C-ABI harnesses",
    )
    parser.add_argument(
        "--skip-rust-tests",
        action="store_true",
        help="Run only Clang C-ABI harnesses against sanitized Rust staticlibs",
    )

    args = parser.parse_args(argv)
    if args.skip_c_harnesses and args.skip_rust_tests:
        parser.error("Cannot pass both --skip-c-harnesses and --skip-rust-tests")
    if args.jobs < 1:
        parser.error("--jobs must be >= 1")

    try:
        args.host_name, args.target_triple = detect_host_target(system=system, machine=machine)
        args.host_system = platform.system() if system is None else system
        args.host_machine = platform.machine() if machine is None else machine
        args.sanitizers = resolve_sanitizers(args.sanitizer)
        args.crates = resolve_crates(args.crate)
        args.resolved_c_compiler, args.compiler_env = resolve_c_compiler(
            args.host_name,
            c_compiler=args.c_compiler,
            llvm_prefix=args.llvm_prefix,
        )
        build_dir = args.build_dir or default_build_dir(args.host_name, args.profile)
        args.resolved_build_dir = _ensure_within_workspace(build_dir)
        summary_out = args.summary_out or (args.resolved_build_dir / "sanitizer-summary.json")
        args.resolved_summary_out = _ensure_within_workspace(summary_out)
    except ValueError as exc:
        parser.error(str(exc))

    if args.vmaf_source is not None:
        args.vmaf = True

    return args


def execute_sanitizer(
    *,
    sanitizer: str,
    crates: list[str],
    args: argparse.Namespace,
    sysroot: Path,
    rust_src_installed: bool,
) -> dict[str, object]:
    spec = SANITIZER_SPECS[sanitizer]
    supported, unsupported_reason = sanitizer_supported_on_host(args.host_name, sanitizer)
    linux_command = format_linux_invocation(
        sanitizer,
        crates,
        profile=args.profile,
        mode=args.mode,
        include_vmaf=args.vmaf,
    )

    if not supported:
        return {
            "sanitizer": sanitizer,
            "display_name": spec["display_name"],
            "status": "skipped-platform",
            "supported_on_host": False,
            "requires_build_std": bool(spec["requires_build_std"]),
            "reason": unsupported_reason,
            "linux_command": linux_command,
            "rustflags": [],
            "c_compile_flags": [],
            "c_link_flags": [],
            "runtime_path": None,
            "env_options": {str(spec["env_var"]): str(spec["env_value"])},
            "crates": [],
            "duration_seconds": 0.0,
        }

    rustflags = build_rustflags(sanitizer, args.host_name)
    runtime_path = runtime_library_path(sysroot, args.target_triple, sanitizer)
    c_compile_flags, c_link_flags = build_c_flags(
        sanitizer,
        args.host_name,
        runtime_path=runtime_path,
    )
    san_work_dir = args.resolved_build_dir / sanitizer
    target_dir = san_work_dir / "target"
    logs_dir = san_work_dir / "logs"
    env_options = {str(spec["env_var"]): str(spec["env_value"]), "RUST_BACKTRACE": "1"}

    if not args.dry_run:
        if runtime_path is not None and not runtime_path.is_file():
            raise SystemExit(
                f"Missing matching Rust nightly {sanitizer} runtime: {runtime_path}"
            )
        if spec["requires_build_std"] and not rust_src_installed:
            raise SystemExit(
                f"Sanitizer {sanitizer!r} requires -Zbuild-std, which needs the `rust-src` "
                "component; install it with `rustup component add rust-src`"
            )

    started = time.monotonic()
    crate_records: list[dict[str, object]] = []
    sanitizer_failed = False

    rust_env = os.environ.copy()
    rust_env.pop("RUSTFLAGS", None)
    rust_env.pop("DYLD_LIBRARY_PATH", None)
    rust_env["CARGO_ENCODED_RUSTFLAGS"] = "\x1f".join(rustflags)
    rust_env.update(env_options)

    c_env = os.environ.copy()
    c_env.update(args.compiler_env)
    c_env.update(env_options)

    for crate in crates:
        crate_spec = CRATE_SPECS[crate]
        rust_test_plans = build_cargo_test_commands(
            crate=crate,
            sanitizer=sanitizer,
            profile=args.profile,
            mode=args.mode,
            target_triple=args.target_triple,
            target_dir=target_dir,
            jobs=args.jobs,
        )
        staticlib_cmd = build_cargo_staticlib_command(
            crate=crate,
            sanitizer=sanitizer,
            profile=args.profile,
            target_triple=args.target_triple,
            target_dir=target_dir,
            jobs=args.jobs,
        )
        archive_path = target_dir / args.target_triple / args.profile / str(crate_spec["archive_name"])
        harness_plan = build_c_harness_plan(
            crate=crate,
            sanitizer=sanitizer,
            host_name=args.host_name,
            compiler=args.resolved_c_compiler,
            archive_path=archive_path,
            work_dir=san_work_dir / "c-harness",
            runtime_path=runtime_path,
            mode=args.mode,
        )

        if args.dry_run:
            crate_records.append(
                {
                    "crate": crate,
                    "package": crate_spec["package"],
                    "status": "planned",
                    "rust_tests": None
                    if args.skip_rust_tests
                    else {
                        "status": "planned",
                        "commands": [item["command"] for item in rust_test_plans],
                        "passed": 0,
                        "failed": 0,
                        "ignored": 0,
                    },
                    "c_harness": None
                    if args.skip_c_harnesses
                    else {
                        "status": "planned",
                        "staticlib_command": staticlib_cmd,
                        "compile_command": harness_plan["compile_command"],
                        "link_command": harness_plan["link_command"],
                        "cases_total": len(harness_plan["cases"]),
                        "cases_passed": 0,
                        "cases_failed": 0,
                    },
                }
            )
            continue

        logs_dir.mkdir(parents=True, exist_ok=True)
        crate_failed = False

        # 1. Cargo/Rust tests under sanitizer.
        rust_tests_record: dict[str, object] | None = None
        if not args.skip_rust_tests:
            rt_start = time.monotonic()
            total_passed = 0
            total_failed = 0
            total_ignored = 0
            invocations: list[dict[str, object]] = []
            log_chunks: list[str] = []
            rt_failed = False
            for plan in rust_test_plans:
                cmd = list(plan["command"])
                proc = _run_logged(cmd, env=rust_env, cwd=WORKSPACE_ROOT)
                counts = parse_cargo_test_counts(proc.stdout)
                total_passed += counts["passed"]
                total_failed += counts["failed"]
                total_ignored += counts["ignored"]
                log_chunks.append(f"$ {shlex.join(cmd)}\n{proc.stdout}\n")
                invocations.append(
                    {
                        "package": plan["package"],
                        "command": cmd,
                        "exit_code": proc.returncode,
                        "counts": counts,
                    }
                )
                if proc.returncode != 0:
                    rt_failed = True
                    crate_failed = True
            rt_log = logs_dir / f"{crate}-rust-tests.log"
            rt_log.write_text("\n".join(log_chunks), encoding="utf-8")
            rust_tests_record = {
                "status": "failed" if rt_failed else "passed",
                "passed": total_passed,
                "failed": total_failed,
                "ignored": total_ignored,
                "invocations": invocations,
                "duration_seconds": round(time.monotonic() - rt_start, 3),
                "log_path": str(rt_log),
            }

        # 2. Clang C-ABI harness linked against sanitized Rust staticlib.
        c_harness_record: dict[str, object] | None = None
        if not args.skip_c_harnesses:
            ch_start = time.monotonic()
            harness_dir = san_work_dir / "c-harness"
            harness_dir.mkdir(parents=True, exist_ok=True)
            ch_logs: list[str] = []
            ch_failed = False
            linkage_info: dict[str, object] | None = None
            cases_passed = 0
            cases_failed = 0
            case_records: list[dict[str, object]] = []

            build_proc = _run_logged(staticlib_cmd, env=rust_env, cwd=WORKSPACE_ROOT)
            ch_logs.append(f"$ {shlex.join(staticlib_cmd)}\n{build_proc.stdout}\n")
            if build_proc.returncode != 0:
                ch_failed = True
                crate_failed = True
            else:
                comp_cmd = list(harness_plan["compile_command"])
                link_cmd = list(harness_plan["link_command"])
                comp_proc = _run_logged(comp_cmd, env=c_env, cwd=WORKSPACE_ROOT)
                ch_logs.append(f"$ {shlex.join(comp_cmd)}\n{comp_proc.stdout}\n")
                if comp_proc.returncode != 0:
                    ch_failed = True
                    crate_failed = True
                else:
                    link_proc = _run_logged(link_cmd, env=c_env, cwd=WORKSPACE_ROOT)
                    ch_logs.append(f"$ {shlex.join(link_cmd)}\n{link_proc.stdout}\n")
                    if link_proc.returncode != 0:
                        ch_failed = True
                        crate_failed = True
                    else:
                        bin_path = Path(str(harness_plan["binary"]))
                        linkage_info = verify_sanitizer_linkage(
                            bin_path,
                            sanitizer,
                            args.host_name,
                            runtime_path=runtime_path,
                        )
                        prepared_ivfs: set[str] = set()
                        dav1d_hashes_by_fixture: dict[str, list[object]] = {}
                        for case in harness_plan["cases"]:
                            if "avif_source" in case and case["ivf_path"] not in prepared_ivfs:
                                extract_avif_mdat_to_ivf(
                                    Path(str(case["avif_source"])),
                                    Path(str(case["ivf_path"])),
                                )
                                prepared_ivfs.add(str(case["ivf_path"]))
                            run_cmd = [str(bin_path), *[str(a) for a in case["args"]]]
                            proc = subprocess.run(
                                run_cmd,
                                cwd=WORKSPACE_ROOT,
                                env=c_env,
                                stdout=subprocess.PIPE,
                                stderr=subprocess.PIPE,
                                timeout=180,
                            )
                            stderr_text = proc.stderr.decode("utf-8", errors="replace")
                            case_ok = proc.returncode == 0
                            case_note = None
                            if case_ok and crate == "dav1d" and "ivf_path" in case:
                                stdout_text = proc.stdout.decode("utf-8", errors="replace")
                                parsed = json.loads(stdout_text)
                                if parsed.get("live") != [0, 0, 0]:
                                    case_ok = False
                                    case_note = f"Non-zero live callbacks: {parsed.get('live')}"
                                elif str(case["args"][-1]) == "0":
                                    fixture_key = str(case["ivf_path"])
                                    pics = parsed.get("pictures", [])
                                    if not pics:
                                        case_ok = False
                                        case_note = "Decoded zero pictures"
                                    elif fixture_key in dav1d_hashes_by_fixture:
                                        if dav1d_hashes_by_fixture[fixture_key] != pics:
                                            case_ok = False
                                            case_note = "Cross-thread picture hash mismatch"
                                    else:
                                        dav1d_hashes_by_fixture[fixture_key] = pics
                            if case_ok:
                                cases_passed += 1
                            else:
                                cases_failed += 1
                                ch_failed = True
                                crate_failed = True
                            if not case_ok or stderr_text.strip():
                                ch_logs.append(
                                    f"=== {case['label']} (rc={proc.returncode}) ===\n"
                                    f"$ {shlex.join(run_cmd)}\n{stderr_text}\n"
                                )
                            case_records.append(
                                {
                                    "label": case["label"],
                                    "status": "passed" if case_ok else "failed",
                                    "exit_code": proc.returncode,
                                    "note": case_note,
                                }
                            )

            ch_log = logs_dir / f"{crate}-c-harness.log"
            ch_log.write_text("\n".join(ch_logs), encoding="utf-8")
            c_harness_record = {
                "status": "failed" if ch_failed else "passed",
                "binary": harness_plan["binary"],
                "link_map": harness_plan["link_map"],
                "linkage": linkage_info,
                "cases_total": len(harness_plan["cases"]),
                "cases_passed": cases_passed,
                "cases_failed": cases_failed,
                "cases": case_records,
                "duration_seconds": round(time.monotonic() - ch_start, 3),
                "log_path": str(ch_log),
            }

        if crate_failed:
            sanitizer_failed = True
        crate_records.append(
            {
                "crate": crate,
                "package": crate_spec["package"],
                "status": "failed" if crate_failed else "passed",
                "rust_tests": rust_tests_record,
                "c_harness": c_harness_record,
            }
        )

    status = "planned" if args.dry_run else ("failed" if sanitizer_failed else "passed")
    return {
        "sanitizer": sanitizer,
        "display_name": spec["display_name"],
        "status": status,
        "supported_on_host": True,
        "requires_build_std": bool(spec["requires_build_std"]),
        "reason": None,
        "linux_command": linux_command,
        "rustflags": rustflags,
        "c_compile_flags": c_compile_flags,
        "c_link_flags": c_link_flags,
        "runtime_path": str(runtime_path) if runtime_path is not None else None,
        "env_options": env_options,
        "crates": crate_records,
        "duration_seconds": round(time.monotonic() - started, 3),
    }


def execute_vmaf_if_enabled(
    vmaf_plan: dict[str, object],
    *,
    dry_run: bool,
    build_dir: Path,
) -> dict[str, object]:
    if dry_run or vmaf_plan["status"] != "planned":
        return vmaf_plan

    if not shutil.which("meson"):
        raise SystemExit("Running --vmaf with --vmaf-source requires `meson` in PATH")

    logs_dir = build_dir / "vmaf-logs"
    logs_dir.mkdir(parents=True, exist_ok=True)
    executed_plans: list[dict[str, object]] = []
    any_failed = False

    for item in vmaf_plan["plans"]:
        env = os.environ.copy()
        env.update(item["env"])
        vmaf_build = Path(str(item["build_dir"]))
        if vmaf_build.exists():
            shutil.rmtree(vmaf_build)
        logs: list[str] = []
        failed = False
        for step_name, key in (
            ("setup", "setup_command"),
            ("compile", "compile_command"),
            ("test", "test_command"),
        ):
            cmd = list(item[key])
            proc = _run_logged(cmd, env=env, cwd=WORKSPACE_ROOT)
            logs.append(f"=== {step_name} ===\n$ {shlex.join(cmd)}\n{proc.stdout}\n")
            if proc.returncode != 0:
                failed = True
                break
        log_path = logs_dir / f"vmaf-{item['sanitizer']}.log"
        log_path.write_text("\n".join(logs), encoding="utf-8")
        if failed:
            any_failed = True
        executed_plans.append(
            {
                **item,
                "status": "failed" if failed else "passed",
                "log_path": str(log_path),
            }
        )

    return {
        **vmaf_plan,
        "status": "failed" if any_failed else "passed",
        "plans": executed_plans,
    }


def main(argv: list[str] | None = None) -> int:
    args = parse_args(argv)
    started = time.monotonic()
    toolchain = inspect_toolchain(args.resolved_c_compiler, args.compiler_env)
    sysroot = Path(str(toolchain["rustc_sysroot"]))
    rust_src_installed = bool(toolchain["rust_src_installed"])

    sanitizer_results: list[dict[str, object]] = []
    for sanitizer in args.sanitizers:
        result = execute_sanitizer(
            sanitizer=sanitizer,
            crates=args.crates,
            args=args,
            sysroot=sysroot,
            rust_src_installed=rust_src_installed,
        )
        sanitizer_results.append(result)

    vmaf_record: dict[str, object] | None = None
    if args.vmaf:
        vmaf_plan = build_vmaf_plan(
            sanitizers=args.sanitizers,
            host_name=args.host_name,
            vmaf_source=args.vmaf_source,
            build_dir=args.resolved_build_dir,
            compiler=args.resolved_c_compiler,
        )
        vmaf_record = execute_vmaf_if_enabled(
            vmaf_plan,
            dry_run=args.dry_run,
            build_dir=args.resolved_build_dir,
        )

    summary = summarize_run(
        host_system=args.host_system,
        host_machine=args.host_machine,
        host_name=args.host_name,
        target_triple=args.target_triple,
        toolchain=toolchain,
        requested_sanitizers=args.sanitizers,
        requested_crates=args.crates,
        profile=args.profile,
        mode=args.mode,
        include_vmaf=args.vmaf,
        dry_run=args.dry_run,
        strict_platform=args.strict_platform,
        jobs=args.jobs,
        sanitizer_results=sanitizer_results,
        vmaf_record=vmaf_record,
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
                    f"[{rec['status'].upper()}] {rec['sanitizer']} ({rec['duration_seconds']}s)",
                    flush=True,
                )
        if vmaf_record is not None:
            print(
                f"[VMAF:{vmaf_record['status'].upper()}] {vmaf_record.get('reason') or 'completed'}",
                flush=True,
            )
        print(f"Summary written to {args.resolved_summary_out}", flush=True)

    counts = summary["counts"]
    if counts["sanitizers_failed"] > 0:
        return 1
    if vmaf_record is not None and vmaf_record["status"] == "failed":
        return 1
    if args.strict_platform and counts["sanitizers_skipped_platform"] > 0:
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
