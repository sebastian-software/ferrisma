"""Unit tests for scripts/bench/history.py (issue #62)."""

from __future__ import annotations

import contextlib
import importlib.util
import io
import json
import os
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch

SPEC = importlib.util.spec_from_file_location(
    "bench_history", Path(__file__).with_name("history.py")
)
assert SPEC is not None and SPEC.loader is not None
history = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(history)


LINUX_X86_AVX512_CPUINFO = """\
processor\t: 0
vendor_id\t: GenuineIntel
model name\t: Intel(R) Xeon(R) 6975P-C
physical id\t: 0
core id\t\t: 0
cpu cores\t: 2
flags\t\t: fpu vme de pse tsc msr pae mce cx8 sse sse2 ssse3 sse4_1 sse4_2 avx fma bmi2 f16c avx2 avx512f avx512dq avx512bw avx512vl avx512vnni

processor\t: 1
vendor_id\t: GenuineIntel
model name\t: Intel(R) Xeon(R) 6975P-C
physical id\t: 0
core id\t\t: 0
cpu cores\t: 2
flags\t\t: fpu vme de pse tsc msr pae mce cx8 sse sse2 ssse3 sse4_1 sse4_2 avx fma bmi2 f16c avx2 avx512f avx512dq avx512bw avx512vl avx512vnni

processor\t: 2
vendor_id\t: GenuineIntel
model name\t: Intel(R) Xeon(R) 6975P-C
physical id\t: 0
core id\t\t: 1
cpu cores\t: 2
flags\t\t: fpu vme de pse tsc msr pae mce cx8 sse sse2 ssse3 sse4_1 sse4_2 avx fma bmi2 f16c avx2 avx512f avx512dq avx512bw avx512vl avx512vnni

processor\t: 3
vendor_id\t: GenuineIntel
model name\t: Intel(R) Xeon(R) 6975P-C
physical id\t: 0
core id\t\t: 1
cpu cores\t: 2
flags\t\t: fpu vme de pse tsc msr pae mce cx8 sse sse2 ssse3 sse4_1 sse4_2 avx fma bmi2 f16c avx2 avx512f avx512dq avx512bw avx512vl avx512vnni
"""

LINUX_X86_NO_AVX512_CPUINFO = """\
processor\t: 0
vendor_id\t: AuthenticAMD
model name\t: AMD EPYC 7763 64-Core Processor
physical id\t: 0
core id\t\t: 0
cpu cores\t: 2
flags\t\t: fpu vme de pse tsc msr pae mce sse2 ssse3 sse4_1 sse4_2 avx fma bmi2 f16c avx2

processor\t: 1
vendor_id\t: AuthenticAMD
model name\t: AMD EPYC 7763 64-Core Processor
physical id\t: 0
core id\t\t: 1
cpu cores\t: 2
flags\t\t: fpu vme de pse tsc msr pae mce sse2 ssse3 sse4_1 sse4_2 avx fma bmi2 f16c avx2
"""

LINUX_ARM64_NEOVERSE_N2_CPUINFO = """\
processor\t: 0
BogoMIPS\t: 200.00
Features\t: fp asimd evtstrm aes pmull sha1 sha2 crc32 atomics fphp asimdhp cpuid asimdrdm jscvt fcma lrcpc dcpop sha3 sm3 sm4 asimddp sha512 sve asimdfhm dit uscat ilrcpc flagm ssbs sb paca pacg dcpodp sve2 i8mm bf16
CPU implementer\t: 0x41
CPU architecture: 8
CPU variant\t: 0x0
CPU part\t: 0xd49
CPU revision\t: 0

processor\t: 1
BogoMIPS\t: 200.00
Features\t: fp asimd evtstrm aes pmull sha1 sha2 crc32 atomics fphp asimdhp cpuid asimdrdm jscvt fcma lrcpc dcpop sha3 sm3 sm4 asimddp sha512 sve asimdfhm dit uscat ilrcpc flagm ssbs sb paca pacg dcpodp sve2 i8mm bf16
CPU implementer\t: 0x41
CPU architecture: 8
CPU variant\t: 0x0
CPU part\t: 0xd49
CPU revision\t: 0
"""

