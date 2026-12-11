#!/usr/bin/env python3
"""Unit tests for the upstream libavif ComplianceWarden runner and linkage checks."""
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
import run_compliance_warden as subject


class UpstreamAlignmentTests(unittest.TestCase):
    def test_pinned_repo_revision_and_spec_exports_match_upstream_script(self):
        pin = subject.read_upstream_compliance_pin()
        self.assertEqual(pin["repo"], subject.COMPLIANCE_WARDEN_REPO)
        self.assertEqual(pin["revision"], subject.COMPLIANCE_WARDEN_REVISION)
        self.assertEqual(pin["spec_exports"], subject.UPSTREAM_SPEC_EXPORTS)
        self.assertEqual(len(pin["spec_exports"]), 5)

    def test_library_source_inventory_matches_upstream_cmakelists_and_overlay(self):
        upstream_sources = subject.read_upstream_compliance_sources()
        self.assertEqual(upstream_sources, subject.UPSTREAM_COMPLIANCE_WARDEN_LIBRARY_SOURCES)
        self.assertEqual(len(upstream_sources), 23)
        self.assertNotIn("src/app/cw.cpp", upstream_sources)

        cmake_overlay = (REPOSITORY / "tools/compliance-warden.cmake").read_text(encoding="utf-8")
        for rel in upstream_sources:
            self.assertIn(f"${{_cw_root}}/{rel}", cmake_overlay)

    def test_test_dependency_pins_match_upstream_cmake_modules(self):
        pins = subject.read_upstream_test_dep_pins()
        self.assertEqual(pins["googletest_tag"], "v1.17.0")
        self.assertEqual(
            pins["libargparse_revision"],
            subject.PINNED_TEST_DEPS["libargparse"][1],
        )


class CliAndPlanningTests(unittest.TestCase):
    def test_parse_defaults_macos_arm64(self):
        args = subject.parse_args([], system="Darwin", machine="arm64")
        self.assertEqual(args.host_name, "macos")
        self.assertEqual(args.target_triple, "aarch64-apple-darwin")
        self.assertEqual(args.profile, "release")
        self.assertEqual(
            args.selected_targets,
            list(subject.CORE_COMPLIANCE_TARGETS + subject.UPSTREAM_GTEST_TARGETS),
        )
        self.assertFalse(args.no_cli)
        self.assertIsNone(args.resolved_c_compiler)
        self.assertIsNone(args.resolved_cxx_compiler)

    def test_parse_defaults_linux_x86_64_and_no_upstream_gtest(self):
        args = subject.parse_args(["--no-upstream-gtest"], system="Linux", machine="x86_64")
        self.assertEqual(args.host_name, "linux")
        self.assertEqual(args.target_triple, "x86_64-unknown-linux-gnu")
        self.assertEqual(args.selected_targets, list(subject.CORE_COMPLIANCE_TARGETS))

    def test_target_selection_and_invalid_cli_combinations(self):
        selected = subject.resolve_targets(
            requested=["avif_compliance_warden_test,avifenc", "avifdec"]
        )
        self.assertEqual(selected, ["avif_compliance_warden_test", "avifenc", "avifdec"])

        with self.assertRaises(ValueError):
            subject.resolve_targets(requested=["avif_nonexistent_target"])

        with contextlib.redirect_stderr(io.StringIO()):
            with self.assertRaises(SystemExit):
                subject.parse_args(["--build-only", "--run-only"], system="Darwin", machine="arm64")
            with self.assertRaises(SystemExit):
                subject.parse_args(["--c-compiler", "clang"], system="Darwin", machine="arm64")
            with self.assertRaises(SystemExit):
                subject.parse_args(
                    ["--build-dir", "/tmp/outside-checkout"],
                    system="Darwin",
                    machine="arm64",
                )
            with self.assertRaises(SystemExit):
                subject.parse_args([], system="Windows", machine="AMD64")

    def test_cmake_configure_arguments(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory).resolve()
            archive = root / "target/release/libavif.a"
            cw_src = root / "build/compliance-warden-source"
            harness = root / "build/harness"
            gtest_dir = root / "build/deps/googletest"
            argparse_dir = root / "build/deps/libargparse"
            cmake_build = root / "build/cmake-build"

            cmd = subject.build_cmake_configure_command(
                source_dir=root / "upstream/libavif",
                cmake_build_dir=cmake_build,
                archive_path=archive,
                compliance_warden_source_dir=cw_src,
                harness_dir=harness,
                googletest_dir=gtest_dir,
                libargparse_dir=argparse_dir,
                profile="release",
                features=["mini", "extended-pixi"],
                root=root,
                c_compiler="clang",
                cxx_compiler="clang++",
            )
            self.assertIn("-DBUILD_SHARED_LIBS=OFF", cmd)
            self.assertIn("-DAVIF_BUILD_TESTS=ON", cmd)
            self.assertIn("-DAVIF_BUILD_APPS=ON", cmd)
            self.assertIn("-DAVIF_GTEST=LOCAL", cmd)
            self.assertIn("-DAVIF_ENABLE_COMPLIANCE_WARDEN=OFF", cmd)
            self.assertIn("-DLIBAVIF_RS_AOM_IN_RUST=ON", cmd)
            self.assertIn(f"-DLIBAVIF_RS_ARCHIVE={archive}", cmd)
            self.assertIn(f"-DLIBAVIF_RS_COMPLIANCE_WARDEN_SOURCE_DIR={cw_src}", cmd)
            self.assertIn(f"-DLIBAVIF_RS_COMPLIANCE_WARDEN_HARNESS_DIR={harness}", cmd)
            self.assertIn(
                f"-DCMAKE_PROJECT_libavif_INCLUDE={root / 'tools/compliance-warden.cmake'}",
                cmd,
            )
            self.assertIn(f"-DFETCHCONTENT_SOURCE_DIR_GOOGLETEST={gtest_dir}", cmd)
            self.assertIn(f"-DFETCHCONTENT_SOURCE_DIR_LIBARGPARSE={argparse_dir}", cmd)
            self.assertIn("-DFETCHCONTENT_FULLY_DISCONNECTED=ON", cmd)
            self.assertIn("-DAVIF_ENABLE_EXPERIMENTAL_MINI=ON", cmd)
            self.assertIn("-DAVIF_ENABLE_EXPERIMENTAL_EXTENDED_PIXI=ON", cmd)
            self.assertIn("-DAVIF_LIBYUV=OFF", cmd)
            self.assertIn("-DCMAKE_C_COMPILER=clang", cmd)
            self.assertIn("-DCMAKE_CXX_COMPILER=clang++", cmd)


