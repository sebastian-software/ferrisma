# Keep codec implementations external and port their adapters

Status: Superseded in part (2026-12-24, owner decision; accepted before, finalized 2026-11-26 as a living record)

> **2026-12-24: the optional configurations are removed.** The owner decided to remove the Cargo features `mini`, `extended-pixi`, `libgav1`, `rav1e`, `svt`, `libyuv`, and `avm` from `ferrisma-libavif`, with their adapters, the module variants, and the root configurations that tested them.
>
> - **Problem.** Each feature combination was a complete generated copy of `read.rs`, `write.rs`, and other units: about 193,000 lines next to 59,500 lines for the rest of the library. The sources are maintained by hand now ([ADR 0059](0059-freeze-the-libaom-translation-and-gate-owned-code-on-golden-outputs.md)), so every change to a unit would have to be repeated in up to eight copies.
> - **Evidence.** All seven features were off by default, and no other package in this repository enabled them. The decision not to port the external engines is recorded in [`docs/codec-architecture.md`](../../../../docs/codec-architecture.md).
> - **Alternative.** Merge the copies into one source with `cfg` attributes. It keeps the features, but also the experimental branches and the native dependencies in every later rewrite.
> - **Cost.** The features were published. Code that enables one of them no longer builds with the next version. Code that uses the default features is not affected: the same units compile, and an engine that is not built in still reports `AVIF_RESULT_NO_CODEC_AVAILABLE`.
> - **What stays.** The original C sources of the removed parts, as part of the pinned snapshot, and `reformat_libyuv.rs` with the bundled scalar scaler, which is what upstream compiles without external libyuv. The root validation compares the one remaining configuration and rejects a C reference with any other option.
> - **Review when** libavif makes one of the container branches a default, or an application needs AV2.
>
> The text below describes the state before this date.

Port the libgav1, rav1e, and SVT-AV1 adapter implementations into Rust, preserving
the original codec registration order and feature guards. The codec engines
remain the original external libraries; selecting external libyuv similarly
replaces the bundled scalar fallback exactly as in upstream CMake.

C2Rust cannot translate libyuv's vector typedefs, although libavif only passes
pointers to their containing external constant records. Use a translation-only
header overlay that treats those records as opaque and leaves dependency builds
and the upstream snapshot unchanged. No vector arithmetic is reimplemented or
optimized in Rust.

Canonicalize C2Rust's generated control-flow dispatcher labels so translation
unit identities do not create meaningless module variants. The transformation
renumbers dispatcher assignments and their matching arms without changing edges,
conditions, or source data constants.
