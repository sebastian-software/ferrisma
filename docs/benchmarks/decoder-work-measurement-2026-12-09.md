# Decoder work, per-stage costs, and managed vs opaque RSS boundaries, 2026-12-09

This record completes the remaining measurement item of
[issue #19](https://github.com/sebastian-software/ferrisma/issues/19):
recording decoder versions, native host details, exact command lines,
per-stage pipeline timings, and engine-managed versus process-peak RSS
boundaries across representative full-frame, interior-crop, crop+downscale,
and full-frame-downscale workloads for JPEG, WebP (lossy and lossless), AVIF
(`dav1d` default and `libaom` reference), and JPEG XL (`libjxl-rs` default
plus standalone `jxl-oxide` comparison).

**Host load notice:** Every timing in this record was measured on a native
Apple M1 Ultra development host under concurrent background build/test
activity. One-minute load averages ranged from **25.5 to 44.4** across the
run and are stated per row. Treat all wall-clock and stage timings as
**indicative on a loaded host**, not quiet-host release claims. Decoder work
counts, output SHA-256 digests, engine-managed memory peaks, and codec-internal
memory estimates are deterministic; process peak RSS values are load-insensitive
except for minor OS allocator variance.

## Host, toolchain, and source

- **Host:** Apple M1 Ultra (`Mac13,2`), 20 logical cores, 64 GiB RAM, macOS
  27.2.1 (`BuildVersion 26B131`), Darwin 27.2.0 `arm64`.
- **Toolchain:** `rustc 1.100.0-nightly (5a2be9f5f 2026-09-06)`, LLVM 23.1.1,
  `cargo 1.100.0-nightly (3c0b53475 2026-09-04)`; `--locked --release`, no
  `RUSTFLAGS`.
- **Source baseline:** `main` at `ff17c197` (empty tracked diff during build
  and measurement).
- **Method:** Each timed CLI lane ran 1 warm-up plus 5 measured fresh
  processes under `/usr/bin/time -l` (on macOS, `maximum resident set size`
  reports exact bytes). Stage timings (`open_us`, `decode_us`, `transform_us`,
  `encode_us`, `total_us`), managed peak (`peak_managed_bytes`), codec-internal
  estimates (`decoder_internal_bytes`, `encoder_internal_bytes`), and
  `decoder_work:` counts came from `ferrisma`'s stdout report. Every lane's
  output SHA-256 was verified identical across the warm-up and all 5 measured
  runs.

## Decoder and dependency versions

Crate versions come from `Cargo.toml` and `Cargo.lock`; pinned upstream
revisions come from each workspace port's provenance manifest (`upstream.json`,
`UPSTREAM.json`, or `provenance/*.json`).

| Format / Role | Workspace crate (`Cargo.lock`) | Upstream reference & pinned revision | Engine status |
| --- | --- | --- | --- |
| Engine / CLI | `ferrisma` `0.2.0` (`ferrisma-kernels` `0.2.0`) | — | NEON runtime dispatch (`kernel_level=neon`) |
| JPEG decode | `ferrisma-libjpeg-turbo` `0.2.0` | `libjpeg-turbo` `3.2.1` (`7b4993786d85`) | Default (`jpeg-read`) |
| WebP decode & encode | `ferrisma-libwebp` `0.2.0` (`ferrisma-sharpyuv` `0.2.0`) | `libwebp` `v1.6.0` (`4fa219123383`) | Default (`webp-read`, `webp-write`) |
| AVIF container / bridge | `ferrisma-avif-read` `0.2.0`, `ferrisma-libavif` `0.2.0` | `libavif` `1.4.2` (`9b07a9d7a874`) | Default (`avif-read`) |
| AVIF AV1 decode (default) | `ferrisma-dav1d` `0.2.0`, `ferrisma-dav1d-kernels` `0.2.0` | `dav1d` `1.5.4` (`54706fc6bc0c`) | Default since 2026-11-22 ([ADR-0031](../adr/0031-avif-input-through-the-workspace-libavif-port.md)) |
| AVIF AV1 decode (reference) | `ferrisma-libaom` `0.2.0` | `libaom` `v3.15.2` (`af3dc9aadc79`) | Selectable via `--avif-decoder=libaom` |
| JPEG XL decode (default) | `ferrisma-jxl-decoder` `0.2.0`, `ferrisma-libjxl` `0.2.0` | `libjxl` (`a16d32d0ac11`) | Sole engine reader since 2026-11-15 ([ADR-0032](../adr/0032-jpeg-xl-workspace-decoder-input.md), [ADR-0041](../adr/0041-v1-quality-gate-equivalence-with-the-ported-original.md)) |
| JPEG XL decode (comparison) | `jxl-oxide` `0.12.6` (`default-features = false`) | crates.io `0.12.6` | Dev-dependency only; not a runtime feature; compared via `jxl_decode_compare` |
| ICC CMS | `moxcms` `0.9.1` (`extended_range`) | crates.io `0.9.1` | Plus Ferrisma's 8-bit matrix-shaper channel table ([ADR-0016](../adr/0016-working-color-space-and-transform-boundaries.md)) |

## Build and input preparation

