#!/usr/bin/env python3
"""Paired end-to-end benchmark of the Rust AOM encoder against a base revision (ADR 0059).

Measures `examples/encode_still` over the golden corpus defined in
`tools/check_aom_golden.py` using interleaved paired trials (default: ABBA,
back-to-back per case with alternating order per round) on the same host.
Running base and head interleaved on one machine cancels runner CPU differences
(for example AMD EPYC 7763 / 9V74 / 9V45 on GitHub-hosted runners) and linear
thermal or load drift.

Statistics follow ADR 0059 ("the golden corpus encode, median of repeated runs
on the CI runner and on ARM64", 2 % threshold for `unsafe` justification) and
engine ADR-0041 section 6 (performance is reported, not a release gate).

Modes:
  Compare working tree (or --head-ref) against --base-ref (default: main):
      python3 tools/bench_aom_pr.py --base-ref main \\
          --output build/aom-bench-pr.json --markdown build/aom-bench-pr.md

  Compare two pre-built `encode_still` binaries (preferred in CI):
      python3 tools/bench_aom_pr.py \\
          --base-binary /tmp/encode_still_base \\
          --head-binary /tmp/encode_still_head \\
          --output build/aom-bench-pr.json --step-summary

  Measure the host or runner paired noise floor (A-vs-A on one binary):
      python3 tools/bench_aom_pr.py --self-noise \\
          --output build/aom-bench-self-noise.json
"""
from __future__ import annotations

import argparse
import json
import math
import os
from pathlib import Path
import platform
import shutil
import statistics
import subprocess
import sys
import tempfile
import time
from typing import Any, Iterable, Sequence

import check_aom_golden as golden

SCHEMA_VERSION = 1
DEFAULT_ROUNDS = 5
DEFAULT_WARMUPS = 1
DEFAULT_THRESHOLD_PCT = 2.0
DEFAULT_SCHEDULE = 'abba'
MAD_TO_SIGMA = 1.4826
# Calibrated worst-case hosted ubuntu-24.04 whole-corpus 1-sigma paired noise floor
# across 3 live no-op PR runs (15 ABBA rounds, 68/68 golden cases, AMD EPYC 9V74 and
# Intel Xeon 6975P-C; runs 48126964755, 48142578018, 48308397997; ADR 0059, #132).
CALIBRATED_HOSTED_NOISE_FLOOR_PCT = 0.15


def pair_order(round_index: int, schedule: str = DEFAULT_SCHEDULE) -> tuple[str, str]:
    """Return the execution order ('base', 'head') or ('head', 'base') for a round."""
    if round_index < 0:
        raise ValueError(f'round_index must be >= 0, got {round_index}')
    if schedule == 'abba':
        return ('base', 'head') if round_index % 2 == 0 else ('head', 'base')
    if schedule == 'abab':
        return ('base', 'head')
    raise ValueError(f'Unknown schedule {schedule!r} (expected "abba" or "abab")')


def percentile(values: Sequence[float], pct: float) -> float:
    """Compute a percentile using linear interpolation (type-7 quantile)."""
    if not values:
        raise ValueError('percentile requires at least one value')
    if not 0.0 <= pct <= 100.0:
        raise ValueError(f'pct must be in [0, 100], got {pct}')
    ordered = sorted(float(v) for v in values)
    if len(ordered) == 1:
        return ordered[0]
    pos = (len(ordered) - 1) * (pct / 100.0)
    lo = math.floor(pos)
    hi = math.ceil(pos)
    if lo == hi:
        return ordered[lo]
    return ordered[lo] + (ordered[hi] - ordered[lo]) * (pos - lo)


def iqr(values: Sequence[float]) -> float:
    """Interquartile range (Q3 - Q1)."""
    return percentile(values, 75.0) - percentile(values, 25.0)


def mad(values: Sequence[float]) -> float:
    """Median absolute deviation around the median."""
    if not values:
        raise ValueError('mad requires at least one value')
    med = statistics.median(values)
    return float(statistics.median(abs(float(v) - med) for v in values))


def robust_noise_pct(deltas_pct: Sequence[float]) -> float:
    """Robust 1-sigma dispersion estimate of paired percentage deltas.

    Combines half-IQR and scaled MAD (`1.4826 * MAD`) so small-sample ties in
    either estimator cannot understate observed spread.
    """
    return max(iqr(deltas_pct) / 2.0, MAD_TO_SIGMA * mad(deltas_pct))


def classify_delta(
    delta_pct: float,
    threshold_pct: float = DEFAULT_THRESHOLD_PCT,
    *,
    self_noise: bool = False,
    noise_floor_pct: float = 0.0,
    max_abs_pct: float | None = None,
) -> str:
    """Classify an aggregate or per-case paired delta against ADR 0059's threshold."""
    if self_noise:
        if max(abs(delta_pct), noise_floor_pct) >= threshold_pct:
            return 'noise_exceeds_threshold'
        if max_abs_pct is not None and max_abs_pct >= threshold_pct:
            return 'noise_marginal'
        return 'noise_below_threshold'
    if delta_pct > threshold_pct:
        return 'regression'
    if delta_pct < -threshold_pct:
        return 'improvement'
    return 'within_threshold'


