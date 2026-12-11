#!/usr/bin/env python3
"""Unit tests for the upstream libavif FuzzTest runner and linkage checks."""
from __future__ import annotations

import contextlib
import io
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

REPOSITORY = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(REPOSITORY / "tools"))
import run_fuzztest as subject


class UpstreamAlignmentTests(unittest.TestCase):
    def test_pinned_tag_matches_upstream_local_fuzztest_cmake(self):
        self.assertEqual(subject.read_upstream_fuzztest_tag(), subject.FUZZTEST_TAG)

    def test_target_inventory_matches_upstream_tests_cmake(self):
        discovered = subject.discover_upstream_targets()
        self.assertEqual(tuple(discovered), subject.UPSTREAM_FUZZTEST_TARGETS)
        self.assertEqual(len(discovered), 9)


class CliAndPlanningTests(unittest.TestCase):
    def test_parse_defaults_macos_arm64(self):
        args = subject.parse_args([], system="Darwin", machine="arm64")
        self.assertEqual(args.host_name, "macos")
        self.assertEqual(args.target_triple, "aarch64-apple-darwin")
        self.assertEqual(args.mode, "unit")
        self.assertEqual(args.profile, "release")
        self.assertEqual(args.selected_targets, list(subject.UPSTREAM_FUZZTEST_TARGETS))
        self.assertEqual(args.skipped_targets, [])
        self.assertIsNone(args.resolved_c_compiler)
        self.assertIsNone(args.resolved_cxx_compiler)
        self.assertEqual(args.stack_limit_kb, 512)

    def test_parse_defaults_linux_x86_64_selects_clang(self):
        args = subject.parse_args([], system="Linux", machine="x86_64")
        self.assertEqual(args.host_name, "linux")
        self.assertEqual(args.target_triple, "x86_64-unknown-linux-gnu")
        self.assertEqual(args.resolved_c_compiler, "clang")
        self.assertEqual(args.resolved_cxx_compiler, "clang++")

    def test_llvm_prefix_sets_compilers(self):
        prefix = Path("/opt/homebrew/opt/llvm@16")
        args = subject.parse_args(
            ["--llvm-prefix", str(prefix)],
            system="Darwin",
            machine="arm64",
        )
        self.assertEqual(args.resolved_c_compiler, str(prefix / "bin/clang"))
        self.assertEqual(args.resolved_cxx_compiler, str(prefix / "bin/clang++"))

    def test_target_selection_and_exclusions(self):
        selected, skipped = subject.resolve_targets(
            requested=["avif_fuzztest_dec,avif_fuzztest_yuvrgb", "avif_fuzztest_properties"],
            excluded=["avif_fuzztest_properties"],
        )
        self.assertEqual(selected, ["avif_fuzztest_dec", "avif_fuzztest_yuvrgb"])
        self.assertEqual(
            skipped,
            [
                {
                    "name": "avif_fuzztest_properties",
                    "status": "skipped",
                    "reason": "excluded by --exclude",
                }
            ],
        )

    def test_rejects_unknown_target_and_invalid_cli_combinations(self):
        with self.assertRaises(ValueError):
            subject.resolve_targets(requested=["avif_fuzztest_nonexistent"])
        with self.assertRaises(ValueError):
            subject.resolve_targets(
                requested=["avif_fuzztest_dec"],
                excluded=["avif_fuzztest_dec"],
            )
        with contextlib.redirect_stderr(io.StringIO()):
            with self.assertRaises(SystemExit):
                subject.parse_args(["--build-only", "--run-only"], system="Darwin", machine="arm64")
            with self.assertRaises(SystemExit):
                subject.parse_args(["--c-compiler", "clang"], system="Darwin", machine="arm64")
            with self.assertRaises(SystemExit):
                subject.parse_args(["--build-dir", "/tmp/outside-checkout"], system="Darwin", machine="arm64")
            with self.assertRaises(SystemExit):
                subject.parse_args([], system="Windows", machine="AMD64")

    def test_cmake_configure_arguments_unit_vs_fuzz_and_offline_subdeps(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory).resolve()
            archive = root / "target/release/libavif.a"
            fuzztest_src = root / "build/fuzztest-source"
            cmake_build = root / "build/cmake-build"
            subdeps = {name: root / "deps" / f"{name}-src" for name in subject.FUZZTEST_SUBDEPS}

            unit_cmd = subject.build_cmake_configure_command(
                source_dir=root / "upstream/libavif",
                cmake_build_dir=cmake_build,
                archive_path=archive,
                fuzztest_source_dir=fuzztest_src,
                mode="unit",
                profile="release",
                features=["mini", "extended-pixi"],
                root=root,
                c_compiler="clang-16",
                cxx_compiler="clang++-16",
                subdep_dirs=subdeps,
                fetch_deps=False,
            )
            self.assertIn("-DAVIF_FUZZTEST=LOCAL", unit_cmd)
            self.assertIn("-DAVIF_GTEST=OFF", unit_cmd)
            self.assertIn("-DAVIF_BUILD_TESTS=ON", unit_cmd)
            self.assertIn("-DAVIF_BUILD_APPS=OFF", unit_cmd)
            self.assertIn("-DBUILD_SHARED_LIBS=OFF", unit_cmd)
            self.assertIn("-DFUZZTEST_FUZZING_MODE=OFF", unit_cmd)
            self.assertIn("-DFUZZTEST_BUILD_TESTING=OFF", unit_cmd)
            self.assertIn("-DANTLR_BUILD_CPP_TESTS=OFF", unit_cmd)
            self.assertIn("-DLIBAVIF_RS_AOM_IN_RUST=ON", unit_cmd)
            self.assertIn(f"-DLIBAVIF_RS_ARCHIVE={archive}", unit_cmd)
            self.assertIn(f"-DCMAKE_PROJECT_libavif_INCLUDE={root / 'tools/local-dependencies.cmake'}", unit_cmd)
            self.assertIn(f"-DFETCHCONTENT_SOURCE_DIR_FUZZTEST={fuzztest_src}", unit_cmd)
            self.assertIn("-DFETCHCONTENT_FULLY_DISCONNECTED=ON", unit_cmd)
            self.assertIn("-DAVIF_ENABLE_EXPERIMENTAL_MINI=ON", unit_cmd)
            self.assertIn("-DAVIF_ENABLE_EXPERIMENTAL_EXTENDED_PIXI=ON", unit_cmd)
            self.assertIn("-DAVIF_LIBYUV=OFF", unit_cmd)
            self.assertIn("-DCMAKE_C_COMPILER=clang-16", unit_cmd)
            self.assertIn("-DCMAKE_CXX_COMPILER=clang++-16", unit_cmd)
            for name in subject.FUZZTEST_SUBDEPS:
                self.assertIn(f"-DFETCHCONTENT_SOURCE_DIR_{name.upper()}={subdeps[name]}", unit_cmd)

            fuzz_cmd = subject.build_cmake_configure_command(
                source_dir=root / "upstream/libavif",
                cmake_build_dir=cmake_build,
                archive_path=archive,
                fuzztest_source_dir=fuzztest_src,
                mode="fuzz",
                profile="debug",
                features=["libyuv"],
                root=root,
                subdep_dirs={},
                fetch_deps=True,
            )
            self.assertIn("-DFUZZTEST_FUZZING_MODE=ON", fuzz_cmd)
            self.assertIn("-DCMAKE_BUILD_TYPE=Debug", fuzz_cmd)
            self.assertIn("-DAVIF_LIBYUV=SYSTEM", fuzz_cmd)
            self.assertNotIn("-DFETCHCONTENT_FULLY_DISCONNECTED=ON", fuzz_cmd)

    def test_fuzz_list_parsing_and_run_commands(self):
        output = (
            "WARNING: TEST_DATA_DIRS env variable not set\n"
            "[*] Fuzz test: ParseAvifTest.Parse\n"
            "[*] Fuzz test: DecodeAvifTest.Decode\n"
        )
        entries = subject.parse_fuzz_test_list(output)
        self.assertEqual(entries, ["ParseAvifTest.Parse", "DecodeAvifTest.Decode"])

        binary = Path("/build/tests/avif_fuzztest_dec")
        unit_cmds = subject.build_target_run_commands(
            binary,
            mode="unit",
            fuzz_tests=entries,
            stack_limit_kb=512,
        )
        self.assertEqual(
            unit_cmds,
            [("avif_fuzztest_dec", ["/build/tests/avif_fuzztest_dec", "--stack_limit_kb=512"])],
        )

        fuzz_cmds = subject.build_target_run_commands(
            binary,
            mode="fuzz",
            fuzz_tests=entries,
            stack_limit_kb=512,
            fuzz_for="5s",
        )
        self.assertEqual(
            fuzz_cmds,
            [
                (
                    "avif_fuzztest_dec@ParseAvifTest.Parse",
                    [
                        "/build/tests/avif_fuzztest_dec",
                        "--fuzz=ParseAvifTest.Parse",
                        "--fuzz_for=5s",
                        "--stack_limit_kb=512",
                    ],
                ),
                (
                    "avif_fuzztest_dec@DecodeAvifTest.Decode",
                    [
                        "/build/tests/avif_fuzztest_dec",
                        "--fuzz=DecodeAvifTest.Decode",
                        "--fuzz_for=5s",
                        "--stack_limit_kb=512",
                    ],
                ),
            ],
        )


