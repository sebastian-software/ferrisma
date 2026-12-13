#!/usr/bin/env python3
"""Unit tests for codecs/libjxl-rs/tools/run_sanitizers.py."""
from __future__ import annotations

import importlib.util
import io
import json
from pathlib import Path
import sys
import tempfile
import unittest
from unittest import mock

TOOLS_DIR = Path(__file__).resolve().parent
MODULE_PATH = TOOLS_DIR / "run_sanitizers.py"
SPEC = importlib.util.spec_from_file_location("jxl_run_sanitizers", MODULE_PATH)
assert SPEC is not None and SPEC.loader is not None
rs = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(rs)


class RunSanitizersTest(unittest.TestCase):
    def test_detect_host_target_supported_and_unsupported(self) -> None:
        self.assertEqual(
            rs.detect_host_target("Darwin", "arm64"),
            ("macos", "aarch64-apple-darwin"),
        )
        self.assertEqual(
            rs.detect_host_target("Darwin", "x86_64"),
            ("macos", "x86_64-apple-darwin"),
        )
        self.assertEqual(
            rs.detect_host_target("Linux", "x86_64"),
            ("linux", "x86_64-unknown-linux-gnu"),
        )
        self.assertEqual(
            rs.detect_host_target("Linux", "aarch64"),
            ("linux", "aarch64-unknown-linux-gnu"),
        )
        with self.assertRaises(ValueError):
            rs.detect_host_target("Windows", "AMD64")

    def test_resolve_sanitizers_all_csv_and_invalid(self) -> None:
        self.assertEqual(
            rs.resolve_sanitizers(None),
            ["address", "leak", "thread", "undefined", "miri"],
        )
        self.assertEqual(
            rs.resolve_sanitizers(["address,miri", "thread", "address"]),
            ["address", "miri", "thread"],
        )
        self.assertEqual(
            rs.resolve_sanitizers(["all"]),
            ["address", "leak", "thread", "undefined", "miri"],
        )
        with self.assertRaises(ValueError):
            rs.resolve_sanitizers(["memory"])

    def test_resolve_c_abi_targets_all_subset_and_invalid(self) -> None:
        all_targets = rs.resolve_c_abi_targets(None)
        self.assertEqual(len(all_targets), 11)
        self.assertIn("x86_64-pc-windows-msvc", all_targets)
        self.assertIn("aarch64-pc-windows-msvc", all_targets)
        self.assertIn("i686-unknown-linux-gnu", all_targets)
        self.assertIn("armv7-unknown-linux-gnueabihf", all_targets)
        self.assertIn("wasm32-unknown-unknown", all_targets)
        for target in all_targets:
            spec = rs.C_ABI_TARGET_BY_NAME[target]
            self.assertEqual(
                spec["expected_status"],
                "pass",
                f"{target} must be expected to pass",
            )
            self.assertIsNone(spec["expected_error_marker"])
        self.assertEqual(
            rs.resolve_c_abi_targets(["x86_64-pc-windows-msvc,i686-unknown-linux-gnu"]),
            ["x86_64-pc-windows-msvc", "i686-unknown-linux-gnu"],
        )
        with self.assertRaises(ValueError):
            rs.resolve_c_abi_targets(["unknown-target-triple"])

    def test_platform_matrix_gates_lsan_on_macos(self) -> None:
        mac = rs.platform_capability_matrix("macos", "aarch64-apple-darwin")
        self.assertTrue(mac["address"]["supported"])
        self.assertFalse(mac["leak"]["supported"])
        self.assertTrue(mac["thread"]["supported"])
        self.assertTrue(mac["undefined"]["supported"])
        self.assertTrue(mac["miri"]["supported"])
        self.assertIn("JXL_DECODER_TARGET", mac["miri"]["env_options"])
        self.assertEqual(mac["miri"]["env_options"]["JXL_DECODER_TARGET"], "scalar")
        self.assertIn("RUST_MIN_STACK", mac["address"]["env_options"])

        linux = rs.platform_capability_matrix("linux", "x86_64-unknown-linux-gnu")
        for san in rs.ALL_SANITIZERS:
            self.assertTrue(linux[san]["supported"], f"{san} must be supported on Linux")
        self.assertIn("detect_leaks=1", linux["address"]["env_options"]["ASAN_OPTIONS"])
        self.assertIn("detect_leaks=0", mac["address"]["env_options"]["ASAN_OPTIONS"])

    def test_build_rustflags_matches_sanitizer_contract(self) -> None:
        self.assertEqual(
            rs.build_rustflags("address", "macos"),
            ["-Zsanitizer=address", "-Cforce-frame-pointers=yes"],
        )
        self.assertEqual(
            rs.build_rustflags("leak", "linux"),
            ["-Zsanitizer=leak", "-Cforce-frame-pointers=yes"],
        )
        self.assertEqual(
            rs.build_rustflags("thread", "linux"),
            ["-Zsanitizer=thread", "-Cforce-frame-pointers=yes"],
        )
        self.assertEqual(
            rs.build_rustflags("undefined", "macos"),
            ["-Zub-checks=yes", "-Cforce-frame-pointers=yes"],
        )
        self.assertEqual(rs.build_rustflags("miri", "macos"), [])
        with self.assertRaises(ValueError):
            rs.build_rustflags("leak", "macos")

    def test_native_test_commands_smoke_vs_full(self) -> None:
        target_dir = rs.CODEC_ROOT / "build" / "test-target"
        smoke = rs.build_native_test_commands(
            sanitizer="address",
            profile="release",
            mode="smoke",
            target_triple="x86_64-unknown-linux-gnu",
            target_dir=target_dir,
            jobs=2,
        )
        self.assertEqual(len(smoke), 2)
        test_cmd = smoke[0]["command"]
        self.assertIn("--release", test_cmd)
        self.assertIn("-Zbuild-std", test_cmd)
        self.assertIn("decoder_public", test_cmd)
        self.assertNotIn("vardct_image", test_cmd)
        staticlib_cmd = smoke[1]["command"]
        self.assertIn("ferrisma-libjxl-abi", staticlib_cmd)
        self.assertIn("staticlib", staticlib_cmd)
        self.assertIn("-Zbuild-std", staticlib_cmd)

        ubsan_full = rs.build_native_test_commands(
            sanitizer="undefined",
            profile="debug",
            mode="full",
            target_triple="aarch64-apple-darwin",
            target_dir=target_dir,
            jobs=4,
        )
        self.assertNotIn("--release", ubsan_full[0]["command"])
        self.assertNotIn("-Zbuild-std", ubsan_full[0]["command"])
        self.assertIn("vardct_image", ubsan_full[0]["command"])

    def test_miri_commands_smoke_vs_full(self) -> None:
        target_dir = rs.CODEC_ROOT / "build" / "miri-target"
        smoke = rs.build_miri_commands(mode="smoke", target_dir=target_dir, jobs=2)
        full = rs.build_miri_commands(mode="full", target_dir=target_dir, jobs=2)
        self.assertEqual(len(smoke), 3)
        self.assertGreater(len(full), len(smoke))
        self.assertEqual(smoke[0]["command"][:3], ["cargo", "miri", "test"])
        self.assertIn("decoder_public", smoke[2]["command"])
        self.assertIn("--", smoke[2]["command"])
        self.assertIn("raw_codestream_header_events_with_byte_chunks", smoke[2]["command"])

    def test_c_abi_target_command_prebuilt_vs_build_std(self) -> None:
        target_dir = rs.CODEC_ROOT / "build" / "c-abi"
        prebuilt = rs.build_c_abi_target_command(
            target_triple="x86_64-pc-windows-msvc",
            target_dir=target_dir,
            jobs=2,
            use_build_std=False,
        )
        self.assertIn("ferrisma-libjxl-abi", prebuilt)
        self.assertNotIn("-Zbuild-std=std", prebuilt)
        self.assertIn("x86_64-pc-windows-msvc", prebuilt)

        fallback = rs.build_c_abi_target_command(
            target_triple="i686-unknown-linux-gnu",
            target_dir=target_dir,
            jobs=2,
            use_build_std=True,
        )
        self.assertIn("-Zbuild-std=std", fallback)

    def test_parse_cargo_test_counts(self) -> None:
        sample = (
            "test result: ok. 19 passed; 0 failed; 1 ignored; 0 measured;\n"
            "test result: FAILED. 12 passed; 2 failed; 0 ignored; 0 measured;\n"
        )
        self.assertEqual(
            rs.parse_cargo_test_counts(sample),
            {"passed": 31, "failed": 2, "ignored": 1},
        )

    def test_parse_args_rejects_invalid_combinations(self) -> None:
        with self.assertRaises(SystemExit):
            rs.parse_args(["--skip-sanitizers"], system="Linux", machine="x86_64")
        with self.assertRaises(SystemExit):
            rs.parse_args(["--jobs", "0"], system="Linux", machine="x86_64")
        with self.assertRaises(SystemExit):
            rs.parse_args(
                ["--build-dir", "/tmp/outside-checkout"],
                system="Linux",
                machine="x86_64",
            )

    def test_dry_run_macos_skips_lsan_and_strict_platform_fails(self) -> None:
        fake_toolchain = {
            "rustc_version": "rustc 1.100.0-nightly",
            "rustc_sysroot": "/fake/sysroot",
            "rust_src_installed": True,
            "miri_installed": True,
            "miri_version": "miri 0.1.0",
            "cargo_fuzz_installed": True,
        }
        with tempfile.TemporaryDirectory(dir=rs.CODEC_ROOT) as tmp:
            summary_path = Path(tmp) / "summary.json"
            with (
                mock.patch.object(rs, "inspect_toolchain", return_value=fake_toolchain),
                mock.patch.object(rs.platform, "system", return_value="Darwin"),
                mock.patch.object(rs.platform, "machine", return_value="arm64"),
                mock.patch.object(sys, "stdout", new_callable=io.StringIO),
            ):
                rc = rs.main(
                    [
                        "--sanitizer",
                        "all",
                        "--check-c-abi-targets",
                        "--fuzz-smoke",
                        "--dry-run",
                        "--build-dir",
                        tmp,
                        "--summary-out",
                        str(summary_path),
                    ]
                )
                self.assertEqual(rc, 0)
                data = json.loads(summary_path.read_text(encoding="utf-8"))
                self.assertEqual(data["counts"]["sanitizers_planned"], 4)
                self.assertEqual(data["counts"]["sanitizers_skipped_platform"], 1)
                self.assertEqual(data["c_abi_targets"]["status"], "planned")
                self.assertEqual(data["fuzz_smoke"]["status"], "planned")

                strict_rc = rs.main(
                    [
                        "--sanitizer",
                        "all",
                        "--strict-platform",
                        "--dry-run",
                        "--build-dir",
                        tmp,
                        "--summary-out",
                        str(summary_path),
                    ]
                )
                self.assertEqual(strict_rc, 1)

    def test_dry_run_linux_strict_platform_succeeds_for_all_sanitizers(self) -> None:
        fake_toolchain = {
            "rustc_version": "rustc 1.100.0-nightly",
            "rustc_sysroot": "/fake/sysroot",
            "rust_src_installed": True,
            "miri_installed": True,
            "miri_version": "miri 0.1.0",
            "cargo_fuzz_installed": True,
        }
        with tempfile.TemporaryDirectory(dir=rs.CODEC_ROOT) as tmp:
            summary_path = Path(tmp) / "summary.json"
            with (
                mock.patch.object(rs, "inspect_toolchain", return_value=fake_toolchain),
                mock.patch.object(rs.platform, "system", return_value="Linux"),
                mock.patch.object(rs.platform, "machine", return_value="x86_64"),
                mock.patch.object(sys, "stdout", new_callable=io.StringIO),
            ):
                rc = rs.main(
                    [
                        "--sanitizer",
                        "all",
                        "--strict-platform",
                        "--check-c-abi-targets",
                        "--dry-run",
                        "--build-dir",
                        tmp,
                        "--summary-out",
                        str(summary_path),
                    ]
                )
                self.assertEqual(rc, 0)
                data = json.loads(summary_path.read_text(encoding="utf-8"))
                self.assertEqual(data["counts"]["sanitizers_planned"], 5)
                self.assertEqual(data["counts"]["sanitizers_skipped_platform"], 0)
                self.assertEqual(
                    data["c_abi_targets"]["counts"]["total"],
                    len(rs.C_ABI_TARGET_SPECS),
                )


if __name__ == "__main__":
    unittest.main()
