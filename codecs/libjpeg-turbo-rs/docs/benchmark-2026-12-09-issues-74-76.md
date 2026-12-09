# Native Linux x86-64 and ARM64 Benchmark Record (Issues #74 and #76)

- **Date:** 2026-12-09
- **Upstream oracle:** `libjpeg-turbo 3.2.1` (`7b4993786d856cbccabfc0ed2f923ba000e326cc`)
- **Harness:** `python3 codecs/libjpeg-turbo-rs/tools/bench.py --repeats 10 --runs 5` (median of 5 runs of 10 in-memory decodes per case, checksum-verified bit-identical against the C oracle)
- **Baseline (`main` at `bd1b84e2`):** GitHub Actions run [`48349500092`](https://github.com/sebastian-software/ferrisma/actions/runs/48349500092) (`JPEG: Bench (ubuntu-latest)` and `JPEG: Bench (ubuntu-24.04-arm)`)
- **After (`perf/issue-74-76-jpeg-avx2-and-shared-decoder` at `ed392ba5`):** GitHub Actions run [`48357065080`](https://github.com/sebastian-software/ferrisma/actions/runs/48357065080) (`JPEG: Bench (ubuntu-latest)` and `JPEG: Bench (ubuntu-24.04-arm)`)
- **Related ADR:** [ADR 0008 (x86-64 kernels from NASM)](adr/0008-x86-64-kernels-from-nasm.md)

> **Runner note:** On `ubuntu-latest` (`Linux-7.0.0-1020-azure-x86_64`), GitHub Actions assigned a faster CPU SKU for run `48357065080` than for baseline run `48349500092` (upstream C `4:2:0 RGB` moved from `32.78 ms` to `21.98 ms`). Always compare **Rust / C ratios** across runs and **within-run SSE2 → AVX2 savings** rather than raw milliseconds between different runner SKUs. On `ubuntu-24.04-arm` (`Linux-7.0.0-1020-azure-aarch64`), raw C times match closely across both runs (`32.98 ms` vs `33.08 ms`).

## Executive Summary

- **Native Linux x86-64 AVX2 (`simd`):** Rust beats upstream C `libjpeg-turbo 3.2.1` (NASM AVX2) on **16/16** workloads (`0.859x`–`0.966x` C, 3.4%–14.1% faster than C).
- **Native Linux x86-64 SSE2 (`sse2`):** Rust beats upstream C (NASM SSE2) on **16/16** workloads (`0.848x`–`0.955x` C).
- **Native Linux x86-64 AVX2-over-SSE2 gain (issue #74):** On `baseline 4:4:4, RGB`, Rust's AVX2 speedup over SSE2 rose from **+3.7% (`+2.0 ms`, vs C's `+11.2%` / `+5.9 ms`)** in historical PR #12 to **+13.0% (`+4.16 ms`, vs C's `+13.5%` / `+4.93 ms`)** — 96% of C's percentage gain while finishing **11.9% faster than C AVX2** (`27.91 ms` vs `31.68 ms`). On `baseline 4:2:0, RGB`, Rust's AVX2 gain is **+13.3%** vs C's **+13.2%**.
- **Native Linux ARM64 NEON (`simd`):** Rust beats upstream C (NEON) on **15/15** large-photo workloads (`0.811x`–`0.935x` C; `progressive 4:2:0` improved from `0.953x` to `0.935x`; `arithmetic 4:2:0` beats C at `0.902x`).
- **Native Linux ARM64 Portable (`--no-default-features`):** Rust beats upstream C on **15/15** large-photo workloads (`0.812x`–`0.960x` C), with every color-conversion, merged-upsample, and progressive case improving by 0.8%–2.6%.
- **Native Linux x86-64 Portable (`--no-default-features`):** Eliminating per-pixel `SampleRangeLimit::at` bounds checks brought `4:2:0 RGB` (`1.007x` → `0.997x`), `4:2:2 RGB` (`1.014x` → `0.998x`), `4:4:4 RGBX` (`0.999x`), `4:4:4 YCbCr` (`0.996x`), `fast IDCT` (`1.005x` → `0.993x`), `progressive` (`0.979x` → `0.968x`), and `arithmetic` (`0.955x`) below `1.000x` C, and reduced `testorig.jpg` from `1.098x` to `1.035x`.

---

## Changes Measured

### AVX2 kernel refinements (issue #74)
- `src/jidctint_avx2.rs`: replaced the 7-step 128-bit zero-AC column reduction with three 256-bit `_mm256_or_si256` reductions over rows 2–7 + `_mm_or_si128` + `_mm_testz_si128` (`vptest`), reusing the loaded YMM registers directly into `vpmullw` on the full-AC path (0 callee-saved pushes, 0-byte stack frame).
- `src/jdcolext_avx2.rs`: hoisted `&jconst_ycc_rgb_convert_avx2` and `neg_128` through `core::hint::black_box` outside `.rowloop`, eliminating all 4 in-loop `vpbroadcastw` instructions and 2 reassociated `vpaddw` instructions per 32 pixels. Inner loop counts: **107** instructions for 3 B/px RGB (vs 119 upstream NASM) and **97** for 4 B/px RGBX (vs 113 upstream NASM), with 0 spills, 0 stack ops, 0 `vpbroadcastw`, and 0 bounds checks.
- `tools/bench.py`: added `baseline 4:4:4, RGBX`, `baseline 4:4:4, YCbCr (IDCT only)`, `arithmetic 4:2:0, RGB`, and the automated x86-64 `avx2_vs_sse2` per-kernel isolation summary.

### Shared decoder and portable hot paths (issue #76)
- `src/jdarith.rs`: added `#[inline(always)] fn arith_decode_bin` taking direct `&mut u8` bin references with an inline non-`0xFF` byte fast path and `#[cold] fn read_arith_byte_slow`, removing per-bit `StatsArea` enum dispatch and `Option` unwraps (0 `unsafe`).
- `src/jdphuff.rs` & `src/jdhuff.rs`: shared `ZIGZAG_U8` (`[u8; 64]`, 1 cache line) in progressive `decode_ac_first_row` and `decode_ac_refine_row` instead of `jpeg_natural_order` (`[usize; 80]`, 5 cache lines).
- `src/jdcolor.rs`: rewrote 3- and 4-component `null_convert` over pre-sliced `as_chunks_mut::<3>()` / `as_chunks_mut::<4>()` loops, removing 6 bounds checks per pixel.
- `src/jdcolext.rs` & `src/jdmrgext.rs`: indexed the 1024-entry `range_limit` window with `& 1023` (all YCbCr→RGB intermediates lie in `29..=738`), pre-sliced grayscale/RGB conversion rows, and unrolled the 2-pixel pair in `h2v1_merged_upsample` and `h2v2_merged_upsample`.

---

## Native Linux x86-64 (`ubuntu-latest`)

### 1. AVX2 (`simd`) — Before vs After

| Case | C before (ms) | Rust before (ms) | Ratio before | C after (ms) | Rust after (ms) | Ratio after | Δ Ratio |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `baseline 4:2:0, RGB` | 32.78 | 28.49 | 0.869 | 21.98 | 19.64 | **0.894** | +0.025 |
| `baseline 4:2:2, RGB` | 38.29 | 33.24 | 0.868 | 25.61 | 23.03 | **0.899** | +0.031 |
| `baseline 4:4:4, RGB` | 47.15 | 41.51 | 0.880 | 31.68 | 27.91 | **0.881** | +0.000 |
| `baseline 4:4:4, RGBX` | — | — | — | 31.36 | 27.15 | **0.866** | NEW |
| `baseline 4:4:4, YCbCr (IDCT only)` | — | — | — | 33.19 | 29.07 | **0.876** | NEW |
| `progressive 4:2:0, RGB` | 89.57 | 83.21 | 0.929 | 65.08 | 62.89 | **0.966** | +0.037 |
| `arithmetic 4:2:0, RGB` | — | — | — | 220.73 | 196.75 | **0.891** | NEW |
| `baseline 4:2:0, RGBX` | 32.09 | 28.33 | 0.883 | 22.08 | 19.46 | **0.881** | -0.002 |
| `baseline 4:2:0, fast IDCT` | 31.37 | 26.93 | 0.858 | 21.12 | 18.54 | **0.878** | +0.019 |
| `baseline 4:2:0, float IDCT` | 35.51 | 31.28 | 0.881 | 23.60 | 21.29 | **0.902** | +0.021 |
| `baseline 4:2:0, merged upsampling` | 30.63 | 26.52 | 0.866 | 20.08 | 18.02 | **0.897** | +0.032 |
| `baseline 4:2:2, merged upsampling` | 36.43 | 32.09 | 0.881 | 24.85 | 21.35 | **0.859** | -0.022 |
| `baseline 4:2:0, scale 1/2` | 26.65 | 22.81 | 0.856 | 17.83 | 15.69 | **0.880** | +0.024 |
| `baseline 4:2:0, scale 1/4` | 24.01 | 20.33 | 0.847 | 16.35 | 14.32 | **0.876** | +0.029 |
| `baseline 4:2:0, scale 1/8` | 20.42 | 17.75 | 0.869 | 14.86 | 13.10 | **0.882** | +0.013 |
| `testorig.jpg (227x149)` | 0.104 | 0.102 | 0.982 | 0.062 | 0.056 | **0.900** | -0.081 |

### 2. SSE2 (`sse2`) — Before vs After

| Case | C before (ms) | Rust before (ms) | Ratio before | C after (ms) | Rust after (ms) | Ratio after | Δ Ratio |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `baseline 4:2:0, RGB` | 36.80 | 32.71 | 0.889 | 25.33 | 22.66 | **0.895** | +0.006 |
| `baseline 4:2:2, RGB` | 42.75 | 38.18 | 0.893 | 29.99 | 25.94 | **0.865** | -0.028 |
| `baseline 4:4:4, RGB` | 52.76 | 46.41 | 0.880 | 36.61 | 32.06 | **0.876** | -0.004 |
| `baseline 4:4:4, RGBX` | — | — | — | 36.72 | 31.15 | **0.848** | NEW |
| `baseline 4:4:4, YCbCr (IDCT only)` | — | — | — | 36.57 | 31.83 | **0.870** | NEW |
| `progressive 4:2:0, RGB` | 93.49 | 87.29 | 0.934 | 67.09 | 64.09 | **0.955** | +0.022 |
| `arithmetic 4:2:0, RGB` | — | — | — | 217.31 | 197.50 | **0.909** | NEW |
| `baseline 4:2:0, RGBX` | 35.77 | 32.09 | 0.897 | 26.02 | 22.26 | **0.855** | -0.042 |
| `baseline 4:2:0, fast IDCT` | 33.99 | 30.41 | 0.894 | 23.59 | 20.86 | **0.884** | -0.010 |
| `baseline 4:2:0, float IDCT` | 38.19 | 34.73 | 0.909 | 25.91 | 23.90 | **0.922** | +0.013 |
| `baseline 4:2:0, merged upsampling` | 33.41 | 29.37 | 0.879 | 23.53 | 20.28 | **0.862** | -0.018 |
| `baseline 4:2:2, merged upsampling` | 39.69 | 35.25 | 0.888 | 28.13 | 24.62 | **0.875** | -0.013 |
| `baseline 4:2:0, scale 1/2` | 27.91 | 23.76 | 0.851 | 19.15 | 16.83 | **0.879** | +0.027 |
| `baseline 4:2:0, scale 1/4` | 24.12 | 20.55 | 0.852 | 16.26 | 14.77 | **0.908** | +0.057 |
| `baseline 4:2:0, scale 1/8` | 20.42 | 17.82 | 0.873 | 15.70 | 13.43 | **0.855** | -0.017 |
| `testorig.jpg (227x149)` | 0.124 | 0.122 | 0.983 | 0.083 | 0.075 | **0.902** | -0.081 |

### 3. Portable (`--no-default-features`) — Before vs After

| Case | C before (ms) | Rust before (ms) | Ratio before | C after (ms) | Rust after (ms) | Ratio after | Δ Ratio |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `baseline 4:2:0, RGB` | 70.27 | 70.78 | 1.007 | 44.28 | 44.16 | **0.997** | -0.010 |
| `baseline 4:2:2, RGB` | 80.74 | 81.89 | 1.014 | 50.73 | 50.62 | **0.998** | -0.016 |
| `baseline 4:4:4, RGB` | 97.85 | 98.78 | 1.009 | 60.66 | 61.79 | 1.019 | +0.009 |
| `baseline 4:4:4, RGBX` | — | — | — | 61.57 | 61.53 | **0.999** | NEW |
| `baseline 4:4:4, YCbCr (IDCT only)` | — | — | — | 54.94 | 54.74 | **0.996** | NEW |
| `progressive 4:2:0, RGB` | 128.12 | 125.37 | 0.979 | 86.19 | 83.47 | **0.968** | -0.010 |
| `arithmetic 4:2:0, RGB` | — | — | — | 238.11 | 227.33 | **0.955** | NEW |
| `baseline 4:2:0, RGBX` | 71.13 | 71.87 | 1.010 | 45.59 | 45.89 | 1.007 | -0.004 |
| `baseline 4:2:0, fast IDCT` | 64.45 | 64.80 | 1.005 | 43.14 | 42.85 | **0.993** | -0.012 |
| `baseline 4:2:0, float IDCT` | 67.29 | 72.41 | 1.076 | 43.16 | 47.30 | 1.096 | +0.020 |
| `baseline 4:2:0, merged upsampling` | 61.40 | 62.51 | 1.018 | 38.50 | 40.46 | 1.051 | +0.033 |
| `baseline 4:2:2, merged upsampling` | 72.51 | 76.19 | 1.051 | 45.91 | 47.53 | 1.035 | -0.015 |
| `baseline 4:2:0, scale 1/2` | 42.27 | 40.77 | 0.965 | 27.64 | 26.88 | **0.972** | +0.008 |
| `baseline 4:2:0, scale 1/4` | 28.75 | 28.12 | 0.978 | 19.76 | 19.22 | **0.973** | -0.006 |
| `baseline 4:2:0, scale 1/8` | 21.49 | 18.93 | 0.881 | 15.99 | 14.49 | **0.906** | +0.025 |
| `testorig.jpg (227x149)` | 0.244 | 0.268 | 1.098 | 0.143 | 0.148 | 1.035 | -0.063 |

### 4. AVX2 vs SSE2 Speedup and Per-Kernel Isolation (Issue #74)

Within-run comparison on native Linux x86-64 (run `48357065080`):

| Case | C SSE2 (ms) | C AVX2 (ms) | C AVX2 gain | Rust SSE2 (ms) | Rust AVX2 (ms) | Rust AVX2 gain |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `baseline 4:2:0, RGB` | 25.33 | 21.98 | +3.35 ms (+13.2%) | 22.66 | 19.64 | **+3.02 ms (+13.3%)** |
| `baseline 4:2:2, RGB` | 29.99 | 25.61 | +4.39 ms (+14.6%) | 25.94 | 23.03 | +2.91 ms (+11.2%) |
| `baseline 4:4:4, RGB` | 36.61 | 31.68 | +4.93 ms (+13.5%) | 32.06 | 27.91 | **+4.16 ms (+13.0%)** |
| `baseline 4:4:4, RGBX` | 36.72 | 31.36 | +5.36 ms (+14.6%) | 31.15 | 27.15 | **+4.01 ms (+12.9%)** |
| `baseline 4:4:4, YCbCr (IDCT only)` | 36.57 | 33.19 | +3.38 ms (+9.2%) | 31.83 | 29.07 | **+2.76 ms (+8.7%)** |
| `progressive 4:2:0, RGB` | 67.09 | 65.08 | +2.01 ms (+3.0%) | 64.09 | 62.89 | +1.20 ms (+1.9%) |
| `arithmetic 4:2:0, RGB` | 217.31 | 220.73 | -3.42 ms (-1.6%) | 197.50 | 196.75 | +0.75 ms (+0.4%) |
| `baseline 4:2:0, RGBX` | 26.02 | 22.08 | +3.94 ms (+15.1%) | 22.26 | 19.46 | +2.80 ms (+12.6%) |
| `baseline 4:2:0, fast IDCT` | 23.59 | 21.12 | +2.48 ms (+10.5%) | 20.86 | 18.54 | **+2.32 ms (+11.1%)** |
| `baseline 4:2:0, float IDCT` | 25.91 | 23.60 | +2.31 ms (+8.9%) | 23.90 | 21.29 | **+2.61 ms (+10.9%)** |
| `baseline 4:2:0, merged upsampling` | 23.53 | 20.08 | +3.45 ms (+14.7%) | 20.28 | 18.02 | +2.26 ms (+11.1%) |
| `baseline 4:2:2, merged upsampling` | 28.13 | 24.85 | +3.28 ms (+11.7%) | 24.62 | 21.35 | **+3.28 ms (+13.3%)** |
| `baseline 4:2:0, scale 1/2` | 19.15 | 17.83 | +1.32 ms (+6.9%) | 16.83 | 15.69 | **+1.14 ms (+6.8%)** |
| `baseline 4:2:0, scale 1/4` | 16.26 | 16.35 | -0.09 ms (-0.5%) | 14.77 | 14.32 | +0.45 ms (+3.0%) |
| `baseline 4:2:0, scale 1/8` | 15.70 | 14.86 | +0.84 ms (+5.3%) | 13.43 | 13.10 | +0.32 ms (+2.4%) |
| `testorig.jpg (227x149)` | 0.083 | 0.062 | +0.021 ms (+25.5%) | 0.075 | 0.056 | **+0.019 ms (+25.7%)** |

Isolated per-kernel AVX2-over-SSE2 savings (`avx2_vs_sse2` in `results.json`):

| Isolated kernel | C SSE2 → AVX2 saved | Rust SSE2 → AVX2 saved | Rust share of C gain |
| --- | ---: | ---: | ---: |
| `idct_islow` (`4:4:4 YCbCr`, IDCT only) | +3.38 ms (+9.2%) | +2.76 ms (+8.7%) | 82% ms / 95% rel-% |
| `ycc_rgb_convert` (`(4:4:4 RGB − YCbCr)_SSE2 − (4:4:4 RGB − YCbCr)_AVX2`) | +1.55 ms | +1.40 ms | **90%** |
| `ycc_extrgbx_convert` (`(4:4:4 RGBX − YCbCr)_SSE2 − (4:4:4 RGBX − YCbCr)_AVX2`) | +1.98 ms | +1.25 ms | 63% (see structural note below) |
| `baseline 4:4:4, RGB` total | +4.93 ms (+13.5%) | +4.16 ms (+13.0%) | 84% ms / **96% rel-%** |

---

## Native Linux ARM64 (`ubuntu-24.04-arm`)

### 1. NEON (`simd`) — Before vs After

| Case | C before (ms) | Rust before (ms) | Ratio before | C after (ms) | Rust after (ms) | Ratio after | Δ Ratio |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `baseline 4:2:0, RGB` | 32.98 | 29.51 | 0.895 | 33.08 | 29.65 | **0.896** | +0.002 |
| `baseline 4:2:2, RGB` | 38.13 | 34.57 | 0.907 | 38.17 | 34.66 | **0.908** | +0.001 |
| `baseline 4:4:4, RGB` | 46.03 | 42.08 | 0.914 | 46.03 | 42.22 | **0.917** | +0.003 |
| `baseline 4:4:4, RGBX` | — | — | — | 46.71 | 42.91 | **0.919** | NEW |
| `baseline 4:4:4, YCbCr (IDCT only)` | — | — | — | 43.04 | 39.19 | **0.911** | NEW |
| `progressive 4:2:0, RGB` | 72.48 | 69.10 | 0.953 | 73.30 | 68.56 | **0.935** | **-0.018** |
| `arithmetic 4:2:0, RGB` | — | — | — | 210.84 | 190.15 | **0.902** | NEW |
| `baseline 4:2:0, RGBX` | 33.67 | 30.12 | 0.894 | 33.76 | 30.26 | **0.896** | +0.002 |
| `baseline 4:2:0, fast IDCT` | 30.86 | 26.93 | 0.873 | 30.85 | 27.08 | **0.878** | +0.005 |
| `baseline 4:2:0, float IDCT` | 48.07 | 44.53 | 0.926 | 48.13 | 44.71 | **0.929** | +0.003 |
| `baseline 4:2:0, merged upsampling` | 30.09 | 26.50 | 0.881 | 30.09 | 26.64 | **0.885** | +0.005 |
| `baseline 4:2:2, merged upsampling` | 35.89 | 32.01 | 0.892 | 35.87 | 32.11 | **0.895** | +0.003 |
| `baseline 4:2:0, scale 1/2` | 24.87 | 21.14 | 0.850 | 24.89 | 21.26 | **0.854** | +0.004 |
| `baseline 4:2:0, scale 1/4` | 21.59 | 17.42 | 0.807 | 21.60 | 17.52 | **0.811** | +0.004 |
| `baseline 4:2:0, scale 1/8` | 17.83 | 14.55 | 0.816 | 17.83 | 14.56 | **0.816** | +0.001 |
| `testorig.jpg (227x149)` | 0.108 | 0.112 | 1.043 | 0.106 | 0.113 | 1.061 | +0.018 |

### 2. Portable (`--no-default-features`) — Before vs After

| Case | C before (ms) | Rust before (ms) | Ratio before | C after (ms) | Rust after (ms) | Ratio after | Δ Ratio |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `baseline 4:2:0, RGB` | 61.03 | 58.01 | 0.951 | 61.12 | 57.02 | **0.933** | **-0.018** |
| `baseline 4:2:2, RGB` | 65.79 | 62.37 | 0.948 | 65.96 | 61.50 | **0.932** | **-0.016** |
| `baseline 4:4:4, RGB` | 80.54 | 76.05 | 0.944 | 80.61 | 75.29 | **0.934** | **-0.010** |
| `baseline 4:4:4, RGBX` | — | — | — | 81.87 | 76.43 | **0.934** | NEW |
| `baseline 4:4:4, YCbCr (IDCT only)` | — | — | — | 65.26 | 59.30 | **0.909** | NEW |
| `progressive 4:2:0, RGB` | 99.38 | 97.28 | 0.979 | 100.34 | 96.35 | **0.960** | **-0.019** |
| `arithmetic 4:2:0, RGB` | — | — | — | 239.30 | 219.07 | **0.915** | NEW |
| `baseline 4:2:0, RGBX` | 62.19 | 58.85 | 0.946 | 62.58 | 58.38 | **0.933** | **-0.014** |
| `baseline 4:2:0, fast IDCT` | 58.44 | 55.51 | 0.950 | 58.66 | 54.64 | **0.931** | **-0.018** |
| `baseline 4:2:0, float IDCT` | 64.58 | 62.02 | 0.960 | 64.87 | 61.76 | **0.952** | **-0.008** |
| `baseline 4:2:0, merged upsampling` | 48.97 | 46.59 | 0.951 | 49.19 | 45.51 | **0.925** | **-0.026** |
| `baseline 4:2:2, merged upsampling` | 59.64 | 56.80 | 0.952 | 59.92 | 55.95 | **0.934** | **-0.019** |
| `baseline 4:2:0, scale 1/2` | 34.90 | 30.98 | 0.888 | 35.00 | 30.80 | **0.880** | -0.008 |
| `baseline 4:2:0, scale 1/4` | 24.77 | 20.56 | 0.830 | 24.77 | 20.76 | **0.838** | +0.008 |
| `baseline 4:2:0, scale 1/8` | 18.44 | 14.96 | 0.811 | 18.43 | 14.96 | **0.812** | +0.001 |
| `testorig.jpg (227x149)` | 0.216 | 0.218 | 1.008 | 0.216 | 0.217 | 1.005 | -0.003 |

---

## Remaining Structural Rust / Intrinsics Costs

1. **`jidctint_avx2` safe row-slice bounds checks (`#74`):** Keeping `#![forbid(unsafe_code)]` requires `RowListMut::Shared`/`Separate` dispatch and 8 per-row `cmpq`/`ja` bounds checks. Collapsing them into a single `max_off` check was tested and reverted because LLVM could not prove per-row bounds from `max_off` and spilled 4 callee-saved registers.
2. **Regular `vmovdqu` vs non-temporal `vmovntdq` (`#74`):** On `4:4:4 RGBX`, upstream NASM uses `vmovntdq` + `sfence` whenever the 4 B/px output row is 32-byte aligned (100% of rows at width 3632), avoiding RFO traffic on the 34.6 MB output buffer. Per [ADR 0008](adr/0008-x86-64-kernels-from-nasm.md) Decision 4, Rust uses regular `vmovdqu` stores to stay fast on streaming L1 row sinks and avoid alignment branches; Rust AVX2 RGBX still beats C AVX2 by **13.4%** (`27.15 ms` vs `31.36 ms`).
3. **Portable x86-64 `float IDCT` (`1.096x` C):** Rust's safe `f32 as i32` saturates NaN and out-of-range values (`ucomiss` + branch + `cmovp` per sample on x86-64), whereas C `(int)x` lowers to a single `cvttss2si` (and AArch64 `fcvtzs` saturates natively in one instruction, giving `0.952x` on ARM64 portable). The x86-64 SIMD float IDCT uses SSE intrinsics and beats C at `0.902x`.

---

## Verification

- **Assembly gate (ADR-0044):** `cargo xtask assembly` passed (`0` assembly sites).
- **Unsafe budget (ADR-0003 / ADR-0008):** `0` new `unsafe` blocks; all kernel and decoder modules retain `#![forbid(unsafe_code)]`.
- **Static checks:** `cargo fmt --all --check`, `python3 codecs/libjpeg-turbo-rs/tools/check.py --stage static --msrv` (AArch64) and `--arch x86_64` (clippy `--all-features` and `--no-default-features --features oracle`, MSRV `1.93`, docs, skeleton, pools, upstream pin) passed.
- **Bit-identical parity (ADR-0041):** All integration tests (`wp0`–`wp11`, `parallel_decode`, doctests) passed 100% against upstream `libjpeg-turbo 3.2.1` across all 6 modes:
  - AArch64 NEON (`LIBJPEG_EXPECT_SIMD=neon`)
  - AArch64 scalar-forced (`JSIMD_FORCENONE=1`, `LIBJPEG_EXPECT_SIMD=none`)
  - AArch64 portable (`--no-default-features` vs scalar `release` oracle)
  - Rosetta 2 x86-64 AVX2 (`ROSETTA_ADVERTISE_AVX=1`, `LIBJPEG_EXPECT_SIMD=avx2`)
  - Rosetta 2 x86-64 SSE2 (`ROSETTA_ADVERTISE_AVX=1`, `JSIMD_FORCESSE2=1`, `LIBJPEG_EXPECT_SIMD=sse2`)
  - Rosetta 2 x86-64 scalar-forced (`ROSETTA_ADVERTISE_AVX=1`, `JSIMD_FORCENONE=1`, `LIBJPEG_EXPECT_SIMD=none`)