class UpstreamPatchTests(unittest.TestCase):
    def test_applies_all_four_upstream_patches(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            (root / "cmake").mkdir()
            (root / "fuzztest/internal").mkdir(parents=True)
            (root / "cmake/FuzzTestFlagSetup.cmake").write_text(
                "set(FLAGS -g -fsanitize=address -DADDRESS_SANITIZER)\n"
            )
            (root / "fuzztest/internal/compatibility_mode.cc").write_text(
                "if (IsEnginePlaceholderInput(data)) return;\n"
            )
            (root / "cmake/BuildDependencies.cmake").write_text(
                "set(GTEST_HAS_ABSL ON)\n"
            )

            record = subject.apply_upstream_fuzztest_patches(root)
            self.assertEqual(record["revision"], subject.FUZZTEST_REVISION)
            self.assertEqual(len(record["patches"]), 4)
            self.assertNotIn("-fsanitize=address", (root / "cmake/FuzzTestFlagSetup.cmake").read_text())
            self.assertNotIn("-DADDRESS_SANITIZER", (root / "cmake/FuzzTestFlagSetup.cmake").read_text())
            self.assertIn(
                "if (data.size() == 0)",
                (root / "fuzztest/internal/compatibility_mode.cc").read_text(),
            )
            self.assertIn(
                "set(GTEST_HAS_ABSL OFF)",
                (root / "cmake/BuildDependencies.cmake").read_text(),
            )

    def test_rejects_missing_patch_target_pattern(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            (root / "cmake").mkdir()
            (root / "cmake/FuzzTestFlagSetup.cmake").write_text("already different\n")
            with self.assertRaisesRegex(SystemExit, "Expected upstream FuzzTest patch pattern"):
                subject.apply_upstream_fuzztest_patches(root)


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
                            "command": "c++ -c avif_fuzztest_dec.cc -o tests/CMakeFiles/avif_fuzztest_dec.dir/gtest/avif_fuzztest_dec.cc.o",
                            "file": "/repo/upstream/libavif/tests/gtest/avif_fuzztest_dec.cc",
                        },
                    ]
                )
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
                            "command": "cc -c read.c -o CMakeFiles/avif_obj.dir/src/read.c.o",
                            "file": "/repo/upstream/libavif/src/read.c",
                        }
                    ]
                )
            )
            with self.assertRaisesRegex(SystemExit, "Unexpected C libavif implementation units"):
                subject.verify_compile_commands(build)

    def test_verify_rust_archive_checks_all_workspace_crates(self):
        with tempfile.TemporaryDirectory() as directory:
            archive = Path(directory) / "libavif.a"
            archive.write_bytes(b"!<arch>\n")
            good_members = "\n".join(
                [
                    "avif-abcd1234.avif.1234-cgu.00.rcgu.o",
                    "aom-5678ef90.aom.5678-cgu.00.rcgu.o",
                    "dav1d.dav1d.9abc-cgu.00.rcgu.o",
                    "sharpyuv.sharpyuv.def0-cgu.00.rcgu.o",
                ]
            )
            with patch.object(subprocess, "check_output", return_value=good_members):
                info = subject.verify_rust_archive(archive)
            self.assertEqual(info["rust_codegen_units"], {"avif": 1, "aom": 1, "dav1d": 1, "sharpyuv": 1})

            missing_dav1d = "\n".join(
                [
                    "avif.avif.1234-cgu.00.rcgu.o",
                    "aom.aom.5678-cgu.00.rcgu.o",
                    "sharpyuv.sharpyuv.def0-cgu.00.rcgu.o",
                ]
            )
            with patch.object(subprocess, "check_output", return_value=missing_dav1d):
                with self.assertRaisesRegex(SystemExit, "missing codegen units for crate 'dav1d'"):
                    subject.verify_rust_archive(archive)

            c_object_member = good_members + "\nread.c.o\navif_read.c.o"
            with patch.object(subprocess, "check_output", return_value=c_object_member):
                with self.assertRaisesRegex(SystemExit, "Unexpected C object members"):
                    subject.verify_rust_archive(archive)

    def test_verify_binary_linkage_accepts_rust_owners_and_rejects_fallbacks(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory).resolve()
            archive = root / "libavif.a"
            binary = root / "avif_fuzztest_dec"
            link_map = root / "avif_fuzztest_dec.map"
            archive.write_bytes(b"rust-archive")
            binary.write_bytes(b"binary")
            link_map.write_text("mock map\n")

            good_owners = {
                "avifDecoderCreate": f"{archive}(avif.avif.1-cgu.00.rcgu.o)",
                "avifDecoderParse": f"{archive}(avif.avif.1-cgu.01.rcgu.o)",
                "aom_codec_dec_init_ver": f"{archive}(aom.aom.1-cgu.00.rcgu.o)",
                "dav1d_open": f"{archive}(dav1d.dav1d.1-cgu.00.rcgu.o)",
                "dav1d_kernels::cdef::kernels::available": (
                    f"{archive}(dav1d_kernels-bc23a34f0cc079ba.dav1d_kernels.db77926d6e7660f8-cgu.2.rcgu.o)"
                ),
                "SharpYuvConvert": f"{archive}(sharpyuv.sharpyuv.1-cgu.00.rcgu.o)",
                "SharpYuvCoreHelper": (
                    f"{archive}(libsharpyuv_core-9a6ab5d86cbd7b12.libsharpyuv_core.97b52e1ac550c993-cgu.0.rcgu.o)"
                ),
                "avifReadImage": "/build/libavif_apps.a(avifutil.c.o)",
            }
            good_objects = set(good_owners.values())

            with patch.object(
                subject, "consumer_owners", return_value=(good_owners, good_objects)
            ), patch.object(
                subject, "dynamic_graph", return_value={str(binary): ["/usr/lib/libSystem.B.dylib"]}
            ):
                audit = subject.verify_binary_linkage(binary, archive, link_map_path=link_map)
            self.assertEqual(
                audit["rust_symbols_loaded"],
                {"avif": 2, "aom": 1, "dav1d": 1, "sharpyuv": 1},
            )
            self.assertEqual(audit["forbidden_native_dependencies"], 0)

            # Reject a non-Rust avif* library symbol.
            bad_avif_owners = dict(good_owners, avifImageCreate="/build/libavif_c.a(avif.c.o)")
            with patch.object(
                subject,
                "consumer_owners",
                return_value=(bad_avif_owners, set(bad_avif_owners.values())),
            ), patch.object(subject, "dynamic_graph", return_value={str(binary): []}):
                with self.assertRaisesRegex(SystemExit, "Non-Rust libavif symbol"):
                    subject.verify_binary_linkage(binary, archive, link_map_path=link_map)

            # Reject a native libdav1d.a archive in link objects.
            with patch.object(
                subject,
                "consumer_owners",
                return_value=(good_owners, good_objects | {"/opt/homebrew/lib/libdav1d.a(lib.o)"}),
            ), patch.object(subject, "dynamic_graph", return_value={str(binary): []}):
                with self.assertRaisesRegex(SystemExit, "Forbidden native C codec archive"):
                    subject.verify_binary_linkage(binary, archive, link_map_path=link_map)

            # Reject a forbidden dynamic library.
            with patch.object(
                subject, "consumer_owners", return_value=(good_owners, good_objects)
            ), patch.object(
                subject, "dynamic_graph", return_value={str(binary): ["/usr/lib/libavif.so.16"]}
            ):
                with self.assertRaisesRegex(SystemExit, "Forbidden dynamic codec library"):
                    subject.verify_binary_linkage(binary, archive, link_map_path=link_map)

            # Reject zero Rust libavif symbols.
            no_avif = {k: v for k, v in good_owners.items() if not k.startswith("avif")}
            with patch.object(
                subject, "consumer_owners", return_value=(no_avif, set(no_avif.values()))
            ), patch.object(subject, "dynamic_graph", return_value={str(binary): []}):
                with self.assertRaisesRegex(SystemExit, "loaded zero Rust libavif symbols"):
                    subject.verify_binary_linkage(binary, archive, link_map_path=link_map)


