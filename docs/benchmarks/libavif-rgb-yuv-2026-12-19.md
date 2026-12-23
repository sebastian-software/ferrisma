# `libavif` RGB<->YUV conversion measurement and `ferrisma-kernels` SIMD acceleration (2026-12-19)

Measurement and optimization record for GitHub issue
[#626](https://github.com/sebastian-software/ferrisma/issues/626) ("Measure
`libavif` RGB<->YUV conversion cost and add targeted SIMD kernels in
`ferrisma-kernels` if hot"), replacing `#167` (optional `libyuv` backend,
closed as `wontfix` per [ADR-0025](../adr/0025-codec-selection-reference-conformance-and-image-scope.md)).

> **Superseded in part (2026-12-23):** the conclusion that SIMD for `YUV->RGB` is
> not warranted no longer holds. See
> [libavif-yuv-rgb-2026-12-23.md](libavif-yuv-rgb-2026-12-23.md).

## Summary of findings and action taken

1. **Baseline profile across ARM64 and x86-64 showed a sharp `RGB->YUV` vs `YUV->RGB` asymmetry:**
   - **`YUV->RGB` (`avifImageYUVToRGB`)** already runs through `libavif`'s
     specialized LUT fast paths (`avifImageYUV8ToRGB8Color`,
     `avifImageYUV16ToRGB16Color`) with internal row threading: **415–442 MP/s**
     on hosted x86-64 (4 vCPUs), **588–731 MP/s** on hosted ARM64 Linux (4
     cores), and **966–1,163 MP/s** on Apple M1 Ultra (4 threads). At default
     AVIF `speed=6`, `YUV->RGB` is only **1.1%–4.6%** of modeled stage totals
     (`10–28 ms` on 12 MP). Adding SIMD for `YUV->RGB` is therefore **not**
     warranted (and AVIF-to-AVIF workflows can already skip RGB conversion
     entirely via [ADR-0046](../adr/0046-chroma-aware-native-avif-yuv-pipeline.md)).
   - **`RGB->YUV` (`avifImageRGBToYUV` + `ferrisma-avif-write` strip intake)**
     was **2.5× to 5.0× slower** than `YUV->RGB` on every host: **46–86 MP/s**
     single-threaded on x86-64 (`552 ms` on 48 MP 10/12-bit 4:4:4 at 4T; `1,042 ms`
     at 1T) and **48–78 MP/s** single-threaded on ARM64 Linux. At fast AVIF
     `speed=9` (12 MP 8-bit 4:2:0, 4T), `RGB->YUV` alone consumed **15.7%–17.4%**
     of the modeled AVIF→AVIF stage sum (with combined RGB↔YUV at **20.4%–23.0%**).
   - **Root causes identified in code:**
     1. Upstream `libavif`'s built-in `avifImageRGBToYUV` has no specialized
        fast path: its generic 2×2 `f32` loop executes five scalar `f32`
        divisions per pixel and 1.5–3 un-inlined cross-module `avifRoundf` →
        libc `floorf` calls per pixel (36M calls on a 12 MP 4:4:4 image).
     2. In `ferrisma-avif-write`, opaque rows (`!has_alpha`) stripped alpha into
        the 3-channel conversion strip via a serial per-pixel
        `Vec::extend_from_slice(&pixel[..3])` loop (plus a branching
        `rgba.iter().any(...)` range check on 10/12-bit), making opaque frames
        measurably **slower** than 4-channel alpha frames on all three hosts.
2. **Targeted, bit-identical SIMD `RGB->YUV` kernels in `ferrisma-kernels` (`LanesF32`):**
   - Added `LanesF32` (`Scalar` 1-wide, `Neon` 4-wide, `Avx2` 8-wide; `Avx512`
     delegates to `Avx2`, with `cpu.avx2` explicitly checked in
     `has_avx512_features`) and three safe entry points
     (`Kernels::rgb_u8_to_yuv_u8`, `rgb_u8_to_yuv_u16`, `rgb_u16_to_yuv_u16`)
     using `ferrisma-simd` checked loads/stores and zero assembly
     ([ADR-0044](../adr/0044-no-assembly-acceleration-through-rust-intrinsics.md)).
   - Output planes (`YuvPlanesMut`) use `&mut [MaybeUninit<T>]` end-to-end so
     `ferrisma-avif-write` writes directly into freshly `malloc`-allocated
     `libavif` planes without creating uninitialized typed slices or adding a
     pre-zeroing pass.
   - Preserves `libavif`'s exact IEEE-754 `f32` evaluation order (separate
     multiply/add without FMA, exact IEEE-754 `div`, row-major 2×2 chroma
     summation, and `floor(x + 0.5)` clamping). Verified **100% bit-identical**
     to `reformat::avifImageRGBToYUV` across all **270** tested combinations of
     depths (`8→8`, `8→10`, `8→12`, `10→10`, `12→12`), chroma layouts
     (`4:4:4`, `4:2:2`, `4:2:0`), opaque/alpha, BT.601/BT.709/BT.2020, and both
     odd and even dimensions (`17×13`, `32×18`, `33×19`), with automatic
     fallback to `avifImageRGBToYUV` for `Identity` / `YCgCo` matrices.
   - Replaced per-pixel `extend_from_slice` in `ferrisma-avif-write`'s
     `write_row` / `write_row_u16` with pre-sized slice writes and a branchless
     bitwise-OR depth range check, keeping `required_frame_bytes` unchanged.
