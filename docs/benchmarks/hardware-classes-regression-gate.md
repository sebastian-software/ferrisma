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

## Live three-hardware-class verification & calibration status (2026-12-09)

### Verified live CI run (`48313780987`)

- **Workflow run:** [GitHub Actions run `48313780987`](https://github.com/sebastian-software/ferrisma/actions/runs/48313780987) (`workflow_dispatch` on `main`, commit `bae851411b2cbbb6a9e50c8e00596d883bf201e6`, `gate_mode=report`, `reps=3`, `warmups=1`, `batch_count=16`, toolchain `rustc 1.100.0-nightly (5a2be9f5f 2026-09-06)`)
- **Result:** All four jobs succeeded — `Benchmark (macos-arm64)` (`7m8s`), `Benchmark (linux-arm64)` (`2m21s`), `Benchmark (linux-x86_64)` (`3m38s`), and `Three-Hardware-Class Summary` (`12s`). All retained artifacts (`run-*.json`, `evaluation-*.json`, `history-*.jsonl`, `host-capabilities.json`, `report-*.md`, and `combined-summary.md`) were uploaded cleanly.

#### Runtime hardware & ISA detection across all three native runner classes

Every runner detected ISA flags directly at runtime (`avx512_inferred_from_runner: false`) and kept v1.0 dispatch within ADR-0041 scope (`neon` on ARM64, `avx2` on x86-64 even when host AVX-512 is present):

| Hardware class | Runner (`availability`) | CPU model (cores P/L, RAM) | OS / kernel | Detection source | AVX2 | AVX-512 | NEON | DotProd | I8MM | `v1_simd_scope` / CLI `kernel_level` | Optional extensions (`above_v1_scope`) |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `macos-arm64` | `macos-26` (`ci_hosted`) | `Apple M1 (Virtual)` (`VirtualMac2,1`, 3/3, 7168 MiB) | `macOS 26.7.2 (25G332)` / `25.6.0` | `sysctl` | no | no | yes | yes | no | `NEON` / `neon` | `dotprod`, `fp16` |
| `linux-arm64-neoverse` | `ubuntu-24.04-arm` (`ci_hosted`) | `Neoverse-N2` (MIDR `0x41`/`0xd49`, `neoverse_verified: true`, 4/4, 15941 MiB) | `Linux-7.0.0-1020-azure-aarch64-with-glibc2.39` | `/proc/cpuinfo` | no | no | yes | yes | yes | `NEON` / `neon` | `dotprod`, `i8mm`, `bf16`, `fp16`, `sve`, `sve2` |
| `linux-x86_64` | `ubuntu-24.04` (`ci_hosted`) | `Intel(R) Xeon(R) 6975P-C` (2/4, 15701 MiB) | `Linux-7.0.0-1018-aws-x86_64-with-glibc2.39` | `/proc/cpuinfo` | yes | yes | no | no | no | `AVX2` / `avx2` | `avx512f`, `avx512bw`, `avx512vl`, `avx512dq` |

CLI release binary SHA-256 prefixes recorded for `bae85141`: `3dfd0068d62e` (`macos-arm64`, `ferrisma`), `d6450d1bfc75` (`linux-arm64-neoverse`, `cli_subset`), and `0f0c4f9a23ff` (`linux-x86_64`, `ferrisma`).

#### Initial three-hardware-class measurements (`48313780987`, `reps=3`, `warmups=1`)

Synthetic `1mp`, `24mp`, and `48mp` inputs produced identical SHA-256 digests across all three OS/CPU runner classes (`3800d06e...`, `03c6acbe...`, `eed5633c...`), while `12mp` used the committed photograph `dog_exif_extended_xmp_icc.jpg` (`fc67748b...`). Per ADR-0026, AVIF write workloads on `linux-arm64-neoverse` are explicitly marked `unavailable`.

| Workload | Fixture | `macos-arm64` (`Apple M1 (Virtual)`) p50 / p95 / peak RSS | `linux-arm64-neoverse` (`Neoverse-N2`) p50 / p95 / peak RSS | `linux-x86_64` (`Intel Xeon 6975P-C`) p50 / p95 / peak RSS |
| --- | --- | --- | --- | --- |
| `1mp/jpeg_to_webp_resize` | `synthetic` (1280×853 → 640×427) | `179.85` / `192.05 ms` / `12.17 MiB` | `60.68` / `61.69 ms` / `10.36 MiB` | `54.85` / `55.64 ms` / `13.50 MiB` |
| `1mp/jpeg_to_avif_resize` | `synthetic` (1280×853 → 640×427) | `229.31` / `234.76 ms` / `21.33 MiB` | `unavailable` (ADR-0026) | `88.68` / `88.94 ms` / `24.18 MiB` |
| `12mp/jpeg_to_webp_resize` | `photo` (4032×3024 → 1600×1067) | `559.67` / `590.75 ms` / `71.09 MiB` | `286.45` / `286.89 ms` / `55.72 MiB` | `260.57` / `260.72 ms` / `58.76 MiB` |
| `12mp/jpeg_to_avif_resize` | `photo` (4032×3024 → 1600×1067) | `384.81` / `430.32 ms` / `85.16 MiB` | `unavailable` (ADR-0026) | `267.64` / `268.79 ms` / `67.23 MiB` |
| `24mp/jpeg_to_webp_resize` | `synthetic` (6000×4000 → 1600×1067) | `775.67` / `807.30 ms` / `61.97 MiB` | `459.64` / `480.82 ms` / `51.20 MiB` | `441.11` / `441.81 ms` / `54.08 MiB` |
| `24mp/jpeg_to_avif_resize` | `synthetic` (6000×4000 → 1600×1067) | `1145.37` / `1227.69 ms` / `86.92 MiB` | `unavailable` (ADR-0026) | `597.28` / `600.20 ms` / `82.11 MiB` |
| `48mp/jpeg_to_webp_resize` | `synthetic` (8000×6000 → 1600×1067) | `953.56` / `1000.05 ms` / `77.59 MiB` | `586.55` / `587.35 ms` / `65.69 MiB` | `580.14` / `581.40 ms` / `68.91 MiB` |
| `48mp/jpeg_to_avif_resize` | `synthetic` (8000×6000 → 1600×1067) | `1185.10` / `1221.84 ms` / `105.62 MiB` | `unavailable` (ADR-0026) | `694.87` / `696.08 ms` / `97.56 MiB` |

Multi-image batch throughput (`batch/small_jpeg_to_webp_320w`, 16 synthetic 640×427 JPEGs → 320×213 WebP, single-threaded transform/encode):

| Hardware class | Batch throughput | Peak RSS |
| --- | ---: | ---: |
| `macos-arm64` (`Apple M1 (Virtual)`) | `23.58 img/s` | `5.58 MiB` |
| `linux-arm64-neoverse` (`Neoverse-N2`) | `49.33 img/s` | `5.68 MiB` |
| `linux-x86_64` (`Intel(R) Xeon(R) 6975P-C`) | `59.54 img/s` | `8.76 MiB` |

### History accumulation, silicon isolation, and noise-floor calibration

- **Rolling history persistence verified:** Through `actions/cache`, all three hardware classes already retained prior `main` runs (`48311893391` on `842c7651`, `48313407669` on `bae85141`) and appended `48313780987`, reaching 3 total JSONL history entries per hardware class.
- **Per-CPU silicon isolation verified live:** On `ubuntu-24.04`, run `48311893391` executed on `AMD EPYC 9V45 96-Core Processor` while runs `48313407669` and `48313780987` executed on `Intel(R) Xeon(R) 6975P-C`. During evaluation, `scripts/bench/history.py` automatically excluded the AMD EPYC history entry from the Intel Xeon comparison and surfaced it in the Markdown report rather than mixing runner silicon.
- **Multi-run noise-floor calibration in progress:** Because calibration requires `min_history_runs = 5` matching `(hardware_class, cpu_model)` runs, run `48313780987` evaluated against 2 prior matching runs on `macos-arm64`, 2 on `linux-arm64-neoverse`, and 1 on `linux-x86_64` (`UNCALIBRATED (2/5)` and `UNCALIBRATED (1/5)`, 0 calibrated regressions). After appending `48313780987`, matching history counts stand at 3/5 (`Apple M1 (Virtual)`), 3/5 (`Neoverse-N2`), and 2/5 (`Intel(R) Xeon(R) 6975P-C`), and will cross the 5-run threshold automatically via ongoing `push` to `main` and weekly Monday `schedule` runs.
- **Policy & separable follow-up for `gate_mode=enforce`:** Per [ADR-0041 section 6](../adr/0041-v1-quality-gate-equivalence-with-the-ported-original.md#6-performance-is-reported-not-gated-d2-d3), performance runs in `gate_mode=report` by default for v1.0 while `gate_mode=enforce` is already implemented, tested, and manually dispatchable via `workflow_dispatch`. Switching the default `main`/scheduled trigger from `report` to `enforce` is intentionally a separate post-v1.0 policy follow-up once at least 5–10 weekly/`main` runs per `(hardware_class, cpu_model)` quantify real hosted runner jitter (notably higher run-to-run spread on virtualized `macos-26` Apple M1 than on the Linux runners) and any default-gating policy change is recorded alongside ADR-0041.
- **Earlier local smoke verification (`dev_machine_only`, 2026-12-08):** Verified locally on Apple M1 Ultra (`Mac13,2`, 20P/20L cores, macOS 27.2.1) with `sysctl` ISA detection (`neon=true`, `dotprod=true`, `fp16=true`, `i8mm=false`, `avx2=false`, `avx512f=false`, `v1_simd_scope=NEON`), `cli_subset` on `1mp`/`12mp`/batch, JSONL append, and honest `unavailable` labeling for non-local hardware classes.
