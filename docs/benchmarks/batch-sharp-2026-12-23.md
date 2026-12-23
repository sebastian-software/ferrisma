# Batch Processing Benchmark Record: Ferrisma Rust & Node vs. Sharp (2026-12-23)

Interleaved within-run comparison across all four canonical scenarios in [batch-sharp-suite.md](batch-sharp-suite.md), executed on GitHub Actions run [`51345075515`](https://github.com/sebastian-software/ferrisma/actions/runs/51345075515).

## Provenance

- **Date (UTC):** `2026-12-23`
- **Commit:** `a41da6d9`
- **Workflow:** [`.github/workflows/bench-batch-sharp.yml`](../../.github/workflows/bench-batch-sharp.yml) (run [`51345075515`](https://github.com/sebastian-software/ferrisma/actions/runs/51345075515))
- **Corpus:** `sebastian-software/ferrisma-assets@v1` (`batch/mixed`: 80 images, 77.11 MP for `thumb-webp`, `thumb-avif`, `resize-webp`; `batch/high-mp`: 4 camera originals, 150.39 MP for `responsive-fanout`)
- **Execution:** `interleaved` (forward/reverse alternation per round), `--io memory`, `3` timed repetitions + `1` warmup
- **Versions:** Ferrisma `0.4.0` (Rust + experimental Node.js N-API), Sharp `0.35.6` (libvips `8.18.8`, aom `3.15.3`, libwebp `1.6.0`), `@napi-rs/image` `1.16.1`, Rust DIY `image-0.25+fir-5.1`, `@imagemagick/magick-wasm` `0.0.47`
- **Encoder settings:** WebP `q=80.0`, method/effort `4`; AVIF 8-bit `4:2:0` Ferrisma `q=60` speed `6` vs. Sharp `q=50` effort `4` (each tool keeps its own encoder effort; output sizes are reported alongside wall time)
- **Fairness tracks (ADR-0007):** `parity` configures Sharp for linear-light `pipelineColourspace("scrgb")`, Lanczos3, `fastShrinkOnLoad: false`, and two-step ICC conversion on ICC-tagged inputs. `defaults` shows Sharp's out-of-the-box gamma-space resize with `fastShrinkOnLoad: true` strictly as labeled context (not pixel-equivalent to linear-light output).
- **Reproduction:** trigger `bench-batch-sharp.yml` via `workflow_dispatch` with `corpus_profile=assets-repo`, `assets_ref=v1`, `io=memory`, `reps=3`, `include_node=true`.

## Linux x86-64 (`ubuntu-24.04`)

- **Host:** `Linux-7.0.0-1020-azure-x86_64-with-glibc2.39` (`x86_64`, `4` logical CPUs)
- **Timestamp (UTC):** `2026-12-23T13:42:04Z`

### Scenario: `thumb-webp`

Input: `80` images (`77.11` MP total) -> `80` outputs per pass.

| Config | Mode | Median wall (s) | Throughput (img/s) | Outputs/s | Input MP/s | Item p50 / p95 (ms) | Output MiB | Peak RSS (MiB) | Load (before->after) | Dim parity |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | --- | --- |
| `ferrisma (Engine 4t)` (baseline) | `parity` | 0.639 | 125.1 | 125.1 | 120.6 | 30.9 / 50.2 | 2.43 | 59.0 | 4.47 -> 4.78 | OK |
| `ferrisma-node (Engine 4t)` (1.01x wall) | `parity` | 0.645 | 123.9 | 123.9 | 119.5 | 30.8 / 50.5 | 2.43 | 133.4 | 4.47 -> 4.78 | OK |
| `sharp default 4xauto` (1.91x wall) | `parity` | 1.223 | 65.4 | 65.4 | 67.3 | 54.2 / 94.2 | 2.19 | 463.2 | 4.47 -> 4.78 | OK |
| `sharp tuned 4x1` (1.92x wall) | `parity` | 1.230 | 65.1 | 65.1 | 66.9 | 56.5 / 93.6 | 2.19 | 457.7 | 4.60 -> 4.72 | OK |
| `sharp default 4xauto` (1.27x wall) | `defaults` | 0.812 | 98.5 | 98.5 | 101.3 | 35.6 / 62.5 | 2.13 | 312.4 | 4.60 -> 4.72 | OK |
| `sharp tuned 4x1` (1.25x wall) | `defaults` | 0.802 | 99.7 | 99.7 | 102.5 | 36.3 / 60.7 | 2.13 | 298.6 | 4.55 -> 4.74 | OK |
| `@napi-rs/image (4t)` (0.98x wall) | `gamma` | 0.628 | 127.3 | 127.3 | 130.9 | 27.4 / 61.7 | 2.08 | 624.1 | 4.55 -> 4.74 | OK |
| `rust-diy (image+fir 4t)` (1.08x wall) | `parity` | 0.692 | 115.6 | 115.6 | 118.9 | 32.3 / 54.6 | 2.19 | 99.1 | 4.55 -> 4.74 | OK |
| `magick-wasm (IM7 4w)` (4.69x wall) | `linear` | 3.000 | 26.7 | 26.7 | 27.4 | 140.0 / 193.6 | 2.22 | 557.1 | 4.34 -> 4.41 | OK |

Ferrisma per-item stage medians: open `0.03 ms`, decode `3.55 ms`, transform `4.67 ms`, encode `20.09 ms`; peak managed `8.7 MiB`.

### Scenario: `thumb-avif`

Input: `80` images (`77.11` MP total) -> `80` outputs per pass.

| Config | Mode | Median wall (s) | Throughput (img/s) | Outputs/s | Input MP/s | Item p50 / p95 (ms) | Output MiB | Peak RSS (MiB) | Load (before->after) | Dim parity |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | --- | --- |
| `ferrisma (Engine 4t)` (baseline) | `parity` | 2.181 | 36.7 | 36.7 | 35.4 | 104.8 / 158.4 | 1.49 | 84.7 | 4.41 -> 5.49 | OK |
| `ferrisma-node (Engine 4t)` (1.00x wall) | `parity` | 2.172 | 36.8 | 36.8 | 35.5 | 102.9 / 156.6 | 1.49 | 167.4 | 4.54 -> 5.61 | OK |
| `sharp default 4xauto` (4.92x wall) | `parity` | 10.731 | 7.5 | 7.5 | 7.7 | 530.6 / 766.2 | 1.02 | 443.6 | 4.65 -> 5.41 | OK |
| `sharp tuned 4x1` (4.92x wall) | `parity` | 10.729 | 7.5 | 7.5 | 7.7 | 525.1 / 769.4 | 1.02 | 446.3 | 5.10 -> 5.50 | OK |
| `sharp default 4xauto` (4.61x wall) | `defaults` | 10.061 | 8.0 | 8.0 | 8.2 | 504.7 / 722.2 | 0.98 | 317.9 | 5.23 -> 5.36 | OK |
| `sharp tuned 4x1` (4.71x wall) | `defaults` | 10.261 | 7.8 | 7.8 | 8.0 | 505.6 / 731.5 | 0.98 | 328.3 | 5.59 -> 5.41 | OK |
| `@napi-rs/image (4t)` (1.07x wall) | `gamma` | 2.335 | 34.3 | 34.3 | 35.2 | 112.6 / 169.3 | 1.42 | 769.5 | 5.25 -> 5.05 | OK |
| `rust-diy (image+fir 4t)` (5.75x wall) | `parity` | 12.544 | 6.4 | 6.4 | 6.6 | 4605.1 / 9738.4 | 1.14 | 719.0 | 5.31 -> 5.07 | OK |
| `magick-wasm (IM7 4w)` (4.11x wall) | `linear` | 8.951 | 8.9 | 8.9 | 9.2 | 446.6 / 599.5 | 1.50 | 593.2 | 5.39 -> 4.83 | OK |

Ferrisma per-item stage medians: open `0.04 ms`, decode `3.64 ms`, transform `4.72 ms`, encode `95.23 ms`; peak managed `8.4 MiB`.

### Scenario: `resize-webp`

Input: `80` images (`77.11` MP total) -> `80` outputs per pass.

| Config | Mode | Median wall (s) | Throughput (img/s) | Outputs/s | Input MP/s | Item p50 / p95 (ms) | Output MiB | Peak RSS (MiB) | Load (before->after) | Dim parity |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | --- | --- |
| `ferrisma (Engine 4t)` (baseline) | `parity` | 2.619 | 30.6 | 30.6 | 29.4 | 127.9 / 168.6 | 10.80 | 74.5 | 4.83 -> 4.67 | OK |
| `ferrisma-node (Engine 4t)` (0.98x wall) | `parity` | 2.577 | 31.0 | 31.0 | 29.9 | 124.7 / 167.0 | 10.80 | 159.2 | 4.92 -> 4.78 | OK |
| `sharp default 4xauto` (1.21x wall) | `parity` | 3.169 | 25.2 | 25.2 | 26.0 | 154.1 / 221.9 | 10.57 | 474.4 | 4.85 -> 4.81 | OK |
| `sharp tuned 4x1` (1.20x wall) | `parity` | 3.146 | 25.4 | 25.4 | 26.2 | 154.7 / 213.5 | 10.57 | 474.7 | 4.78 -> 4.74 | OK |
| `sharp default 4xauto` (0.97x wall) | `defaults` | 2.537 | 31.5 | 31.5 | 32.4 | 121.2 / 170.0 | 10.41 | 361.8 | 4.80 -> 4.68 | OK |
| `sharp tuned 4x1` (0.98x wall) | `defaults` | 2.558 | 31.3 | 31.3 | 32.2 | 123.5 / 169.8 | 10.41 | 352.1 | 4.82 -> 4.71 | OK |
| `@napi-rs/image (4t)` (0.79x wall) | `gamma` | 2.062 | 38.8 | 38.8 | 39.9 | 97.6 / 142.5 | 10.42 | 653.6 | 4.75 -> 4.65 | OK |
| `rust-diy (image+fir 4t)` (0.91x wall) | `parity` | 2.374 | 33.7 | 33.7 | 34.7 | 115.0 / 157.9 | 10.56 | 129.8 | 4.69 -> 4.76 | OK |
| `magick-wasm (IM7 4w)` (2.97x wall) | `linear` | 7.788 | 10.3 | 10.3 | 10.6 | 392.8 / 541.5 | 10.71 | 552.4 | 4.63 -> 5.04 | OK |

Ferrisma per-item stage medians: open `0.04 ms`, decode `3.96 ms`, transform `16.11 ms`, encode `106.69 ms`; peak managed `15.1 MiB`.

### Scenario: `responsive-fanout`

Input: `4` images (`150.39` MP total) -> `40` outputs per pass.

| Config | Mode | Median wall (s) | Throughput (img/s) | Outputs/s | Input MP/s | Item p50 / p95 (ms) | Output MiB | Peak RSS (MiB) | Load (before->after) | Dim parity |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | --- | --- |
| `ferrisma (Recipe batch, 4t)` (baseline) | `parity` | 2.375 | 1.7 | 16.8 | 63.3 | 663.5 / 1617.0 | 2.16 | 470.8 | 5.04 -> 5.78 | OK |
| `ferrisma (Recipe 1xall, 4t)` (1.28x wall) | `parity` | 3.034 | 1.3 | 13.2 | 49.6 | 589.2 / 994.1 | 2.16 | 350.1 | 4.72 -> 5.39 | OK |
| `ferrisma (Recipe 4x1, 4t)` (1.06x wall) | `parity` | 2.529 | 1.6 | 15.8 | 59.5 | 1793.8 / 2528.7 | 2.16 | 569.2 | 4.82 -> 5.36 | OK |
| `ferrisma-node (Recipe batch, 4t)` (1.00x wall) | `parity` | 2.378 | 1.7 | 16.8 | 63.2 | 645.8 / 1612.3 | 2.16 | 579.6 | 4.84 -> 5.33 | OK |
| `sharp 1xall` (4.74x wall) | `parity` | 11.249 | 0.4 | 3.6 | 13.4 | 2404.1 / 3941.1 | 1.77 | 3720.2 | 4.85 -> 6.05 | OK |
| `sharp 4x1` (5.01x wall) | `parity` | 11.902 | 0.3 | 3.4 | 12.6 | 6999.3 / 11902.1 | 1.76 | 3814.6 | 5.23 -> 5.76 | OK |
| `sharp 1xall` (4.26x wall) | `defaults` | 10.128 | 0.4 | 3.9 | 14.8 | 1957.4 / 4229.0 | 1.70 | 1548.4 | 4.90 -> 7.30 | OK |
| `sharp 4x1` (4.41x wall) | `defaults` | 10.471 | 0.4 | 3.8 | 14.4 | 7192.1 / 10470.9 | 1.70 | 1612.0 | 5.80 -> 6.80 | OK |
| `@napi-rs/image (4t)` (3.23x wall) | `gamma` | 7.668 | 0.5 | 5.2 | 19.6 | 4217.9 / 7667.8 | 2.24 | 9872.1 | 5.55 -> 6.41 | OK |
| `rust-diy (image+fir 4t)` (3.96x wall) | `parity` | 9.403 | 0.4 | 4.3 | 16.0 | 8397.3 / 9387.9 | 1.86 | 1457.5 | 4.92 -> 5.70 | OK |
| `magick-wasm (IM7 4w)` (8.81x wall) | `linear` | 20.939 | 0.2 | 1.9 | 7.2 | 13855.6 / 20933.0 | 2.97 | 2133.2 | 4.57 -> 4.64 | OK |

Ferrisma Recipe stats: decoder requests `4`, resize executions `20`, shared intermediate reuses `20`, peak managed `296.6 MiB`.

## Linux ARM64 (`ubuntu-24.04-arm`)

- **Host:** `Linux-7.0.0-1020-azure-aarch64-with-glibc2.39` (`aarch64`, `4` logical CPUs)
- **Timestamp (UTC):** `2026-12-23T13:41:31Z`

### Scenario: `thumb-webp`

Input: `80` images (`77.11` MP total) -> `80` outputs per pass.

| Config | Mode | Median wall (s) | Throughput (img/s) | Outputs/s | Input MP/s | Item p50 / p95 (ms) | Output MiB | Peak RSS (MiB) | Load (before->after) | Dim parity |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | --- | --- |
| `ferrisma (Engine 4t)` (baseline) | `parity` | 0.630 | 126.9 | 126.9 | 122.3 | 29.9 / 47.4 | 2.43 | 56.2 | 4.83 -> 3.97 | OK |
| `ferrisma-node (Engine 4t)` (1.00x wall) | `parity` | 0.628 | 127.4 | 127.4 | 122.8 | 29.5 / 46.2 | 2.43 | 132.2 | 4.83 -> 4.14 | OK |
| `sharp default 4xauto` (1.76x wall) | `parity` | 1.108 | 72.2 | 72.2 | 74.3 | 53.0 / 76.9 | 2.19 | 453.2 | 4.93 -> 4.14 | OK |
| `sharp tuned 4x1` (1.76x wall) | `parity` | 1.112 | 71.9 | 71.9 | 74.0 | 52.6 / 73.7 | 2.19 | 446.0 | 4.93 -> 4.12 | OK |
| `sharp default 4xauto` (1.38x wall) | `defaults` | 0.873 | 91.7 | 91.7 | 94.3 | 40.9 / 62.8 | 2.13 | 311.4 | 4.93 -> 4.12 | OK |
| `sharp tuned 4x1` (1.38x wall) | `defaults` | 0.869 | 92.1 | 92.1 | 94.7 | 41.6 / 64.1 | 2.13 | 293.9 | 4.93 -> 4.12 | OK |
| `@napi-rs/image (4t)` (1.15x wall) | `gamma` | 0.723 | 110.7 | 110.7 | 113.8 | 31.2 / 63.9 | 2.08 | 624.2 | 4.93 -> 3.87 | OK |
| `rust-diy (image+fir 4t)` (1.35x wall) | `parity` | 0.848 | 94.3 | 94.3 | 97.0 | 39.8 / 58.3 | 2.19 | 97.0 | 4.62 -> 3.87 | OK |
| `magick-wasm (IM7 4w)` (4.69x wall) | `linear` | 2.959 | 27.0 | 27.0 | 27.8 | 138.1 / 183.4 | 2.22 | 549.8 | 4.62 -> 3.67 | OK |

Ferrisma per-item stage medians: open `0.03 ms`, decode `3.96 ms`, transform `4.42 ms`, encode `19.83 ms`; peak managed `8.7 MiB`.

### Scenario: `thumb-avif`

Input: `80` images (`77.11` MP total) -> `80` outputs per pass.

| Config | Mode | Median wall (s) | Throughput (img/s) | Outputs/s | Input MP/s | Item p50 / p95 (ms) | Output MiB | Peak RSS (MiB) | Load (before->after) | Dim parity |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | --- | --- |
| `ferrisma (Engine 4t)` (baseline) | `parity` | 1.887 | 42.4 | 42.4 | 40.9 | 90.7 / 133.8 | 1.49 | 81.0 | 3.67 -> 5.59 | OK |
| `ferrisma-node (Engine 4t)` (0.99x wall) | `parity` | 1.870 | 42.8 | 42.8 | 41.2 | 89.9 / 131.0 | 1.49 | 163.4 | 3.94 -> 5.62 | OK |
| `sharp default 4xauto` (4.50x wall) | `parity` | 8.490 | 9.4 | 9.4 | 9.7 | 420.5 / 592.5 | 1.02 | 439.5 | 4.10 -> 5.36 | OK |
| `sharp tuned 4x1` (4.49x wall) | `parity` | 8.476 | 9.4 | 9.4 | 9.7 | 413.2 / 594.4 | 1.02 | 432.0 | 4.08 -> 5.35 | OK |
| `sharp default 4xauto` (4.33x wall) | `defaults` | 8.161 | 9.8 | 9.8 | 10.1 | 406.6 / 569.3 | 0.98 | 312.5 | 4.43 -> 4.98 | OK |
| `sharp tuned 4x1` (4.32x wall) | `defaults` | 8.155 | 9.8 | 9.8 | 10.1 | 402.0 / 565.2 | 0.98 | 313.6 | 4.36 -> 5.14 | OK |
| `@napi-rs/image (4t)` (2.24x wall) | `gamma` | 4.225 | 18.9 | 18.9 | 19.5 | 209.4 / 291.7 | 1.42 | 792.0 | 4.28 -> 4.72 | OK |
| `rust-diy (image+fir 4t)` (5.62x wall) | `parity` | 10.600 | 7.5 | 7.5 | 7.8 | 3363.0 / 7214.1 | 1.14 | 725.7 | 4.39 -> 4.49 | OK |
| `magick-wasm (IM7 4w)` (4.45x wall) | `linear` | 8.395 | 9.5 | 9.5 | 9.8 | 417.2 / 541.9 | 1.50 | 607.1 | 5.11 -> 4.99 | OK |

Ferrisma per-item stage medians: open `0.04 ms`, decode `4.01 ms`, transform `4.44 ms`, encode `80.64 ms`; peak managed `8.4 MiB`.

### Scenario: `resize-webp`

Input: `80` images (`77.11` MP total) -> `80` outputs per pass.

| Config | Mode | Median wall (s) | Throughput (img/s) | Outputs/s | Input MP/s | Item p50 / p95 (ms) | Output MiB | Peak RSS (MiB) | Load (before->after) | Dim parity |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | --- | --- |
| `ferrisma (Engine 4t)` (baseline) | `parity` | 2.640 | 30.3 | 30.3 | 29.2 | 129.3 / 165.0 | 10.80 | 74.2 | 4.99 -> 5.02 | OK |
| `ferrisma-node (Engine 4t)` (0.98x wall) | `parity` | 2.592 | 30.9 | 30.9 | 29.7 | 126.3 / 160.4 | 10.80 | 162.3 | 5.15 -> 4.78 | OK |
| `sharp default 4xauto` (1.13x wall) | `parity` | 2.981 | 26.8 | 26.8 | 27.6 | 145.4 / 191.0 | 10.57 | 460.1 | 5.22 -> 4.72 | OK |
| `sharp tuned 4x1` (1.13x wall) | `parity` | 2.983 | 26.8 | 26.8 | 27.6 | 145.4 / 190.8 | 10.57 | 458.3 | 5.12 -> 4.74 | OK |
| `sharp default 4xauto` (1.00x wall) | `defaults` | 2.642 | 30.3 | 30.3 | 31.2 | 126.1 / 167.9 | 10.41 | 368.9 | 5.19 -> 4.41 | OK |
| `sharp tuned 4x1` (0.99x wall) | `defaults` | 2.625 | 30.5 | 30.5 | 31.3 | 126.0 / 167.2 | 10.41 | 358.9 | 5.10 -> 4.37 | OK |
| `@napi-rs/image (4t)` (0.84x wall) | `gamma` | 2.230 | 35.9 | 35.9 | 36.9 | 106.2 / 146.7 | 10.42 | 663.2 | 4.93 -> 4.50 | OK |
| `rust-diy (image+fir 4t)` (1.04x wall) | `parity` | 2.747 | 29.1 | 29.1 | 30.0 | 132.4 / 171.9 | 10.56 | 132.1 | 4.85 -> 4.62 | OK |
| `magick-wasm (IM7 4w)` (2.79x wall) | `linear` | 7.378 | 10.8 | 10.8 | 11.2 | 366.3 / 503.1 | 10.71 | 548.4 | 4.86 -> 4.63 | OK |

Ferrisma per-item stage medians: open `0.04 ms`, decode `4.63 ms`, transform `12.80 ms`, encode `111.52 ms`; peak managed `15.1 MiB`.

### Scenario: `responsive-fanout`

Input: `4` images (`150.39` MP total) -> `40` outputs per pass.

| Config | Mode | Median wall (s) | Throughput (img/s) | Outputs/s | Input MP/s | Item p50 / p95 (ms) | Output MiB | Peak RSS (MiB) | Load (before->after) | Dim parity |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | --- | --- |
| `ferrisma (Recipe batch, 4t)` (baseline) | `parity` | 2.408 | 1.7 | 16.6 | 62.5 | 626.1 / 1625.8 | 2.16 | 446.2 | 4.63 -> 5.81 | OK |
| `ferrisma (Recipe 1xall, 4t)` (1.27x wall) | `parity` | 3.063 | 1.3 | 13.1 | 49.1 | 596.1 / 984.0 | 2.16 | 349.7 | 4.42 -> 5.66 | OK |
| `ferrisma (Recipe 4x1, 4t)` (1.18x wall) | `parity` | 2.829 | 1.4 | 14.1 | 53.2 | 1685.3 / 2828.9 | 2.16 | 558.5 | 4.34 -> 5.69 | OK |
| `ferrisma-node (Recipe batch, 4t)` (1.00x wall) | `parity` | 2.415 | 1.7 | 16.6 | 62.3 | 620.3 / 1616.7 | 2.16 | 587.0 | 4.39 -> 5.56 | OK |
| `sharp 1xall` (4.20x wall) | `parity` | 10.105 | 0.4 | 4.0 | 14.9 | 2111.7 / 3298.1 | 1.77 | 3777.6 | 4.52 -> 4.71 | OK |
| `sharp 4x1` (4.33x wall) | `parity` | 10.433 | 0.4 | 3.8 | 14.4 | 6100.2 / 10432.9 | 1.76 | 3808.0 | 4.72 -> 4.22 | OK |
| `sharp 1xall` (3.80x wall) | `defaults` | 9.147 | 0.4 | 4.4 | 16.4 | 1782.6 / 3596.6 | 1.70 | 1606.1 | 5.02 -> 5.19 | OK |
| `sharp 4x1` (4.10x wall) | `defaults` | 9.869 | 0.4 | 4.1 | 15.2 | 6223.9 / 9868.1 | 1.70 | 1550.2 | 5.85 -> 4.69 | OK |
| `@napi-rs/image (4t)` (4.04x wall) | `gamma` | 9.729 | 0.4 | 4.1 | 15.5 | 5343.3 / 9729.1 | 2.24 | 10152.1 | 5.81 -> 4.85 | OK |
| `rust-diy (image+fir 4t)` (3.76x wall) | `parity` | 9.044 | 0.4 | 4.4 | 16.6 | 7051.6 / 9029.3 | 1.86 | 1474.5 | 5.71 -> 4.85 | OK |
| `magick-wasm (IM7 4w)` (11.24x wall) | `linear` | 27.054 | 0.1 | 1.5 | 5.6 | 13987.1 / 27049.7 | 2.97 | 2122.8 | 5.90 -> 4.00 | OK |

Ferrisma Recipe stats: decoder requests `4`, resize executions `20`, shared intermediate reuses `20`, peak managed `268.4 MiB`.

## macOS ARM64 (`macos-26`)

- **Host:** `macOS-26.7.3-arm64-arm-64bit-Mach-O` (`arm64`, `3` logical CPUs)
- **Timestamp (UTC):** `2026-12-23T13:47:46Z`

### Scenario: `thumb-webp`

Input: `80` images (`77.11` MP total) -> `80` outputs per pass.

| Config | Mode | Median wall (s) | Throughput (img/s) | Outputs/s | Input MP/s | Item p50 / p95 (ms) | Output MiB | Peak RSS (MiB) | Load (before->after) | Dim parity |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | --- | --- |
| `ferrisma (Engine 3t)` (baseline) | `parity` | 0.903 | 88.6 | 88.6 | 85.4 | 30.4 / 52.6 | 2.43 | 61.3 | 49.31 -> 42.42 | OK |
| `ferrisma-node (Engine 3t)` (0.97x wall) | `parity` | 0.872 | 91.8 | 91.8 | 88.5 | 30.3 / 50.9 | 2.43 | 131.3 | 47.44 -> 42.42 | OK |
| `sharp default 4xauto` (1.36x wall) | `parity` | 1.229 | 65.1 | 65.1 | 67.0 | 55.3 / 138.1 | 2.19 | 303.3 | 47.44 -> 43.67 | OK |
| `sharp tuned 3x1` (1.35x wall) | `parity` | 1.214 | 65.9 | 65.9 | 67.8 | 43.1 / 63.2 | 2.19 | 257.5 | 46.04 -> 43.67 | OK |
| `sharp default 4xauto` (1.01x wall) | `defaults` | 0.913 | 87.6 | 87.6 | 90.2 | 38.5 / 92.7 | 2.13 | 184.8 | 44.60 -> 43.61 | OK |
| `sharp tuned 3x1` (1.21x wall) | `defaults` | 1.089 | 73.5 | 73.5 | 75.6 | 36.3 / 64.0 | 2.13 | 167.8 | 44.60 -> 43.61 | OK |
| `@napi-rs/image (3t)` (0.96x wall) | `gamma` | 0.868 | 92.2 | 92.2 | 94.9 | 29.2 / 57.4 | 2.08 | 690.0 | 43.35 -> 43.32 | OK |
| `rust-diy (image+fir 3t)` (1.40x wall) | `parity` | 1.261 | 63.4 | 63.4 | 65.3 | 29.9 / 57.0 | 2.19 | 88.4 | 43.35 -> 44.98 | OK |
| `magick-wasm (IM7 3w)` (3.86x wall) | `linear` | 3.489 | 22.9 | 22.9 | 23.6 | 125.0 / 171.9 | 2.22 | 433.9 | 41.64 -> 45.41 | OK |

Ferrisma per-item stage medians: open `0.02 ms`, decode `4.25 ms`, transform `4.47 ms`, encode `20.10 ms`; peak managed `8.7 MiB`.

### Scenario: `thumb-avif`

Input: `80` images (`77.11` MP total) -> `80` outputs per pass.

| Config | Mode | Median wall (s) | Throughput (img/s) | Outputs/s | Input MP/s | Item p50 / p95 (ms) | Output MiB | Peak RSS (MiB) | Load (before->after) | Dim parity |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | --- | --- |
| `ferrisma (Engine 3t)` (baseline) | `parity` | 2.803 | 28.5 | 28.5 | 27.5 | 94.1 / 164.4 | 1.49 | 77.7 | 45.41 -> 34.52 | OK |
| `ferrisma-node (Engine 3t)` (0.89x wall) | `parity` | 2.499 | 32.0 | 32.0 | 30.9 | 87.9 / 137.8 | 1.49 | 146.5 | 44.90 -> 35.28 | OK |
| `sharp default 4xauto` (3.66x wall) | `parity` | 10.272 | 7.8 | 7.8 | 8.0 | 473.9 / 824.0 | 1.03 | 298.4 | 43.78 -> 37.26 | OK |
| `sharp tuned 3x1` (4.34x wall) | `parity` | 12.157 | 6.6 | 6.6 | 6.8 | 449.7 / 721.8 | 1.02 | 262.0 | 44.00 -> 37.83 | OK |
| `sharp default 4xauto` (3.78x wall) | `defaults` | 10.609 | 7.5 | 7.5 | 7.8 | 519.2 / 944.9 | 0.99 | 206.9 | 41.76 -> 36.00 | OK |
| `sharp tuned 3x1` (3.37x wall) | `defaults` | 9.441 | 8.5 | 8.5 | 8.7 | 343.2 / 537.3 | 0.98 | 179.7 | 41.56 -> 35.33 | OK |
| `@napi-rs/image (3t)` (0.91x wall) | `gamma` | 2.537 | 31.5 | 31.5 | 32.4 | 96.1 / 144.0 | 1.42 | 886.8 | 40.78 -> 33.78 | OK |
| `rust-diy (image+fir 3t)` (7.12x wall) | `parity` | 19.956 | 4.0 | 4.0 | 4.1 | 2440.9 / 10085.0 | 1.14 | 400.4 | 40.24 -> 26.18 | OK |
| `magick-wasm (IM7 3w)` (3.76x wall) | `linear` | 10.542 | 7.6 | 7.6 | 7.8 | 387.2 / 525.4 | 1.50 | 465.8 | 30.00 -> 29.03 | OK |

Ferrisma per-item stage medians: open `0.03 ms`, decode `5.35 ms`, transform `4.92 ms`, encode `84.41 ms`; peak managed `8.4 MiB`.

### Scenario: `resize-webp`

Input: `80` images (`77.11` MP total) -> `80` outputs per pass.

| Config | Mode | Median wall (s) | Throughput (img/s) | Outputs/s | Input MP/s | Item p50 / p95 (ms) | Output MiB | Peak RSS (MiB) | Load (before->after) | Dim parity |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | --- | --- |
| `ferrisma (Engine 3t)` (baseline) | `parity` | 3.321 | 24.1 | 24.1 | 23.2 | 120.3 / 170.5 | 10.80 | 79.7 | 29.03 -> 16.77 | OK |
| `ferrisma-node (Engine 3t)` (1.28x wall) | `parity` | 4.240 | 18.9 | 18.9 | 18.2 | 155.5 / 221.4 | 10.80 | 161.0 | 28.78 -> 15.94 | OK |
| `sharp default 4xauto` (1.33x wall) | `parity` | 4.404 | 18.2 | 18.2 | 18.7 | 184.5 / 418.4 | 10.57 | 291.5 | 29.21 -> 15.22 | OK |
| `sharp tuned 3x1` (1.12x wall) | `parity` | 3.707 | 21.6 | 21.6 | 22.2 | 131.5 / 193.2 | 10.57 | 269.9 | 29.75 -> 13.65 | OK |
| `sharp default 4xauto` (1.05x wall) | `defaults` | 3.478 | 23.0 | 23.0 | 23.7 | 146.8 / 286.3 | 10.41 | 223.4 | 29.73 -> 13.04 | OK |
| `sharp tuned 3x1` (0.94x wall) | `defaults` | 3.133 | 25.5 | 25.5 | 26.3 | 115.6 / 174.9 | 10.41 | 208.9 | 29.59 -> 12.64 | OK |
| `@napi-rs/image (3t)` (0.93x wall) | `gamma` | 3.073 | 26.0 | 26.0 | 26.8 | 107.6 / 164.7 | 10.42 | 725.1 | 29.86 -> 12.58 | OK |
| `rust-diy (image+fir 3t)` (1.32x wall) | `parity` | 4.385 | 18.2 | 18.2 | 18.8 | 105.6 / 166.6 | 10.56 | 119.6 | 27.99 -> 15.58 | OK |
| `magick-wasm (IM7 3w)` (3.05x wall) | `linear` | 10.120 | 7.9 | 7.9 | 8.1 | 362.8 / 565.7 | 10.71 | 419.4 | 27.88 -> 18.71 | OK |

Ferrisma per-item stage medians: open `0.03 ms`, decode `4.57 ms`, transform `12.57 ms`, encode `100.84 ms`; peak managed `15.1 MiB`.

### Scenario: `responsive-fanout`

Input: `4` images (`150.39` MP total) -> `40` outputs per pass.

| Config | Mode | Median wall (s) | Throughput (img/s) | Outputs/s | Input MP/s | Item p50 / p95 (ms) | Output MiB | Peak RSS (MiB) | Load (before->after) | Dim parity |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | --- | --- |
| `ferrisma (Recipe batch, 3t)` (baseline) | `parity` | 3.405 | 1.2 | 11.7 | 44.2 | 665.8 / 1188.3 | 2.16 | 445.8 | 18.71 -> 10.87 | OK |
| `ferrisma (Recipe 1xall, 3t)` (1.19x wall) | `parity` | 4.045 | 1.0 | 9.9 | 37.2 | 800.9 / 1393.8 | 2.16 | 397.2 | 17.73 -> 10.24 | OK |
| `ferrisma (Recipe 4x1, 3t)` (1.11x wall) | `parity` | 3.768 | 1.1 | 10.6 | 39.9 | 2448.7 / 3767.3 | 2.16 | 635.0 | 17.28 -> 9.27 | OK |
| `ferrisma-node (Recipe batch, 3t)` (1.05x wall) | `parity` | 3.585 | 1.1 | 11.2 | 41.9 | 683.3 / 1349.7 | 2.16 | 544.9 | 16.63 -> 9.09 | OK |
| `sharp 1xall` (4.48x wall) | `parity` | 15.248 | 0.3 | 2.6 | 9.9 | 3256.9 / 4772.0 | 1.76 | 3103.6 | 15.78 -> 8.45 | OK |
| `sharp 4x1` (8.19x wall) | `parity` | 27.893 | 0.1 | 1.4 | 5.4 | 20324.4 / 27890.7 | 1.76 | 3243.4 | 13.46 -> 8.35 | OK |
| `sharp 1xall` (4.22x wall) | `defaults` | 14.371 | 0.3 | 2.8 | 10.5 | 3242.9 / 5777.7 | 1.70 | 1054.4 | 12.88 -> 9.09 | OK |
| `sharp 4x1` (5.16x wall) | `defaults` | 17.569 | 0.2 | 2.3 | 8.6 | 12038.5 / 17567.6 | 1.70 | 1125.6 | 15.47 -> 8.67 | OK |
| `@napi-rs/image (3t)` (19.25x wall) | `gamma` | 65.550 | 0.1 | 0.6 | 2.3 | 40682.8 / 61440.5 | 2.24 | 4163.5 | 12.78 -> 11.12 | OK |
| `rust-diy (image+fir 3t)` (4.32x wall) | `parity` | 14.701 | 0.3 | 2.7 | 10.2 | 7781.9 / 14700.3 | 1.86 | 2180.7 | 11.05 -> 8.13 | OK |
| `magick-wasm (IM7 3w)` (8.84x wall) | `linear` | 30.099 | 0.1 | 1.3 | 5.0 | 17093.6 / 30072.5 | 2.97 | 1774.9 | 8.63 -> 6.89 | OK |

Ferrisma Recipe stats: decoder requests `4`, resize executions `20`, shared intermediate reuses `20`, peak managed `268.4 MiB`.
