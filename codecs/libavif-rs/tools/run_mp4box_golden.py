#!/usr/bin/env python3
"""Configure, build, verify linkage, and run upstream libavif MP4Box golden tests against Rust.

This tool builds upstream `libavif`'s CLI apps (`avifenc`, `avifdec`) and enables
`AVIF_ENABLE_GOLDEN_TESTS=ON` against the translated Rust `ferrisma-libavif` static
archive (`libavif.a`) using the existing CMake overlay (`tools/local-dependencies.cmake`
+ `tools/rust-library.cmake`) without modifying any vendored upstream files.

Upstream `upstream/libavif/tests/CMakeLists.txt` requires `${AVIF_SOURCE_DIR}/ext/gpac/bin/gcc/MP4Box`
to exist during CMake configure. To keep `upstream/libavif/` completely untouched
(preserving `cargo xtask provenance --codec avif`), this runner stages a symlinked source view
under `<build-dir>/libavif-source` whose `ext/gpac/bin/gcc/MP4Box` points to the
resolved or pinned GPAC 2.4.0 (`5d70253ac94e5840be7b86054131dd753af63cc7`) `MP4Box` binary.
"""
from __future__ import annotations

import argparse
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
import tempfile
import time

TOOLS_DIR = Path(__file__).resolve().parent
if str(TOOLS_DIR) not in sys.path:
    sys.path.insert(0, str(TOOLS_DIR))

from check_aom_linkage import consumer_owners
from check_aom_root_linkage import dynamic_graph

ROOT = TOOLS_DIR.parent
WORKSPACE_ROOT = ROOT.parents[1]

GPAC_REPO = "https://github.com/gpac/gpac.git"
GPAC_TAG = "v2.4.0"
GPAC_VERSION = "2.4.0"
GPAC_REVISION = "5d70253ac94e5840be7b86054131dd753af63cc7"
GPAC_SHORT_REVISION = "5d70253"

LIBARGPARSE_REPO = "https://github.com/kmurray/libargparse.git"
LIBARGPARSE_REVISION = "ee74d1b53bd680748af14e737378de57e2a0a954"

UPSTREAM_MP4BOX_GOLDEN_TESTS = (
    "test_cmd_enc_boxes_golden",
    "test_cmd_enc_gainmap_boxes_golden",
)

UPSTREAM_GOLDEN_COMPANION_TESTS = (
    "test_cmd_gainmap",
)

GOLDEN_TEST_FILES: dict[str, tuple[str, ...]] = {
    "test_cmd_enc_boxes_golden": (
        "kodim03_yuv420_8bpc.y4m.avif.xml",
        "circle-trns-after-plte.png.avif.xml",
        "paris_icc_exif_xmp.png.avif.xml",
        "dog_exif_extended_xmp_icc.jpg.avif.xml",
        "kodim03_23_animation.avif.xml",
        "kodim03_23_animation_keyframes.avif.xml",
    ),
    "test_cmd_enc_gainmap_boxes_golden": (
        "paris_exif_xmp_gainmap_bigendian.jpg.avif.xml",
        "paris_exif_xmp_icc_gainmap_bigendian.jpg.avif.xml",
        "paris_exif_xmp_gainmap_littleendian.jpg.avif.xml",
        "apple_gainmap_old.jpg.avif.xml",
        "apple_gainmap_new.jpg.avif.xml",
        "paris_exif_xmp_gainmap_bigendian_grid.avif.xml",
        "paris_exif_xmp_gainmap_bigendian_ignore.jpg.avif.xml",
    ),
}

AUDITED_APP_TARGETS = ("avifenc", "avifdec")

REQUIRED_RUST_CRATES = (
    "avif",
    "aom",
    "dav1d",
    "dav1d_kernels",
    "sharpyuv",
    "libsharpyuv_core",
)

FORBIDDEN_DYNAMIC_LIBS = re.compile(r"lib(?:avif|aom|dav1d|sharpyuv)(?:[.-]|$)")
FORBIDDEN_NATIVE_ARCHIVE = re.compile(r"(?:^|/)(?:libaom|libdav1d|libsharpyuv)\.a(?:\(|$)")

ALLOWED_APP_HARNESS_MARKERS = (
    "avif_apps",
    "avifenc.dir",
    "avifdec.dir",
    "avifenc.c.o",
    "avifdec.c.o",
    "aviftest_helpers",
    "avifincrtest_helpers",
)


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
        "libavif-rs requires macOS ARM64 or GNU Linux x86-64"
    )


def read_upstream_mp4box_pin(mp4box_sh: Path | None = None) -> tuple[str, str]:
    """Read pinned GPAC short commit and version from upstream ext/mp4box.sh."""
    path = mp4box_sh or (ROOT / "upstream/libavif/ext/mp4box.sh")
    match = re.search(
        r"^\s*git\s+checkout\s+([0-9a-fA-F]{7,40})\s+#\s*GPAC\s+([0-9]+(?:\.[0-9]+)+)",
        path.read_text(encoding="utf-8"),
        re.M,
    )
    if not match:
        raise SystemExit(f"Could not read pinned GPAC revision from {path}")
    return match.group(1), match.group(2)


