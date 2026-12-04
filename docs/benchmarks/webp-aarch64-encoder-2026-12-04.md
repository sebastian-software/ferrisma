# WebP inverse transform on AArch64

Inlining `ITransformOne_NEON` lowered the median paired encode time by 3.08%
on the 12 MP camera photo and 2.67% on the 24 MP landscape. All five pairs
on each input improved. The paired reductions ranged from 3.01% to 3.25%
and from 2.43% to 3.88% respectively.

The before build is Ferrisma `ca3c3b72`, which already contains the
`Load4x4_NEON` and CPU cache changes from `80ee5466`. The after build differs
only in the expansion of `ITransformOne_NEON` at its two call sites.
`nm` shows the standalone helper in the before build. The after build
expands it inside the existing NEON function with the same slice accesses
and arithmetic.

| Implementation | 4032×3024 encode | 4032×3024 RSS | 6000×4000 encode | 6000×4000 RSS |
| --- | ---: | ---: | ---: | ---: |
| Pinned C, scalar | 1148 ms | 103.0 MiB | 2341 ms | 214.4 MiB |
| Pinned C, NEON | 679 ms | 103.0 MiB | 1345 ms | 214.4 MiB |
| Pinned C, NEON with `-mt` | 643 ms | 103.0 MiB | 1279 ms | 214.4 MiB |
| Rust before, NEON | 863.0 ms | 70.6 MiB | 1661.2 ms | 150.4 MiB |
| Rust after, NEON | 836.7 ms | 70.6 MiB | 1616.9 ms | 150.5 MiB |

All 30 outputs per image were byte-identical across the five builds and
modes. The camera photo produced 762,896 bytes with SHA-256
`ff5f2d22f158f5eab25c1dd5da475279bbea08677df467a9751eaf1877f02c11`.
The landscape produced 2,090,700 bytes with SHA-256
`def2482660ff1c97205c0faac11d49a7bc8d1f103abb5f987da5320df6c89f21`.

## Reproduce

Use the committed `dog_exif_extended_xmp_icc.jpg` from the libavif test
data and the `mountain` image from the [photo corpus](../../scripts/bench/corpus-photos.json).
Decode each with `djpeg -ppm`. The decoded PPM SHA-256 values were
`35061de922fa21565b3f21d7d7ba413a2d9fb8e00b780fcc3da63e4b9a2b9aa7` and
`b7b3c0bae6fd47f682804ee485afc4ae0dd2fe1c17d7d771cfc7e77360c0a3a3`.

Build the pinned libwebp v1.6.0 with CMake Release, `WEBP_USE_THREAD=ON`,
`-ffp-contract=off`, and `WEBP_ENABLE_SIMD=OFF` or `ON`.
Run `cwebp -q 75 -m 4 input.ppm -o output.webp -v` and add `-mt` for the
third C lane. For each Rust tree build
`cargo build --release --locked -p ferrisma-libwebp --example cli_bench`
and run `cli_bench encode input.ppm output.webp lossy`. Both Rust builds
use one thread, quality 75, and method 4.

The [timing runner](../../scripts/bench/ci-perf/run_interleaved.py) alternated
candidate order in fresh processes. Each lane had a warmup and five timed
runs. Timers exclude input read and RGB import. Peak RSS covers the whole
process. Host was an Apple M1 Ultra with 20 CPU cores and macOS 27.2.1.
Compiler versions were Apple Clang 21.0.0, Rust `5a2be9f5f`, and
libjpeg-turbo 3.2.1 for `djpeg`.