def summarize_case(
    *,
    case_label: str,
    image: str,
    settings: dict[str, Any],
    base_ms: Sequence[float],
    head_ms: Sequence[float],
    bytes_base: int,
    bytes_head: int,
    rtcd_base: str,
    rtcd_head: str,
    threshold_pct: float = DEFAULT_THRESHOLD_PCT,
    self_noise: bool = False,
) -> dict[str, Any]:
    """Compute per-case paired and unpaired statistics."""
    if not base_ms or len(base_ms) != len(head_ms):
        raise ValueError(f'{case_label}: base_ms and head_ms must have equal non-zero lengths')
    base_vals = [float(v) for v in base_ms]
    head_vals = [float(v) for v in head_ms]
    if any(v <= 0.0 for v in base_vals) or any(v <= 0.0 for v in head_vals):
        raise ValueError(f'{case_label}: timings must be positive')

    paired_ratios = [h / b for b, h in zip(base_vals, head_vals)]
    paired_deltas = [100.0 * (h - b) / b for b, h in zip(base_vals, head_vals)]
    base_med = float(statistics.median(base_vals))
    head_med = float(statistics.median(head_vals))
    med_delta_pct = 100.0 * (head_med - base_med) / base_med
    paired_med_delta = float(statistics.median(paired_deltas))
    paired_med_ratio = float(statistics.median(paired_ratios))
    delta_iqr = iqr(paired_deltas)
    delta_mad = mad(paired_deltas)
    noise_est = robust_noise_pct(paired_deltas)
    max_abs = max(abs(d) for d in paired_deltas)
    status = classify_delta(
        paired_med_delta,
        threshold_pct,
        self_noise=self_noise,
        noise_floor_pct=noise_est,
        max_abs_pct=max_abs,
    )

    return {
        'label': case_label,
        'image': image,
        'settings': dict(settings),
        'base_ms': [round(v, 3) for v in base_vals],
        'head_ms': [round(v, 3) for v in head_vals],
        'paired_delta_pct': [round(v, 3) for v in paired_deltas],
        'base_median_ms': round(base_med, 3),
        'head_median_ms': round(head_med, 3),
        'base_min_ms': round(min(base_vals), 3),
        'base_max_ms': round(max(base_vals), 3),
        'head_min_ms': round(min(head_vals), 3),
        'head_max_ms': round(max(head_vals), 3),
        'base_iqr_ms': round(iqr(base_vals), 3),
        'head_iqr_ms': round(iqr(head_vals), 3),
        'median_delta_pct': round(med_delta_pct, 3),
        'paired_median_delta_pct': round(paired_med_delta, 3),
        'paired_ratio': round(paired_med_ratio, 6),
        'paired_delta_iqr_pct': round(delta_iqr, 3),
        'paired_delta_mad_pct': round(delta_mad, 3),
        'noise_estimate_pct': round(noise_est, 3),
        'exceeds_threshold': abs(paired_med_delta) > threshold_pct,
        'signal_above_noise': abs(paired_med_delta) > noise_est,
        'bytes_base': bytes_base,
        'bytes_head': bytes_head,
        'bytes_match': bytes_base == bytes_head,
        'rtcd_base': rtcd_base,
        'rtcd_head': rtcd_head,
        'rtcd_match': rtcd_base == rtcd_head,
        'status': status,
    }


