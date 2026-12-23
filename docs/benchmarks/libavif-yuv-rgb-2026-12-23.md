# SIMD YUV-to-RGB, 16-bit sRGB table, and AVIF strip threading (2026-12-23)

Three candidates for faster AVIF decode and encode were measured on top of
`a8f5f324`. Two were adopted. The third, serial strip conversion in the AVIF
writer, was measured and rejected.

This record supersedes one conclusion of the
[2026-12-19 record](libavif-rgb-yuv-2026-12-19.md): that SIMD for `YUV->RGB` is
not warranted. That conclusion weighed the conversion against AVIF encoding at
`speed=6`. When AVIF is only the input, one thread spends about 45 of 250 ms of
the 12 MP decode stage in it.

## Results

Host: Apple M1 Ultra (20 cores), macOS, `rustc 1.100.0-nightly (5a2be9f5f
2026-09-06)`, NEON. The workstation was shared: load average 6 to 11 during
the end-to-end runs. The binaries were run interleaved, so both saw the same
load.

No AVX2 timing is claimed. AVX2 correctness was checked under Rosetta 2, whose
emulated 256-bit speed says nothing about hardware.

### Isolated conversion, 12 MP (4000x3000)

`avif_rgb_yuv_bench`, Part 1: median of 5 after 1 warm-up, in ms.

| Depth | Chroma | Alpha | 1 thread before | 1 thread after | 4 threads before | 4 threads after |
| ---: | --- | --- | ---: | ---: | ---: | ---: |
| 8 | 4:2:0 | no | 44.25 | 12.00 | 11.31 | 3.06 |
| 8 | 4:2:0 | yes | 48.01 | 11.44 | 12.37 | 3.07 |
| 8 | 4:2:2 | no | 43.28 | 11.58 | 11.24 | 3.05 |
| 8 | 4:4:4 | no | 43.81 | 12.77 | 11.52 | 3.40 |
| 10 | 4:2:0 | no | 41.17 | 11.52 | 10.72 | 3.04 |
| 10 | 4:2:0 | yes | 45.50 | 12.09 | 11.97 | 3.12 |
| 10 | 4:2:2 | no | 41.15 | 11.49 | 10.71 | 3.06 |
| 10 | 4:4:4 | no | 41.73 | 12.63 | 10.83 | 3.39 |
| 12 | 4:2:0 | no | 41.43 | 11.38 | 10.64 | 3.02 |
| 12 | 4:2:2 | no | 41.57 | 11.32 | 10.64 | 3.07 |
| 12 | 4:4:4 | no | 42.20 | 12.47 | 10.88 | 3.35 |

The two binaries of this table ran one after the other, not interleaved.

### Command line, 3024x4032 photograph

Stage medians in ms from the CLI report. `t` is `--transform-threads` and `e`
is `--encoder-threads`. Output files were byte-identical before and after in
every case. The first four rows are medians of 9 runs, the rest of 7.

| Case | Decode | Transform | Encode | Total | Peak managed MiB |
| --- | ---: | ---: | ---: | ---: | ---: |
| 8-bit 4:2:0 AVIF to 1600 px JPEG, t1 e1 | 232.6 → 203.2 | 65.0 → 64.9 | 39.6 → 39.6 | 339.8 → 310.1 | 62.4 → 62.4 |
| 10-bit 4:4:4 AVIF to 1600 px JPEG, t1 e1 | 283.5 → 257.9 | 135.8 → 79.6 | 39.8 → 39.8 | 461.9 → 380.0 | 97.4 → 97.4 |
| 8-bit 4:2:0 AVIF to 1600 px JPEG, t4 e4 | 65.0 → 56.9 | 13.4 → 13.7 | 40.3 → 40.2 | 121.5 → 113.6 | 66.1 → 66.2 |
| 10-bit 4:4:4 AVIF to 1600 px JPEG, t4 e4 | 85.9 → 78.4 | 12.5 → 10.6 | 41.1 → 40.5 | 142.3 → 132.4 | 102.1 → 102.2 |
| 8-bit AVIF to AVIF, same size, t1 e1 | 245.6 → 214.9 | 1.2 → 1.2 | 310.5 → 312.0 | 555.6 → 528.1 | 52.4 → 52.4 |
| 8-bit AVIF to AVIF, same size, t1 e4 | 246.6 → 213.0 | 1.0 → 1.0 | 102.6 → 101.9 | 350.7 → 316.7 | 54.6 → 54.6 |
| 10-bit AVIF to AVIF, same size, t1 e1 | 298.2 → 272.6 | 31.9 → 31.7 | 454.1 → 455.4 | 784.3 → 759.9 | 139.6 → 139.6 |
| 10-bit AVIF to AVIF, same size, t1 e4 | 298.5 → 272.1 | 31.7 → 31.5 | 163.4 → 167.4 | 493.5 → 471.5 | 144.0 → 144.0 |

## 1. YUV to RGB

`Kernels::yuv_u8_to_rgb_u8_row` and `yuv_u16_to_rgb_u16_row` keep the original's
`f32` evaluation order, without FMA. `ferrisma-avif-read` uses them for color images
with a coefficient matrix, nearest-neighbor chroma, and no alpha or straight
alpha. Every other image still goes through `avifImageYUVToRGB`.

The kernels convert one row per call. dav1d allocates planes without
initializing them, so the stride padding between rows must never be part of a
`&[u8]` or `&[u16]`. A first version passed whole strided planes. Against it, the
row calls cost 0.5 ms or less in most single-thread cases of the first table and
at most 0.9 ms, and end-to-end times did not change measurably.

