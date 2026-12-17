#!/usr/bin/env python3
"""Configure, build, verify linkage, and run upstream libavif FuzzTest targets against Rust.

This tool builds upstream `libavif`'s Google FuzzTest targets (`avif_fuzztest_*`)
against the translated Rust `ferrisma-libavif` static archive (`libavif.a`) using
the existing CMake overlay (`tools/local-dependencies.cmake` + `tools/rust-library.cmake`).

Modes:
- `unit` (default): FuzzTest unit-test/smoke mode (`FUZZTEST_FUZZING_MODE=OFF`),
  executing every discovered `FUZZ_TEST` property test with deterministic/seeded
  random inputs and upstream corpus seeds (`TEST_DATA_DIRS`).
- `fuzz`: Coverage-guided fuzzing mode (`FUZZTEST_FUZZING_MODE=ON`), running
  each discovered `FUZZ_TEST` entry point with `--fuzz=<Suite.Test>` for a
  bounded `--fuzz-for` duration.

Upstream snapshots under `upstream/` are never modified; pinned FuzzTest sources
are cloned into `build/deps/` and patched only in a disposable export directory
inside the build tree.
"""
from __future__ import annotations

import argparse
from concurrent.futures import ThreadPoolExecutor
import hashlib
import json
import os
from pathlib import Path
import platform
import re
import shlex
import shutil
import subprocess
import sys
import tarfile
import tempfile
import time

TOOLS_DIR = Path(__file__).resolve().parent
if str(TOOLS_DIR) not in sys.path:
    sys.path.insert(0, str(TOOLS_DIR))

from check_aom_linkage import consumer_owners
from check_aom_root_linkage import dynamic_graph

ROOT = TOOLS_DIR.parent
WORKSPACE_ROOT = ROOT.parents[1]

FUZZTEST_REPO = "https://github.com/google/fuzztest.git"
FUZZTEST_TAG = "2026-06-29"
FUZZTEST_REVISION = "704efb341c23011cab2a750efcdd16ad04882c80"
FUZZTEST_SUBDEPS = ("abseil-cpp", "re2", "googletest", "antlr_cpp")

UPSTREAM_FUZZTEST_TARGETS = (
    "avif_fuzztest_dec",
    "avif_fuzztest_dec_incr",
    "avif_fuzztest_enc_dec",
    "avif_fuzztest_enc_dec_anim",
    "avif_fuzztest_enc_dec_layered",
    "avif_fuzztest_enc_dec_incr",
    "avif_fuzztest_properties",
    "avif_fuzztest_read_image",
    "avif_fuzztest_yuvrgb",
)

TARGET_NOTES = {
    "avif_fuzztest_enc_dec_layered": (
        "Returns early when built with AVIF_LIBYUV=OFF because upstream gates "
        "layered scaling tests on avifLibYUVVersion() != 0."
    ),
}

# Exact patches from upstream/libavif/cmake/Modules/LocalFuzztest.cmake.
UPSTREAM_FUZZTEST_PATCHES = (
    ("cmake/FuzzTestFlagSetup.cmake", "-fsanitize=address", ""),
    ("cmake/FuzzTestFlagSetup.cmake", "-DADDRESS_SANITIZER", ""),
    (
        "fuzztest/internal/compatibility_mode.cc",
        "if (IsEnginePlaceholderInput(data))",
        "if (data.size() == 0)",
    ),
    (
        "cmake/BuildDependencies.cmake",
        "set(GTEST_HAS_ABSL ON)",
        "set(GTEST_HAS_ABSL OFF)",
    ),
)

DEFAULT_SEED = "OffQXb8u5_vZtH4-7wgVOLu_HNAhPIbLz7CFF13u3nk"
DEFAULT_STACK_LIMIT_KB = 512
DEFAULT_FUZZ_FOR = "10s"

REQUIRED_RUST_CRATES = ("avif", "aom", "dav1d", "sharpyuv")
FORBIDDEN_DYNAMIC_LIBS = re.compile(r"lib(?:avif|aom|dav1d|sharpyuv)(?:[.-]|$)")
FORBIDDEN_NATIVE_ARCHIVE = re.compile(r"(?:^|/)(?:libaom|libdav1d|libsharpyuv)\.a(?:\(|$)")
TEST_HARNESS_OBJECT_MARKERS = (
    "aviftest_helpers",
    "avif_fuzztest_helpers",
    "avifincrtest_helpers",
    "avif_apps",
    "avif_fuzztest_",
)


