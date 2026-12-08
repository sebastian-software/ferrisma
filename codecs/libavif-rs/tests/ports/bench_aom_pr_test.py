"""Unit tests for the paired AOM PR benchmark tool (issue #132, ADR 0059)."""
from __future__ import annotations

import json
import math
from pathlib import Path
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / 'tools'))
import bench_aom_pr as bench


class PairingLogicTest(unittest.TestCase):
    def test_abba_alternates_order_per_round(self):
        orders = [bench.pair_order(i, 'abba') for i in range(6)]
        self.assertEqual(
            orders,
            [
                ('base', 'head'),
                ('head', 'base'),
                ('base', 'head'),
                ('head', 'base'),
                ('base', 'head'),
                ('head', 'base'),
            ],
        )

    def test_abab_keeps_fixed_order(self):
        orders = [bench.pair_order(i, 'abab') for i in range(4)]
        self.assertEqual(orders, [('base', 'head')] * 4)

    def test_invalid_schedule_or_round_raises(self):
        with self.assertRaises(ValueError):
            bench.pair_order(0, 'baba')
        with self.assertRaises(ValueError):
            bench.pair_order(-1, 'abba')

    def test_run_paired_benchmark_executes_interleaved_abba_and_warmups(self):
        calls: list[tuple[str, str]] = []
        base_bin = Path('/fake/base')
        head_bin = Path('/fake/head')

        def fake_runner(binary: Path, image: Path, output: Path, settings: dict):
            side = 'base' if binary == base_bin else 'head'
            calls.append((side, image.stem))
            # Head is 5% faster than base on every call.
            ms = 100.0 if side == 'base' else 95.0
            return ms, 12345, 'simd(neon)'

        cases = [
            ('img-a', {'speed': 6, 'depth': 8, 'yuv444': False, 'quality': 56, 'threads': 1, 'alpha': False}, 'img-a case'),
            ('img-b', {'speed': 6, 'depth': 10, 'yuv444': False, 'quality': 56, 'threads': 1, 'alpha': False}, 'img-b case'),
        ]
        images = {'img-a': Path('/fake/img-a.bmp'), 'img-b': Path('/fake/img-b.bmp')}

        with tempfile.TemporaryDirectory() as tmp:
            summaries, agg = bench.run_paired_benchmark(
                base_binary=base_bin,
                head_binary=head_bin,
                cases=cases,
                images=images,
                work_dir=Path(tmp),
                rounds=3,
                warmups=1,
                schedule='abba',
                threshold_pct=2.0,
                self_noise=False,
                runner=fake_runner,
                progress=False,
            )

        # Warm-up (first case only): base, head
        # Round 0 (AB): img-a base, img-a head, img-b base, img-b head
        # Round 1 (BA): img-a head, img-a base, img-b head, img-b base
        # Round 2 (AB): img-a base, img-a head, img-b base, img-b head
        self.assertEqual(
            calls,
            [
                ('base', 'img-a'), ('head', 'img-a'),
                ('base', 'img-a'), ('head', 'img-a'), ('base', 'img-b'), ('head', 'img-b'),
                ('head', 'img-a'), ('base', 'img-a'), ('head', 'img-b'), ('base', 'img-b'),
                ('base', 'img-a'), ('head', 'img-a'), ('base', 'img-b'), ('head', 'img-b'),
            ],
        )
        self.assertEqual(len(summaries), 2)
        self.assertAlmostEqual(agg['paired_median_delta_pct'], -5.0, places=3)
        self.assertAlmostEqual(agg['paired_ratio'], 0.95, places=6)
        self.assertEqual(agg['verdict'], 'improvement')
        self.assertEqual(agg['bytes_matched_cases'], 2)
        self.assertEqual(agg['rtcd_matched_cases'], 2)

    def test_non_deterministic_output_size_fails_fast(self):
        counter = {'n': 0}

        def flaky_runner(binary: Path, image: Path, output: Path, settings: dict):
            counter['n'] += 1
            return 50.0, 1000 + counter['n'], 'simd(avx2)'

        cases = [('img-a', {'speed': 6}, 'img-a case')]
        images = {'img-a': Path('/fake/img-a.bmp')}
        with tempfile.TemporaryDirectory() as tmp:
            with self.assertRaises(SystemExit):
                bench.run_paired_benchmark(
                    base_binary=Path('/fake/base'),
                    head_binary=Path('/fake/head'),
                    cases=cases,
                    images=images,
                    work_dir=Path(tmp),
                    rounds=2,
                    warmups=0,
                    schedule='abba',
                    threshold_pct=2.0,
                    self_noise=False,
                    runner=flaky_runner,
                    progress=False,
                )


