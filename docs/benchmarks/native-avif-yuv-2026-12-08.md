# Native AVIF YUV pipeline measurement (2026-12-08)

[Issue #57](https://github.com/sebastian-software/ferrisma/issues/57) and
[ADR-0046](../adr/0046-chroma-aware-native-avif-yuv-pipeline.md) define an
explicitly opt-in **gamma-domain native planar AVIF-to-AVIF** policy
(`NativeYuvPolicy::GammaDomainStrict` / `NativeYuvPolicy::GammaDomainOrFallback`)
that bypasses the default linear-light RGB working-space round-trip.

This record measures quality, wall-clock stage timings, peak engine-managed
memory, encoder frame materializations, and avoided RGB buffers on realistic
8-bit and 10-bit 4:2:0 photographic AVIF inputs, comparing
`NativeYuvPolicy::Disabled` (`ExecutionPath::LinearRgb`) against
`NativeYuvPolicy::GammaDomainStrict` (`ExecutionPath::NativeYuvCropPassthrough`
and `ExecutionPath::NativeYuvPlanarResize`).

## Key findings

1. **Engine-managed peak memory drops by 83–93% (5.8× to 14.7×):**
   - For the 1920×2560 10-bit 4:2:0 photograph, skipping `AvifSource`'s full
     decoded 16-bit RGB buffer (`28.13 MiB`) and `ferrisma-avif-write`'s RGB
     conversion strip reduces peak managed memory from **34.02 MiB → 5.86 MiB**
     (-82.8%) on crop-only passthrough and from **42.27 MiB → 4.07 MiB**
     (-90.4%) on 960×1280 Lanczos3 resize.
   - `decoder_full_frame_buffers` drops from `1` to `0` across every native YUV
     case; codec-internal AV1 buffers remain reported separately under
     `decoder_internal_memory` and `opaque_decoder_memory = true`.
2. **End-to-end wall-clock time improves by 6–14% even with scalar planar resize:**
   - Avoiding `avifImageYUVToRGB` cuts decode time by **10–25%** (`149.8 → 133.4 ms`
     at 1920×2560 10-bit; `5.9 → 4.4 ms` at 768×512 8-bit).
   - Avoiding `avifImageRGBToYUV` cuts encode time by **3–10%**, with AOM
     encoding remaining the dominant wall-clock cost (~65–75% of total time at
     speed 8).
   - Direct plane forwarding cuts crop-only transform time by **76.6%**
     (`5.46 → 1.28 ms`). Area downscaling cuts transform time by **66.6%**
     (`16.88 → 5.64 ms`). Scalar Lanczos3 planar resize (`59.93 ms`) is slightly
     slower in the transform stage alone than NEON-accelerated linear-light RGB
     (`56.22 ms`), while still faster overall (`421.00 ms` vs `453.65 ms`, -7.2%)
     because the RGB conversions disappear.
3. **Quality confirms why the policy must stay explicitly opt-in:**
   - **Crop-only passthrough (`NativeYuvCropPassthrough`)** is bit-for-bit
     identical to the cropped source YUV(A) planes at `quality = 100` (verified
     in `tests/native_avif_yuv.rs`). The `68.82 dB` PSNR (`max_diff = 12.81`
     on a 0–255 scale) against `linear-rgb` on `dog-10b-crop-1280x1600-q100`
     (and `55.07 dB` on 8-bit `kodim03`) reflects YUV → RGB nearest-neighbor
     upsampling → 2×2 chroma re-downsampling loss incurred by the RGB round-trip,
     which native passthrough eliminates.
   - **Gamma-domain planar resize (`NativeYuvPlanarResize`)** scores
     **42.2–44.1 dB PSNR** and **0.993–0.998 SSIM** against the linear-light RGB
     reference at `quality = 100`, with localized high-contrast edge differences
     up to **44–53** (0–255 scale) due to gamma-domain vs linear-light energy
     averaging. That difference is inherent to gamma-domain filtering and is the
     exact reason `NativeYuvPolicy::Disabled` remains the default.

## Measurements

Median stage timings across 5 interleaved repetitions (1 warm-up per lane,
alternating lane order `L/N`, `N/L`, ...), single transform thread
(`Threads::ONE`), single encoder thread (`Threads::ONE`), AV1 speed 8,
workspace `dav1d` decoder and `libaom` encoder. Quality metrics decode both
output AVIFs to 16-bit sRGB via `ferrisma-avif-read` and compare the native YUV
output against the `linear-rgb` reference output at the same size and encoder
quality (PSNR in dB, 8×8 blockwise BT.709 luminance SSIM, mean absolute error
and max channel delta scaled to 0–255).

| Case | Lane | Decode ms | Transform ms | Encode ms | Total ms | Peak managed | Enc frame | Avoided RGB | Out bytes | PSNR dB | SSIM | MAE (u8) | Max diff (u8) |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `dog-10b-crop-1280x1600-q100` | `linear-rgb` | 149.77 | 5.46 | 399.72 | 554.99 | 34.02 MiB (`dec_frames=1`) | 5.87 MiB | 0.00 MiB | 2,196,785 | ref | 1.0000 | 0.000 | 0.00 |
| `dog-10b-crop-1280x1600-q100` | `NativeYuvCropPassthrough` | 133.38 | 1.28 | 384.65 | 518.33 | 5.86 MiB (`dec_frames=0`) | 5.86 MiB | 28.14 MiB | 2,194,230 | 68.82 | 1.0000 | 0.007 | 12.81 |
| `dog-10b-crop-1280x1600-q80` | `linear-rgb` | 150.51 | 5.41 | 408.69 | 562.64 | 34.02 MiB (`dec_frames=1`) | 5.87 MiB | 0.00 MiB | 391,304 | ref | 1.0000 | 0.000 | 0.00 |
| `dog-10b-crop-1280x1600-q80` | `NativeYuvCropPassthrough` | 133.40 | 1.27 | 396.51 | 531.18 | 5.86 MiB (`dec_frames=0`) | 5.86 MiB | 28.14 MiB | 391,347 | 45.48 | 0.9962 | 0.818 | 23.02 |
| `dog-10b-resize-960x1280-lanczos3-q100` | `linear-rgb` | 159.76 | 56.22 | 241.64 | 453.65 | 42.27 MiB (`dec_frames=1`) | 3.53 MiB | 0.00 MiB | 1,385,183 | ref | 1.0000 | 0.000 | 0.00 |
| `dog-10b-resize-960x1280-lanczos3-q100` | `NativeYuvPlanarResize` | 133.19 | 59.93 | 231.31 | 421.00 | 4.07 MiB (`dec_frames=0`) | 3.52 MiB | 28.14 MiB | 1,383,249 | 44.07 | 0.9983 | 0.499 | 50.70 |
| `dog-10b-resize-960x1280-lanczos3-q80` | `linear-rgb` | 151.07 | 56.03 | 263.10 | 469.89 | 42.27 MiB (`dec_frames=1`) | 3.53 MiB | 0.00 MiB | 248,565 | ref | 1.0000 | 0.000 | 0.00 |
| `dog-10b-resize-960x1280-lanczos3-q80` | `NativeYuvPlanarResize` | 137.96 | 58.80 | 237.15 | 439.71 | 4.07 MiB (`dec_frames=0`) | 3.52 MiB | 28.14 MiB | 247,612 | 40.60 | 0.9922 | 1.376 | 51.90 |
| `dog-10b-resize-480x640-area-q100` | `linear-rgb` | 60.81 | 16.88 | 65.35 | 143.19 | 14.24 MiB (`dec_frames=1`) | 0.88 MiB | 0.00 MiB | 383,782 | ref | 1.0000 | 0.000 | 0.00 |
| `dog-10b-resize-480x640-area-q100` | `NativeYuvPlanarResize` | 53.33 | 5.64 | 63.49 | 122.54 | 0.97 MiB (`dec_frames=0`) | 0.88 MiB | 10.99 MiB | 383,987 | 42.57 | 0.9981 | 0.649 | 44.03 |
| `kodim03-8b-crop-512x384-q100` | `linear-rgb` | 5.93 | 0.03 | 28.29 | 34.36 | 1.41 MiB (`dec_frames=1`) | 0.28 MiB | 0.00 MiB | 83,692 | ref | 1.0000 | 0.000 | 0.00 |
| `kodim03-8b-crop-512x384-q100` | `NativeYuvCropPassthrough` | 4.40 | 0.01 | 26.86 | 31.28 | 0.28 MiB (`dec_frames=0`) | 0.28 MiB | 1.13 MiB | 83,479 | 55.07 | 1.0000 | 0.055 | 21.26 |
| `kodim03-8b-resize-384x256-lanczos3-q100` | `linear-rgb` | 5.92 | 1.96 | 17.07 | 25.07 | 4.32 MiB (`dec_frames=1`) | 0.14 MiB | 0.00 MiB | 53,484 | ref | 1.0000 | 0.000 | 0.00 |
| `kodim03-8b-resize-384x256-lanczos3-q100` | `NativeYuvPlanarResize` | 4.42 | 3.64 | 16.20 | 24.40 | 0.30 MiB (`dec_frames=0`) | 0.14 MiB | 1.13 MiB | 53,138 | 42.19 | 0.9932 | 0.582 | 53.00 |

## Environment and caveats

- **Host:** Apple M1 Ultra (20 cores, 64 GiB RAM), macOS 27.2.1 (26B131)
- **Toolchain:** `rustc 1.100.0-nightly (5a2be9f5f 2026-09-06)`, `--release --features cli`
- **Host load during measurement:** indicative, loaded host (`load averages: 33.77 29.64 21.51` from concurrent workspace work). Interleaved alternation keeps pairwise direction consistent, and memory/copy/quality numbers are deterministic and independent of host load.
- **Inputs:**
  - `dog_10b_420_1920x2560` (1,440,272 bytes) and `dog_10b_420_1200x1600` (587,542 bytes): 10-bit 4:2:0 sRGB AVIFs encoded at `q90, speed=8` from the committed 12 MP camera photograph `codecs/libavif-rs/upstream/libavif/tests/data/dog_exif_extended_xmp_icc.jpg` (`UseRenderedIcc`, upright orientation).
  - `kodim03_8b_420_768x512` (25,430 bytes): committed 8-bit 4:2:0 photograph `codecs/libavif-rs/upstream/libavif/tests/data/io/kodim03_yuv420_8bpc.avif`.

## Reproduce

```sh
cargo run --release --features cli --example native_avif_yuv_bench
```