def digest(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def detect_host_target(system: str | None = None, machine: str | None = None) -> tuple[str, str]:
    host_system = platform.system() if system is None else system
    host_machine = platform.machine() if machine is None else machine
    if (host_system, host_machine) == ("Darwin", "arm64"):
        return "macos", "aarch64-apple-darwin"
    if (host_system, host_machine) == ("Linux", "x86_64"):
        return "linux", "x86_64-unknown-linux-gnu"
    raise ValueError(
        f"Unsupported native host {host_system}/{host_machine}; "
        "libavif-rs requires macOS ARM64 or GNU Linux x86-64"
    )


def read_upstream_fuzztest_tag(
    local_fuzztest_cmake: Path | None = None,
) -> str:
    path = local_fuzztest_cmake or (ROOT / "upstream/libavif/cmake/Modules/LocalFuzztest.cmake")
    match = re.search(r'set\(AVIF_FUZZTEST_TAG\s+"([^"]+)"\)', path.read_text())
    if not match:
        raise SystemExit(f"Could not read AVIF_FUZZTEST_TAG from {path}")
    return match.group(1)


def discover_upstream_targets(tests_cmake: Path | None = None) -> list[str]:
    path = tests_cmake or (ROOT / "upstream/libavif/tests/CMakeLists.txt")
    return re.findall(r"^\s*add_avif_fuzztest\(([A-Za-z0-9_]+)", path.read_text(), re.M)


def resolve_targets(
    requested: list[str] | None = None,
    excluded: list[str] | None = None,
    available: tuple[str, ...] = UPSTREAM_FUZZTEST_TARGETS,
) -> tuple[list[str], list[dict[str, object]]]:
    available_set = set(available)
    if requested:
        items: list[str] = []
        for raw in requested:
            for part in raw.split(","):
                name = part.strip()
                if name:
                    items.append(name)
        unknown = sorted(set(items) - available_set)
        if unknown:
            raise ValueError(f"Unknown FuzzTest target(s): {', '.join(unknown)}")
        selected_order = list(dict.fromkeys(items))
    else:
        selected_order = list(available)

    excluded_set: set[str] = set()
    if excluded:
        for raw in excluded:
            for part in raw.split(","):
                name = part.strip()
                if name:
                    excluded_set.add(name)
        unknown_excluded = sorted(excluded_set - available_set)
        if unknown_excluded:
            raise ValueError(f"Unknown excluded FuzzTest target(s): {', '.join(unknown_excluded)}")

    selected = [name for name in selected_order if name not in excluded_set]
    skipped = [
        {"name": name, "status": "skipped", "reason": "excluded by --exclude"}
        for name in selected_order
        if name in excluded_set
    ]
    if not selected:
        raise ValueError("No FuzzTest targets selected after applying filters")
    return selected, skipped


def resolve_compilers(
    system: str,
    c_compiler: str | None = None,
    cxx_compiler: str | None = None,
    llvm_prefix: Path | None = None,
) -> tuple[str | None, str | None]:
    if bool(c_compiler) != bool(cxx_compiler):
        raise ValueError("--c-compiler and --cxx-compiler must be provided together")
    if c_compiler and cxx_compiler:
        return c_compiler, cxx_compiler
    if llvm_prefix is not None:
        return str(llvm_prefix / "bin/clang"), str(llvm_prefix / "bin/clang++")
    if system == "Linux":
        # FuzzTest passes Clang-specific flags (-fsanitize-coverage=0 even in
        # unit-test mode, and coverage instrumentation in fuzzing mode).
        return "clang", "clang++"
    return None, None


def default_build_dir(
    mode: str,
    profile: str,
    host_name: str,
    features: list[str],
    root: Path = ROOT,
) -> Path:
    suffix = f"{host_name}-{profile}-{mode}"
    if features:
        suffix += "-" + "-".join(features)
    return root / "build" / f"fuzztest-{suffix}"


def default_archive_path(
    profile: str,
    cargo_target_dir: Path | None = None,
    workspace_root: Path = WORKSPACE_ROOT,
) -> Path:
    base = cargo_target_dir or Path(os.environ.get("CARGO_TARGET_DIR", workspace_root / "target"))
    return base / profile / "libavif.a"


def build_cargo_command(
    profile: str,
    features: list[str],
    cargo_target_dir: Path | None = None,
) -> list[str]:
    command = [
        "cargo",
        "rustc",
        "-p",
        "ferrisma-libavif",
        "--locked",
        "--lib",
        "--crate-type",
        "staticlib",
    ]
    if profile == "release":
        command.append("--release")
    all_features = ["c-abi", *(feature for feature in features if feature != "c-abi")]
    command += ["--features", ",".join(all_features)]
    if cargo_target_dir is not None:
        command += ["--target-dir", str(cargo_target_dir)]
    return command


def cached_subdep_dirs(deps_dir: Path | None, cmake_build_dir: Path) -> dict[str, Path]:
    found: dict[str, Path] = {}
    search_roots = []
    if deps_dir is not None:
        search_roots.append(deps_dir)
    search_roots.append(cmake_build_dir / "_deps")
    for name in FUZZTEST_SUBDEPS:
        for base in search_roots:
            for candidate in (base / f"{name}-src", base / name):
                if (candidate / "CMakeLists.txt").is_file():
                    found[name] = candidate.resolve()
                    break
            if name in found:
                break
    return found


def build_cmake_configure_command(
    *,
    source_dir: Path,
    cmake_build_dir: Path,
    archive_path: Path,
    fuzztest_source_dir: Path,
    mode: str,
    profile: str,
    features: list[str],
    root: Path = ROOT,
    c_compiler: str | None = None,
    cxx_compiler: str | None = None,
    subdep_dirs: dict[str, Path] | None = None,
    fetch_deps: bool = False,
) -> list[str]:
    if mode not in ("unit", "fuzz"):
        raise ValueError(f"Unsupported FuzzTest mode: {mode}")
    if profile not in ("release", "debug"):
        raise ValueError(f"Unsupported profile: {profile}")

    feature_set = set(features)
    command = [
        "cmake",
        "-S",
        str(source_dir),
        "-B",
        str(cmake_build_dir),
        "-G",
        "Ninja",
        f"-DCMAKE_BUILD_TYPE={'Debug' if profile == 'debug' else 'Release'}",
        "-DCMAKE_EXPORT_COMPILE_COMMANDS=ON",
        "-DCMAKE_POLICY_VERSION_MINIMUM=3.5",
        "-DCMAKE_C_FLAGS=-ffp-contract=off",
        "-DBUILD_SHARED_LIBS=OFF",
        "-DAVIF_BUILD_TESTS=ON",
        "-DAVIF_BUILD_APPS=OFF",
        "-DAVIF_GTEST=OFF",
        "-DAVIF_FUZZTEST=LOCAL",
        "-DAVIF_ENABLE_WERROR=OFF",
        "-DFUZZTEST_BUILD_TESTING=OFF",
        f"-DFUZZTEST_FUZZING_MODE={'ON' if mode == 'fuzz' else 'OFF'}",
        "-DANTLR_BUILD_CPP_TESTS=OFF",
        "-DAVIF_CODEC_AOM=SYSTEM",
        "-DAVIF_CODEC_DAV1D=SYSTEM",
        "-DAVIF_LIBSHARPYUV=SYSTEM",
        f"-DAVIF_LIBYUV={'SYSTEM' if 'libyuv' in feature_set else 'OFF'}",
        "-DAVIF_LIBXML2=SYSTEM",
        f"-DAVIF_ENABLE_EXPERIMENTAL_MINI={'ON' if 'mini' in feature_set else 'OFF'}",
        f"-DAVIF_ENABLE_EXPERIMENTAL_EXTENDED_PIXI={'ON' if 'extended-pixi' in feature_set else 'OFF'}",
        "-DLIBAVIF_RS_AOM_IN_RUST=ON",
        f"-DLIBAVIF_RS_ARCHIVE={archive_path}",
        f"-DLIBAVIF_RS_NATIVE_DEPENDENCY_ROOT={root}",
        f"-DCMAKE_PROJECT_libavif_INCLUDE={root / 'tools/local-dependencies.cmake'}",
        # Satisfy Finddav1d / Findlibsharpyuv without requiring native system
        # codec installs; rust-library.cmake removes dav1d/sharpyuv from link
        # requirements and supplies both from LIBAVIF_RS_ARCHIVE.
        f"-DDAV1D_LIBRARY={archive_path}",
        f"-DDAV1D_INCLUDE_DIR={root / 'upstream/dav1d/include'}",
        f"-DLIBSHARPYUV_LIBRARY={archive_path}",
        f"-DLIBSHARPYUV_INCLUDE_DIR={root / 'upstream/libwebp'}",
        f"-DFETCHCONTENT_SOURCE_DIR_FUZZTEST={fuzztest_source_dir}",
    ]
    if c_compiler and cxx_compiler:
        command += [
            f"-DCMAKE_C_COMPILER={c_compiler}",
            f"-DCMAKE_CXX_COMPILER={cxx_compiler}",
        ]
    subdeps = subdep_dirs or {}
    for name in FUZZTEST_SUBDEPS:
        if name in subdeps:
            command.append(f"-DFETCHCONTENT_SOURCE_DIR_{name.upper()}={subdeps[name]}")
    if not fetch_deps and all(name in subdeps for name in FUZZTEST_SUBDEPS):
        command.append("-DFETCHCONTENT_FULLY_DISCONNECTED=ON")
    return command


def build_cmake_build_command(
    cmake_build_dir: Path,
    targets: list[str],
    jobs: int,
) -> list[str]:
    return [
        "cmake",
        "--build",
        str(cmake_build_dir),
        "-j",
        str(jobs),
        "--target",
        *targets,
    ]


def apply_upstream_fuzztest_patches(source_dir: Path) -> dict[str, object]:
    """Apply the exact upstream LocalFuzztest.cmake patches to a disposable export."""
    applied: list[dict[str, str]] = []
    for rel_path, old, new in UPSTREAM_FUZZTEST_PATCHES:
        target = source_dir / rel_path
        if not target.is_file():
            raise SystemExit(f"Expected FuzzTest file missing for upstream patch: {target}")
        text = target.read_text()
        if old not in text:
            raise SystemExit(
                f"Expected upstream FuzzTest patch pattern not found in {rel_path}: {old!r}"
            )
        target.write_text(text.replace(old, new))
        applied.append({"file": rel_path, "old": old, "new": new})
    patch_digest = hashlib.sha256(
        json.dumps(applied, sort_keys=True).encode("utf-8")
    ).hexdigest()
    return {
        "tag": FUZZTEST_TAG,
        "revision": FUZZTEST_REVISION,
        "patches": applied,
        "patch_sha256": patch_digest,
    }


def prepare_fuzztest_source(
    deps_checkout: Path,
    export_dir: Path,
    *,
    fetch_deps: bool,
) -> dict[str, object]:
    upstream_tag = read_upstream_fuzztest_tag()
    if upstream_tag != FUZZTEST_TAG:
        raise SystemExit(
            f"Upstream LocalFuzztest.cmake tag ({upstream_tag}) differs from pinned {FUZZTEST_TAG}"
        )

    if not deps_checkout.exists():
        if not fetch_deps:
            raise SystemExit(
                f"Missing pinned FuzzTest checkout at {deps_checkout}; rerun with --fetch-deps"
            )
        deps_checkout.parent.mkdir(parents=True, exist_ok=True)
        run_cmd(["git", "clone", "--filter=blob:none", "--no-checkout", FUZZTEST_REPO, deps_checkout])
        run_cmd(["git", "-C", deps_checkout, "checkout", "--detach", FUZZTEST_REVISION])

    actual = subprocess.check_output(
        ["git", "-C", str(deps_checkout), "rev-parse", "HEAD"],
        text=True,
    ).strip()
    if actual != FUZZTEST_REVISION:
        raise SystemExit(
            f"Unexpected FuzzTest revision at {deps_checkout}: {actual}; expected {FUZZTEST_REVISION}"
        )

    stamp_path = export_dir / ".libavif-rs-fuzztest-patch.json"
    expected_digest = hashlib.sha256(
        json.dumps(
            [{"file": rel, "old": old, "new": new} for rel, old, new in UPSTREAM_FUZZTEST_PATCHES],
            sort_keys=True,
        ).encode("utf-8")
    ).hexdigest()
    if stamp_path.is_file():
        recorded = json.loads(stamp_path.read_text())
        if (
            recorded.get("revision") == FUZZTEST_REVISION
            and recorded.get("patch_sha256") == expected_digest
        ):
            return recorded
        shutil.rmtree(export_dir)

    export_dir.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryFile() as archive_file:
        run_cmd(["git", "-C", deps_checkout, "archive", FUZZTEST_REVISION], stdout=archive_file)
        archive_file.seek(0)
        with tarfile.open(fileobj=archive_file) as members:
            if sys.version_info >= (3, 12):
                members.extractall(export_dir, filter="data")
            else:
                members.extractall(export_dir)

    record = apply_upstream_fuzztest_patches(export_dir)
    stamp_path.write_text(json.dumps(record, indent=2) + "\n")
    return record


def verify_compile_commands(cmake_build_dir: Path) -> dict[str, object]:
    compile_db = cmake_build_dir / "compile_commands.json"
    if not compile_db.is_file():
        raise SystemExit(f"Missing CMake compilation database: {compile_db}")
    entries = json.loads(compile_db.read_text())
    avif_obj_files = [
        entry["file"] for entry in entries if "avif_obj.dir" in entry.get("command", "")
    ]
    if len(avif_obj_files) != 1 or Path(avif_obj_files[0]).name != "rust_archive_anchor.c":
        raise SystemExit(
            f"Unexpected C libavif implementation units compiled into avif_obj: {avif_obj_files}"
        )
    forbidden_c = [
        entry["file"]
        for entry in entries
        if "/upstream/libavif/src/" in entry["file"].replace("\\", "/")
        or "/upstream/libavif/third_party/libyuv/" in entry["file"].replace("\\", "/")
    ]
    if forbidden_c:
        raise SystemExit(f"Original C libavif/libyuv sources were compiled: {forbidden_c}")
    return {
        "compile_commands_sha256": digest(compile_db),
        "avif_obj_units": avif_obj_files,
        "c_libavif_units_compiled": 0,
    }


def _member_matches_crate(member: str, crate: str) -> bool:
    if not member.endswith(".rcgu.o"):
        return False
    return member.startswith(f"{crate}.") or member.startswith(f"{crate}-")


def verify_rust_archive(archive_path: Path) -> dict[str, object]:
    if not archive_path.is_file():
        raise SystemExit(f"Missing Rust static archive: {archive_path}")
    members = subprocess.check_output(["ar", "-t", str(archive_path)], text=True).splitlines()
    crate_units: dict[str, int] = {}
    for crate in REQUIRED_RUST_CRATES:
        count = sum(1 for name in members if _member_matches_crate(name, crate))
        if count == 0:
            raise SystemExit(
                f"Rust archive {archive_path} is missing codegen units for crate '{crate}'"
            )
        crate_units[crate] = count
    suspicious_c = [
        name
        for name in members
        if re.search(r"(?:^|/)(?:avif|aom|dav1d|sharpyuv)[^/]*\.c\.o$", name)
    ]
    if suspicious_c:
        raise SystemExit(f"Unexpected C object members inside Rust archive: {suspicious_c}")
    return {
        "path": str(archive_path),
        "sha256": digest(archive_path),
        "member_count": len(members),
        "rust_codegen_units": crate_units,
    }


def _is_rust_member(owner: str, archive_prefix: str, crate: str) -> bool:
    if not owner.startswith(f"{archive_prefix}(") or not owner.endswith(".rcgu.o)"):
        return False
    member = owner[len(archive_prefix) + 1 : -1]
    return _member_matches_crate(member, crate)


def _is_allowed_test_harness_owner(owner: str) -> bool:
    return any(marker in owner for marker in TEST_HARNESS_OBJECT_MARKERS)


def verify_binary_linkage(
    binary_path: Path,
    archive_path: Path,
    *,
    link_map_path: Path | None = None,
    check_dynamic: bool = True,
) -> dict[str, object]:
    binary = binary_path.resolve()
    archive = archive_path.resolve()
    link_map = (link_map_path or Path(str(binary) + ".map")).resolve()
    if not binary.is_file():
        raise SystemExit(f"Missing built FuzzTest executable: {binary}")
    if not link_map.is_file():
        raise SystemExit(f"Missing linker map for FuzzTest executable: {link_map}")

    owners, objects = consumer_owners(link_map)
    archive_prefix = str(archive)

    for obj in objects:
        if FORBIDDEN_NATIVE_ARCHIVE.search(obj):
            raise SystemExit(
                f"Forbidden native C codec archive loaded into {binary.name}: {obj}"
            )
        if "avif_obj.dir" in obj and not obj.endswith("rust_archive_anchor.c.o"):
            raise SystemExit(
                f"Forbidden C libavif object loaded into {binary.name}: {obj}"
            )

    rust_counts: dict[str, int] = {}
    for crate in REQUIRED_RUST_CRATES:
        rust_counts[crate] = sum(
            1 for owner in owners.values() if _is_rust_member(owner, archive_prefix, crate)
        )
    if rust_counts["avif"] == 0:
        raise SystemExit(
            f"FuzzTest executable {binary.name} loaded zero Rust libavif symbols from {archive}"
        )

    foreign_avif = [
        (sym, owner)
        for sym, owner in owners.items()
        if sym.startswith("avif")
        and not _is_rust_member(owner, archive_prefix, "avif")
        and not _is_allowed_test_harness_owner(owner)
    ]
    if foreign_avif:
        sample = ", ".join(f"{sym}={owner}" for sym, owner in foreign_avif[:5])
        raise SystemExit(
            f"Non-Rust libavif symbol(s) loaded into {binary.name}: {sample}"
        )

    for prefix, crate, allowed_crates in (
        ("aom_", "aom", ("aom",)),
        ("dav1d_", "dav1d", ("dav1d", "dav1d_kernels")),
        ("SharpYuv", "sharpyuv", ("sharpyuv", "libsharpyuv_core")),
    ):
        foreign_codec = [
            (sym, owner)
            for sym, owner in owners.items()
            if sym.startswith(prefix)
            and not any(
                _is_rust_member(owner, archive_prefix, allowed)
                for allowed in allowed_crates
            )
        ]
        if foreign_codec:
            sample = ", ".join(f"{sym}={owner}" for sym, owner in foreign_codec[:5])
            raise SystemExit(
                f"Non-Rust {crate} symbol(s) loaded into {binary.name}: {sample}"
            )

    dyn_graph: dict[str, list[str]] = {}
    if check_dynamic:
        dyn_graph = dynamic_graph(binary)
        for dep_path, imports in dyn_graph.items():
            for lib in imports:
                if FORBIDDEN_DYNAMIC_LIBS.search(Path(lib).name):
                    raise SystemExit(
                        f"Forbidden dynamic codec library in {binary.name}: {dep_path} -> {lib}"
                    )

    return {
        "executable": binary.name,
        "executable_sha256": digest(binary),
        "map_sha256": digest(link_map),
        "rust_symbols_loaded": rust_counts,
        "dynamic_dependency_nodes": len(dyn_graph),
        "forbidden_native_dependencies": 0,
    }


def parse_fuzz_test_list(output: str) -> list[str]:
    return re.findall(r"^\[\*\]\s+Fuzz test:\s+(\S+)\s*$", output, re.M)


def build_target_run_commands(
    binary_path: Path,
    *,
    mode: str,
    fuzz_tests: list[str],
    stack_limit_kb: int = DEFAULT_STACK_LIMIT_KB,
    fuzz_for: str = DEFAULT_FUZZ_FOR,
) -> list[tuple[str, list[str]]]:
    if mode == "unit":
        return [
            (
                binary_path.name,
                [str(binary_path), f"--stack_limit_kb={stack_limit_kb}"],
            )
        ]
    if mode == "fuzz":
        if not fuzz_tests:
            raise ValueError(f"No FuzzTest entry points discovered in {binary_path.name}")
        return [
            (
                f"{binary_path.name}@{entry}",
                [
                    str(binary_path),
                    f"--fuzz={entry}",
                    f"--fuzz_for={fuzz_for}",
                    f"--stack_limit_kb={stack_limit_kb}",
                ],
            )
            for entry in fuzz_tests
        ]
    raise ValueError(f"Unsupported FuzzTest mode: {mode}")


def run_cmd(command: list[object], **kwargs) -> subprocess.CompletedProcess:
    argv = [str(arg) for arg in command]
    print("+ " + shlex.join(argv), flush=True)
    return subprocess.run(argv, cwd=kwargs.pop("cwd", ROOT), check=True, **kwargs)


def execute_target(
    target_name: str,
    binary_path: Path,
    *,
    mode: str,
    test_data_dir: Path,
    temp_root: Path,
    logs_dir: Path,
    stack_limit_kb: int,
    fuzz_for: str,
    seed: str | None,
) -> dict[str, object]:
    target_tmp = temp_root / target_name
    target_tmp.mkdir(parents=True, exist_ok=True)
    logs_dir.mkdir(parents=True, exist_ok=True)

    env = os.environ.copy()
    env["TEST_DATA_DIRS"] = str(test_data_dir) + os.sep
    env["TMPDIR"] = str(target_tmp)
    env["TMP"] = str(target_tmp)
    env["TEMP"] = str(target_tmp)
    if seed:
        env["FUZZTEST_PRNG_SEED"] = seed

    list_proc = subprocess.run(
        [str(binary_path), "--list_fuzz_tests"],
        cwd=ROOT,
        env=env,
        text=True,
        encoding="utf-8",
        errors="replace",
        capture_output=True,
    )
    if list_proc.returncode != 0:
        log_path = logs_dir / f"{target_name}.log"
        log_path.write_text(list_proc.stdout + list_proc.stderr, encoding="utf-8")
        return {
            "name": target_name,
            "status": "failed",
            "exit_code": list_proc.returncode,
            "duration_seconds": 0.0,
            "fuzz_tests": [],
            "invocations": [],
            "log_path": str(log_path),
            "error": "Failed to list fuzz tests",
        }
    fuzz_tests = parse_fuzz_test_list(list_proc.stdout)

    invocations = build_target_run_commands(
        binary_path,
        mode=mode,
        fuzz_tests=fuzz_tests,
        stack_limit_kb=stack_limit_kb,
        fuzz_for=fuzz_for,
    )

    started = time.monotonic()
    combined_log: list[str] = []
    invocation_records: list[dict[str, object]] = []
    target_failed = False
    last_exit_code = 0

    for label, cmd in invocations:
        inv_start = time.monotonic()
        proc = subprocess.run(
            cmd,
            cwd=ROOT,
            env=env,
            text=True,
            encoding="utf-8",
            errors="replace",
            stdout=subprocess.PIPE,
            stderr=subprocess.STDOUT,
        )
        inv_elapsed = round(time.monotonic() - inv_start, 3)
        combined_log.append(f"=== {label} ===\n$ {shlex.join(cmd)}\n{proc.stdout}\n")
        invocation_records.append(
            {
                "label": label,
                "command": cmd,
                "exit_code": proc.returncode,
                "status": "passed" if proc.returncode == 0 else "failed",
                "duration_seconds": inv_elapsed,
            }
        )
        if proc.returncode != 0:
            target_failed = True
            last_exit_code = proc.returncode

    total_elapsed = round(time.monotonic() - started, 3)
    log_path = logs_dir / f"{target_name}.log"
    log_path.write_text("\n".join(combined_log), encoding="utf-8")

    record: dict[str, object] = {
        "name": target_name,
        "status": "failed" if target_failed else "passed",
        "exit_code": last_exit_code,
        "duration_seconds": total_elapsed,
        "fuzz_tests": fuzz_tests,
        "invocations": invocation_records,
        "log_path": str(log_path),
    }
    if target_name in TARGET_NOTES:
        record["note"] = TARGET_NOTES[target_name]
    return record


def summarize_run(
    *,
    host_name: str,
    target_triple: str,
    mode: str,
    profile: str,
    features: list[str],
    seed: str | None,
    stack_limit_kb: int,
    fuzz_for: str | None,
    archive_info: dict[str, object],
    compile_info: dict[str, object],
    binary_audits: list[dict[str, object]],
    target_results: list[dict[str, object]],
    skipped_targets: list[dict[str, object]],
    total_duration_seconds: float,
    patch_record: dict[str, object] | None = None,
    build_only: bool = False,
) -> dict[str, object]:
    all_targets = list(target_results) + list(skipped_targets)
    passed = sum(1 for item in target_results if item["status"] == "passed")
    failed = sum(1 for item in target_results if item["status"] == "failed")
    executed = sum(1 for item in target_results if item["status"] in ("passed", "failed"))
    discovered_fuzz_tests = sum(len(item.get("fuzz_tests", [])) for item in target_results)
    return {
        "schema_version": 1,
        "platform": {
            "host": host_name,
            "target_triple": target_triple,
        },
        "mode": mode,
        "profile": profile,
        "features": list(features),
        "build_only": build_only,
        "fuzztest": {
            "tag": FUZZTEST_TAG,
            "revision": FUZZTEST_REVISION,
            "patch_sha256": patch_record["patch_sha256"] if patch_record else None,
            "seed": seed,
            "stack_limit_kb": stack_limit_kb,
            "fuzz_for": fuzz_for if mode == "fuzz" else None,
        },
        "linkage": {
            "rust_archive": archive_info,
            "compile_commands": compile_info,
            "binaries": binary_audits,
            "verified": True,
        },
        "counts": {
            "upstream_total": len(UPSTREAM_FUZZTEST_TARGETS),
            "configured": len(all_targets),
            "built": len(binary_audits),
            "executed": executed,
            "passed": passed,
            "failed": failed,
            "skipped": len(skipped_targets),
            "discovered_fuzz_tests": discovered_fuzz_tests,
        },
        "targets": all_targets,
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
        "--mode",
        choices=("unit", "fuzz"),
        default="unit",
        help="unit: bounded seeded property tests; fuzz: coverage-guided fuzzing mode",
    )
    parser.add_argument(
        "--profile",
        choices=("release", "debug"),
        default="release",
        help="Rust and CMake build profile",
    )
    parser.add_argument(
        "--targets",
        action="append",
        help="Comma-separated or repeatable FuzzTest target names (default: all 9 upstream targets)",
    )
    parser.add_argument(
        "--exclude",
        action="append",
        help="Comma-separated or repeatable FuzzTest targets to skip explicitly",
    )
    parser.add_argument("--jobs", type=int, default=4, help="Parallel build/execution jobs")
    parser.add_argument(
        "--stack-limit-kb",
        type=int,
        default=DEFAULT_STACK_LIMIT_KB,
        help="FuzzTest --stack_limit_kb limit (upstream default: 512)",
    )
    parser.add_argument(
        "--fuzz-for",
        default=DEFAULT_FUZZ_FOR,
        help="Per-entry-point duration in --mode fuzz (e.g., 10s, 1m)",
    )
    parser.add_argument(
        "--seed",
        default=DEFAULT_SEED,
        help="FUZZTEST_PRNG_SEED for reproducible runs (pass empty string for random seed)",
    )
    parser.add_argument(
        "--fetch-deps",
        action="store_true",
        help="Clone pinned FuzzTest and allow CMake FetchContent to download its sub-dependencies",
    )
    parser.add_argument(
        "--build-only",
        action="store_true",
        help="Configure, build, and verify Rust linkage without executing the FuzzTest binaries",
    )
    parser.add_argument(
        "--run-only",
        action="store_true",
        help="Skip Cargo/CMake build and verify/run already-built FuzzTest binaries",
    )
    parser.add_argument(
        "--dry-run",
        action="store_true",
        help="Print the planned commands and configuration as JSON without executing",
    )
    parser.add_argument("--c-compiler", help="Explicit C compiler path or name")
    parser.add_argument("--cxx-compiler", help="Explicit C++ compiler path or name")
    parser.add_argument("--llvm-prefix", type=Path, help="LLVM prefix supplying bin/clang and bin/clang++")
    parser.add_argument("--archive", type=Path, help="Reuse an existing Rust libavif.a archive")
    parser.add_argument("--cargo-target-dir", type=Path, help="Explicit CARGO_TARGET_DIR for cargo build")
    parser.add_argument("--build-dir", type=Path, help="Build directory inside codecs/libavif-rs/build/")
    parser.add_argument(
        "--deps-dir",
        type=Path,
        help="Optional directory holding pre-fetched FuzzTest FetchContent sub-dependencies",
    )
    parser.add_argument(
        "--summary",
        type=Path,
        help="Path to write JSON summary report (default: <build-dir>/fuzztest-summary.json)",
    )
    parser.add_argument("--mini", action="store_true", help="Enable experimental AVIF mini feature")
    parser.add_argument(
        "--extended-pixi",
        action="store_true",
        help="Enable experimental AVIF extended-pixi feature",
    )
    parser.add_argument(
        "--libyuv",
        action="store_true",
        help="Enable optional external libyuv (must be prepared under build/deps/libyuv-build)",
    )

    args = parser.parse_args(argv)
    if args.jobs < 1:
        parser.error("--jobs must be positive")
    if args.stack_limit_kb < 1:
        parser.error("--stack-limit-kb must be positive")
    if args.build_only and args.run_only:
        parser.error("--build-only and --run-only are mutually exclusive")

    try:
        args.host_name, args.target_triple = detect_host_target(system=system, machine=machine)
    except ValueError as err:
        parser.error(str(err))

    args.features = [
        name
        for name, enabled in (
            ("mini", args.mini),
            ("extended-pixi", args.extended_pixi),
            ("libyuv", args.libyuv),
        )
        if enabled
    ]
    try:
        args.selected_targets, args.skipped_targets = resolve_targets(args.targets, args.exclude)
    except ValueError as err:
        parser.error(str(err))

    host_system = platform.system() if system is None else system
    try:
        args.resolved_c_compiler, args.resolved_cxx_compiler = resolve_compilers(
            host_system,
            c_compiler=args.c_compiler,
            cxx_compiler=args.cxx_compiler,
            llvm_prefix=args.llvm_prefix,
        )
    except ValueError as err:
        parser.error(str(err))

    if args.build_dir:
        build_dir = args.build_dir.resolve()
        if not build_dir.is_relative_to((ROOT / "build").resolve()):
            parser.error("--build-dir must stay inside codecs/libavif-rs/build/")
        args.build_dir = build_dir
    else:
        args.build_dir = default_build_dir(args.mode, args.profile, args.host_name, args.features)

    args.summary_path = (
        args.summary.resolve() if args.summary else args.build_dir / "fuzztest-summary.json"
    )
    args.seed_value = args.seed or None
    return args


def plan_execution(args: argparse.Namespace) -> dict[str, object]:
    cmake_build_dir = args.build_dir / "cmake-build"
    fuzztest_export = args.build_dir / "fuzztest-source"
    archive_path = (
        args.archive.resolve()
        if args.archive
        else default_archive_path(args.profile, args.cargo_target_dir)
    )
    subdeps = cached_subdep_dirs(args.deps_dir, cmake_build_dir)
    cargo_cmd = (
        None
        if (args.archive or args.run_only)
        else build_cargo_command(args.profile, args.features, args.cargo_target_dir)
    )
    cmake_configure_cmd = build_cmake_configure_command(
        source_dir=ROOT / "upstream/libavif",
        cmake_build_dir=cmake_build_dir,
        archive_path=archive_path,
        fuzztest_source_dir=fuzztest_export,
        mode=args.mode,
        profile=args.profile,
        features=args.features,
        c_compiler=args.resolved_c_compiler,
        cxx_compiler=args.resolved_cxx_compiler,
        subdep_dirs=subdeps,
        fetch_deps=args.fetch_deps,
    )
    cmake_build_cmd = build_cmake_build_command(
        cmake_build_dir,
        args.selected_targets,
        args.jobs,
    )
    return {
        "host": args.host_name,
        "target_triple": args.target_triple,
        "mode": args.mode,
        "profile": args.profile,
        "features": args.features,
        "fuzztest_tag": FUZZTEST_TAG,
        "fuzztest_revision": FUZZTEST_REVISION,
        "selected_targets": args.selected_targets,
        "skipped_targets": args.skipped_targets,
        "archive_path": str(archive_path),
        "build_dir": str(args.build_dir),
        "cmake_build_dir": str(cmake_build_dir),
        "fuzztest_source_dir": str(fuzztest_export),
        "summary_path": str(args.summary_path),
        "cargo_command": cargo_cmd,
        "cmake_configure_command": cmake_configure_cmd,
        "cmake_build_command": cmake_build_cmd,
    }


def main(argv: list[str] | None = None) -> int:
    started = time.monotonic()
    args = parse_args(argv)
    plan = plan_execution(args)
    if args.dry_run:
        print(json.dumps(plan, indent=2))
        return 0

    upstream_targets = discover_upstream_targets()
    if tuple(upstream_targets) != UPSTREAM_FUZZTEST_TARGETS:
        raise SystemExit(
            f"Upstream FuzzTest target inventory changed: {upstream_targets} != {list(UPSTREAM_FUZZTEST_TARGETS)}"
        )

    run_cmd(["cargo", "run", "--frozen", "-p", "ferrisma-xtask", "--", "provenance", "--codec", "avif"])

    cmake_build_dir = Path(plan["cmake_build_dir"])
    fuzztest_export = Path(plan["fuzztest_source_dir"])
    archive_path = Path(plan["archive_path"])
    patch_record: dict[str, object] | None = None

    if not args.run_only:
        deps_checkout = ROOT / "build/deps/libavif-fuzztest"
        patch_record = prepare_fuzztest_source(
            deps_checkout,
            fuzztest_export,
            fetch_deps=args.fetch_deps,
        )
        if plan["cargo_command"] is not None:
            run_cmd(plan["cargo_command"], cwd=WORKSPACE_ROOT)
        run_cmd(plan["cmake_configure_command"])
        run_cmd(plan["cmake_build_command"])
    else:
        stamp = fuzztest_export / ".libavif-rs-fuzztest-patch.json"
        if stamp.is_file():
            patch_record = json.loads(stamp.read_text())

    archive_info = verify_rust_archive(archive_path)
    compile_info = verify_compile_commands(cmake_build_dir)
    binary_audits = [
        verify_binary_linkage(cmake_build_dir / "tests" / target, archive_path)
        for target in args.selected_targets
    ]
    print(
        f"Verified Rust linkage for {len(binary_audits)} FuzzTest binaries "
        f"(0 C libavif units, 0 native codec dylibs)",
        flush=True,
    )

    target_results: list[dict[str, object]] = []
    if not args.build_only:
        test_data_dir = ROOT / "upstream/libavif/tests/data"
        temp_root = args.build_dir / "test-tmp"
        logs_dir = args.build_dir / "logs"

        def _run_one(target: str) -> dict[str, object]:
            return execute_target(
                target,
                cmake_build_dir / "tests" / target,
                mode=args.mode,
                test_data_dir=test_data_dir,
                temp_root=temp_root,
                logs_dir=logs_dir,
                stack_limit_kb=args.stack_limit_kb,
                fuzz_for=args.fuzz_for,
                seed=args.seed_value,
            )

        max_workers = max(1, min(args.jobs, len(args.selected_targets)))
        with ThreadPoolExecutor(max_workers=max_workers) as pool:
            target_results = list(pool.map(_run_one, args.selected_targets))

        for result in target_results:
            print(
                f"  [{result['status'].upper():6s}] {result['name']} "
                f"({len(result['fuzz_tests'])} fuzz tests, {result['duration_seconds']:.2f}s)",
                flush=True,
            )
            if result["status"] != "passed":
                log_file = Path(str(result["log_path"]))
                if log_file.is_file():
                    tail = "\n".join(log_file.read_text().splitlines()[-40:])
                    print(f"--- tail of {log_file} ---\n{tail}\n---", flush=True)

    run_cmd(["cargo", "run", "--frozen", "-p", "ferrisma-xtask", "--", "provenance", "--codec", "avif"])

    summary = summarize_run(
        host_name=args.host_name,
        target_triple=args.target_triple,
        mode=args.mode,
        profile=args.profile,
        features=args.features,
        seed=args.seed_value,
        stack_limit_kb=args.stack_limit_kb,
        fuzz_for=args.fuzz_for,
        archive_info=archive_info,
        compile_info=compile_info,
        binary_audits=binary_audits,
        target_results=target_results,
        skipped_targets=args.skipped_targets,
        total_duration_seconds=time.monotonic() - started,
        patch_record=patch_record,
        build_only=args.build_only,
    )
    args.summary_path.parent.mkdir(parents=True, exist_ok=True)
    args.summary_path.write_text(json.dumps(summary, indent=2) + "\n")

    counts = summary["counts"]
    print(
        f"libavif FuzzTest ({args.mode}, {args.profile}, {args.host_name}): "
        f"{counts['passed']}/{counts['executed']} passed, "
        f"{counts['failed']} failed, {counts['skipped']} skipped "
        f"({counts['discovered_fuzz_tests']} fuzz tests across {counts['built']} binaries); "
        f"summary: {args.summary_path}",
        flush=True,
    )
    return 1 if counts["failed"] > 0 else 0


if __name__ == "__main__":
    raise SystemExit(main())