def summarize_aggregate(
    case_summaries: Sequence[dict[str, Any]],
    round_orders: Sequence[tuple[str, str]],
    *,
    threshold_pct: float = DEFAULT_THRESHOLD_PCT,
    self_noise: bool = False,
) -> dict[str, Any]:
    """Compute whole-corpus aggregate statistics across interleaved paired rounds."""
    if not case_summaries:
        raise ValueError('summarize_aggregate requires at least one case')
    rounds = len(round_orders)
    if rounds < 1:
        raise ValueError('summarize_aggregate requires at least one round')
    for item in case_summaries:
        if len(item['base_ms']) != rounds or len(item['head_ms']) != rounds:
            raise ValueError(f'{item["label"]}: expected {rounds} round samples')

    base_totals: list[float] = []
    head_totals: list[float] = []
    round_ratios: list[float] = []
    round_deltas: list[float] = []
    round_rows: list[dict[str, Any]] = []

    for r_idx in range(rounds):
        b_total = sum(float(item['base_ms'][r_idx]) for item in case_summaries)
        h_total = sum(float(item['head_ms'][r_idx]) for item in case_summaries)
        ratio = h_total / b_total
        delta_pct = 100.0 * (h_total - b_total) / b_total
        base_totals.append(b_total)
        head_totals.append(h_total)
        round_ratios.append(ratio)
        round_deltas.append(delta_pct)
        first, second = round_orders[r_idx]
        round_rows.append({
            'round': r_idx + 1,
            'order': f'{first}->{second}',
            'base_total_ms': round(b_total, 3),
            'head_total_ms': round(h_total, 3),
            'paired_ratio': round(ratio, 6),
            'paired_delta_pct': round(delta_pct, 3),
        })

    base_med = float(statistics.median(base_totals))
    head_med = float(statistics.median(head_totals))
    med_delta_pct = 100.0 * (head_med - base_med) / base_med
    paired_med_delta = float(statistics.median(round_deltas))
    paired_med_ratio = float(statistics.median(round_ratios))
    delta_iqr = iqr(round_deltas)
    delta_mad = mad(round_deltas)
    sigma_pct = MAD_TO_SIGMA * delta_mad
    noise_floor = robust_noise_pct(round_deltas)
    max_abs = max(abs(d) for d in round_deltas)
    unpaired_base_iqr_pct = 100.0 * iqr(base_totals) / base_med
    unpaired_head_iqr_pct = 100.0 * iqr(head_totals) / head_med

    geomean_ratio = math.exp(
        sum(math.log(float(item['paired_ratio'])) for item in case_summaries) / len(case_summaries)
    )
    geomean_delta_pct = 100.0 * (geomean_ratio - 1.0)

    verdict = classify_delta(
        paired_med_delta,
        threshold_pct,
        self_noise=self_noise,
        noise_floor_pct=noise_floor,
        max_abs_pct=max_abs,
    )

    bytes_matched = sum(1 for item in case_summaries if item['bytes_match'])
    rtcd_matched = sum(1 for item in case_summaries if item['rtcd_match'])
    slower_over = sum(1 for item in case_summaries if item['paired_median_delta_pct'] > threshold_pct)
    faster_over = sum(1 for item in case_summaries if item['paired_median_delta_pct'] < -threshold_pct)
    slower_above_noise = sum(
        1
        for item in case_summaries
        if item['paired_median_delta_pct'] > threshold_pct
        and item.get(
            'signal_above_noise',
            abs(item['paired_median_delta_pct']) > item['noise_estimate_pct'],
        )
    )
    faster_above_noise = sum(
        1
        for item in case_summaries
        if item['paired_median_delta_pct'] < -threshold_pct
        and item.get(
            'signal_above_noise',
            abs(item['paired_median_delta_pct']) > item['noise_estimate_pct'],
        )
    )
    median_case_noise = float(statistics.median(item['noise_estimate_pct'] for item in case_summaries))
    max_case_noise = max(float(item['noise_estimate_pct']) for item in case_summaries)

    return {
        'base_median_total_ms': round(base_med, 3),
        'head_median_total_ms': round(head_med, 3),
        'base_min_total_ms': round(min(base_totals), 3),
        'base_max_total_ms': round(max(base_totals), 3),
        'head_min_total_ms': round(min(head_totals), 3),
        'head_max_total_ms': round(max(head_totals), 3),
        'median_delta_pct': round(med_delta_pct, 3),
        'paired_median_delta_pct': round(paired_med_delta, 3),
        'paired_ratio': round(paired_med_ratio, 6),
        'paired_delta_min_pct': round(min(round_deltas), 3),
        'paired_delta_max_pct': round(max(round_deltas), 3),
        'paired_delta_max_abs_pct': round(max_abs, 3),
        'paired_delta_iqr_pct': round(delta_iqr, 3),
        'paired_delta_mad_pct': round(delta_mad, 3),
        'robust_sigma_pct': round(sigma_pct, 3),
        'noise_floor_pct': round(noise_floor, 3),
        'unpaired_base_iqr_pct': round(unpaired_base_iqr_pct, 3),
        'unpaired_head_iqr_pct': round(unpaired_head_iqr_pct, 3),
        'geomean_case_ratio': round(geomean_ratio, 6),
        'geomean_case_delta_pct': round(geomean_delta_pct, 3),
        'median_case_noise_pct': round(median_case_noise, 3),
        'max_case_noise_pct': round(max_case_noise, 3),
        'exceeds_threshold': abs(paired_med_delta) > threshold_pct,
        'signal_above_noise': abs(paired_med_delta) > noise_floor,
        'noise_within_threshold': noise_floor < threshold_pct,
        'verdict': verdict,
        'bytes_matched_cases': bytes_matched,
        'bytes_mismatched_cases': len(case_summaries) - bytes_matched,
        'rtcd_matched_cases': rtcd_matched,
        'rtcd_mismatched_cases': len(case_summaries) - rtcd_matched,
        'cases_slower_over_threshold': slower_over,
        'cases_faster_over_threshold': faster_over,
        'cases_slower_above_noise': slower_above_noise,
        'cases_faster_above_noise': faster_above_noise,
        'rounds': round_rows,
    }


def _fmt_delta(delta_pct: float) -> str:
    sign = '+' if delta_pct > 0 else ''
    return f'{sign}{delta_pct:.2f}%'


def _fmt_verdict(verdict: str, threshold_pct: float) -> str:
    labels = {
        'regression': f'REGRESSION (> +{threshold_pct:.1f}% ADR 0059 threshold)',
        'improvement': f'IMPROVEMENT (< -{threshold_pct:.1f}% ADR 0059 threshold)',
        'within_threshold': f'Within ±{threshold_pct:.1f}% ADR 0059 threshold',
        'noise_below_threshold': f'PASS: paired noise below ±{threshold_pct:.1f}% threshold',
        'noise_marginal': f'MARGINAL: median/dispersion below ±{threshold_pct:.1f}%, single round >= {threshold_pct:.1f}%',
        'noise_exceeds_threshold': f'WARN: paired noise >= ±{threshold_pct:.1f}% threshold',
    }
    return labels.get(verdict, verdict)