3. **Measured speedup and peak memory:**
   - **Hosted Linux x86-64 (`AMD EPYC 9V74`, AVX2, same runner `runnervmdxvd2`):**
     isolated `RGB->YUV` is **4.19× to 12.25× faster** (12 MP 8-bit 4:2:0 1T:
     `139.7 → 15.1 ms`, **9.28×**; 4T: `69.4 → 11.3 ms`, **6.16×**; 12 MP 8-bit
     4:4:4 1T: `216.5 → 17.7 ms`, **12.25×**; 48 MP 10-bit 4:4:4 4T:
     `552.2 → 125.0 ms`, **4.42×**). Modeled stage sum on 12 MP `speed=9` 4T
     drops **−11.4%** (`457.8 → 405.6 ms`); combined RGB↔YUV share at default
     `speed=6` drops to **1.6%–2.3%** (same-size) and **4.3%–5.3%** (4×
     downscale). Post-`MaybeUninit` re-measurement on hosted x86-64 (`Intel Xeon
     6975P-C`, run `50481477095`) confirmed sustained AVX2 throughput
     (`627–826 MP/s` on 12 MP 8-bit 4:2:0) and measured actual end-to-end
     `transcode()` wall time at `386.2 ms` (`speed=9` 4T) / `1,664.5 ms`
     (`speed=6` 4T).
   - **Hosted Linux ARM64 (`ARM Neoverse-N2`, NEON, same runner `runnervm0bzw9`, post-`MaybeUninit`):**
     isolated `RGB->YUV` is **2.48× to 4.50× faster** (12 MP 8-bit 4:2:0 1T:
     `154.4 → 36.2 ms`, **4.26×**; 4T: `50.4 → 15.0 ms`, **3.36×**; 12 MP 8-bit
     4:4:4 1T: `196.0 → 43.5 ms`, **4.50×**; 48 MP 10-bit 4:4:4 4T:
     `379.3 → 151.6 ms`, **2.50×**), with no systematic regression from
     `MaybeUninit` (most cells matched or slightly improved on the
     pre-`MaybeUninit` run `50479371554`, with normal run-to-run variance such
     as `74.53 → 81.33 ms` on 48 MP 8-bit 4:4:4 4T). Modeled
     stage sum at `speed=6` puts combined RGB↔YUV at **2.3%–3.0%** (same-size)
     and **5.2%–5.5%** (4× downscale); actual end-to-end `transcode()` runs in
     `312.5 ms` (`speed=9` 4T) / `1,225.7 ms` (`speed=6` 4T).
   - **Apple M1 Ultra (macOS ARM64, NEON, loaded workstation, post-`MaybeUninit`):**
     isolated `RGB->YUV` is **4.11× to 7.27× faster**, reaching
     **1,854–2,189 MP/s** on 8-bit 4T (`79.9 → 13.6 ms` 1T, `28.8 → 6.5 ms` 4T
     on 12 MP 8-bit 4:2:0; `491.6 → 81.2 ms` 1T on 48 MP 10-bit 4:4:4). Actual
     end-to-end `transcode()` runs in `182.9 ms` (`speed=9` 4T) / `841.4 ms`
     (`speed=6` 4T).
   - **Peak managed memory (invariant):** `ferrisma-avif-write::required_frame_bytes`
     is byte-for-byte unchanged (3-channel opaque strip preserved, zero extra
     buffers allocated). Actual `transcode()` reports identical managed memory
     across x86-64, ARM64 Linux, and macOS ARM64: **54.55 MiB** peak managed
     (`19.66 MiB` encoder frame) on 12 MP 8-bit 4:2:0, **109.14 MiB**
     (`39.31 MiB` encoder frame) on 12 MP 10-bit 4:2:0, **59.36–59.54 MiB**
     (`4.37 MiB` encoder frame) on 12 MP→3 MP 8-bit, and **198.03–198.25 MiB**
     (`17.46 MiB` encoder frame) on 48 MP→12 MP 8-bit.

## Environments, methodology, and provenance

Measured with `cargo run --locked --release --features cli --example avif_rgb_yuv_bench`:
- **Part 1 (isolated conversion):** median of **5** timed repetitions after **1** warm-up.
- **Part 2 (modeled stage breakdown):** independent stage medians (**1** warm-up + **3** timed repetitions for `dav1d`, `Transform`, `RGB->YUV`, and `libaom`; **1** warm-up + **5** timed repetitions for `YUV->RGB`), summed into `Stage sum ms`.
- **Part 3 (actual end-to-end `transcode()`):** full `ferrisma::pipeline::transcode` AVIF→AVIF calls (**1** warm-up + **3** timed repetitions) recording real `Decode`, `Transform`, `Encode`, `Total`, `Peak managed MiB`, and `Enc frame MiB`.