LINUX_ARM64_NEOVERSE_N1_CPUINFO = """\
processor\t: 0
Features\t: fp asimd evtstrm aes pmull sha1 sha2 crc32 atomics fphp asimdhp asimddp
CPU implementer\t: 0x41
CPU architecture: 8
CPU part\t: 0xd0c
CPU revision\t: 1
"""


def make_run(
    run_id: str,
    *,
    hardware_class: str = "linux-x86_64",
    cpu_model: str = "AMD EPYC 7763 64-Core Processor",
    commit_sha: str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
    availability: str = "ci_hosted",
    p50_ms: float = 100.0,
    p95_ms: float = 108.0,
    rss_mib: float = 64.0,
    throughput_img_s: float = 25.0,
    samples_ms: list[float] | None = None,
    avx512f: bool = False,
) -> dict:
    return {
        "schema_version": history.SCHEMA_VERSION,
        "run_id": run_id,
        "timestamp_utc": "2026-12-08T12:00:00Z",
        "commit_sha": commit_sha,
        "git_branch": "main",
        "git_dirty": False,
        "hardware_class": hardware_class,
        "availability": availability,
        "host": {
            "os_name": "Linux" if hardware_class.startswith("linux") else "Darwin",
            "os_version": "Ubuntu 24.04" if hardware_class.startswith("linux") else "macOS 26",
            "machine": "x86_64" if "x86_64" in hardware_class else "aarch64",
            "cpu_model": cpu_model,
            "physical_cores": 4,
            "logical_cores": 4,
            "rust_toolchain": "rustc 1.99.0",
            "isa_detection_source": "/proc/cpuinfo" if hardware_class.startswith("linux") else "sysctl",
            "avx512_inferred_from_runner": False,
            "isa": {
                "avx2": "x86_64" in hardware_class,
                "avx512f": avx512f,
                "neon": "arm64" in hardware_class,
                "dotprod": "arm64" in hardware_class,
                "i8mm": False,
            },
            "v1_simd_scope": "AVX2" if "x86_64" in hardware_class else "NEON",
            "above_v1_scope": ["avx512f"] if avx512f else [],
        },
        "workloads": [
            {
                "workload_id": "12mp/jpeg_to_webp_resize",
                "size_class": "12mp",
                "operation": "jpeg_to_webp_resize",
                "status": "ok",
                "unavailable_reason": None,
                "fixture_kind": "photo",
                "metrics": {
                    "single_image_p50_ms": p50_ms,
                    "single_image_p95_ms": p95_ms,
                    "batch_throughput_img_s": None,
                    "peak_rss_mib": rss_mib,
                    "quality_scores": None,
                },
                "samples_ms": samples_ms or [p50_ms - 1.0, p50_ms, p50_ms + 1.0, p50_ms + 2.0, p95_ms],
            },
            {
                "workload_id": "batch/small_jpeg_to_webp_320w",
                "size_class": "batch",
                "operation": "small_jpeg_to_webp_320w",
                "status": "ok",
                "unavailable_reason": None,
                "fixture_kind": "synthetic",
                "metrics": {
                    "single_image_p50_ms": None,
                    "single_image_p95_ms": None,
                    "batch_throughput_img_s": throughput_img_s,
                    "peak_rss_mib": 32.0,
                    "quality_scores": None,
                },
                "samples_ms": [600.0, 620.0, 610.0],
            },
            {
                "workload_id": "48mp/jpeg_to_avif_resize",
                "size_class": "48mp",
                "operation": "jpeg_to_avif_resize",
                "status": "unavailable",
                "unavailable_reason": "48mp fixture not present",
                "fixture_kind": None,
                "metrics": {
                    "single_image_p50_ms": None,
                    "single_image_p95_ms": None,
                    "batch_throughput_img_s": None,
                    "peak_rss_mib": None,
                    "quality_scores": None,
                },
            },
        ],
    }