def render_markdown(report: dict[str, Any], top_n: int = 10) -> str:
    """Render a concise GitHub Step Summary Markdown report."""
    mode = report['mode']
    threshold = float(report['threshold_pct'])
    agg = report['aggregate']
    host = report['host']
    base = report['base']
    head = report['head']
    cases = report['cases']

    if mode == 'self-noise':
        title = '## AOM Golden Corpus Paired Self-Noise Calibration (A vs A)'
    else:
        title = f'## AOM Golden Corpus Paired Benchmark ({head["label"]} vs {base["label"]})'

    lines: list[str] = [title, '']
    lines.append(f'**Verdict:** {_fmt_verdict(agg["verdict"], threshold)}')
    noise_within_threshold = agg.get('noise_within_threshold', agg['noise_floor_pct'] < threshold)
    if mode == 'compare' and not noise_within_threshold:
        lines.append(
            f'*(Warning: observed trial noise floor ±{agg["noise_floor_pct"]:.2f}% meets or exceeds '
            f'the ±{threshold:.1f}% threshold; re-run on a quiet host before citing this result '
            'under ADR 0059.)*'
        )
    elif mode == 'compare' and agg['exceeds_threshold'] and not agg['signal_above_noise']:
        lines.append(
            f'*(Note: observed delta {_fmt_delta(agg["paired_median_delta_pct"])} is within the '
            f'estimated trial noise floor ±{agg["noise_floor_pct"]:.2f}%.)*'
        )
    lines.append('')

    base_ref_text = f'`{base["sha"][:12]}` ({base["label"]})' if base.get('sha') else f'`{base["label"]}`'
    head_ref_text = f'`{head["sha"][:12]}` ({head["label"]})' if head.get('sha') else f'`{head["label"]}`'
    scope_text = f'{report["case_count"]}/{report["total_golden_cases"]} cases ({report["corpus_scope"]})'
    rtcd_summary = ', '.join(sorted({c['rtcd_base'] for c in cases} | {c['rtcd_head'] for c in cases}))

    lines.extend([
        f'- **Host:** {host["cpu"]} ({host["cores"]} cores), {host["system"]} `{host["machine"]}`',
        f'- **Toolchain:** `{host.get("rustc") or "unknown"}` · **RTCD:** `{rtcd_summary}`',
        f'- **Comparison:** base {base_ref_text} vs head {head_ref_text}',
        f'- **Method:** {report["rounds"]} paired rounds (`{report["schedule"].upper()}`, '
        f'{report["warmups"]} warm-up), {scope_text}, ADR 0059 threshold ±{threshold:.1f}%',
    ])
    if host.get('load_before') is not None or host.get('load_after') is not None:
        lines.append(
            f'- **Host load average (1m/5m/15m):** before `{host.get("load_before")}` · '
            f'after `{host.get("load_after")}`'
        )
    lines.append('')

    lines.extend([
        '### Aggregate (Golden Corpus Total Encode Time)',
        '',
        '| Metric | Base | Head | Paired Median Delta | Paired Ratio | IQR | MAD | Noise Floor (1σ) |',
        '| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |',
        (
            f'| Whole-corpus total | {agg["base_median_total_ms"]:.1f} ms | '
            f'{agg["head_median_total_ms"]:.1f} ms | '
            f'**{_fmt_delta(agg["paired_median_delta_pct"])}** | '
            f'{agg["paired_ratio"]:.4f}x | '
            f'{agg["paired_delta_iqr_pct"]:.2f}% | '
            f'{agg["paired_delta_mad_pct"]:.2f}% | '
            f'±{agg["noise_floor_pct"]:.2f}% |'
        ),
        (
            f'| Per-case geometric mean | — | — | '
            f'{_fmt_delta(agg["geomean_case_delta_pct"])} | '
            f'{agg["geomean_case_ratio"]:.4f}x | '
            f'— | — | median case ±{agg["median_case_noise_pct"]:.2f}% |'
        ),
        '',
        f'- **Paired round delta range:** {_fmt_delta(agg["paired_delta_min_pct"])} to '
        f'{_fmt_delta(agg["paired_delta_max_pct"])} (max |Δ| {agg["paired_delta_max_abs_pct"]:.2f}%)',
        f'- **Unpaired total IQR (for contrast):** base {agg["unpaired_base_iqr_pct"]:.2f}%, '
        f'head {agg["unpaired_head_iqr_pct"]:.2f}%',
        f'- **Output byte parity:** {agg["bytes_matched_cases"]}/{len(cases)} identical '
        f'· **RTCD parity:** {agg["rtcd_matched_cases"]}/{len(cases)} identical',
        (
            f'- **Cases beyond ±{threshold:.1f}%:** '
            f'{agg["cases_slower_over_threshold"]} slower '
            f'({agg.get("cases_slower_above_noise", agg["cases_slower_over_threshold"])} above 1σ noise), '
            f'{agg["cases_faster_over_threshold"]} faster '
            f'({agg.get("cases_faster_above_noise", agg["cases_faster_over_threshold"])} above 1σ noise)'
        ),
    ])
    if agg['bytes_mismatched_cases'] > 0:
        lines.append(
            f'- **Warning:** {agg["bytes_mismatched_cases"]} case(s) changed AVIF output byte length '
            'between base and head.'
        )
    if agg['rtcd_mismatched_cases'] > 0:
        lines.append(
            f'- **Warning:** {agg["rtcd_mismatched_cases"]} case(s) reported different RTCD selections '
            'between base and head.'
        )
    lines.append('')

    lines.extend([
        '### Per-Round Paired Totals',
        '',
        '| Round | Order | Base total (ms) | Head total (ms) | Paired Delta | Ratio |',
        '| ---: | :---: | ---: | ---: | ---: | ---: |',
    ])
    for row in agg['rounds']:
        lines.append(
            f'| {row["round"]} | `{row["order"]}` | {row["base_total_ms"]:.1f} | '
            f'{row["head_total_ms"]:.1f} | {_fmt_delta(row["paired_delta_pct"])} | '
            f'{row["paired_ratio"]:.4f}x |'
        )
    lines.append('')

    notable = sorted(cases, key=lambda c: abs(c['paired_median_delta_pct']), reverse=True)[:top_n]
    heading = (
        f'### Largest Per-Case Deltas (Top {len(notable)} by |Δ|)'
        if len(cases) > top_n
        else '### Per-Case Results'
    )
    lines.extend([
        heading,
        '',
        '| Case | Base median (ms) | Head median (ms) | Paired Δ | Ratio | IQR | MAD | Noise (1σ) | Bytes |',
        '| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | :---: |',
    ])
    for item in notable:
        byte_mark = 'same' if item['bytes_match'] else f'{item["bytes_base"]}→{item["bytes_head"]}'
        lines.append(
            f'| `{item["label"]}` | {item["base_median_ms"]:.1f} | {item["head_median_ms"]:.1f} | '
            f'{_fmt_delta(item["paired_median_delta_pct"])} | {item["paired_ratio"]:.4f}x | '
            f'{item["paired_delta_iqr_pct"]:.2f}% | {item["paired_delta_mad_pct"]:.2f}% | '
            f'±{item["noise_estimate_pct"]:.2f}% | {byte_mark} |'
        )
    lines.append('')

    if len(cases) > top_n:
        lines.extend([
            f'<details><summary>All {len(cases)} golden corpus cases</summary>',
            '',
            '| Case | Base median (ms) | Head median (ms) | Paired Δ | Ratio | IQR | MAD | Noise (1σ) | RTCD | Bytes |',
            '| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | --- | :---: |',
        ])
        for item in cases:
            byte_mark = 'same' if item['bytes_match'] else f'{item["bytes_base"]}→{item["bytes_head"]}'
            rtcd_mark = item['rtcd_head'] if item['rtcd_match'] else f'{item["rtcd_base"]}→{item["rtcd_head"]}'
            lines.append(
                f'| `{item["label"]}` | {item["base_median_ms"]:.1f} | {item["head_median_ms"]:.1f} | '
                f'{_fmt_delta(item["paired_median_delta_pct"])} | {item["paired_ratio"]:.4f}x | '
                f'{item["paired_delta_iqr_pct"]:.2f}% | {item["paired_delta_mad_pct"]:.2f}% | '
                f'±{item["noise_estimate_pct"]:.2f}% | `{rtcd_mark}` | {byte_mark} |'
            )
        lines.extend(['', '</details>', ''])

    lines.append(
        '_Informational report per ADR-0041 section 6 (performance is reported, not a release gate). '
        f'ADR 0059 uses a ±{threshold:.1f}% golden-corpus median threshold to justify keeping `unsafe` '
        f'(calibrated hosted `ubuntu-24.04` 1σ noise floor ≤ ±{CALIBRATED_HOSTED_NOISE_FLOOR_PCT:.2f}%)._'
    )
    return '\n'.join(lines) + '\n'


