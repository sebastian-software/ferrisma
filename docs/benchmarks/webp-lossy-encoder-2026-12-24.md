# Lossy WebP encoder on AArch64 and x86-64

Two rewritten functions lower the lossy WebP encode time by 4% on a hosted
AArch64 runner and by 6% on a hosted x86-64 runner. On AArch64 the port is now
4% faster than libwebp's SIMD build. On x86-64 it still takes 15% longer (23%
before). With two further changes before the encoder, `resize-webp` batches take
7% and 9% less wall time. Every output is byte-identical to libwebp's.

The base is Ferrisma `db69abea`. The changes inside the timed encode:

- `BitRun` in `src/utils/bit_writer_utils.rs` writes the tokens with the coder
  state in locals and without a branch on the bit.
- `GetResidualCost` for NEON and SSE2 computes all table positions in vectors.

The changes that only the batch scenarios include:

- `AccumulateRGB` works on slices and resolves the gamma tables once per row
  pair. `cwebp` and `cli_bench` import the picture before their timers start.
- `Tables::encode` in the engine's `src/fast_execute.rs` finds the 8-bit sRGB
  code with one comparison instead of a search loop. This is part of the resize
  stage.

The changes in libwebp-rs are deviations from the C structure, recorded in
[ADR 0008](../../codecs/libwebp-rs/docs/adr/0008-simd-modules.md).

## Encoder against libwebp

Run
[51469700529](https://github.com/sebastian-software/ferrisma/actions/runs/51469700529),
26 photographs up to 1200 pixels wide, quality 75, one thread. Each value is the
sum over the images of the fastest of five interleaved encodes, as `cwebp -v` and
`cli_bench` report it. The C build is the pinned libwebp v1.6.0, CMake Release
with SIMD.

| Runner | C | Rust before | Rust after | Rust after, fat LTO |
| --- | ---: | ---: | ---: | ---: |
| `ubuntu-24.04-arm`, Neoverse-V3 | 2418 ms | 2428 ms (1.00×) | 2321 ms (0.96×) | 2245 ms (0.93×) |
| `ubuntu-24.04`, AMD EPYC 7763 | 2162 ms | 2656 ms (1.23×) | 2496 ms (1.15×) | 2448 ms (1.13×) |

On x86-64, `perf` attributes the remaining difference mostly to
`get_residual_cost`, `vp8_record_coeff_tokens`, `vp8_decimate` and `is_flat`,
not to the transforms.

## Batch scenarios

The same run, 80 photographs, four threads, the [batch suite](batch-sharp-suite.md)'s
`batch_bench`. Median wall time of three interleaved runs:

| Runner | Scenario | Before | After | After, fat LTO |
| --- | --- | ---: | ---: | ---: |
| AArch64 | `resize-webp` | 2.409 s | 2.243 s | 2.187 s |
| AArch64 | `thumb-webp` | 0.565 s | 0.528 s | 0.518 s |
| x86-64 | `resize-webp` | 4.492 s | 4.086 s | 3.913 s |
| x86-64 | `thumb-webp` | 1.064 s | 0.996 s | 0.969 s |

On an Apple M1 Ultra that was busy with other work, with fat LTO on both sides,
`resize-webp` took 7.2% fewer CPU cycles and 11.2% fewer instructions, and
`thumb-webp` 6.7% and 8.6% fewer. All 80 files of each scenario were identical
before and after. Peak resident memory of `resize-webp` stayed within run-to-run
noise: 85.5 to 93.6 MB in each of three runs before and after.

## Link-time optimization

The two LTO columns use `lto = "fat"` and `codegen-units = 1` instead of Cargo's
release defaults, with the same code. The other two scenarios of the run, before
and after LTO:

| Runner | Scenario | Default | Fat LTO |
| --- | --- | ---: | ---: |
| AArch64 | `thumb-avif` | 1.477 s | 1.463 s |
| AArch64 | `responsive-fanout` | 2.035 s | 1.915 s |
| x86-64 | `thumb-avif` | 3.998 s | 3.963 s |
| x86-64 | `responsive-fanout` | 4.263 s | 4.234 s |

Thin LTO with one codegen unit did not speed up the WebP encoder on an Apple M1
Ultra (0.99 to 1.01 times the time of C, against 0.98 to 0.99 with the release
defaults and 0.95 with fat LTO).

The batch suite builds Ferrisma and the Rust DIY harness with fat LTO from this
date on.

## Reproduce

```sh
cmake -S codecs/libwebp-rs/upstream/libwebp -B cbuild -DCMAKE_BUILD_TYPE=Release
cmake --build cbuild --target cwebp
cargo build --release --locked -p ferrisma-libwebp --example cli_bench
cbuild/cwebp -v -q 75 photo.ppm -o c.webp
target/release/examples/cli_bench encode photo.ppm rust.webp lossy
cmp c.webp rust.webp
```

Set `CARGO_PROFILE_RELEASE_LTO=fat` and `CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1`
for the LTO builds. The batch scenarios are described in
[batch-sharp-suite.md](batch-sharp-suite.md).