class IsaDetectionTests(unittest.TestCase):
    def test_parse_linux_x86_with_avx512(self) -> None:
        parsed = history.parse_linux_cpuinfo(LINUX_X86_AVX512_CPUINFO, "x86_64")
        self.assertEqual(parsed["cpu_model"], "Intel(R) Xeon(R) 6975P-C")
        self.assertEqual(parsed["physical_cores"], 2)
        self.assertEqual(parsed["logical_cores"], 4)
        self.assertTrue(parsed["isa"]["avx2"])
        self.assertTrue(parsed["isa"]["avx512f"])
        self.assertTrue(parsed["isa"]["avx512bw"])
        self.assertTrue(parsed["isa"]["avx512vl"])
        self.assertFalse(parsed["isa"]["neon"])
        self.assertFalse(parsed["isa"]["dotprod"])
        self.assertFalse(parsed["isa"]["i8mm"])
        self.assertEqual(parsed["v1_simd_scope"], "AVX2")
        self.assertIn("avx512f", parsed["above_v1_scope"])
        self.assertEqual(parsed["isa_detection_source"], "/proc/cpuinfo")
        self.assertFalse(parsed["avx512_inferred_from_runner"])

    def test_parse_linux_x86_without_avx512_never_infers_from_runner_name(self) -> None:
        with patch.dict(os.environ, {"RUNNER_NAME": "ubuntu-24.04-avx512-gold"}):
            parsed = history.parse_linux_cpuinfo(LINUX_X86_NO_AVX512_CPUINFO, "x86_64")
        self.assertEqual(parsed["cpu_model"], "AMD EPYC 7763 64-Core Processor")
        self.assertEqual(parsed["physical_cores"], 2)
        self.assertEqual(parsed["logical_cores"], 2)
        self.assertTrue(parsed["isa"]["avx2"])
        self.assertFalse(parsed["isa"]["avx512f"])
        self.assertEqual(parsed["v1_simd_scope"], "AVX2")
        self.assertEqual(parsed["above_v1_scope"], [])
        self.assertFalse(parsed["avx512_inferred_from_runner"])

    def test_parse_linux_arm64_neoverse_n2_and_n1(self) -> None:
        n2 = history.parse_linux_cpuinfo(LINUX_ARM64_NEOVERSE_N2_CPUINFO, "aarch64")
        self.assertEqual(n2["cpu_model"], "ARM Neoverse N2")
        self.assertTrue(n2["neoverse_verified"])
        self.assertEqual(n2["logical_cores"], 2)
        self.assertTrue(n2["isa"]["neon"])
        self.assertTrue(n2["isa"]["dotprod"])
        self.assertTrue(n2["isa"]["i8mm"])
        self.assertTrue(n2["isa"]["sve2"])
        self.assertFalse(n2["isa"]["avx2"])
        self.assertFalse(n2["isa"]["avx512f"])
        self.assertEqual(n2["v1_simd_scope"], "NEON")
        self.assertIn("dotprod", n2["above_v1_scope"])
        self.assertIn("i8mm", n2["above_v1_scope"])

        n1 = history.parse_linux_cpuinfo(LINUX_ARM64_NEOVERSE_N1_CPUINFO, "aarch64")
        self.assertEqual(n1["cpu_model"], "ARM Neoverse N1")
        self.assertTrue(n1["neoverse_verified"])
        self.assertTrue(n1["isa"]["neon"])
        self.assertTrue(n1["isa"]["dotprod"])
        self.assertFalse(n1["isa"]["i8mm"])

    def test_parse_linux_arm64_lscpu_model_fallback(self) -> None:
        lscpu = "Architecture: aarch64\nModel name: Neoverse-N2\nCPU(s): 4\n"
        parsed = history.parse_linux_cpuinfo(
            LINUX_ARM64_NEOVERSE_N2_CPUINFO, "aarch64", lscpu_text=lscpu
        )
        self.assertEqual(parsed["cpu_model"], "Neoverse-N2")
        self.assertTrue(parsed["neoverse_verified"])

    def test_parse_macos_sysctl_apple_silicon(self) -> None:
        values = {
            "machdep.cpu.brand_string": "Apple M1 Ultra",
            "hw.model": "Mac13,2",
            "hw.physicalcpu": "20",
            "hw.logicalcpu": "20",
            "hw.memsize": str(64 * 1024 * 1024 * 1024),
            "hw.optional.neon": "1",
            "hw.optional.arm.FEAT_DotProd": "1",
            "hw.optional.arm.FEAT_I8MM": "0",
            "hw.optional.arm.FEAT_FP16": "1",
            # hw.optional.arm.FEAT_SVE absent (unknown oid on Apple Silicon)
        }
        parsed = history.parse_macos_sysctl(values, "arm64")
        self.assertEqual(parsed["cpu_model"], "Apple M1 Ultra")
        self.assertEqual(parsed["hw_model"], "Mac13,2")
        self.assertEqual(parsed["physical_cores"], 20)
        self.assertEqual(parsed["logical_cores"], 20)
        self.assertEqual(parsed["memory_mib"], 65536)
        self.assertTrue(parsed["isa"]["neon"])
        self.assertTrue(parsed["isa"]["dotprod"])
        self.assertFalse(parsed["isa"]["i8mm"])
        self.assertFalse(parsed["isa"]["sve"])
        self.assertFalse(parsed["isa"]["avx2"])
        self.assertFalse(parsed["isa"]["avx512f"])
        self.assertEqual(parsed["v1_simd_scope"], "NEON")
        self.assertEqual(parsed["isa_detection_source"], "sysctl")
        self.assertFalse(parsed["avx512_inferred_from_runner"])

    def test_parse_macos_sysctl_x86_rosetta_no_avx512(self) -> None:
        values = {
            "machdep.cpu.brand_string": "VirtualApple @ 2.50GHz",
            "hw.model": "Mac13,2",
            "hw.physicalcpu": "20",
            "hw.logicalcpu": "20",
            "hw.optional.avx2_0": "1",
            "hw.optional.avx512f": "0",
        }
        parsed = history.parse_macos_sysctl(values, "x86_64")
        self.assertTrue(parsed["isa"]["avx2"])
        self.assertFalse(parsed["isa"]["avx512f"])
        self.assertEqual(parsed["v1_simd_scope"], "AVX2")
        self.assertEqual(parsed["above_v1_scope"], [])

    def test_classify_hardware_class(self) -> None:
        self.assertEqual(history.classify_hardware_class("Darwin", "arm64"), "macos-arm64")
        self.assertEqual(
            history.classify_hardware_class("Linux", "aarch64"), "linux-arm64-neoverse"
        )
        self.assertEqual(history.classify_hardware_class("Linux", "x86_64"), "linux-x86_64")
        self.assertEqual(history.classify_hardware_class("Darwin", "x86_64"), "other-darwin-x86_64")

    def test_detect_rust_toolchain_uses_generous_timeout_and_parses_output(self) -> None:
        captured_kwargs: dict[str, object] = {}

        def fake_run(cmd: list[str], **kwargs: object) -> subprocess.CompletedProcess[str]:
            captured_kwargs["cmd"] = cmd
            captured_kwargs.update(kwargs)
            return subprocess.CompletedProcess(
                args=cmd,
                returncode=0,
                stdout=(
                    "rustc 1.99.0-nightly (123456789 2026-09-07)\n"
                    "binary: rustc\n"
                    "host: aarch64-apple-darwin\n"
                ),
                stderr="",
            )

        with patch.object(history.subprocess, "run", side_effect=fake_run):
            detected = history._detect_rust_toolchain()

        self.assertEqual(captured_kwargs["cmd"], ["rustc", "-vV"])
        self.assertEqual(captured_kwargs["timeout"], history.TOOLCHAIN_PROBE_TIMEOUT_S)
        self.assertGreaterEqual(history.TOOLCHAIN_PROBE_TIMEOUT_S, 60.0)
        self.assertEqual(
            detected,
            "rustc 1.99.0-nightly (123456789 2026-09-07) (host: aarch64-apple-darwin)",
        )

    def test_detect_rust_toolchain_handles_timeout_without_crashing(self) -> None:
        err_buf = io.StringIO()
        with (
            patch.object(
                history.subprocess,
                "run",
                side_effect=subprocess.TimeoutExpired(
                    cmd=["rustc", "-vV"],
                    timeout=history.TOOLCHAIN_PROBE_TIMEOUT_S,
                ),
            ),
            contextlib.redirect_stderr(err_buf),
        ):
            detected = history._detect_rust_toolchain()

        self.assertEqual(detected, "unavailable")
        self.assertIn("timed out", err_buf.getvalue())
        self.assertIn("rustc", err_buf.getvalue())

    def test_detect_rust_toolchain_handles_nonzero_exit_with_warning(self) -> None:
        err_buf = io.StringIO()
        with (
            patch.object(
                history.subprocess,
                "run",
                return_value=subprocess.CompletedProcess(
                    args=["rustc", "-vV"],
                    returncode=1,
                    stdout="",
                    stderr="error: toolchain sync failed\n",
                ),
            ),
            contextlib.redirect_stderr(err_buf),
        ):
            detected = history._detect_rust_toolchain()

        self.assertEqual(detected, "unavailable")
        self.assertIn("exited with status 1", err_buf.getvalue())
        self.assertIn("toolchain sync failed", err_buf.getvalue())

    def test_detect_git_metadata_handles_timeout_with_env_fallback(self) -> None:
        timeouts: list[object] = []

        def fake_run(cmd: list[str], **kwargs: object) -> subprocess.CompletedProcess[str]:
            timeouts.append(kwargs.get("timeout"))
            raise subprocess.TimeoutExpired(cmd=cmd, timeout=history.GIT_PROBE_TIMEOUT_S)

        err_buf = io.StringIO()
        with (
            patch.object(history.subprocess, "run", side_effect=fake_run),
            patch.dict(
                os.environ,
                {"GITHUB_SHA": "deadbeef" * 5, "GITHUB_REF_NAME": "main"},
            ),
            contextlib.redirect_stderr(err_buf),
        ):
            commit, branch, dirty = history._detect_git_metadata()

        self.assertEqual(commit, "deadbeef" * 5)
        self.assertEqual(branch, "main")
        self.assertIsNone(dirty)
        self.assertTrue(timeouts)
        self.assertTrue(all(t == history.GIT_PROBE_TIMEOUT_S for t in timeouts))
        self.assertIn("timed out", err_buf.getvalue())


