# Migration contract

## Authority and delivery

The requested outcome is a mechanical Rust port in a new local repository,
with English documentation, recorded decisions, unchanged upstream tests, and
separate Conventional Commits. The repository is public under
`sebastian-software/libavif-rs`. Execution is
sequential because the translation and test-linkage rules must be proven before
scaling the conversion.

## Equivalence boundary

Preserve AVIF bytes, error results and messages, metadata, image planes,
encoder/decoder behavior, I/O callbacks, cleanup, and threading behavior.
libavif has no C interface since 2026-12-26 and dav1d has none since 2026-12-27
(ADR 0059): `avif::safe` and `dav1d::Decoder` are what must behave like the
original. libaom keeps the C ABI for its tests until it gets the same treatment. Keep the upstream tree unchanged.
The portable dav1d decoder and portable libaom are delivered by the Rust
workspace crates `crates/dav1d` and `crates/aom`, and SharpYUV by the core that
WebP and AVIF share (`crates/libsharpyuv-core` at the repository root); the
original C builds remain their independent references (ADRs 0010 to 0019). The
optional engines (libgav1, rav1e, SVT-AV1, full external libyuv, and AVM), their
adapters, and the experimental Mini, Extended PIXI, and AV2 container branches
are outside the port since 2026-12-24 (ADR 0007). So are gain maps, sample
transforms, the encoding of grids, and custom item properties since 2026-12-26
(ADR 0059). The applications of libavif are not ported.

## Semantic mapping

| Concern | Rule |
| --- | --- |
| Layout and ABI | Where C code calls the port (libaom): C representation, C-width types, and original calling conventions. |
| Ownership | Keep original allocation/free pairs and callback ownership. |
| Numbers | Preserve casts, unsigned wrapping, shifts, and floating-point evaluation order. |
| Text | Keep byte strings, NUL termination, and original diagnostics. |
| Errors | Keep error kinds, messages, and early exits; do not unwind across C. |
| Assertions | Preserve upstream debug/release semantics and document translation differences. |
| Features | Record the exact preprocessor configuration used for each translation. |
| Platforms | Validate each platform explicitly; a host build does not prove portability. |

## Completion gates

1. Record exact upstream provenance and verify the untouched snapshot.
2. Build and execute the original configured C baseline, recording test counts.
3. Translate all library code for the selected configuration with no C fallback.
4. Compare the port with the original: libavif with the random comparisons in
   `oracle`, which also builds the original SharpYUV; dav1d in the same way, and
   its kernels with the original checkasm; libaom directly in `oracle` and with
   C programs linked through the original headers.
5. Run these comparisons at the same SIMD level on both sides, on each target.
6. Cover remaining upstream feature configurations and supported platforms.
7. Record sanitizer, fuzzing, and release verification gaps explicitly, as
   GitHub issues.
