#!/usr/bin/env python3
"""Unit tests for the upstream libavif MP4Box golden test runner and linkage checks."""
from __future__ import annotations

import contextlib
import io
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

REPOSITORY = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(REPOSITORY / "tools"))
import run_mp4box_golden as subject


class UpstreamAlignmentTests(unittest.TestCase):
    def test_pinned_gpac_matches_upstream_mp4box_sh(self):
        short_rev, version = subject.read_upstream_mp4box_pin()
        self.assertEqual(short_rev, subject.GPAC_SHORT_REVISION)
        self.assertEqual(version, subject.GPAC_VERSION)
        self.assertTrue(subject.GPAC_REVISION.startswith(short_rev))

    def test_pinned_libargparse_matches_upstream_cmake(self):
        self.assertEqual(
            subject.read_upstream_libargparse_pin(),
            subject.LIBARGPARSE_REVISION,
        )

    def test_golden_test_inventory_matches_upstream_tests_cmake(self):
        discovered = subject.discover_upstream_golden_tests()
        self.assertEqual(
            tuple(discovered["mp4box_tests"]),
            subject.UPSTREAM_MP4BOX_GOLDEN_TESTS,
        )
        self.assertEqual(
            tuple(discovered["companion_tests"]),
            subject.UPSTREAM_GOLDEN_COMPANION_TESTS,
        )
        self.assertEqual(len(discovered["mp4box_tests"]), 2)

    def test_golden_xml_inventory_matches_upstream_goldens_dir(self):
        discovered = subject.discover_upstream_golden_files()
        expected = sorted(
            name for files in subject.GOLDEN_TEST_FILES.values() for name in files
        )
        self.assertEqual(discovered, expected)
        self.assertEqual(len(discovered), 13)