Bands run on at most eight threads. The number of bands is limited so that they
have at least 524,288 pixels on average. A band has an even number of rows,
rounded up, so the last one can be smaller. On the loaded host, two to eight threads converted a 1024x512 image no faster than one
(438 to 504 µs against 499 µs), and gained from about 1024x1024 upwards.

Bit identity is checked by:

- `crates/ferrisma-kernels/tests/yuv_to_rgb.rs`: every available level against
  an independent scalar reference (NEON natively, AVX2 under Rosetta 2);
- `crates/ferrisma-avif-read/src/rgb_tests.rs`: the kernels against the port on
  planes with uninitialized stride padding in 8, 10, and 12 bits, three chroma layouts, eight matrices, both ranges, RGB and
  RGBA, odd and even dimensions, and 1 to 64 threads, and the public decode
  calls against the port on every committed AVIF file. A file that one side
  refuses must be refused by the other with the same error.

## 2. 16-bit sRGB decode table

The first proposal was a table with 1,024 or 4,096 entries for 10- and 12-bit
AVIF. It would have changed pixels. The reader converts YUV to 16-bit RGB, and
the color matrix can produce any of the 65,536 codes.

The adopted table has 65,536 `f32` entries (256 KiB). The first row that needs it
builds it; threads that arrive meanwhile wait for that one table. The build
allocates only the table, reports a failed allocation as an error, and works in
256-entry chunks on the stack. It
serves opaque sRGB float rows in chunks whose samples all have exactly the bits
of `code / 65535`. All other samples, translucent pixels, Display P3, ICC, HDR,
and `WorkingPrecision::F64Reference` keep their previous path. Tests build
the table at every available ISA level and compare all 65,536 entries bit for bit
with the `f64` reference and with the path the table replaces.

Lossy JPEG XL rows hold floats that are not 16-bit codes and pay one failed
check per row. Their transform time did not change measurably: 178.3 against
182.7 ms median and 166.5 against 164.7 ms minimum over 9 interleaved runs
(12 MP to 1600 px PNG, one thread), with byte-identical output.

The table is process-wide and, like the other static tables, not part of the
managed-memory figures above.

## 3. Strip threading in the AVIF writer: unchanged

The report behind this item was that `--encoder-threads=4` raises
`transform_us` from 93.7 to 123.0 ms with one transform thread, because the
writer starts threads for every strip. That did not reproduce:

- Transform time was the same with one and four encoder threads: 92.4 and
  91.4 ms for 8-bit output, 123.0 and 122.7 ms for 10-bit output. The two
  reported figures match these two *depths*.
- The pipeline moves time spent in the sink, which includes strip conversion,
  from `transform` to `encode`, so strip threads are not visible in
  `transform_us`.

Serial strips were then tested by raising the writer's `MIN_PIXELS_PER_BAND`
from 65,536 to 1,048,576. JPEG input, t1 e4, medians of 9 interleaved runs:

| Output | Transform | Encode | Total |
| --- | ---: | ---: | ---: |
| 1600 px, 8-bit | 76.0 → 76.4 | 31.2 → 34.0 | 161.2 → 163.8 |
| Full size, 8-bit | 93.1 → 93.0 | 113.2 → 116.3 | 256.6 → 262.3 |
| Full size, 10-bit | 122.9 → 124.3 | 169.9 → 179.7 | 345.8 → 357.4 |

Serial strips were slower in total, so the writer keeps its threshold.

One weakness remains. In isolated strip intake at a load average of 30 to 45 on
20 cores, threaded strips were slower than serial ones for most frames up to
4096 px wide (for example 34.1 against 19.2 ms for 12 MP 8-bit). Under that load
starting a thread costs more than it saves. A worker pool that lives as long as
the frame would avoid the repeated starts; it was not built or measured.

## Reproduce

```sh
cargo run --locked --release --features cli --example avif_rgb_yuv_bench

cargo build --locked --release --features cli --bin ferrisma
photo=codecs/libavif-rs/upstream/libavif/tests/data/dog_exif_extended_xmp_icc.jpg

# Inputs: 3024x4032, 1,695,124 and 1,846,773 bytes.
target/release/ferrisma "$photo" photo-8.avif 3024 4032 --use-rendered-icc \
  --avif-quality=75 --avif-speed=9 --avif-depth=8 --avif-chroma=420 --encoder-threads=4
target/release/ferrisma "$photo" photo-10.avif 3024 4032 --use-rendered-icc \
  --avif-quality=75 --avif-speed=9 --avif-depth=10 --avif-chroma=444 --encoder-threads=4

# AVIF to 1600 px JPEG, t1 e1; use 4 for t4 e4.
target/release/ferrisma photo-8.avif out.jpg 1600 2134 --transform-threads=1 --encoder-threads=1
target/release/ferrisma photo-10.avif out.jpg 1600 2134 --transform-threads=1 --encoder-threads=1

# AVIF to AVIF, same size, t1 e1; use --encoder-threads=4 for t1 e4.
target/release/ferrisma photo-8.avif out.avif 3024 4032 \
  --avif-speed=10 --avif-chroma=420 --transform-threads=1 --encoder-threads=1
target/release/ferrisma photo-10.avif out.avif 3024 4032 \
  --avif-speed=10 --avif-chroma=444 --transform-threads=1 --encoder-threads=1
```

`WIDTH HEIGHT` are required; the CLI defaults to exact output dimensions
(`1600x2134` and `3024x4032`, matching the source aspect ratio). The report line
printed at the end of each run holds the stage times.