def read_upstream_libargparse_pin(local_libargparse_cmake: Path | None = None) -> str:
    """Read pinned libargparse commit from upstream LocalLibargparse.cmake."""
    path = local_libargparse_cmake or (
        ROOT / "upstream/libavif/cmake/Modules/LocalLibargparse.cmake"
    )
    match = re.search(
        r"set\(AVIF_LIBARGPARSE_GIT_TAG\s+([0-9a-fA-F]{7,40})\)",
        path.read_text(encoding="utf-8"),
    )
    if not match:
        raise SystemExit(f"Could not read AVIF_LIBARGPARSE_GIT_TAG from {path}")
    return match.group(1)


def discover_upstream_golden_tests(
    tests_cmake: Path | None = None,
) -> dict[str, list[str]]:
    """Extract CTest targets inside the AVIF_ENABLE_GOLDEN_TESTS block."""
    path = tests_cmake or (ROOT / "upstream/libavif/tests/CMakeLists.txt")
    lines = path.read_text(encoding="utf-8").splitlines()
    block_lines: list[str] = []
    depth = 0
    in_block = False
    for line in lines:
        stripped = line.strip()
        if not in_block:
            if re.match(r"^if\(\s*AVIF_ENABLE_GOLDEN_TESTS\b", stripped):
                in_block = True
                depth = 1
                block_lines.append(line)
            continue
        block_lines.append(line)
        if re.match(r"^if\(", stripped):
            depth += 1
        elif re.match(r"^endif\(", stripped):
            depth -= 1
            if depth == 0:
                break

    if not block_lines:
        raise SystemExit(f"Could not find AVIF_ENABLE_GOLDEN_TESTS block in {path}")

    block_text = "\n".join(block_lines)
    mp4box_tests: list[str] = []
    companion_tests: list[str] = []
    for match in re.finditer(r"add_cmd_test\(\s*([A-Za-z0-9_]+)(.*?)\)", block_text, re.S):
        name, args_text = match.group(1), match.group(2)
        if "${MP4BOX_DIR}" in args_text:
            mp4box_tests.append(name)
        else:
            companion_tests.append(name)
    return {
        "mp4box_tests": mp4box_tests,
        "companion_tests": companion_tests,
    }


def discover_upstream_golden_files(goldens_dir: Path | None = None) -> list[str]:
    """Return sorted golden XML filenames from upstream tests/data/goldens/."""
    directory = goldens_dir or (ROOT / "upstream/libavif/tests/data/goldens")
    return sorted(p.name for p in directory.glob("*.avif.xml") if p.is_file())


