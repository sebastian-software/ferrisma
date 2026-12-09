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

    def test_non_deterministic_rtcd_fails_fast(self):
        counter = {'n': 0}

        def flaky_rtcd_runner(binary: Path, image: Path, output: Path, settings: dict):
            counter['n'] += 1
            rtcd = 'simd(avx2)' if counter['n'] <= 2 else 'c'
            return 50.0, 1000, rtcd

        cases = [('img-a', {'speed': 6}, 'img-a case')]
        images = {'img-a': Path('/fake/img-a.bmp')}
        with tempfile.TemporaryDirectory() as tmp:
            with self.assertRaises(SystemExit) as ctx:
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
                    runner=flaky_rtcd_runner,
                    progress=False,
                )
        self.assertIn('Non-deterministic', str(ctx.exception))
        self.assertIn('RTCD', str(ctx.exception))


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

    def test_calibrated_hosted_ubuntu_runs_stay_well_below_threshold(self):
        # Recorded whole-corpus round totals (ms) from the 3 live hosted ubuntu-24.04
        # null-change PR runs (68/68 golden cases, 5 ABBA rounds, ADR 0059, #132).
        hosted_runs = [
            # Run 48126964755 (PR #388, AMD EPYC 9V74)
            (
                '48126964755-epyc-9v74',
                [30754.691, 30740.591, 30803.356, 30660.477, 30731.226],
                [30763.782, 30748.555, 30746.934, 30600.268, 30687.225],
            ),
            # Run 48142578018 (PR #394, Intel Xeon 6975P-C)
            (
                '48142578018-xeon-6975p',
                [27208.645, 27133.560, 27119.661, 27139.142, 27134.881],
                [27233.721, 27133.978, 27172.422, 27197.107, 27102.402],
            ),
            # Run 48308397997 (PR #439, Intel Xeon 6975P-C)
            (
                '48308397997-xeon-6975p',
                [27321.221, 27250.254, 27223.815, 27151.410, 27249.137],
                [27369.683, 27271.982, 27240.102, 27161.790, 27230.577],
            ),
        ]
        orders = [bench.pair_order(i, 'abba') for i in range(5)]
        base_medians: list[float] = []
        for label, base_ms, head_ms in hosted_runs:
            case = bench.summarize_case(
                case_label=label,
                image='corpus-total',
                settings={},
                base_ms=base_ms,
                head_ms=head_ms,
                bytes_base=1,
                bytes_head=1,
                rtcd_base='simd(avx2)',
                rtcd_head='simd(avx2)',
                threshold_pct=bench.DEFAULT_THRESHOLD_PCT,
            )
            agg = bench.summarize_aggregate(
                [case],
                orders,
                threshold_pct=bench.DEFAULT_THRESHOLD_PCT,
                self_noise=False,
            )
            base_medians.append(agg['base_median_total_ms'])
            self.assertEqual(agg['verdict'], 'within_threshold', msg=label)
            self.assertTrue(agg['noise_within_threshold'], msg=label)
            self.assertLessEqual(
                agg['noise_floor_pct'],
                bench.CALIBRATED_HOSTED_NOISE_FLOOR_PCT + 0.01,
                msg=label,
            )
            self.assertLess(abs(agg['paired_median_delta_pct']), 0.2, msg=label)
            self.assertLess(agg['paired_delta_max_abs_pct'], 0.25, msg=label)

            # Same data evaluated under self-noise rules passes cleanly below +/-2.0%.
            noise_agg = bench.summarize_aggregate(
                [case],
                orders,
                threshold_pct=bench.DEFAULT_THRESHOLD_PCT,
                self_noise=True,
            )
            self.assertEqual(noise_agg['verdict'], 'noise_below_threshold', msg=label)

        # Unpaired cross-runner CPU gap (EPYC 9V74 vs Xeon 6975P-C) exceeds 10% (>5x threshold).
        cross_runner_pct = 100.0 * (max(base_medians) - min(base_medians)) / min(base_medians)
        self.assertGreater(cross_runner_pct, 10.0)

    def test_per_case_signal_above_noise_filters_noisy_short_cases(self):
        # Short noisy case: +4.33% median delta, but +/-6.3% 1-sigma noise (below noise).
        noisy_short = bench.summarize_case(
            case_label='abc-512x256 speed=10',
            image='abc-512x256',
            settings={'speed': 10},
            base_ms=[2.8, 2.8, 2.8, 2.8, 2.8],
            head_ms=[3.04, 2.921, 2.617, 2.937, 2.675],
            bytes_base=500,
            bytes_head=500,
            rtcd_base='simd(avx2)',
            rtcd_head='simd(avx2)',
            threshold_pct=2.0,
        )
        # Clean regression: +3.5% median delta with ~0% noise (above noise).
        clean_slow = bench.summarize_case(
            case_label='weld-1368x2048 speed=6',
            image='weld-1368x2048',
            settings={'speed': 6},
            base_ms=[1500.0, 1500.0, 1500.0, 1500.0, 1500.0],
            head_ms=[1552.5, 1552.0, 1553.0, 1552.5, 1552.5],
            bytes_base=50000,
            bytes_head=50000,
            rtcd_base='simd(avx2)',
            rtcd_head='simd(avx2)',
            threshold_pct=2.0,
        )
        self.assertTrue(noisy_short['exceeds_threshold'])
        self.assertFalse(noisy_short['signal_above_noise'])
        self.assertTrue(clean_slow['exceeds_threshold'])
        self.assertTrue(clean_slow['signal_above_noise'])

        orders = [bench.pair_order(i, 'abba') for i in range(5)]
        agg = bench.summarize_aggregate([noisy_short, clean_slow], orders, threshold_pct=2.0)
        self.assertEqual(agg['cases_slower_over_threshold'], 2)
        self.assertEqual(agg['cases_slower_above_noise'], 1)
        self.assertEqual(agg['cases_faster_over_threshold'], 0)
        self.assertEqual(agg['cases_faster_above_noise'], 0)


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
        self.assertIn('| Noise (1σ) |', md)
        self.assertIn('above 1σ noise', md)
        self.assertIn('<details><summary>All 12 golden corpus cases</summary>', md)
        self.assertIn('changed AVIF output byte length', md)
        self.assertIn('different RTCD selections', md)
        self.assertIn('ADR-0041 section 6', md)
        self.assertIn(f'±{bench.CALIBRATED_HOSTED_NOISE_FLOOR_PCT:.2f}%', md)
        self.assertNotIn('re-run on a quiet host', md)

    def test_render_markdown_warns_when_compare_noise_exceeds_threshold(self):
        # Simulate a heavily loaded host (median delta +0.1%, noise floor > 5%).
        noisy = bench.summarize_case(
            case_label='weld-4096x2736 speed=6',
            image='weld-4096x2736',
            settings={'speed': 6},
            base_ms=[10000.0, 10000.0, 10000.0, 10000.0, 10000.0],
            head_ms=[10230.0, 9290.0, 9330.0, 10010.0, 10650.0],
            bytes_base=90000,
            bytes_head=90000,
            rtcd_base='simd(neon)',
            rtcd_head='simd(neon)',
            threshold_pct=2.0,
        )
        orders = [bench.pair_order(i, 'abba') for i in range(5)]
        agg = bench.summarize_aggregate([noisy], orders, threshold_pct=2.0, self_noise=False)
        self.assertEqual(agg['verdict'], 'within_threshold')
        self.assertFalse(agg['noise_within_threshold'])

        report = self._sample_report(mode='compare', count=1, mismatch=False)
        report['rounds'] = 5
        report['aggregate'] = agg
        report['cases'] = [noisy]
        md = bench.render_markdown(report, top_n=10)
        self.assertIn('meets or exceeds the ±2.0% threshold', md)
        self.assertIn('re-run on a quiet host', md)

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
