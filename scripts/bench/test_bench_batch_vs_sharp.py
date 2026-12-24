#!/usr/bin/env python3
"""Unit tests for scripts/bench/bench-batch-vs-sharp.py."""

from __future__ import annotations

import argparse
import hashlib
import importlib.util
import json
import tempfile
import unittest
from pathlib import Path
from unittest import mock

MODULE_PATH = Path(__file__).resolve().parent / "bench-batch-vs-sharp.py"
SPEC = importlib.util.spec_from_file_location("bench_batch_vs_sharp", MODULE_PATH)
MOD = importlib.util.module_from_spec(SPEC)
assert SPEC and SPEC.loader
SPEC.loader.exec_module(MOD)


class BatchBenchTests(unittest.TestCase):
    def test_parse_peak_rss_darwin(self) -> None:
        sample = """
        1.23 real         4.56 user         0.12 sys
         134217728  maximum resident set size
        """
        self.assertEqual(MOD.parse_peak_rss_mib(sample, "Darwin"), 128.0)

    def test_parse_peak_rss_linux(self) -> None:
        sample = """
        \tCommand being timed: "echo hi"
        \tMaximum resident set size (kbytes): 262144
        """
        self.assertEqual(MOD.parse_peak_rss_mib(sample, "Linux"), 256.0)

    def test_prepare_builds_both_rust_harnesses_with_the_same_profile(self) -> None:
        args = argparse.Namespace(
            skip_build=False,
            skip_corpus=True,
            include_rust_diy=True,
            ferrisma_features="cli",
        )
        with (
            tempfile.TemporaryDirectory() as tmp,
            mock.patch.object(MOD, "resolve_sharp_node_modules", return_value=Path(tmp)),
            mock.patch.object(MOD.subprocess, "run") as run,
        ):
            args.out_dir = tmp
            MOD.cmd_prepare(args)
        self.assertEqual(run.call_count, 2)
        for call in run.call_args_list:
            env = call.kwargs["env"]
            self.assertEqual(env["CARGO_PROFILE_RELEASE_LTO"], "fat")
            self.assertEqual(env["CARGO_PROFILE_RELEASE_CODEGEN_UNITS"], "1")

    def test_a_custom_target_dir_holds_both_rust_harnesses(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            with mock.patch.dict(MOD.os.environ, {"CARGO_TARGET_DIR": tmp}):
                release = Path(tmp).resolve() / "release"
                self.assertEqual(MOD.rust_diy_binary().parent, release)
                self.assertEqual(MOD.ferrisma_binary().parent.parent, release)

    def test_verify_dimension_parity_ok(self) -> None:
        ref = [
            {"key": "a.webp", "width": 400, "height": 400, "bytes": 1000},
            {"key": "b.webp", "width": 400, "height": 400, "bytes": 1200},
        ]
        cand = [
            {"key": "b.webp", "width": 400, "height": 400, "bytes": 1150},
            {"key": "a.webp", "width": 400, "height": 400, "bytes": 980},
        ]
        self.assertEqual(MOD.verify_dimension_parity(ref, cand), [])

    def test_verify_dimension_parity_detects_mismatch(self) -> None:
        ref = [{"key": "a.webp", "width": 400, "height": 400}]
        cand = [{"key": "a.webp", "width": 400, "height": 399}]
        mismatches = MOD.verify_dimension_parity(ref, cand)
        self.assertEqual(len(mismatches), 1)
        self.assertIn("dimension mismatch", mismatches[0])

    def test_interleaved_order_alternates(self) -> None:
        items = ["ferrisma", "sharp-parity", "sharp-defaults"]
        self.assertEqual(MOD.interleaved_order(items, 0), items)
        self.assertEqual(MOD.interleaved_order(items, 1), list(reversed(items)))
        self.assertEqual(MOD.interleaved_order(items, 2), items)

    def test_aggregate_interleaved_samples(self) -> None:
        base = {
            "tool": "ferrisma",
            "version": "0.2.0",
            "mode": "parity",
            "images": 24,
            "outputs": 24,
            "total_input_mp": 48.0,
            "output_bytes": 500_000,
            "dimensions": [{"key": "a.webp", "width": 400, "height": 400, "bytes": 500_000}],
        }
        samples = [
            {
                **base,
                "median_wall_s": 0.10,
                "item_latency_ms": {"p50": 10.0, "p95": 20.0, "p99": 25.0, "max": 30.0},
                "stage_median_ms": {"open": 0.1, "decode": 2.0, "transform": 2.0, "encode": 6.0},
            },
            {
                **base,
                "median_wall_s": 0.20,
                "item_latency_ms": {"p50": 12.0, "p95": 24.0, "p99": 28.0, "max": 34.0},
                "stage_median_ms": {"open": 0.1, "decode": 4.0, "transform": 3.0, "encode": 8.0},
            },
            {
                **base,
                "median_wall_s": 0.12,
                "item_latency_ms": {"p50": 11.0, "p95": 22.0, "p99": 26.0, "max": 31.0},
                "stage_median_ms": {"open": 0.1, "decode": 3.0, "transform": 2.5, "encode": 7.0},
            },
        ]
        agg = MOD.aggregate_interleaved_samples(
            samples,
            rss_samples=[80.0, 90.0, 82.0],
            loads_before=[1.0, 1.2, 1.1],
            loads_after=[1.1, 1.3, 1.2],
            label="ferrisma (Engine 20t)",
        )
        self.assertEqual(agg["median_wall_s"], 0.12)
        self.assertEqual(agg["images_per_s"], 200.0)
        self.assertEqual(agg["input_mp_per_s"], 400.0)
        self.assertEqual(agg["peak_rss_mib"], 82.0)
        self.assertEqual(agg["item_latency_ms"]["p50"], 11.0)
        self.assertEqual(agg["stage_median_ms"]["decode"], 3.0)

    def test_load_verified_external_photos_checks_sha256(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            good_bytes = b"fake-jpeg-good"
            bad_bytes = b"fake-jpeg-corrupt"
            (root / "good.jpg").write_bytes(good_bytes)
            (root / "bad.jpg").write_bytes(bad_bytes)
            manifest = root / "manifest.json"
            manifest.write_text(
                json.dumps(
                    {
                        "schema": 1,
                        "images": [
                            {
                                "id": "good-24mp",
                                "filename": "good.jpg",
                                "sha256": hashlib.sha256(good_bytes).hexdigest(),
                            },
                            {
                                "id": "bad-42mp",
                                "filename": "bad.jpg",
                                "sha256": "0" * 64,
                            },
                        ],
                    }
                ),
                encoding="utf-8",
            )
            found = MOD.load_verified_external_photos(manifest, root)
            self.assertEqual(len(found), 1)
            self.assertEqual(found[0][0], "good-24mp")

    def test_format_summary_markdown(self) -> None:
        payload = {
            "timestamp_utc": "2026-12-17T16:00:00Z",
            "execution_order": "interleaved",
            "host": {
                "platform": "macOS-arm64",
                "machine": "arm64",
                "cpu_count": 20,
            },
            "io": "memory",
            "reps": 3,
            "warmup": 1,
            "versions": {
                "ferrisma": "0.2.0",
                "sharp": "0.35.6",
                "libvips": "8.18.8",
                "aom": "3.15.3",
                "webp": "1.6.0",
            },
            "scenarios": {
                "thumb-webp": {
                    "images": 24,
                    "outputs": 24,
                    "total_input_mp": 42.5,
                    "runs": [
                        {
                            "label": "ferrisma (Engine 20t)",
                            "mode": "parity",
                            "median_wall_s": 0.12,
                            "images_per_s": 200.0,
                            "outputs_per_s": 200.0,
                            "input_mp_per_s": 354.2,
                            "item_latency_ms": {"p50": 15.0, "p95": 40.0},
                            "output_bytes": 1024 * 1024,
                            "peak_rss_mib": 120.5,
                            "load_before": 2.0,
                            "load_after": 2.5,
                            "dimension_mismatches": [],
                            "peak_managed_bytes": 32 * 1024 * 1024,
                            "stage_median_ms": {
                                "open": 0.2,
                                "decode": 4.0,
                                "transform": 3.0,
                                "encode": 8.0,
                            },
                        },
                        {
                            "label": "sharp tuned 20x1",
                            "mode": "parity",
                            "median_wall_s": 0.24,
                            "images_per_s": 100.0,
                            "outputs_per_s": 100.0,
                            "input_mp_per_s": 177.1,
                            "item_latency_ms": {"p50": 30.0, "p95": 80.0},
                            "output_bytes": 1024 * 1024,
                            "peak_rss_mib": 240.0,
                            "load_before": 2.5,
                            "load_after": 3.0,
                            "dimension_mismatches": [],
                        },
                    ],
                }
            },
        }
        md = MOD.format_summary_markdown(payload)
        self.assertIn("## Scenario: `thumb-webp`", md)
        self.assertIn("`interleaved`", md)
        self.assertIn("2.00x wall", md)
        self.assertIn("OK", md)

    def test_resolve_scenario_input_dir(self) -> None:
        out_dir = Path("/tmp/bench-out")
        self.assertEqual(
            MOD.resolve_scenario_input_dir("thumb-webp", out_dir),
            out_dir / "corpus" / "mixed",
        )
        self.assertEqual(
            MOD.resolve_scenario_input_dir("responsive-fanout", out_dir),
            out_dir / "corpus" / "photos",
        )
        self.assertEqual(
            MOD.resolve_scenario_input_dir(
                "thumb-webp",
                out_dir,
                input_dir="/tmp/assets/batch/mixed",
                fanout_input_dir="/tmp/assets/batch/high-mp",
            ),
            Path("/tmp/assets/batch/mixed").resolve(),
        )
        self.assertEqual(
            MOD.resolve_scenario_input_dir(
                "responsive-fanout",
                out_dir,
                input_dir="/tmp/assets/batch/mixed",
                fanout_input_dir="/tmp/assets/batch/high-mp",
            ),
            Path("/tmp/assets/batch/high-mp").resolve(),
        )
        self.assertEqual(
            MOD.resolve_scenario_input_dir(
                "responsive-fanout",
                out_dir,
                input_dir="/tmp/assets/batch/mixed",
            ),
            Path("/tmp/assets/batch/mixed").resolve(),
        )

    def test_centered_cover_crop_and_quality_markdown(self) -> None:
        self.assertEqual(MOD.centered_cover_crop(1248, 832, 400, 400), (208, 0, 832, 832))
        self.assertEqual(MOD.centered_cover_crop(832, 1248, 400, 400), (0, 208, 832, 832))
        self.assertEqual(MOD.centered_cover_crop(1024, 1024, 400, 400), (0, 0, 1024, 1024))
        md = MOD.format_quality_markdown(
            {
                "timestamp_utc": "2026-12-20T22:00:00Z",
                "scored_images": 10,
                "skipped_images": 2,
                "scenarios": {
                    "thumb-webp": {
                        "images": 10,
                        "candidates": [
                            {
                                "label": "ferrisma (parity)",
                                "total_bytes": 256 * 1024,
                                "median_ssimulacra2": 79.45,
                                "mean_ssimulacra2": 78.12,
                                "median_butteraugli_max": 2.345,
                                "median_butteraugli_3norm": 1.123,
                            }
                        ],
                    }
                },
            }
        )
        self.assertIn("SSIMULACRA2", md)
        self.assertIn("79.45", md)
        self.assertIn("2.345", md)

    def test_build_candidates_includes_optional_alternatives(self) -> None:
        from types import SimpleNamespace

        args = SimpleNamespace(
            io="memory",
            threads=4,
            webp_quality=80.0,
            webp_method=4,
            ferrisma_avif_quality=60,
            ferrisma_avif_speed=6,
            sharp_avif_quality=50,
            sharp_avif_effort=4,
            avif_chroma="420",
            keep_outputs=False,
            include_node=True,
            include_napi_rs_image=True,
            include_rust_diy=True,
            include_magick_wasm=True,
        )
        cands = MOD.build_candidates_for_scenario(
            "thumb-webp",
            Path("/tmp/in"),
            Path("/tmp/out"),
            args,
            Path("/tmp/batch_bench"),
            {"NODE_PATH": "/tmp/nm"},
            4,
            ["parity", "defaults"],
            80,
        )
        tools = [c["tool"] for c in cands]
        self.assertIn("ferrisma", tools)
        self.assertIn("ferrisma-node", tools)
        self.assertIn("sharp", tools)
        self.assertIn("napi-rs-image", tools)
        self.assertIn("rust-diy", tools)
        self.assertIn("magick-wasm", tools)


if __name__ == "__main__":
    unittest.main()