class CliAndPlanningTests(unittest.TestCase):
    def test_parse_defaults_macos_arm64(self):
        args = subject.parse_args([], system="Darwin", machine="arm64")
        self.assertEqual(args.host_name, "macos")
        self.assertEqual(args.target_triple, "aarch64-apple-darwin")
        self.assertEqual(args.profile, "release")
        self.assertEqual(args.selected_tests, list(subject.UPSTREAM_MP4BOX_GOLDEN_TESTS))
        self.assertEqual(args.skipped_tests, [])
        self.assertEqual(args.features, [])

    def test_parse_defaults_linux_x86_64(self):
        args = subject.parse_args(["--profile", "debug"], system="Linux", machine="x86_64")
        self.assertEqual(args.host_name, "linux")
        self.assertEqual(args.target_triple, "x86_64-unknown-linux-gnu")
        self.assertEqual(args.profile, "debug")

    def test_test_selection_and_exclusions(self):
        selected, skipped = subject.resolve_tests(
            requested=["test_cmd_enc_boxes_golden,test_cmd_enc_gainmap_boxes_golden"],
            excluded=["test_cmd_enc_gainmap_boxes_golden"],
        )
        self.assertEqual(selected, ["test_cmd_enc_boxes_golden"])
        self.assertEqual(
            skipped,
            [
                {
                    "name": "test_cmd_enc_gainmap_boxes_golden",
                    "status": "skipped",
                    "reason": "excluded by --exclude",
                }
            ],
        )

    def test_rejects_unknown_tests_and_invalid_cli_combinations(self):
        with self.assertRaises(ValueError):
            subject.resolve_tests(requested=["test_cmd_enc_nonexistent"])
        with self.assertRaises(ValueError):
            subject.resolve_tests(
                requested=["test_cmd_enc_boxes_golden"],
                excluded=["test_cmd_enc_boxes_golden"],
            )
        with contextlib.redirect_stderr(io.StringIO()):
            with self.assertRaises(SystemExit):
                subject.parse_args(["--build-only", "--run-only"], system="Darwin", machine="arm64")
            with self.assertRaises(SystemExit):
                subject.parse_args(["--c-compiler", "clang"], system="Darwin", machine="arm64")
            with self.assertRaises(SystemExit):
                subject.parse_args(["--jobs", "0"], system="Darwin", machine="arm64")
            with self.assertRaises(SystemExit):
                subject.parse_args(
                    ["--build-dir", "/tmp/outside-checkout"],
                    system="Darwin",
                    machine="arm64",
                )
            with self.assertRaises(SystemExit):
                subject.parse_args([], system="Windows", machine="AMD64")

    def test_cmake_configure_arguments_enable_golden_tests_and_rust_overlay(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory).resolve()
            archive = root / "target/release/libavif.a"
            staged_src = root / "build/libavif-source"
            cmake_build = root / "build/cmake-build"
            libargparse = root / "build/deps/libargparse"

            release_cmd = subject.build_cmake_configure_command(
                source_dir=staged_src,
                cmake_build_dir=cmake_build,
                archive_path=archive,
                profile="release",
                features=["mini", "extended-pixi"],
                root=root,
                libargparse_dir=libargparse,
                c_compiler="clang",
                cxx_compiler="clang++",
            )
            self.assertIn("-DCMAKE_BUILD_TYPE=Release", release_cmd)
            self.assertIn("-DBUILD_SHARED_LIBS=OFF", release_cmd)
            self.assertIn("-DAVIF_BUILD_APPS=ON", release_cmd)
            self.assertIn("-DAVIF_BUILD_TESTS=ON", release_cmd)
            self.assertIn("-DAVIF_GTEST=OFF", release_cmd)
            self.assertIn("-DAVIF_ENABLE_GOLDEN_TESTS=ON", release_cmd)
            self.assertIn("-DAVIF_LIBXML2=SYSTEM", release_cmd)
            self.assertIn("-DAVIF_ZLIBPNG=SYSTEM", release_cmd)
            self.assertIn("-DAVIF_JPEG=SYSTEM", release_cmd)
            self.assertIn("-DAVIF_LIBYUV=OFF", release_cmd)
            self.assertIn("-DAVIF_ENABLE_EXPERIMENTAL_MINI=ON", release_cmd)
            self.assertIn("-DAVIF_ENABLE_EXPERIMENTAL_EXTENDED_PIXI=ON", release_cmd)
            self.assertIn("-DLIBAVIF_RS_AOM_IN_RUST=ON", release_cmd)
            self.assertIn(f"-DLIBAVIF_RS_ARCHIVE={archive}", release_cmd)
            self.assertIn(
                f"-DCMAKE_PROJECT_libavif_INCLUDE={root / 'tools/local-dependencies.cmake'}",
                release_cmd,
            )
            self.assertIn(f"-DFETCHCONTENT_SOURCE_DIR_LIBARGPARSE={libargparse}", release_cmd)
            self.assertIn("-DFETCHCONTENT_FULLY_DISCONNECTED=ON", release_cmd)
            self.assertIn("-DCMAKE_C_COMPILER=clang", release_cmd)
            self.assertIn("-DCMAKE_CXX_COMPILER=clang++", release_cmd)

            debug_cmd = subject.build_cmake_configure_command(
                source_dir=staged_src,
                cmake_build_dir=cmake_build,
                archive_path=archive,
                profile="debug",
                features=["libyuv"],
                root=root,
            )
            self.assertIn("-DCMAKE_BUILD_TYPE=Debug", debug_cmd)
            self.assertIn("-DAVIF_LIBYUV=SYSTEM", debug_cmd)
            self.assertNotIn("-DFETCHCONTENT_FULLY_DISCONNECTED=ON", debug_cmd)

    def test_stage_upstream_source_preserves_upstream_and_exposes_mp4box(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory).resolve()
            upstream = root / "upstream"
            (upstream / "ext").mkdir(parents=True)
            (upstream / "CMakeLists.txt").write_text("project(libavif)\n", encoding="utf-8")
            (upstream / "ext/mp4box.sh").write_text("#!/bin/sh\n", encoding="utf-8")

            mp4box_dir = root / "gpac/bin/gcc"
            mp4box_dir.mkdir(parents=True)
            mp4box_bin = mp4box_dir / "MP4Box"
            mp4box_bin.write_text("#!/bin/sh\n", encoding="utf-8")
            mp4box_bin.chmod(0o755)
            libgpac = mp4box_dir / "libgpac.so.12"
            libgpac.write_bytes(b"elf")

            staged = subject.stage_upstream_source(
                upstream,
                root / "build/libavif-source",
                mp4box_bin,
            )
            self.assertTrue((staged / "CMakeLists.txt").is_symlink())
            self.assertTrue((staged / "ext/mp4box.sh").is_symlink())
            self.assertEqual((staged / "ext/gpac/bin/gcc/MP4Box").resolve(), mp4box_bin)
            self.assertEqual((staged / "ext/gpac/bin/gcc/libgpac.so.12").resolve(), libgpac)
            self.assertFalse((upstream / "ext/gpac").exists())


