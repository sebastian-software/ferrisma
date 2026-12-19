#!/usr/bin/env python3
"""Unit tests for the AVIF TSan/LSan/MSan/UBSan runner and VMAF planner."""
from __future__ import annotations

import contextlib
import io
import json
from pathlib import Path
import struct
import sys
import tempfile
import unittest
from unittest.mock import patch

REPOSITORY = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(REPOSITORY / "tools"))
import run_sanitizers as subject


class CliAndPlatformMatrixTests(unittest.TestCase):
    def test_parse_defaults_macos_arm64(self):
        args = subject.parse_args([], system="Darwin", machine="arm64")
        self.assertEqual(args.host_name, "macos")
        self.assertEqual(args.target_triple, "aarch64-apple-darwin")
        self.assertEqual(args.sanitizers, list(subject.ALL_SANITIZERS))
        self.assertEqual(args.crates, list(subject.ALL_CRATES))
        self.assertEqual(args.profile, "release")
        self.assertEqual(args.mode, "smoke")
        self.assertEqual(args.resolved_c_compiler, "clang")
        self.assertFalse(args.vmaf)
        self.assertFalse(args.strict_platform)

    def test_parse_defaults_linux_x86_64(self):
        args = subject.parse_args(
            ["--sanitizer", "thread,leak", "--crate", "dav1d,sharpyuv", "--mode", "full"],
            system="Linux",
            machine="x86_64",
        )
        self.assertEqual(args.host_name, "linux")
        self.assertEqual(args.target_triple, "x86_64-unknown-linux-gnu")
        self.assertEqual(args.sanitizers, ["thread", "leak"])
        self.assertEqual(args.crates, ["dav1d", "sharpyuv"])
        self.assertEqual(args.mode, "full")

    def test_llvm_prefix_sets_compiler_and_dyld_on_macos(self):
        prefix = Path("/opt/homebrew/opt/llvm@16")
        args = subject.parse_args(
            ["--llvm-prefix", str(prefix)],
            system="Darwin",
            machine="arm64",
        )
        self.assertEqual(args.resolved_c_compiler, str(prefix / "bin/clang"))
        self.assertIn(str(prefix / "lib"), args.compiler_env["DYLD_LIBRARY_PATH"])

    def test_vmaf_source_implies_vmaf_flag(self):
        args = subject.parse_args(
            ["--vmaf-source", "/tmp/vmaf"],
            system="Linux",
            machine="x86_64",
        )
        self.assertTrue(args.vmaf)
        self.assertEqual(args.vmaf_source, Path("/tmp/vmaf"))

    def test_rejects_invalid_cli_options(self):
        with contextlib.redirect_stderr(io.StringIO()):
            with self.assertRaises(SystemExit):
                subject.parse_args(["--sanitizer", "bogus"], system="Darwin", machine="arm64")
            with self.assertRaises(SystemExit):
                subject.parse_args(["--crate", "libjpeg"], system="Darwin", machine="arm64")
            with self.assertRaises(SystemExit):
                subject.parse_args(
                    ["--skip-c-harnesses", "--skip-rust-tests"],
                    system="Darwin",
                    machine="arm64",
                )
            with self.assertRaises(SystemExit):
                subject.parse_args(
                    ["--c-compiler", "clang", "--llvm-prefix", "/opt/llvm"],
                    system="Darwin",
                    machine="arm64",
                )
            with self.assertRaises(SystemExit):
                subject.parse_args(
                    ["--build-dir", "/tmp/outside-repo"],
                    system="Darwin",
                    machine="arm64",
                )
            with self.assertRaises(SystemExit):
                subject.parse_args(["--jobs", "0"], system="Darwin", machine="arm64")
            with self.assertRaises(SystemExit):
                subject.parse_args([], system="Windows", machine="AMD64")

    def test_platform_capability_matrix_macos_vs_linux(self):
        macos = subject.platform_capability_matrix("macos", "aarch64-apple-darwin")
        self.assertTrue(macos["thread"]["supported"])
        self.assertTrue(macos["undefined"]["supported"])
        self.assertFalse(macos["leak"]["supported"])
        self.assertFalse(macos["memory"]["supported"])
        self.assertIn("x86_64-unknown-linux-gnu", macos["leak"]["reason"])
        self.assertIn("x86_64-unknown-linux-gnu", macos["memory"]["reason"])

        linux = subject.platform_capability_matrix("linux", "x86_64-unknown-linux-gnu")
        for san in subject.ALL_SANITIZERS:
            self.assertTrue(linux[san]["supported"], f"expected {san} supported on Linux")
            self.assertIsNone(linux[san]["reason"])


