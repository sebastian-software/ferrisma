"""Contract tests for the existing comparator; no encoders or timing runs."""
import importlib.util
import json
from pathlib import Path
import shlex
import tempfile
import unittest
from unittest.mock import patch
import os
import subprocess
import sys

spec = importlib.util.spec_from_file_location("compare_sharp", Path(__file__).with_name("compare-sharp.py"))
bench = importlib.util.module_from_spec(spec)
spec.loader.exec_module(bench)


class ComparisonContract(unittest.TestCase):
    def test_hyperfine_p95_uses_nearest_rank_and_preserves_arguments(self):
        with tempfile.TemporaryDirectory() as tmp:
            output = Path(tmp) / "raw.json"
            command = ["encoder", "a file's name.jpg"]

            def fake_run(args, env=None):
                self.assertEqual(shlex.split(args[-1]), command)
                output.write_text(json.dumps({"results": [{"times": list(range(1, 21)), "user": 1, "system": 2}]}))

            with patch.object(bench, "run", side_effect=fake_run):
                result = bench.hyperfine(command, {}, "20", output)
            self.assertEqual(result["median_s"], 10.5)
            self.assertEqual(result["p95_s"], 19)

    def test_timing_rejects_incomplete_and_stale_matching(self):
        with tempfile.TemporaryDirectory() as tmp:
            out = Path(tmp)
            provenance = out / "match-provenance.json"
            provenance.write_text('{"status":"incomplete"}')
            with self.assertRaisesRegex(ValueError, "incomplete"):
                bench.timing(out)
            provenance.write_text(json.dumps({"status": "complete", "fingerprint": {"old": True}}))
            with patch.object(bench, "match_fingerprint", return_value={"new": True}):
                with self.assertRaisesRegex(ValueError, "no longer matches"):
                    bench.timing(out)

    def test_matching_rejects_missing_and_unbracketed_lanes(self):
        image = ("dog", "dog.jpg", "--use-rendered-icc", "ignore", 1600, 2133, 6)
        configs = [("ferrisma", "ferrisma-all-444", 0, "444")]
        with patch.object(bench, "IMAGES", [image]), patch.object(bench, "CONFIGS", configs):
            with self.assertRaisesRegex(ValueError, "missing quality match"):
                bench.validate_matched({})
            key = ("dog", "A", "ferrisma-all-444")
            with self.assertRaisesRegex(ValueError, "not bracketed"):
                bench.validate_matched({key: {"status": "unreachable"}})
            row = {"status": "ok", "target_score": "70", "score_below": "69", "score_above": "71", "score_nearest": "71"}
            bench.validate_matched({key: row})
            for field in ("target_score", "score_below", "score_above", "score_nearest"):
                with self.assertRaisesRegex(ValueError, "non-finite"):
                    bench.validate_matched({key: {**row, field: "nan"}})

    def test_final_fingerprint_rejects_changed_inputs(self):
        with tempfile.TemporaryDirectory() as tmp:
            out = Path(tmp)
            (out / "matched.tsv").write_text("match")
            matching = {"status": "complete", "fingerprint": {"before": 1},
                        "matched_sha256": bench.sha256(out / "matched.tsv")}
            with patch.object(bench, "match_fingerprint", return_value={"before": 1}):
                bench.require_current_match(out, matching)
            with patch.object(bench, "match_fingerprint", return_value={"after": 2}):
                with self.assertRaisesRegex(ValueError, "no longer matches"):
                    bench.require_current_match(out, matching)

    def test_output_must_be_repeatable_and_near_shared_target(self):
        row = {"target_score": "70", "score_nearest": "70.4"}
        self.assertAlmostEqual(bench.validate_output_score(row, 70.4), 0.4)
        with self.assertRaisesRegex(ValueError, "matching pass"):
            bench.validate_output_score(row, 70.6)
        with self.assertRaisesRegex(ValueError, "more than 0.5"):
            bench.validate_output_score({"target_score": "70", "score_nearest": "71"}, 71.0)
        with self.assertRaisesRegex(ValueError, "non-finite"):
            bench.validate_output_score(row, float("nan"))

    def test_incomplete_timing_never_marks_provenance_complete(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            provenance_path = root / "time-provenance.json"
            provenance_path.write_text('{"status":"incomplete"}')
            data = root / "time.csv"
            data.write_text("header\nrow\n")
            with self.assertRaisesRegex(ValueError, "every expected lane"):
                bench.write_timing_provenance(provenance_path, {}, data, 2, 1)
            self.assertEqual(json.loads(provenance_path.read_text())["status"], "incomplete")
            bench.write_timing_provenance(provenance_path, {}, data, 1, 1)
            result = json.loads(provenance_path.read_text())
            self.assertEqual(result["status"], "complete")
            self.assertEqual(result["csv_sha256"], bench.sha256(data))

    def test_nonfinite_scores_and_timing_samples_fail(self):
        with patch.object(bench, "run", return_value="out.avif\t42\tnan\n"):
            with self.assertRaisesRegex(ValueError, "non-finite"):
                bench.score("ref", ["out.avif"])
        with tempfile.TemporaryDirectory() as tmp:
            output = Path(tmp) / "raw.json"
            def fake_run(args, env=None):
                output.write_text(json.dumps({"results": [{"times": [float("nan")], "user": 1, "system": 2}]}))
            with patch.object(bench, "run", side_effect=fake_run):
                with self.assertRaisesRegex(ValueError, "wall-time"):
                    bench.hyperfine(["encoder"], {}, "1", output)

    def test_large_crop_matches_both_commands_and_keeps_full_source(self):
        image = ("beach-24", "beach.jpg", "--use-rendered-icc", "ignore", 1600, 1067, 1)
        ferrisma = bench.config_cmd("ferrisma", 0, "444", image, Path("corpus"), 80, "out.avif")
        sharp = bench.config_cmd("sharp", 0, "444", image, Path("corpus"), 50, "out.avif")
        self.assertIn("--crop=1752,1168,6000,4000", ferrisma)
        self.assertIn("crop=1752,1168,6000,4000", sharp)
        self.assertIn(Path("corpus/beach.jpg"), ferrisma)
        self.assertIn("--budget-mb=2048", ferrisma)

    def test_independent_photo_preparation_checks_source_and_copy(self):
        image = ("deer", "deer.jpg", "--use-rendered-icc", "ignore", 1600, 1067, 1)
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            source, corpus, refs = root / "source", root / "corpus", root / "refs"
            for path in (source, corpus, refs):
                path.mkdir()
            (source / "ferrisma-deer.jpg").write_bytes(b"photo")
            checks = []
            commands = []
            def verify(path, image_id, manifest):
                checks.append((path, image_id, manifest))
            def fake_run(args, env=None, capture=True):
                commands.append(args)
                return ""
            with (patch.object(bench, "IMAGE_SET", "deer"), patch.object(bench, "IMAGES", [image]),
                  patch.object(bench, "verify_corpus_file", side_effect=verify),
                  patch.object(bench, "run", side_effect=fake_run),
                  patch.dict(os.environ, {"COMPARE_LARGE_CORPUS": str(source), "BENCH_SHARP_NODE_MODULES": "test"})):
                bench.prepare_large(corpus, refs)
            self.assertEqual((corpus / "deer.jpg").read_bytes(), b"photo")
            self.assertEqual(checks, [(source / "ferrisma-deer.jpg", "deer", "corpus-photos.json"),
                                      (corpus / "deer.jpg", "deer", "corpus-photos.json")])
            self.assertTrue(any(f"{corpus / 'deer.jpg'}#1" in command for command in commands))
            cmd = bench.config_cmd("ferrisma", 1, "444", image, corpus, 80, "out.avif")
            self.assertIn("--budget-mb=2048", cmd)
            self.assertFalse(any(str(arg).startswith("--crop=") for arg in cmd))

    def test_elcito_selection_uses_explicit_srgb_assumption(self):
        script = ("import runpy; x=runpy.run_path('scripts/bench/compare-sharp.py'); "
                  "print(x['IMAGES'][0][2])")
        env = {**os.environ, "COMPARE_IMAGE_SET": "elcito"}
        output = subprocess.check_output([sys.executable, "-I", "-c", script], env=env,
                                         cwd=bench.REPO, text=True)
        self.assertEqual(output.strip(), "--assume-srgb")

    def test_encoder_speed_is_explicit_and_sweep_overrides_it_once(self):
        image = ("dog", "dog.jpg", "--use-rendered-icc", "ignore", 1600, 2133, 6)
        cmd = bench.sweep_cmd(image, Path("corpus"), "ferrisma", 8, 80, "out.avif")
        self.assertEqual([str(x) for x in cmd if str(x).startswith("--avif-speed=")], ["--avif-speed=8"])

    def test_relative_target_is_resolved_against_the_comparison_checkout(self):
        with tempfile.TemporaryDirectory() as tmp:
            repo = Path(tmp) / "repo"
            self.assertEqual(bench.resolve_target("other-target", repo), (repo / "other-target").resolve())
            self.assertEqual(bench.resolve_target(Path(tmp) / "shared-target", repo), (Path(tmp) / "shared-target").resolve())

    def test_ferrisma_uses_its_only_avif_encoder(self):
        image = ("dog", "dog.jpg", "--use-rendered-icc", "ignore", 1600, 2133, 6)
        cmd = bench.config_cmd("ferrisma", 0, "444", image, Path("corpus"), 80, "out.avif")
        self.assertFalse(any(str(arg).startswith("--avif-encoder") for arg in cmd))
        self.assertIn("--avif-quality=80", cmd)
        self.assertIn("--avif-speed=6", cmd)

    def test_retired_encoder_phases_refuse_with_the_record(self):
        with tempfile.TemporaryDirectory() as tmp:
            for phase in ("encoder-match", "encoder-check", "encoder-time"):
                result = subprocess.run([sys.executable, "-I", str(Path(__file__).resolve().with_name("compare-sharp.py")),
                                         phase, str(Path(tmp) / "out")], capture_output=True, text=True)
                self.assertNotEqual(result.returncode, 0)
                self.assertIn("retired", result.stderr)
                self.assertIn("docs/benchmarks/encoder-adoption.md", result.stderr)
                self.assertFalse((Path(tmp) / "out").exists())

    def test_score_both_parses_ssimulacra2_and_butteraugli_and_rejects_bad_values(self):
        with patch.object(bench, "run", return_value="a.avif\t1234\t75.125\t1.4321\t0.6543\n"):
            rows = bench.score_both("ref", ["a.avif"])
            self.assertEqual(rows, [("a.avif", 1234, 75.125, 1.4321, 0.6543)])
        for bad in ("a.avif\t1234\t75.0\tnan\t0.5\n", "a.avif\t1234\t75.0\t-0.1\t0.5\n", "a.avif\t1234\t75.0\n"):
            with patch.object(bench, "run", return_value=bad):
                with self.assertRaises(ValueError):
                    bench.score_both("ref", ["a.avif"])

    def test_non_srgb_icc_policy_refuses_ignore_profile_workaround(self):
        with self.assertRaisesRegex(ValueError, "refusing icc=ignore"):
            bench.validate_icc_policy("non-srgb-icc", "sharp", "ignore")
        with self.assertRaisesRegex(ValueError, "refusing icc=ignore"):
            bench.validate_icc_policy("non-srgb-icc", "vips", "ignore")
        with self.assertRaisesRegex(ValueError, "--use-rendered-icc"):
            bench.validate_icc_policy("non-srgb-icc", "ferrisma", "--assume-srgb")
        # Valid non-sRGB ICC handling passes:
        bench.validate_icc_policy("non-srgb-icc", "sharp", "convert-two-step")
        bench.validate_icc_policy("non-srgb-icc", "vips", "convert")
        bench.validate_icc_policy("non-srgb-icc", "ferrisma", "--use-rendered-icc")
        # Verified sRGB ICC profile still permits historical Sharp ignore workaround:
        bench.validate_icc_policy("srgb-icc", "sharp", "ignore")

    def test_vips_and_avifenc_commands_carry_geometry_crop_and_icc(self):
        image = ("beach-24", "beach.jpg", "--use-rendered-icc", "ignore", 1600, 1067, 1)
        vips = bench.config_cmd("vips", 1, "420", image, Path("corpus"), 55, "out.avif")
        self.assertEqual(vips[0], bench.VIPS_AVIF)
        self.assertIn("quality=55", vips)
        self.assertIn("threads=1", vips)
        self.assertIn("chroma=420", vips)
        self.assertIn("crop=1752,1168,6000,4000", vips)
        avifenc = bench.config_cmd("avifenc", 0, "444", image, Path("corpus"), 80, "out.avif")
        self.assertEqual(avifenc[0], bench.AVIFENC_REF)
        self.assertIn("quality=80", avifenc)
        self.assertIn("icc=convert", avifenc)
        self.assertIn("crop=1752,1168,6000,4000", avifenc)

    def test_collect_cell_outcomes_retains_rejected_and_unavailable_cells_without_widening(self):
        image = ("dog", "dog.jpg", "--use-rendered-icc", "ignore", 1600, 2133, 6)
        configs = [
            ("ferrisma", "ferrisma-all-444", 0, "444"),
            ("ferrisma", "ferrisma-all-420", 0, "420"),
            ("sharp", "sharp-all-444", 0, "444"),
            ("vips", "vips-all-444", 0, "444"),
        ]
        matched = {
            ("dog", "A", "ferrisma-all-444"): {
                "status": "ok", "target_score": "75.0", "score_below": "74.5",
                "score_above": "75.2", "score_nearest": "75.2", "q_nearest": "80",
            },
            ("dog", "A", "ferrisma-all-420"): {
                "status": "unreachable", "target_score": "75.0", "score_below": "71.0",
                "score_above": "-", "score_nearest": "71.0", "q_nearest": "95",
            },
            ("dog", "A", "sharp-all-444"): {
                "status": "ok", "target_score": "75.0", "score_below": "74.0",
                "score_above": "76.2", "score_nearest": "76.2", "q_nearest": "62",
            },
        }
        tools = {
            "ferrisma": {"available": True},
            "sharp": {"available": True},
            "vips": {"available": False, "reason": "vips CLI not found on PATH"},
        }
        with patch.object(bench, "IMAGES", [image]), patch.object(bench, "CONFIGS", configs):
            valid, retained = bench.collect_cell_outcomes(matched, tools)
        self.assertEqual([v[2] for v in valid], ["ferrisma-all-444"])
        by_cfg = {c["config"]: c for c in retained}
        self.assertEqual(by_cfg["ferrisma-all-420"]["status"], "unreachable")
        self.assertEqual(by_cfg["sharp-all-444"]["status"], "rejected")
        self.assertIn("tolerance not widened", by_cfg["sharp-all-444"]["reason"])
        self.assertEqual(by_cfg["vips-all-444"]["status"], "unavailable")

    def test_image_meta_separates_scene_input_and_crop_identities(self):
        beach = bench.IMAGE_META["beach"]
        crop24 = bench.IMAGE_META["beach-24"]
        crop48 = bench.IMAGE_META["beach-48"]
        self.assertEqual(beach["scene_id"], crop24["scene_id"])
        self.assertEqual(beach["input_id"], crop48["input_id"])
        self.assertEqual(beach["crop_id"], "full")
        self.assertTrue(beach["independent_input_photo"])
        for crop in (crop24, crop48):
            self.assertNotEqual(crop["crop_id"], "full")
            self.assertFalse(crop["independent_input_photo"])
            self.assertTrue(crop["derived_from_full_input"])
            self.assertFalse(crop["proves_partial_decode"])

    def test_shell_comparators_refuse_ignore_icc_on_non_srgb_input(self):
        for script in (bench.VIPS_AVIF, bench.AVIFENC_REF):
            res = subprocess.run(
                [str(script), "in.jpg", "out.avif", "100", "100", "icc=ignore", "non_srgb_icc=1"],
                capture_output=True, text=True,
            )
            self.assertEqual(res.returncode, 2)
            self.assertIn("refusing icc=ignore", res.stderr)


if __name__ == "__main__":
    unittest.main()