class Mp4BoxDiscoveryAndParsingTests(unittest.TestCase):
    def test_parse_mp4box_version_pinned_2_4_0(self):
        output = (
            "MP4Box - GPAC version 2.4-rev0-g5d70253-HEAD\n"
            "(c) 2000-2024 Telecom Paris distributed under LGPL v2.1+\n"
        )
        parsed = subject.parse_mp4box_version(output)
        self.assertEqual(parsed["version"], "2.4")
        self.assertEqual(parsed["git_rev"], "5d70253")
        self.assertTrue(parsed["matches_pinned_version"])
        self.assertTrue(parsed["matches_pinned_revision"])

    def test_parse_mp4box_version_older_system_gpac(self):
        output = "MP4Box - GPAC version 2.2.1-rev0-g1234567-release\n"
        parsed = subject.parse_mp4box_version(output)
        self.assertEqual(parsed["version"], "2.2.1")
        self.assertEqual(parsed["git_rev"], "1234567")
        self.assertFalse(parsed["matches_pinned_version"])
        self.assertFalse(parsed["matches_pinned_revision"])

    def test_find_existing_mp4box_priority(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory).resolve()
            explicit = root / "custom/MP4Box"
            explicit.parent.mkdir(parents=True)
            explicit.write_text("#!/bin/sh\n", encoding="utf-8")
            explicit.chmod(0o755)

            pinned = root / "build/deps/gpac/bin/gcc/MP4Box"
            pinned.parent.mkdir(parents=True)
            pinned.write_text("#!/bin/sh\n", encoding="utf-8")
            pinned.chmod(0o755)

            sys_bin = root / "usr/bin/MP4Box"
            sys_bin.parent.mkdir(parents=True)
            sys_bin.write_text("#!/bin/sh\n", encoding="utf-8")
            sys_bin.chmod(0o755)

            path, source = subject.find_existing_mp4box(
                explicit_mp4box=explicit,
                gpac_dir=root / "build/deps/gpac",
                allow_system_mp4box=True,
                root=root,
                which_fn=lambda _: str(sys_bin),
            )
            self.assertEqual((path, source), (explicit, "explicit"))

            path, source = subject.find_existing_mp4box(
                gpac_dir=root / "build/deps/gpac",
                allow_system_mp4box=True,
                root=root,
                which_fn=lambda _: str(sys_bin),
            )
            self.assertEqual((path, source), (pinned, "pinned-build"))

            os.unlink(pinned)
            path, source = subject.find_existing_mp4box(
                gpac_dir=root / "build/deps/gpac",
                allow_system_mp4box=False,
                root=root,
                which_fn=lambda _: str(sys_bin),
            )
            self.assertEqual((path, source), (None, "missing"))

            path, source = subject.find_existing_mp4box(
                gpac_dir=root / "build/deps/gpac",
                allow_system_mp4box=True,
                root=root,
                which_fn=lambda _: str(sys_bin),
            )
            self.assertEqual((path, source), (sys_bin, "system"))

    def test_parse_golden_test_output_passes_and_failures(self):
        output = (
            "1: ===\n"
            "1: Testing ./kodim03_yuv420_8bpc.y4m.avif\n"
            "1: Passed\n"
            "1: ---\n"
            "1: Testing ./paris_icc_exif_xmp.png.avif\n"
            "1: FAILED: Differences found for file paris_icc_exif_xmp.png.avif.xml, "
            "see details in /tmp/out/paris_icc_exif_xmp.png.avif.xml.diff\n"
            "1: ---\n"
            "1: Testing ./missing.avif\n"
            "1: FAILED: Missing golden file /repo/goldens/missing.avif.xml\n"
        )
        cases = subject.parse_golden_test_output(output)
        self.assertEqual(len(cases), 3)
        self.assertEqual(
            cases[0],
            {
                "avif": "kodim03_yuv420_8bpc.y4m.avif",
                "golden": "kodim03_yuv420_8bpc.y4m.avif.xml",
                "status": "passed",
            },
        )
        self.assertEqual(cases[1]["status"], "failed")
        self.assertEqual(cases[1]["reason"], "golden_diff")
        self.assertEqual(
            cases[1]["diff_path"],
            "/tmp/out/paris_icc_exif_xmp.png.avif.xml.diff",
        )
        self.assertEqual(cases[2]["status"], "failed")
        self.assertEqual(cases[2]["reason"], "missing_golden")


