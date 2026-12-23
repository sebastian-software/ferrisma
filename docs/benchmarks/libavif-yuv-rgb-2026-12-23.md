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
2026-09-06)`, NEON. The workstation was shared: load average 16 to 29 during
the end-to-end runs. The binaries were run interleaved, so both saw the same
load.

No AVX2 timing is claimed. AVX2 correctness was checked under Rosetta 2, whose
emulated 256-bit speed says nothing about hardware.

### Isolated conversion, 12 MP (4000x3000)

`avif_rgb_yuv_bench`, Part 1: median of 5 after 1 warm-up, in ms.

| Depth | Chroma | Alpha | 1 thread before | 1 thread after | 4 threads before | 4 threads after |
| ---: | --- | --- | ---: | ---: | ---: | ---: |
| 8 | 4:2:0 | no | 45.30 | 11.66 | 17.33 | 3.20 |
| 8 | 4:2:0 | yes | 48.44 | 11.58 | 20.70 | 3.68 |
| 8 | 4:2:2 | no | 45.01 | 11.49 | 20.05 | 3.66 |
| 8 | 4:4:4 | no | 45.85 | 12.78 | 19.05 | 3.58 |
| 10 | 4:2:0 | no | 42.17 | 11.53 | 19.20 | 3.62 |
| 10 | 4:2:0 | yes | 46.23 | 12.00 | 19.36 | 3.42 |
| 10 | 4:2:2 | no | 42.34 | 11.51 | 16.31 | 3.16 |
| 10 | 4:4:4 | no | 45.78 | 12.77 | 16.30 | 3.44 |
| 12 | 4:2:0 | no | 43.89 | 11.51 | 17.83 | 3.06 |
| 12 | 4:4:4 | no | 44.15 | 12.35 | 14.56 | 3.37 |

The two binaries of this table ran one after the other, not interleaved.

### Command line, 3024x4032 photograph

Stage medians in ms from the CLI report. `t` is `--transform-threads` and `e`
is `--encoder-threads`. Output files were byte-identical before and after in
every case. The first four rows are medians of 11 runs, the rest of 7.

| Case | Decode | Transform | Encode | Total | Peak managed MiB |
| --- | ---: | ---: | ---: | ---: | ---: |
| 8-bit 4:2:0 AVIF to 1600 px JPEG, t1 | 249.5 → 215.1 | 70.3 → 70.4 | 42.2 → 42.1 | 365.2 → 330.5 | 62.4 → 62.4 |
| 10-bit 4:4:4 AVIF to 1600 px JPEG, t1 | 302.6 → 273.2 | 145.6 → 85.5 | 42.4 → 42.2 | 493.0 → 403.7 | 97.4 → 97.4 |
| 8-bit 4:2:0 AVIF to 1600 px JPEG, t4 | 66.8 → 58.5 | 15.3 → 15.3 | 42.3 → 42.3 | 127.1 → 119.3 | 66.5 → 66.3 |
| 10-bit 4:4:4 AVIF to 1600 px JPEG, t4 | 89.0 → 81.9 | 13.3 → 11.7 | 42.8 → 42.6 | 148.1 → 139.0 | 102.8 → 102.5 |
| 8-bit AVIF to AVIF, same size, t1 e1 | 249.4 → 214.2 | 1.2 → 1.2 | 323.7 → 312.7 | 573.5 → 529.8 | 52.4 → 52.4 |
| 8-bit AVIF to AVIF, same size, t1 e4 | 249.1 → 216.1 | 1.1 → 1.1 | 106.8 → 107.5 | 356.0 → 325.1 | 54.6 → 54.6 |
| 10-bit AVIF to AVIF, same size, t1 e1 | 304.5 → 279.6 | 32.2 → 32.2 | 477.2 → 467.2 | 813.4 → 784.5 | 139.6 → 139.6 |
| 10-bit AVIF to AVIF, same size, t1 e4 | 305.0 → 274.8 | 31.9 → 32.0 | 172.1 → 170.2 | 509.1 → 474.3 | 144.0 → 144.0 |

## 1. YUV to RGB

`Kernels::yuv_u8_to_rgb_u8` and `yuv_u16_to_rgb_u16` keep the original's `f32`
evaluation order, without FMA. `ferrisma-avif-read` uses them for color images
with a coefficient matrix, nearest-neighbor chroma, and no alpha or straight
alpha. Every other image still goes through `avifImageYUVToRGB`.

Bands run on at most eight threads. A band has at least 524,288 pixels: on the
loaded host, two to eight threads converted a 1024x512 image no faster than one
(438 to 504 µs against 499 µs), and gained from about 1024x1024 upwards.

Bit identity is checked by:

- `crates/ferrisma-kernels/tests/yuv_to_rgb.rs`: every available level against
  an independent scalar reference (NEON natively, AVX2 under Rosetta 2);
- `crates/ferrisma-avif-read/src/rgb_tests.rs`: the kernels against the port on
  8, 10, and 12 bits, three chroma layouts, eight matrices, both ranges, RGB and
  RGBA, odd and even dimensions, and 1 to 64 threads, and the public decode
  calls against the port on every committed AVIF file.

## 2. 16-bit sRGB decode table

The first proposal was a table with 1,024 or 4,096 entries for 10- and 12-bit
AVIF. It would have changed pixels. The reader converts YUV to 16-bit RGB, and
the color matrix can produce any of the 65,536 codes.

The adopted table has 65,536 `f32` entries (256 KiB), built on first use. It
serves opaque sRGB float rows in chunks whose samples all have exactly the bits
of `code / 65535`. All other samples, translucent pixels, Display P3, ICC, HDR,
and `WorkingPrecision::F64Reference` keep their previous path. Tests compare
all 65,536 codes with the `f64` reference bit for bit.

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
ferrisma <photo>.avif out.jpg --transform-threads=1
```

The photograph is
`codecs/libavif-rs/upstream/libavif/tests/data/dog_exif_extended_xmp_icc.jpg`,
converted to 8-bit 4:2:0 and 10-bit 4:4:4 AVIF with `--use-rendered-icc`.