def detect_cpu_model() -> str:
    """Detect the host CPU model string on Linux or macOS."""
    cpuinfo = Path('/proc/cpuinfo')
    if cpuinfo.exists():
        for line in cpuinfo.read_text(errors='replace').splitlines():
            if line.lower().startswith('model name') and ':' in line:
                return line.split(':', 1)[1].strip()
    if platform.system() == 'Darwin':
        brand = golden.tool_version(['sysctl', '-n', 'machdep.cpu.brand_string'])
        if brand:
            return brand
    return platform.processor() or platform.machine() or 'unknown'


def format_loadavg() -> str | None:
    try:
        one, five, fifteen = os.getloadavg()
        return f'{one:.2f} {five:.2f} {fifteen:.2f}'
    except OSError:
        return None


def git_rev_parse(repo_root: Path, ref: str) -> str | None:
    try:
        out = subprocess.run(
            ['git', 'rev-parse', ref],
            cwd=repo_root,
            capture_output=True,
            text=True,
            check=True,
        )
        return out.stdout.strip()
    except (OSError, subprocess.CalledProcessError):
        return None


def build_encode_still(
    avif_root: Path,
    dest_binary: Path,
    *,
    cargo_target_dir: Path | None = None,
    offline: bool = False,
) -> Path:
    """Build `examples/encode_still` in release mode and copy it to `dest_binary`."""
    env = dict(os.environ)
    if cargo_target_dir is not None:
        env['CARGO_TARGET_DIR'] = str(cargo_target_dir)
    cmd = ['cargo', 'build', '--release', '--locked']
    if offline:
        cmd.append('--offline')
    cmd.extend(['--example', 'encode_still'])
    subprocess.run(cmd, cwd=avif_root, env=env, check=True)
    target_dir = cargo_target_dir or Path(env.get('CARGO_TARGET_DIR', avif_root.parents[1] / 'target'))
    built = target_dir / 'release/examples/encode_still'
    if not built.exists():
        raise SystemExit(f'Expected built binary at {built}')
    dest_binary.parent.mkdir(parents=True, exist_ok=True)
    shutil.copy2(built, dest_binary)
    return dest_binary


def build_ref_in_worktree(
    repo_root: Path,
    ref: str,
    dest_binary: Path,
    work_dir: Path,
    *,
    cargo_target_dir: Path | None = None,
    offline: bool = False,
) -> tuple[Path, str | None]:
    """Check out `ref` in a detached temporary git worktree and build `encode_still`."""
    sha = git_rev_parse(repo_root, ref)
    if sha is None:
        raise SystemExit(f'Could not resolve git ref {ref!r} in {repo_root}')
    wt_dir = Path(tempfile.mkdtemp(prefix='aom-bench-wt-', dir=work_dir))
    try:
        subprocess.run(
            ['git', 'worktree', 'add', '--detach', str(wt_dir), sha],
            cwd=repo_root,
            check=True,
        )
        avif_sub = wt_dir / 'codecs/libavif-rs'
        if not avif_sub.exists():
            raise SystemExit(f'Ref {ref!r} ({sha[:12]}) does not contain codecs/libavif-rs')
        build_encode_still(
            avif_sub,
            dest_binary,
            cargo_target_dir=cargo_target_dir,
            offline=offline,
        )
        return dest_binary, sha
    finally:
        subprocess.run(
            ['git', 'worktree', 'remove', '--force', str(wt_dir)],
            cwd=repo_root,
            check=False,
            capture_output=True,
        )
        if wt_dir.exists():
            shutil.rmtree(wt_dir, ignore_errors=True)