class LinkageVerificationTests(unittest.TestCase):
    def test_verify_compile_commands_accepts_only_rust_anchor(self):
        with tempfile.TemporaryDirectory() as directory:
            build = Path(directory)
            (build / "compile_commands.json").write_text(
                json.dumps(
                    [
                        {
                            "directory": str(build),
                            "command": "cc -c rust_archive_anchor.c -o CMakeFiles/avif_obj.dir/rust_archive_anchor.c.o",
                            "file": str(build / "rust_archive_anchor.c"),
                        },
                        {
                            "directory": str(build),
                            "command": "cc -c avifenc.c -o CMakeFiles/avifenc.dir/apps/avifenc.c.o",
                            "file": "/repo/build/libavif-source/apps/avifenc.c",
                        },
                    ]
                ),
                encoding="utf-8",
            )
            info = subject.verify_compile_commands(build)
            self.assertEqual(info["c_libavif_units_compiled"], 0)

    def test_verify_compile_commands_rejects_c_libavif_fallback(self):
        with tempfile.TemporaryDirectory() as directory:
            build = Path(directory)
            (build / "compile_commands.json").write_text(
                json.dumps(
                    [
                        {
                            "directory": str(build),
                            "command": "cc -c rust_archive_anchor.c -o CMakeFiles/avif_obj.dir/rust_archive_anchor.c.o",
                            "file": str(build / "rust_archive_anchor.c"),
                        },
                        {
                            "directory": str(build),
                            "command": "cc -c read.c -o CMakeFiles/extra.dir/read.c.o",
                            "file": "/repo/build/libavif-source/src/read.c",
                        },
                    ]
                ),
                encoding="utf-8",
            )
            with self.assertRaisesRegex(SystemExit, "Original C libavif/libyuv sources"):
                subject.verify_compile_commands(build)

    def test_verify_rust_archive_checks_all_six_workspace_crates(self):
        with tempfile.TemporaryDirectory() as directory:
            archive = Path(directory) / "libavif.a"
            archive.write_bytes(b"!<arch>\n")
            good_members = "\n".join(
                [
                    "avif.avif.1234-cgu.00.rcgu.o",
                    "aom.aom.5678-cgu.00.rcgu.o",
                    "dav1d.dav1d.9abc-cgu.00.rcgu.o",
                    "dav1d_kernels-cdf6577c9182a297.dav1d_kernels.55d124ba78c56f19-cgu.0.rcgu.o",
                    "sharpyuv.sharpyuv.def0-cgu.00.rcgu.o",
                    "libsharpyuv_core-9a6ab5d86cbd7b12.libsharpyuv_core.97b52e1ac550c993-cgu.0.rcgu.o",
                ]
            )
            with patch.object(subprocess, "check_output", return_value=good_members):
                info = subject.verify_rust_archive(archive)
            self.assertEqual(
                info["rust_codegen_units"],
                {
                    "avif": 1,
                    "aom": 1,
                    "dav1d": 1,
                    "dav1d_kernels": 1,
                    "sharpyuv": 1,
                    "libsharpyuv_core": 1,
                },
            )

            missing_kernels = "\n".join(
                line for line in good_members.splitlines() if "dav1d_kernels" not in line
            )
            with patch.object(subprocess, "check_output", return_value=missing_kernels):
                with self.assertRaisesRegex(
                    SystemExit, "missing codegen units for crate 'dav1d_kernels'"
                ):
                    subject.verify_rust_archive(archive)

            missing_sharpyuv_core = "\n".join(
                line for line in good_members.splitlines() if "libsharpyuv_core" not in line
            )
            with patch.object(subprocess, "check_output", return_value=missing_sharpyuv_core):
                with self.assertRaisesRegex(
                    SystemExit, "missing codegen units for crate 'libsharpyuv_core'"
                ):
                    subject.verify_rust_archive(archive)

            c_object_member = good_members + "\navif_read.c.o"
            with patch.object(subprocess, "check_output", return_value=c_object_member):
                with self.assertRaisesRegex(SystemExit, "Unexpected C object members"):
                    subject.verify_rust_archive(archive)

    def test_verify_binary_linkage_accepts_rust_owners_including_kernels_and_core(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory).resolve()
            archive = root / "libavif.a"
            binary = root / "avifenc"
            link_map = root / "avifenc.map"
            archive.write_bytes(b"rust-archive")
            binary.write_bytes(b"binary")
            link_map.write_text("mock map\n", encoding="utf-8")

            good_owners = {
                "avifEncoderCreate": f"{archive}(avif.avif.1-cgu.00.rcgu.o)",
                "avifEncoderFinish": f"{archive}(avif.avif.1-cgu.01.rcgu.o)",
                "aom_codec_enc_init_ver": f"{archive}(aom.aom.1-cgu.00.rcgu.o)",
                "dav1d_open": f"{archive}(dav1d.dav1d.1-cgu.00.rcgu.o)",
                "dav1d_kernels::cdef::kernels::available": (
                    f"{archive}(dav1d_kernels-cdf6577c9182a297.dav1d_kernels.55d124ba78c56f19-cgu.2.rcgu.o)"
                ),
                "SharpYuvConvert": f"{archive}(sharpyuv.sharpyuv.1-cgu.00.rcgu.o)",
                "SharpYuvCoreHelper": (
                    f"{archive}(libsharpyuv_core-9a6ab5d86cbd7b12.libsharpyuv_core.97b52e1ac550c993-cgu.0.rcgu.o)"
                ),
                "avifReadImage": "/build/libavif_apps.a(avifutil.c.o)",
                "avifAppSourceTiming": "/build/CMakeFiles/avifenc.dir/apps/avifenc.c.o",
            }
            good_objects = set(good_owners.values())

            with patch.object(
                subject, "consumer_owners", return_value=(good_owners, good_objects)
            ), patch.object(
                subject,
                "dynamic_graph",
                return_value={str(binary): ["/usr/lib/libSystem.B.dylib"]},
            ):
                audit = subject.verify_binary_linkage(binary, archive, link_map_path=link_map)
            self.assertEqual(
                audit["rust_symbols_loaded"],
                {
                    "avif": 2,
                    "aom": 1,
                    "dav1d": 1,
                    "dav1d_kernels": 1,
                    "sharpyuv": 1,
                    "libsharpyuv_core": 1,
                },
            )
            self.assertEqual(audit["forbidden_native_dependencies"], 0)

            # Reject a non-Rust avif* symbol.
            bad_avif = dict(good_owners, avifImageCreate="/build/libavif_c.a(avif.c.o)")
            with patch.object(
                subject, "consumer_owners", return_value=(bad_avif, set(bad_avif.values()))
            ), patch.object(subject, "dynamic_graph", return_value={str(binary): []}):
                with self.assertRaisesRegex(SystemExit, "Non-Rust libavif symbol"):
                    subject.verify_binary_linkage(binary, archive, link_map_path=link_map)

            # Reject a non-Rust SharpYuv* symbol.
            bad_sharpyuv = dict(good_owners, SharpYuvInit="/opt/homebrew/lib/libsharpyuv.a(init.o)")
            with patch.object(
                subject, "consumer_owners", return_value=(bad_sharpyuv, good_objects)
            ), patch.object(subject, "dynamic_graph", return_value={str(binary): []}):
                with self.assertRaisesRegex(SystemExit, "Non-Rust sharpyuv symbol"):
                    subject.verify_binary_linkage(binary, archive, link_map_path=link_map)

            # Reject a native libaom.a archive in link objects.
            with patch.object(
                subject,
                "consumer_owners",
                return_value=(good_owners, good_objects | {"/opt/homebrew/lib/libaom.a(enc.o)"}),
            ), patch.object(subject, "dynamic_graph", return_value={str(binary): []}):
                with self.assertRaisesRegex(SystemExit, "Forbidden native C codec archive"):
                    subject.verify_binary_linkage(binary, archive, link_map_path=link_map)

            # Reject a forbidden dynamic library.
            with patch.object(
                subject, "consumer_owners", return_value=(good_owners, good_objects)
            ), patch.object(
                subject,
                "dynamic_graph",
                return_value={str(binary): ["/usr/lib/libavif.so.16"]},
            ):
                with self.assertRaisesRegex(SystemExit, "Forbidden dynamic codec library"):
                    subject.verify_binary_linkage(binary, archive, link_map_path=link_map)

            # Reject missing dav1d_kernels members.
            no_kernels = {
                k: v for k, v in good_owners.items() if "dav1d_kernels" not in v
            }
            with patch.object(
                subject, "consumer_owners", return_value=(no_kernels, set(no_kernels.values()))
            ), patch.object(subject, "dynamic_graph", return_value={str(binary): []}):
                with self.assertRaisesRegex(SystemExit, "loaded zero Rust dav1d_kernels members"):
                    subject.verify_binary_linkage(binary, archive, link_map_path=link_map)


