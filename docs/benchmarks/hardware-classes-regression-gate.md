# Three-Hardware-Class Benchmark History & Regression Gate

- **Tracks:** issue #62 (consolidating #33)
- **Related:** [ADR-0041](../adr/0041-v1-quality-gate-equivalence-with-the-ported-original.md) (section 6: performance is reported, not gated for v1.0), [ADR-0007](../adr/0007-correctness-and-performance-evidence.md), [ADR-0026](../adr/0026-codecs-in-one-repository-and-workspace.md), [M1 protocol](M1-protocol.md)
- **Tools:** [`scripts/bench/history.py`](../../scripts/bench/history.py), [`scripts/bench/test_history.py`](../../scripts/bench/test_history.py), [`.github/workflows/benchmark-history.yml`](../../.github/workflows/benchmark-history.yml)

## Purpose and policy

Ferrisma tracks ongoing end-to-end latency, batch throughput, and peak process memory across three native hardware classes rather than relying on one-off runs from a single development machine.

Per [ADR-0041 section 6](../adr/0041-v1-quality-gate-equivalence-with-the-ported-original.md#6-performance-is-reported-not-gated-d2-d3), **performance is reported rather than gated by default**. The CI workflow runs in `gate_mode=report` on `push` to `main` and on its weekly schedule, accumulating source-bound JSON history and calibrating each runner's empirical noise floor before any hard failure gate (`gate_mode=enforce`) is enabled.

## Three native hardware classes

| Hardware class | CI runner | Architecture | CLI build & codecs | Expected v1.0 SIMD scope | Optional post-v1.0 ISA extensions (recorded only) |
| --- | --- | --- | --- | --- | --- |
| `macos-arm64` | `macos-26` | Apple Silicon (`arm64`) | `ferrisma` (`--features cli,jpeg-xl-write`, AVIF enabled) | `NEON` | `dotprod`, `i8mm`, `bf16`, `fp16` |
| `linux-arm64-neoverse` | `ubuntu-24.04-arm` | Linux AArch64 (`aarch64`) | `cli_subset` (`jpeg-read,webp-read,webp-write,jpeg-xl-read,jpeg-xl-write,icc`; AVIF unavailable per ADR-0026) | `NEON` | `dotprod`, `i8mm`, `bf16`, `fp16`, `sve`, `sve2` |
| `linux-x86_64` | `ubuntu-24.04` | Linux x86-64 (`x86_64`) | `ferrisma` (`--features cli,jpeg-xl-write`, AVIF enabled) | `AVX2` (or `SSE4.1`/`SSE2` if absent) | `avx512f`, `avx512bw`, `avx512vl`, `avx512dq`, `avx512vnni` |

### Honest availability labeling

Every run record and Markdown report explicitly names the status of all three hardware classes:

- `ci_hosted`: collected inside GitHub Actions on a native runner.
- `dev_machine_only`: collected locally outside CI.
- `unavailable`: hardware class, codec (such as AVIF on `linux-arm64-neoverse`), or image size fixture was not executed; an explicit `unavailable_reason` is attached instead of silently omitting the row or substituting another host's numbers.

## Runtime ISA detection contract

`scripts/bench/history.py` detects host CPU and ISA capabilities directly at runtime:

- **Linux:** parses `/proc/cpuinfo` (`flags` on x86-64, `Features` plus `CPU implementer` / `CPU part` MIDR decoding on AArch64, with `lscpu` as a model-name fallback when `/proc/cpuinfo` omits `model name`).
- **macOS:** queries `sysctl -n` for `machdep.cpu.brand_string`, `hw.model`, `hw.physicalcpu`, `hw.logicalcpu`, `hw.memsize`, and `hw.optional.*` (`neon`, `FEAT_DotProd`, `FEAT_I8MM`, `FEAT_BF16`, `FEAT_FP16`, `FEAT_SVE`, `avx2_0`, `avx512f`, etc.).

**Hard invariant:** AVX-512 (and every other ISA extension) is **never inferred from a GitHub runner name, OS image, or CPU marketing string**. Every record sets `host.isa_detection_source` (`"/proc/cpuinfo"` or `"sysctl"`) and `host.avx512_inferred_from_runner: false`, and emits explicit booleans for `avx2`, `avx512f`, `neon`, `dotprod`, and `i8mm`.

## Source-bound evidence and metrics

Each run JSON (`schema_version: 1`) records:

- Provenance: `run_id`, `timestamp_utc`, `commit_sha`, `git_branch`, `git_dirty`, `host.rust_toolchain`, `benchmark_config.cli_sha256`, and per-workload `input_sha256`, `input_bytes`, `output_sha256`, `output_bytes`, `fixture_kind` (`photo` or `synthetic`), and raw `samples_ms`.
- Size classes: `1mp` (1280×853), `12mp` (committed `dog_exif_extended_xmp_icc.jpg`, 4032×3024, SHA-256 `fc67748b1f04aba4ae38476adae70bd9c6157ee0d86db1e93c05aca5815b42e4`), `24mp` (6000×4000), and `48mp` (8000×6000), plus a multi-image `batch` throughput workload.
- Metrics per workload:
  - `single_image_p50_ms` (nearest-rank 50th percentile wall latency, lower is better)
  - `single_image_p95_ms` (nearest-rank 95th percentile wall latency, lower is better)
  - `batch_throughput_img_s` (images per second, higher is better)
  - `peak_rss_mib` (maximum resident set size from `/usr/bin/time -v` on Linux or `/usr/bin/time -l` on macOS, lower is better)
  - `quality_scores` (optional; explicitly `null` with `quality_status: "not_measured"` when no perceptual scorer is run — never fabricated)

Note that when `--prepare-synthetic` generates deterministic `1mp`, `24mp`, `48mp`, or small batch JPEGs on CI runners (avoiding flaky external downloads during `push` to `main`), those workloads are explicitly tagged `fixture_kind: "synthetic"`. Real photographs can be supplied locally via `--corpus-dir`.

## Noise-calibrated regression gate

### Rolling history grouping

History entries are stored in append-only JSONL (`.jsonl`, or `.json` array) and grouped strictly by:

```text
(hardware_class, cpu_model, workload_id)
```

Grouping by exact `cpu_model` prevents false positives when hosted CI rotates runner silicon (for example, between AMD EPYC and Intel Xeon on `ubuntu-24.04`). History from other CPU models within the same `hardware_class` is excluded and named in the report.

### Threshold formula

For each metric over the most recent `window` matching runs (default `window = 20`), requiring at least `min_history_runs` runs (default `5`) before calibration:

1. Compute the rolling baseline median $M$.
2. Compute two scale-normalized robust dispersion estimators:
   - $\sigma_{\text{MAD}} = 1.4826 \times \text{median}(|x_i - M|)$
   - $\sigma_{\text{IQR}} = (Q_3 - Q_1) / 1.3489795$
3. Take the conservative noise floor percentage:
   $$\text{noise\_floor\_pct} = \frac{\max(\sigma_{\text{MAD}}, \sigma_{\text{IQR}})}{M} \times 100$$
4. Compute the effective regression threshold:
   $$\text{effective\_threshold\_pct} = \max(\text{min\_threshold\_pct},\ \text{noise\_multiplier} \times \text{noise\_floor\_pct})$$

Default parameters:
- `min_threshold_pct = 10.0` (latency and throughput)
- `rss_min_threshold_pct = 10.0` (peak RSS)
- `noise_multiplier = 3.0`
- `min_history_runs = 5`

A metric is flagged as `regression` only when its directional regression percentage exceeds `effective_threshold_pct`:
- Latency (`single_image_p50_ms`, `single_image_p95_ms`) and `peak_rss_mib`: $(x_{\text{current}} - M) / M \times 100 > \text{effective\_threshold\_pct}$.
- Throughput (`batch_throughput_img_s`): $(M - x_{\text{current}}) / M \times 100 > \text{effective\_threshold\_pct}$.

When fewer than `min_history_runs` matching runs exist, the metric is reported as `insufficient_history` (`UNCALIBRATED`) and never triggers a gate failure.

### Paired base-vs-head mode (`--paired`)

For controlled A/B checks on the same host (or interleaved base/head runs), pass `--paired --base BASE.json --run HEAD.json`:

- Verifies both runs share the exact same `(hardware_class, cpu_model)`; otherwise flags `incomparable_host: true` rather than comparing across different CPUs.
- Estimates the latency noise floor from within-run `samples_ms` dispersion when at least 3 samples are present, applying the same `max(min_threshold_pct, noise_multiplier * noise_floor_pct)` threshold.

### Gate modes

- `--gate-mode report` (default): writes JSON and Markdown reports (and optional `$GITHUB_STEP_SUMMARY`) and always exits `0`.
- `--gate-mode enforce`: exits `1` if one or more calibrated metrics exceed `effective_threshold_pct` (or if `--paired` receives mismatched hosts).

## Running locally

Run unit tests:

```sh
python3 -m unittest -v scripts/bench/test_history.py
```

Inspect runtime ISA detection on the current host:

```sh
python3 scripts/bench/history.py detect
```

Run a fast local smoke benchmark (without AVIF or with full `cli` features):

```sh
cargo build --release --locked -p ferrisma --example cli_subset \
  --features jpeg-read,webp-read,webp-write,icc

python3 scripts/bench/history.py run \
  --cli target/release/examples/cli_subset \
  --no-avif \
  --size-classes 1mp,12mp \
  --reps 3 \
  --warmups 1 \
  --batch-count 4 \
  --prepare-synthetic \
  --output target/bench-history/run-local.json

python3 scripts/bench/history.py evaluate \
  --run target/bench-history/run-local.json \
  --history target/bench-history/history.jsonl \
  --append-history \
  --gate-mode report \
  --markdown target/bench-history/report.md
```

Run a paired base-vs-head comparison:

```sh
python3 scripts/bench/history.py evaluate \
  --paired \
  --base target/bench-history/base.json \
  --run target/bench-history/head.json \
  --gate-mode enforce
```

## Calibration status (2026-12-08)

- **Hosted three-hardware-class calibration (`macos-26`, `ubuntu-24.04-arm`, `ubuntu-24.04`):** **not yet calibrated**. Live hosted history accumulation and empirical runner noise-floor measurement begin once `.github/workflows/benchmark-history.yml` is merged to `main` and runs across `push` and weekly `schedule` triggers. Until at least 5 matching runs accumulate per `(hardware_class, cpu_model, workload_id)`, hosted runs report `UNCALIBRATED` and operate in `report` mode.
- **Local smoke verification (`dev_machine_only`):** verified on 2026-12-08 on Apple M1 Ultra (`Mac13,2`, 20P/20L cores, macOS 27.2.1) with `sysctl` ISA detection (`neon=true`, `dotprod=true`, `fp16=true`, `i8mm=false`, `avx2=false`, `avx512f=false`, `v1_simd_scope=NEON`), live `cli_subset` execution on `1mp` (synthetic) and `12mp` (committed dog photo) plus small-image batch throughput, JSONL history append, and Markdown report generation with `linux-arm64-neoverse` and `linux-x86_64` explicitly labeled `unavailable`.