def run_encode_timed(
    binary: Path,
    image: Path,
    output: Path,
    settings: dict[str, Any],
) -> tuple[float, int, str]:
    """Invoke `encode_still` and return `(encode_ms, output_bytes, rtcd)`."""
    env = {
        key: value
        for key, value in os.environ.items()
        if key not in ('AOM_SIMD_CAPS', 'AOM_SIMD_CAPS_MASK')
    }
    args = [
        str(binary),
        str(image),
        str(output),
        f'--speed={settings["speed"]}',
        f'--depth={settings["depth"]}',
        f'--threads={settings["threads"]}',
        f'--quality={settings["quality"]}',
        '--report-rtcd',
    ]
    if settings['yuv444']:
        args.append('--yuv444')
    if settings['alpha']:
        args.append('--alpha')
    if 'alpha_quality' in settings:
        args.append(f'--alpha-quality={settings["alpha_quality"]}')

    result = subprocess.run(args, env=env, check=True, capture_output=True, text=True)
    kv = dict(token.split('=', 1) for token in result.stdout.split() if '=' in token)
    if 'encode_us' not in kv or 'bytes' not in kv or 'rtcd' not in kv:
        raise SystemExit(f'Unexpected encode_still output from {binary}: {result.stdout!r}')
    return int(kv['encode_us']) / 1000.0, int(kv['bytes']), kv['rtcd']


def select_cases(
    all_cases: Iterable[tuple[str, dict[str, Any]]],
    filters: Sequence[str] = (),
    limit: int | None = None,
) -> list[tuple[str, dict[str, Any], str]]:
    """Return `[(image_name, settings, case_label), ...]` applying optional filters."""
    selected: list[tuple[str, dict[str, Any], str]] = []
    for name, settings in all_cases:
        text = golden.label(name, settings)
        if filters and not any(substr in text for substr in filters):
            continue
        selected.append((name, settings, text))
    if limit is not None:
        if limit < 1:
            raise ValueError(f'--limit must be >= 1, got {limit}')
        selected = selected[:limit]
    return selected


def run_paired_benchmark(
    *,
    base_binary: Path,
    head_binary: Path,
    cases: Sequence[tuple[str, dict[str, Any], str]],
    images: dict[str, Path],
    work_dir: Path,
    rounds: int,
    warmups: int,
    schedule: str,
    threshold_pct: float,
    self_noise: bool,
    warmup_all: bool = False,
    runner: Any = run_encode_timed,
    progress: bool = True,
) -> tuple[list[dict[str, Any]], dict[str, Any]]:
    """Run interleaved paired trials and return `(case_summaries, aggregate)`."""
    if rounds < 1:
        raise ValueError(f'rounds must be >= 1, got {rounds}')
    if warmups < 0:
        raise ValueError(f'warmups must be >= 0, got {warmups}')
    if not cases:
        raise ValueError('No benchmark cases selected')

    out_base = work_dir / 'bench_base.avif'
    out_head = work_dir / 'bench_head.avif'
    binaries = {'base': base_binary, 'head': head_binary}
    outputs = {'base': out_base, 'head': out_head}

    warmup_cases = cases if warmup_all else cases[:1]
    for w_idx in range(warmups):
        if progress:
            print(
                f'Warm-up {w_idx + 1}/{warmups} ({len(warmup_cases)} case(s))...',
                flush=True,
            )
        for name, settings, _ in warmup_cases:
            for side in ('base', 'head'):
                runner(binaries[side], images[name], outputs[side], settings)

    base_samples: list[list[float]] = [[] for _ in cases]
    head_samples: list[list[float]] = [[] for _ in cases]
    bytes_base: list[int] = [0] * len(cases)
    bytes_head: list[int] = [0] * len(cases)
    rtcd_base: list[str] = [''] * len(cases)
    rtcd_head: list[str] = [''] * len(cases)
    round_orders: list[tuple[str, str]] = []

    for r_idx in range(rounds):
        order = pair_order(r_idx, schedule)
        round_orders.append(order)
        round_started = time.monotonic()
        round_base_ms = 0.0
        round_head_ms = 0.0
        for c_idx, (name, settings, text) in enumerate(cases):
            for side in order:
                ms, size, rtcd = runner(binaries[side], images[name], outputs[side], settings)
                if side == 'base':
                    base_samples[c_idx].append(ms)
                    round_base_ms += ms
                    if r_idx == 0:
                        bytes_base[c_idx] = size
                        rtcd_base[c_idx] = rtcd
                    elif bytes_base[c_idx] != size:
                        raise SystemExit(
                            f'Non-deterministic base output size on {text}: '
                            f'round 1 had {bytes_base[c_idx]} bytes, round {r_idx + 1} had {size}'
                        )
                    elif rtcd_base[c_idx] != rtcd:
                        raise SystemExit(
                            f'Non-deterministic base RTCD selection on {text}: '
                            f'round 1 had {rtcd_base[c_idx]!r}, round {r_idx + 1} had {rtcd!r}'
                        )
                else:
                    head_samples[c_idx].append(ms)
                    round_head_ms += ms
                    if r_idx == 0:
                        bytes_head[c_idx] = size
                        rtcd_head[c_idx] = rtcd
                    elif bytes_head[c_idx] != size:
                        raise SystemExit(
                            f'Non-deterministic head output size on {text}: '
                            f'round 1 had {bytes_head[c_idx]} bytes, round {r_idx + 1} had {size}'
                        )
                    elif rtcd_head[c_idx] != rtcd:
                        raise SystemExit(
                            f'Non-deterministic head RTCD selection on {text}: '
                            f'round 1 had {rtcd_head[c_idx]!r}, round {r_idx + 1} had {rtcd!r}'
                        )
        if progress:
            r_delta = 100.0 * (round_head_ms - round_base_ms) / round_base_ms
            wall_s = time.monotonic() - round_started
            print(
                f'Round {r_idx + 1}/{rounds} ({order[0]}->{order[1]}): '
                f'base={round_base_ms:.1f} ms  head={round_head_ms:.1f} ms  '
                f'delta={_fmt_delta(r_delta)}  (wall {wall_s:.1f} s)',
                flush=True,
            )

    case_summaries = [
        summarize_case(
            case_label=text,
            image=name,
            settings=settings,
            base_ms=base_samples[c_idx],
            head_ms=head_samples[c_idx],
            bytes_base=bytes_base[c_idx],
            bytes_head=bytes_head[c_idx],
            rtcd_base=rtcd_base[c_idx],
            rtcd_head=rtcd_head[c_idx],
            threshold_pct=threshold_pct,
            self_noise=self_noise,
        )
        for c_idx, (name, settings, text) in enumerate(cases)
    ]
    aggregate = summarize_aggregate(
        case_summaries,
        round_orders,
        threshold_pct=threshold_pct,
        self_noise=self_noise,
    )
    return case_summaries, aggregate