All inputs derive deterministically (`--transform-threads=1 --encoder-threads=1`)
from the single committed 12.19 MP camera photograph
`codecs/libavif-rs/upstream/libavif/tests/data/dog_exif_extended_xmp_icc.jpg`
(4032×3024 stored, EXIF orientation 6 → 3024×4032 upright, embedded sRGB ICC).

```sh
cargo build --locked --release -p ferrisma --features cli --bin ferrisma
cargo build --locked --release -p ferrisma-jxl-decoder --example jxl_decode_compare

IN=/tmp/ferrisma-issue19-2026-12-09
SRC=codecs/libavif-rs/upstream/libavif/tests/data/dog_exif_extended_xmp_icc.jpg
BIN=target/release/ferrisma
mkdir -p "$IN"

python3 -I docs/benchmarks/evidence-2026-11-12-baseline/set_orientation.py \
  "$SRC" "$IN/dog-12mp-o1.jpg" 1
"$BIN" "$SRC" "$IN/dog-12mp-lossy.webp" 3024 4032 --use-rendered-icc \
  --webp-quality=80 --webp-method=4 --budget-mb=1024 --transform-threads=1 --encoder-threads=1
"$BIN" "$SRC" "$IN/dog-12mp-lossless.webp" 3024 4032 --use-rendered-icc \
  --webp-lossless --budget-mb=1024 --transform-threads=1 --encoder-threads=1
"$BIN" "$SRC" "$IN/dog-12mp-8b420.avif" 3024 4032 --use-rendered-icc \
  --avif-quality=75 --avif-speed=7 --avif-depth=8 --avif-chroma=420 \
  --budget-mb=1024 --transform-threads=1 --encoder-threads=1
"$BIN" "$SRC" "$IN/dog-12mp-vardct.jxl" 3024 4032 --use-rendered-icc \
  --jxl-distance=1.0 --budget-mb=1024 --transform-threads=1 --encoder-threads=1
"$BIN" "$SRC" "$IN/dog-12mp-lossless.jxl" 3024 4032 --use-rendered-icc \
  --jxl-lossless --budget-mb=1024 --transform-threads=1 --encoder-threads=1
```

| Input file | Format & properties | Upright dims | Color signal | Bytes | SHA-256 |
| --- | --- | --- | --- | ---: | --- |
| `dog_exif_extended_xmp_icc.jpg` | Baseline 4:2:0 JPEG, EXIF o6 | 3024×4032 (4032×3024 stored) | `rendered-icc` | 3,298,083 | `fc67748b1f04…` |
| `dog-12mp-o1.jpg` | Same JPEG entropy data, EXIF o1 | 4032×3024 | `rendered-icc` | 3,295,573 | `df5b227775bd…` |
| `dog-12mp-lossy.webp` | Lossy VP8 (`q80`, `m4`), sRGB ICC | 3024×4032 | `rendered-icc` | 1,036,646 | `f16b987d6ed2…` |
| `dog-12mp-lossless.webp` | Lossless VP8L, sRGB ICC | 3024×4032 | `rendered-icc` | 9,141,250 | `f81e77527239…` |
| `dog-12mp-8b420.avif` | AV1 8-bit 4:2:0 (`q75`, `s7`), CICP sRGB | 3024×4032 | `cicp` | 1,744,703 | `5374131df887…` |
| `dog-12mp-vardct.jxl` | Lossy VarDCT (`d1.0`), enum sRGB | 3024×4032 | `cicp` | 2,064,897 | `df4a79823d4c…` |
| `dog-12mp-lossless.jxl` | Lossless Modular (`e2`), enum sRGB | 3024×4032 | `cicp` | 9,100,261 | `0496b111562a…` |

## Workload definitions

Every CLI lane writes lossy WebP (`--webp-quality=80 --webp-method=0 --filter=lanczos3 --budget-mb=1024 --encoder-threads=1`) so output encoding is fast and constant for identical output dimensions. Four representative workloads cover each format (portrait `3024×4032` inputs; `dog-12mp-o1.jpg` uses the transposed landscape equivalents `4032×3024`, `--crop=1008,756,2016,1512`, `2016×1512`, and `1008×756`):

