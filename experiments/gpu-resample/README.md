# Ferrisma GPU Resampling Experiment (Issue #63)

Standalone `wgpu` compute shader experiment measuring the exact Ferrisma SDR
RGBA8 linear-light resampling contract (ADR-0014, ADR-0021) against Ferrisma's
CPU NEON/AVX2 kernels and production executor.

This crate is intentionally **excluded from the root Ferrisma Cargo workspace**
(it declares its own `[workspace]` and `Cargo.lock`) so `wgpu` and its
transitive graphics dependencies do not enter `ferrisma`'s dependency graph,
MSRV, or license inventory.

## Pipeline contract

1. Transfer-decode `u8` RGBA sRGB via Ferrisma's exact 256-entry `f32` LUT and
   premultiply straight alpha (`f32(a) / 255.0`).
2. Separable horizontal and vertical convolution (`Lanczos3`, `Area`, and
   `CatmullRom`) using Ferrisma's exact `f64`-normalized `f32` tap tables,
   preserving out-of-`[0, 1]` filter ringing between passes.
3. Unpremultiply straight alpha (canonical transparent black when the rounded
   output alpha byte is `0`, ADR-0014) and quantize via Ferrisma's exact
   4097-bucket + 257-threshold sRGB8 table.

An IEEE-754 `f16` intermediate variant (`pack2x16float` / `unpack2x16float`,
8 B/px instead of 16 B/px) is included to measure both memory-bandwidth impact
and ADR-0021 precision bounds empirically.

## Running

```sh
cd experiments/gpu-resample

# Correctness and ADR-0021 differential tests (CPU vs Ferrisma vs GPU vs f64 oracle)
cargo test --release

# Full Apple unified-memory / Vulkan / DX12 benchmark suite
cargo run --release -- --warmup 3 --reps 11
```

Pass `--skip-ferrisma` to skip lossless WebP fixture encoding for the
`ferrisma::pipeline::transcode_with` cross-check during quick iterations.
