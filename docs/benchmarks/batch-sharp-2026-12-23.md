# Batch Processing Benchmark Record: Ferrisma Rust & Node vs. Sharp (2026-12-23)

Interleaved within-run comparison across all four canonical scenarios in [batch-sharp-suite.md](batch-sharp-suite.md), executed on GitHub Actions run [`51323032092`](https://github.com/sebastian-software/ferrisma/actions/runs/51323032092).

## Provenance

- **Date (UTC):** `2026-12-23`
- **Commit:** `baab77a1`
- **Workflow:** [`.github/workflows/bench-batch-sharp.yml`](../../.github/workflows/bench-batch-sharp.yml) (run [`51323032092`](https://github.com/sebastian-software/ferrisma/actions/runs/51323032092))
- **Corpus:** `sebastian-software/ferrisma-assets@v1` (`batch/mixed`: 80 images, 77.11 MP for `thumb-webp`, `thumb-avif`, `resize-webp`; `batch/high-mp`: 4 camera originals, 150.39 MP for `responsive-fanout`)
- **Execution:** `interleaved` (forward/reverse alternation per round), `--io memory`, `3` timed repetitions + `1` warmup
- **Versions:** Ferrisma `0.4.0` (Rust + experimental Node.js N-API), Sharp `0.35.6` (libvips `8.18.8`, aom `3.15.3`, libwebp `1.6.0`)
- **Encoder settings:** WebP `q=80.0`, method/effort `4`; AVIF 8-bit `4:2:0` Ferrisma `q=60` speed `6` vs. Sharp `q=50` effort `4` (each tool keeps its own encoder effort; output sizes are reported alongside wall time)
- **Fairness tracks (ADR-0007):** `parity` configures Sharp for linear-light `pipelineColourspace("scrgb")`, Lanczos3, `fastShrinkOnLoad: false`, and two-step ICC conversion on ICC-tagged inputs. `defaults` shows Sharp's out-of-the-box gamma-space resize with `fastShrinkOnLoad: true` strictly as labeled context (not pixel-equivalent to linear-light output).
- **Reproduction:** trigger `bench-batch-sharp.yml` via `workflow_dispatch` with `corpus_profile=assets-repo`, `assets_ref=v1`, `io=memory`, `reps=3`, `include_node=true`.

## Linux x86-64 (`ubuntu-24.04`)

- **Host:** `Linux-7.0.0-1018-aws-x86_64-with-glibc2.39` (`x86_64`, `4` logical CPUs)
- **Timestamp (UTC):** `2026-12-23T11:45:15Z`

### Scenario: `thumb-webp`

Input: `80` images (`77.11` MP total) -> `80` outputs per pass.

| Config | Mode | Median wall (s) | Throughput (img/s) | Outputs/s | Input MP/s | Item p50 / p95 (ms) | Output MiB | Peak RSS (MiB) | Load (before->after) | Dim parity |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | --- | --- |
| `ferrisma (Engine 4t)` (baseline) | `parity` | 0.816 | 98.1 | 98.1 | 94.5 | 39.5 / 63.8 | 2.43 | 59.9 | 4.60 -> 4.75 | OK |
| `ferrisma-node (Engine 4t)` (1.00x wall) | `parity` | 0.819 | 97.7 | 97.7 | 94.2 | 39.0 / 63.0 | 2.43 | 134.5 | 4.60 -> 4.77 | OK |
| `sharp default 4xauto` (1.73x wall) | `parity` | 1.407 | 56.8 | 56.8 | 58.5 | 67.0 / 98.8 | 2.19 | 466.8 | 4.60 -> 4.77 | OK |
| `sharp tuned 4x1` (1.71x wall) | `parity` | 1.397 | 57.3 | 57.3 | 58.9 | 65.3 / 95.3 | 2.19 | 462.9 | 4.63 -> 4.87 | OK |
| `sharp default 4xauto` (1.12x wall) | `defaults` | 0.914 | 87.6 | 87.6 | 90.1 | 41.8 / 69.7 | 2.13 | 313.9 | 4.66 -> 4.87 | OK |
| `sharp tuned 4x1` (1.11x wall) | `defaults` | 0.903 | 88.6 | 88.6 | 91.2 | 41.1 / 69.8 | 2.13 | 302.8 | 4.66 -> 4.80 | OK |

Ferrisma per-item stage medians: open `0.02 ms`, decode `5.02 ms`, transform `6.33 ms`, encode `25.07 ms`; peak managed `8.7 MiB`.

### Scenario: `thumb-avif`

Input: `80` images (`77.11` MP total) -> `80` outputs per pass.

| Config | Mode | Median wall (s) | Throughput (img/s) | Outputs/s | Input MP/s | Item p50 / p95 (ms) | Output MiB | Peak RSS (MiB) | Load (before->after) | Dim parity |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | --- | --- |
| `ferrisma (Engine 4t)` (baseline) | `parity` | 2.668 | 30.0 | 30.0 | 28.9 | 129.2 / 193.1 | 1.49 | 85.4 | 4.80 -> 4.66 | OK |
| `ferrisma-node (Engine 4t)` (0.99x wall) | `parity` | 2.638 | 30.3 | 30.3 | 29.2 | 125.9 / 189.1 | 1.49 | 168.4 | 4.82 -> 4.77 | OK |
| `sharp default 4xauto` (5.44x wall) | `parity` | 14.514 | 5.5 | 5.5 | 5.7 | 728.0 / 1035.9 | 1.02 | 441.4 | 4.91 -> 5.06 | OK |
| `sharp tuned 4x1` (5.45x wall) | `parity` | 14.526 | 5.5 | 5.5 | 5.7 | 725.9 / 1047.7 | 1.02 | 451.6 | 4.78 -> 5.12 | OK |
| `sharp default 4xauto` (5.22x wall) | `defaults` | 13.921 | 5.7 | 5.7 | 5.9 | 694.2 / 999.5 | 0.98 | 330.8 | 4.74 -> 4.68 | OK |
| `sharp tuned 4x1` (5.21x wall) | `defaults` | 13.907 | 5.8 | 5.8 | 5.9 | 696.9 / 1005.6 | 0.98 | 326.3 | 4.86 -> 4.57 | OK |

Ferrisma per-item stage medians: open `0.03 ms`, decode `4.94 ms`, transform `6.35 ms`, encode `115.10 ms`; peak managed `8.4 MiB`.

### Scenario: `resize-webp`

Input: `80` images (`77.11` MP total) -> `80` outputs per pass.

| Config | Mode | Median wall (s) | Throughput (img/s) | Outputs/s | Input MP/s | Item p50 / p95 (ms) | Output MiB | Peak RSS (MiB) | Load (before->after) | Dim parity |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | --- | --- |
| `ferrisma (Engine 4t)` (baseline) | `parity` | 3.342 | 23.9 | 23.9 | 23.1 | 164.6 / 218.6 | 10.80 | 79.2 | 4.57 -> 4.92 | OK |
| `ferrisma-node (Engine 4t)` (0.99x wall) | `parity` | 3.312 | 24.2 | 24.2 | 23.3 | 162.2 / 215.7 | 10.80 | 163.6 | 4.70 -> 5.01 | OK |
| `sharp default 4xauto` (1.07x wall) | `parity` | 3.564 | 22.4 | 22.4 | 23.1 | 175.0 / 241.2 | 10.57 | 455.7 | 4.81 -> 4.93 | OK |
| `sharp tuned 4x1` (1.07x wall) | `parity` | 3.559 | 22.5 | 22.5 | 23.1 | 176.4 / 239.8 | 10.57 | 472.7 | 4.68 -> 4.86 | OK |
| `sharp default 4xauto` (0.86x wall) | `defaults` | 2.862 | 28.0 | 28.0 | 28.8 | 136.6 / 194.1 | 10.41 | 365.6 | 4.63 -> 5.04 | OK |
| `sharp tuned 4x1` (0.86x wall) | `defaults` | 2.865 | 27.9 | 27.9 | 28.7 | 137.5 / 195.8 | 10.41 | 357.9 | 4.58 -> 5.11 | OK |

Ferrisma per-item stage medians: open `0.03 ms`, decode `5.70 ms`, transform `21.59 ms`, encode `136.20 ms`; peak managed `15.1 MiB`.

### Scenario: `responsive-fanout`

Input: `4` images (`150.39` MP total) -> `40` outputs per pass.

| Config | Mode | Median wall (s) | Throughput (img/s) | Outputs/s | Input MP/s | Item p50 / p95 (ms) | Output MiB | Peak RSS (MiB) | Load (before->after) | Dim parity |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | --- | --- |
| `ferrisma (Recipe batch, 4t)` (baseline) | `parity` | 2.938 | 1.4 | 13.6 | 51.2 | 808.6 / 2006.3 | 2.16 | 478.7 | 5.11 -> 6.20 | OK |
| `ferrisma (Recipe 1xall, 4t)` (1.26x wall) | `parity` | 3.690 | 1.1 | 10.8 | 40.8 | 714.4 / 1212.1 | 2.16 | 350.6 | 5.10 -> 6.11 | OK |
| `ferrisma (Recipe 4x1, 4t)` (1.05x wall) | `parity` | 3.071 | 1.3 | 13.0 | 49.0 | 2159.1 / 3070.7 | 2.16 | 562.2 | 4.84 -> 6.02 | OK |
| `ferrisma-node (Recipe batch, 4t)` (1.00x wall) | `parity` | 2.930 | 1.4 | 13.7 | 51.3 | 781.6 / 1990.4 | 2.16 | 592.6 | 4.77 -> 6.01 | OK |
| `sharp 1xall` (5.09x wall) | `parity` | 14.945 | 0.3 | 2.7 | 10.1 | 3227.9 / 4898.7 | 1.77 | 3670.6 | 4.71 -> 7.01 | OK |
| `sharp 4x1` (5.19x wall) | `parity` | 15.245 | 0.3 | 2.6 | 9.9 | 9047.8 / 15244.8 | 1.76 | 3761.6 | 6.81 -> 5.91 | OK |
| `sharp 1xall` (4.50x wall) | `defaults` | 13.225 | 0.3 | 3.0 | 11.4 | 2695.6 / 5100.6 | 1.70 | 1592.2 | 5.92 -> 7.18 | OK |
| `sharp 4x1` (4.62x wall) | `defaults` | 13.574 | 0.3 | 2.9 | 11.1 | 9051.3 / 13573.8 | 1.70 | 1631.0 | 7.75 -> 5.94 | OK |

Ferrisma Recipe stats: decoder requests `4`, resize executions `20`, shared intermediate reuses `20`, peak managed `296.6 MiB`.

## Linux ARM64 (`ubuntu-24.04-arm`)

- **Host:** `Linux-7.0.0-1020-azure-aarch64-with-glibc2.39` (`aarch64`, `4` logical CPUs)
- **Timestamp (UTC):** `2026-12-23T11:43:01Z`

### Scenario: `thumb-webp`

Input: `80` images (`77.11` MP total) -> `80` outputs per pass.

| Config | Mode | Median wall (s) | Throughput (img/s) | Outputs/s | Input MP/s | Item p50 / p95 (ms) | Output MiB | Peak RSS (MiB) | Load (before->after) | Dim parity |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | --- | --- |
| `ferrisma (Engine 4t)` (baseline) | `parity` | 0.566 | 141.3 | 141.3 | 136.2 | 26.9 / 42.4 | 2.43 | 56.0 | 4.73 -> 5.08 | OK |
| `ferrisma-node (Engine 4t)` (0.99x wall) | `parity` | 0.558 | 143.4 | 143.4 | 138.2 | 26.3 / 41.5 | 2.43 | 131.8 | 4.73 -> 5.08 | OK |
| `sharp default 4xauto` (1.73x wall) | `parity` | 0.977 | 81.9 | 81.9 | 84.2 | 46.2 / 71.2 | 2.19 | 463.5 | 4.73 -> 5.07 | OK |
| `sharp tuned 4x1` (1.72x wall) | `parity` | 0.976 | 82.0 | 82.0 | 84.4 | 47.4 / 67.9 | 2.19 | 464.0 | 4.91 -> 5.07 | OK |
| `sharp default 4xauto` (1.36x wall) | `defaults` | 0.767 | 104.2 | 104.2 | 107.2 | 36.7 / 53.3 | 2.13 | 297.0 | 4.91 -> 5.07 | OK |
| `sharp tuned 4x1` (1.35x wall) | `defaults` | 0.766 | 104.4 | 104.4 | 107.4 | 36.0 / 56.2 | 2.13 | 304.1 | 4.91 -> 5.07 | OK |

Ferrisma per-item stage medians: open `0.01 ms`, decode `3.85 ms`, transform `3.44 ms`, encode `18.34 ms`; peak managed `8.7 MiB`.

### Scenario: `thumb-avif`

Input: `80` images (`77.11` MP total) -> `80` outputs per pass.

| Config | Mode | Median wall (s) | Throughput (img/s) | Outputs/s | Input MP/s | Item p50 / p95 (ms) | Output MiB | Peak RSS (MiB) | Load (before->after) | Dim parity |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | --- | --- |
| `ferrisma (Engine 4t)` (baseline) | `parity` | 1.495 | 53.5 | 53.5 | 51.6 | 72.3 / 104.8 | 1.49 | 80.7 | 5.07 -> 5.10 | OK |
| `ferrisma-node (Engine 4t)` (0.99x wall) | `parity` | 1.487 | 53.8 | 53.8 | 51.9 | 71.6 / 103.8 | 1.49 | 163.6 | 5.07 -> 5.17 | OK |
| `sharp default 4xauto` (4.51x wall) | `parity` | 6.737 | 11.9 | 11.9 | 12.2 | 332.5 / 469.0 | 1.02 | 440.8 | 5.14 -> 5.06 | OK |
| `sharp tuned 4x1` (4.48x wall) | `parity` | 6.703 | 11.9 | 11.9 | 12.3 | 325.0 / 468.0 | 1.02 | 440.8 | 5.02 -> 4.91 | OK |
| `sharp default 4xauto` (4.32x wall) | `defaults` | 6.465 | 12.4 | 12.4 | 12.7 | 321.9 / 447.7 | 0.98 | 303.9 | 5.17 -> 4.78 | OK |
| `sharp tuned 4x1` (4.33x wall) | `defaults` | 6.475 | 12.4 | 12.4 | 12.7 | 321.0 / 448.3 | 0.98 | 327.5 | 4.91 -> 4.74 | OK |

Ferrisma per-item stage medians: open `0.01 ms`, decode `3.83 ms`, transform `3.44 ms`, encode `63.83 ms`; peak managed `8.4 MiB`.

### Scenario: `resize-webp`

Input: `80` images (`77.11` MP total) -> `80` outputs per pass.

| Config | Mode | Median wall (s) | Throughput (img/s) | Outputs/s | Input MP/s | Item p50 / p95 (ms) | Output MiB | Peak RSS (MiB) | Load (before->after) | Dim parity |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | --- | --- |
| `ferrisma (Engine 4t)` (baseline) | `parity` | 2.413 | 33.2 | 33.2 | 32.0 | 117.9 / 151.5 | 10.80 | 77.8 | 4.74 -> 4.86 | OK |
| `ferrisma-node (Engine 4t)` (0.97x wall) | `parity` | 2.343 | 34.1 | 34.1 | 32.9 | 115.7 / 144.7 | 10.80 | 159.5 | 4.92 -> 4.79 | OK |
| `sharp default 4xauto` (1.13x wall) | `parity` | 2.737 | 29.2 | 29.2 | 30.1 | 135.6 / 177.1 | 10.57 | 474.0 | 5.09 -> 4.90 | OK |
| `sharp tuned 4x1` (1.14x wall) | `parity` | 2.747 | 29.1 | 29.1 | 30.0 | 135.0 / 175.9 | 10.57 | 461.0 | 5.08 -> 4.91 | OK |
| `sharp default 4xauto` (1.01x wall) | `defaults` | 2.448 | 32.7 | 32.7 | 33.6 | 119.0 / 158.8 | 10.41 | 352.9 | 4.99 -> 4.92 | OK |
| `sharp tuned 4x1` (1.01x wall) | `defaults` | 2.449 | 32.7 | 32.7 | 33.6 | 118.9 / 157.7 | 10.41 | 363.1 | 4.91 -> 4.84 | OK |

Ferrisma per-item stage medians: open `0.01 ms`, decode `4.46 ms`, transform `10.15 ms`, encode `102.81 ms`; peak managed `15.1 MiB`.

### Scenario: `responsive-fanout`

Input: `4` images (`150.39` MP total) -> `40` outputs per pass.

| Config | Mode | Median wall (s) | Throughput (img/s) | Outputs/s | Input MP/s | Item p50 / p95 (ms) | Output MiB | Peak RSS (MiB) | Load (before->after) | Dim parity |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | --- | --- |
| `ferrisma (Recipe batch, 4t)` (baseline) | `parity` | 2.043 | 2.0 | 19.6 | 73.6 | 508.1 / 1398.9 | 2.16 | 449.0 | 4.84 -> 5.65 | OK |
| `ferrisma (Recipe 1xall, 4t)` (1.23x wall) | `parity` | 2.507 | 1.6 | 16.0 | 60.0 | 473.8 / 826.1 | 2.16 | 357.9 | 4.53 -> 5.28 | OK |
| `ferrisma (Recipe 4x1, 4t)` (1.18x wall) | `parity` | 2.407 | 1.7 | 16.6 | 62.5 | 1397.2 / 2406.5 | 2.16 | 558.7 | 4.33 -> 5.26 | OK |
| `ferrisma-node (Recipe batch, 4t)` (0.95x wall) | `parity` | 1.944 | 2.1 | 20.6 | 77.4 | 743.9 / 1325.3 | 2.16 | 617.9 | 4.33 -> 5.32 | OK |
| `sharp 1xall` (3.89x wall) | `parity` | 7.952 | 0.5 | 5.0 | 18.9 | 1644.2 / 2508.2 | 1.77 | 3746.8 | 4.14 -> 7.33 | OK |
| `sharp 4x1` (4.10x wall) | `parity` | 8.368 | 0.5 | 4.8 | 18.0 | 4984.2 / 8368.3 | 1.76 | 3801.9 | 5.63 -> 7.04 | OK |
| `sharp 1xall` (3.72x wall) | `defaults` | 7.599 | 0.5 | 5.3 | 19.8 | 1440.3 / 2934.1 | 1.70 | 1584.2 | 5.72 -> 7.81 | OK |
| `sharp 4x1` (4.00x wall) | `defaults` | 8.166 | 0.5 | 4.9 | 18.4 | 5054.5 / 8165.8 | 1.70 | 1625.4 | 5.95 -> 6.89 | OK |

Ferrisma Recipe stats: decoder requests `4`, resize executions `20`, shared intermediate reuses `20`, peak managed `268.4 MiB`.

## macOS ARM64 (`macos-26`)

- **Host:** `macOS-26.7.3-arm64-arm-64bit-Mach-O` (`arm64`, `3` logical CPUs)
- **Timestamp (UTC):** `2026-12-23T11:51:51Z`

### Scenario: `thumb-webp`

Input: `80` images (`77.11` MP total) -> `80` outputs per pass.

| Config | Mode | Median wall (s) | Throughput (img/s) | Outputs/s | Input MP/s | Item p50 / p95 (ms) | Output MiB | Peak RSS (MiB) | Load (before->after) | Dim parity |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | --- | --- |
| `ferrisma (Engine 3t)` (baseline) | `parity` | 1.057 | 75.7 | 75.7 | 72.9 | 37.8 / 57.0 | 2.43 | 61.5 | 56.85 -> 49.79 | OK |
| `ferrisma-node (Engine 3t)` (0.98x wall) | `parity` | 1.032 | 77.6 | 77.6 | 74.8 | 37.2 / 53.0 | 2.43 | 132.3 | 57.50 -> 48.21 | OK |
| `sharp default 4xauto` (1.58x wall) | `parity` | 1.675 | 47.8 | 47.8 | 49.1 | 69.7 / 135.8 | 2.19 | 302.4 | 57.50 -> 48.21 | OK |
| `sharp tuned 3x1` (1.52x wall) | `parity` | 1.606 | 49.8 | 49.8 | 51.2 | 57.2 / 82.4 | 2.19 | 257.6 | 55.30 -> 46.99 | OK |
| `sharp default 4xauto` (1.09x wall) | `defaults` | 1.149 | 69.6 | 69.6 | 71.6 | 49.6 / 108.1 | 2.13 | 185.6 | 55.43 -> 46.11 | OK |
| `sharp tuned 3x1` (1.20x wall) | `defaults` | 1.269 | 63.1 | 63.1 | 64.9 | 41.6 / 78.1 | 2.13 | 168.9 | 56.28 -> 46.11 | OK |

Ferrisma per-item stage medians: open `0.03 ms`, decode `5.39 ms`, transform `5.77 ms`, encode `25.07 ms`; peak managed `8.7 MiB`.

### Scenario: `thumb-avif`

Input: `80` images (`77.11` MP total) -> `80` outputs per pass.

| Config | Mode | Median wall (s) | Throughput (img/s) | Outputs/s | Input MP/s | Item p50 / p95 (ms) | Output MiB | Peak RSS (MiB) | Load (before->after) | Dim parity |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | --- | --- |
| `ferrisma (Engine 3t)` (baseline) | `parity` | 2.621 | 30.5 | 30.5 | 29.4 | 98.2 / 147.7 | 1.49 | 77.7 | 46.11 -> 49.90 | OK |
| `ferrisma-node (Engine 3t)` (1.09x wall) | `parity` | 2.846 | 28.1 | 28.1 | 27.1 | 102.6 / 150.3 | 1.49 | 145.1 | 44.90 -> 49.98 | OK |
| `sharp default 4xauto` (4.45x wall) | `parity` | 11.660 | 6.9 | 6.9 | 7.1 | 569.5 / 909.0 | 1.03 | 298.9 | 43.71 -> 51.69 | OK |
| `sharp tuned 3x1` (4.65x wall) | `parity` | 12.190 | 6.6 | 6.6 | 6.8 | 444.2 / 703.4 | 1.02 | 263.4 | 38.37 -> 52.31 | OK |
| `sharp default 4xauto` (4.57x wall) | `defaults` | 11.973 | 6.7 | 6.7 | 6.9 | 584.8 / 1035.5 | 0.99 | 205.3 | 35.26 -> 54.22 | OK |
| `sharp tuned 3x1` (4.68x wall) | `defaults` | 12.273 | 6.5 | 6.5 | 6.7 | 465.7 / 715.9 | 0.98 | 179.6 | 34.49 -> 53.09 | OK |

Ferrisma per-item stage medians: open `0.03 ms`, decode `5.00 ms`, transform `4.76 ms`, encode `83.76 ms`; peak managed `8.4 MiB`.

### Scenario: `resize-webp`

Input: `80` images (`77.11` MP total) -> `80` outputs per pass.

| Config | Mode | Median wall (s) | Throughput (img/s) | Outputs/s | Input MP/s | Item p50 / p95 (ms) | Output MiB | Peak RSS (MiB) | Load (before->after) | Dim parity |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | --- | --- |
| `ferrisma (Engine 3t)` (baseline) | `parity` | 4.129 | 19.4 | 19.4 | 18.7 | 155.9 / 208.1 | 10.80 | 81.6 | 53.09 -> 47.08 | OK |
| `ferrisma-node (Engine 3t)` (1.10x wall) | `parity` | 4.529 | 17.7 | 17.7 | 17.0 | 165.3 / 218.0 | 10.80 | 161.1 | 52.07 -> 48.00 | OK |
| `sharp default 4xauto` (1.10x wall) | `parity` | 4.545 | 17.6 | 17.6 | 18.1 | 211.0 / 359.9 | 10.57 | 293.3 | 51.42 -> 48.14 | OK |
| `sharp tuned 3x1` (1.00x wall) | `parity` | 4.118 | 19.4 | 19.4 | 20.0 | 150.7 / 210.8 | 10.57 | 267.9 | 50.08 -> 47.36 | OK |
| `sharp default 4xauto` (1.00x wall) | `defaults` | 4.129 | 19.4 | 19.4 | 19.9 | 191.8 / 385.1 | 10.41 | 223.1 | 49.37 -> 47.57 | OK |
| `sharp tuned 3x1` (0.85x wall) | `defaults` | 3.515 | 22.8 | 22.8 | 23.4 | 128.4 / 186.3 | 10.41 | 213.4 | 48.94 -> 47.61 | OK |

Ferrisma per-item stage medians: open `0.03 ms`, decode `5.92 ms`, transform `15.56 ms`, encode `131.07 ms`; peak managed `15.1 MiB`.

### Scenario: `responsive-fanout`

Input: `4` images (`150.39` MP total) -> `40` outputs per pass.

| Config | Mode | Median wall (s) | Throughput (img/s) | Outputs/s | Input MP/s | Item p50 / p95 (ms) | Output MiB | Peak RSS (MiB) | Load (before->after) | Dim parity |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | --- | --- |
| `ferrisma (Recipe batch, 3t)` (1.06x wall) | `parity` | 3.899 | 1.0 | 10.3 | 38.6 | 702.2 / 1541.2 | 2.16 | 446.8 | 47.61 -> 24.08 | OK |
| `ferrisma (Recipe 1xall, 3t)` (1.06x wall) | `parity` | 3.883 | 1.0 | 10.3 | 38.7 | 717.6 / 1250.8 | 2.16 | 396.6 | 45.64 -> 24.39 | OK |
| `ferrisma (Recipe 4x1, 3t)` (baseline) | `parity` | 3.676 | 1.1 | 10.9 | 40.9 | 2432.0 / 3675.6 | 2.16 | 640.3 | 44.14 -> 24.77 | OK |
| `ferrisma-node (Recipe batch, 3t)` (1.11x wall) | `parity` | 4.068 | 1.0 | 9.8 | 37.0 | 680.1 / 1676.1 | 2.16 | 545.0 | 43.79 -> 24.91 | OK |
| `sharp 1xall` (4.42x wall) | `parity` | 16.237 | 0.2 | 2.5 | 9.3 | 3612.8 / 5366.4 | 1.76 | 3090.3 | 42.18 -> 21.95 | OK |
| `sharp 4x1` (4.69x wall) | `parity` | 17.230 | 0.2 | 2.3 | 8.7 | 10919.1 / 17229.6 | 1.76 | 3289.6 | 44.33 -> 16.89 | OK |
| `sharp 1xall` (3.81x wall) | `defaults` | 14.020 | 0.3 | 2.9 | 10.7 | 2469.2 / 5451.5 | 1.70 | 1007.3 | 39.65 -> 15.39 | OK |
| `sharp 4x1` (3.69x wall) | `defaults` | 13.553 | 0.3 | 3.0 | 11.1 | 9405.1 / 13552.7 | 1.70 | 1128.4 | 34.50 -> 14.53 | OK |

Ferrisma Recipe stats: decoder requests `4`, resize executions `20`, shared intermediate reuses `20`, peak managed `268.4 MiB`.