class SummaryReportingTests(unittest.TestCase):
    def test_summarize_run_counts_and_fields(self):
        summary = subject.summarize_run(
            host_name="macos",
            target_triple="aarch64-apple-darwin",
            mode="unit",
            profile="release",
            features=[],
            seed=subject.DEFAULT_SEED,
            stack_limit_kb=512,
            fuzz_for=None,
            archive_info={"path": "/tmp/libavif.a", "sha256": "abc"},
            compile_info={"c_libavif_units_compiled": 0},
            binary_audits=[
                {"executable": "avif_fuzztest_dec"},
                {"executable": "avif_fuzztest_yuvrgb"},
            ],
            target_results=[
                {
                    "name": "avif_fuzztest_dec",
                    "status": "passed",
                    "fuzz_tests": ["ParseAvifTest.Parse", "DecodeAvifTest.Decode"],
                    "duration_seconds": 1.2,
                },
                {
                    "name": "avif_fuzztest_yuvrgb",
                    "status": "failed",
                    "fuzz_tests": ["YuvRgbFuzzTest.Convert"],
                    "duration_seconds": 0.8,
                },
            ],
            skipped_targets=[
                {"name": "avif_fuzztest_properties", "status": "skipped", "reason": "excluded"}
            ],
            total_duration_seconds=3.4567,
            patch_record={"patch_sha256": "deadbeef"},
        )
        self.assertEqual(summary["counts"]["upstream_total"], 9)
        self.assertEqual(summary["counts"]["configured"], 3)
        self.assertEqual(summary["counts"]["built"], 2)
        self.assertEqual(summary["counts"]["executed"], 2)
        self.assertEqual(summary["counts"]["passed"], 1)
        self.assertEqual(summary["counts"]["failed"], 1)
        self.assertEqual(summary["counts"]["skipped"], 1)
        self.assertEqual(summary["counts"]["discovered_fuzz_tests"], 3)
        self.assertEqual(summary["total_duration_seconds"], 3.457)
        self.assertTrue(summary["linkage"]["verified"])
        self.assertIsNone(summary["fuzztest"]["fuzz_for"])

    def test_cargo_command_builds_staticlib_with_c_abi(self):
        cmd = subject.build_cargo_command("release", ["mini"], Path("/tmp/target"))
        self.assertEqual(cmd[:4], ["cargo", "rustc", "-p", "ferrisma-libavif"])
        self.assertIn("--lib", cmd)
        self.assertIn("--crate-type", cmd)
        self.assertIn("staticlib", cmd)
        self.assertIn("--release", cmd)
        self.assertEqual(cmd[cmd.index("--features") + 1], "c-abi,mini")


if __name__ == "__main__":
    unittest.main()
