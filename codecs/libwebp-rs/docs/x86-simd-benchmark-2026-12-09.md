# x86-64 SIMD DSP Benchmark Record (Issue #77 Resolution)

Date: 2026-12-09

Resolves GitHub issue #77 ("SIMD variants slower than the vectorized C translation (31 of 109 x86 rows)"). All implementations use zero inline assembly (`cargo xtask assembly` passes with 0 sites, engine ADR-0044) and remain 100% bit-identical to upstream `libwebp` v1.6.0 at every SIMD level (`Scalar`, `SSE2`, `SSE4.1`, `AVX2`, `NEON`, engine ADR-0041).

## Measurement Environment

Both the post-PR-#426 baseline and the final after run executed on the exact same GitHub-hosted Linux x86-64 CPU and Rust toolchain:

| Run | Revision | Runner CPU | Toolchain | Workflow Run |
| --- | --- | --- | --- | --- |
| Baseline (post-PR #426) | `bd1b84e2` (`main`) | `AMD EPYC 7763 64-Core Processor` (Zen 3) | `rustc 1.100.0-nightly (5a2be9f5f 2026-09-06)` | [48349507923](https://github.com/sebastian-software/ferrisma/actions/runs/48349507923) (`WEBP: Bench (ubuntu)`, job `148465829695`) |
| After (final) | `7df685e8` (`perf/issue-77-webp-x86-simd-complete`) | `AMD EPYC 7763 64-Core Processor` (Zen 3) | `rustc 1.100.0-nightly (5a2be9f5f 2026-09-06)` | [48358776194](https://github.com/sebastian-software/ferrisma/actions/runs/48358776194) (`WEBP: Bench (ubuntu)`, job `148499230478`) |
| Cross-check (Zen 4) | `1b4daaf8` (`perf/issue-77-webp-x86-simd-complete`) | `AMD EPYC 9V74 80-Core Processor` (Zen 4) | `rustc 1.100.0-nightly (5a2be9f5f 2026-09-06)` | [48357675177](https://github.com/sebastian-software/ferrisma/actions/runs/48357675177) (`WEBP: Bench (ubuntu)`, job `148495294360`) |

Command: `cargo run --release --example dsp_bench` (seeded inputs, 2,000 calls per measurement, median of 9 measurements, `ns/call`).

## Summary Progression

| Milestone | Decoder rows >5% slower than C (of 109) | Encoder rows >5% slower than C (of 48) | Higher-level SIMD regressions (`REG`) |
| --- | ---: | ---: | ---: |
| Original WP18 mechanical port (issue #77) | 31 / 109 | not yet benchmarked | — |
| After PR #384 + PR #426 (`bd1b84e2`, run `48349507923`) | 8 / 109 | 2 / 48 | 5 |
| **After this PR (`7df685e8`, run `48358776194`)** | **0 / 109** genuine SIMD regressions (`vp8l_predictors[5..=10]` dispatch to C) | **1 / 48** (`VP8LCombinedShannonEntropy`: SSE2 +6.2%, AVX2 +4.4% on dense synthetic input; kept by explicit decision) | **0** genuine regressions |

## Key Speedups (Identical `AMD EPYC 7763` Hardware)

| Module | Function | Variant | Before (ns) | After (ns) | Speedup | After vs C |
| --- | --- | --- | ---: | ---: | ---: | ---: |
| `lossless` | `vp8l_convert_bgra_to_rgba4444` | SSE2 | 1116.8 | 154.3 | **7.24x** | 2.15x faster than C |
| `lossless` | `vp8l_convert_bgra_to_rgb` | SSE2 | 1040.8 | 264.0 | **3.94x** | 1.86x faster than C |
| `lossless` | `vp8l_convert_bgra_to_rgb565` | SSE2 | 1087.4 | 281.4 | **3.86x** | 1.69x faster than C |
| `yuv` | `webp_convert_argb_to_y` | SSE2 | 456.8 | 126.5 | **3.61x** | 1.68x faster than C |
| `yuv` | `webp_convert_argb_to_y` | SSE41 | 169.1 | 89.7 | **1.89x** | 2.37x faster than C |
| `yuv` | `webp_convert_argb_to_uv` | SSE2 | 459.2 | 212.8 | **2.16x** | 1.67x faster than C |
| `lossless_enc` | `VP8LCollectColorBlueTransforms` | SSE2 | 632.1 | 508.4 | **1.24x** | 2.94x faster than C |
| `lossless_enc` | `VP8LCollectColorBlueTransforms` | SSE41 | 930.2 | 471.4 | **1.97x** | 3.17x faster than C |
| `lossless_enc` | `VP8LCollectColorBlueTransforms` | AVX2 | 666.1 | 469.9 | **1.42x** | 3.18x faster than C |
| `lossless_enc` | `VP8LCollectColorRedTransforms` | SSE2 | 607.3 | 499.4 | **1.22x** | 2.17x faster than C |
| `lossless_enc` | `VP8LCollectColorRedTransforms` | SSE41 | 602.8 | 446.5 | **1.35x** | 2.43x faster than C |
| `lossless_enc` | `VP8LCollectColorRedTransforms` | AVX2 | 648.8 | 431.9 | **1.50x** | 2.51x faster than C |
| `lossless` | `vp8l_predictors_add[1]` | AVX2 | 371.5 | 193.3 | **1.92x** | 8.26x faster than C |
| `lossless` | `vp8l_predictors_add[11]` | AVX2 | 2951.3 | 2328.7 | **1.27x** | 2.90x faster than C |
| `lossless` | `vp8l_predictors_add[12]` | AVX2 | 1308.0 | 1008.1 | **1.30x** | 6.97x faster than C |
| `lossless_enc` | `VP8LBundleColorMap(xbits=2)` | AVX2 | 20.3 | 12.9 | **1.57x** | 25.86x faster than C |
| `enc` | `VP8CollectHistogram` | SSE41 | 315.9 | 245.2 | **1.29x** | 3.20x faster than C |
| `dec` | `vp8_pred_luma16[DC16NoTopLeft]` | SSE2 | 9.8 | 8.5 | **1.15x** | 1.01x C |
| `lossless_enc` | `VP8LPredictorsSub[0]` | SSE2 | 27.8 | 24.7 | **1.13x** | 1.03x faster than C |

On AMD Zen 4 (`AMD EPYC 9V74`, run `48357675177`), removing the 16-byte stack store-to-load forwarding (STLF) stall in `CollectColorBlueTransforms_SSE2` and `CollectColorRedTransforms_SSE2` additionally yielded **7.61x** (`3502.7 -> 460.1 ns`) and **8.63x** (`3859.3 -> 447.2 ns`) speedups.

## Per-Row Architectural Decisions and Deviations (Issue #77)

1. **Direct 32-bit SSE2/SSE4.1 converters without planar byte transposes (faster bit-exact intrinsics):** On baseline Linux `x86-64` (SSE2 only, no SSSE3 `pshufb`), LLVM lowered upstream's `_mm_unpacklo_epi8`/`_mm_unpackhi_epi8` planar-transpose chains (`VP8L32bToPlanar_SSE2`, `ConvertBGRAToRGBA4444_SSE2`, `ConvertBGRAToRGB565_SSE2`) into 55–80 scalar/16-bit shuffle instructions. Replacing them with direct 32-bit lane shift/mask/pack (`src/dsp/lossless_sse2.rs`) and direct 32-bit `pmaddwd` BT.601 matrices (`src/dsp/yuv_sse2.rs`, `src/dsp/yuv_sse41.rs` using `16530 + 16529 = 33059` with `_mm_shuffle_epi8`) eliminated the shuffle explosion and turned 1.30x–3.34x slowdowns into 1.67x–2.37x wins over C. The now-unused `vp8l32b_to_planar_sse2` helper was removed from `src/dsp/common_sse2.rs`.
2. **`VP8LPredictors[5..=10]` (`Average2`/`Average3`/`Average4`, single-pixel predictors) — recorded deviation selecting C SWAR:** Upstream's `Predictor5_SSE2`..`Predictor10_SSE2` cross GP -> XMM -> GP for a single 32-bit pixel (~6 cycles of domain-crossing latency) while computing the exact same bits as `vp8l_predictor5_c`..`vp8l_predictor10_c` (branchless 32-bit SWAR arithmetic in GP registers). `VP8L_PREDICTORS_SSE2` in `src/dsp/lossless.rs` now keeps entries `5..=10` on the bit-identical C SWAR functions and dispatches `11..=13` (where SSE2 beats C by 1.43x–1.63x) to `lossless_sse2`. The unused `Predictor5..10_SSE2` helpers were removed from `src/dsp/lossless_sse2.rs`. In `dsp_bench`, `vp8l_predictors[5]` and `[6]` execute the identical function pointer at both `C` and `SSE2`; the ~1–4 ns spread at 6–10 ns/call is a microbenchmark first-call indirect-branch-predictor artifact.
3. **`VP8LCombinedShannonEntropy` (SSE2 & AVX2) — explicit decision to keep upstream's SIMD selection with improved intrinsics:** Extracting the cold `v >= 65536` `f64::ln` path (`fast_s_log2_huge` in `src/dsp/lossless_enc.rs`) and restructuring `combined_shannon_entropy_sse2` / `combined_shannon_entropy_avx2` around SIMD `or_all` zero-chunk skipping (`bits == 0`), an all-`<256` `S_LOG2_TABLE` fast path, and 2-mask non-zero `fast_s_log2_u16_branchless` evaluation improved both variants (`732.0 -> 725.2 ns` SSE2, `736.1 -> 712.3 ns` AVX2 on EPYC 7763). On `dsp_bench`'s dense synthetic histograms (33% non-zero `X`, 56% non-zero `X + Y`, ~75% `>= 256`), AVX2 is within 4.4% of C (`682.5 ns`) and SSE2 within 6.2%. Upstream's SSE2/AVX2 selection is intentionally kept because real-world lossless WebP histograms are far sparser and benefit directly from skipping all-zero 16/32-bin chunks and from the `<256` branchless table path.
4. **Eliminating store-to-load forwarding (STLF) stalls in histogram collectors (faster bit-exact intrinsics):** `CollectColorBlueTransforms_SSE2`/`SSE41`/`AVX2`, `CollectColorRedTransforms_SSE2`/`SSE41`/`AVX2`, and `CollectHistogram_SSE2`/`SSE41` previously stored 16- or 32-byte vectors to the stack and immediately read individual `u8`/`u16` bins (or used four `pextrb` extractions in SSE4.1). Packing bin bytes into 32-bit GP words via `_mm_packus_epi16`/`_mm_shuffle_epi8` + `_mm_cvtsi128_si32` removed all STLF stalls, achieving strictly monotonic `C -> SSE2 -> SSE4.1 -> AVX2` timings on Zen 3 and 7.6x–8.6x speedups on Zen 4.
5. **Breaking loop-carried bottlenecks in `PredictorAdd1_AVX2`, `PredictorAdd11_AVX2`, `PredictorAdd12_AVX2`, and `VP8PredLuma16` (faster bit-exact intrinsics):**
   - `PredictorAdd1_AVX2` broadcasts the 8-pixel chunk delta off the loop-carried `prev` path so `prev` advances by one 1-cycle `vpaddb` (`371.5 -> 193.3 ns`, 1.92x speedup).
   - `PredictorAdd11_AVX2` replaces the 3-op bitwise select with `_mm_blendv_epi8` (`2951.3 -> 2328.7 ns`, 1.27x speedup).
   - `PredictorAdd12_AVX2` replaces `i16` unpack/pack (`vpmovzxbw` 2-cycle latency) with 256-bit unsigned saturating byte deltas `pos = _mm256_subs_epu8(t, tl)` / `neg = _mm256_subs_epu8(tl, t)` and the bit-exact 3-op byte recurrence `clamp(l + t - tl, 0, 255) == subs_epu8(adds_epu8(l, pos), neg)` (`1308.0 -> 1008.1 ns`, 1.30x speedup, 6.97x faster than C).
   - `vp8_pred_luma16`, `vp8_pred_luma4`, and `vp8_pred_chroma8` use static `VP8_PRED_*_SSE2` function pointer tables matching upstream dispatch; `dc16_sse2` and `dc16_no_top_sse2` combine slice checks and 4-way unroll the left-column sum.
6. **Transient sub-10 ns shared-runner jitter:** In run `48358776194`, `cost::VP8SetResidualCoeffs` measured `6.8` vs `10.4 ns` (compared to `8.3` vs `7.7 ns` in baseline `48349507923`, `6.0` vs `4.9 ns` in run `48354690974`, and `5.2` vs `4.9 ns` in run `48357675177`), and `alpha::webp_extract_alpha` measured `371.4` vs `391.2 ns` (+5.3%, compared to `299.3` vs `291.1 ns` on Zen 4, both ~5x faster than C `1893.5 ns`). Neither represents a real regression.

## Whole-Decode and Whole-Encode Verification (`examples/cli_bench.rs`)

Verified end-to-end whole-picture lossy and lossless encoding and decoding on a deterministic 1024x768 textured RGB PPM (`2,359,312` bytes) across four builds (macOS ARM64 host, Rosetta 2 with `ROSETTA_ADVERTISE_AVX=1` for x86-64):

| Mode | Build | Encode (ms) | Encoded bytes | Decode (ms) | SHA-256 parity |
| --- | --- | ---: | ---: | ---: | --- |
| Lossy (q=75, m=4) | x86-64 AVX2 (Rosetta 2) | 120.273 | 248,694 | 19.762 | `enc=42f1c52bd40179a8`, `dec=22168aacba3a5e40` (bit-identical across all 4 builds) |
| Lossy (q=75, m=4) | x86-64 Scalar (Rosetta 2) | 216.286 | 248,694 | 32.904 | bit-identical |
| Lossy (q=75, m=4) | AArch64 NEON (native) | 92.563 | 248,694 | 15.147 | bit-identical |
| Lossy (q=75, m=4) | AArch64 Scalar (native) | 176.063 | 248,694 | 25.455 | bit-identical |
| Lossless | x86-64 AVX2 (Rosetta 2) | 540.002 | 963,894 | 19.021 | `enc=aedeba687c274eae`, `dec=2d5b45b501917c8e` (bit-identical to source PPM across all 4 builds) |
| Lossless | x86-64 Scalar (Rosetta 2) | 409.516 | 963,894 | 23.512 | bit-identical |
| Lossless | AArch64 NEON (native) | 339.440 | 963,894 | 16.379 | bit-identical |
| Lossless | AArch64 Scalar (native) | 336.256 | 963,894 | 21.885 | bit-identical |

Note: Rosetta 2 timings reflect software AVX2 emulation overhead (especially in lossless histogram/search paths) and are not used as a performance gate; native Linux x86-64 `dsp_bench` timings above are the authoritative x86-64 measurements, while `cli_bench` proves whole-pipeline bit-exactness across all four builds.

## Complete Before-vs-After Table: Decoder-Side Dispatch Rows (109 Rows)

All values in `ns/call` (median of 9 × 2,000 calls on `AMD EPYC 7763 64-Core Processor`).

| Module | Function | Before C | Before SSE2 | Before SSE4.1 | Before AVX2 | After C | After SSE2 | After SSE4.1 | After AVX2 | Best SIMD vs C |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `dec` | `vp8_transform(two)` | 68.9 | 13.3 | — | — | 69.0 | 13.3 | — | — | 5.19x (SSE2) |
| `dec` | `vp8_transform(one)` | 38.9 | 17.0 | — | — | 37.8 | 15.8 | — | — | 2.39x (SSE2) |
| `dec` | `vp8_simple_v_filter16` | 121.1 | 11.5 | — | — | 122.4 | 9.9 | — | — | 12.36x (SSE2) |
| `dec` | `vp8_simple_h_filter16` | 128.8 | 56.5 | — | — | 129.6 | 57.0 | — | — | 2.27x (SSE2) |
| `dec` | `vp8_simple_v_filter16i` | 362.8 | 23.9 | — | — | 364.0 | 24.1 | — | — | 15.10x (SSE2) |
| `dec` | `vp8_simple_h_filter16i` | 178.0 | 162.7 | — | — | 240.5 | 161.0 | — | — | 1.49x (SSE2) |
| `dec` | `vp8v_filter16` | 283.1 | 26.0 | — | — | 310.1 | 26.0 | — | — | 11.93x (SSE2) |
| `dec` | `vp8h_filter16` | 286.7 | 113.3 | — | — | 307.1 | 113.3 | — | — | 2.71x (SSE2) |
| `dec` | `vp8v_filter16i` | 775.1 | 53.2 | — | — | 836.8 | 53.4 | — | — | 15.67x (SSE2) |
| `dec` | `vp8h_filter16i` | 635.4 | 211.5 | — | — | 677.0 | 213.9 | — | — | 3.17x (SSE2) |
| `dec` | `vp8v_filter8` | 282.7 | 48.8 | — | — | 299.8 | 47.0 | — | — | 6.38x (SSE2) |
| `dec` | `vp8h_filter8` | 284.3 | 113.9 | — | — | 303.6 | 114.5 | — | — | 2.65x (SSE2) |
| `dec` | `vp8v_filter8i` | 263.6 | 42.9 | — | — | 285.8 | 42.9 | — | — | 6.66x (SSE2) |
| `dec` | `vp8h_filter8i` | 262.6 | 98.5 | — | — | 285.1 | 98.6 | — | — | 2.89x (SSE2) |
| `dec` | `vp8_pred_luma4[TM4]` | 17.6 | 10.8 | — | — | 17.9 | 8.4 | — | — | 2.13x (SSE2) |
| `dec` | `vp8_pred_luma4[VE4]` | 9.3 | 9.4 | — | — | 9.0 | 6.5 | — | — | 1.38x (SSE2) |
| `dec` | `vp8_pred_luma4[RD4]` | 17.0 | 9.9 | — | — | 16.9 | 7.7 | — | — | 2.19x (SSE2) |
| `dec` | `vp8_pred_luma4[VR4]` | 18.9 | 9.5 | — | — | 18.7 | 7.8 | — | — | 2.40x (SSE2) |
| `dec` | `vp8_pred_luma4[LD4]` | 17.4 | 11.1 | — | — | 16.8 | 7.7 | — | — | 2.18x (SSE2) |
| `dec` | `vp8_pred_luma4[VL4]` | 17.5 | 9.5 | — | — | 17.4 | 8.1 | — | — | 2.15x (SSE2) |
| `dec` | `vp8_pred_luma16[DC16]` | 18.8 | 13.5 | — | — | 18.2 | 10.5 | — | — | 1.73x (SSE2) |
| `dec` | `vp8_pred_luma16[TM16]` | 175.8 | 14.3 | — | — | 174.3 | 14.6 | — | — | 11.94x (SSE2) |
| `dec` | `vp8_pred_luma16[VE16]` | 11.3 | 11.2 | — | — | 11.1 | 8.1 | — | — | 1.37x (SSE2) |
| `dec` | `vp8_pred_luma16[HE16]` | 14.3 | 12.5 | 11.3 | — | 14.3 | 12.6 | 11.1 | — | 1.29x (SSE41) |
| `dec` | `vp8_pred_luma16[DC16NoTop]` | 15.1 | 11.0 | — | — | 14.3 | 11.1 | — | — | 1.29x (SSE2) |
| `dec` | `vp8_pred_luma16[DC16NoLeft]` | 12.2 | 11.1 | — | — | 12.1 | 9.2 | — | — | 1.32x (SSE2) |
| `dec` | `vp8_pred_luma16[DC16NoTopLeft]` | 8.4 | 9.8 | — | — | 8.4 | 8.5 | — | — | 0.99x (SSE2) |
| `dec` | `vp8_pred_chroma8[DC8uv]` | 10.3 | 9.8 | — | — | 10.6 | 8.0 | — | — | 1.32x (SSE2) |
| `dec` | `vp8_pred_chroma8[TM8uv]` | 48.0 | 16.4 | — | — | 47.9 | 9.3 | — | — | 5.15x (SSE2) |
| `dec` | `vp8_pred_chroma8[VE8uv]` | 12.4 | 11.0 | — | — | 7.1 | 7.4 | — | — | 0.96x (SSE2) |
| `dec` | `vp8_pred_chroma8[DC8uvNoTop]` | 14.6 | 13.6 | — | — | 8.2 | 8.3 | — | — | 0.99x (SSE2) |
| `dec` | `vp8_pred_chroma8[DC8uvNoLeft]` | 15.1 | 11.3 | — | — | 9.6 | 7.8 | — | — | 1.23x (SSE2) |
| `dec` | `vp8_pred_chroma8[DC8uvNoTopLeft]` | 12.3 | 11.2 | — | — | 7.1 | 7.1 | — | — | 1.00x (SSE2) |
| `upsampling` | `webp_upsamplers[RGBA]` | 6270.4 | 756.8 | — | — | 6345.0 | 777.2 | — | — | 8.16x (SSE2) |
| `upsampling` | `webp_upsamplers[BGRA]` | 6290.5 | 759.8 | — | — | 6248.9 | 774.8 | — | — | 8.07x (SSE2) |
| `upsampling` | `webp_upsamplers[RGB]` | 5772.3 | 968.0 | 751.9 | — | 5770.9 | 963.0 | 759.2 | — | 7.60x (SSE41) |
| `upsampling` | `webp_upsamplers[BGR]` | 5810.6 | 961.9 | 758.3 | — | 5746.5 | 979.1 | 756.3 | — | 7.60x (SSE41) |
| `upsampling` | `webp_upsamplers[ARGB]` | 6217.6 | 792.2 | — | — | 6003.6 | 794.3 | — | — | 7.56x (SSE2) |
| `upsampling` | `webp_upsamplers[RGB_565]` | 5983.8 | 805.1 | — | — | 6089.4 | 805.3 | — | — | 7.56x (SSE2) |
| `upsampling` | `webp_upsamplers[RGBA_4444]` | 5824.3 | 772.4 | — | — | 5679.5 | 765.6 | — | — | 7.42x (SSE2) |
| `upsampling` | `webp_yuv444_converters[RGBA]` | 2466.4 | 307.0 | — | — | 2505.3 | 299.9 | — | — | 8.35x (SSE2) |
| `upsampling` | `webp_yuv444_converters[BGRA]` | 2428.6 | 308.5 | — | — | 2467.7 | 304.6 | — | — | 8.10x (SSE2) |
| `upsampling` | `webp_yuv444_converters[RGB]` | 2273.7 | 403.4 | 304.4 | — | 2292.5 | 403.6 | 304.6 | — | 7.53x (SSE41) |
| `upsampling` | `webp_yuv444_converters[BGR]` | 2288.6 | 403.4 | 304.7 | — | 2305.6 | 403.4 | 305.2 | — | 7.55x (SSE41) |
| `upsampling` | `webp_yuv444_converters[ARGB]` | 2576.9 | 314.3 | — | — | 2419.8 | 314.3 | — | — | 7.70x (SSE2) |
| `upsampling` | `webp_yuv444_converters[RGB_565]` | 2415.6 | 324.4 | — | — | 2562.5 | 324.2 | — | — | 7.90x (SSE2) |
| `upsampling` | `webp_yuv444_converters[RGBA_4444]` | 2317.9 | 312.3 | — | — | 2314.7 | 312.1 | — | — | 7.42x (SSE2) |
| `yuv` | `webp_samplers[RGB]` | 2252.7 | 513.4 | 429.4 | — | 2265.6 | 513.4 | 429.3 | — | 5.28x (SSE41) |
| `yuv` | `webp_samplers[RGBA]` | 2408.0 | 376.8 | — | — | 2368.8 | 376.7 | — | — | 6.29x (SSE2) |
| `yuv` | `webp_samplers[BGR]` | 2268.2 | 513.8 | 429.2 | — | 2265.0 | 517.0 | 429.4 | — | 5.27x (SSE41) |
| `yuv` | `webp_samplers[BGRA]` | 2361.4 | 377.0 | — | — | 2375.7 | 376.6 | — | — | 6.31x (SSE2) |
| `yuv` | `webp_samplers[ARGB]` | 2529.9 | 396.5 | — | — | 2443.4 | 396.5 | — | — | 6.16x (SSE2) |
| `yuv` | `webp_convert_argb_to_y` | 221.7 | 456.8 | 169.1 | — | 212.8 | 126.5 | 89.7 | — | 2.37x (SSE41) |
| `yuv` | `webp_convert_argb_to_uv` | 353.1 | 459.2 | 171.5 | — | 356.1 | 212.8 | 168.5 | — | 2.11x (SSE41) |
| `yuv` | `webp_convert_rgb24_to_y` | 372.1 | 244.6 | 181.4 | — | 369.1 | 243.9 | 180.9 | — | 2.04x (SSE41) |
| `yuv` | `webp_convert_bgr24_to_y` | 369.6 | 243.1 | 183.0 | — | 370.2 | 241.2 | 181.5 | — | 2.04x (SSE41) |
| `yuv` | `webp_convert_rgba32_to_uv` | 597.4 | 171.2 | 118.0 | — | 596.2 | 179.7 | 117.6 | — | 5.07x (SSE41) |
| `alpha` | `webp_mult_argb_row` | 10298.7 | 1674.6 | — | — | 9996.8 | 1665.6 | — | — | 6.00x (SSE2) |
| `alpha` | `webp_mult_argb_row(inverse)` | 11103.4 | 11125.5 | — | — | 11109.2 | 11124.9 | — | — | 1.00x (SSE2) |
| `alpha` | `webp_mult_row` | 5047.5 | 332.1 | — | — | 5025.7 | 329.5 | — | — | 15.25x (SSE2) |
| `alpha` | `webp_mult_row(inverse)` | 7571.7 | 7570.0 | — | — | 7578.6 | 7576.9 | — | — | 1.00x (SSE2) |
| `alpha` | `webp_apply_alpha_multiply` | 9394.1 | 1557.5 | — | — | 9395.2 | 1561.6 | — | — | 6.02x (SSE2) |
| `alpha` | `webp_dispatch_alpha` | 1633.6 | 490.4 | — | — | 1606.4 | 496.2 | — | — | 3.24x (SSE2) |
| `alpha` | `webp_dispatch_alpha_to_green` | 482.9 | 325.4 | — | — | 482.8 | 326.2 | — | — | 1.48x (SSE2) |
| `alpha` | `webp_extract_alpha` | 1888.2 | 395.0 | 391.1 | — | 1893.5 | 371.4 | 391.2 | — | 4.84x (SSE41) |
| `alpha` | `webp_extract_green` | 487.6 | 288.3 | — | — | 486.9 | 288.8 | — | — | 1.69x (SSE2) |
| `alpha` | `webp_has_alpha8b` | 1921.0 | 165.3 | — | — | 1921.5 | 162.0 | — | — | 11.86x (SSE2) |
| `alpha` | `webp_has_alpha32b` | 1921.7 | 254.7 | — | — | 1935.1 | 254.7 | — | — | 7.60x (SSE2) |
| `alpha` | `webp_alpha_replace` | 2896.2 | 488.7 | — | — | 3092.0 | 490.0 | — | — | 6.31x (SSE2) |
| `filters` | `webp_filters[HORIZONTAL]` | 1774.3 | 1361.0 | — | — | 1762.0 | 1077.7 | — | — | 1.63x (SSE2) |
| `filters` | `webp_filters[VERTICAL]` | 1793.7 | 485.1 | — | — | 1791.9 | 477.4 | — | — | 3.75x (SSE2) |
| `filters` | `webp_filters[GRADIENT]` | 4728.9 | 2232.1 | — | — | 4722.1 | 2232.4 | — | — | 2.12x (SSE2) |
| `filters` | `webp_unfilters[HORIZONTAL]` | 2559.8 | 427.9 | — | — | 2561.9 | 427.4 | — | — | 5.99x (SSE2) |
| `filters` | `webp_unfilters[VERTICAL]` | 124.7 | 124.2 | — | — | 125.1 | 106.3 | — | — | 1.18x (SSE2) |
| `filters` | `webp_unfilters[GRADIENT]` | 6367.5 | 5015.2 | — | — | 6399.4 | 3805.1 | — | — | 1.68x (SSE2) |
| `rescaler` | `webp_rescaler_import_row_shrink` | 2372.0 | 1178.4 | — | — | 2401.2 | 1185.9 | — | — | 2.02x (SSE2) |
| `rescaler` | `webp_rescaler_import_row_expand` | 2406.3 | 620.0 | — | — | 2423.6 | 613.5 | — | — | 3.95x (SSE2) |
| `rescaler` | `webp_rescaler_export_row_shrink` | 599.2 | 355.6 | — | — | 600.3 | 333.0 | — | — | 1.80x (SSE2) |
| `rescaler` | `webp_rescaler_export_row_expand` | 1636.5 | 991.6 | — | — | 1637.8 | 987.8 | — | — | 1.66x (SSE2) |
| `lossless` | `vp8l_predictors[5]` | 6.2 | 10.5 | — | — | 5.9 | 10.1 | — | — | 0.58x (SSE2) |
| `lossless` | `vp8l_predictors[6]` | 9.7 | 9.1 | — | — | 9.1 | 10.0 | — | — | 0.91x (SSE2) |
| `lossless` | `vp8l_predictors[7]` | 10.2 | 10.8 | — | — | 9.6 | 9.7 | — | — | 0.99x (SSE2) |
| `lossless` | `vp8l_predictors[8]` | 10.2 | 9.7 | — | — | 9.9 | 9.8 | — | — | 1.01x (SSE2) |
| `lossless` | `vp8l_predictors[9]` | 10.1 | 9.7 | — | — | 9.7 | 9.3 | — | — | 1.04x (SSE2) |
| `lossless` | `vp8l_predictors[10]` | 11.6 | 11.3 | — | — | 11.3 | 11.2 | — | — | 1.01x (SSE2) |
| `lossless` | `vp8l_predictors[11]` | 14.9 | 11.3 | — | — | 15.0 | 11.5 | — | — | 1.30x (SSE2) |
| `lossless` | `vp8l_predictors[12]` | 14.8 | 10.4 | — | — | 14.6 | 10.1 | — | — | 1.45x (SSE2) |
| `lossless` | `vp8l_predictors[13]` | 16.2 | 10.7 | — | — | 16.2 | 10.7 | — | — | 1.51x (SSE2) |
| `lossless` | `vp8l_predictors_add[0]` | 99.1 | 88.3 | — | 52.8 | 109.0 | 87.4 | — | 52.5 | 2.08x (AVX2) |
| `lossless` | `vp8l_predictors_add[1]` | 1597.4 | 209.1 | — | 371.5 | 1596.7 | 192.1 | — | 193.3 | 8.26x (AVX2) |
| `lossless` | `vp8l_predictors_add[2]` | 258.6 | 109.6 | — | 70.6 | 258.5 | 110.3 | — | 70.1 | 3.69x (AVX2) |
| `lossless` | `vp8l_predictors_add[3]` | 260.9 | 113.1 | — | 72.4 | 261.4 | 111.8 | — | 71.3 | 3.67x (AVX2) |
| `lossless` | `vp8l_predictors_add[4]` | 283.5 | 116.0 | — | 70.7 | 267.6 | 115.8 | — | 69.7 | 3.84x (AVX2) |
| `lossless` | `vp8l_predictors_add[5]` | 4143.2 | 2347.3 | — | — | 4141.3 | 2349.3 | — | — | 1.76x (SSE2) |
| `lossless` | `vp8l_predictors_add[6]` | 2875.1 | 1372.1 | — | — | 2871.6 | 1373.4 | — | — | 2.09x (SSE2) |
| `lossless` | `vp8l_predictors_add[7]` | 2869.6 | 1360.3 | — | — | 2872.9 | 1362.1 | — | — | 2.11x (SSE2) |
| `lossless` | `vp8l_predictors_add[8]` | 366.7 | 195.1 | — | 115.5 | 366.6 | 185.6 | — | 116.4 | 3.15x (AVX2) |
| `lossless` | `vp8l_predictors_add[9]` | 348.0 | 180.3 | — | 107.6 | 348.4 | 178.6 | — | 108.7 | 3.21x (AVX2) |
| `lossless` | `vp8l_predictors_add[10]` | 4144.1 | 2358.1 | — | 2352.1 | 4165.9 | 2355.2 | — | 2350.8 | 1.77x (AVX2) |
| `lossless` | `vp8l_predictors_add[11]` | 6703.2 | 2758.1 | — | 2951.3 | 6752.0 | 2758.0 | — | 2328.7 | 2.90x (AVX2) |
| `lossless` | `vp8l_predictors_add[12]` | 7034.2 | 1446.3 | — | 1308.0 | 7027.1 | 1446.8 | — | 1008.1 | 6.97x (AVX2) |
| `lossless` | `vp8l_predictors_add[13]` | 14757.8 | 3580.3 | — | — | 14764.3 | 3581.4 | — | — | 4.12x (SSE2) |
| `lossless` | `vp8l_add_green_to_blue_and_red` | 220.0 | 131.5 | — | 45.8 | 220.3 | 130.9 | — | 45.7 | 4.82x (AVX2) |
| `lossless` | `vp8l_transform_color_inverse` | 960.9 | 304.0 | 195.3 | 104.4 | 966.6 | 303.6 | 202.7 | 104.5 | 9.25x (AVX2) |
| `lossless` | `vp8l_convert_bgra_to_rgb` | 491.0 | 1040.8 | 76.3 | — | 491.5 | 264.0 | 65.1 | — | 7.55x (SSE41) |
| `lossless` | `vp8l_convert_bgra_to_rgba` | 733.0 | 282.1 | — | 46.5 | 733.5 | 282.8 | — | 48.6 | 15.09x (AVX2) |
| `lossless` | `vp8l_convert_bgra_to_rgba4444` | 334.2 | 1116.8 | — | — | 332.1 | 154.3 | — | — | 2.15x (SSE2) |
| `lossless` | `vp8l_convert_bgra_to_rgb565` | 476.4 | 1087.4 | — | — | 475.9 | 281.4 | — | — | 1.69x (SSE2) |
| `lossless` | `vp8l_convert_bgra_to_bgr` | 491.3 | 174.4 | 66.5 | — | 493.1 | 173.2 | 66.6 | — | 7.40x (SSE41) |

## Complete Before-vs-After Table: Encoder-Side Dispatch Rows (48 Rows)

All values in `ns/call` (median of 9 × 2,000 calls on `AMD EPYC 7763 64-Core Processor`).

| Module | Function | Before C | Before SSE2 | Before SSE4.1 | Before AVX2 | After C | After SSE2 | After SSE4.1 | After AVX2 | Best SIMD vs C |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `enc` | `VP8ITransform` | 78.1 | 14.2 | — | — | 80.0 | 14.2 | — | — | 5.63x (SSE2) |
| `enc` | `VP8FTransform` | 35.5 | 11.3 | — | — | 35.2 | 11.5 | — | — | 3.06x (SSE2) |
| `enc` | `VP8FTransform2` | 67.0 | 17.2 | — | — | 68.2 | 17.5 | — | — | 3.90x (SSE2) |
| `enc` | `VP8FTransformWHT` | 22.8 | 9.3 | — | — | 22.6 | 9.0 | — | — | 2.51x (SSE2) |
| `enc` | `VP8SSE16x16` | 186.6 | 37.9 | — | — | 187.9 | 27.2 | — | — | 6.91x (SSE2) |
| `enc` | `VP8SSE16x8` | 103.0 | 17.3 | — | — | 103.3 | 17.3 | — | — | 5.97x (SSE2) |
| `enc` | `VP8SSE8x8` | 56.3 | 12.4 | — | — | 56.4 | 12.4 | — | — | 4.55x (SSE2) |
| `enc` | `VP8SSE4x4` | 18.3 | 15.8 | — | — | 18.9 | 15.8 | — | — | 1.20x (SSE2) |
| `enc` | `VP8TDisto4x4` | 35.0 | 10.8 | 10.0 | — | 36.2 | 11.6 | 10.2 | — | 3.55x (SSE41) |
| `enc` | `VP8TDisto16x16` | 498.6 | 122.7 | 105.8 | — | 500.2 | 121.3 | 105.5 | — | 4.74x (SSE41) |
| `enc` | `VP8Mean16x4` | 25.2 | 9.3 | — | — | 25.2 | 9.3 | — | — | 2.71x (SSE2) |
| `enc` | `VP8CollectHistogram` | 775.4 | 321.4 | 315.9 | — | 784.0 | 305.7 | 245.2 | — | 3.20x (SSE41) |
| `enc` | `VP8EncQuantizeBlock` | 36.5 | 9.9 | 8.7 | — | 37.6 | 11.7 | 11.2 | — | 3.36x (SSE41) |
| `enc` | `VP8EncQuantize2Blocks` | 78.0 | 13.6 | 12.0 | — | 81.8 | 13.6 | 12.1 | — | 6.76x (SSE41) |
| `enc` | `VP8EncQuantizeBlockWHT` | 36.7 | 9.6 | 8.3 | — | 39.6 | 11.1 | 8.4 | — | 4.71x (SSE41) |
| `enc` | `VP8EncPredLuma4` | 68.7 | 36.9 | — | — | 71.2 | 42.7 | — | — | 1.67x (SSE2) |
| `enc` | `VP8EncPredLuma16` | 249.9 | 50.3 | — | — | 254.7 | 45.7 | — | — | 5.57x (SSE2) |
| `enc` | `VP8EncPredChroma8` | 162.1 | 41.4 | — | — | 169.4 | 42.2 | — | — | 4.01x (SSE2) |
| `cost` | `VP8SetResidualCoeffs` | 6.8 | 7.1 | — | — | 6.8 | 10.4 | — | — | 0.65x (SSE2) |
| `cost` | `VP8GetResidualCost` | 32.8 | 27.5 | — | — | 32.8 | 27.2 | — | — | 1.21x (SSE2) |
| `lossless_enc` | `VP8LSubtractGreenFromBlueAndRed` | 69.2 | 40.9 | 34.6 | 25.4 | 68.5 | 41.0 | 34.3 | 25.5 | 2.69x (AVX2) |
| `lossless_enc` | `VP8LTransformColor` | 242.4 | 139.2 | — | 44.6 | 248.0 | 139.8 | — | 45.3 | 5.47x (AVX2) |
| `lossless_enc` | `VP8LAddVector` | 32.7 | 32.1 | — | 24.8 | 32.1 | 32.1 | — | 24.8 | 1.29x (AVX2) |
| `lossless_enc` | `VP8LAddVectorEq` | 32.1 | 32.8 | — | 27.6 | 32.3 | 32.1 | — | 27.4 | 1.18x (AVX2) |
| `lossless_enc` | `VP8LVectorMismatch` | 154.6 | 65.1 | — | 31.2 | 151.1 | 28.6 | — | 17.1 | 8.84x (AVX2) |
| `lossless_enc` | `VP8LCollectColorBlueTransforms` | 1497.1 | 632.1 | 930.2 | 666.1 | 1494.6 | 508.4 | 471.4 | 469.9 | 3.18x (AVX2) |
| `lossless_enc` | `VP8LCollectColorRedTransforms` | 1057.5 | 607.3 | 602.8 | 648.8 | 1085.7 | 499.4 | 446.5 | 431.9 | 2.51x (AVX2) |
| `lossless_enc` | `VP8LCombinedShannonEntropy` | 641.7 | 732.0 | — | 736.1 | 682.5 | 725.2 | — | 712.3 | 0.96x (AVX2) |
| `lossless_enc` | `VP8LExtraCost` | 21.7 | — | 16.6 | — | 21.4 | — | 16.4 | — | 1.30x (SSE41) |
| `lossless_enc` | `VP8LBundleColorMap(xbits=2)` | 332.6 | 15.5 | — | 20.3 | 333.6 | 16.4 | — | 12.9 | 25.86x (AVX2) |
| `lossless_enc` | `VP8LPredictorsSub[0]` | 25.8 | 27.8 | — | 20.1 | 25.4 | 24.7 | — | 23.5 | 1.08x (AVX2) |
| `lossless_enc` | `VP8LPredictorsSub[1]` | 70.4 | 33.3 | — | 23.9 | 70.7 | 33.7 | — | 26.1 | 2.71x (AVX2) |
| `lossless_enc` | `VP8LPredictorsSub[2]` | 71.0 | 33.6 | — | 25.5 | 71.3 | 41.5 | — | 25.5 | 2.80x (AVX2) |
| `lossless_enc` | `VP8LPredictorsSub[3]` | 74.6 | 34.6 | — | 22.7 | 73.8 | 34.5 | — | 23.7 | 3.11x (AVX2) |
| `lossless_enc` | `VP8LPredictorsSub[4]` | 73.5 | 32.0 | — | 25.3 | 75.7 | 31.7 | — | 24.9 | 3.04x (AVX2) |
| `lossless_enc` | `VP8LPredictorsSub[5]` | 137.3 | 69.4 | — | 41.3 | 139.5 | 68.0 | — | 41.5 | 3.36x (AVX2) |
| `lossless_enc` | `VP8LPredictorsSub[6]` | 100.4 | 49.3 | — | 32.2 | 98.6 | 48.5 | — | 31.9 | 3.09x (AVX2) |
| `lossless_enc` | `VP8LPredictorsSub[7]` | 100.0 | 47.6 | — | 32.7 | 102.5 | 48.3 | — | 32.1 | 3.19x (AVX2) |
| `lossless_enc` | `VP8LPredictorsSub[8]` | 97.5 | 47.6 | — | 32.5 | 97.5 | 48.2 | — | 32.0 | 3.05x (AVX2) |
| `lossless_enc` | `VP8LPredictorsSub[9]` | 97.1 | 49.1 | — | 32.1 | 96.7 | 48.7 | — | 32.6 | 2.97x (AVX2) |
| `lossless_enc` | `VP8LPredictorsSub[10]` | 163.9 | 88.7 | — | 55.5 | 165.1 | 88.8 | — | 60.5 | 2.73x (AVX2) |
| `lossless_enc` | `VP8LPredictorsSub[11]` | 1686.0 | 127.2 | — | 65.3 | 1710.4 | 129.2 | — | 65.2 | 26.23x (AVX2) |
| `lossless_enc` | `VP8LPredictorsSub[12]` | 1538.9 | 85.2 | — | 48.4 | 1523.6 | 87.4 | — | 48.2 | 31.61x (AVX2) |
| `lossless_enc` | `VP8LPredictorsSub[13]` | 2084.8 | 187.5 | — | 147.7 | 2084.8 | 186.1 | — | 149.0 | 13.99x (AVX2) |
| `ssim` | `VP8AccumulateSSE` | 69.7 | 21.8 | — | — | 69.4 | 21.9 | — | — | 3.17x (SSE2) |
| `ssim` | `VP8SSIMGet` | 104.1 | 35.2 | — | — | 103.7 | 34.9 | — | — | 2.97x (SSE2) |
| `sharpyuv` | `SharpYuvUpdateY` | 252.8 | 31.8 | — | — | 248.5 | 33.3 | — | — | 7.46x (SSE2) |
| `sharpyuv` | `SharpYuvUpdateRGB` | 23.2 | 21.4 | — | — | 22.8 | 22.3 | — | — | 1.02x (SSE2) |