class HistoryStoreAndStatsTests(unittest.TestCase):
    def test_jsonl_append_load_deduplicate_and_cap(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            store = Path(tmp) / "history.jsonl"
            for i in range(6):
                history.append_history(store, make_run(f"run-{i}"), max_entries=4)
            loaded = history.load_history(store)
            self.assertEqual([r["run_id"] for r in loaded], ["run-2", "run-3", "run-4", "run-5"])

            # Re-appending existing run_id replaces rather than duplicating.
            updated = make_run("run-4", p50_ms=111.0)
            history.append_history(store, updated, max_entries=4)
            loaded2 = history.load_history(store)
            self.assertEqual(len(loaded2), 4)
            self.assertEqual(loaded2[-1]["run_id"], "run-4")
            self.assertEqual(loaded2[-1]["workloads"][0]["metrics"]["single_image_p50_ms"], 111.0)

    def test_json_array_format_roundtrip(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            store = Path(tmp) / "history.json"
            history.append_history(store, make_run("r1"))
            history.append_history(store, make_run("r2"))
            loaded = history.load_history(store)
            self.assertEqual([r["run_id"] for r in loaded], ["r1", "r2"])

    def test_nearest_rank_percentile_and_baseline_stats(self) -> None:
        values = list(range(1, 21))
        self.assertEqual(history.nearest_rank_percentile(values, 50.0), 10.0)
        self.assertEqual(history.nearest_rank_percentile(values, 95.0), 19.0)
        with self.assertRaises(ValueError):
            history.nearest_rank_percentile([1.0, float("nan")], 50.0)

        stats = history.compute_baseline_stats([100.0, 102.0, 98.0, 101.0, 99.0, 100.0])
        self.assertAlmostEqual(stats["median"], 100.0, places=4)
        self.assertGreater(stats["mad_sigma"], 0.0)
        self.assertGreater(stats["iqr_sigma"], 0.0)
        self.assertGreater(stats["noise_floor_pct"], 0.0)
        self.assertLess(stats["noise_floor_pct"], 3.0)


class RegressionGateTests(unittest.TestCase):
    def test_genuine_regression_caught_and_noise_within_floor_ignored(self) -> None:
        # Noisy runner baseline: ~4% dispersion around 100 ms.
        noisy_baseline = [
            make_run(f"h-{i}", p50_ms=v, p95_ms=v * 1.05, rss_mib=64.0, throughput_img_s=25.0)
            for i, v in enumerate([94.0, 97.0, 100.0, 103.0, 106.0, 96.0, 104.0])
        ]

        # +8% is within max(10%, 3 * noise_floor_pct) -> must NOT trigger false positive.
        within_noise = make_run("cur-ok", p50_ms=108.0, p95_ms=112.0, rss_mib=65.0, throughput_img_s=24.0)
        ev_ok = history.evaluate_against_history(
            within_noise,
            noisy_baseline,
            min_history_runs=5,
            min_threshold_pct=10.0,
            noise_multiplier=3.0,
        )
        self.assertTrue(ev_ok["passed"])
        self.assertEqual(ev_ok["regression_count"], 0)
        p50_comp = next(c for c in ev_ok["comparisons"] if c.get("metric") == "single_image_p50_ms")
        self.assertEqual(p50_comp["status"], "ok")
        self.assertGreater(p50_comp["effective_threshold_pct"], 10.0)

        # +30% latency regression + -25% throughput drop + +30% RSS regression -> must catch all 3!
        regressed = make_run("cur-reg", p50_ms=130.0, p95_ms=136.5, rss_mib=84.0, throughput_img_s=18.5)
        ev_reg = history.evaluate_against_history(
            regressed,
            noisy_baseline,
            min_history_runs=5,
            min_threshold_pct=10.0,
            rss_min_threshold_pct=10.0,
            noise_multiplier=3.0,
        )
        self.assertFalse(ev_reg["passed"])
        regressed_metrics = {r["metric"] for r in ev_reg["regressions"]}
        self.assertIn("single_image_p50_ms", regressed_metrics)
        self.assertIn("single_image_p95_ms", regressed_metrics)
        self.assertIn("peak_rss_mib", regressed_metrics)
        self.assertIn("batch_throughput_img_s", regressed_metrics)

    def test_cpu_model_isolation_prevents_cross_silicon_pollution(self) -> None:
        # 6 runs on Intel Xeon (fast: 80 ms), only 2 runs on AMD EPYC (100 ms).
        hist = [
            make_run(f"xeon-{i}", cpu_model="Intel(R) Xeon(R) 6975P-C", p50_ms=80.0)
            for i in range(6)
        ] + [
            make_run(f"epyc-{i}", cpu_model="AMD EPYC 7763 64-Core Processor", p50_ms=100.0)
            for i in range(2)
        ]
        current = make_run("epyc-cur", cpu_model="AMD EPYC 7763 64-Core Processor", p50_ms=101.0)
        ev = history.evaluate_against_history(current, hist, min_history_runs=5)
        self.assertEqual(ev["matching_history_runs"], 2)
        self.assertEqual(ev["other_cpu_models_in_class"], ["Intel(R) Xeon(R) 6975P-C"])
        self.assertEqual(ev["calibrated_metrics"], 0)
        self.assertGreater(ev["uncalibrated_metrics"], 0)
        self.assertTrue(ev["passed"])

    def test_paired_mode_catches_regression_and_rejects_mismatched_host(self) -> None:
        base = make_run(
            "base",
            p50_ms=100.0,
            p95_ms=102.0,
            samples_ms=[99.0, 100.0, 100.5, 101.0, 102.0],
        )
        head_bad = make_run(
            "head-bad",
            p50_ms=122.0,
            p95_ms=125.0,
            samples_ms=[121.0, 122.0, 122.5, 123.0, 125.0],
        )
        ev_bad = history.evaluate_paired(base, head_bad, min_threshold_pct=10.0)
        self.assertFalse(ev_bad["incomparable_host"])
        self.assertFalse(ev_bad["passed"])
        self.assertGreaterEqual(ev_bad["regression_count"], 2)

        head_other_cpu = make_run("head-other", cpu_model="Intel(R) Xeon(R) 6975P-C", p50_ms=100.0)
        ev_mismatch = history.evaluate_paired(base, head_other_cpu)
        self.assertTrue(ev_mismatch["incomparable_host"])
        self.assertFalse(ev_mismatch["passed"])

    def test_cli_evaluate_report_vs_enforce_exit_codes_and_step_summary(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            hist_path = root / "hist.jsonl"
            for i in range(6):
                history.append_history(hist_path, make_run(f"h-{i}", p50_ms=100.0, p95_ms=105.0))
            reg_path = root / "current.json"
            reg_path.write_text(
                json.dumps(make_run("cur-reg", p50_ms=140.0, p95_ms=145.0)), encoding="utf-8"
            )
            summary_path = root / "summary.md"
            md_path = root / "report.md"

            buf = io.StringIO()
            with contextlib.redirect_stdout(buf):
                rc_report = history.main(
                    [
                        "evaluate",
                        "--run",
                        str(reg_path),
                        "--history",
                        str(hist_path),
                        "--gate-mode",
                        "report",
                        "--markdown",
                        str(md_path),
                        "--step-summary",
                        str(summary_path),
                    ]
                )
            self.assertEqual(rc_report, 0)
            self.assertIn("REGRESSION", md_path.read_text(encoding="utf-8"))
            self.assertIn("REGRESSION", summary_path.read_text(encoding="utf-8"))

            buf2 = io.StringIO()
            with contextlib.redirect_stdout(buf2):
                rc_enforce = history.main(
                    [
                        "evaluate",
                        "--run",
                        str(reg_path),
                        "--history",
                        str(hist_path),
                        "--gate-mode",
                        "enforce",
                        "--append-history",
                    ]
                )
            self.assertEqual(rc_enforce, 1)
            # Current run was appended after evaluation.
            self.assertEqual(len(history.load_history(hist_path)), 7)

            # Paired CLI mode smoke check.
            base_path = root / "base.json"
            base_path.write_text(json.dumps(make_run("base-cli", p50_ms=100.0, p95_ms=105.0)), encoding="utf-8")
            buf3 = io.StringIO()
            with contextlib.redirect_stdout(buf3):
                rc_paired = history.main(
                    [
                        "evaluate",
                        "--paired",
                        "--base",
                        str(base_path),
                        "--run",
                        str(reg_path),
                        "--gate-mode",
                        "enforce",
                    ]
                )
            self.assertEqual(rc_paired, 1)
            self.assertIn("paired", buf3.getvalue())


class UnavailableLabelingAndRenderingTests(unittest.TestCase):
    def test_multi_hardware_markdown_labels_unavailable_and_dev_machine_only(self) -> None:
        local_mac = make_run(
            "local-mac",
            hardware_class="macos-arm64",
            cpu_model="Apple M1 Ultra",
            availability="dev_machine_only",
        )
        md = history.render_multi_hardware_markdown([local_mac])
        self.assertIn("| `macos-arm64` | `dev_machine_only` | `Apple M1 Ultra` |", md)
        self.assertIn("| `linux-arm64-neoverse` | `unavailable` |", md)
        self.assertIn("| `linux-x86_64` | `unavailable` |", md)
        self.assertIn("never inferred from runner names", md)

    def test_dry_run_produces_honest_unavailable_workloads_and_real_isa(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            out_path = Path(tmp) / "dry.json"
            rc = history.main(
                [
                    "run",
                    "--dry-run",
                    "--environment-label",
                    "dev_machine_only",
                    "--output",
                    str(out_path),
                ]
            )
            self.assertEqual(rc, 0)
            data = json.loads(out_path.read_text(encoding="utf-8"))
            self.assertEqual(data["schema_version"], history.SCHEMA_VERSION)
            self.assertEqual(data["availability"], "dry_run")
            self.assertFalse(data["host"]["avx512_inferred_from_runner"])
            for flag in history.CORE_ISA_FLAGS:
                self.assertIn(flag, data["host"]["isa"])
                self.assertIsInstance(data["host"]["isa"][flag], bool)
            self.assertTrue(all(w["status"] == "unavailable" for w in data["workloads"]))

    def test_rss_and_cli_report_parsers(self) -> None:
        linux_stderr = "  Maximum resident set size (kbytes): 51200\n"
        self.assertEqual(history.parse_max_rss_bytes(linux_stderr, is_linux=True), 51200 * 1024)
        mac_stderr = "  52428800  maximum resident set size\n"
        self.assertEqual(history.parse_max_rss_bytes(mac_stderr, is_linux=False), 52428800)

        stdout = (
            "report: open_us=120 decode_us=5400 transform_us=3100 encode_us=22000 "
            "total_us=30620 kernel_level=neon\n"
        )
        parsed = history.parse_cli_report(stdout)
        self.assertEqual(parsed["total_us"], 30620)
        self.assertEqual(parsed["kernel_level"], "neon")


if __name__ == "__main__":
    unittest.main()