class StatisticsTest(unittest.TestCase):
    def test_percentile_iqr_and_mad(self):
        vals = [1.0, 2.0, 3.0, 4.0, 5.0]
        self.assertAlmostEqual(bench.percentile(vals, 0.0), 1.0)
        self.assertAlmostEqual(bench.percentile(vals, 25.0), 2.0)
        self.assertAlmostEqual(bench.percentile(vals, 50.0), 3.0)
        self.assertAlmostEqual(bench.percentile(vals, 75.0), 4.0)
        self.assertAlmostEqual(bench.percentile(vals, 100.0), 5.0)
        self.assertAlmostEqual(bench.iqr(vals), 2.0)
        self.assertAlmostEqual(bench.mad(vals), 1.0)
        # robust_noise_pct = max(IQR/2, 1.4826 * MAD) = max(1.0, 1.4826) = 1.4826
        self.assertAlmostEqual(bench.robust_noise_pct(vals), 1.4826, places=6)

    def test_paired_analysis_cancels_runner_load_drift(self):
        # Simulate a runner slowing down by 25% across 5 rounds while head is
        # consistently +3.0% slower than base inside each paired trial.
        drift = [1.00, 1.06, 1.12, 1.18, 1.25]
        base_ms = [200.0 * d for d in drift]
        head_ms = [206.0 * d for d in drift]
        case = bench.summarize_case(
            case_label='weld-1024x684 speed=6',
            image='weld-1024x684',
            settings={'speed': 6},
            base_ms=base_ms,
            head_ms=head_ms,
            bytes_base=50000,
            bytes_head=50000,
            rtcd_base='simd(avx2)',
            rtcd_head='simd(avx2)',
            threshold_pct=2.0,
        )
        orders = [bench.pair_order(i, 'abba') for i in range(5)]
        agg = bench.summarize_aggregate([case], orders, threshold_pct=2.0, self_noise=False)

        self.assertAlmostEqual(agg['paired_median_delta_pct'], 3.0, places=3)
        self.assertAlmostEqual(agg['paired_ratio'], 1.03, places=6)
        self.assertAlmostEqual(agg['paired_delta_iqr_pct'], 0.0, places=3)
        self.assertAlmostEqual(agg['noise_floor_pct'], 0.0, places=3)
        # Unpaired total IQR still reflects the large runner drift (~10.7%).
        self.assertGreater(agg['unpaired_base_iqr_pct'], 10.0)
        self.assertEqual(agg['verdict'], 'regression')
        self.assertTrue(agg['exceeds_threshold'])
        self.assertTrue(agg['signal_above_noise'])

    def test_geomean_and_aggregate_differ_appropriately_with_case_weights(self):
        # Case 1 dominates runtime (1000 ms) and is neutral (0%).
        # Case 2 is small (10 ms) and 20% faster.
        c1 = bench.summarize_case(
            case_label='heavy',
            image='weld-4096x2736',
            settings={},
            base_ms=[1000.0, 1000.0, 1000.0],
            head_ms=[1000.0, 1000.0, 1000.0],
            bytes_base=100,
            bytes_head=100,
            rtcd_base='simd(neon)',
            rtcd_head='simd(neon)',
        )
        c2 = bench.summarize_case(
            case_label='light',
            image='paris-403x302',
            settings={},
            base_ms=[10.0, 10.0, 10.0],
            head_ms=[8.0, 8.0, 8.0],
            bytes_base=200,
            bytes_head=200,
            rtcd_base='simd(neon)',
            rtcd_head='simd(neon)',
        )
        agg = bench.summarize_aggregate(
            [c1, c2],
            [bench.pair_order(i, 'abba') for i in range(3)],
            threshold_pct=2.0,
        )
        # Total time: 1010 -> 1008 (-0.198%), within +/-2%.
        self.assertAlmostEqual(agg['paired_median_delta_pct'], -0.198, places=3)
        self.assertEqual(agg['verdict'], 'within_threshold')
        # Geomean of 1.0 and 0.8 = sqrt(0.8) ~= 0.894427 (-10.557%).
        self.assertAlmostEqual(agg['geomean_case_ratio'], math.sqrt(0.8), places=5)
        self.assertEqual(agg['cases_faster_over_threshold'], 1)
        self.assertEqual(agg['cases_slower_over_threshold'], 0)

    def test_threshold_and_self_noise_classification(self):
        self.assertEqual(bench.classify_delta(2.01, 2.0), 'regression')
        self.assertEqual(bench.classify_delta(-2.01, 2.0), 'improvement')
        self.assertEqual(bench.classify_delta(2.0, 2.0), 'within_threshold')
        self.assertEqual(bench.classify_delta(-1.99, 2.0), 'within_threshold')

        self.assertEqual(
            bench.classify_delta(0.2, 2.0, self_noise=True, noise_floor_pct=0.4, max_abs_pct=0.7),
            'noise_below_threshold',
        )
        self.assertEqual(
            bench.classify_delta(0.2, 2.0, self_noise=True, noise_floor_pct=0.4, max_abs_pct=2.5),
            'noise_marginal',
        )
        self.assertEqual(
            bench.classify_delta(0.2, 2.0, self_noise=True, noise_floor_pct=2.1, max_abs_pct=2.5),
            'noise_exceeds_threshold',
        )
        self.assertEqual(
            bench.classify_delta(2.3, 2.0, self_noise=True, noise_floor_pct=0.3, max_abs_pct=2.3),
            'noise_exceeds_threshold',
        )