- **full:** `3024 4032` (1:1 identity full frame; isolates full-frame decode and full-frame retention).
- **crop:** `1512 2016 --crop=756,1008,1512,2016` (interior quarter-area crop, 1:1 without resize; `y = 1008..3024` forces WebP to decode from row 0 through row 3024+8).
- **crop-down:** `756 1008 --crop=756,1008,1512,2016` (quarter-area interior crop + 2× Lanczos3 downscale; matches `downscale`'s output size so encoder RSS stays small at ~7.8 MiB estimated internal and decoder RSS differences dominate).
- **downscale:** `756 1008` (full frame + 4× Lanczos3 downscale; JPEG also tests `--jpeg-shrink-on-load` half-scale IDCT, and all formats also test `--transform-threads=4`).

Command template:

```sh
/usr/bin/time -l target/release/ferrisma <INPUT> /tmp/ferrisma-issue19-2026-12-09/out.webp \
  <W> <H> [--crop=...] [--jpeg-shrink-on-load] [--avif-decoder=dav1d|libaom] \
  [--use-rendered-icc] --transform-threads=<1|4> \
  --webp-quality=80 --webp-method=0 --filter=lanczos3 --budget-mb=1024 --encoder-threads=1
```

## 1. Decoder work, overfetch, and halo checks

Every lane across all 42 CLI configurations reported `decoder_requests=1` and
zero filter-halo requests beyond the resolved crop (`requested == crop` for
full-resolution decodes, or exact half-scale grid for `--jpeg-shrink-on-load`;
every requested row delivered exactly once).

| Format / Case | `decoder` | Full-frame bufs | `codec_request` | `codec_output` | Overfetch px | Reconstructed px | Entropy rows | Delivered rows | Wrapper copy B | Scaling achieved |
| --- | --- | ---: | --- | --- | ---: | ---: | ---: | ---: | ---: | --- |
| JPEG o1 full / downscale | `libjpeg-turbo` | 0 | `4032x3024+0+0` | `4032x3024+0+0` | 0 | `>=12,192,768` | `3,024` | 3,024 | 0 | `full-resolution` |
| JPEG o1 crop / crop-down | `libjpeg-turbo` | 0 | `2016x1512+1008+756` | `2033x1512+992+756` | 25,704 | `>=3,075,929` | `3,024` | 1,512 | 0 | `full-resolution` |
| JPEG o1 downscale shrink | `libjpeg-turbo` | 0 | `2016x1512+0+0` | `2016x1512+0+0` | 0 | `>=3,048,192` | `3,024` | 1,512 | 0 | `jpeg-half` |
| JPEG o6 full / downscale | `libjpeg-turbo` | 0 | `4032x3024+0+0` | `4032x3024+0+0` | 0 | `>=12,192,768` | `3,024` | 4,032 | 73,156,608 | `full-resolution` |
| JPEG o6 crop / crop-down | `libjpeg-turbo` | 0 | `2016x1512+1008+756` | `2033x1512+992+756` | 25,704 | `>=3,075,929` | `3,024` | 2,016 | 18,289,152 | `full-resolution` |
| JPEG o6 downscale shrink | `libjpeg-turbo` | 0 | `2016x1512+0+0` | `2016x1512+0+0` | 0 | `>=3,048,192` | `3,024` | 2,016 | 18,289,152 | `jpeg-half` |
| WebP lossy full / downscale | `libwebp` | 1 | `3024x4032+0+0` | `3024x4032+0+0` | 0 | `>=12,192,768` | `>=4,032` | 4,032 | 0 | `full-resolution` |
| WebP lossy crop / crop-down | `libwebp` | 0 | `1512x2016+756+1008` | `3024x3032+0+0` | 6,120,576 | `>=9,168,768` | `>=3,032` | 2,016 | 0 | `full-resolution` |
| WebP lossless full / downscale | `libwebp` | 1 | `3024x4032+0+0` | `3024x4032+0+0` | 0 | `>=12,192,768` | `>=4,032` | 4,032 | 0 | `full-resolution` |
| WebP lossless crop / crop-down | `libwebp` | 0 | `1512x2016+756+1008` | `1512x2016+756+1008` | 0 | `>=9,144,576` | `>=3,024` | 2,016 | 0 | `full-resolution` |
| AVIF (`dav1d` / `libaom`) full / downscale | `libavif/dav1d`, `libavif/aom` | 1 | `3024x4032+0+0` | `3024x4032+0+0` | 0 | `>=12,192,768` | `>=4,032` | 4,032 | 0 | `full-resolution` |
| AVIF (`dav1d` / `libaom`) crop / crop-down | `libavif/dav1d`, `libavif/aom` | 1 | `1512x2016+756+1008` | `3024x4032+0+0` | 9,144,576 | `>=12,192,768` | `>=4,032` | 2,016 | 0 | `full-resolution` |
| JXL (VarDCT & lossless) full / downscale | `libjxl` | 1 | `3024x4032+0+0` | `3024x4032+0+0` | 0 | `>=12,192,768` | `>=4,032` | 4,032 | 0 | `full-resolution` |
| JXL (VarDCT & lossless) crop / crop-down | `libjxl` | 0 | `1512x2016+756+1008` | `3024x4032+0+0` | 9,144,576 | `>=12,192,768` | `>=4,032` | 2,016 | 0 | `full-resolution` |

Notes on output equivalence:
- `jpeg-o6`, `webp-lossless`, and `jxl-lossless` produced **byte-identical**
  outputs for `full` (`bed0a4279836…`) and `crop` (`a06197b72850…`).
- `avif-dav1d` and `avif-libaom` produced **byte-identical** outputs on every
  workload (`fea8deed28c5…`, `520fee4ad153…`, `3bf063e50a2c…`, `67c8ffb14a0a…`).
- Every `t=1` and `t=4` downscale pair produced **byte-identical** outputs.

## 2. Per-stage costs (indicative; loaded host)

Medians of 5 measured runs (ms). `open`, `decode`, `transform`, `encode`, and
`total` come from `report:`; `wall` is whole-process wall time including I/O.

**Why `transform` differs across formats at `full` (1:1):**
- JPEG and WebP inputs carry an embedded sRGB ICC profile (`rendered-icc`), so
  `transform` includes the deferred 8-bit matrix-shaper channel-table lookup
  (~92 ms on 1 thread for 12.2 MP).
- AVIF carries typed `cicp` sRGB `u8` samples, so 1:1 `full` and `crop` copy
  rows directly (~0.5–1.1 ms).
- JPEG XL emits `f32` `cicp` sRGB samples, so 1:1 `full` converts `f32 → u8`
  (~31 ms on 1 thread) and `downscale` resamples `f32` directly (~115 ms on 1
  thread).

### Single-threaded (`--transform-threads=1 --encoder-threads=1`)

| Lane | `open` | `decode` (min–max) | `transform` | `encode` | `total` | `wall` | Load (1m) |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `jpeg-o1` full | 4.13 | 41.93 (41.3–42.4) | 93.28 | 331.97 | 471.45 | 495.61 | 29.5–30.0 |
| `jpeg-o1` crop | 1.28 | 31.63 (31.4–31.9) | 27.18 | 98.12 | 158.90 | 179.02 | 30.0–30.0 |
| `jpeg-o1` crop-down | 0.53 | 31.81 (31.1–33.1) | 19.04 | 28.15 | 80.64 | 99.80 | 30.0–30.0 |
| `jpeg-o1` downscale | 0.52 | 41.73 (41.2–42.2) | 44.79 | 25.90 | 113.95 | 132.68 | 30.0–30.0 |
| `jpeg-o1` downscale + shrink | 0.54 | 35.29 (34.6–36.5) | 17.45 | 25.29 | 79.68 | 97.97 | 30.0–30.0 |
| `jpeg-o6` full | 4.13 | 58.40 (57.6–65.6) | 94.04 | 331.20 | 490.52 | 513.62 | 30.0–30.2 |
| `jpeg-o6` crop | 1.26 | 35.67 (35.4–36.1) | 26.84 | 97.81 | 162.25 | 182.38 | 30.2–30.2 |
| `jpeg-o6` crop-down | 0.52 | 35.53 (35.5–35.7) | 18.96 | 28.41 | 84.52 | 103.22 | 30.2–30.2 |
| `jpeg-o6` downscale | 0.53 | 56.17 (54.9–57.5) | 44.59 | 26.19 | 130.20 | 150.49 | 30.2–30.2 |
| `jpeg-o6` downscale + shrink | 0.52 | 39.13 (38.1–39.5) | 17.50 | 25.65 | 83.79 | 102.39 | 30.1–30.2 |
| `webp-lossy` full | 4.11 | 103.25 (101.2–104.3) | 92.73 | 320.08 | 519.42 | 539.06 | 30.1–30.1 |
| `webp-lossy` crop | 1.13 | 79.33 (78.4–79.6) | 26.20 | 93.48 | 200.83 | 217.65 | 30.1–30.9 |
| `webp-lossy` crop-down | 0.47 | 79.60 (77.1–80.0) | 18.86 | 27.70 | 127.55 | 143.35 | 30.9–30.9 |
| `webp-lossy` downscale | 0.46 | 102.32 (101.5–103.7) | 44.26 | 25.35 | 175.11 | 191.58 | 30.9–30.9 |
| `webp-lossless` full | 3.93 | 208.24 (206.9–211.6) | 92.11 | 320.50 | 626.08 | 649.44 | 30.9–32.0 |
| `webp-lossless` crop | 1.12 | 162.28 (158.6–162.8) | 26.02 | 95.68 | 285.95 | 305.21 | 32.0–32.0 |
| `webp-lossless` crop-down | 0.45 | 162.13 (160.3–164.0) | 18.41 | 27.18 | 209.94 | 230.02 | 32.0–32.3 |
| `webp-lossless` downscale | 0.50 | 213.57 (211.3–214.7) | 44.15 | 25.83 | 285.52 | 306.59 | 32.3–32.3 |
| `avif-dav1d` full | 4.08 | 267.10 (263.4–278.2) | 1.06 | 334.54 | 607.41 | 637.63 | 30.9–30.9 |
| `avif-dav1d` crop | 1.01 | 266.44 (264.5–345.2) | 0.56 | 97.97 | 367.92 | 398.76 | 29.4–30.9 |
| `avif-dav1d` crop-down | 0.28 | 278.35 (265.2–377.0) | 17.33 | 29.80 | 330.11 | 355.22 | 29.4–29.4 |
| `avif-dav1d` downscale | 0.31 | 286.94 (271.9–335.0) | 37.46 | 25.67 | 359.26 | 396.99 | 28.7–29.4 |
| `avif-libaom` full | 3.76 | 398.93 (392.7–406.5) | 1.07 | 334.81 | 739.47 | 767.72 | 27.4–28.7 |
| `avif-libaom` crop | 0.96 | 395.24 (392.9–400.5) | 0.48 | 97.02 | 494.31 | 518.33 | 27.4–27.4 |
| `avif-libaom` crop-down | 0.28 | 392.51 (390.5–396.0) | 17.07 | 27.61 | 438.47 | 461.05 | 26.1–26.1 |
| `avif-libaom` downscale | 0.28 | 391.48 (388.8–401.0) | 37.39 | 25.21 | 456.05 | 475.81 | 26.1–26.4 |
| `jxl-vardct` full | 3.82 | 306.31 (303.3–342.8) | 31.05 | 322.68 | 661.24 | 682.97 | 26.4–26.6 |
| `jxl-vardct` crop | 1.13 | 297.79 (293.7–308.9) | 7.93 | 96.59 | 405.80 | 423.12 | 26.6–26.6 |
| `jxl-vardct` crop-down | 0.41 | 297.46 (296.2–312.2) | 36.62 | 27.78 | 363.21 | 383.81 | 26.3–26.3 |
| `jxl-vardct` downscale | 0.40 | 314.84 (311.1–316.8) | 115.75 | 25.50 | 458.81 | 478.25 | 26.3–26.3 |
| `jxl-lossless` full | 3.83 | 512.89 (511.3–529.5) | 30.99 | 324.41 | 871.38 | 895.14 | 25.5–25.5 |
| `jxl-lossless` crop | 1.21 | 528.33 (511.1–600.2) | 7.94 | 100.00 | 654.70 | 700.54 | 25.5–26.6 |
| `jxl-lossless` crop-down | 0.45 | 607.71 (565.5–713.2) | 85.73 | 34.60 | 737.13 | 764.99 | 26.6–30.4 |
| `jxl-lossless` downscale | 0.48 | 546.28 (537.9–755.9) | 115.39 | 26.02 | 691.09 | 713.25 | 30.4–30.4 |

### Four-thread decode and transform (`--transform-threads=4 --encoder-threads=1`, 4× downscale)

| Lane | `decode` t1 → t4 (ms) | `transform` t1 → t4 (ms) | `total` t1 → t4 (ms) | Managed t1 → t4 (MiB) | Peak RSS t1 → t4 (MiB) | Load (1m) |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `jpeg-o1` downscale | 41.73 → 33.84 | 44.79 → 10.90 | 113.95 → 72.93 | 17.61 → 20.22 | 17.61 → 25.05 | 30.0–30.0 |
| `jpeg-o6` downscale | 56.17 → 48.20 | 44.59 → 5.12 | 130.20 → 81.75 | 52.50 → 54.46 | 52.30 → 60.27 | 30.1–30.1 |
| `webp-lossy` downscale | 102.32 → 65.32 | 44.26 → 13.53 | 175.11 → 105.93 | 52.37 → 54.42 | 48.02 → 51.80 | 30.9–30.9 |
| `webp-lossless` downscale | 213.57 → 218.84 | 44.15 → 100.96\* | 285.52 → 393.51\* | 52.37 → 54.27 | 104.39 → 106.69 | 32.3–32.3 |
| `avif-dav1d` downscale | 286.94 → 127.99 | 37.46 → 11.97 | 359.26 → 167.45 | 52.35 → 54.40 | 73.44 → 79.50 | 28.7–28.7 |
| `avif-libaom` downscale | 391.48 → 359.89 | 37.39 → 11.29 | 456.05 → 398.71 | 52.35 → 54.20 | 213.19 → 215.58 | 26.4–26.4 |
| `jxl-vardct` downscale | 314.84 → 103.86 | 115.75 → 30.80 | 458.81 → 161.97 | 157.01 → 160.11 | 183.52 → 188.30 | 25.5–25.5 |
| `jxl-lossless` downscale | 546.28 → 231.81 | 115.39 → 103.88\* | 691.09 → 365.72\* | 157.01 → 160.33 | 167.44 → 181.97 | 35.1–35.1 |

\* `webp-lossless` (`t4`, load 32.3) and `jxl-lossless` (`t4`, load 35.1) hit
concurrent background CPU contention during their parallel transform bursts;
lossless WebP VP8L itself is single-threaded (`use_threads` is ignored for
VP8L), whereas `jpeg` (non-DRI pipelined IDCT/color, [2026-12-08](jpeg-parallel-decode-2026-12-08.md)),
`webp-lossy` (`use_threads`), `avif-dav1d`, `avif-libaom` (row-split YUV→RGB
conversion only), and `jxl` (`JxlThreadParallelRunner`) all scaled decode time
down cleanly at `t=4`.

## 3. Managed memory vs codec-internal estimates vs process peak RSS

`peak_managed_bytes` is Ferrisma's RAII-enforced engine buffer high-water mark;
`decoder_internal_bytes` and `encoder_internal_bytes` are the deterministic,
unenforced codec-internal estimates added in issue #48 (`src/codecs/memory.rs`);
process peak RSS (`maximum resident set size` from `/usr/bin/time -l`) is the
whole process high-water mark, including binary image, compressed input slice,
allocator overhead, and opaque codec allocations. Managed peak and process RSS
can occur at different points in execution (so `RSS − managed` can occasionally
be slightly negative when virtual pages are reserved/budgeted before touching
every page or freed before encoder allocations peak).

All values in MiB (`bytes / 1,048,576`), single-threaded (`t=1`):

| Lane | Managed peak | Orientation buf | Decoder internal est. (`basis`) | Encoder internal est. | Process RSS med (max) | `RSS − managed` |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `jpeg-o1` full | 67.30 | 0.00 | 0.64 (`jpeg-baseline-imcu-strip`) | 95.02 | 126.58 (126.59) | +59.28 |
| `jpeg-o1` crop | 22.03 | 0.00 | 0.64 (`jpeg-baseline-imcu-strip`) | 25.26 | 39.44 (39.88) | +17.41 |
| `jpeg-o1` crop-down | 11.33 | 0.00 | 0.64 (`jpeg-baseline-imcu-strip`) | 7.81 | 17.66 (17.88) | +6.33 |
| `jpeg-o1` downscale | 17.61 | 0.00 | 0.64 (`jpeg-baseline-imcu-strip`) | 7.81 | 17.61 (18.33) | +0.00 |
| `jpeg-o1` downscale + shrink | 11.33 | 0.00 | 0.35 (`jpeg-baseline-imcu-strip`) | 7.81 | 17.47 (17.50) | +6.14 |
| `jpeg-o6` full | 102.26 | 34.88 | 0.64 (`jpeg-baseline-imcu-strip`) | 95.02 | 143.27 (143.56) | +41.01 |
| `jpeg-o6` crop | 30.79 | 8.72 | 0.64 (`jpeg-baseline-imcu-strip`) | 25.26 | 43.75 (44.20) | +12.96 |
| `jpeg-o6` crop-down | 20.05 | 8.72 | 0.64 (`jpeg-baseline-imcu-strip`) | 7.81 | 26.50 (26.97) | +6.45 |
| `jpeg-o6` downscale | 52.50 | 34.88 | 0.64 (`jpeg-baseline-imcu-strip`) | 7.81 | 52.30 (52.64) | −0.21 |
| `jpeg-o6` downscale + shrink | 20.05 | 8.72 | 0.35 (`jpeg-baseline-imcu-strip`) | 7.81 | 26.31 (26.95) | +6.26 |
| `webp-lossy` full | 102.12 | 0.00 | 0.25 (`webp-lossy-vp8-strip`) | 95.02 | 138.72 (139.28) | +36.60 |
| `webp-lossy` crop | 30.94 | 0.00 | 0.25 (`webp-lossy-vp8-strip`) | 25.26 | 39.56 (39.67) | +8.62 |
| `webp-lossy` crop-down | 20.21 | 0.00 | 0.25 (`webp-lossy-vp8-strip`) | 7.81 | 22.23 (22.58) | +2.02 |
| `webp-lossy` downscale | 52.37 | 0.00 | 0.25 (`webp-lossy-vp8-strip`) | 7.81 | 48.02 (48.89) | −4.35 |
| `webp-lossless` full | 102.12 | 0.00 | 58.39 (`webp-lossless-vp8l-frame`) | 95.02 | 147.52 (149.53) | +45.39 |
| `webp-lossless` crop | 30.72 | 0.00 | 58.39 (`webp-lossless-vp8l-frame`) | 25.26 | 94.36 (95.69) | +63.64 |
| `webp-lossless` crop-down | 19.98 | 0.00 | 58.39 (`webp-lossless-vp8l-frame`) | 7.81 | 76.81 (76.89) | +56.83 |
| `webp-lossless` downscale | 52.37 | 0.00 | 58.39 (`webp-lossless-vp8l-frame`) | 7.81 | 104.39 (104.69) | +52.03 |
| `avif-dav1d` full | 81.41 | 0.00 | 38.88 (`avif-dav1d-frame-buffers`) | 95.02 | 164.16 (164.22) | +82.75 |
| `avif-dav1d` crop | 46.52 | 0.00 | 38.88 (`avif-dav1d-frame-buffers`) | 25.26 | 94.59 (94.62) | +48.08 |
| `avif-dav1d` crop-down | 46.14 | 0.00 | 38.88 (`avif-dav1d-frame-buffers`) | 7.81 | 73.17 (73.25) | +27.04 |
| `avif-dav1d` downscale | 52.35 | 0.00 | 38.88 (`avif-dav1d-frame-buffers`) | 7.81 | 73.44 (73.50) | +21.08 |
| `avif-libaom` full | 81.41 | 0.00 | 182.42 (`avif-libaom-frame-and-mi-grid`) | 95.02 | 304.06 (304.14) | +222.66 |
| `avif-libaom` crop | 46.52 | 0.00 | 182.42 (`avif-libaom-frame-and-mi-grid`) | 25.26 | 234.55 (234.58) | +188.03 |
| `avif-libaom` crop-down | 46.14 | 0.00 | 182.42 (`avif-libaom-frame-and-mi-grid`) | 7.81 | 213.16 (213.17) | +167.02 |
| `avif-libaom` downscale | 52.35 | 0.00 | 182.42 (`avif-libaom-frame-and-mi-grid`) | 7.81 | 213.19 (213.39) | +160.83 |
| `jxl-vardct` full | 186.06 | 0.00 | 141.29 (`jxl-full-frame-decode`) | 95.02 | 286.28 (288.77) | +100.22 |
| `jxl-vardct` crop | 46.52 | 0.00 | 141.29 (`jxl-full-frame-decode`) | 25.26 | 99.94 (101.28) | +53.42 |
| `jxl-vardct` crop-down | 46.14 | 0.00 | 141.29 (`jxl-full-frame-decode`) | 7.81 | 78.92 (79.48) | +32.79 |
| `jxl-vardct` downscale | 157.01 | 0.00 | 141.29 (`jxl-full-frame-decode`) | 7.81 | 183.52 (183.70) | +26.51 |
| `jxl-lossless` full | 186.06 | 0.00 | 141.29 (`jxl-full-frame-decode`) | 95.02 | 274.77 (275.72) | +88.71 |
| `jxl-lossless` crop | 46.52 | 0.00 | 141.29 (`jxl-full-frame-decode`) | 25.26 | 86.38 (87.52) | +39.86 |
| `jxl-lossless` crop-down | 46.14 | 0.00 | 141.29 (`jxl-full-frame-decode`) | 7.81 | 64.80 (65.73) | +18.66 |
| `jxl-lossless` downscale | 157.01 | 0.00 | 141.29 (`jxl-full-frame-decode`) | 7.81 | 167.44 (170.28) | +10.43 |

Key boundary observations on the small-output `downscale` vs `crop-down` pairs
(where output WebP encoding adds only ~7.8 MiB estimated internal memory):

1. **JPEG (`libjpeg-turbo`):** Nearly all working memory is engine-managed.
   Without EXIF rotation (`jpeg-o1`), `downscale` reaches `17.61 MiB` managed
   and `17.61 MiB` process RSS (`jpeg-baseline-imcu-strip` = 0.64 MiB). With
   EXIF orientation 6 (`jpeg-o6`), the stored-order orientation buffer adds
   `34.88 MiB` to both managed peak (`52.50 MiB`) and process RSS
   (`52.30 MiB`); quarter-area crop and opt-in `--jpeg-shrink-on-load` both
   quarter that buffer to `8.72 MiB` and cut process RSS in half (`26.50` /
   `26.31 MiB`).
2. **WebP lossy (`VP8`) vs lossless (`VP8L`):** On `crop-down`, both report
   ~20 MiB managed peak (`20.21` vs `19.98 MiB`), yet real process RSS diverges
   by **3.45×**: lossy WebP uses **22.23 MiB** (packed-row callback + tiny
   0.25 MiB VP8 strip), whereas lossless WebP uses **76.81 MiB** (`+56.83 MiB`
   opaque gap, matching `webp-lossless-vp8l-frame` = `58.39 MiB`).
3. **AVIF (`dav1d` vs `libaom`):** Both report identical managed peaks
   (`52.35 MiB` downscale, `46.14 MiB` crop-down) and flat process RSS across
   full and crop because AV1 decodes the full frame regardless of crop. Switching
   from `libaom` to the default `dav1d` cuts 12.2 MP process RSS from
   **213.19 MiB** (`+160.83 MiB` opaque gap) to **73.44 MiB** (`+21.08 MiB`
   opaque gap) — a **65.6% process RSS reduction** with byte-identical output.
4. **JPEG XL (`libjxl-rs`):** Even though `libjxl-rs` reconstructs the full
   frame for every crop, its image-out callback retains only the requested
   region (`decoder_full_frames=0`). On `crop-down`, that cuts managed peak from
   `157.01 → 46.14 MiB` (−71%) and real process RSS from `183.52 → 78.92 MiB`
   (−57%, VarDCT) and `167.44 → 64.80 MiB` (−61%, lossless). Note that the
   static `jxl-full-frame-decode` model (`141.29 MiB`) is a conservative upper
   bound that overestimates streaming multi-group crop opaque RSS (`+32.79 MiB`
   VarDCT and `+18.66 MiB` lossless above managed peak).

## 4. Standalone JPEG XL comparison: workspace `libjxl-rs` vs `jxl-oxide` 0.12.6

`jxl-oxide 0.12.6` left the engine runtime on 2026-11-15 (ADR-0032 / ADR-0041)
and remains a dev-dependency for cross-checking. The standalone harness
`ferrisma-jxl-decoder --example jxl_decode_compare` decodes to native `f32`
RGB (1 iteration per fresh process, 1 warm-up + 5 measured runs, center
quarter-area crop `756,1008,1512,2016`).

```sh
# Sample equivalence check
target/release/examples/jxl_decode_compare "$IN/dog-12mp-vardct.jxl" compare full 1 1
# -> samples=36578304 max_abs_diff=0.000167608 mean_abs_diff=0.000025755
target/release/examples/jxl_decode_compare "$IN/dog-12mp-lossless.jxl" compare full 1 1
# -> samples=36578304 max_abs_diff=0.000000060 mean_abs_diff=0.000000011

# Timed runs (mode = own|oxide, region = full|crop, threads = 1|4)
/usr/bin/time -l target/release/examples/jxl_decode_compare <INPUT.jxl> <MODE> <REGION> 1 <THREADS>
```

| Input (12.2 MP) | Backend | Region | Threads | Elapsed median (min–max) | Peak RSS median (max) | Load (1m) |
| --- | --- | --- | ---: | ---: | ---: | ---: |
| VarDCT `d1.0` | `libjxl-rs` (`own`) | full | 1 | 340.77 ms (323.20–358.69) | 172.52 MiB (174.56) | 35.1–35.2 |
| VarDCT `d1.0` | `jxl-oxide 0.12.6` | full | 1 | 559.17 ms (540.52–626.84) | 299.97 MiB (300.02) | 37.0–37.0 |
| VarDCT `d1.0` | `libjxl-rs` (`own`) | crop | 1 | 317.43 ms (299.13–350.30) | 69.41 MiB (69.81) | 35.2–35.2 |
| VarDCT `d1.0` | `jxl-oxide 0.12.6` | crop | 1 | 203.93 ms (187.00–224.97) | 150.67 MiB (151.94) | 37.0–37.0 |
| VarDCT `d1.0` | `libjxl-rs` (`own`) | full | 4 | 164.35 ms (142.51–188.40) | 178.23 MiB (178.81) | 35.2–35.2 |
| VarDCT `d1.0` | `libjxl-rs` (`own`) | crop | 4 | 146.12 ms (123.43–168.87) | 72.61 MiB (74.09) | 35.2–35.2 |
| Lossless `e2` | `libjxl-rs` (`own`) | full | 1 | 697.35 ms (545.24–816.49) | 159.42 MiB (159.89) | 37.7–40.7 |
| Lossless `e2` | `jxl-oxide 0.12.6` | full | 1 | 1,031.24 ms (851.21–1,120.73) | 166.06 MiB (166.20) | 43.2–44.4 |
| Lossless `e2` | `libjxl-rs` (`own`) | crop | 1 | 518.06 ms (512.21–551.81) | 53.23 MiB (54.31) | 40.7–40.7 |
| Lossless `e2` | `jxl-oxide 0.12.6` | crop | 1 | 276.74 ms (266.68–286.78) | 165.94 MiB (170.42) | 44.4–44.4 |
| Lossless `e2` | `libjxl-rs` (`own`) | full | 4 | 167.53 ms (159.66–180.44) | 167.78 MiB (168.78) | 40.7–40.7 |
| Lossless `e2` | `libjxl-rs` (`own`) | crop | 4 | 173.76 ms (162.58–206.53) | 62.80 MiB (65.03) | 40.7–43.2 |

## 5. Claims updated or contradicted since 2026-11-12

Comparing these measurements against the [2026-11-12 baseline](v1.0-baseline-2026-11-12.md#3-decode-stage-times-rss-and-orientation-cost-at-12-and-24-mp-19-68),
[ADR-0023](../adr/0023-decode-side-work-and-scaling-policy.md), and
[ADR-0029](../adr/0029-webp-still-input.md) identified four stale statements
that are amended in the living ADRs on 2026-12-09 (while preserving historical
rationale):

1. **Lossy WebP crop managed memory (ADR-0023 2026-11-12):** ADR-0023 stated
   that a low lossy WebP crop "can hold most of the frame in managed memory."
   Since 2026-11-30 ([ADR-0029](../adr/0029-webp-still-input.md)), `WebpSource`
   uses `decode_lossy_rows` (packed-row callback): on a 12.2 MP interior crop
   reaching row 3024 of 4032, managed peak drops from `52.37` to `20.21 MiB`
   and process RSS drops from `48.02` to `22.23 MiB`, while `decoder_work` still
   honestly reports full-width row reconstruction (`0..3032`).
2. **AVIF opaque decode RSS (ADR-0023 2026-11-12):** The 2026-11-12 note cited
   only the `libaom`-era 24 MP RSS (`415–508 MB`). Since 2026-11-22 the default
   AVIF decoder is `dav1d`, which reduces 12.2 MP process RSS from `213.19 MiB`
   (`libaom`) to `73.44 MiB` (`dav1d`). Both still perform full-frame decode.
3. **JPEG XL default reader and performance/RSS vs `jxl-oxide` (ADR-0023 &
   issue #19 body):** `jxl-oxide` left the runtime on 2026-11-15; workspace
   `libjxl-rs` is now the sole engine reader. Compared with the 2026-11-12
   baseline (where `libjxl-rs` was 3.2× slower on VarDCT and 1.8× higher RSS on
   lossless), `libjxl-rs` with SIMD dispatch and streaming region callbacks is
   now **faster and lower-RSS than `jxl-oxide 0.12.6`** on single-threaded full
   frames (`341 vs 559 ms` / `173 vs 300 MiB` VarDCT; `697 vs 1031 ms` /
   `159 vs 166 MiB` lossless). Single-threaded `jxl-oxide` remains faster on
   quarter crops due to 256×256 group skipping (`204 vs 317 ms` VarDCT;
   `277 vs 518 ms` lossless), while `libjxl-rs` uses 54–68% less RSS (`69` /
   `53 MiB`) and outperforms single-threaded `jxl-oxide` in both time and RSS at
   4 threads (`146 ms / 73 MiB` VarDCT; `174 ms / 63 MiB` lossless).
4. **JPEG decode threading (ADR-0023 Alternatives & 2026-11-12 baseline):**
   Parallel JPEG decode landed on 2026-12-08
   ([jpeg-parallel-decode-2026-12-08.md](jpeg-parallel-decode-2026-12-08.md)),
   using pipelined non-DRI IDCT/color workers on standard camera JPEGs (`41.7 →
   33.8 ms` on o1, `56.2 → 48.2 ms` on o6 at `t=4`) with `+7.4–8.0 MiB` process
   RSS for bounded iMCU-row slots.
