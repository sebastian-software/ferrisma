# `libavif` RGB<->YUV conversion measurement and `ferrisma-kernels` SIMD acceleration (2026-12-19)

Measurement and optimization record for GitHub issue
[#626](https://github.com/sebastian-software/ferrisma/issues/626) ("Measure
`libavif` RGB<->YUV conversion cost and add targeted SIMD kernels in
`ferrisma-kernels` if hot"), replacing `#167` (optional `libyuv` backend,
closed as `wontfix` per [ADR-0025](../adr/0025-codec-selection-reference-conformance-and-image-scope.md)).

## Summary of findings and action taken

1. **Baseline profile across ARM64 and x86-64 showed a sharp `RGB->YUV` vs `YUV->RGB` asymmetry:**
   - **`YUV->RGB` (`avifImageYUVToRGB`)** already runs through `libavif`'s
     specialized LUT fast paths (`avifImageYUV8ToRGB8Color`,
     `avifImageYUV16ToRGB16Color`) with internal row threading: **415–442 MP/s**
     on hosted x86-64 (4 vCPUs), **588–731 MP/s** on hosted ARM64 Linux (4
     cores), and **966–1,163 MP/s** on Apple M1 Ultra (4 threads). At default
     AVIF `speed=6`, `YUV->RGB` is only **1.1–4.6%** of end-to-end wall time
     (`10–28 ms` on 12 MP). Adding SIMD for `YUV->RGB` is therefore **not**
     warranted (and AVIF-to-AVIF workflows can already skip RGB conversion
     entirely via [ADR-0046](../adr/0046-chroma-aware-native-avif-yuv-pipeline.md)).
   - **`RGB->YUV` (`avifImageRGBToYUV` + `ferrisma-avif-write` strip intake)**
     was **2.5× to 5.0× slower** than `YUV->RGB` on every host: **46–86 MP/s**
     single-threaded on x86-64 (`552 ms` on 48 MP 10/12-bit 4:4:4 at 4T; `1,042 ms`
     at 1T) and **48–78 MP/s** single-threaded on ARM64 Linux. At fast AVIF
     `speed=9` (12 MP 8-bit 4:2:0, 4T), `RGB->YUV` alone consumed **15.7%–17.4%**
     of total AVIF→AVIF transcode wall time (with combined RGB↔YUV at
     **20.4%–23.0%**).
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
     delegates to `Avx2`) and three safe entry points
     (`Kernels::rgb_u8_to_yuv_u8`, `rgb_u8_to_yuv_u16`, `rgb_u16_to_yuv_u16`)
     using `ferrisma-simd` checked loads/stores and zero assembly
     ([ADR-0044](../adr/0044-no-assembly-acceleration-through-rust-intrinsics.md)).
   - Preserves `libavif`'s exact IEEE-754 `f32` evaluation order (separate
     multiply/add without FMA, exact IEEE-754 `div`, row-major 2×2 chroma
     summation, and `floor(x + 0.5)` clamping). Verified **100% bit-identical**
     to `reformat::avifImageRGBToYUV` across all 180 tested combinations of
     depths (`8→8`, `8→10`, `8→12`, `10→10`, `12→12`), chroma layouts
     (`4:4:4`, `4:2:2`, `4:2:0`), opaque/alpha, BT.601/BT.709/BT.2020, and
     odd/even dimensions, with automatic fallback to `avifImageRGBToYUV` for
     `Identity` / `YCgCo` matrices.
   - Replaced per-pixel `extend_from_slice` in `ferrisma-avif-write`'s
     `write_row` / `write_row_u16` with pre-sized slice writes and a branchless
     bitwise-OR depth range check, keeping `required_frame_bytes` unchanged.