def parse_args(argv: Sequence[str] | None = None) -> argparse.Namespace:
    parser = argparse.ArgumentParser(
        description=__doc__,
        formatter_class=argparse.RawDescriptionHelpFormatter,
    )
    parser.add_argument(
        '--self-noise',
        action='store_true',
        help='Run interleaved A-vs-A trials using a single binary to measure the host noise floor',
    )
    parser.add_argument(
        '--binary',
        type=Path,
        help='Pre-built examples/encode_still binary for --self-noise mode',
    )
    parser.add_argument(
        '--base-binary',
        type=Path,
        help='Pre-built base examples/encode_still binary (skips building --base-ref)',
    )
    parser.add_argument(
        '--head-binary',
        type=Path,
        help='Pre-built head examples/encode_still binary (skips building current tree / --head-ref)',
    )
    parser.add_argument(
        '--base-ref',
        default='main',
        help='Git ref for base when --base-binary is omitted (default: main)',
    )
    parser.add_argument(
        '--head-ref',
        help='Optional git ref for head when --head-binary is omitted (default: working tree)',
    )
    parser.add_argument('--base-label', help='Display label for base side')
    parser.add_argument('--head-label', help='Display label for head side')
    parser.add_argument('--base-sha', help='Optional base commit SHA metadata override')
    parser.add_argument('--head-sha', help='Optional head commit SHA metadata override')
    parser.add_argument(
        '--rounds',
        type=int,
        default=DEFAULT_ROUNDS,
        help=f'Number of interleaved paired rounds (default: {DEFAULT_ROUNDS})',
    )
    parser.add_argument(
        '--warmups',
        type=int,
        default=DEFAULT_WARMUPS,
        help=f'Untimed warm-up rounds before measurement (default: {DEFAULT_WARMUPS})',
    )
    parser.add_argument(
        '--warmup-all',
        action='store_true',
        help='Warm up every selected case instead of only the first case',
    )
    parser.add_argument(
        '--schedule',
        choices=('abba', 'abab'),
        default=DEFAULT_SCHEDULE,
        help=f'Paired trial ordering across rounds (default: {DEFAULT_SCHEDULE})',
    )
    parser.add_argument(
        '--threshold-pct',
        type=float,
        default=DEFAULT_THRESHOLD_PCT,
        help=f'ADR 0059 delta threshold in percent (default: {DEFAULT_THRESHOLD_PCT})',
    )
    parser.add_argument(
        '--filter',
        action='append',
        default=[],
        metavar='SUBSTRING',
        help='Only benchmark golden cases whose label contains SUBSTRING (repeatable)',
    )
    parser.add_argument(
        '--limit',
        type=int,
        help='Limit to the first N selected cases (smoke testing only)',
    )
    parser.add_argument(
        '--cargo-target-dir',
        type=Path,
        help='Shared or custom CARGO_TARGET_DIR when building binaries',
    )
    parser.add_argument(
        '--offline',
        action='store_true',
        help='Pass --offline to cargo build',
    )
    parser.add_argument('--output', type=Path, help='Write machine-readable JSON report to PATH')
    parser.add_argument('--markdown', type=Path, help='Write Markdown summary report to PATH')
    parser.add_argument(
        '--step-summary',
        action='store_true',
        help='Append Markdown summary to $GITHUB_STEP_SUMMARY if set',
    )
    parser.add_argument(
        '--fail-on-regression',
        action='store_true',
        help='Exit non-zero when aggregate paired median delta exceeds +threshold-pct (off by default)',
    )
    return parser.parse_args(argv)