class SummaryReportingTests(unittest.TestCase):
    def test_summarize_run_counts_and_fields(self):
        summary = subject.summarize_run(
            host_name="macos",
            target_triple="aarch64-apple-darwin",
            profile="release",
            features=[],
            mp4box_info={
                "banner": "MP4Box - GPAC version 2.4-rev0-g5d70253-HEAD",
                "version": "2.4",
                "git_rev": "5d70253",
                "matches_pinned_version": True,
                "matches_pinned_revision": True,
                "path": "/repo/build/deps/gpac/bin/gcc/MP4Box",
                "sha256": "deadbeef",
            },
            mp4box_source="pinned-build",
            archive_info={"path": "/tmp/libavif.a", "sha256": "abc"},
            compile_info={"c_libavif_units_compiled": 0},
            binary_audits=[
                {"executable": "avifenc"},
                {"executable": "avifdec"},
            ],
            ctest_inventory=[
                "aviftest",
                "test_cmd_enc_boxes_golden",
                "test_cmd_gainmap",
                "test_cmd_enc_gainmap_boxes_golden",
            ],
            test_results=[
                {
                    "name": "test_cmd_enc_boxes_golden",
                    "status": "passed",
                    "expected_golden_count": 6,
                    "observed_golden_count": 6,
                    "passed_goldens": 6,
                    "failed_goldens": 0,
                    "duration_seconds": 0.75,
                },
                {
                    "name": "test_cmd_enc_gainmap_boxes_golden",
                    "status": "failed",
                    "expected_golden_count": 7,
                    "observed_golden_count": 7,
                    "passed_goldens": 6,
                    "failed_goldens": 1,
                    "duration_seconds": 0.45,
                },
            ],
            skipped_tests=[],
            total_duration_seconds=2.3456,
        )
        self.assertEqual(summary["schema_version"], 1)
        self.assertEqual(summary["mp4box"]["source"], "pinned-build")
        self.assertTrue(summary["linkage"]["verified"])
        self.assertEqual(
            summary["ctest"]["golden_tests_registered"],
            ["test_cmd_enc_boxes_golden", "test_cmd_enc_gainmap_boxes_golden"],
        )
        self.assertEqual(summary["ctest"]["companion_tests_registered"], ["test_cmd_gainmap"])
        self.assertEqual(summary["counts"]["upstream_golden_tests_total"], 2)
        self.assertEqual(summary["counts"]["upstream_golden_files_total"], 13)
        self.assertEqual(summary["counts"]["audited_binaries"], 2)
        self.assertEqual(summary["counts"]["executed"], 2)
        self.assertEqual(summary["counts"]["passed"], 1)
        self.assertEqual(summary["counts"]["failed"], 1)
        self.assertEqual(summary["counts"]["golden_files_observed"], 13)
        self.assertEqual(summary["counts"]["golden_files_passed"], 12)
        self.assertEqual(summary["counts"]["golden_files_failed"], 1)
        self.assertEqual(summary["total_duration_seconds"], 2.346)

    def test_cargo_command_builds_staticlib_with_c_abi(self):
        cmd = subject.build_cargo_command("debug", [], Path("/tmp/target"))
        self.assertEqual(cmd[:4], ["cargo", "rustc", "-p", "ferrisma-libavif"])
        self.assertIn("--lib", cmd)
        self.assertIn("--crate-type", cmd)
        self.assertIn("staticlib", cmd)
        self.assertNotIn("--release", cmd)
        self.assertEqual(cmd[cmd.index("--features") + 1], "c-abi")


if __name__ == "__main__":
    unittest.main()
