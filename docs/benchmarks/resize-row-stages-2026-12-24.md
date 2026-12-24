# Row stages around the resampler

Three stages that run once per pixel before or after the resampler are faster.
Their output does not change.

- **ICC rows** (`ChannelTable::apply_rgba` in `src/cms.rs`): the sum of three table
  entries covers all four lanes. The fourth lane of every entry is 0, so the
  explicit 0 that it replaces was the only reason for scalar code.
- **8-bit sRGB rows** (`Kernels::linear_rgba_to_srgb8_opaque`): opaque rows
  encode in SIMD lanes on x86-64 and on Apple cores. Elsewhere the table's
  lookup needs one comparison instead of a search loop.
- **RGB rows for the WebP encoder** (`src/webp_sink.rs`): the sink packs 64
  pixels into an array and appends the array.

The base is Ferrisma `db69abea`.

## Stages alone

Nanoseconds per pixel, fastest of 9 to 5000 passes over one row that stays in
the L1 or L2 cache. Hosted runs
[51477678104](https://github.com/sebastian-software/ferrisma/actions/runs/51477678104)
and
[51478162645](https://github.com/sebastian-software/ferrisma/actions/runs/51478162645)
for ICC,
[51481485300](https://github.com/sebastian-software/ferrisma/actions/runs/51481485300)
for sRGB8; the M1 Ultra ran other jobs at the same time.

| Stage | Xeon 6975P | EPYC 9V45 | Neoverse-V3 | Neoverse-N2 | M1 Ultra |
| --- | ---: | ---: | ---: | ---: | ---: |
| ICC, before | 1.03 | 0.97 | 1.88 | 1.78 | 1.18 |
| ICC, after | 0.66 | 0.94 | 0.71 | 0.89 | 0.70 |

| sRGB8 | Xeon 6975P | Xeon 8573C | EPYC 9V74 | Neoverse-V3 | Neoverse-N2 | M1 Ultra |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Table | 6.65 | 8.52 | 7.87 | 4.61 | 7.17 | 3.92 |
| Kernel | 2.93 | 3.60 | 4.25 | 6.33 | 6.58 | 2.62 |

The table row already has the lookup with one comparison. The kernel takes two vector square roots per sample. They are expensive on
Neoverse-V3, so all ARM cores other than Apple's keep the table. The engine does
not distinguish Neoverse-N2, where the kernel would gain 8%.

Packing RGB rows takes 0.21 instead of 1.59 ns per pixel on the M1 Ultra. Under
Rosetta 2, x86-64 code did not change measurably.

Reproduce the sRGB8 rows with
`cargo run --release -p ferrisma-kernels --example bench` (last table).

## Batch scenarios

`examples/batch_bench` on the M1 Ultra with four threads. Both builds use the
release profile with `lto = "fat"` and ran interleaved; the table gives medians.
All outputs are byte-identical.

| Scenario | Outputs | Repetitions | Wall time | CPU cycles | Instructions |
| --- | ---: | ---: | ---: | ---: | ---: |
| `responsive-fanout` | 40 | 5 | 1.870 → 1.839 s | −3.2% | −5.3% |
| `resize-webp` | 80 | 3 | 2.041 → 1.966 s | −4.8% | −4.8% |

Peak resident memory for `resize-webp` was 84.2 MiB before and 85.2 MiB after,
in one run each.

Hosted run
[51482809608](https://github.com/sebastian-software/ferrisma/actions/runs/51482809608),
also with `lto = "fat"`: median CPU seconds of 11 interleaved runs with one
thread. The input is a 12-megapixel photo, four copies of it for the batch
scenarios. The CLI cases resize to 1600 pixels.

| Case | EPYC 9V74 | Change | Neoverse-N2 | Change |
| --- | ---: | ---: | ---: | ---: |
| CLI, JPEG to WebP | 0.331 → 0.312 | −5.8% | 0.396 → 0.380 | −4.1% |
| CLI, JPEG with ICC profile to WebP | 0.375 → 0.351 | −6.4% | 0.452 → 0.426 | −5.8% |
| `resize-webp` | 0.754 → 0.720 | −4.4% | 0.898 → 0.875 | −2.5% |
| `responsive-fanout` | 6.119 → 6.059 | −1.0% | 6.207 → 6.156 | −0.8% |

The outputs of the CLI cases are byte-identical; this run did not compare those
of the batch scenarios.

## Correctness

- `linear_rgba_to_srgb8_opaque_matches_the_reference_for_every_unit_f32` visits
  all 1,065,353,217 values in `[0, 1]`. It found no difference on NEON, on AVX2
  under Rosetta 2, and on the hosted x86-64 and AArch64 runners.
- The ICC table asserts at build time that every entry is finite; its fourth
  lane is 0 by construction.

## Rejected: more pixels in flight in `horizontal_rgba`

The horizontal resampler takes about 14% of the `responsive-fanout` time. It
accumulates four output pixels side by side on NEON and two on AVX2 and AVX-512,
which looks too few to hide the latency of the fused multiply-add. Two
alternatives did not help: eight pixels in the current tap order, and four
partial sums per pixel. For a row of 6000 pixels, in nanoseconds per source
pixel:

| Output width | Body | Xeon 6975P, AVX2 | EPYC 9V45, AVX-512 | Neoverse-V3 | Neoverse-N2 | M1 Ultra |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| 1600 | current | 1.59 | 0.87 | 1.53 | 1.87 | 1.39 |
| 1600 | eight pixels | 1.65 | 0.93 | 1.68 | 2.08 | 1.57 |
| 1600 | four partial sums | not measured | 1.30 | not measured | 1.91 | 1.40 |
| 320 | current | 1.55 | 0.60 | 1.43 | 1.56 | 1.50 |
| 320 | eight pixels | 1.33 | 0.62 | 1.46 | 1.61 | 1.20 |
| 320 | four partial sums | not measured | 0.69 | not measured | 1.54 | 1.16 |

Out-of-order execution already overlaps neighboring groups. Only very strong
downscales on two of the machines gain, and those take a small share of a run.
The partial sums on EPYC may also have suffered from closures that the compiler
left out of line.