def resolve_tests(
    requested: list[str] | None = None,
    excluded: list[str] | None = None,
    available: tuple[str, ...] = UPSTREAM_MP4BOX_GOLDEN_TESTS,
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
            raise ValueError(f"Unknown MP4Box golden test(s): {', '.join(unknown)}")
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
            raise ValueError(
                f"Unknown excluded MP4Box golden test(s): {', '.join(unknown_excluded)}"
            )

    selected = [name for name in selected_order if name not in excluded_set]
    skipped = [
        {"name": name, "status": "skipped", "reason": "excluded by --exclude"}
        for name in selected_order
        if name in excluded_set
    ]
    if not selected:
        raise ValueError("No MP4Box golden tests selected after applying filters")
    return selected, skipped


def parse_mp4box_version(output: str) -> dict[str, object]:
    """Parse `MP4Box -version` banner into structured version/revision fields."""
    banner = None
    for line in output.splitlines():
        if "GPAC version" in line:
            banner = line.strip()
            break

    version: str | None = None
    git_rev: str | None = None
    if banner:
        ver_match = re.search(r"GPAC version\s+([0-9]+(?:\.[0-9]+)+)", banner)
        if ver_match:
            version = ver_match.group(1)
        rev_match = re.search(r"-g([0-9a-fA-F]{7,40})\b", banner)
        if rev_match:
            git_rev = rev_match.group(1).lower()

    major_minor = ".".join(GPAC_VERSION.split(".")[:2])
    matches_pinned_revision = bool(
        git_rev and GPAC_REVISION.startswith(git_rev)
    )
    matches_pinned_version = bool(
        matches_pinned_revision
        or (version is not None and (version == GPAC_VERSION or version == major_minor))
    )
    return {
        "banner": banner,
        "version": version,
        "git_rev": git_rev,
        "pinned_version": GPAC_VERSION,
        "pinned_revision": GPAC_REVISION,
        "matches_pinned_version": matches_pinned_version,
        "matches_pinned_revision": matches_pinned_revision,
    }


def inspect_mp4box(mp4box_path: Path, *, temp_home: Path | None = None) -> dict[str, object]:
    """Run `MP4Box -version` and record path, SHA-256, and version metadata."""
    resolved = mp4box_path.resolve()
    if not resolved.is_file() or not os.access(resolved, os.X_OK):
        raise SystemExit(f"MP4Box executable is missing or not executable: {resolved}")
    env = os.environ.copy()
    if temp_home is not None:
        temp_home.mkdir(parents=True, exist_ok=True)
        env["HOME"] = str(temp_home)
    proc = subprocess.run(
        [str(resolved), "-version"],
        env=env,
        text=True,
        encoding="utf-8",
        errors="replace",
        stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT,
    )
    if proc.returncode != 0:
        raise SystemExit(
            f"MP4Box -version failed (exit {proc.returncode}) for {resolved}:\n{proc.stdout}"
        )
    parsed = parse_mp4box_version(proc.stdout)
    parsed["path"] = str(resolved)
    parsed["sha256"] = digest(resolved)
    return parsed


def default_gpac_dir(root: Path = ROOT) -> Path:
    return root / "build/deps/gpac"


def default_libargparse_dir(root: Path = ROOT) -> Path:
    return root / "build/deps/libargparse"


def prepare_pinned_libargparse(
    libargparse_dir: Path,
    *,
    fetch_deps: bool,
) -> Path:
    """Ensure pinned libargparse checkout exists outside upstream/."""
    upstream_rev = read_upstream_libargparse_pin()
    if upstream_rev != LIBARGPARSE_REVISION:
        raise SystemExit(
            f"Upstream LocalLibargparse.cmake pin ({upstream_rev}) differs from "
            f"pinned ({LIBARGPARSE_REVISION})"
        )
    if not libargparse_dir.exists():
        if not fetch_deps:
            raise SystemExit(
                f"Missing pinned libargparse checkout at {libargparse_dir}; "
                "rerun with --fetch-deps"
            )
        libargparse_dir.parent.mkdir(parents=True, exist_ok=True)
        run_cmd(["git", "clone", "--no-checkout", LIBARGPARSE_REPO, libargparse_dir])
        run_cmd(["git", "-C", libargparse_dir, "checkout", "--detach", LIBARGPARSE_REVISION])

    actual = subprocess.check_output(
        ["git", "-C", str(libargparse_dir), "rev-parse", "HEAD"],
        text=True,
    ).strip()
    if actual != LIBARGPARSE_REVISION:
        raise SystemExit(
            f"Unexpected libargparse revision at {libargparse_dir}: {actual}; "
            f"expected {LIBARGPARSE_REVISION}"
        )
    return libargparse_dir.resolve()


def find_existing_mp4box(
    *,
    explicit_mp4box: Path | None = None,
    gpac_dir: Path | None = None,
    allow_system_mp4box: bool = False,
    root: Path = ROOT,
    which_fn=shutil.which,
    extra_candidates: tuple[Path, ...] = (Path("/opt/homebrew/bin/MP4Box"),),
) -> tuple[Path | None, str]:
    """Locate an existing MP4Box executable without building anything."""
    if explicit_mp4box is not None:
        return explicit_mp4box.resolve(), "explicit"
    pinned_dir = (gpac_dir or default_gpac_dir(root)).resolve()
    pinned_bin = pinned_dir / "bin/gcc/MP4Box"
    if pinned_bin.is_file() and os.access(pinned_bin, os.X_OK):
        return pinned_bin, "pinned-build"
    if allow_system_mp4box:
        found = which_fn("MP4Box")
        if found:
            return Path(found).resolve(), "system"
        for candidate in extra_candidates:
            if candidate.is_file() and os.access(candidate, os.X_OK):
                return candidate.resolve(), "system"
    return None, "missing"


def prepare_pinned_mp4box(
    gpac_dir: Path,
    *,
    fetch_mp4box: bool,
    jobs: int,
) -> Path:
    """Clone (when requested) and build pinned GPAC 2.4.0 MP4Box outside upstream/."""
    short_rev, upstream_ver = read_upstream_mp4box_pin()
    if short_rev != GPAC_SHORT_REVISION or upstream_ver != GPAC_VERSION:
        raise SystemExit(
            f"Upstream ext/mp4box.sh pin ({short_rev}, GPAC {upstream_ver}) differs from "
            f"pinned ({GPAC_SHORT_REVISION}, GPAC {GPAC_VERSION})"
        )

    mp4box_bin = gpac_dir / "bin/gcc/MP4Box"
    if not gpac_dir.exists():
        if not fetch_mp4box:
            raise SystemExit(
                f"Missing pinned GPAC 2.4.0 checkout at {gpac_dir}; rerun with "
                "--fetch-mp4box, --mp4box <path>, or --allow-system-mp4box"
            )
        gpac_dir.parent.mkdir(parents=True, exist_ok=True)
        run_cmd(
            [
                "git",
                "clone",
                "--depth",
                "1",
                "--branch",
                GPAC_TAG,
                GPAC_REPO,
                gpac_dir,
            ]
        )

    actual = subprocess.check_output(
        ["git", "-C", str(gpac_dir), "rev-parse", "HEAD"],
        text=True,
    ).strip()
    if actual != GPAC_REVISION:
        raise SystemExit(
            f"Unexpected GPAC revision at {gpac_dir}: {actual}; expected {GPAC_REVISION}"
        )

    if not (mp4box_bin.is_file() and os.access(mp4box_bin, os.X_OK)):
        run_cmd(["./configure", "--static-bin"], cwd=gpac_dir)
        run_cmd(["make", f"-j{jobs}"], cwd=gpac_dir)

    if not (mp4box_bin.is_file() and os.access(mp4box_bin, os.X_OK)):
        raise SystemExit(f"GPAC build finished but {mp4box_bin} was not produced")
    return mp4box_bin.resolve()


def stage_upstream_source(
    upstream_dir: Path,
    staged_dir: Path,
    mp4box_path: Path,
) -> Path:
    """Create a symlinked upstream/libavif view providing ext/gpac/bin/gcc/MP4Box.

    Keeps `upstream/libavif/` completely untouched so `cargo xtask provenance --codec avif`
    stays green before, during, and after the build.
    """
    upstream = upstream_dir.resolve()
    staged = staged_dir.resolve()
    if staged.exists() or staged.is_symlink():
        shutil.rmtree(staged)
    staged.mkdir(parents=True, exist_ok=True)

    for entry in sorted(upstream.iterdir()):
        if entry.name == "ext":
            continue
        os.symlink(entry, staged / entry.name)

    ext_dir = staged / "ext"
    ext_dir.mkdir(parents=True, exist_ok=True)
    upstream_ext = upstream / "ext"
    if upstream_ext.is_dir():
        for entry in sorted(upstream_ext.iterdir()):
            if entry.name == "gpac":
                continue
            os.symlink(entry, ext_dir / entry.name)

    gcc_dir = ext_dir / "gpac/bin/gcc"
    gcc_dir.mkdir(parents=True, exist_ok=True)
    resolved_mp4box = mp4box_path.resolve()
    os.symlink(resolved_mp4box, gcc_dir / "MP4Box")
    # Preserve sibling libgpac shared libraries when MP4Box is dynamically linked.
    for sibling in sorted(resolved_mp4box.parent.glob("libgpac*")):
        if sibling.is_file() and not (gcc_dir / sibling.name).exists():
            os.symlink(sibling, gcc_dir / sibling.name)
    return staged


def default_build_dir(
    profile: str,
    host_name: str,
    features: list[str],
    root: Path = ROOT,
) -> Path:
    suffix = f"{host_name}-{profile}"
    if features:
        suffix += "-" + "-".join(features)
    return root / "build" / f"mp4box-golden-{suffix}"


def default_archive_path(
    profile: str,
    cargo_target_dir: Path | None = None,
    workspace_root: Path = WORKSPACE_ROOT,
) -> Path:
    base = cargo_target_dir or Path(
        os.environ.get("CARGO_TARGET_DIR", workspace_root / "target")
    )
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


def build_cmake_configure_command(
    *,
    source_dir: Path,
    cmake_build_dir: Path,
    archive_path: Path,
    profile: str,
    features: list[str],
    root: Path = ROOT,
    libargparse_dir: Path | None = None,
    c_compiler: str | None = None,
    cxx_compiler: str | None = None,
    golden_output_dir: Path | None = None,
) -> list[str]:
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
        "-DAVIF_BUILD_APPS=ON",
        "-DAVIF_BUILD_TESTS=ON",
        "-DAVIF_GTEST=OFF",
        "-DAVIF_ENABLE_GOLDEN_TESTS=ON",
        "-DAVIF_ENABLE_WERROR=OFF",
        "-DAVIF_CODEC_AOM=SYSTEM",
        "-DAVIF_CODEC_DAV1D=SYSTEM",
        "-DAVIF_LIBSHARPYUV=SYSTEM",
        f"-DAVIF_LIBYUV={'SYSTEM' if 'libyuv' in feature_set else 'OFF'}",
        "-DAVIF_LIBXML2=SYSTEM",
        "-DAVIF_ZLIBPNG=SYSTEM",
        "-DAVIF_JPEG=SYSTEM",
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
        f"-DGOLDEN_TESTS_OUTPUT_DIR={golden_output_dir or ''}",
    ]
    if libargparse_dir is not None:
        command += [
            f"-DFETCHCONTENT_SOURCE_DIR_LIBARGPARSE={libargparse_dir}",
            "-DFETCHCONTENT_FULLY_DISCONNECTED=ON",
        ]
    if c_compiler and cxx_compiler:
        command += [
            f"-DCMAKE_C_COMPILER={c_compiler}",
            f"-DCMAKE_CXX_COMPILER={cxx_compiler}",
        ]
    return command


