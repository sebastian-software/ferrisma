# AVIF `ferrisma-libaom` still-image encoding throughput (#625)

**Date:** 2026-12-19
**Issue:** [#625](https://github.com/sebastian-software/ferrisma/issues/625)
**Base commit:** `710164e2` (`main`)
**Measured PR commit:** `065b2cbe` (`perf/avif-libaom-throughput`)
**Hosted paired run:** GitHub Actions [`50493174930`](https://github.com/sebastian-software/ferrisma/actions/runs/50493174930) (`bench-v1-perf.yml`, `only=avif-libaom`, `ubuntu-24.04` x86-64 AVX2 and `ubuntu-24.04-arm` ARM64 NEON)
**Related ADRs:** [ADR-0025](../adr/0025-codec-selection-reference-conformance-and-image-scope.md), [ADR-0041](../adr/0041-v1-quality-gate-equivalence-with-the-ported-original.md), [ADR-0044](../adr/0044-no-assembly-acceleration-through-rust-intrinsics.md), [ADR-0049](../adr/0049-hardware-codec-adapters-policy.md), [libavif-rs ADR 0059](../../codecs/libavif-rs/docs/adr/0059-freeze-the-libaom-translation-and-gate-owned-code-on-golden-outputs.md)

## Summary

Profiling `ferrisma-libaom` still-image encoding on 12 MP photographs under `libavif 1.4.2`'s default `AOM_TUNE_IQ` configuration exposed two large upstream-unvectorized hot paths accounting for **~23%–27%** of total encode wall time:

1. **Quantization with quantization matrices (`qm_ptr != NULL && iqm_ptr != NULL`):** `AOM_TUNE_IQ` activates quantization matrices, where upstream `libaom 3.15.2` has no SIMD kernels and falls back to scalar indirect `scan[i]` loops (`quantize_fp_helper_c`, `highbd_quantize_fp_helper_c`, `aom_quantize_b_helper_c`, `aom_highbd_quantize_b_helper_c`), and `aom_highbd_quantize_b_helper_c` additionally zero-initializes a 16 KiB `idx_arr: [c_int; 4096]` stack buffer on every block.
2. **Superblock Sobel + HOG gradient computation (`lowbd_compute_gradient_info_sb`, `highbd_compute_gradient_info_sb`):** computes a 32-bit integer division `(dy << 16) / dx` per pixel (`5.5%–6.8%` of encode time).

Implementing both in [`codecs/libavif-rs/crates/aom/src/fast_paths.rs`](../../codecs/libavif-rs/crates/aom/src/fast_paths.rs) under `#![forbid(unsafe_code)]` (using safe value-based NEON and AVX2 `core::arch` intrinsics under `#[target_feature]` gated on `libaom`'s effective `AOM_SIMD_CAPS` / `AOM_SIMD_CAPS_MASK` RTCD caps, with a portable scalar fallback and `&mut [MaybeUninit<T>]` output slices) preserves **68/68 C-confirmed `libaom 3.15.2` golden parity** and **60/60 `origin/main`-vs-`HEAD` Rust matrix parity** (the hosted matrix compares Rust `base` against Rust `head` rather than stock C) while **more than doubling** `ferrisma-libaom`'s safe-code share (`0.38% → 0.80%`, `0` new `unsafe` regions):

- **Hosted Linux x86-64 AVX2 (AMD EPYC 9V74, run `50493174930`):**
  - 68-case AOM golden corpus (ABBA paired): **`-6.20%`** whole-corpus total (`30,529.6 → 28,576.1 ms`, `0.9380×`, 1σ noise `±0.07%`; per-case geomean **`-6.98%`**; top case **`-17.50%`**).
  - 12 MP (`4032×3024`, 4T, 18 cells): **`-4.4%` to `-10.7%`** (`s6`: `-8.1%` to `-10.7%`; max process peak RSS `693.5 → 689.3 MiB`).
  - 48 MP (`8064×6048`, 4T, 12 cells): **`-4.6%` to `-10.1%`** (`s6`: `-8.3%` to `-10.1%`; max process peak RSS `2,003.0 → 1,980.2 MiB`).
- **Hosted Linux ARM64 NEON (ARM Neoverse-N2, run `50493174930`):**
  - 68-case AOM golden corpus (ABBA paired): **`-5.23%`** whole-corpus total (`27,321.3 → 25,903.5 ms`, `0.9477×`, 1σ noise `±0.24%`; per-case geomean **`-6.34%`**; 64/68 faster > 2%, 0 slower).
  - 12 MP (`4032×3024`, 4T, 18 cells): **`+0.0%` to `-8.9%`** (`s8 8b 4:4:4`: `411.6 → 411.7 ms`; `s6`: `-6.9%` to `-8.9%`; max process peak RSS `752.9 → 690.6 MiB`).
  - 48 MP (`8064×6048`, 4T, 12 cells): **`-5.5%` to `-10.7%`** (`s6`: `-6.8%` to `-10.7%`; max process peak RSS `2,073.6 → 1,982.4 MiB`).
- **Local macOS ARM64 NEON (Apple M1 Ultra, 4T, `3024×4032`):**
  - 12 MP (18 cells): **`-10.8%` to `-19.5%`** across `s4`/`s6`/`s8` (`s6`: `-12.6%` to `-19.5%`; e.g. `s6 8b 4:4:4`: `880 → 708 ms` `1.24×`; `s6 8b 4:2:0`: `807 → 669 ms` `1.21×`; `s6 10b 4:4:4`: `1,015 → 847 ms` `1.20×`).

We also evaluated the three architectural questions raised in #625:

- **Still-image tiling defaults:** `avifEncoderCreate` defaults `autoTiling` to `0` (`codecs/libavif-rs/src/write.rs`), whereas Ferrisma's AVIF writer (`crates/ferrisma-avif-write/src/lib.rs`) sets `autoTiling = i32::from(threads != 1)` and `bench_still_matrix` enables `autoTiling = 1` explicitly. At 12 MP, automatic tiling selects `4×2` for landscape (`4032×3024`) and `2×4` for portrait (`3024×4032`) per `avifSetTileConfiguration` (`write.rs`), and with `row-mt=1` sits at the throughput/size/SSIMULACRA2 Pareto knee (`3.54×–3.77×` scaling on 4 real cores, `-0.05%` to `+0.11%` file size vs `1×1 1T`, `±0.02` SSIMULACRA2). Keep unchanged.
- **Encoder context / thread-pool reuse:** `aom_codec_enc_init_ver` is `0.04–0.48 ms`; cold-vs-warm Frame 1 minus Frame 2 all-intra delta at full-resolution 12 MP `s6` is `+0.43%` on macOS ARM64 and `+1.78%–+1.93%` on hosted Linux (`+2.52%` on ARM `1440×1080` and `+3.76%–+3.86%` on `960×720` 4T). Because `F1 − F2` includes cache/allocator warm-up alongside setup and keeping persistent `AV1_COMP` handles per `(w, h, depth, chroma, threads)` key adds stateful working-set retention and cross-call isolation complexity (process peak RSS during 12 MP encoding is `300–700 MiB`), Ferrisma keeps stateless per-encode lifetimes.
- **Optional hardware AV1 encoder adapters:** Remain deferred under [ADR-0049](../adr/0049-hardware-codec-adapters-policy.md). Apple Silicon still lacks a hardware AV1 encoder, Linux VA-API lacks portable 4:4:4 still-image determinism and adds host C `libva` FFI, and the software encoder gains `-5.23%` to `-6.20%` on the 68-case golden corpus and up to `-10.7%` on hosted Linux (`+0.0%` to `-10.7%` across all 60 cells) / `-19.5%` on local Apple M1 Ultra (`-10.8%` to `-19.5%`) while preserving C `libaom 3.15.2` golden bit-identity.

---

## Hardware, toolchain, and corpus

| Host | Architecture / SIMD | CPU | OS / Kernel | Rust toolchain |
| --- | --- | --- | --- | --- |
| Hosted `ubuntu-24.04` | `x86_64` / `simd(avx2)` | AMD EPYC 9V74 (4 vCPU, 2 physical cores, 2 threads/core) | Ubuntu 24.04, Linux 7.0.0-1020-azure | `rustc 1.100.0-nightly (5a2be9f5f 2026-09-06)` |
| Hosted `ubuntu-24.04-arm` | `aarch64` / NEON | ARM Neoverse-N2 (4 cores, 1 thread/core) | Ubuntu 24.04, Linux 7.0.0-1020-azure | `rustc 1.100.0-nightly (5a2be9f5f 2026-09-06)` |
| Local workstation | `aarch64` / `simd(neon)` | Apple M1 Ultra (20 cores, 64 GiB RAM) | macOS (Darwin ARM64) | `rustc 1.100.0-nightly (5a2be9f5f 2026-09-06)` |

- **68-case golden corpus:** Defined in [`codecs/libavif-rs/tools/check_aom_golden.py`](../../codecs/libavif-rs/tools/check_aom_golden.py) (`weld`, `kodim03`, `paris`, `abc`, `weld-4096x2736`; speeds `0, 4, 6, 9, 10`; depths `8/10/12`; `4:2:0` & `4:4:4`; alpha; 1T & 4T).
- **12 MP / 48 MP photographic fixture:** Tracked camera photograph [`codecs/libavif-rs/upstream/libavif/tests/data/dog_exif_extended_xmp_icc.jpg`](../../codecs/libavif-rs/upstream/libavif/tests/data/dog_exif_extended_xmp_icc.jpg) (`12,192,768` pixels = `12.2 MP`). On hosted Linux (`PIL`), the raw coded pixels are `4032×3024` (mirrored 2×2 to `8064×6048` = `48.8 MP`); on local macOS (`sips`), EXIF orientation 6 is applied to `3024×4032` (mirrored 2×2 to `6048×8064` = `48.8 MP`). Each paired comparison uses the identical BMP fixture for both `base` and `head`.

---

## Part 1: CPU profiling (`sample`, Apple M1 Ultra, 1 ms)

Single-threaded `12 MP q75` sampling (`encode_still`) before and after `fast_paths.rs`:

| Function (`10-bit 4:4:4 s6 1T`) | Before (samples) | After (samples) | Change |
| --- | ---: | ---: | --- |
| `av1_optimize_txb` (trellis RDO, sequential) | 708 | 655 | Unchanged (#1 hotspot) |
| `av1_highbd_quantize_fp_facade` → `highbd_quantize_fp_qmatrix` | 510 (~13%) | 141 (~3.7%) | **3.6× fewer samples** |
| `highbd_compute_gradient_info_sb` → `compute_gradient_info_sb_u16` | 221 (~5.5%) | 55 (~1.4%) | **4.0× fewer samples** |
| `aom_highbd_quantize_b_helper_c` + `idx_arr` `_platform_memset` | 155 + 67 = 222 (~5.7%) | 39 (~1.0%) | **5.7× fewer samples** |
| `_platform_memset` (total across encoder) | 121 | 25 | **4.8× fewer samples** |

Baseline `8-bit 4:2:0 s6 1T` showed the same top non-trellis hotspots: `av1_quantize_fp_facade` (493 samples, ~15%), `lowbd_compute_gradient_info_sb` (221, ~6.8%), and `aom_quantize_b_helper_c` (163, ~5.0%).

---

## Part 2: Paired 68-case AOM golden corpus (ABBA, hosted CI run `50493174930`)

Measured with [`codecs/libavif-rs/tools/bench_aom_pr.py`](../../codecs/libavif-rs/tools/bench_aom_pr.py) (`--rounds 3`, `ABBA` interleaved order, 1 warm-up, `main` vs `065b2cbe`):

| Runner | Base total | Head total | Paired median Δ | Ratio | 1σ noise floor | Per-case geomean | Output parity | ADR 0059 verdict |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | :---: | --- |
| `ubuntu-24.04` (EPYC 9V74, `simd(avx2)`) | 30,529.6 ms | 28,576.1 ms | **-6.20%** | `0.9380×` | `±0.07%` | **-6.98%** (`0.9302×`) | 68/68 identical | **IMPROVEMENT** |
| `ubuntu-24.04-arm` (Neoverse-N2, NEON) | 27,321.3 ms | 25,903.5 ms | **-5.23%** | `0.9477×` | `±0.24%` | **-6.34%** (`0.9366×`) | 68/68 identical | **IMPROVEMENT** |

- **x86-64 per-case distribution:** 61/68 cases faster beyond `2.0%` (top cases: `paris s0 8b 4:4:4 q0` `-17.50%`, `paris s6 10b 4:2:0 q90` `-12.49%`, `abc/kodim03/paris/weld s4 10b 4:2:0` `-10.8%` to `-11.6%`). Lossless `q100` cases (which disable quantization matrices) stayed flat (`-0.06%` to `-0.64%`). One short 4-thread case (`weld-1001x677 s9 8b 4:2:0 4T`, `14.3 ms → 14.9 ms`, `+4.50%`) had `±3.46%` 1σ noise (`6.92%` IQR) from 4-thread scheduling jitter on a 2-physical-core host.
- **ARM64 per-case distribution:** 64/68 cases faster beyond `2.0%`, **0 slower** (top cases: `kodim03/paris/weld s4 10b 4:2:0` `-10.2%` to `-10.7%`, `paris s0 8b 4:4:4 q0` `-10.04%`). Lossless `q100` stayed flat (`-0.86%` to `+0.15%`).
- *(Reporting note: during run `50493174930`, `encode_still --report-rtcd` printed `c(no` on Linux ARM64 because its `rtcd_selection()` probe was gated to `macos/aarch64` and `linux/x86_64`, even though `aom_arm_cpu_caps()` and both RTCD tables enabled NEON unconditionally on Linux ARM64. This PR widens `rtcd_selection()` in `encode_still.rs` to `target_arch = "aarch64"` and `target_arch = "x86_64"`.)*

---

## Part 3: Paired 12 MP & 48 MP still-image matrices (`q75`, `4T`, `autoTiling=1`)

Every cell below produced **100% bit-identical output bytes and FNV-1a64 hash** between Rust `origin/main` and Rust `HEAD` (60/60 hosted rows; C `libaom` parity is checked separately by the 68-case golden suite in Part 2).

### 3a. Hosted Linux x86-64 AVX2 (AMD EPYC 9V74, `4032×3024` / `8064×6048`, run `50493174930`)

| Size | Speed | Depth | Chroma | Base (ms) | Head (ms) | Paired Δ | Speedup | Peak RSS (MiB) | Hash (`base == head`) |
| --- | --- | --- | --- | ---: | ---: | ---: | ---: | ---: | --- |
| 12MP | s4 | 8b | 4:2:0 | 14,477.6 | 13,671.1 | -5.6% | 1.06× | 296.5 (was 296.3) | `7a31dfeb9dbba4b6` |
| 12MP | s6 | 8b | 4:2:0 | 1,681.0 | 1,521.7 | **-9.5%** | **1.10×** | 305.5 (was 300.3) | `c593f0d94dd617a1` |
| 12MP | s8 | 8b | 4:2:0 | 619.3 | 580.5 | -6.3% | 1.07× | 305.9 (was 300.3) | `27d3ffc2cecd6f30` |
| 12MP | s4 | 8b | 4:4:4 | 17,510.6 | 16,741.5 | -4.4% | 1.05× | 477.4 (was 475.3) | `25d7577e26f18ba1` |
| 12MP | s6 | 8b | 4:4:4 | 1,845.8 | 1,654.5 | **-10.4%** | **1.12×** | 477.4 (was 475.3) | `bfc32e3ad6b798ee` |
| 12MP | s8 | 8b | 4:4:4 | 680.9 | 633.6 | -7.0% | 1.07× | 477.4 (was 475.3) | `4d6e9fe72f80177c` |
| 12MP | s4 | 10b | 4:2:0 | 16,506.8 | 14,992.8 | -9.2% | 1.10× | 477.4 (was 475.3) | `b45b036e0be6aa10` |
| 12MP | s6 | 10b | 4:2:0 | 1,994.6 | 1,821.4 | **-8.7%** | **1.10×** | 477.4 (was 475.3) | `c0457304e3a6c971` |
| 12MP | s8 | 10b | 4:2:0 | 843.6 | 793.0 | -6.0% | 1.06× | 477.4 (was 475.3) | `fd7595a1c47662c7` |
| 12MP | s4 | 10b | 4:4:4 | 19,752.2 | 18,190.1 | -7.9% | 1.09× | 684.1 (was 690.1) | `aa2503903c03f96b` |
| 12MP | s6 | 10b | 4:4:4 | 2,286.0 | 2,041.5 | **-10.7%** | **1.12×** | 684.1 (was 690.1) | `09ec4942c73fe7f3` |
| 12MP | s8 | 10b | 4:4:4 | 995.6 | 903.4 | -9.3% | 1.10× | 684.1 (was 690.1) | `6a6e17a228fe74ed` |
| 12MP | s4 | 12b | 4:2:0 | 16,687.2 | 15,176.4 | -9.1% | 1.10× | 684.1 (was 690.1) | `1e696dcfb3c605e8` |
| 12MP | s6 | 12b | 4:2:0 | 2,036.4 | 1,871.7 | -8.1% | 1.09× | 684.1 (was 690.1) | `13700d21c679e9c2` |
| 12MP | s8 | 12b | 4:2:0 | 876.4 | 826.2 | -5.7% | 1.06× | 684.1 (was 690.1) | `b44be348d2216049` |
| 12MP | s4 | 12b | 4:4:4 | 19,797.5 | 18,293.2 | -7.6% | 1.08× | 689.3 (was 693.5) | `45cddbb62fa46ac2` |
| 12MP | s6 | 12b | 4:4:4 | 2,342.7 | 2,140.5 | -8.6% | 1.09× | 689.3 (was 693.5) | `f891a58865912f0e` |
| 12MP | s8 | 12b | 4:4:4 | 1,042.9 | 986.0 | -5.5% | 1.06× | 689.3 (was 693.5) | `3fd71bdd3a7fdebc` |
| 48MP | s6 | 8b | 4:2:0 | 6,893.8 | 6,321.4 | -8.3% | 1.09× | 1,000.3 (was 1,001.2) | `7e6673c1f2e26395` |
| 48MP | s8 | 8b | 4:2:0 | 2,544.2 | 2,428.3 | -4.6% | 1.05× | 1,002.3 (was 1,001.2) | `d7324738891fc924` |
| 48MP | s6 | 8b | 4:4:4 | 7,771.4 | 6,987.5 | **-10.1%** | **1.11×** | 1,492.7 (was 1,494.5) | `6d6b9eeff8071ae5` |
| 48MP | s8 | 8b | 4:4:4 | 2,907.7 | 2,708.6 | -6.8% | 1.07× | 1,492.7 (was 1,494.5) | `c65e313e515370e1` |
| 48MP | s6 | 10b | 4:2:0 | 8,329.3 | 7,589.9 | -8.9% | 1.10× | 1,492.7 (was 1,494.5) | `bc2f91254dbc0d25` |
| 48MP | s8 | 10b | 4:2:0 | 3,579.3 | 3,333.7 | -6.9% | 1.07× | 1,492.7 (was 1,494.5) | `3c701811ddcdbff1` |
| 48MP | s6 | 10b | 4:4:4 | 9,591.7 | 8,709.8 | **-9.2%** | **1.10×** | 1,980.0 (was 2,003.0) | `e9371f18048545ca` |
| 48MP | s8 | 10b | 4:4:4 | 4,244.3 | 3,934.4 | -7.3% | 1.08× | 1,980.2 (was 2,003.0) | `e6ff5a248f07d209` |
| 48MP | s6 | 12b | 4:2:0 | 8,509.0 | 7,795.9 | -8.4% | 1.09× | 1,980.2 (was 2,003.0) | `6a369769a31c8c95` |
| 48MP | s8 | 12b | 4:2:0 | 3,742.0 | 3,501.2 | -6.4% | 1.07× | 1,980.2 (was 2,003.0) | `7eff3d8ed7c2a1c0` |
| 48MP | s6 | 12b | 4:4:4 | 9,816.6 | 8,922.6 | **-9.1%** | **1.10×** | 1,980.2 (was 2,003.0) | `9f64e5f6d2f2056c` |
| 48MP | s8 | 12b | 4:4:4 | 4,407.3 | 4,064.5 | -7.8% | 1.08× | 1,980.2 (was 2,003.0) | `ee061779bb8830c2` |

### 3b. Hosted Linux ARM64 NEON (ARM Neoverse-N2, `4032×3024` / `8064×6048`, run `50493174930`)

| Size | Speed | Depth | Chroma | Base (ms) | Head (ms) | Paired Δ | Speedup | Peak RSS (MiB) | Hash (`base == head`) |
| --- | --- | --- | --- | ---: | ---: | ---: | ---: | ---: | --- |
| 12MP | s4 | 8b | 4:2:0 | 10,562.2 | 9,884.5 | -6.4% | 1.07× | 294.2 (was 295.6) | `7a31dfeb9dbba4b6` |
| 12MP | s6 | 8b | 4:2:0 | 1,074.0 | 978.6 | **-8.9%** | **1.10×** | 303.4 (was 303.1) | `a41e3785a9282925` |
| 12MP | s8 | 8b | 4:2:0 | 385.4 | 363.1 | -5.8% | 1.06× | 303.4 (was 303.3) | `27d3ffc2cecd6f30` |
| 12MP | s4 | 8b | 4:4:4 | 13,159.2 | 12,526.0 | -4.8% | 1.05× | 475.2 (was 475.3) | `25d7577e26f18ba1` |
| 12MP | s6 | 8b | 4:4:4 | 1,188.0 | 1,104.6 | -7.0% | 1.08× | 475.2 (was 475.3) | `054ce426cebeedea` |
| 12MP | s8 | 8b | 4:4:4 | 411.6 | 411.7 | +0.0% | 1.00× | 475.2 (was 475.3) | `4d6e9fe72f80177c` |
| 12MP | s4 | 10b | 4:2:0 | 10,633.3 | 10,011.4 | -5.8% | 1.06× | 475.2 (was 475.3) | `b45b036e0be6aa10` |
| 12MP | s6 | 10b | 4:2:0 | 1,176.7 | 1,086.6 | -7.7% | 1.08× | 475.2 (was 475.3) | `c0457304e3a6c971` |
| 12MP | s8 | 10b | 4:2:0 | 482.7 | 457.6 | -5.2% | 1.05× | 475.2 (was 475.3) | `fd473c281161c373` |
| 12MP | s4 | 10b | 4:4:4 | 13,257.5 | 12,615.6 | -4.8% | 1.05× | 687.0 (was 743.6) | `aa2503903c03f96b` |
| 12MP | s6 | 10b | 4:4:4 | 1,427.4 | 1,322.0 | -7.4% | 1.08× | 687.0 (was 743.6) | `09ec4942c73fe7f3` |
| 12MP | s8 | 10b | 4:4:4 | 602.0 | 565.5 | -6.1% | 1.06× | 687.0 (was 743.6) | `8a93ab860f907741` |
| 12MP | s4 | 12b | 4:2:0 | 10,725.3 | 10,098.8 | -5.8% | 1.06× | 687.0 (was 743.6) | `1e696dcfb3c605e8` |
| 12MP | s6 | 12b | 4:2:0 | 1,195.8 | 1,113.8 | -6.9% | 1.07× | 687.0 (was 743.6) | `13700d21c679e9c2` |
| 12MP | s8 | 12b | 4:2:0 | 497.2 | 475.0 | -4.5% | 1.05× | 687.0 (was 743.6) | `3ac876e9ac5eef58` |
| 12MP | s4 | 12b | 4:4:4 | 13,161.8 | 12,489.5 | -5.1% | 1.05× | 690.6 (was 752.9) | `45cddbb62fa46ac2` |
| 12MP | s6 | 12b | 4:4:4 | 1,443.0 | 1,329.0 | -7.9% | 1.09× | 690.6 (was 752.9) | `f891a58865912f0e` |
| 12MP | s8 | 12b | 4:4:4 | 608.6 | 567.2 | -6.8% | 1.07× | 690.6 (was 752.9) | `27cef446f8924c08` |
| 48MP | s6 | 8b | 4:2:0 | 4,446.2 | 3,969.6 | **-10.7%** | **1.12×** | 1,001.6 (was 1,079.4) | `881a53e0c69cf678` |
| 48MP | s8 | 8b | 4:2:0 | 1,611.6 | 1,502.5 | -6.8% | 1.07× | 1,001.6 (was 1,081.4) | `d7324738891fc924` |
| 48MP | s6 | 8b | 4:4:4 | 5,017.4 | 4,503.0 | **-10.3%** | **1.11×** | 1,508.9 (was 1,591.2) | `58ecb08c6dcd03e6` |
| 48MP | s8 | 8b | 4:4:4 | 1,840.4 | 1,702.9 | -7.5% | 1.08× | 1,510.4 (was 1,592.6) | `c65e313e515370e1` |
| 48MP | s6 | 10b | 4:2:0 | 4,978.4 | 4,533.7 | -8.9% | 1.10× | 1,510.4 (was 1,592.6) | `bc2f91254dbc0d25` |
| 48MP | s8 | 10b | 4:2:0 | 2,121.0 | 1,985.2 | -6.4% | 1.07× | 1,510.4 (was 1,592.6) | `3c701811ddcdbff1` |
| 48MP | s6 | 10b | 4:4:4 | 5,885.5 | 5,362.1 | -8.9% | 1.10× | 1,982.4 (was 2,073.3) | `e9371f18048545ca` |
| 48MP | s8 | 10b | 4:4:4 | 2,487.5 | 2,314.4 | -7.0% | 1.07× | 1,982.4 (was 2,073.6) | `e6ff5a248f07d209` |
| 48MP | s6 | 12b | 4:2:0 | 5,062.5 | 4,612.2 | -8.9% | 1.10× | 1,982.4 (was 2,073.6) | `6a369769a31c8c95` |
| 48MP | s8 | 12b | 4:2:0 | 2,172.3 | 2,053.4 | -5.5% | 1.06× | 1,982.4 (was 2,073.6) | `7eff3d8ed7c2a1c0` |
| 48MP | s6 | 12b | 4:4:4 | 5,963.9 | 5,557.9 | -6.8% | 1.07× | 1,982.4 (was 2,073.6) | `9f64e5f6d2f2056c` |
| 48MP | s8 | 12b | 4:4:4 | 2,520.2 | 2,339.6 | -7.2% | 1.08× | 1,982.4 (was 2,073.6) | `ee061779bb8830c2` |

### 3c. Local macOS ARM64 NEON (Apple M1 Ultra, `3024×4032` / `6048×8064`, `4T`)

| Size | Speed | Depth | Chroma | Base (ms) | Head (ms) | Delta | Speedup | Peak RSS (MiB) |
| --- | --- | --- | --- | ---: | ---: | ---: | ---: | ---: |
| 12MP | s4 | 8b | 4:2:0 | 7,748 | 6,762 | -12.7% | 1.15× | 320.3 |
| 12MP | s6 | 8b | 4:2:0 | 807 | 669 | **-17.1%** | **1.21×** | 323.1 |
| 12MP | s8 | 8b | 4:2:0 | 277 | 243 | -12.1% | 1.14× | 323.3 |
| 12MP | s4 | 8b | 4:4:4 | 8,833 | 7,881 | -10.8% | 1.12× | 607.3 |
| 12MP | s6 | 8b | 4:4:4 | 880 | 708 | **-19.5%** | **1.24×** | 607.3 |
| 12MP | s8 | 8b | 4:4:4 | 291 | 250 | -14.2% | 1.17× | 607.3 |
| 12MP | s4 | 10b | 4:2:0 | 8,232 | 6,820 | -17.2% | 1.21× | 655.1 |
| 12MP | s6 | 10b | 4:2:0 | 898 | 742 | **-17.3%** | **1.21×** | 655.1 |
| 12MP | s8 | 10b | 4:2:0 | 373 | 315 | -15.4% | 1.18× | 655.1 |
| 12MP | s4 | 10b | 4:4:4 | 10,084 | 8,652 | -14.2% | 1.17× | 942.5 |
| 12MP | s6 | 10b | 4:4:4 | 1,015 | 847 | **-16.6%** | **1.20×** | 942.5 |
| 12MP | s8 | 10b | 4:4:4 | 407 | 343 | -15.8% | 1.19× | 942.5 |
| 12MP | s4 | 12b | 4:2:0 | 8,265 | 6,909 | -16.4% | 1.20× | 942.5 |
| 12MP | s6 | 12b | 4:2:0 | 903 | 748 | **-17.2%** | **1.21×** | 942.5 |
| 12MP | s8 | 12b | 4:2:0 | 381 | 323 | -15.2% | 1.18× | 942.5 |
| 12MP | s4 | 12b | 4:4:4 | 9,980 | 8,783 | -12.0% | 1.14× | 942.5 |
| 12MP | s6 | 12b | 4:4:4 | 1,002 | 875 | -12.6% | 1.14× | 942.5 |
| 12MP | s8 | 12b | 4:4:4 | 417 | 358 | -14.2% | 1.16× | 942.5 |
| 48MP | s6 | 8b | 4:2:0 | — | 2,715 | — | — | 1,237.5 |
| 48MP | s8 | 8b | 4:2:0 | — | 1,100 | — | — | 1,244.8 |
| 48MP | s6 | 10b | 4:4:4 | — | 3,411 | — | — | 2,828.9 |
| 48MP | s8 | 10b | 4:4:4 | — | 1,385 | — | — | 2,829.8 |

*(Note: `Peak RSS` is process-wide `ru_maxrss` accumulated across the matrix run; higher bit-depth / 4:4:4 rows set the high-water mark for subsequent rows in the same process.)*

---

## Part 4: Tiling, `row-mt`, and SSIMULACRA2 evaluation

### 4a. Tiling & `row-mt` sweep with SSIMULACRA2 (Apple M1 Ultra, portrait `3024×4032`, `q75 s6`, `reps=3`)

SSIMULACRA2 was scored with `scripts/bench/quality-match` against the uncompressed `dog12.png` reference. Because `fast_paths.rs` is bit-identical to `origin/main`, file size and SSIMULACRA2 are unchanged. Note that `avifEncoderCreate` defaults `autoTiling` to `0`, whereas Ferrisma's AVIF writer (`crates/ferrisma-avif-write`) enables `autoTiling = 1` when `threads != 1` (and `bench_still_matrix` sets `autoTiling = 1` explicitly); for portrait `3024×4032`, `avifSetTileConfiguration(8, 3024, 4032)` selects `2×4` tiles (`tileColsLog2=1, tileRowsLog2=2`).

| Config | Depth/Chroma | Threads | Tiles | `row-mt` | Base wall (ms) | Speedup vs 1T | Bytes | Size vs `1×1` | SSIMULACRA2 |
| --- | --- | ---: | --- | :---: | ---: | ---: | ---: | ---: | ---: |
| `baseline-1T` | 8b 4:2:0 | 1T | `1×1` | 1 | 3,003.8 | 1.00× | 1,663,408 | +0.00% | 81.124 |
| `1x1-rowmt1` | 8b 4:2:0 | 4T | `1×1` | 1 | 874.3 | 3.44× | 1,664,107 | +0.04% | 81.133 |
| `2x2-rowmt1` | 8b 4:2:0 | 4T | `2×2` | 1 | 823.9 | 3.65× | 1,664,347 | +0.06% | 81.123 |
| **`auto-2x4-rowmt1` (Ferrisma MT)** | **8b 4:2:0** | **4T** | **`auto(2×4)`** | **1** | **796.6** | **3.77×** | **1,664,805** | **+0.08%** | **81.131** |
| `auto-2x4-rowmt0` | 8b 4:2:0 | 4T | `auto(2×4)` | 0 | 831.4 | 3.61× | 1,665,127 | +0.10% | 81.144 |
| `4x4-rowmt1` | 8b 4:2:0 | 4T | `4×4` | 1 | 798.5 | 3.76× | 1,665,947 | +0.15% | 81.103 |
| `8x4-rowmt1` | 8b 4:2:0 | 4T | `8×4` | 1 | 797.6 | 3.77× | 1,667,423 | +0.24% | 81.104 |
| `baseline-1T` | 10b 4:4:4 | 1T | `1×1` | 1 | 3,641.8 | 1.00× | 1,758,452 | +0.00% | 84.038 |
| `1x1-rowmt1` | 10b 4:4:4 | 4T | `1×1` | 1 | 1,048.2 | 3.47× | 1,759,245 | +0.05% | 84.022 |
| `2x2-rowmt1` | 10b 4:4:4 | 4T | `2×2` | 1 | 1,006.2 | 3.62× | 1,759,418 | +0.05% | 84.014 |
| **`auto-2x4-rowmt1` (Ferrisma MT)** | **10b 4:4:4** | **4T** | **`auto(2×4)`** | **1** | **1,011.4** | **3.60×** | **1,760,331** | **+0.11%** | **84.058** |
| `auto-2x4-rowmt0` | 10b 4:4:4 | 4T | `auto(2×4)` | 0 | 1,050.9 | 3.47× | 1,759,865 | +0.08% | 84.036 |
| `4x4-rowmt1` | 10b 4:4:4 | 4T | `4×4` | 1 | 989.9 | 3.68× | 1,760,829 | +0.14% | 84.020 |
| `8x4-rowmt1` | 10b 4:4:4 | 4T | `8×4` | 1 | 990.2 | 3.68× | 1,762,217 | +0.21% | 84.065 |

### 4b. Hosted Linux tiling confirmation (`HEAD`, landscape `4032×3024`, `q75 s6`, `4T`, run `50493174930`)

For landscape `4032×3024`, `avifSetTileConfiguration(8, 4032, 3024)` selects `4×2` tiles (`tileColsLog2=2, tileRowsLog2=1`).

| Config (`10b 4:4:4`) | EPYC 9V74 (`x86_64`) | Speedup vs 1T | Neoverse-N2 (`aarch64`) | Speedup vs 1T | Size vs `1×1` |
| --- | ---: | ---: | ---: | ---: | ---: |
| `1×1` 1T baseline | 4,854.4 ms | 1.00× | 4,672.6 ms | 1.00× | +0.00% |
| `1×1` `row-mt=1` 4T | 2,142.7 ms | 2.27× | 1,397.8 ms | 3.34× | +0.04% |
| `2×2` `row-mt=1` 4T | 2,112.4 ms | 2.30× | 1,346.8 ms | 3.47× | -0.00% |
| **`auto(4×2)` `row-mt=1` 4T** | **2,096.7 ms** | **2.32×** | **1,320.2 ms** | **3.54×** | **-0.05%** |
| `auto(4×2)` `row-mt=0` 4T | 2,104.7 ms | 2.31× | 1,477.8 ms | 3.16× | -0.05% |
| `4×4` `row-mt=1` 4T | 2,088.3 ms | 2.32× | 1,324.7 ms | 3.53× | +0.05% |
| `8×4` `row-mt=1` 4T | 2,084.6 ms | 2.33× | 1,318.1 ms | 3.54× | +0.13% |

**Decision:** Ferrisma's multithreaded `autoTiling=1` (`4×2` landscape / `2×4` portrait at 12 MP) + `row-mt=1` already captures `98%–99%+` of available tile parallelism on 4 threads (and scales to `10.4×` on 20 threads on M1 Ultra, `3,714 → 358 ms` on `10b 4:4:4`) with negligible file-size and SSIMULACRA2 impact (`±0.02`). Finer manual tile grids (`4×4` / `8×4`) save `<= 2.1%` on M1 Ultra (`1,011.4 → 989.9 ms` on `10b 4:4:4`, `0%` on `8b 4:2:0`) and `<= 0.6%` on hosted Linux while increasing file size and diverging from `libavif`'s `autoTiling` grid, so defaults remain unchanged.

---

## Part 5: Encoder initialization & same-context reuse overhead

Measured with `bench_still_matrix --mode=reuse` (`AOM_USAGE_ALL_INTRA`, `cq=16`, `8b 4:2:0`, `4T`, `reps=3`), comparing cold Frame 1 (which includes deferred `av1_create_compressor`, worker thread spawn, and initial cache/allocator warm-up) against warm Frame 2 on the exact same `aom_codec_ctx_t`:

| Geometry | Speed | Host | Init (ms) | Destroy active (ms) | Cold F1 (ms) | Warm F2 (ms) | F1−F2 Δ | Δ share |
| --- | --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `480×360` | s6 | M1 Ultra | 0.04 | 0.08 | 32.91 | 32.55 | +0.37 ms | +1.12% |
| `480×360` | s8 | M1 Ultra | 0.04 | 0.07 | 15.13 | 15.02 | +0.10 ms | +0.69% |
| `1440×1080` | s6 | M1 Ultra | 0.04 | 0.10 | 142.28 | 141.95 | +0.33 ms | +0.23% |
| `3024×4032` | s6 | M1 Ultra | 0.08 | 0.13 | 709.57 | 706.50 | +3.07 ms | +0.43% |
| `480×360` | s6 | Neoverse-N2 | 0.05 | 0.23 | 45.96 | 45.46 | +0.51 ms | +1.10% |
| `960×720` | s6 | Neoverse-N2 | 0.06 | 1.71 | 109.19 | 104.98 | +4.21 ms | +3.86% |
| `1440×1080` | s6 | Neoverse-N2 | 0.08 | 0.31 | 200.88 | 195.81 | +5.07 ms | +2.52% |
| `4032×3024` | s6 | Neoverse-N2 | 0.14 | 9.20 | 1,026.64 | 1,006.86 | +19.79 ms | +1.93% |
| `480×360` | s6 | EPYC 9V74 | 0.23 | 0.20 | 61.36 | 60.18 | +1.18 ms | +1.92% |
| `960×720` | s6 | EPYC 9V74 | 0.23 | 0.25 | 153.86 | 148.07 | +5.79 ms | +3.76% |
| `1440×1080` | s6 | EPYC 9V74 | 0.23 | 0.27 | 291.74 | 289.34 | +2.40 ms | +0.82% |
| `4032×3024` | s6 | EPYC 9V74 | 0.32 | 9.34 | 1,638.58 | 1,609.44 | +29.13 ms | +1.78% |

*(Note: on Linux, `bench_still_matrix` in run `50493174930` printed the full-resolution row label as `3024x4032` while encoding the `4032×3024` PIL BMP; the label formatting has since been fixed to `format!("{w}x{h}")`. Also note that `F1 − F2` captures both one-time encoder setup and CPU/allocator cache warm-up rather than setup in isolation.)*

**Decision:** For full-resolution 12 MP `s6` encodes, the `F1 − F2` delta is `< 0.5%` on macOS (`+0.43%`) and `< 2.0%` on hosted Linux (`+1.78%` x86-64, `+1.93%` ARM64), while smaller hosted geometries show up to `+2.52%` (`1440×1080` ARM) and `+3.76%–+3.86%` (`960×720` 4T). Caching persistent `AV1_COMP` contexts across calls would require keying by `(w, h, depth, chroma, threads)`, managing cross-call state isolation, and retaining allocated encoder working sets between jobs (process-wide `ru_maxrss` during 12 MP encoding reaches `300–700 MiB`, though idle retained memory per cached handle was not measured separately). Ferrisma keeps stateless per-encode encoder lifetimes.

---

## Part 6: Hardware AV1 encoder adapters (ADR-0049)

Optional hardware AV1 encoder adapters remain deferred under [ADR-0049](../adr/0049-hardware-codec-adapters-policy.md):

- **Apple VideoToolbox:** No Apple Silicon generation provides a hardware AV1 encoder.
- **Linux VA-API:** Requires host C `libva` + vendor driver FFI, targets video-oriented 4:2:0 profiles on recent discrete/integrated GPUs (absent on standard cloud CPUs such as AWS Graviton and headless x86-64 VMs), and cannot satisfy ADR-0041 bit-identity or reproducible SSIMULACRA2 calibration.
- **Software headroom:** With `#625`, `ferrisma-libaom` improves by `-5.23%` to `-6.20%` on the 68-case golden corpus and up to `-10.7%` (hosted Linux) / `-19.5%` (local Apple M1 Ultra) on 12–48 MP still photographs—preserving 68/68 C `libaom 3.15.2` golden bit-identity with zero assembly and `#![forbid(unsafe_code)]` fast paths.

---

## Reproduction commands

```sh
# 1. Verify all 68/68 C-confirmed AOM goldens bit-identically
python3 codecs/libavif-rs/tools/check_aom_golden.py --implementation rust

# 2. Run element-by-element parity tests for fast_paths (11 sizes x 3 log_scales x 8 distributions x 4 parameter sets x 8/highbd, plus forced-scalar subprocess)
cargo test --release --locked -p ferrisma-libaom --test fast_paths_parity

# 3. Verify ADR 0059 safety ratchet and ADR-0044 zero-assembly gate
cargo xtask aom-unsafe --base origin/main
cargo xtask assembly

# 4. Run paired hosted Linux x86-64 & ARM64 benchmarks
gh workflow run bench-v1-perf.yml --ref perf/avif-libaom-throughput -f only=avif-libaom
```