def main(argv: Sequence[str] | None = None) -> int:
    args = parse_args(argv)
    if args.rounds < 1:
        raise SystemExit('--rounds must be >= 1')
    if args.warmups < 0:
        raise SystemExit('--warmups must be >= 0')
    if args.threshold_pct <= 0.0:
        raise SystemExit('--threshold-pct must be > 0')

    avif_root = golden.ROOT
    repo_root = avif_root.parents[1]
    work_dir = avif_root / 'build/bench-aom-pr'
    work_dir.mkdir(parents=True, exist_ok=True)
    corpus_dir = avif_root / 'build/aom-golden'
    corpus_dir.mkdir(parents=True, exist_ok=True)

    all_golden = list(golden.matrix())
    selected = select_cases(all_golden, filters=args.filter, limit=args.limit)
    if not selected:
        raise SystemExit('No golden corpus cases matched the given --filter / --limit')

    corpus_scope = 'full' if len(selected) == len(all_golden) else 'filtered'

    if args.self_noise:
        head_sha = args.head_sha or args.base_sha or git_rev_parse(repo_root, 'HEAD')
        base_sha = head_sha
        binary = args.binary or args.base_binary or args.head_binary
        if binary is None:
            binary = build_encode_still(
                avif_root,
                work_dir / 'encode_still_self',
                cargo_target_dir=args.cargo_target_dir,
                offline=args.offline,
            )
        else:
            binary = binary.resolve()
            if not binary.exists():
                raise SystemExit(f'Binary not found: {binary}')
        base_binary = binary
        head_binary = binary
        base_label = args.base_label or 'self-A'
        head_label = args.head_label or 'self-B'
        base_ref = 'HEAD'
        head_ref = 'HEAD'
    else:
        base_label = args.base_label or args.base_ref
        head_label = args.head_label or (args.head_ref or 'PR')
        base_ref = args.base_ref
        head_ref = args.head_ref or 'WORKTREE'
        if args.base_binary is not None:
            base_binary = args.base_binary.resolve()
            if not base_binary.exists():
                raise SystemExit(f'Base binary not found: {base_binary}')
            base_sha = args.base_sha or git_rev_parse(repo_root, args.base_ref)
        else:
            base_binary, base_sha = build_ref_in_worktree(
                repo_root,
                args.base_ref,
                work_dir / 'encode_still_base',
                work_dir,
                cargo_target_dir=args.cargo_target_dir,
                offline=args.offline,
            )

        if args.head_binary is not None:
            head_binary = args.head_binary.resolve()
            if not head_binary.exists():
                raise SystemExit(f'Head binary not found: {head_binary}')
            head_sha = args.head_sha or git_rev_parse(repo_root, args.head_ref or 'HEAD')
        elif args.head_ref is not None:
            head_binary, head_sha = build_ref_in_worktree(
                repo_root,
                args.head_ref,
                work_dir / 'encode_still_head',
                work_dir,
                cargo_target_dir=args.cargo_target_dir,
                offline=args.offline,
            )
        else:
            head_binary = build_encode_still(
                avif_root,
                work_dir / 'encode_still_head',
                cargo_target_dir=args.cargo_target_dir,
                offline=args.offline,
            )
            head_sha = args.head_sha or git_rev_parse(repo_root, 'HEAD')

    load_before = format_loadavg()
    started = time.monotonic()
    images, _ = golden.prepare(corpus_dir)
    case_summaries, aggregate = run_paired_benchmark(
        base_binary=base_binary,
        head_binary=head_binary,
        cases=selected,
        images=images,
        work_dir=work_dir,
        rounds=args.rounds,
        warmups=args.warmups,
        schedule=args.schedule,
        threshold_pct=args.threshold_pct,
        self_noise=args.self_noise,
        warmup_all=args.warmup_all,
        progress=True,
    )
    elapsed_s = time.monotonic() - started
    load_after = format_loadavg()

    report: dict[str, Any] = {
        'schema_version': SCHEMA_VERSION,
        'check': 'Paired end-to-end Rust AOM golden-corpus benchmark (ADR 0059)',
        'mode': 'self-noise' if args.self_noise else 'compare',
        'threshold_pct': args.threshold_pct,
        'schedule': args.schedule,
        'rounds': args.rounds,
        'warmups': args.warmups,
        'warmup_all': args.warmup_all,
        'corpus_scope': corpus_scope,
        'case_count': len(selected),
        'total_golden_cases': len(all_golden),
        'elapsed_seconds': round(elapsed_s, 2),
        'host': {
            'cpu': detect_cpu_model(),
            'cores': os.cpu_count(),
            'system': platform.system(),
            'machine': platform.machine(),
            'platform': platform.platform(),
            'rustc': golden.tool_version(['rustc', '--version']),
            'load_before': load_before,
            'load_after': load_after,
            'evidence': golden.evidence(),
        },
        'base': {
            'label': base_label,
            'ref': base_ref,
            'sha': base_sha,
            'binary': str(base_binary),
        },
        'head': {
            'label': head_label,
            'ref': head_ref,
            'sha': head_sha,
            'binary': str(head_binary),
        },
        'aggregate': aggregate,
        'cases': case_summaries,
    }

    markdown = render_markdown(report)
    if args.output is not None:
        args.output.parent.mkdir(parents=True, exist_ok=True)
        args.output.write_text(json.dumps(report, indent=2) + '\n')
    if args.markdown is not None:
        args.markdown.parent.mkdir(parents=True, exist_ok=True)
        args.markdown.write_text(markdown)
    if args.step_summary:
        summary_path = os.environ.get('GITHUB_STEP_SUMMARY')
        if summary_path:
            with open(summary_path, 'a', encoding='utf-8') as handle:
                handle.write(markdown)

    print('', flush=True)
    print(
        f'Aggregate ({report["mode"]}, {len(selected)}/{len(all_golden)} cases, '
        f'{args.rounds} {args.schedule.upper()} rounds): '
        f'base={aggregate["base_median_total_ms"]:.1f} ms  '
        f'head={aggregate["head_median_total_ms"]:.1f} ms  '
        f'paired_delta={_fmt_delta(aggregate["paired_median_delta_pct"])}  '
        f'ratio={aggregate["paired_ratio"]:.4f}x  '
        f'iqr={aggregate["paired_delta_iqr_pct"]:.2f}%  '
        f'mad={aggregate["paired_delta_mad_pct"]:.2f}%  '
        f'noise_floor=±{aggregate["noise_floor_pct"]:.2f}%  '
        f'verdict={aggregate["verdict"]}',
        flush=True,
    )

    if args.fail_on_regression and not args.self_noise and aggregate['verdict'] == 'regression':
        return 1
    return 0


if __name__ == '__main__':
    raise SystemExit(main())