def build_cmake_build_command(
    cmake_build_dir: Path,
    targets: tuple[str, ...] | list[str],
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


def verify_compile_commands(cmake_build_dir: Path) -> dict[str, object]:
    compile_db = cmake_build_dir / "compile_commands.json"
    if not compile_db.is_file():
        raise SystemExit(f"Missing CMake compilation database: {compile_db}")
    entries = json.loads(compile_db.read_text(encoding="utf-8"))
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
        if re.search(
            r"/(?:upstream/libavif|libavif-source)/(?:src|third_party/libyuv)/",
            entry["file"].replace("\\", "/"),
        )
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


def _is_allowed_app_harness_owner(owner: str) -> bool:
    return any(marker in owner for marker in ALLOWED_APP_HARNESS_MARKERS)


def verify_binary_linkage(
    binary_path: Path,
    archive_path: Path,
    *,
    link_map_path: Path | None = None,
    check_dynamic: bool = True,
    require_aom_symbols: bool = True,
) -> dict[str, object]:
    binary = binary_path.resolve()
    archive = archive_path.resolve()
    link_map = (link_map_path or Path(str(binary) + ".map")).resolve()
    if not binary.is_file():
        raise SystemExit(f"Missing built libavif executable: {binary}")
    if not link_map.is_file():
        raise SystemExit(f"Missing linker map for libavif executable: {link_map}")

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
    rust_objects: dict[str, int] = {}
    for crate in REQUIRED_RUST_CRATES:
        rust_counts[crate] = sum(
            1 for owner in owners.values() if _is_rust_member(owner, archive_prefix, crate)
        )
        rust_objects[crate] = sum(
            1 for obj in objects if _is_rust_member(obj, archive_prefix, crate)
        )
    if rust_counts["avif"] == 0:
        raise SystemExit(
            f"Executable {binary.name} loaded zero Rust libavif symbols from {archive}"
        )
    if require_aom_symbols and rust_counts["aom"] == 0:
        raise SystemExit(
            f"Executable {binary.name} loaded zero Rust libaom symbols from {archive}"
        )
    for crate in ("dav1d", "sharpyuv"):
        if rust_counts[crate] == 0:
            raise SystemExit(
                f"Executable {binary.name} loaded zero Rust {crate} symbols from {archive}"
            )
    for crate in ("dav1d_kernels", "libsharpyuv_core"):
        if rust_counts[crate] == 0 and rust_objects[crate] == 0:
            raise SystemExit(
                f"Executable {binary.name} loaded zero Rust {crate} members from {archive}"
            )

    foreign_avif = [
        (sym, owner)
        for sym, owner in owners.items()
        if sym.startswith("avif")
        and not _is_rust_member(owner, archive_prefix, "avif")
        and not _is_allowed_app_harness_owner(owner)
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
        "rust_objects_loaded": rust_objects,
        "dynamic_dependency_nodes": len(dyn_graph),
        "forbidden_native_dependencies": 0,
    }


def query_ctest_inventory(cmake_build_dir: Path) -> list[str]:
    """Read registered CTest names without modifying LastTest.log."""
    with tempfile.TemporaryDirectory(prefix="libavif-mp4box-ctest-") as directory:
        query_dir = Path(directory)
        for source in cmake_build_dir.rglob("CTestTestfile.cmake"):
            destination = query_dir / source.relative_to(cmake_build_dir)
            destination.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(source, destination)
        raw = subprocess.check_output(
            ["ctest", "--test-dir", str(query_dir), "--show-only=json-v1"],
            text=True,
        )
    record = json.loads(raw)
    return [item["name"] for item in record.get("tests", [])]


def parse_golden_test_output(output: str) -> list[dict[str, object]]:
    """Parse per-file pass/fail outcomes from `golden_test_common.sh` output."""
    cases: list[dict[str, object]] = []
    current: dict[str, object] | None = None
    for raw_line in output.splitlines():
        # Strip CTest verbose prefix (`1: ` or `2: `).
        line = re.sub(r"^\d+:\s?", "", raw_line).strip()
        testing_match = re.match(r"^Testing\s+(?:\./)?(.+\.avif)$", line)
        if testing_match:
            avif_name = testing_match.group(1)
            current = {
                "avif": avif_name,
                "golden": f"{avif_name}.xml",
                "status": "unknown",
            }
            cases.append(current)
            continue
        if current is None:
            continue
        if line == "Passed":
            current["status"] = "passed"
            continue
        diff_match = re.match(
            r"^FAILED:\s+Differences found for file\s+(\S+),\s+see details in\s+(.+)$",
            line,
        )
        if diff_match:
            current["status"] = "failed"
            current["reason"] = "golden_diff"
            current["diff_path"] = diff_match.group(2).strip()
            continue
        missing_match = re.match(r"^FAILED:\s+Missing golden file\s+(.+)$", line)
        if missing_match:
            current["status"] = "failed"
            current["reason"] = "missing_golden"
            current["expected_golden_path"] = missing_match.group(1).strip()
    return cases


def execute_ctest_golden(
    test_name: str,
    cmake_build_dir: Path,
    *,
    temp_root: Path,
    logs_dir: Path,
) -> dict[str, object]:
    """Run one registered MP4Box golden CTest target with isolated TMPDIR/HOME."""
    test_tmp = temp_root / test_name
    test_home = temp_root / f"{test_name}-home"
    test_tmp.mkdir(parents=True, exist_ok=True)
    test_home.mkdir(parents=True, exist_ok=True)
    logs_dir.mkdir(parents=True, exist_ok=True)

    env = os.environ.copy()
    env["TMPDIR"] = str(test_tmp)
    env["TMP"] = str(test_tmp)
    env["TEMP"] = str(test_tmp)
    env["HOME"] = str(test_home)

    cmd = [
        "ctest",
        "--test-dir",
        str(cmake_build_dir),
        "-R",
        f"^{re.escape(test_name)}$",
        "--output-on-failure",
        "-V",
    ]
    started = time.monotonic()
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
    elapsed = round(time.monotonic() - started, 3)

    log_path = logs_dir / f"{test_name}.log"
    log_path.write_text(f"$ {shlex.join(cmd)}\n{proc.stdout}", encoding="utf-8")

    cases = parse_golden_test_output(proc.stdout)
    expected_goldens = list(GOLDEN_TEST_FILES.get(test_name, ()))
    observed_goldens = sorted(str(item["golden"]) for item in cases)
    passed_cases = sum(1 for item in cases if item["status"] == "passed")
    failed_cases = sum(1 for item in cases if item["status"] == "failed")
    inventory_ok = (not expected_goldens) or (observed_goldens == sorted(expected_goldens))
    status = "passed" if (proc.returncode == 0 and failed_cases == 0 and inventory_ok) else "failed"

    record: dict[str, object] = {
        "name": test_name,
        "status": status,
        "exit_code": proc.returncode,
        "duration_seconds": elapsed,
        "command": cmd,
        "expected_golden_count": len(expected_goldens),
        "observed_golden_count": len(cases),
        "passed_goldens": passed_cases,
        "failed_goldens": failed_cases,
        "golden_inventory_matched": inventory_ok,
        "cases": cases,
        "log_path": str(log_path),
    }
    if not inventory_ok:
        record["error"] = (
            f"Observed golden files {observed_goldens} != expected {sorted(expected_goldens)}"
        )
    return record


def summarize_run(
    *,
    host_name: str,
    target_triple: str,
    profile: str,
    features: list[str],
    mp4box_info: dict[str, object],
    mp4box_source: str,
    archive_info: dict[str, object],
    compile_info: dict[str, object],
    binary_audits: list[dict[str, object]],
    ctest_inventory: list[str],
    test_results: list[dict[str, object]],
    skipped_tests: list[dict[str, object]],
    total_duration_seconds: float,
    build_only: bool = False,
) -> dict[str, object]:
    all_tests = list(test_results) + list(skipped_tests)
    passed_tests = sum(1 for item in test_results if item["status"] == "passed")
    failed_tests = sum(1 for item in test_results if item["status"] == "failed")
    executed_tests = sum(
        1 for item in test_results if item["status"] in ("passed", "failed")
    )
    golden_files_passed = sum(int(item.get("passed_goldens", 0)) for item in test_results)
    golden_files_failed = sum(int(item.get("failed_goldens", 0)) for item in test_results)
    golden_files_observed = sum(
        int(item.get("observed_golden_count", 0)) for item in test_results
    )
    total_upstream_goldens = sum(len(files) for files in GOLDEN_TEST_FILES.values())
    return {
        "schema_version": 1,
        "platform": {
            "host": host_name,
            "target_triple": target_triple,
        },
        "profile": profile,
        "features": list(features),
        "build_only": build_only,
        "mp4box": {
            **mp4box_info,
            "source": mp4box_source,
        },
        "linkage": {
            "rust_archive": archive_info,
            "compile_commands": compile_info,
            "binaries": binary_audits,
            "verified": True,
        },
        "ctest": {
            "registered_count": len(ctest_inventory),
            "golden_tests_registered": [
                name for name in UPSTREAM_MP4BOX_GOLDEN_TESTS if name in ctest_inventory
            ],
            "companion_tests_registered": [
                name for name in UPSTREAM_GOLDEN_COMPANION_TESTS if name in ctest_inventory
            ],
        },
        "counts": {
            "upstream_golden_tests_total": len(UPSTREAM_MP4BOX_GOLDEN_TESTS),
            "upstream_golden_files_total": total_upstream_goldens,
            "configured": len(all_tests),
            "audited_binaries": len(binary_audits),
            "executed": executed_tests,
            "passed": passed_tests,
            "failed": failed_tests,
            "skipped": len(skipped_tests),
            "golden_files_observed": golden_files_observed,
            "golden_files_passed": golden_files_passed,
            "golden_files_failed": golden_files_failed,
        },
        "tests": all_tests,
        "total_duration_seconds": round(total_duration_seconds, 3),
    }


def run_cmd(command: list[object], **kwargs) -> subprocess.CompletedProcess:
    argv = [str(arg) for arg in command]
    print("+ " + shlex.join(argv), flush=True)
    return subprocess.run(argv, cwd=kwargs.pop("cwd", ROOT), check=True, **kwargs)


def parse_args(
    argv: list[str] | None = None,
    *,
    system: str | None = None,
    machine: str | None = None,
) -> argparse.Namespace:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--profile",
        choices=("release", "debug"),
        default="release",
        help="Rust and CMake build profile",
    )
    parser.add_argument(
        "--tests",
        action="append",
        help=(
            "Comma-separated or repeatable MP4Box golden CTest names "
            "(default: test_cmd_enc_boxes_golden, test_cmd_enc_gainmap_boxes_golden)"
        ),
    )
    parser.add_argument(
        "--exclude",
        action="append",
        help="Comma-separated or repeatable MP4Box golden tests to skip explicitly",
    )
    parser.add_argument("--jobs", type=int, default=4, help="Parallel build jobs")
    parser.add_argument(
        "--mp4box",
        type=Path,
        help="Explicit path to an MP4Box executable",
    )
    parser.add_argument(
        "--gpac-dir",
        type=Path,
        help="Directory holding pinned GPAC 2.4.0 checkout (default: build/deps/gpac)",
    )
    parser.add_argument(
        "--libargparse-dir",
        type=Path,
        help="Directory holding pinned libargparse checkout (default: build/deps/libargparse)",
    )
    parser.add_argument(
        "--fetch-deps",
        action="store_true",
        help="Clone/build pinned GPAC 2.4.0 (5d70253) and libargparse into build/deps/ if missing",
    )
    parser.add_argument(
        "--fetch-mp4box",
        action="store_true",
        help="Alias for fetching/building pinned GPAC 2.4.0 into build/deps/gpac if missing",
    )
    parser.add_argument(
        "--allow-system-mp4box",
        action="store_true",
        help="Allow falling back to system MP4Box on PATH if pinned GPAC 2.4.0 is absent",
    )
    parser.add_argument(
        "--build-only",
        action="store_true",
        help="Configure, build, and verify Rust linkage without executing CTest golden tests",
    )
    parser.add_argument(
        "--run-only",
        action="store_true",
        help="Skip Cargo/CMake build and verify/run already-built binaries and CTest targets",
    )
    parser.add_argument(
        "--dry-run",
        action="store_true",
        help="Print the planned commands and configuration as JSON without executing",
    )
    parser.add_argument("--c-compiler", help="Explicit C compiler path or name")
    parser.add_argument("--cxx-compiler", help="Explicit C++ compiler path or name")
    parser.add_argument("--archive", type=Path, help="Reuse an existing Rust libavif.a archive")
    parser.add_argument(
        "--cargo-target-dir",
        type=Path,
        help="Explicit CARGO_TARGET_DIR for cargo build",
    )
    parser.add_argument(
        "--build-dir",
        type=Path,
        help="Build directory inside codecs/libavif-rs/build/",
    )
    parser.add_argument(
        "--summary",
        type=Path,
        help="Path to write JSON summary report (default: <build-dir>/mp4box-golden-summary.json)",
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
    if args.build_only and args.run_only:
        parser.error("--build-only and --run-only are mutually exclusive")
    if bool(args.c_compiler) != bool(args.cxx_compiler):
        parser.error("--c-compiler and --cxx-compiler must be provided together")

    try:
        args.host_name, args.target_triple = detect_host_target(
            system=system, machine=machine
        )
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
        args.selected_tests, args.skipped_tests = resolve_tests(args.tests, args.exclude)
    except ValueError as err:
        parser.error(str(err))

    if args.build_dir:
        build_dir = args.build_dir.resolve()
        if not build_dir.is_relative_to((ROOT / "build").resolve()):
            parser.error("--build-dir must stay inside codecs/libavif-rs/build/")
        args.build_dir = build_dir
    else:
        args.build_dir = default_build_dir(args.profile, args.host_name, args.features)

    args.gpac_dir = args.gpac_dir.resolve() if args.gpac_dir else default_gpac_dir()
    args.libargparse_dir = (
        args.libargparse_dir.resolve()
        if args.libargparse_dir
        else default_libargparse_dir()
    )
    args.summary_path = (
        args.summary.resolve()
        if args.summary
        else args.build_dir / "mp4box-golden-summary.json"
    )
    return args


def plan_execution(args: argparse.Namespace) -> dict[str, object]:
    cmake_build_dir = args.build_dir / "cmake-build"
    staged_source_dir = args.build_dir / "libavif-source"
    archive_path = (
        args.archive.resolve()
        if args.archive
        else default_archive_path(args.profile, args.cargo_target_dir)
    )
    mp4box_path, mp4box_source = find_existing_mp4box(
        explicit_mp4box=args.mp4box,
        gpac_dir=args.gpac_dir,
        allow_system_mp4box=args.allow_system_mp4box,
    )
    cargo_cmd = (
        None
        if (args.archive or args.run_only)
        else build_cargo_command(args.profile, args.features, args.cargo_target_dir)
    )
    cmake_configure_cmd = build_cmake_configure_command(
        source_dir=staged_source_dir,
        cmake_build_dir=cmake_build_dir,
        archive_path=archive_path,
        profile=args.profile,
        features=args.features,
        libargparse_dir=args.libargparse_dir,
        c_compiler=args.c_compiler,
        cxx_compiler=args.cxx_compiler,
    )
    cmake_build_cmd = build_cmake_build_command(
        cmake_build_dir,
        AUDITED_APP_TARGETS,
        args.jobs,
    )
    return {
        "host": args.host_name,
        "target_triple": args.target_triple,
        "profile": args.profile,
        "features": args.features,
        "gpac_tag": GPAC_TAG,
        "gpac_version": GPAC_VERSION,
        "gpac_revision": GPAC_REVISION,
        "gpac_dir": str(args.gpac_dir),
        "libargparse_revision": LIBARGPARSE_REVISION,
        "libargparse_dir": str(args.libargparse_dir),
        "mp4box_path": str(mp4box_path) if mp4box_path else None,
        "mp4box_source": mp4box_source,
        "selected_tests": args.selected_tests,
        "skipped_tests": args.skipped_tests,
        "audited_app_targets": list(AUDITED_APP_TARGETS),
        "archive_path": str(archive_path),
        "build_dir": str(args.build_dir),
        "staged_source_dir": str(staged_source_dir),
        "cmake_build_dir": str(cmake_build_dir),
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

    short_rev, upstream_ver = read_upstream_mp4box_pin()
    if short_rev != GPAC_SHORT_REVISION or upstream_ver != GPAC_VERSION:
        raise SystemExit(
            f"Upstream ext/mp4box.sh pin changed: ({short_rev}, {upstream_ver}) != "
            f"({GPAC_SHORT_REVISION}, {GPAC_VERSION})"
        )

    upstream_libargparse_rev = read_upstream_libargparse_pin()
    if upstream_libargparse_rev != LIBARGPARSE_REVISION:
        raise SystemExit(
            f"Upstream LocalLibargparse.cmake pin changed: "
            f"{upstream_libargparse_rev} != {LIBARGPARSE_REVISION}"
        )

    discovered = discover_upstream_golden_tests()
    if tuple(discovered["mp4box_tests"]) != UPSTREAM_MP4BOX_GOLDEN_TESTS:
        raise SystemExit(
            f"Upstream MP4Box golden test inventory changed: "
            f"{discovered['mp4box_tests']} != {list(UPSTREAM_MP4BOX_GOLDEN_TESTS)}"
        )

    upstream_goldens = discover_upstream_golden_files()
    expected_goldens = sorted(
        file_name for files in GOLDEN_TEST_FILES.values() for file_name in files
    )
    if upstream_goldens != expected_goldens:
        raise SystemExit(
            f"Upstream golden XML inventory changed: {upstream_goldens} != {expected_goldens}"
        )

    run_cmd(["cargo", "run", "--frozen", "-p", "ferrisma-xtask", "--", "provenance", "--codec", "avif"])

    cmake_build_dir = Path(str(plan["cmake_build_dir"]))
    staged_source_dir = Path(str(plan["staged_source_dir"]))
    archive_path = Path(str(plan["archive_path"]))

    mp4box_path, mp4box_source = find_existing_mp4box(
        explicit_mp4box=args.mp4box,
        gpac_dir=args.gpac_dir,
        allow_system_mp4box=args.allow_system_mp4box,
    )
    if mp4box_path is None:
        mp4box_path = prepare_pinned_mp4box(
            args.gpac_dir,
            fetch_mp4box=args.fetch_deps or args.fetch_mp4box,
            jobs=args.jobs,
        )
        mp4box_source = "pinned-build"

    mp4box_info = inspect_mp4box(mp4box_path, temp_home=args.build_dir / "mp4box-home")
    print(
        f"Using MP4Box ({mp4box_source}): {mp4box_info['path']} "
        f"[{mp4box_info['banner']}]",
        flush=True,
    )

    if not args.run_only:
        prepare_pinned_libargparse(args.libargparse_dir, fetch_deps=args.fetch_deps)
        stage_upstream_source(ROOT / "upstream/libavif", staged_source_dir, mp4box_path)
        if plan["cargo_command"] is not None:
            run_cmd(plan["cargo_command"], cwd=WORKSPACE_ROOT)
        run_cmd(plan["cmake_configure_command"])
        run_cmd(plan["cmake_build_command"])

    archive_info = verify_rust_archive(archive_path)
    compile_info = verify_compile_commands(cmake_build_dir)
    binary_audits = [
        verify_binary_linkage(cmake_build_dir / target, archive_path)
        for target in AUDITED_APP_TARGETS
    ]
    print(
        f"Verified Rust linkage for {', '.join(AUDITED_APP_TARGETS)} "
        f"(0 C libavif units, 0 native codec dylibs)",
        flush=True,
    )

    ctest_inventory = query_ctest_inventory(cmake_build_dir)
    missing_ctests = [name for name in args.selected_tests if name not in ctest_inventory]
    if missing_ctests:
        raise SystemExit(
            f"Selected MP4Box golden CTest target(s) not registered in CTest: "
            f"{', '.join(missing_ctests)}"
        )

    test_results: list[dict[str, object]] = []
    if not args.build_only:
        temp_root = args.build_dir / "test-tmp"
        logs_dir = args.build_dir / "logs"
        for test_name in args.selected_tests:
            result = execute_ctest_golden(
                test_name,
                cmake_build_dir,
                temp_root=temp_root,
                logs_dir=logs_dir,
            )
            test_results.append(result)
            print(
                f"  [{result['status'].upper():6s}] {result['name']} "
                f"({result['passed_goldens']}/{result['expected_golden_count']} goldens, "
                f"{result['duration_seconds']:.2f}s)",
                flush=True,
            )
            if result["status"] != "passed":
                log_file = Path(str(result["log_path"]))
                if log_file.is_file():
                    tail = "\n".join(log_file.read_text(encoding="utf-8").splitlines()[-60:])
                    print(f"--- tail of {log_file} ---\n{tail}\n---", flush=True)

    run_cmd(["cargo", "run", "--frozen", "-p", "ferrisma-xtask", "--", "provenance", "--codec", "avif"])

    summary = summarize_run(
        host_name=args.host_name,
        target_triple=args.target_triple,
        profile=args.profile,
        features=args.features,
        mp4box_info=mp4box_info,
        mp4box_source=mp4box_source,
        archive_info=archive_info,
        compile_info=compile_info,
        binary_audits=binary_audits,
        ctest_inventory=ctest_inventory,
        test_results=test_results,
        skipped_tests=args.skipped_tests,
        total_duration_seconds=time.monotonic() - started,
        build_only=args.build_only,
    )
    args.summary_path.parent.mkdir(parents=True, exist_ok=True)
    args.summary_path.write_text(json.dumps(summary, indent=2) + "\n", encoding="utf-8")

    counts = summary["counts"]
    print(
        f"libavif MP4Box golden ({args.profile}, {args.host_name}): "
        f"{counts['passed']}/{counts['executed']} CTest suites passed "
        f"({counts['golden_files_passed']}/{counts['golden_files_observed']} golden XMLs passed, "
        f"{counts['failed']} failed, {counts['skipped']} skipped); "
        f"summary: {args.summary_path}",
        flush=True,
    )
    return 1 if counts["failed"] > 0 else 0


if __name__ == "__main__":
    raise SystemExit(main())