class CommandAndFlagPlanningTests(unittest.TestCase):
    def test_rustflags_and_build_std_requirements(self):
        self.assertEqual(
            subject.build_rustflags("thread", "macos"),
            ["-Zsanitizer=thread", "-Cforce-frame-pointers=yes"],
        )
        self.assertEqual(
            subject.build_rustflags("leak", "linux"),
            ["-Zsanitizer=leak", "-Cforce-frame-pointers=yes"],
        )
        self.assertEqual(
            subject.build_rustflags("memory", "linux"),
            [
                "-Zsanitizer=memory",
                "-Zsanitizer-memory-track-origins=2",
                "-Cforce-frame-pointers=yes",
                "-Cdebuginfo=1",
            ],
        )
        ub_flags = subject.build_rustflags("undefined", "macos")
        self.assertIn("-Zub-checks=yes", ub_flags)
        self.assertIn("-Cforce-frame-pointers=yes", ub_flags)
        # Must preserve Cargo.toml C2Rust overflow-checks=false contract.
        self.assertNotIn("-Coverflow-checks=yes", ub_flags)

        with self.assertRaises(ValueError):
            subject.build_rustflags("leak", "macos")
        with self.assertRaises(ValueError):
            subject.build_rustflags("memory", "macos")

    def test_runtime_library_paths(self):
        sysroot = Path("/rust/sysroot")
        self.assertEqual(
            subject.runtime_library_path(sysroot, "aarch64-apple-darwin", "thread"),
            sysroot / "lib/rustlib/aarch64-apple-darwin/lib/librustc-nightly_rt.tsan.dylib",
        )
        self.assertEqual(
            subject.runtime_library_path(sysroot, "x86_64-unknown-linux-gnu", "leak"),
            sysroot / "lib/rustlib/x86_64-unknown-linux-gnu/lib/librustc-nightly_rt.lsan.a",
        )
        self.assertEqual(
            subject.runtime_library_path(sysroot, "x86_64-unknown-linux-gnu", "memory"),
            sysroot / "lib/rustlib/x86_64-unknown-linux-gnu/lib/librustc-nightly_rt.msan.a",
        )
        self.assertIsNone(
            subject.runtime_library_path(sysroot, "x86_64-unknown-linux-gnu", "undefined")
        )

    def test_c_flags_macos_vs_linux(self):
        macos_rt = Path("/sysroot/lib/librustc-nightly_rt.tsan.dylib")
        comp, link = subject.build_c_flags("thread", "macos", runtime_path=macos_rt)
        self.assertEqual(comp, ["-fsanitize=thread", "-fno-omit-frame-pointer"])
        self.assertIn("-fno-sanitize=thread", link)
        self.assertIn("-lrustc-nightly_rt.tsan", link)
        self.assertIn(f"-Wl,-rpath,{macos_rt.parent}", link)

        linux_lsan_rt = Path("/sysroot/lib/librustc-nightly_rt.lsan.a")
        comp, link = subject.build_c_flags("leak", "linux", runtime_path=linux_lsan_rt)
        self.assertEqual(comp, ["-fno-omit-frame-pointer"])
        self.assertIn("-fno-sanitize=leak", link)
        self.assertIn("-Wl,--whole-archive", link)
        self.assertIn(str(linux_lsan_rt), link)
        self.assertIn("-Wl,--no-whole-archive", link)

        linux_msan_rt = Path("/sysroot/lib/librustc-nightly_rt.msan.a")
        comp, link = subject.build_c_flags("memory", "linux", runtime_path=linux_msan_rt)
        self.assertIn("-fsanitize=memory", comp)
        self.assertIn("-fsanitize-memory-track-origins=2", comp)
        self.assertIn("-fno-sanitize=memory", link)
        self.assertIn(str(linux_msan_rt), link)

        comp, link = subject.build_c_flags("undefined", "linux")
        self.assertIn("-fsanitize=undefined", comp)
        self.assertIn("-fno-sanitize-recover=undefined", comp)
        self.assertIn("-fsanitize=undefined", link)
        self.assertIn("-fno-sanitize-recover=undefined", link)

    def test_cargo_commands_handle_build_std_and_profiles(self):
        target_dir = Path("/repo/codecs/libavif-rs/build/san/thread/target")
        tsan_cmds = subject.build_cargo_test_commands(
            crate="aom",
            sanitizer="thread",
            profile="release",
            mode="smoke",
            target_triple="aarch64-apple-darwin",
            target_dir=target_dir,
            jobs=2,
        )
        self.assertEqual(len(tsan_cmds), 1)
        cmd = tsan_cmds[0]["command"]
        self.assertIn("-Zbuild-std", cmd)
        self.assertIn("--release", cmd)
        self.assertIn("--target", cmd)
        self.assertIn("aarch64-apple-darwin", cmd)
        self.assertIn("fault_sweeps", cmd)
        self.assertNotIn("dsp_golden", cmd)

        ub_full_cmds = subject.build_cargo_test_commands(
            crate="aom",
            sanitizer="undefined",
            profile="debug",
            mode="full",
            target_triple="x86_64-unknown-linux-gnu",
            target_dir=target_dir,
            jobs=2,
        )
        full_cmd = ub_full_cmds[0]["command"]
        self.assertNotIn("-Zbuild-std", full_cmd)
        self.assertNotIn("--release", full_cmd)
        self.assertIn("dsp_golden", full_cmd)

        staticlib_cmd = subject.build_cargo_staticlib_command(
            crate="dav1d",
            sanitizer="memory",
            profile="release",
            target_triple="x86_64-unknown-linux-gnu",
            target_dir=target_dir,
            jobs=2,
        )
        self.assertEqual(staticlib_cmd[:2], ["cargo", "rustc"])
        self.assertIn("--features", staticlib_cmd)
        self.assertIn("c-abi", staticlib_cmd)
        self.assertIn("--crate-type", staticlib_cmd)
        self.assertIn("staticlib", staticlib_cmd)
        self.assertIn("-Zbuild-std", staticlib_cmd)

    def test_c_harness_plans_cover_all_three_crates_and_link_maps(self):
        rt = Path("/sysroot/lib/librustc-nightly_rt.tsan.a")
        for crate, expected_min_cases in (("aom", 3), ("dav1d", 11), ("sharpyuv", 1)):
            plan = subject.build_c_harness_plan(
                crate=crate,
                sanitizer="thread",
                host_name="linux",
                compiler="clang",
                archive_path=Path(f"/build/lib{crate}.a"),
                work_dir=Path("/build/c-harness"),
                runtime_path=rt,
                mode="smoke",
            )
            self.assertGreaterEqual(len(plan["cases"]), expected_min_cases)
            self.assertTrue(
                any(arg.startswith("-Wl,-Map,") for arg in plan["link_command"]),
                f"expected GNU -Wl,-Map flag for {crate}",
            )

        macos_plan = subject.build_c_harness_plan(
            crate="aom",
            sanitizer="undefined",
            host_name="macos",
            compiler="clang",
            archive_path=Path("/build/libaom.a"),
            work_dir=Path("/build/c-harness"),
            runtime_path=None,
            mode="full",
        )
        self.assertEqual(len(macos_plan["cases"]), 12)
        self.assertTrue(
            any(arg.startswith("-Wl,-map,") for arg in macos_plan["link_command"])
        )

    def test_vmaf_plan_reflects_adr_0057_and_meson_sanitizers(self):
        disabled = subject.build_vmaf_plan(
            sanitizers=["thread", "leak", "memory", "undefined"],
            host_name="linux",
            vmaf_source=None,
            build_dir=Path("/repo/build/san"),
            compiler="clang",
        )
        self.assertEqual(disabled["adr"], "ADR 0057")
        self.assertEqual(disabled["config_tune_vmaf"], 0)
        self.assertEqual(disabled["status"], "skipped-disabled")
        self.assertEqual(len(disabled["plans"]), 4)
        by_san = {item["sanitizer"]: item for item in disabled["plans"]}
        self.assertIn("-Db_sanitize=thread", by_san["thread"]["setup_command"])
        self.assertIn("-Db_sanitize=leak", by_san["leak"]["setup_command"])
        self.assertIn("-Db_sanitize=memory", by_san["memory"]["setup_command"])
        self.assertIn("-Db_sanitize=undefined", by_san["undefined"]["setup_command"])
        self.assertTrue(
            any(
                "-fsanitize-memory-track-origins=2" in arg
                for arg in by_san["memory"]["setup_command"]
            )
        )
        self.assertTrue(
            any(
                "-fno-sanitize-recover=undefined" in arg
                for arg in by_san["undefined"]["setup_command"]
            )
        )

        macos_with_src = subject.build_vmaf_plan(
            sanitizers=["thread"],
            host_name="macos",
            vmaf_source=Path("/tmp/vmaf"),
            build_dir=Path("/repo/build/san"),
            compiler="clang",
        )
        self.assertEqual(macos_with_src["status"], "skipped-platform")

        linux_with_src = subject.build_vmaf_plan(
            sanitizers=["thread"],
            host_name="linux",
            vmaf_source=Path("/tmp/vmaf"),
            build_dir=Path("/repo/build/san"),
            compiler="clang",
        )
        self.assertEqual(linux_with_src["status"], "planned")