| Host | Architecture & CPU | OS / Toolchain | Load & Provenance |
| --- | --- | --- | --- |
| Hosted Linux x86-64 (`ubuntu-24.04`, `runnervmdxvd2`) | `x86_64`, AMD EPYC 9V74 (2 cores / 4 SMT threads, AVX2 + FMA; default ceiling `Avx2`) | Ubuntu 24.04 (`7.0.0-1020-azure`), `rustc 1.100.0-nightly (5a2be9f5f 2026-09-06)` | Unloaded CI runner; Before: [run 50476721430](https://github.com/sebastian-software/ferrisma/actions/runs/50476721430) (`9b5039bb`); After: [run 50479371554](https://github.com/sebastian-software/ferrisma/actions/runs/50479371554) (`f440e31d`) |
| Hosted Linux x86-64 (`ubuntu-24.04`, `ip-10-0-141-189`) | `x86_64`, Intel Xeon 6975P-C (2 cores / 4 SMT threads, AVX2 + FMA; default ceiling `Avx2`) | Ubuntu 24.04 (`7.0.0-1018-aws`), `rustc 1.100.0-nightly (5a2be9f5f 2026-09-06)` | Unloaded CI runner; Post-`MaybeUninit` + Part 3 actual e2e: [run 50481477095](https://github.com/sebastian-software/ferrisma/actions/runs/50481477095) (`a8a6dfbe`) |
| Hosted Linux ARM64 (`ubuntu-24.04-arm`, `runnervm0bzw9`) | `aarch64`, ARM Neoverse-N2 (4 physical cores, NEON) | Ubuntu 24.04 (`7.0.0-1020-azure`), `rustc 1.100.0-nightly (5a2be9f5f 2026-09-06)` | Unloaded CI runner; Before: [run 50476721430](https://github.com/sebastian-software/ferrisma/actions/runs/50476721430) (`9b5039bb`); Post-`MaybeUninit` After + Part 3: [run 50481477095](https://github.com/sebastian-software/ferrisma/actions/runs/50481477095) (`a8a6dfbe`) |
| Local macOS ARM64 | `aarch64`, Apple M1 Ultra (20 cores, 64 GiB RAM, NEON) | macOS Darwin 27.2.0, `rustc 1.100.0-nightly (5a2be9f5f 2026-09-06)` | Indicative local workstation (load avg `7.7–10.2`); Before (`9b5039bb` pre-commit) vs Post-`MaybeUninit` After (`a8a6dfbe`) |

## Part 1: Isolated `YUV->RGB` and `RGB->YUV` before vs after

### Hosted Linux x86-64 (`AMD EPYC 9V74`, 4 vCPUs, AVX2, `50476721430` → `50479371554`)

| Size | Depth | Chroma | Alpha | Threads | `YUV->RGB` ms (MP/s) | `RGB->YUV` before ms (MP/s) | `RGB->YUV` after ms (MP/s) | `RGB->YUV` speedup |
| --- | ---: | --- | --- | ---: | ---: | ---: | ---: | ---: |
| 12 MP (4000×3000) | 8 | 4:2:0 | no | 1 | 58.24 (206.1) | 139.72 (85.9) | **15.06 (796.8)** | **9.28×** |
| 12 MP (4000×3000) | 8 | 4:2:0 | no | 4 | 28.11 (426.9) | 69.36 (173.0) | **11.26 (1065.9)** | **6.16×** |
| 12 MP (4000×3000) | 8 | 4:2:0 | yes | 1 | 62.97 (190.6) | 140.05 (85.7) | **15.73 (762.8)** | **8.90×** |
| 12 MP (4000×3000) | 8 | 4:2:0 | yes | 4 | 30.10 (398.7) | 65.15 (184.2) | **9.87 (1215.8)** | **6.60×** |
| 12 MP (4000×3000) | 8 | 4:2:2 | no | 1 | 59.19 (202.7) | 157.03 (76.4) | **16.76 (715.9)** | **9.37×** |
| 12 MP (4000×3000) | 8 | 4:2:2 | no | 4 | 28.32 (423.7) | 81.13 (147.9) | **11.66 (1028.9)** | **6.96×** |
| 12 MP (4000×3000) | 8 | 4:4:4 | no | 1 | 56.78 (211.3) | 216.48 (55.4) | **17.67 (679.1)** | **12.25×** |
| 12 MP (4000×3000) | 8 | 4:4:4 | no | 4 | 27.50 (436.4) | 103.72 (115.7) | **11.97 (1002.8)** | **8.66×** |
| 12 MP (4000×3000) | 10 | 4:2:0 | no | 1 | 57.95 (207.1) | 155.05 (77.4) | **25.46 (471.4)** | **6.09×** |
| 12 MP (4000×3000) | 10 | 4:2:0 | no | 4 | 27.82 (431.4) | 86.19 (139.2) | **18.42 (651.6)** | **4.68×** |
| 12 MP (4000×3000) | 10 | 4:2:0 | yes | 1 | 64.59 (185.8) | 155.52 (77.2) | **19.35 (620.1)** | **8.04×** |
| 12 MP (4000×3000) | 10 | 4:2:0 | yes | 4 | 31.22 (384.3) | 82.10 (146.2) | **13.61 (881.7)** | **6.03×** |
| 12 MP (4000×3000) | 10 | 4:2:2 | no | 1 | 58.04 (206.7) | 170.48 (70.4) | **27.95 (429.3)** | **6.10×** |
| 12 MP (4000×3000) | 10 | 4:2:2 | no | 4 | 27.84 (431.0) | 96.33 (124.6) | **19.03 (630.7)** | **5.06×** |
| 12 MP (4000×3000) | 10 | 4:4:4 | no | 1 | 58.58 (204.9) | 229.98 (52.2) | **28.35 (423.3)** | **8.11×** |
| 12 MP (4000×3000) | 10 | 4:4:4 | no | 4 | 28.02 (428.3) | 120.37 (99.7) | **19.41 (618.3)** | **6.20×** |
| 12 MP (4000×3000) | 12 | 4:2:0 | no | 1 | 58.09 (206.6) | 154.89 (77.5) | **25.48 (471.0)** | **6.08×** |
| 12 MP (4000×3000) | 12 | 4:2:0 | no | 4 | 28.49 (421.2) | 85.93 (139.7) | **18.54 (647.3)** | **4.63×** |
| 12 MP (4000×3000) | 12 | 4:2:2 | no | 1 | 58.26 (206.0) | 170.60 (70.3) | **27.97 (429.0)** | **6.10×** |
| 12 MP (4000×3000) | 12 | 4:2:2 | no | 4 | 28.53 (420.6) | 96.39 (124.5) | **19.15 (626.6)** | **5.03×** |
| 12 MP (4000×3000) | 12 | 4:4:4 | no | 1 | 59.07 (203.1) | 229.96 (52.2) | **28.40 (422.5)** | **8.10×** |
| 12 MP (4000×3000) | 12 | 4:4:4 | no | 4 | 28.83 (416.2) | 120.83 (99.3) | **19.33 (620.8)** | **6.25×** |
| 48 MP (8000×6000) | 8 | 4:2:0 | no | 1 | 222.51 (215.7) | 558.08 (86.0) | **61.00 (786.9)** | **9.15×** |
| 48 MP (8000×6000) | 8 | 4:2:0 | no | 4 | 108.73 (441.4) | 275.27 (174.4) | **44.79 (1071.8)** | **6.15×** |
| 48 MP (8000×6000) | 8 | 4:2:0 | yes | 1 | 238.80 (201.0) | 581.15 (82.6) | **83.04 (578.0)** | **7.00×** |
| 48 MP (8000×6000) | 8 | 4:2:0 | yes | 4 | 117.23 (409.5) | 268.89 (178.5) | **45.07 (1065.0)** | **5.97×** |
| 48 MP (8000×6000) | 8 | 4:2:2 | no | 1 | 223.33 (214.9) | 627.36 (76.5) | **67.72 (708.8)** | **9.26×** |
| 48 MP (8000×6000) | 8 | 4:2:2 | no | 4 | 110.20 (435.6) | 318.43 (150.7) | **46.83 (1025.0)** | **6.80×** |
| 48 MP (8000×6000) | 8 | 4:4:4 | no | 1 | 225.71 (212.7) | 908.33 (52.8) | **112.78 (425.6)** | **8.05×** |
| 48 MP (8000×6000) | 8 | 4:4:4 | no | 4 | 109.50 (438.4) | 433.05 (110.8) | **64.19 (747.8)** | **6.75×** |
| 48 MP (8000×6000) | 10 | 4:2:0 | no | 1 | 228.87 (209.7) | 657.84 (73.0) | **142.69 (336.4)** | **4.61×** |
| 48 MP (8000×6000) | 10 | 4:2:0 | no | 4 | 110.65 (433.8) | 359.84 (133.4) | **84.98 (564.8)** | **4.23×** |
| 48 MP (8000×6000) | 10 | 4:2:0 | yes | 1 | 255.98 (187.5) | 700.55 (68.5) | **157.13 (305.5)** | **4.46×** |
| 48 MP (8000×6000) | 10 | 4:2:0 | yes | 4 | 124.02 (387.0) | 368.93 (130.1) | **88.05 (545.1)** | **4.19×** |
| 48 MP (8000×6000) | 10 | 4:2:2 | no | 1 | 229.62 (209.0) | 742.56 (64.6) | **172.57 (278.2)** | **4.30×** |
| 48 MP (8000×6000) | 10 | 4:2:2 | no | 4 | 110.78 (433.3) | 417.60 (114.9) | **98.28 (488.4)** | **4.25×** |
| 48 MP (8000×6000) | 10 | 4:4:4 | no | 1 | 231.23 (207.6) | 1041.61 (46.1) | **230.97 (207.8)** | **4.51×** |
| 48 MP (8000×6000) | 10 | 4:4:4 | no | 4 | 111.01 (432.4) | 552.20 (86.9) | **124.97 (384.1)** | **4.42×** |
| 48 MP (8000×6000) | 12 | 4:2:0 | no | 1 | 229.32 (209.3) | 659.42 (72.8) | **142.35 (337.2)** | **4.63×** |
| 48 MP (8000×6000) | 12 | 4:2:0 | no | 4 | 112.83 (425.4) | 363.17 (132.2) | **85.86 (559.1)** | **4.23×** |
| 48 MP (8000×6000) | 12 | 4:2:2 | no | 1 | 230.00 (208.7) | 744.03 (64.5) | **171.59 (279.7)** | **4.34×** |
| 48 MP (8000×6000) | 12 | 4:2:2 | no | 4 | 112.87 (425.3) | 417.91 (114.9) | **97.65 (491.5)** | **4.28×** |
| 48 MP (8000×6000) | 12 | 4:4:4 | no | 1 | 232.66 (206.3) | 1039.78 (46.2) | **231.73 (207.1)** | **4.49×** |
| 48 MP (8000×6000) | 12 | 4:4:4 | no | 4 | 114.17 (420.4) | 554.02 (86.6) | **126.95 (378.1)** | **4.36×** |

Post-`MaybeUninit` confirmation on hosted x86-64 (`Intel Xeon 6975P-C`, run `50481477095`, `a8a6dfbe`): 12 MP 8b 4:2:0 `19.14 ms` 1T (`626.9 MP/s`) / `17.83 ms` 4T (`672.9 MP/s`) / `14.53 ms` 4T alpha (`825.8 MP/s`); 12 MP 10b 4:4:4 `27.38 ms` 1T / `22.10 ms` 4T; 48 MP 10b 4:4:4 `204.53 ms` 1T / `123.60 ms` 4T (`388.3 MP/s`).

### Hosted Linux ARM64 (`ARM Neoverse-N2`, 4 cores, NEON, `50476721430` → `50481477095` post-`MaybeUninit`)

| Size | Depth | Chroma | Alpha | Threads | `YUV->RGB` ms (MP/s) | `RGB->YUV` before ms (MP/s) | `RGB->YUV` after ms (MP/s) | `RGB->YUV` speedup |
| --- | ---: | --- | --- | ---: | ---: | ---: | ---: | ---: |
| 12 MP (4000×3000) | 8 | 4:2:0 | no | 1 | 65.79 (182.4) | 154.39 (77.7) | **36.23 (331.3)** | **4.26×** |
| 12 MP (4000×3000) | 8 | 4:2:0 | no | 4 | 16.66 (720.2) | 50.36 (238.3) | **14.99 (800.5)** | **3.36×** |
| 12 MP (4000×3000) | 8 | 4:2:0 | yes | 1 | 71.68 (167.4) | 151.92 (79.0) | **36.16 (331.8)** | **4.20×** |
| 12 MP (4000×3000) | 8 | 4:2:0 | yes | 4 | 18.14 (661.6) | 44.49 (269.7) | **13.78 (871.1)** | **3.23×** |
| 12 MP (4000×3000) | 8 | 4:2:2 | no | 1 | 66.22 (181.2) | 170.20 (70.5) | **39.14 (306.6)** | **4.35×** |
| 12 MP (4000×3000) | 8 | 4:2:2 | no | 4 | 16.80 (714.3) | 56.86 (211.0) | **15.77 (760.9)** | **3.61×** |
| 12 MP (4000×3000) | 8 | 4:4:4 | no | 1 | 66.12 (181.5) | 196.01 (61.2) | **43.54 (275.6)** | **4.50×** |
| 12 MP (4000×3000) | 8 | 4:4:4 | no | 4 | 16.89 (710.5) | 61.50 (195.1) | **16.92 (709.4)** | **3.63×** |
| 12 MP (4000×3000) | 10 | 4:2:0 | no | 1 | 72.73 (165.0) | 176.26 (68.1) | **45.48 (263.8)** | **3.88×** |
| 12 MP (4000×3000) | 10 | 4:2:0 | no | 4 | 18.47 (649.6) | 71.03 (169.0) | **23.12 (519.1)** | **3.07×** |
| 12 MP (4000×3000) | 10 | 4:2:0 | yes | 1 | 83.35 (144.0) | 173.23 (69.3) | **42.06 (285.3)** | **4.12×** |
| 12 MP (4000×3000) | 10 | 4:2:0 | yes | 4 | 21.46 (559.1) | 64.34 (186.5) | **17.11 (701.3)** | **3.76×** |
| 12 MP (4000×3000) | 10 | 4:2:2 | no | 1 | 73.03 (164.3) | 192.77 (62.3) | **44.39 (270.3)** | **4.34×** |
| 12 MP (4000×3000) | 10 | 4:2:2 | no | 4 | 18.81 (637.9) | 76.66 (156.5) | **22.71 (528.3)** | **3.38×** |
| 12 MP (4000×3000) | 10 | 4:4:4 | no | 1 | 73.11 (164.1) | 217.53 (55.2) | **49.16 (244.1)** | **4.42×** |
| 12 MP (4000×3000) | 10 | 4:4:4 | no | 4 | 18.68 (642.3) | 82.52 (145.4) | **23.74 (505.4)** | **3.48×** |
| 12 MP (4000×3000) | 12 | 4:2:0 | no | 1 | 73.89 (162.4) | 175.66 (68.3) | **45.57 (263.3)** | **3.85×** |
| 12 MP (4000×3000) | 12 | 4:2:0 | no | 4 | 18.74 (640.4) | 71.68 (167.4) | **22.26 (539.0)** | **3.22×** |
| 12 MP (4000×3000) | 12 | 4:2:2 | no | 1 | 73.54 (163.2) | 192.61 (62.3) | **44.23 (271.3)** | **4.35×** |
| 12 MP (4000×3000) | 12 | 4:2:2 | no | 4 | 18.87 (636.0) | 77.42 (155.0) | **22.22 (540.1)** | **3.48×** |
| 12 MP (4000×3000) | 12 | 4:4:4 | no | 1 | 74.70 (160.6) | 217.24 (55.2) | **49.13 (244.3)** | **4.42×** |
| 12 MP (4000×3000) | 12 | 4:4:4 | no | 4 | 19.13 (627.2) | 82.44 (145.6) | **23.24 (516.4)** | **3.55×** |
| 48 MP (8000×6000) | 8 | 4:2:0 | no | 1 | 262.68 (182.7) | 614.45 (78.1) | **145.52 (329.8)** | **4.22×** |
| 48 MP (8000×6000) | 8 | 4:2:0 | no | 4 | 66.30 (724.0) | 197.49 (243.0) | **56.84 (844.4)** | **3.47×** |
| 48 MP (8000×6000) | 8 | 4:2:0 | yes | 1 | 285.13 (168.3) | 629.28 (76.3) | **148.80 (322.6)** | **4.23×** |
| 48 MP (8000×6000) | 8 | 4:2:0 | yes | 4 | 72.25 (664.4) | 181.53 (264.4) | **51.18 (937.9)** | **3.55×** |
| 48 MP (8000×6000) | 8 | 4:2:2 | no | 1 | 263.76 (182.0) | 675.22 (71.1) | **157.23 (305.3)** | **4.29×** |
| 48 MP (8000×6000) | 8 | 4:2:2 | no | 4 | 66.91 (717.4) | 213.34 (225.0) | **61.17 (784.7)** | **3.49×** |
| 48 MP (8000×6000) | 8 | 4:4:4 | no | 1 | 264.39 (181.6) | 816.25 (58.8) | **193.23 (248.4)** | **4.22×** |
| 48 MP (8000×6000) | 8 | 4:4:4 | no | 4 | 67.37 (712.5) | 258.34 (185.8) | **81.33 (590.2)** | **3.18×** |
| 48 MP (8000×6000) | 10 | 4:2:0 | no | 1 | 291.77 (164.5) | 738.46 (65.0) | **221.34 (216.9)** | **3.34×** |
| 48 MP (8000×6000) | 10 | 4:2:0 | no | 4 | 73.78 (650.6) | 299.34 (160.4) | **104.38 (459.9)** | **2.87×** |
| 48 MP (8000×6000) | 10 | 4:2:0 | yes | 1 | 334.08 (143.7) | 763.47 (62.9) | **238.36 (201.4)** | **3.20×** |
| 48 MP (8000×6000) | 10 | 4:2:0 | yes | 4 | 85.26 (563.0) | 292.84 (163.9) | **103.58 (463.4)** | **2.83×** |
| 48 MP (8000×6000) | 10 | 4:2:2 | no | 1 | 290.52 (165.2) | 826.32 (58.1) | **237.22 (202.3)** | **3.48×** |
| 48 MP (8000×6000) | 10 | 4:2:2 | no | 4 | 110.27 (435.3) | 325.39 (147.5) | **115.70 (414.9)** | **2.81×** |
| 48 MP (8000×6000) | 10 | 4:4:4 | no | 1 | 292.92 (163.9) | 986.26 (48.7) | **315.76 (152.0)** | **3.12×** |
| 48 MP (8000×6000) | 10 | 4:4:4 | no | 4 | 73.71 (651.2) | 379.31 (126.5) | **151.55 (316.7)** | **2.50×** |
| 48 MP (8000×6000) | 12 | 4:2:0 | no | 1 | 293.52 (163.5) | 745.39 (64.4) | **224.97 (213.4)** | **3.31×** |
| 48 MP (8000×6000) | 12 | 4:2:0 | no | 4 | 74.21 (646.8) | 301.68 (159.1) | **106.65 (450.1)** | **2.83×** |
| 48 MP (8000×6000) | 12 | 4:2:2 | no | 1 | 292.21 (164.3) | 828.08 (58.0) | **237.18 (202.4)** | **3.49×** |
| 48 MP (8000×6000) | 12 | 4:2:2 | no | 4 | 73.48 (653.3) | 327.55 (146.5) | **116.07 (413.6)** | **2.82×** |
| 48 MP (8000×6000) | 12 | 4:4:4 | no | 1 | 295.43 (162.5) | 993.64 (48.3) | **318.02 (150.9)** | **3.12×** |
| 48 MP (8000×6000) | 12 | 4:4:4 | no | 4 | 74.33 (645.8) | 385.08 (124.6) | **155.09 (309.5)** | **2.48×** |

### Local macOS ARM64 (`Apple M1 Ultra`, NEON, indicative, post-`MaybeUninit`)

Representative 12 MP and 48 MP cells (`a8a6dfbe`; full 44-row table reproducible
with the command below):

| Size | Depth | Chroma | Alpha | Threads | `YUV->RGB` ms (MP/s) | `RGB->YUV` before ms (MP/s) | `RGB->YUV` after ms (MP/s) | `RGB->YUV` speedup |
| --- | ---: | --- | --- | ---: | ---: | ---: | ---: | ---: |
| 12 MP (4000×3000) | 8 | 4:2:0 | no | 1 | 42.38 (283.2) | 79.94 (150.1) | **13.61 (881.9)** | **5.87×** |
| 12 MP (4000×3000) | 8 | 4:2:0 | no | 4 | 11.18 (1073.2) | 28.83 (416.2) | **6.47 (1854.2)** | **4.46×** |
| 12 MP (4000×3000) | 8 | 4:2:0 | yes | 4 | 12.28 (977.3) | 24.05 (499.0) | **5.85 (2049.8)** | **4.11×** |
| 12 MP (4000×3000) | 8 | 4:4:4 | no | 1 | 42.96 (279.3) | 116.5 (103.0) | **16.02 (748.9)** | **7.27×** |
| 12 MP (4000×3000) | 10 | 4:2:0 | no | 4 | 10.56 (1136.1) | 48.8 (245.9) | **10.98 (1092.5)** | **4.44×** |
| 12 MP (4000×3000) | 10 | 4:4:4 | no | 4 | 16.19 (741.4) | 54.6 (219.8) | **11.81 (1015.9)** | **4.62×** |
| 48 MP (8000×6000) | 8 | 4:2:0 | no | 4 | 45.17 (1062.6) | 113.89 (421.5) | **24.64 (1947.9)** | **4.62×** |
| 48 MP (8000×6000) | 8 | 4:2:0 | yes | 4 | 48.86 (982.3) | 99.89 (480.5) | **21.93 (2189.0)** | **4.55×** |
| 48 MP (8000×6000) | 10 | 4:4:4 | no | 1 | 161.63 (297.0) | 491.57 (97.6) | **81.22 (591.0)** | **6.05×** |
| 48 MP (8000×6000) | 10 | 4:4:4 | no | 4 | 41.92 (1145.0) | 215.51 (222.7) | **42.15 (1138.8)** | **5.11×** |

## Part 2: Modeled AVIF stage breakdown on 12 MP (`3024×4032`) & 48 MP (`6048×8064`) photograph

Measured on the committed 12.19 MP photograph
`codecs/libavif-rs/upstream/libavif/tests/data/dog_exif_extended_xmp_icc.jpg`
(upright `3024×4032`) and its 2×2 tiled 48.77 MP (`6048×8064`) counterpart,
encoding AVIF at `q=75` (`speed=6` default and `speed=9` fast) with linear-light
Lanczos3 resizing for the 4× downscale cases. `Stage sum ms` is the modeled sum
of the independently timed stage medians (see Part 3 for actual end-to-end
`transcode()` measurements):

### Hosted Linux x86-64 (`AMD EPYC 9V74`, AVX2, `50476721430` → `50479371554`)

| Workload | Depth/Chroma | Speed | Threads | `dav1d` ms | `YUV->RGB` ms (`%dec`) | Transform ms | `RGB->YUV` before → after ms | `libaom` ms | Stage sum before → after ms | Conv `%sum` before → after |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 12MP→12MP | 8b 4:2:0 | 6 | 1 | 222.6 | 54.4 (19.6%) | 0.0 | 142.1 → **15.8** | 4222.6 | 4593.5 → **4515.2** | 4.3% → **1.6%** |
| 12MP→12MP | 8b 4:2:0 | 6 | 4 | 81.1 | 27.4 (25.2%) | 0.0 | 72.0 → **12.3** | 1713.5 | 1859.0 → **1834.2** | 5.3% → **2.2%** |
| 12MP→12MP | 10b 4:2:0 | 6 | 1 | 270.2 | 57.1 (17.4%) | 0.0 | 157.8 → **26.4** | 4948.6 | 5394.6 → **5302.3** | 4.0% → **1.6%** |
| 12MP→12MP | 10b 4:2:0 | 6 | 4 | 92.2 | 29.2 (24.1%) | 0.0 | 89.1 → **19.8** | 2028.8 | 2228.4 → **2170.0** | 5.2% → **2.3%** |
| 12MP→12MP | 10b 4:4:4 | 6 | 1 | 300.6 | 59.3 (16.5%) | 0.0 | 233.9 → **39.2** | 5512.5 | 6121.2 → **5911.7** | 4.8% → **1.7%** |
| 12MP→12MP | 10b 4:4:4 | 6 | 4 | 112.9 | 28.6 (20.2%) | 0.0 | 123.9 → **23.0** | 2344.7 | 2597.9 → **2509.2** | 5.9% → **2.1%** |
| 12MP→12MP | 12b 4:4:4 | 6 | 4 | 116.5 | 28.8 (19.8%) | 0.0 | 124.1 → **22.8** | 2386.9 | 2657.1 → **2555.0** | 5.7% → **2.0%** |
| 12MP→12MP | 8b 4:2:0 | 9 | 4 | 79.1 | 27.5 (25.8%) | 0.0 | 71.8 → **12.1** | 286.9 | 457.8 → **405.6** (−11.4%) | 21.7% → **9.8%** |
| 12MP→3MP | 8b 4:2:0 | 6 | 4 | 81.1 | 27.4 (25.3%) | 34.8 | 19.9 → **3.7** | 473.7 | 639.6 → **620.7** | 7.4% → **5.0%** |
| 12MP→3MP | 10b 4:2:0 | 6 | 4 | 92.2 | 27.9 (23.2%) | 67.0 | 23.4 → **5.5** | 576.8 | 779.0 → **769.5** | 6.6% → **4.3%** |
| 48MP→12MP | 8b 4:2:0 | 6 | 4 | 335.5 | 109.8 (24.7%) | 124.7 | 72.1 → **12.2** | 1723.9 | 2351.1 → **2306.1** | 7.7% → **5.3%** |
| 48MP→12MP | 10b 4:2:0 | 6 | 4 | 394.5 | 111.1 (22.0%) | 232.7 | 88.6 → **19.8** | 2050.0 | 2874.0 → **2808.1** | 6.9% → **4.7%** |

### Hosted Linux ARM64 (`ARM Neoverse-N2`, NEON, `50476721430` → `50481477095` post-`MaybeUninit`)

| Workload | Depth/Chroma | Speed | Threads | `dav1d` ms | `YUV->RGB` ms (`%dec`) | Transform ms | `RGB->YUV` before → after ms | `libaom` ms | Stage sum before → after ms | Conv `%sum` before → after |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 12MP→12MP | 8b 4:2:0 | 6 | 1 | 225.5 | 65.2 (22.4%) | 0.0 | 156.2 → **37.0** | 4043.5 | 4467.9 → **4371.1** | 4.9% → **2.3%** |
| 12MP→12MP | 8b 4:2:0 | 6 | 4 | 59.8 | 16.5 (21.6%) | 0.0 | 52.0 → **16.4** | 1111.0 | 1212.0 → **1203.7** | 5.7% → **2.7%** |
| 12MP→12MP | 10b 4:2:0 | 6 | 1 | 271.3 | 72.7 (21.1%) | 0.0 | 180.3 → **46.5** | 4504.8 | 5001.6 → **4895.3** | 5.0% → **2.4%** |
| 12MP→12MP | 10b 4:2:0 | 6 | 4 | 77.8 | 18.4 (19.2%) | 0.0 | 71.3 → **22.9** | 1240.8 | 1384.7 → **1359.9** | 6.5% → **3.0%** |
| 12MP→12MP | 10b 4:4:4 | 6 | 1 | 323.2 | 73.5 (18.5%) | 0.0 | 221.6 → **65.0** | 5202.8 | 5791.5 → **5664.6** | 5.1% → **2.4%** |
| 12MP→12MP | 10b 4:4:4 | 6 | 4 | 91.7 | 18.8 (17.0%) | 0.0 | 82.1 → **29.7** | 1462.9 | 1630.5 → **1603.1** | 6.2% → **3.0%** |
| 12MP→12MP | 12b 4:4:4 | 6 | 4 | 110.4 | 19.0 (14.7%) | 0.0 | 82.2 → **28.8** | 1489.8 | 1663.7 → **1648.1** | 6.1% → **2.9%** |
| 12MP→12MP | 8b 4:2:0 | 9 | 4 | 58.1 | 16.5 (22.2%) | 0.0 | 52.1 → **15.9** | 194.0 | 298.6 → **284.6** | 23.0% → **11.4%** |
| 12MP→3MP | 8b 4:2:0 | 6 | 4 | 60.3 | 16.6 (21.6%) | 23.5 | 15.5 → **5.3** | 300.9 | 418.8 → **406.5** | 7.6% → **5.4%** |
| 12MP→3MP | 10b 4:2:0 | 6 | 4 | 70.2 | 20.4 (22.6%) | 62.2 | 19.8 → **7.1** | 337.2 | 504.9 → **497.3** | 7.6% → **5.5%** |
| 48MP→12MP | 8b 4:2:0 | 6 | 4 | 247.6 | 65.9 (21.0%) | 83.9 | 49.9 → **15.8** | 1108.8 | 1535.9 → **1522.0** | 7.5% → **5.4%** |
| 48MP→12MP | 10b 4:2:0 | 6 | 4 | 304.5 | 73.5 (19.4%) | 235.3 | 71.3 → **23.3** | 1240.3 | 1902.7 → **1877.0** | 7.6% → **5.2%** |

### Local macOS ARM64 (`Apple M1 Ultra`, NEON, indicative, post-`MaybeUninit`)

| Workload | Depth/Chroma | Speed | Threads | `dav1d` ms | `YUV->RGB` ms (`%dec`) | Transform ms | `RGB->YUV` before → after ms | `libaom` ms | Stage sum before → after ms | Conv `%sum` before → after |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 12MP→12MP | 8b 4:2:0 | 6 | 4 | 52.0 | 11.6 (18.2%) | 0.0 | 30.7 → **7.6** | 798.4 | 932.6 → **869.6** | 4.6% → **2.2%** |
| 12MP→12MP | 10b 4:2:0 | 6 | 4 | 60.1 | 10.2 (14.6%) | 0.0 | 48.8 → **10.9** | 865.4 | 988.5 → **946.6** | 6.0% → **2.2%** |
| 12MP→12MP | 10b 4:4:4 | 6 | 4 | 62.2 | 10.3 (14.2%) | 0.0 | 54.7 → **12.0** | 970.1 | 1100.7 → **1054.6** | 5.9% → **2.1%** |
| 12MP→12MP | 8b 4:2:0 | 9 | 4 | 51.5 | 11.5 (18.2%) | 0.0 | 30.8 → **7.5** | 114.3 | 207.1 → **184.7** (−10.8%) | 20.4% → **10.2%** |
| 12MP→3MP | 8b 4:2:0 | 6 | 4 | 52.5 | 11.5 (17.9%) | 11.1 | 7.6 → **2.2** | 232.7 | 309.7 → **310.0** | 6.1% → **4.4%** |
| 48MP→12MP | 10b 4:2:0 | 6 | 4 | 239.0 | 40.6 (14.5%) | 89.6 | 49.2 → **10.8** | 861.4 | 1300.2 → **1241.5** | 6.8% → **4.1%** |

## Part 3: Actual end-to-end AVIF→AVIF `transcode()` wall time and peak managed memory

Measured directly through `ferrisma::pipeline::transcode` (`a8a6dfbe`, post-`MaybeUninit`, `warmup=1, reps=3`, `4` transform and encoder threads):

| Host | Workload | Depth/Chroma | Speed | Decode ms | Transform ms | Encode ms | Total ms | Peak managed MiB | Enc frame MiB |
| --- | --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Hosted Linux x86-64 (`Xeon 6975P-C`, `50481477095`) | 12MP→12MP | 8b 4:2:0 | 6 | 115.1 | 11.9 | 1535.0 | **1664.5** | 54.55 | 19.66 |
| Hosted Linux x86-64 (`Xeon 6975P-C`, `50481477095`) | 12MP→12MP | 10b 4:2:0 | 6 | 158.8 | 97.9 | 1847.4 | **2104.2** | 109.14 | 39.31 |
| Hosted Linux x86-64 (`Xeon 6975P-C`, `50481477095`) | 12MP→12MP | 8b 4:2:0 | 9 | 114.3 | 11.8 | 258.9 | **386.2** | 54.55 | 19.66 |
| Hosted Linux x86-64 (`Xeon 6975P-C`, `50481477095`) | 12MP→3MP | 8b 4:2:0 | 6 | 103.7 | 34.1 | 441.4 | **580.1** | 59.36 | 4.37 |
| Hosted Linux x86-64 (`Xeon 6975P-C`, `50481477095`) | 48MP→12MP | 8b 4:2:0 | 6 | 469.7 | 131.9 | 1770.6 | **2371.5** | 198.12 | 17.46 |
| Hosted Linux ARM64 (`Neoverse-N2`, `50481477095`) | 12MP→12MP | 8b 4:2:0 | 6 | 89.1 | 3.3 | 1133.2 | **1225.7** | 54.55 | 19.66 |
| Hosted Linux ARM64 (`Neoverse-N2`, `50481477095`) | 12MP→12MP | 10b 4:2:0 | 6 | 131.6 | 44.3 | 1275.7 | **1451.6** | 109.14 | 39.31 |
| Hosted Linux ARM64 (`Neoverse-N2`, `50481477095`) | 12MP→12MP | 8b 4:2:0 | 9 | 89.1 | 3.4 | 219.6 | **312.5** | 54.55 | 19.66 |
| Hosted Linux ARM64 (`Neoverse-N2`, `50481477095`) | 12MP→3MP | 8b 4:2:0 | 6 | 76.5 | 22.6 | 313.2 | **413.0** | 59.36 | 4.37 |
| Hosted Linux ARM64 (`Neoverse-N2`, `50481477095`) | 48MP→12MP | 8b 4:2:0 | 6 | 364.8 | 83.5 | 1289.1 | **1739.1** | 198.25 | 17.46 |
| Local macOS ARM64 (`M1 Ultra`, indicative) | 12MP→12MP | 8b 4:2:0 | 6 | 62.7 | 1.0 | 777.7 | **841.4** | 54.55 | 19.66 |
| Local macOS ARM64 (`M1 Ultra`, indicative) | 12MP→12MP | 10b 4:2:0 | 6 | 74.8 | 30.9 | 880.4 | **986.1** | 109.14 | 39.31 |
| Local macOS ARM64 (`M1 Ultra`, indicative) | 12MP→12MP | 8b 4:2:0 | 9 | 63.3 | 1.0 | 118.6 | **182.9** | 54.55 | 19.66 |
| Local macOS ARM64 (`M1 Ultra`, indicative) | 12MP→3MP | 8b 4:2:0 | 6 | 63.0 | 13.1 | 234.1 | **312.0** | 59.54 | 4.37 |
| Local macOS ARM64 (`M1 Ultra`, indicative) | 48MP→12MP | 8b 4:2:0 | 6 | 257.7 | 51.5 | 918.2 | **1229.8** | 198.03 | 17.46 |

## Conclusion

- **`RGB->YUV`** is no longer a bottleneck: `ferrisma-kernels` NEON and AVX2
  kernels cut `RGB->YUV` cost by **2.48×–12.25×** while preserving **exact
  bit-identity** with `libavif`, zero assembly, sound `MaybeUninit` output
  handling, and unchanged peak frame memory.
- **`YUV->RGB`** (`avifImageYUVToRGB`) remains well-optimized in `libavif`'s
  existing LUT fast paths (420–1,160 MP/s on 4T; 1–5% of the Part 2 modeled
  stage sum at default `speed=6`), so duplicating its upsampling/matrix/alpha
  matrix in `ferrisma-kernels` is not justified.
- **`libaom` encoding** remains **68%–91%** of the Part 2 modeled stage sum at
  default `speed=6` (and the aggregate `Encode` stage accounts for **74%–93%**
  of actual Part 3 `transcode()` wall time at `speed=6`); further AVIF
  throughput gains belong to
  [#625](https://github.com/sebastian-software/ferrisma/issues/625).

## Reproduce

```sh
# Local run (native release build)
cargo run --locked --release --features cli --example avif_rgb_yuv_bench

# Hosted Linux x86-64 + ARM64 run
gh workflow run bench-v1-perf.yml -f only=avif-rgb-yuv
```