3. **Measured speedup (exact same hosted runners before vs after):**
   - **Hosted Linux x86-64 (`AMD EPYC 9V74`, AVX2):** isolated `RGB->YUV` is
     **4.4× to 12.3× faster** (12 MP 8-bit 4:2:0 1T: `139.7 → 15.1 ms`, **9.28×**;
     4T: `69.4 → 11.3 ms`, **6.16×**; 12 MP 8-bit 4:4:4 1T: `216.5 → 17.7 ms`,
     **12.25×**; 48 MP 10-bit 4:4:4 4T: `552.2 → 125.0 ms`, **4.42×**).
     End-to-end 12 MP `speed=9` 4T transcode drops **−11.4%** (`457.8 → 405.6 ms`);
     combined RGB↔YUV share at default `speed=6` drops to **1.6%–2.3%**
     (same-size) and **4.3%–5.3%** (4× downscale).
   - **Hosted Linux ARM64 (`ARM Neoverse-N2`, NEON):** isolated `RGB->YUV` is
     **2.4× to 4.5× faster** (12 MP 8-bit 4:2:0 1T: `154.4 → 37.3 ms`, **4.14×**;
     4T: `50.4 → 15.4 ms`, **3.27×**; 12 MP 8-bit 4:4:4 1T: `196.0 → 43.2 ms`,
     **4.54×**). End-to-end 12 MP `speed=9` 4T transcode drops **−12.3%**
     (`298.6 → 262.0 ms`); combined share at `speed=6` drops to **2.2%–3.1%**
     (same-size) and **5.0%–5.6%** (4× downscale).
   - **Apple M1 Ultra (macOS ARM64, NEON, loaded workstation):** isolated
     `RGB->YUV` is **4.1× to 7.5× faster**, reaching **1,857–2,245 MP/s** on
     8-bit 4T (`79.9 → 13.8 ms` 1T, `28.8 → 6.5 ms` 4T on 12 MP 8-bit 4:2:0;
     `491.6 → 80.4 ms` 1T on 48 MP 10-bit 4:4:4). End-to-end 12 MP `speed=9` 4T
     drops **−12.7%** (`207.1 → 180.8 ms`).

## Environments and provenance

All timings report medians of 5 timed repetitions after 1 warm-up repetition
from `cargo run --locked --release --features cli --example avif_rgb_yuv_bench`:

| Host | Architecture & CPU | OS / Toolchain | Load & Provenance |
| --- | --- | --- | --- |
| Hosted Linux x86-64 (`ubuntu-24.04`, `runnervmdxvd2`) | `x86_64`, AMD EPYC 9V74 (2 cores / 4 SMT threads, AVX2 + FMA; default ceiling `Avx2`) | Ubuntu 24.04 (`7.0.0-1020-azure`), `rustc 1.100.0-nightly (5a2be9f5f 2026-09-06)` | Unloaded CI runner; Before: [run 50476721430](https://github.com/sebastian-software/ferrisma/actions/runs/50476721430) (`9b5039bb`); After: [run 50479371554](https://github.com/sebastian-software/ferrisma/actions/runs/50479371554) (`f440e31d`) |
| Hosted Linux ARM64 (`ubuntu-24.04-arm`, `runnervm0bzw9`) | `aarch64`, ARM Neoverse-N2 (4 physical cores, NEON) | Ubuntu 24.04 (`7.0.0-1020-azure`), `rustc 1.100.0-nightly (5a2be9f5f 2026-09-06)` | Unloaded CI runner; Before: [run 50476721430](https://github.com/sebastian-software/ferrisma/actions/runs/50476721430) (`9b5039bb`); After: [run 50479371554](https://github.com/sebastian-software/ferrisma/actions/runs/50479371554) (`f440e31d`) |
| Local macOS ARM64 | `aarch64`, Apple M1 Ultra (20 cores, 64 GiB RAM, NEON) | macOS Darwin 27.2.0, `rustc 1.100.0-nightly (5a2be9f5f 2026-09-06)` | Indicative local workstation (load avg `7.7–10.2`); Before (`9b5039bb` pre-commit) vs After (`f440e31d`) |

## Part 1: Isolated `YUV->RGB` and `RGB->YUV` before vs after

### Hosted Linux x86-64 (`AMD EPYC 9V74`, 4 vCPUs, AVX2)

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

### Hosted Linux ARM64 (`ARM Neoverse-N2`, 4 cores, NEON)

| Size | Depth | Chroma | Alpha | Threads | `YUV->RGB` ms (MP/s) | `RGB->YUV` before ms (MP/s) | `RGB->YUV` after ms (MP/s) | `RGB->YUV` speedup |
| --- | ---: | --- | --- | ---: | ---: | ---: | ---: | ---: |
| 12 MP (4000×3000) | 8 | 4:2:0 | no | 1 | 65.32 (183.7) | 154.39 (77.7) | **37.33 (321.4)** | **4.14×** |
| 12 MP (4000×3000) | 8 | 4:2:0 | no | 4 | 16.50 (727.4) | 50.36 (238.3) | **15.38 (780.2)** | **3.27×** |
| 12 MP (4000×3000) | 8 | 4:2:0 | yes | 1 | 71.43 (168.0) | 151.92 (79.0) | **36.19 (331.6)** | **4.20×** |
| 12 MP (4000×3000) | 8 | 4:2:0 | yes | 4 | 18.15 (661.0) | 44.49 (269.7) | **13.71 (875.5)** | **3.25×** |
| 12 MP (4000×3000) | 8 | 4:2:2 | no | 1 | 65.22 (184.0) | 170.20 (70.5) | **37.91 (316.5)** | **4.49×** |
| 12 MP (4000×3000) | 8 | 4:2:2 | no | 4 | 16.52 (726.2) | 56.86 (211.0) | **15.47 (775.9)** | **3.68×** |
| 12 MP (4000×3000) | 8 | 4:4:4 | no | 1 | 65.49 (183.2) | 196.01 (61.2) | **43.17 (278.0)** | **4.54×** |
| 12 MP (4000×3000) | 8 | 4:4:4 | no | 4 | 16.69 (719.0) | 61.50 (195.1) | **16.99 (706.2)** | **3.62×** |
| 12 MP (4000×3000) | 10 | 4:2:0 | no | 1 | 72.83 (164.8) | 176.26 (68.1) | **46.89 (255.9)** | **3.76×** |
| 12 MP (4000×3000) | 10 | 4:2:0 | no | 4 | 18.46 (649.9) | 71.03 (169.0) | **22.67 (529.4)** | **3.13×** |
| 12 MP (4000×3000) | 10 | 4:2:0 | yes | 1 | 83.67 (143.4) | 173.23 (69.3) | **42.43 (282.8)** | **4.08×** |
| 12 MP (4000×3000) | 10 | 4:2:0 | yes | 4 | 21.42 (560.1) | 64.34 (186.5) | **17.91 (670.0)** | **3.59×** |
| 12 MP (4000×3000) | 10 | 4:2:2 | no | 1 | 72.63 (165.2) | 192.77 (62.3) | **44.32 (270.8)** | **4.35×** |
| 12 MP (4000×3000) | 10 | 4:2:2 | no | 4 | 18.54 (647.2) | 76.66 (156.5) | **22.47 (534.1)** | **3.41×** |
| 12 MP (4000×3000) | 10 | 4:4:4 | no | 1 | 72.99 (164.4) | 217.53 (55.2) | **50.36 (238.3)** | **4.32×** |
| 12 MP (4000×3000) | 10 | 4:4:4 | no | 4 | 18.64 (643.9) | 82.52 (145.4) | **23.79 (504.5)** | **3.47×** |
| 12 MP (4000×3000) | 12 | 4:2:0 | no | 1 | 73.64 (163.0) | 175.66 (68.3) | **46.59 (257.6)** | **3.77×** |
| 12 MP (4000×3000) | 12 | 4:2:0 | no | 4 | 19.22 (624.3) | 71.68 (167.4) | **22.79 (526.4)** | **3.15×** |
| 12 MP (4000×3000) | 12 | 4:2:2 | no | 1 | 74.21 (161.7) | 192.61 (62.3) | **45.38 (264.4)** | **4.24×** |
| 12 MP (4000×3000) | 12 | 4:2:2 | no | 4 | 18.94 (633.5) | 77.42 (155.0) | **23.06 (520.4)** | **3.36×** |
| 12 MP (4000×3000) | 12 | 4:4:4 | no | 1 | 75.02 (160.0) | 217.24 (55.2) | **50.91 (235.7)** | **4.27×** |
| 12 MP (4000×3000) | 12 | 4:4:4 | no | 4 | 19.17 (625.8) | 82.44 (145.6) | **24.11 (497.8)** | **3.42×** |
| 48 MP (8000×6000) | 8 | 4:2:0 | no | 1 | 259.66 (184.9) | 614.45 (78.1) | **149.58 (320.9)** | **4.11×** |
| 48 MP (8000×6000) | 8 | 4:2:0 | no | 4 | 65.42 (733.7) | 197.49 (243.0) | **60.05 (799.3)** | **3.29×** |
| 48 MP (8000×6000) | 8 | 4:2:0 | yes | 1 | 283.62 (169.2) | 629.28 (76.3) | **148.14 (324.0)** | **4.25×** |
| 48 MP (8000×6000) | 8 | 4:2:0 | yes | 4 | 71.67 (669.8) | 181.53 (264.4) | **54.80 (875.9)** | **3.31×** |
| 48 MP (8000×6000) | 8 | 4:2:2 | no | 1 | 259.91 (184.7) | 675.22 (71.1) | **151.74 (316.3)** | **4.45×** |
| 48 MP (8000×6000) | 8 | 4:2:2 | no | 4 | 65.99 (727.4) | 213.34 (225.0) | **58.98 (813.8)** | **3.62×** |
| 48 MP (8000×6000) | 8 | 4:4:4 | no | 1 | 261.37 (183.6) | 816.25 (58.8) | **193.35 (248.3)** | **4.22×** |
| 48 MP (8000×6000) | 8 | 4:4:4 | no | 4 | 66.03 (726.9) | 258.34 (185.8) | **74.53 (644.1)** | **3.47×** |
| 48 MP (8000×6000) | 10 | 4:2:0 | no | 1 | 291.51 (164.7) | 738.46 (65.0) | **229.32 (209.3)** | **3.22×** |
| 48 MP (8000×6000) | 10 | 4:2:0 | no | 4 | 73.83 (650.1) | 299.34 (160.4) | **108.17 (443.8)** | **2.77×** |
| 48 MP (8000×6000) | 10 | 4:2:0 | yes | 1 | 334.01 (143.7) | 763.47 (62.9) | **240.12 (199.9)** | **3.18×** |
| 48 MP (8000×6000) | 10 | 4:2:0 | yes | 4 | 85.26 (563.0) | 292.84 (163.9) | **101.39 (473.4)** | **2.89×** |
| 48 MP (8000×6000) | 10 | 4:2:2 | no | 1 | 288.78 (166.2) | 826.32 (58.1) | **219.48 (218.7)** | **3.76×** |
| 48 MP (8000×6000) | 10 | 4:2:2 | no | 4 | 72.92 (658.2) | 325.39 (147.5) | **107.46 (446.7)** | **3.03×** |
| 48 MP (8000×6000) | 10 | 4:4:4 | no | 1 | 290.71 (165.1) | 986.26 (48.7) | **321.37 (149.4)** | **3.07×** |
| 48 MP (8000×6000) | 10 | 4:4:4 | no | 4 | 73.57 (652.4) | 379.31 (126.5) | **157.87 (304.0)** | **2.40×** |
| 48 MP (8000×6000) | 12 | 4:2:0 | no | 1 | 292.72 (164.0) | 745.39 (64.4) | **231.15 (207.7)** | **3.22×** |
| 48 MP (8000×6000) | 12 | 4:2:0 | no | 4 | 73.72 (651.2) | 301.68 (159.1) | **107.87 (445.0)** | **2.80×** |
| 48 MP (8000×6000) | 12 | 4:2:2 | no | 1 | 292.53 (164.1) | 828.08 (58.0) | **219.82 (218.4)** | **3.77×** |
| 48 MP (8000×6000) | 12 | 4:2:2 | no | 4 | 73.89 (649.7) | 327.55 (146.5) | **105.94 (453.1)** | **3.09×** |
| 48 MP (8000×6000) | 12 | 4:4:4 | no | 1 | 295.21 (162.6) | 993.64 (48.3) | **329.53 (145.7)** | **3.02×** |
| 48 MP (8000×6000) | 12 | 4:4:4 | no | 4 | 74.73 (642.3) | 385.08 (124.6) | **156.91 (305.9)** | **2.45×** |

### Local macOS ARM64 (`Apple M1 Ultra`, NEON, indicative)

Representative 12 MP and 48 MP cells (full 44-row table reproducible with the
command below):

| Size | Depth | Chroma | Alpha | Threads | `YUV->RGB` ms (MP/s) | `RGB->YUV` before ms (MP/s) | `RGB->YUV` after ms (MP/s) | `RGB->YUV` speedup |
| --- | ---: | --- | --- | ---: | ---: | ---: | ---: | ---: |
| 12 MP (4000×3000) | 8 | 4:2:0 | no | 1 | 43.69 (274.6) | 79.94 (150.1) | **13.81 (869.0)** | **5.79×** |
| 12 MP (4000×3000) | 8 | 4:2:0 | no | 4 | 11.19 (1072.0) | 28.83 (416.2) | **6.46 (1857.4)** | **4.46×** |
| 12 MP (4000×3000) | 8 | 4:2:0 | yes | 4 | 12.17 (986.1) | 24.05 (499.0) | **5.94 (2021.0)** | **4.05×** |
| 12 MP (4000×3000) | 8 | 4:4:4 | no | 1 | 42.19 (284.5) | 116.5 (103.0) | **15.56 (771.0)** | **7.49×** |
| 12 MP (4000×3000) | 10 | 4:2:0 | no | 4 | 10.51 (1141.9) | 48.8 (245.9) | **10.37 (1157.5)** | **4.71×** |
| 12 MP (4000×3000) | 10 | 4:4:4 | no | 4 | 10.62 (1130.1) | 54.6 (219.8) | **11.10 (1081.2)** | **4.92×** |
| 48 MP (8000×6000) | 8 | 4:2:0 | no | 4 | 45.09 (1064.5) | 113.89 (421.5) | **24.85 (1931.8)** | **4.58×** |
| 48 MP (8000×6000) | 8 | 4:2:0 | yes | 4 | 48.84 (982.7) | 99.89 (480.5) | **21.38 (2245.0)** | **4.67×** |
| 48 MP (8000×6000) | 10 | 4:4:4 | no | 1 | 159.35 (301.2) | 491.57 (97.6) | **80.43 (596.8)** | **6.11×** |
| 48 MP (8000×6000) | 10 | 4:4:4 | no | 4 | 42.70 (1124.2) | 215.51 (222.7) | **41.81 (1148.0)** | **5.15×** |

## Part 2: End-to-end AVIF stage share on 12 MP (`3024×4032`) & 48 MP (`6048×8064`) photograph

Measured on the committed 12.19 MP photograph
`codecs/libavif-rs/upstream/libavif/tests/data/dog_exif_extended_xmp_icc.jpg`
(upright `3024×4032`) and its 2×2 tiled 48.77 MP (`6048×8064`) counterpart,
encoding AVIF at `q=75` (`speed=6` default and `speed=9` fast) with linear-light
Lanczos3 resizing for the 4× downscale cases:

### Hosted Linux x86-64 (`AMD EPYC 9V74`, AVX2)

| Workload | Depth/Chroma | Speed | Threads | `dav1d` ms | `YUV->RGB` ms (`%dec`) | Transform ms | `RGB->YUV` before → after ms | `libaom` ms | Total before → after ms | Conv `%total` before → after |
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

### Hosted Linux ARM64 (`ARM Neoverse-N2`, NEON)

| Workload | Depth/Chroma | Speed | Threads | `dav1d` ms | `YUV->RGB` ms (`%dec`) | Transform ms | `RGB->YUV` before → after ms | `libaom` ms | Total before → after ms | Conv `%total` before → after |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 12MP→12MP | 8b 4:2:0 | 6 | 1 | 226.6 | 64.5 (22.2%) | 0.0 | 156.2 → **37.8** | 3973.8 | 4467.9 → **4302.7** | 4.9% → **2.4%** |
| 12MP→12MP | 8b 4:2:0 | 6 | 4 | 60.5 | 16.5 (21.4%) | 0.0 | 52.0 → **16.2** | 1083.6 | 1212.0 → **1176.8** | 5.7% → **2.8%** |
| 12MP→12MP | 10b 4:2:0 | 6 | 1 | 273.2 | 72.2 (20.9%) | 0.0 | 180.3 → **47.8** | 4476.8 | 5001.6 → **4870.0** | 5.0% → **2.5%** |
| 12MP→12MP | 10b 4:2:0 | 6 | 4 | 69.8 | 18.4 (20.9%) | 0.0 | 71.3 → **22.9** | 1221.9 | 1384.7 → **1333.1** | 6.5% → **3.1%** |
| 12MP→12MP | 10b 4:4:4 | 6 | 1 | 296.2 | 73.0 (19.8%) | 0.0 | 221.6 → **51.2** | 5182.1 | 5791.5 → **5602.5** | 5.1% → **2.2%** |
| 12MP→12MP | 10b 4:4:4 | 6 | 4 | 77.5 | 18.4 (19.2%) | 0.0 | 82.1 → **24.5** | 1448.7 | 1630.5 → **1569.1** | 6.2% → **2.7%** |
| 12MP→12MP | 12b 4:4:4 | 6 | 4 | 95.8 | 18.6 (16.3%) | 0.0 | 82.2 → **24.3** | 1464.8 | 1663.7 → **1603.6** | 6.1% → **2.7%** |
| 12MP→12MP | 8b 4:2:0 | 9 | 4 | 60.1 | 16.4 (21.4%) | 0.0 | 52.1 → **17.2** | 168.3 | 298.6 → **262.0** (−12.3%) | 23.0% → **12.8%** |
| 12MP→3MP | 8b 4:2:0 | 6 | 4 | 59.3 | 16.5 (21.8%) | 23.2 | 15.5 → **5.5** | 299.5 | 418.8 → **404.0** | 7.6% → **5.4%** |
| 12MP→3MP | 10b 4:2:0 | 6 | 4 | 69.8 | 18.5 (20.9%) | 62.9 | 19.8 → **6.3** | 342.2 | 504.9 → **499.6** | 7.6% → **5.0%** |
| 48MP→12MP | 8b 4:2:0 | 6 | 4 | 237.4 | 65.3 (21.6%) | 83.5 | 49.9 → **16.8** | 1072.5 | 1535.9 → **1475.6** | 7.5% → **5.6%** |
| 48MP→12MP | 10b 4:2:0 | 6 | 4 | 304.7 | 73.3 (19.4%) | 251.6 | 71.3 → **22.6** | 1226.1 | 1902.7 → **1878.3** | 7.6% → **5.1%** |

### Local macOS ARM64 (`Apple M1 Ultra`, NEON, indicative)

| Workload | Depth/Chroma | Speed | Threads | `dav1d` ms | `YUV->RGB` ms (`%dec`) | Transform ms | `RGB->YUV` before → after ms | `libaom` ms | Total before → after ms | Conv `%total` before → after |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 12MP→12MP | 8b 4:2:0 | 6 | 4 | 50.8 | 11.4 (18.4%) | 0.0 | 30.7 → **6.7** | 784.2 | 932.6 → **853.1** | 4.6% → **2.1%** |
| 12MP→12MP | 10b 4:2:0 | 6 | 4 | 59.1 | 10.2 (14.7%) | 0.0 | 48.8 → **10.6** | 860.7 | 988.5 → **940.6** | 6.0% → **2.2%** |
| 12MP→12MP | 10b 4:4:4 | 6 | 4 | 61.8 | 10.2 (14.2%) | 0.0 | 54.7 → **11.3** | 962.0 | 1100.7 → **1045.2** | 5.9% → **2.1%** |
| 12MP→12MP | 8b 4:2:0 | 9 | 4 | 51.0 | 11.4 (18.3%) | 0.0 | 30.8 → **6.7** | 111.7 | 207.1 → **180.8** (−12.7%) | 20.4% → **10.0%** |
| 12MP→3MP | 8b 4:2:0 | 6 | 4 | 51.0 | 11.4 (18.3%) | 10.5 | 7.6 → **2.1** | 226.4 | 309.7 → **301.4** | 6.1% → **4.5%** |
| 48MP→12MP | 10b 4:2:0 | 6 | 4 | 235.7 | 39.8 (14.5%) | 88.9 | 49.2 → **10.5** | 862.5 | 1300.2 → **1237.4** | 6.8% → **4.1%** |

## Conclusion

- **`RGB->YUV`** is no longer a bottleneck: `ferrisma-kernels` NEON and AVX2
  kernels cut `RGB->YUV` cost by **2.4×–12.3×** while preserving **exact
  bit-identity** with `libavif` and adding zero assembly or extra frame memory.
- **`YUV->RGB`** (`avifImageYUVToRGB`) remains well-optimized in `libavif`'s
  existing LUT fast paths (420–1,160 MP/s on 4T; 1–5% of default AVIF transcode
  wall time), so duplicating its upsampling/matrix/alpha matrix in
  `ferrisma-kernels` is not justified.
- **`libaom` encoding** remains **68%–91%** of AVIF transcode wall time at
  default `speed=6`; further AVIF throughput gains belong to
  [#625](https://github.com/sebastian-software/ferrisma/issues/625).

## Reproduce

```sh
# Local run (native release build)
cargo run --locked --release --features cli --example avif_rgb_yuv_bench

# Hosted Linux x86-64 + ARM64 run
gh workflow run bench-v1-perf.yml -f only=avif-rgb-yuv
```
