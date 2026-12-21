# Hosted AVX-512 and ARM64 DotProd/I8MM evaluation (#245)

**Date:** 2026-12-21
**Issue:** [#245](https://github.com/sebastian-software/ferrisma/issues/245)
**Measured commit:** `2b3ea7b4` (`perf/issue-245-simd`, rebased on `main` `899309c0`)
**Hosted paired run:** GitHub Actions [`50782168031`](https://github.com/sebastian-software/ferrisma/actions/runs/50782168031) (`bench-v1-perf.yml`, `only=simd-eval`, standard GitHub runners `ubuntu-24.04` and `ubuntu-24.04-arm`, zero Blacksmith minutes)
**Related ADRs:** [ADR-0020](../adr/0020-kernel-crate-and-isa-dispatch.md), [ADR-0021](../adr/0021-working-precision-policy.md), [ADR-0041](../adr/0041-v1-quality-gate-equivalence-with-the-ported-original.md), [ADR-0044](../adr/0044-no-assembly-acceleration-through-rust-intrinsics.md)

## Summary and decisions

Paired ABBA benchmarks and hardware differential verification on unloaded standard GitHub runners establish clear, empirical decisions for every track of [#245](https://github.com/sebastian-software/ferrisma/issues/245):

1. **`ferrisma-kernels` AVX-512 — ADOPTED AS DEFAULT ON x86-64 (`DEFAULT_CEILING = IsaLevel::Avx512`):**
   - All **22/22 `ferrisma-kernels` differential tests** pass on real AVX-512 hardware (`AMD EPYC 9V45`, exercising `scalar`, `avx2`, and `avx512`).
   - Isolated kernels gain **1.77× (`-43.5%`)** on 24 MP `horizontal_rgba`, **1.14× (`-12.0%`)** on fused `vertical_rgba`, **1.68×–1.99× (`-40.6%` to `-49.9%`)** on sRGB EOTF/OETF, **1.87×–2.00×** on post-downscale sharpening (`gaussian_horizontal_rgba` `Dot2` and `unsharp_mask_rgba`), and **1.63×–1.97×** on HDR PQ/HLG transfers.
   - End-to-end 12 MP `ferrisma` CLI runs gain **-16.0% to -30.2%** in transform time (**-7.2% to -9.1%** total wall time on PNG8/PNG16/sharpen, **-1.7% to -3.8%** on WebP).
   - Consistent with [ADR-0021](../adr/0021-working-precision-policy.md) rule 1 (`f32` paths are bounded against the `f64` oracle within 1 code rather than required to be bit-identical across ISA widths, just as `Neon` and `Avx2` already differ in tap reassociation), enabling `Avx512` by default requires **zero new kernel code and zero new `unsafe` blocks** (`384` blocks unchanged). Callers needing byte-identical outputs across mixed AVX2/AVX-512 x86-64 hosts retain explicit `--kernel-level=avx2` (`TransformOptions::with_kernel_level_ceiling(Some(KernelLevel::Avx2))`) and `--reference` (`WorkingPrecision::F64Reference`).
2. **`ferrisma-libjxl` `skcms-skx` — KEPT AS OPT-IN FEATURE:**
   - **9/9 `skcms_transform` tests** pass with `--features skcms-skx` on `AMD EPYC 9V45`, measuring **1.19×–1.40× (`-16.0%` to `-28.8%`)** on 12.2 MP Display P3 → sRGB transforms (`8888→8888` and `fff→8888` bit-identical to HSW; `fff→fff` differs in `f32` rounding).
   - Remains behind Cargo feature `ferrisma-libjxl/skcms-skx` pending a dedicated C-`skcms` SKX-vs-Rust-SKX parity gate under ADR-0041.
3. **ARM64 DotProd (`vdotq_s32`) & I8MM (`vmmlaq_s32`) for `libaom` and `dav1d` — NOT PORTED (0% STILL-IMAGE HEADROOM):**
   - On `ARM Neoverse-N2` (`ubuntu-24.04-arm`, `asimddp` + `i8mm` verified), stock C `libaom 3.15.2` still-image encoding (`12 MP`, `s4`/`s6`/`s8`, `8b`/`10b`, `4:2:0`/`4:4:4`, 1T & 4T) shows **`-0.6%` to `+0.4%`** (`1.00×`, all 3 hashes identical) across `NEON` (`0x03`), `NEON+DotProd` (`0x07`), and `NEON+DotProd+I8MM` (`0x0f`). Upstream DotProd/I8MM kernels target inter-frame video motion estimation/compensation, which does not execute in `ALLINTRA` AVIF still encoding.
   - Stock C `dav1d 1.5.4` still-image decoding shows **`-0.1%` to `+0.1%`** (`dav1d`'s ARM64 DotProd/I8MM dispatch exists only in `src/arm/mc.h` for inter-frame motion compensation).
4. **Codec AVX-512 (`libaom`, `dav1d`, `libjxl`) — NOT PORTED (`libaom`/`dav1d`); DEFERRED (`libjxl` VarDCT):**
   - Stock C `libaom 3.15.2` still-image encoding (`AVX2` `0x1ff` vs `AVX-512` `0x3ff`): **`-0.4%` to `+0.3%`** (`1.00×`, bit-identical) → no still-image benefit.
   - Stock C `dav1d 1.5.4` still-image decoding (`AVX2` `0x2f` vs unrestricted `AVX-512 ICL`): **`-0.4%` to `-3.0%`** (`1.00×–1.03×`, 1–4 ms on 12 MP) → insufficient return for a full AVX-512 intrinsic port.
   - Stock C `libjxl` Highway (`AVX2` vs `AVX3/AVX3_DL/AVX3_ZEN4`): lossless decode/encode is flat (`-0.4%` to `-1.0%`), while VarDCT shows **`-4.5%` to `-5.4%`** on decode and **`-9.5%` (1T) to `-14.2%` (4T)** on encode (with bitstream differences relative to AVX2). Deferred as a separate future optimization if VarDCT AVX-512 becomes a priority.
5. **ARM64 SVE / SVE2 — REMAINS PARKED:**
   - Unchanged per ADR-0020: blocked on Rust stabilizing `stdarch_aarch64_sve` intrinsics and scalable vector types.

---

## Hardware and reproduction

| Job | Runner | CPU | Verified ISA flags | Scripts |
| --- | --- | --- | --- | --- |
| `simd-eval-x86` | `ubuntu-24.04` | AMD EPYC 9V45 96-Core Processor (4 vCPU) | `avx512f`, `avx512bw`, `avx512cd`, `avx512dq`, `avx512vl`, `fma` | [`scripts/bench/ci-perf/simd_eval_x86.sh`](../../scripts/bench/ci-perf/simd_eval_x86.sh) |
| `simd-eval-arm` | `ubuntu-24.04-arm` | ARM Neoverse-N2 (4 cores) | `asimddp` (DotProd), `i8mm` | [`scripts/bench/ci-perf/simd_eval_arm.sh`](../../scripts/bench/ci-perf/simd_eval_arm.sh) |

Fixture: tracked 12.2 MP camera photograph [`codecs/libavif-rs/upstream/libavif/tests/data/dog_exif_extended_xmp_icc.jpg`](../../codecs/libavif-rs/upstream/libavif/tests/data/dog_exif_extended_xmp_icc.jpg) (`4032×3024` coded / `3024×4032` EXIF-6 upright). All A/B comparisons used ABBA-interleaved execution within the same runner invocation after warm-up.

---

## Track 1A: `ferrisma-kernels` AVX-512 (`AMD EPYC 9V45`)

`cargo test --locked --release -p ferrisma-kernels --test differential -- --nocapture`: **22 passed, 0 failed** (`levels exercised by tests: scalar, avx2, avx512`).

### Core resampling and sRGB transfer kernels (24 MP → 1600w Lanczos3)

| Level | `horizontal_rgba` ms | `vertical_rgba` fused ms | `axpy` ms | `srgb_to_linear` 24 MP ms | `linear_to_srgb_u16` 1.7 MP ms | Resample total ms |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `powf-ref` | - | - | - | 761.7 | 56.6 | - |
| `scalar` | 1169.0 | 293.4 | 338.6 | 214.7 | 40.5 | 1462.4 |
| `avx2` | 37.0 | 5.0 | 8.0 | 78.6 | 10.1 | 42.0 |
| **`avx512`** | **20.9 (1.77×)** | **4.4 (1.14×)** | **6.7 (1.19×)** | **39.4 (1.99×)** | **6.0 (1.68×)** | **25.4 (1.65×)** |

### Sharpening and HDR transfer kernels

| Level | `gauss r=3` 1.7 MP ms | `gauss r=5` 1.7 MP ms | `usm` opaque 1.7 MP ms | `usm` alpha 1.7 MP ms | `pq_eotf` 24 MP ms | `pq_oetf_u16` 1.7 MP ms | `hlg_inv` 24 MP ms | `hlg_oetf_u16` 1.7 MP ms |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `scalar` | 51.8 | 78.1 | 9.8 | 8.9 | 993.1 | 55.8 | 151.6 | 20.0 |
| `avx2` | 5.1 | 8.4 | 0.8 | 4.6 | 292.2 | 23.2 | 42.6 | 7.8 |
| **`avx512`** | **2.7 (1.89×)** | **4.5 (1.87×)** | **0.4 (2.00×)** | **4.6 (1.00×)** | **151.9 (1.92×)** | **12.7 (1.83×)** | **21.6 (1.97×)** | **4.8 (1.63×)** |

---

## Track 1B: `ferrisma` CLI end-to-end ABBA (`avx2` vs `avx512`, 12.2 MP)

3 ABBA rounds (6 reps per arm), median timings:

| Case | `avx2` transform ms | `avx512` transform ms | Transform Δ | `avx2` total ms | `avx512` total ms | Total Δ | Bit-identical? |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | :---: |
| `12MP jpg->webp 1600w lanczos3 1T` | 59.18 | 49.72 | **-16.0%** | 267.45 | 257.32 | -3.8% | yes |
| `12MP jpg->webp 1600w lanczos3 4T` | 15.23 | 10.63 | **-30.2%** | 223.47 | 219.75 | -1.7% | yes |
| `12MP jpg->png8 1600w lanczos3 1T` | 60.39 | 50.56 | **-16.3%** | 135.98 | 126.13 | **-7.2%** | diff (4-slot vs 2-slot) |
| `12MP jpg->png8 1600w area 1T` | 43.81 | 40.56 | -7.4% | 116.05 | 112.55 | -3.0% | diff (4-slot vs 2-slot) |
| `12MP jpg->png8 1600w sharpen 1T` | 75.27 | 62.60 | **-16.8%** | 149.33 | 137.77 | **-7.7%** | diff (4-slot vs 2-slot) |
| `12MP jpg->png8 1600w sharpen 4T` | 40.68 | 36.23 | -10.9% | 116.45 | 111.87 | -3.9% | diff (4-slot vs 2-slot) |
| `12MP jpg->png16 1600w lanczos3 1T` | 58.39 | 44.28 | **-24.2%** | 146.52 | 133.14 | **-9.1%** | diff (4-slot vs 2-slot) |
| `12MP png16->png16 1600w lanczos3 1T` | 124.91 | 92.87 | **-25.7%** | 372.46 | 341.53 | **-8.3%** | diff (4-slot vs 2-slot) |

---

## Track 1C: `ferrisma-libjxl` `skcms-skx` ABBA (`AMD EPYC 9V45`, 12.2 MP)

`cargo test --locked --release -p ferrisma-libjxl --features skcms-skx --test skcms_transform`: **9 passed, 0 failed**.

| Case | HSW (AVX2) ms | SKX (AVX-512) ms | Δ | Speedup | Bit-identical? |
| --- | ---: | ---: | ---: | ---: | :---: |
| `p3_to_srgb_8888_to_8888` | 211.17 | 177.48 | -16.0% | 1.19× | yes |
| `p3_to_srgb_fff_to_8888` | 181.85 | 129.56 | -28.8% | 1.40× | yes |
| `p3_to_srgb_fff_to_fff` | 260.93 | 207.29 | -20.6% | 1.26× | diff |

---

## Track 2: ARM64 DotProd & I8MM C-original headroom (`ARM Neoverse-N2`)

### Track 2A: C `libaom 3.15.2` still encode (`AOM_SIMD_CAPS_MASK`: `0x03` NEON vs `0x07` +DotProd vs `0x0f` +I8MM)

| Case | NEON ms | +DotProd ms | DotProd Δ | +I8MM ms | I8MM vs NEON Δ | I8MM vs DotProd Δ | Hashes identical? |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | :---: |
| `12MP s6 8b 4:2:0 1T` | 4093.4 | 4088.1 | -0.1% | 4088.0 | -0.1% | -0.0% | all 3 |
| `12MP s6 8b 4:2:0 4T` | 1123.4 | 1125.3 | +0.2% | 1124.4 | +0.1% | -0.1% | all 3 |
| `12MP s6 8b 4:4:4 4T` | 1260.5 | 1265.1 | +0.4% | 1265.8 | +0.4% | +0.1% | all 3 |
| `12MP s6 10b 4:2:0 4T` | 1268.0 | 1263.2 | -0.4% | 1267.4 | -0.0% | +0.3% | all 3 |
| `12MP s6 10b 4:4:4 4T` | 1489.7 | 1493.0 | +0.2% | 1486.9 | -0.2% | -0.4% | all 3 |
| `12MP s8 8b 4:2:0 4T` | 423.7 | 421.0 | -0.6% | 422.2 | -0.4% | +0.3% | all 3 |
| `12MP s4 8b 4:2:0 4T` | 7333.2 | 7332.7 | -0.0% | 7338.9 | +0.1% | +0.1% | all 3 |
| `12MP s4 10b 4:4:4 4T` | 9147.5 | 9146.9 | -0.0% | 9144.9 | -0.0% | -0.0% | all 3 |

### Track 2B: C `dav1d 1.5.4` still decode (`DAV1D_CPU_MASK`: `0x1` NEON vs `0x3` +DotProd vs `0x7` +I8MM)

| Case | NEON ms | +DotProd ms | +I8MM ms | Δ (I8MM vs NEON) | Bit-identical? |
| --- | ---: | ---: | ---: | ---: | :---: |
| `12MP 8b 4:2:0 1T` | 187.1 | 187.0 | 187.0 | -0.1% | yes |
| `12MP 10b 4:4:4 1T` | 250.4 | 250.8 | 250.4 | +0.0% | yes |
| `12MP 10b 4:4:4 4T` | 158.8 | 158.9 | 159.0 | +0.1% | yes |

---

## Track 3: Codec AVX-512 C-original headroom (`AMD EPYC 9V45`)

### Track 3A: C `libaom 3.15.2` still encode (`AOM_SIMD_CAPS_MASK`: `0x1ff` AVX2 vs `0x3ff` AVX-512)

| Case | AVX2 ms | AVX-512 ms | Δ | Speedup | Bit-identical? |
| --- | ---: | ---: | ---: | ---: | :---: |
| `12MP s6 8b 4:2:0 1T` | 3550.1 | 3544.8 | -0.1% | 1.00× | yes |
| `12MP s6 8b 4:2:0 4T` | 1321.9 | 1322.4 | +0.0% | 1.00× | yes |
| `12MP s6 8b 4:4:4 4T` | 1454.4 | 1458.8 | +0.3% | 1.00× | yes |
| `12MP s6 10b 4:4:4 4T` | 1689.8 | 1682.6 | -0.4% | 1.00× | yes |
| `12MP s4 8b 4:2:0 4T` | 7899.7 | 7865.2 | -0.4% | 1.00× | yes |

### Track 3B: C `dav1d 1.5.4` still decode (`DAV1D_CPU_MASK=0x2f` AVX2 vs unrestricted AVX-512 ICL)

| Case | AVX2 ms | AVX-512 ICL ms | Δ | Speedup | Bit-identical? |
| --- | ---: | ---: | ---: | ---: | :---: |
| `12MP 8b 4:2:0 1T` | 135.1 | 133.5 | -1.2% | 1.01× | yes |
| `12MP 8b 4:2:0 4T` | 94.6 | 93.2 | -1.4% | 1.01× | yes |
| `12MP 8b 4:4:4 1T` | 146.1 | 141.7 | -3.0% | 1.03× | yes |
| `12MP 10b 4:2:0 1T` | 147.9 | 147.2 | -0.4% | 1.00× | yes |
| `12MP 10b 4:4:4 1T` | 177.0 | 172.9 | -2.3% | 1.02× | yes |
| `12MP 10b 4:4:4 4T` | 124.4 | 121.8 | -2.1% | 1.02× | yes |

### Track 3C: C `libjxl` Highway (`AVX2` vs `AVX3/AVX3_DL/AVX3_ZEN4`)

| Case | HWY AVX2 ms | HWY AVX-512 ms | Δ | Speedup | Bit-identical? |
| --- | ---: | ---: | ---: | ---: | :---: |
| `12MP decode VarDCT 1T` | 234.1 | 221.5 | -5.4% | 1.06× | - |
| `12MP decode VarDCT 4T` | 89.3 | 85.3 | -4.5% | 1.05× | - |
| `12MP decode Lossless 1T` | 423.2 | 418.9 | -1.0% | 1.01× | - |
| `12MP decode Lossless 4T` | 137.2 | 136.5 | -0.6% | 1.01× | - |
| `12MP encode Lossless e2 1T` | 844.3 | 840.6 | -0.4% | 1.00× | yes |
| `12MP encode VarDCT e7 d1 1T` | 2650.9 | 2399.0 | -9.5% | 1.10× | diff |
| `12MP encode VarDCT e7 d1 4T` | 1408.8 | 1208.9 | -14.2% | 1.17× | diff |
