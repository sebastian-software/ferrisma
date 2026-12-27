# libsharpyuv-core

Shared safe numeric conversion for SharpYUV 0.4.2 from libwebp 1.6.0, pinned
at `4fa21912338357f89e4fd51cf2368325b59e9bd9`. This crate contains the
WebP port's previously tested conversion, gamma, color-matrix, and portable
DSP code. It has no codec-wide C ABI, allocator, or CPU state. Its callers
supply sample access, seven initialized scratch buffers, and a DSP choice.

The WebP crate retains its slice API, fallible Rust allocation, and SIMD
selection. The AVIF crate calls the core from `src/sharp_yuv.rs`, with typed
slices, fallible Rust allocation, and the scalar DSP. See
[ADR-0033](../../docs/adr/0033-shared-sharpyuv-conversion-core.md) and the
[extraction evidence](../../docs/research/2026-11-10-sharpyuv-extraction-evidence.md).

The files in `LICENSES/` are unchanged copies of upstream `COPYING`,
`PATENTS`, and `AUTHORS`. Source comments retain upstream copyright notices.
The pinned C source remains the independent reference: the tests here have its
results as hashes, and the tests of the WebP crate and the package `ferrisma-libavif-oracle` compare the results with it.