class FixtureAndVerificationTests(unittest.TestCase):
    def test_extract_avif_mdat_to_ivf_for_tracked_fixtures(self):
        with tempfile.TemporaryDirectory() as tmp:
            out_dir = Path(tmp)
            for name, rel_path in subject.DAV1D_AVIF_FIXTURES:
                avif_path = REPOSITORY / rel_path
                self.assertTrue(avif_path.is_file(), f"missing tracked fixture: {avif_path}")
                ivf_path = out_dir / f"{name}.ivf"
                info = subject.extract_avif_mdat_to_ivf(avif_path, ivf_path, repeat_frames=3)
                raw = ivf_path.read_bytes()
                self.assertEqual(raw[:4], b"DKIF")
                self.assertEqual(raw[8:12], b"AV01")
                self.assertEqual(info["frames"], 3)
                self.assertGreater(info["obu_bytes"], 16)
                frame0_len = struct.unpack_from("<I", raw, 32)[0]
                self.assertEqual(frame0_len, info["obu_bytes"])

    def test_parse_cargo_test_counts_sums_all_binaries(self):
        sample = (
            "test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out\n"
            "test result: ok. 9 passed; 1 failed; 2 ignored; 0 measured; 0 filtered out\n"
        )
        self.assertEqual(
            subject.parse_cargo_test_counts(sample),
            {"passed": 14, "failed": 1, "ignored": 2},
        )

    def test_verify_sanitizer_linkage_macho_and_elf(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            binary = root / "dav1d_tsan"
            binary.write_bytes(b"stub")
            rt_dir = root / "rt"
            rt_dir.mkdir()
            tsan_dylib = rt_dir / "librustc-nightly_rt.tsan.dylib"
            tsan_dylib.write_bytes(b"dylib")
            tsan_a = rt_dir / "librustc-nightly_rt.tsan.a"
            tsan_a.write_bytes(b"archive")

            with (
                patch.object(
                    subject.subprocess,
                    "check_output",
                    return_value="                 U ___tsan_init\n",
                ),
                patch.object(
                    subject,
                    "_parse_macho_dynamic_info",
                    return_value=([str(rt_dir)], ["@rpath/librustc-nightly_rt.tsan.dylib"]),
                ),
            ):
                info = subject.verify_sanitizer_linkage(
                    binary, "thread", "macos", runtime_path=tsan_dylib
                )
                self.assertTrue(info["verified"])
                self.assertEqual(info["symbol"], "___tsan_init")

            with (
                patch.object(
                    subject.subprocess,
                    "check_output",
                    return_value="                 U ___tsan_init\n",
                ),
                patch.object(
                    subject,
                    "_parse_macho_dynamic_info",
                    return_value=(["/wrong/dir"], ["@rpath/librustc-nightly_rt.tsan.dylib"]),
                ),
            ):
                with self.assertRaisesRegex(SystemExit, "runtime mismatch"):
                    subject.verify_sanitizer_linkage(
                        binary, "thread", "macos", runtime_path=tsan_dylib
                    )

            with (
                patch.object(
                    subject.subprocess,
                    "check_output",
                    return_value="0000000000401000 T __tsan_init\n",
                ),
                patch.object(subject, "_elf_dynamic_needed", return_value=["libc.so.6"]),
            ):
                info = subject.verify_sanitizer_linkage(
                    binary, "thread", "linux", runtime_path=tsan_a
                )
                self.assertTrue(info["verified"])
                self.assertEqual(info["symbol"], "__tsan_init")

            with (
                patch.object(
                    subject.subprocess,
                    "check_output",
                    return_value="0000000000401000 T __tsan_init\n",
                ),
                patch.object(
                    subject, "_elf_dynamic_needed", return_value=["libtsan.so.2", "libc.so.6"]
                ),
            ):
                with self.assertRaisesRegex(SystemExit, "conflicting|unexpectedly imports dynamic"):
                    subject.verify_sanitizer_linkage(
                        binary, "thread", "linux", runtime_path=tsan_a
                    )

            with patch.object(
                subject.subprocess,
                "check_output",
                return_value="                 U ___ubsan_handle_pointer_overflow_abort\n",
            ):
                info = subject.verify_sanitizer_linkage(binary, "undefined", "macos")
                self.assertTrue(info["verified"])
                self.assertEqual(info["ubsan_symbol_count"], 1)


class DryRunSummaryTests(unittest.TestCase):
    def test_macos_dry_run_emits_summary_and_gates_lsan_msan(self):
        summary_dir = REPOSITORY / "build" / "sanitizers-unittest-macos-tmp"
        summary_path = summary_dir / "sanitizer-summary.json"
        try:
            fake_toolchain = {
                "rustc_version": "rustc 1.100.0-nightly",
                "rustc_sysroot": "/fake/sysroot",
                "clang_compiler": "clang",
                "clang_version": "Apple clang version 21.0.0",
                "rust_src_installed": True,
            }
            with (
                patch.object(subject.platform, "system", return_value="Darwin"),
                patch.object(subject.platform, "machine", return_value="arm64"),
                patch.object(subject, "inspect_toolchain", return_value=fake_toolchain),
                contextlib.redirect_stdout(io.StringIO()),
            ):
                rc = subject.main(
                    [
                        "--sanitizer",
                        "all",
                        "--crate",
                        "all",
                        "--vmaf",
                        "--dry-run",
                        "--build-dir",
                        str(summary_dir),
                        "--summary-out",
                        str(summary_path),
                    ]
                )
                self.assertEqual(rc, 0)
                data = json.loads(summary_path.read_text(encoding="utf-8"))
                self.assertEqual(data["schema_version"], 1)
                self.assertEqual(data["host"]["host_name"], "macos")
                self.assertEqual(data["counts"]["sanitizers_requested"], 4)
                self.assertEqual(data["counts"]["sanitizers_planned"], 2)
                self.assertEqual(data["counts"]["sanitizers_skipped_platform"], 2)
                by_san = {item["sanitizer"]: item for item in data["results"]}
                self.assertEqual(by_san["thread"]["status"], "planned")
                self.assertEqual(by_san["undefined"]["status"], "planned")
                self.assertEqual(by_san["leak"]["status"], "skipped-platform")
                self.assertIn("--sanitizer leak", by_san["leak"]["linux_command"])
                self.assertEqual(by_san["memory"]["status"], "skipped-platform")
                self.assertIn("--sanitizer memory", by_san["memory"]["linux_command"])
                self.assertEqual(data["vmaf"]["status"], "skipped-disabled")

                # --strict-platform fails when unsupported sanitizers are requested.
                strict_rc = subject.main(
                    [
                        "--sanitizer",
                        "leak",
                        "--dry-run",
                        "--strict-platform",
                        "--build-dir",
                        str(summary_dir),
                        "--summary-out",
                        str(summary_path),
                    ]
                )
                self.assertEqual(strict_rc, 1)
        finally:
            if summary_path.exists():
                summary_path.unlink()
            if summary_dir.exists():
                try:
                    summary_dir.rmdir()
                except OSError:
                    pass

    def test_linux_dry_run_plans_all_four_sanitizers_and_vmaf(self):
        summary_dir = REPOSITORY / "build" / "sanitizers-unittest-linux-tmp"
        summary_path = summary_dir / "sanitizer-summary.json"
        try:
            fake_toolchain = {
                "rustc_version": "rustc 1.100.0-nightly",
                "rustc_sysroot": "/fake/sysroot",
                "clang_compiler": "clang",
                "clang_version": "Ubuntu clang version 18.1.3",
                "rust_src_installed": True,
            }
            with (
                patch.object(subject.platform, "system", return_value="Linux"),
                patch.object(subject.platform, "machine", return_value="x86_64"),
                patch.object(subject, "inspect_toolchain", return_value=fake_toolchain),
                contextlib.redirect_stdout(io.StringIO()),
            ):
                rc = subject.main(
                    [
                        "--sanitizer",
                        "all",
                        "--crate",
                        "all",
                        "--vmaf-source",
                        "/opt/vmaf",
                        "--strict-platform",
                        "--dry-run",
                        "--build-dir",
                        str(summary_dir),
                        "--summary-out",
                        str(summary_path),
                    ]
                )
                self.assertEqual(rc, 0)
                data = json.loads(summary_path.read_text(encoding="utf-8"))
                self.assertEqual(data["host"]["host_name"], "linux")
                self.assertEqual(data["counts"]["sanitizers_planned"], 4)
                self.assertEqual(data["counts"]["sanitizers_skipped_platform"], 0)
                by_san = {item["sanitizer"]: item for item in data["results"]}
                for san in ("thread", "leak", "memory"):
                    self.assertTrue(by_san[san]["requires_build_std"])
                    self.assertTrue(by_san[san]["runtime_path"].endswith(".a"))
                self.assertFalse(by_san["undefined"]["requires_build_std"])
                self.assertIsNone(by_san["undefined"]["runtime_path"])
                self.assertEqual(data["vmaf"]["status"], "planned")
        finally:
            if summary_path.exists():
                summary_path.unlink()
            if summary_dir.exists():
                try:
                    summary_dir.rmdir()
                except OSError:
                    pass


if __name__ == "__main__":
    unittest.main()
