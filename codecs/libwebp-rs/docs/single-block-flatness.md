# Single-block flatness in lossy WebP

Measured on Linux x86-64, AMD EPYC 9V74, Rust 1.101.0, December 28, 2026.
The baseline is `b67f028` with the same benchmark harness. The code change
affects the count of nonzero AC coefficients in one 4×4 block. The encoder
uses it to score intra4 prediction candidates. Multi-block calls retain
their existing implementations.

## Kernel measurement

Run the following from the workspace root. To measure the baseline, apply
only the changes under `codecs/libwebp-rs/examples/dsp_bench` to that revision.
On AArch64 substitute `enc_neon` for `enc_x86`.

```sh
cargo run --locked --release -p ferrisma-libwebp --example dsp_bench -- enc_x86
```

`IsFlat_I4_x256` evaluates 256 seeded blocks per call, with varying sparsity
and the encoder's threshold of three AC coefficients. The harness reports the
median of nine measurements of 2,000 calls each. I alternated the two release
binaries for one warm-up pair and nine measured pairs. The median of the
SSE2 rows fell from **1,322.3 to 415.2 ns per 256 blocks**. The baseline
rows ranged from 1,146.0 to 1,934.5 ns and the new rows from 371.5 to
452.3 ns. Before the change, selecting SSE2 still ran the portable flatness loop. The speedup
applies only to this kernel.

## Full-resolution encode

Use the pinned `mountain-24mp` photograph (6,000 × 4,000, Weifukuo,
CC BY-SA 4.0) from the [external corpus manifest](../../../scripts/bench/corpus-batch-external.json).
Decode it once to binary RGB PPM, without orientation or color transforms.
The local conversion used Pillow 13.0.0 and libjpeg-turbo 3.2.0. Its PPM
SHA-256 was `b7b3c0bae6fd47f682804ee485afc4ae0dd2fe1c17d7d771cfc7e77360c0a3a3`.

```sh
cargo build --locked --release -p ferrisma-libwebp --example cli_bench
target/release/examples/cli_bench encode mountain.ppm rust.webp lossy
cd codecs/libwebp-rs
python3 tools/build_oracle.py --variant release-simd
build/oracle/release-simd/libwebp/cwebp -v -q 75 -m 4 ../../mountain.ppm -o ../../c.webp
cmp ../../rust.webp ../../c.webp
```

Use a separate output per revision. After one warm-up per binary I ran the
three commands in all six orders. Times are medians of the encoder timers,
excluding RGB import. Peak RSS is the median of the process high-water
marks from Linux `wait4`, including import.

| Metric | Rust before | Rust after | libwebp 1.6.0 with SIMD |
| --- | ---: | ---: | ---: |
| Encode, median | 2,656.8 ms | 2,398.9 ms | 2,542.0 ms |
| Encode, range | 2,261–2,958 ms | 2,195–2,842 ms | 2,353–2,674 ms |
| Peak RSS, median | 152,508 KiB | 152,636 KiB | 177,006 KiB |

Every output matched the original C encoder byte for byte, including the
container (2,090,700 bytes, SHA-256
`def2482660ff1c97205c0faac11d49a7bc8d1f103abb5f987da5320df6c89f21`).
The elapsed ranges overlap on this shared machine. One photo cannot
establish a general encoder speedup.

A separate check on 16 smaller RGB buffers (eight photos at two sizes,
480 to 1,200 pixels wide) showed no clear improvement. The summed
`encode_lossy` time per process at quality 75 was 1,026 ms before
(range 932–1,220) and 1,047 ms after (962–1,283), medians of nine
alternating pairs after a warm-up. These timings include RGB import and
cannot be compared directly with the CLI timers. Each VP8 payload was
identical to its baseline. These local buffers are outside the repository.
The seeded case and the 24 MP comparison above are the reproducible runs.

## Correctness and limits

The focused test in `tests/wp10_dsp.rs` checks all 65,536 presence masks
including both states of DC. Each uses five thresholds, including the exact
count, the next lower value and both signed integer extremes. Mixed signs,
large magnitudes and an offset slice exercise the vector loads and saturation.

The scalar build passed that case. On native x86-64, each of SSE2,
SSE4.1 and AVX2 passed ten release tests with the pinned SIMD oracle
enabled. They cover the DSP probe, encoder byte and state comparisons,
and parity with the portable translation. Reproduce the focused checks
from the repository root after building the oracle above.

```sh
cargo test --locked -p ferrisma-libwebp --no-default-features --test wp10_dsp single_block
export LIBWEBP_ORACLE_DIR="$PWD/codecs/libwebp-rs/build/oracle/release-simd"
for level in sse2 sse41 avx2; do
  LIBWEBP_SIMD_LEVEL="$level" cargo test --locked --release -p ferrisma-libwebp \
    --features oracle --test wp10_dsp --test wp10_encode --test wp19_parity
done
```

The AArch64 GNU build was checked with the cross-compiler. A static AArch64
musl test binary passed the exhaustive single-block case and the existing
`wp20_enc` flatness test in QEMU 10.0.13. Native ARM timing and comparison
with the ARM C oracle remain for the architecture-specific gate. See
[ADR 0008](adr/0008-simd-modules.md).