class ComplianceWardenPrepTests(unittest.TestCase):
    def test_prep_generates_version_and_appends_all_five_spec_exports(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            for rel in subject.UPSTREAM_COMPLIANCE_WARDEN_LIBRARY_SOURCES:
                if rel == "src/cw_version.cpp":
                    continue
                target = root / rel
                target.parent.mkdir(parents=True, exist_ok=True)
                target.write_text("// stub\n", encoding="utf-8")

            version_line = 'const char* g_version = "v33-HEAD-rev5-ge269736";'
            record = subject.apply_upstream_compliance_warden_prep(root, version_line)
            self.assertEqual(record["revision"], subject.COMPLIANCE_WARDEN_REVISION)
            self.assertEqual(len(record["spec_exports"]), 5)
            self.assertEqual(
                (root / "src/cw_version.cpp").read_text(encoding="utf-8"),
                version_line + "\n",
            )
            for rel_path, export_line in subject.UPSTREAM_SPEC_EXPORTS:
                self.assertIn(export_line, (root / rel_path).read_text(encoding="utf-8"))

            # Idempotent re-application does not duplicate lines.
            record2 = subject.apply_upstream_compliance_warden_prep(root, version_line)
            self.assertEqual(record["patch_sha256"], record2["patch_sha256"])
            for rel_path, export_line in subject.UPSTREAM_SPEC_EXPORTS:
                self.assertEqual(
                    (root / rel_path).read_text(encoding="utf-8").count(export_line),
                    1,
                )

    def test_prep_rejects_missing_source_file(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            with self.assertRaisesRegex(SystemExit, "Expected ComplianceWarden file missing"):
                subject.apply_upstream_compliance_warden_prep(
                    root,
                    'const char* g_version = "test";',
                )


class LinkageVerificationTests(unittest.TestCase):
    def _mock_cw_compile_entries(self, build: Path) -> list[dict[str, str]]:
        return [
            {
                "directory": str(build),
                "command": (
                    f"c++ -c {rel} -o CMakeFiles/compliance_warden.dir/{Path(rel).name}.o"
                ),
                "file": str(build / "compliance-warden-source" / rel),
            }
            for rel in subject.UPSTREAM_COMPLIANCE_WARDEN_LIBRARY_SOURCES
        ]

    def test_verify_compile_commands_accepts_anchor_plus_compliance_cc_only(self):
        with tempfile.TemporaryDirectory() as directory:
            build = Path(directory)
            entries = [
                {
                    "directory": str(build),
                    "command": "cc -c rust_archive_anchor.c -o CMakeFiles/avif_obj.dir/rust_archive_anchor.c.o",
                    "file": str(build / "rust_archive_anchor.c"),
                },
                {
                    "directory": str(build),
                    "command": "c++ -c compliance.cc -o CMakeFiles/avif_obj.dir/src/compliance.cc.o",
                    "file": "/repo/upstream/libavif/src/compliance.cc",
                },
                {
                    "directory": str(build),
                    "command": "c++ -c avif_compliance_warden_test.cc -o CMakeFiles/avif_compliance_warden_test.dir/avif_compliance_warden_test.cc.o",
                    "file": str(build / "harness/avif_compliance_warden_test.cc"),
                },
                *self._mock_cw_compile_entries(build),
            ]
            (build / "compile_commands.json").write_text(json.dumps(entries), encoding="utf-8")
            info = subject.verify_compile_commands(build)
            self.assertEqual(info["c_libavif_units_compiled"], 0)
            self.assertEqual(info["compliance_warden_cpp_units"], 23)
            self.assertEqual(len(info["compliance_bridge_units"]), 1)

    def test_verify_compile_commands_rejects_other_upstream_c_sources(self):
        with tempfile.TemporaryDirectory() as directory:
            build = Path(directory)
            entries = [
                {
                    "directory": str(build),
                    "command": "cc -c rust_archive_anchor.c -o CMakeFiles/avif_obj.dir/rust_archive_anchor.c.o",
                    "file": str(build / "rust_archive_anchor.c"),
                },
                {
                    "directory": str(build),
                    "command": "c++ -c compliance.cc -o CMakeFiles/avif_obj.dir/src/compliance.cc.o",
                    "file": "/repo/upstream/libavif/src/compliance.cc",
                },
                {
                    "directory": str(build),
                    "command": "cc -c write.c -o CMakeFiles/avif_obj.dir/src/write.c.o",
                    "file": "/repo/upstream/libavif/src/write.c",
                },
                *self._mock_cw_compile_entries(build),
            ]
            (build / "compile_commands.json").write_text(json.dumps(entries), encoding="utf-8")
            with self.assertRaisesRegex(SystemExit, "Unexpected translation units compiled into avif_obj"):
                subject.verify_compile_commands(build)

    def test_verify_compile_commands_rejects_upstream_src_c_outside_avif_obj(self):
        with tempfile.TemporaryDirectory() as directory:
            build = Path(directory)
            entries = [
                {
                    "directory": str(build),
                    "command": "cc -c rust_archive_anchor.c -o CMakeFiles/avif_obj.dir/rust_archive_anchor.c.o",
                    "file": str(build / "rust_archive_anchor.c"),
                },
                {
                    "directory": str(build),
                    "command": "c++ -c compliance.cc -o CMakeFiles/avif_obj.dir/src/compliance.cc.o",
                    "file": "/repo/upstream/libavif/src/compliance.cc",
                },
                {
                    "directory": str(build),
                    "command": "cc -c read.c -o CMakeFiles/sneaky.dir/read.c.o",
                    "file": "/repo/upstream/libavif/src/read.c",
                },
                *self._mock_cw_compile_entries(build),
            ]
            (build / "compile_commands.json").write_text(json.dumps(entries), encoding="utf-8")
            with self.assertRaisesRegex(SystemExit, "Forbidden original C libavif"):
                subject.verify_compile_commands(build)

    def test_verify_compile_commands_rejects_missing_compliance_cc(self):
        with tempfile.TemporaryDirectory() as directory:
            build = Path(directory)
            entries = [
                {
                    "directory": str(build),
                    "command": "cc -c rust_archive_anchor.c -o CMakeFiles/avif_obj.dir/rust_archive_anchor.c.o",
                    "file": str(build / "rust_archive_anchor.c"),
                },
                *self._mock_cw_compile_entries(build),
            ]
            (build / "compile_commands.json").write_text(json.dumps(entries), encoding="utf-8")
            with self.assertRaisesRegex(SystemExit, "Unexpected translation units compiled into avif_obj"):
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
            self.assertEqual(
                info["rust_codegen_units"],
                {"avif": 1, "aom": 1, "dav1d": 1, "sharpyuv": 1},
            )

            missing_aom = "\n".join(
                [
                    "avif.avif.1234-cgu.00.rcgu.o",
                    "dav1d.dav1d.9abc-cgu.00.rcgu.o",
                    "sharpyuv.sharpyuv.def0-cgu.00.rcgu.o",
                ]
            )
            with patch.object(subprocess, "check_output", return_value=missing_aom):
                with self.assertRaisesRegex(SystemExit, "missing codegen units for crate 'aom'"):
                    subject.verify_rust_archive(archive)

    def test_verify_binary_linkage_accepts_rust_plus_compliance_bridge_and_rejects_fallbacks(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory).resolve()
            archive = root / "libavif.a"
            binary = root / "avif_compliance_warden_test"
            link_map = root / "avif_compliance_warden_test.map"
            archive.write_bytes(b"rust-archive")
            binary.write_bytes(b"binary")
            link_map.write_text("mock map\n", encoding="utf-8")

            good_owners = {
                "avifEncoderCreate": f"{archive}(avif.avif.1-cgu.00.rcgu.o)",
                "avifEncoderFinish": f"{archive}(avif.avif.1-cgu.01.rcgu.o)",
                "avifDecoderParse": f"{archive}(avif.avif.1-cgu.02.rcgu.o)",
                "avifIsCompliant": "/build/libavif_internal.a(compliance.cc.o)",
                "globalSpecAvif": "/build/libcompliance_warden.a(avif.cpp.o)",
                "aom_codec_enc_init_ver": f"{archive}(aom.aom.1-cgu.00.rcgu.o)",
                "dav1d_open": f"{archive}(dav1d.dav1d.1-cgu.00.rcgu.o)",
                "dav1d_kernels::cdef::available": (
                    f"{archive}(dav1d_kernels-abc.dav1d_kernels.def-cgu.0.rcgu.o)"
                ),
                "SharpYuvConvert": f"{archive}(sharpyuv.sharpyuv.1-cgu.00.rcgu.o)",
                "SharpYuvCoreHelper": (
                    f"{archive}(libsharpyuv_core-abc.libsharpyuv_core.def-cgu.0.rcgu.o)"
                ),
                "avifReadImage": "/build/libavif_apps.a(avifutil.c.o)",
            }
            good_objects = set(good_owners.values()) | {
                "/build/CMakeFiles/avif_obj.dir/rust_archive_anchor.c.o",
                "/build/CMakeFiles/avif_obj.dir/src/compliance.cc.o",
            }

            with patch.object(
                subject, "consumer_owners", return_value=(good_owners, good_objects)
            ), patch.object(
                subject, "dynamic_graph", return_value={str(binary): ["/usr/lib/libSystem.B.dylib"]}
            ):
                audit = subject.verify_binary_linkage(
                    binary,
                    archive,
                    link_map_path=link_map,
                    require_compliance_bridge=True,
                )
            self.assertTrue(audit["compliance_bridge_loaded"])
            self.assertEqual(audit["compliance_warden_symbols_loaded"], 1)
            self.assertEqual(
                audit["rust_symbols_loaded"],
                {"avif": 3, "aom": 1, "dav1d": 1, "sharpyuv": 1},
            )
            self.assertEqual(audit["forbidden_native_dependencies"], 0)

            # Reject missing avifIsCompliant when compliance bridge is required.
            no_bridge = {k: v for k, v in good_owners.items() if k != "avifIsCompliant"}
            with patch.object(
                subject,
                "consumer_owners",
                return_value=(no_bridge, set(no_bridge.values())),
            ), patch.object(subject, "dynamic_graph", return_value={str(binary): []}):
                with self.assertRaisesRegex(SystemExit, "did not load avifIsCompliant"):
                    subject.verify_binary_linkage(
                        binary,
                        archive,
                        link_map_path=link_map,
                        require_compliance_bridge=True,
                    )

            # Reject avifIsCompliant owned by anything other than compliance.cc.o.
            bad_bridge = dict(good_owners, avifIsCompliant="/build/fake.o")
            with patch.object(
                subject,
                "consumer_owners",
                return_value=(bad_bridge, set(bad_bridge.values())),
            ), patch.object(subject, "dynamic_graph", return_value={str(binary): []}):
                with self.assertRaisesRegex(SystemExit, "not owned by src/compliance.cc"):
                    subject.verify_binary_linkage(
                        binary,
                        archive,
                        link_map_path=link_map,
                        require_compliance_bridge=True,
                    )

            # Reject non-Rust avif* library symbol.
            bad_avif = dict(good_owners, avifImageCreate="/build/libavif_c.a(avif.c.o)")
            with patch.object(
                subject,
                "consumer_owners",
                return_value=(bad_avif, set(bad_avif.values())),
            ), patch.object(subject, "dynamic_graph", return_value={str(binary): []}):
                with self.assertRaisesRegex(SystemExit, "Non-Rust libavif symbol"):
                    subject.verify_binary_linkage(binary, archive, link_map_path=link_map)

            # Reject forbidden C object inside avif_obj.dir.
            with patch.object(
                subject,
                "consumer_owners",
                return_value=(good_owners, good_objects | {"/build/CMakeFiles/avif_obj.dir/src/write.c.o"}),
            ), patch.object(subject, "dynamic_graph", return_value={str(binary): []}):
                with self.assertRaisesRegex(SystemExit, "Forbidden C libavif object"):
                    subject.verify_binary_linkage(binary, archive, link_map_path=link_map)

            # Reject native codec archive.
            with patch.object(
                subject,
                "consumer_owners",
                return_value=(good_owners, good_objects | {"/opt/homebrew/lib/libaom.a(enc.o)"}),
            ), patch.object(subject, "dynamic_graph", return_value={str(binary): []}):
                with self.assertRaisesRegex(SystemExit, "Forbidden native C codec archive"):
                    subject.verify_binary_linkage(binary, archive, link_map_path=link_map)

            # Reject forbidden dynamic library.
            with patch.object(
                subject, "consumer_owners", return_value=(good_owners, good_objects)
            ), patch.object(
                subject, "dynamic_graph", return_value={str(binary): ["/usr/lib/libavif.so.16"]}
            ):
                with self.assertRaisesRegex(SystemExit, "Forbidden dynamic codec library"):
                    subject.verify_binary_linkage(binary, archive, link_map_path=link_map)


class SummaryReportingTests(unittest.TestCase):
    def test_parse_gtest_counts_and_summarize_run(self):
        output = "[  PASSED  ] 9 tests.\n[  FAILED  ] 1 test, listed below:\n"
        self.assertEqual(subject.parse_gtest_counts(output), {"passed": 9, "failed": 1})

        summary = subject.summarize_run(
            host_name="macos",
            target_triple="aarch64-apple-darwin",
            profile="release",
            features=[],
            archive_info={"path": "/tmp/libavif.a", "sha256": "abc"},
            compile_info={"c_libavif_units_compiled": 0, "compliance_warden_cpp_units": 23},
            binary_audits=[
                {"executable": "avif_compliance_warden_test", "compliance_bridge_loaded": True},
                {"executable": "avif_compliance_warden_check", "compliance_bridge_loaded": True},
            ],
            gtest_results=[
                {
                    "name": "avif_compliance_warden_test",
                    "status": "passed",
                    "gtest_passed": 9,
                    "gtest_failed": 0,
                    "duration_seconds": 1.2,
                },
            ],
            cli_results=[
                {"name": "cli_png_rgb_srgb", "status": "passed", "duration_seconds": 0.4},
                {"name": "cli_negative_corrupted_avif", "status": "failed", "duration_seconds": 0.1},
            ],
            total_duration_seconds=4.5678,
            patch_record={
                "version_line": 'const char* g_version = "v33-HEAD-rev5-ge269736";',
                "patch_sha256": "deadbeef",
            },
        )
        self.assertEqual(summary["counts"]["built_binaries"], 2)
        self.assertEqual(summary["counts"]["executed_suites"], 3)
        self.assertEqual(summary["counts"]["passed_suites"], 2)
        self.assertEqual(summary["counts"]["failed_suites"], 1)
        self.assertEqual(summary["counts"]["gtest_cases_passed"], 9)
        self.assertEqual(summary["counts"]["gtest_cases_failed"], 0)
        self.assertEqual(summary["counts"]["cli_cases"], 2)
        self.assertEqual(summary["counts"]["cli_passed"], 1)
        self.assertEqual(summary["counts"]["cli_failed"], 1)
        self.assertEqual(summary["total_duration_seconds"], 4.568)
        self.assertTrue(summary["linkage"]["verified"])
        self.assertEqual(summary["compliance_warden"]["library_cpp_units"], 23)

    def test_cargo_command_builds_staticlib_with_c_abi(self):
        cmd = subject.build_cargo_command("release", ["extended-pixi"], Path("/tmp/target"))
        self.assertEqual(cmd[:4], ["cargo", "rustc", "-p", "ferrisma-libavif"])
        self.assertIn("--lib", cmd)
        self.assertIn("--crate-type", cmd)
        self.assertIn("staticlib", cmd)
        self.assertIn("--release", cmd)
        self.assertEqual(cmd[cmd.index("--features") + 1], "c-abi,extended-pixi")


if __name__ == "__main__":
    unittest.main()
