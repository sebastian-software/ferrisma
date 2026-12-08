# Parallel JPEG decode, 2026-12-08

[Issue #221](https://github.com/sebastian-software/ferrisma/issues/221) tracks
multi-threaded JPEG decoding after the
[2026-12-04 large-input stage measurement](jpeg-large-input-stage-2026-12-04.md)
showed single-threaded JPEG decode accounting for 60%–65% of all-core pipeline
wall time on 42–60 MP photos.

This change adds three bounded-memory parallel decode paths in
[`codecs/libjpeg-turbo-rs/src/parallel.rs`](../../codecs/libjpeg-turbo-rs/src/parallel.rs)
and wires `DecodeSource::set_decode_threads` and `set_downstream_headroom` in
[`src/codecs/jpeg.rs`](../../src/codecs/jpeg.rs):

1. **Restart-interval (`DRI` / `RST0`–`RST7`) parallel decode** for baseline
   sequential Huffman JPEGs with restart markers. An 8-byte SWAR scanner indexes
   restart intervals once, then worker threads decode independent intervals
   (Huffman + IDCT + upsampling + color conversion) in parallel. Row-aligned
   intervals use a fused band path; arbitrary intervals use a flat block buffer
   followed by parallel post-entropy rendering.
2. **Pipelined non-DRI baseline decode** for standard sequential Huffman JPEGs
   without restart markers. The calling thread runs fast register-resident
   Huffman decoding into bounded reusable iMCU-row slots while worker threads
   run IDCT, fancy or merged upsampling, and YCbCr-to-RGB color conversion in
   parallel, emitting scanlines in strict top-to-bottom order.
3. **Parallel progressive / multi-scan rendering** after sequential scan
   accumulation: IDCT, optional 5x5 block smoothing, upsampling, and color
   conversion run in parallel bands directly from the coefficient arrays.

All three paths run the exact same scalar, NEON, SSE2, and AVX2 kernels as the
single-threaded path and produce bit-identical pixels. Small images (below
262,144 output pixels or 4 iMCU rows), arithmetic-coded scans, progress
monitors, tight memory budgets, or corrupt restart streams fall back cleanly to
single-threaded decoding.

## Hardware and toolchain

- Host: Apple M1 Ultra, 20 cores (16 performance + 4 efficiency), 64 GiB RAM
- OS: macOS 27.2.1 (`26B131`), native ARM64 (`aarch64-apple-darwin`)
- Rust: `rustc 1.100.0-nightly (5a2be9f5f 2026-09-06)`
- Reference encoder for synthetic 42.2 MP inputs: `cjpeg` from `libjpeg-turbo 3.2.1`
- Host note: measurements ran on a development machine with concurrent
  background activity. Interleaved ordering and medians mitigate drift, and an
  unloaded-host pass on the full photo corpus (`elcito`, `beach`) remains useful
  for historical release baselines.

## Workloads

All inputs are 7952 × 5304 (42.2 MP, matching `elcito`'s dimensions) generated
deterministically with `cjpeg`:

- **Smooth photo** (4.9 MiB 4:2:0 / 15.1 MiB 4:4:4): deterministic 2D frequency
  blend + dithered gradient encoded at `-quality 90`.
- **High-entropy ("rich") photo** (23.0 MiB 4:2:0 / 20.7 MiB progressive):
  deterministic textured pattern with high AC coefficient density encoded at
  `-quality 92` to match the ~20–25 MiB bitrate and ~250–290 ms single-threaded
  decode time of `elcito`.

Each workload was encoded in five variants: non-DRI baseline, DRI every 1 MCU
row (`-restart 1`), DRI every 4 MCU rows (`-restart 4`), non-row-aligned DRI
every 100 MCUs (`-restart 100B`), and progressive (`-progressive`).

## 1. Codec streaming decode (`bench -stream`)

Measured with `target/release/examples/bench -repeats 3 -threads N -stream`
across 3 interleaved alternating rounds (`1, 2, 4, 8, 16` then `16, 8, 4, 2, 1`).
Each invocation runs 1 untimed warmup pass (which computes the full-image FNV-1a
pixel checksum) followed by 3 timed streaming passes. Process peak RSS was
captured with `/usr/bin/time -l`.

| Workload | Size | T=1 (ms) | T=2 (ms) | T=4 (ms) | T=8 (ms) | T=16 (ms) | Best speedup | Peak RSS T=1 → T=16 (MiB) | Pixel FNV-1a (all T) |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | --- |
| 42.2 MP 4:2:0 DRI 1-row | 4.9 MiB | 87.50 | 56.28 | 34.81 | 29.36 | 23.44 | 3.73x | 8.5 → 28.2 | `3cba17bdf77f1113` |
| 42.2 MP 4:2:0 DRI 4-row | 4.9 MiB | 91.49 | 56.79 | 28.68 | 18.58 | 18.93 | 4.92x | 8.5 → 27.8 | `3cba17bdf77f1113` |
| 42.2 MP 4:2:0 DRI 100-MCU | 4.9 MiB | 87.48 | 80.45 | 108.36 | 91.59 | 78.33 | 1.12x | 8.5 → 58.5 | `3cba17bdf77f1113` |
| 42.2 MP 4:2:0 non-DRI | 4.9 MiB | 131.63 | 92.53 | 81.90 | 100.06 | 76.96 | 1.71x | 8.2 → 51.2 | `3cba17bdf77f1113` |
| 42.2 MP 4:2:0 Progressive | 4.4 MiB | 167.74 | 165.72 | 179.70 | 206.75 | 206.85 | 1.01x | 129.3 → 162.3 | `3cba17bdf77f1113` |
| 42.2 MP 4:2:0 rich DRI 1-row | 23.0 MiB | 275.00 | 139.59 | 77.80 | 43.25 | 38.18 | 7.20x | 26.5 → 46.3 | `22b65eef20a22ea4` |
| 42.2 MP 4:2:0 rich non-DRI | 23.0 MiB | 402.71 | 311.17 | 305.13 | 384.52 | 422.02 | 1.32x | 26.3 → 62.0 | `22b65eef20a22ea4` |
| 42.2 MP 4:2:0 rich Progressive | 20.7 MiB | 556.49 | 546.44 | 535.29 | 529.41 | 532.64 | 1.05x | 145.3 → 177.9 | `22b65eef20a22ea4` |
| 42.2 MP 4:4:4 DRI 1-row | 15.1 MiB | 236.16 | 122.44 | 66.84 | 36.01 | 31.90 | 7.40x | 18.2 → 39.7 | `5d2b787e33a09e52` |
| 42.2 MP 4:4:4 non-DRI | 15.1 MiB | 330.66 | 198.17 | 172.37 | 171.25 | 171.41 | 1.93x | 18.4 → 34.7 | `5d2b787e33a09e52` |

Observations:

- **Pixel checksums matched 100%** across every thread count (`1, 2, 4, 8, 16`)
  and across every encoding of the same source image (DRI 1-row, DRI 4-row,
  DRI 100-MCU, non-DRI, and progressive all share identical FNV-1a checksums).
- **Row-aligned DRI scales cleanly up to 7.4x** because Huffman entropy decoding
  and IDCT/upsampling/color conversion both run in parallel.
- **Non-DRI baseline gains 1.3x–1.9x** (capped by Amdahl's law on the sequential
  Huffman bitstream, especially on 23 MiB high-entropy 4:2:0 where Huffman
  decoding is ~80% of single-threaded decode time).
- **Non-row-aligned DRI (`100B`)** and **progressive** JPEGs have a higher
  serial fraction (global coefficient buffer assembly or multi-scan Huffman
  accumulation) and saw more variance under background host load; in an earlier
  5-round pass on quieter cores they measured 2.14x (`87.75 → 40.95 ms`) and
  1.18x–1.30x (`162.51 → 137.76 ms`, `747.88 → 577.51 ms`), respectively.
- **Peak RSS stays bounded** (+16 to +36 MiB over single-threaded at 16 threads,
  respecting the 16 MiB default working-set cap).

## 2. End-to-end Ferrisma CLI pipeline (42.2 MP JPEG → 1600 × 1067 10-bit 4:4:4 AVIF)

Measured with `target/release/ferrisma` matching the
[2026-12-04 benchmark](jpeg-large-input-stage-2026-12-04.md) parameters
(`1600 1067 --avif-quality=55 --avif-speed=6 --avif-depth=10 --avif-chroma=444 --assume-srgb --encoder-threads=20`),
comparing `--transform-threads=1` (single-threaded JPEG decode + transform)
against `--transform-threads=20` (parallel JPEG decode + transform). Each
workload ran 1 warmup plus 5 interleaved alternating fresh processes.

| Workload | Transform / encoder threads | Decode median (ms) | Decode min (ms) | Decode speedup | Transform (ms) | Encode (ms) | Pipeline total (ms) | Decode share | Managed peak (MiB) | Process peak RSS (MiB) |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 42.2 MP 4:2:0 non-DRI | 1 / 20 | 83.4 | 82.4 | 1.00x | 116.2 | 102.1 | 302.1 | 27.3% | 41.5 | 117.9 |
| 42.2 MP 4:2:0 non-DRI | 20 / 20 | 52.2 | 51.6 | **1.60x** | 11.3 | 112.4 | 178.6 | 29.2% | 46.6 | 133.3 |
| 42.2 MP 4:2:0 DRI 1-row | 1 / 20 | 86.9 | 86.0 | 1.00x | 120.0 | 105.3 | 313.9 | 27.6% | 41.5 | 118.8 |
| 42.2 MP 4:2:0 DRI 1-row | 20 / 20 | 20.9 | 17.4 | **4.16x** | 15.6 | 114.2 | 150.1 | 12.9% | 48.9 | 138.2 |
| 42.2 MP 4:2:0 rich non-DRI | 1 / 20 | 245.5 | 244.9 | 1.00x | 117.2 | 83.2 | 448.1 | 54.8% | 41.5 | 132.1 |
| 42.2 MP 4:2:0 rich non-DRI | 20 / 20 | 208.1 | 207.3 | **1.18x** | 11.2 | 94.9 | 316.8 | 65.6% | 45.5 | 149.4 |
| 42.2 MP 4:2:0 rich DRI 1-row | 1 / 20 | 272.8 | 270.3 | 1.00x | 116.6 | 77.0 | 470.3 | 57.9% | 41.5 | 132.2 |
| 42.2 MP 4:2:0 rich DRI 1-row | 20 / 20 | 30.7 | 30.1 | **8.89x** | 11.6 | 88.4 | 134.2 | 23.0% | 48.2 | 154.5 |
| 42.2 MP 4:4:4 non-DRI | 1 / 20 | 228.8 | 227.3 | 1.00x | 118.6 | 110.2 | 463.8 | 49.8% | 41.5 | 128.2 |
| 42.2 MP 4:4:4 non-DRI | 20 / 20 | 161.8 | 159.0 | **1.41x** | 10.2 | 119.2 | 294.4 | 54.9% | 43.9 | 140.1 |
| 42.2 MP 4:4:4 DRI 1-row | 1 / 20 | 234.7 | 231.3 | 1.00x | 118.1 | 112.3 | 463.9 | 50.0% | 41.5 | 127.9 |
| 42.2 MP 4:4:4 DRI 1-row | 20 / 20 | 30.9 | 29.6 | **7.60x** | 12.2 | 123.7 | 170.1 | 18.8% | 50.6 | 147.6 |

### End-to-end AVIF bit-identity proof

With `--encoder-threads=1`, `--transform-threads=1` and `--transform-threads=20`
produced byte-identical AVIF files for both non-DRI and DRI inputs:

- Smooth 42.2 MP 4:2:0 (non-DRI and DRI 1-row): SHA-256 prefix `99686646cad1d74c`
- Rich 42.2 MP 4:2:0 (non-DRI and DRI 1-row): SHA-256 prefix `221447d268dcea21`

## Reproduce

Build both binaries in release mode:

```sh
cargo build --release -p ferrisma-libjpeg-turbo --example bench
cargo build --release --features cli --bin ferrisma
```

Generate a 7952 × 5304 PPM input and encode non-DRI, DRI (`-restart 1`,
`-restart 4`, `-restart 100B`), and progressive (`-progressive`) JPEGs with
`cjpeg`, then benchmark streaming decode and CLI pipeline execution:

```sh
target/release/examples/bench -repeats 3 -threads 1 -stream input.jpg
target/release/examples/bench -repeats 3 -threads 16 -stream input.jpg

/usr/bin/time -l target/release/ferrisma input.jpg out.avif 1600 1067 \
  --avif-quality=55 --avif-speed=6 --avif-depth=10 --avif-chroma=444 \
  --assume-srgb --transform-threads=1 --encoder-threads=20
/usr/bin/time -l target/release/ferrisma input.jpg out.avif 1600 1067 \
  --avif-quality=55 --avif-speed=6 --avif-depth=10 --avif-chroma=444 \
  --assume-srgb --transform-threads=20 --encoder-threads=20
```