class RenderingAndSelectionTest(unittest.TestCase):
    def _sample_report(self, *, mode: str = 'compare', count: int = 12, mismatch: bool = False) -> dict:
        cases = []
        for idx in range(count):
            delta = (idx - count / 2) * 0.5
            base = [100.0, 101.0, 99.0]
            head = [b * (1.0 + delta / 100.0) for b in base]
            cases.append(
                bench.summarize_case(
                    case_label=f'img-{idx:02d} speed=6 depth=10',
                    image=f'img-{idx:02d}',
                    settings={'speed': 6, 'depth': 10},
                    base_ms=base,
                    head_ms=head,
                    bytes_base=5000 + idx,
                    bytes_head=(5001 + idx) if (mismatch and idx == 0) else (5000 + idx),
                    rtcd_base='simd(avx2)',
                    rtcd_head='c' if (mismatch and idx == 1) else 'simd(avx2)',
                    threshold_pct=2.0,
                    self_noise=(mode == 'self-noise'),
                )
            )
        orders = [bench.pair_order(i, 'abba') for i in range(3)]
        agg = bench.summarize_aggregate(cases, orders, threshold_pct=2.0, self_noise=(mode == 'self-noise'))
        return {
            'schema_version': bench.SCHEMA_VERSION,
            'check': 'Paired end-to-end Rust AOM golden-corpus benchmark (ADR 0059)',
            'mode': mode,
            'threshold_pct': 2.0,
            'schedule': 'abba',
            'rounds': 3,
            'warmups': 1,
            'warmup_all': False,
            'corpus_scope': 'filtered',
            'case_count': count,
            'total_golden_cases': 68,
            'elapsed_seconds': 12.34,
            'host': {
                'cpu': 'AMD EPYC 9V74',
                'cores': 4,
                'system': 'Linux',
                'machine': 'x86_64',
                'platform': 'Linux-6.8-x86_64',
                'rustc': 'rustc 1.100.0-nightly',
                'load_before': '0.10 0.15 0.12',
                'load_after': '0.80 0.40 0.25',
                'evidence': 'local',
            },
            'base': {'label': 'main', 'ref': 'main', 'sha': 'abcdef1234567890', 'binary': '/tmp/base'},
            'head': {'label': 'PR', 'ref': 'WORKTREE', 'sha': '1234567890abcdef', 'binary': '/tmp/head'},
            'aggregate': agg,
            'cases': cases,
        }

    def test_render_markdown_compare_and_json_roundtrip(self):
        report = self._sample_report(mode='compare', count=12, mismatch=True)
        encoded = json.dumps(report)
        decoded = json.loads(encoded)
        self.assertEqual(decoded['schema_version'], bench.SCHEMA_VERSION)
        self.assertEqual(decoded['aggregate']['bytes_mismatched_cases'], 1)
        self.assertEqual(decoded['aggregate']['rtcd_mismatched_cases'], 1)

        md = bench.render_markdown(decoded, top_n=5)
        self.assertIn('## AOM Golden Corpus Paired Benchmark (PR vs main)', md)
        self.assertIn('AMD EPYC 9V74', md)
        self.assertIn('### Per-Round Paired Totals', md)
        self.assertIn('`base->head`', md)
        self.assertIn('`head->base`', md)
        self.assertIn('### Largest Per-Case Deltas (Top 5 by |Δ|)', md)
        self.assertIn('<details><summary>All 12 golden corpus cases</summary>', md)
        self.assertIn('changed AVIF output byte length', md)
        self.assertIn('different RTCD selections', md)
        self.assertIn('ADR-0041 section 6', md)

    def test_render_markdown_self_noise(self):
        report = self._sample_report(mode='self-noise', count=3, mismatch=False)
        md = bench.render_markdown(report, top_n=10)
        self.assertIn('## AOM Golden Corpus Paired Self-Noise Calibration (A vs A)', md)
        self.assertNotIn('<details>', md)
        self.assertIn('### Per-Case Results', md)

    def test_select_cases_filters_and_limit(self):
        sample = [
            ('weld-1024x684', {'speed': 6, 'depth': 8, 'yuv444': False, 'quality': 56, 'threads': 1, 'alpha': False}),
            ('abc-512x256', {'speed': 6, 'depth': 10, 'yuv444': True, 'quality': 60, 'threads': 1, 'alpha': True}),
            ('paris-403x302', {'speed': 0, 'depth': 8, 'yuv444': True, 'quality': 0, 'threads': 1, 'alpha': False}),
        ]
        filtered = bench.select_cases(sample, filters=['alpha', 'speed=0'])
        self.assertEqual([item[0] for item in filtered], ['abc-512x256', 'paris-403x302'])
        limited = bench.select_cases(sample, limit=2)
        self.assertEqual(len(limited), 2)
        with self.assertRaises(ValueError):
            bench.select_cases(sample, limit=0)


if __name__ == '__main__':
    unittest.main()
