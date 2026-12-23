# ADR-0053: Opt-in still JPEG output (`jpeg-write`) via Ferrisma-owned `ferrisma-jpeg-enc`

- **Status:** Accepted
- **Date:** 2026-12-21
- **Last reviewed:** 2026-12-23
- **Supersedes:** None (records a scoped exception to [ADR-0025](0025-codec-selection-reference-conformance-and-image-scope.md) Rule 1 and amends [ADR-0018](0018-optional-codec-and-cms-dependencies.md) JPEG input-only posture for opt-in legacy compatibility output)
- **Related:** [ADR-0010](0010-dual-licensing.md), [ADR-0015](0015-typed-output-color-signals.md), [ADR-0016](0016-working-color-space-and-transform-boundaries.md), [ADR-0018](0018-optional-codec-and-cms-dependencies.md), [ADR-0020](0020-kernel-crate-and-isa-dispatch.md), [ADR-0021](0021-working-precision-policy.md), [ADR-0025](0025-codec-selection-reference-conformance-and-image-scope.md), [ADR-0040](0040-stable-public-contract-and-compatibility-policy.md), [ADR-0041](0041-v1-quality-gate-equivalence-with-the-ported-original.md), [ADR-0042](0042-no-silent-loss-refuse-or-report.md), [ADR-0043](0043-formats-behave-alike.md), [ADR-0044](0044-no-assembly-acceleration-through-rust-intrinsics.md), [ADR-0045](0045-recipe-api.md), [ADR-0047](0047-hdr-pq-hlg-tone-mapping-and-reference-white.md), [ADR-0050](0050-png-codec-and-input-output.md), [ADR-0052](0052-selective-metadata-preservation.md), [Issue #667](https://github.com/sebastian-software/ferrisma/issues/667)

## Context

Ferrisma prioritizes modern web delivery formats (`OutputFormat::Avif` default, `WebP`, `JpegXl`, and lossless `Png`) and previously treated JPEG as input-only (`jpeg-read`, ADR-0018). However, certain downstream targets — HTML email clients, `og:image` social scrapers, PDF generators, and legacy CMS pipelines — still require JPEG output as a fallback "super-compatibility" format (Issue #667).

JPEG writing is explicitly secondary to JPEG reading and must **never** become a default output format or distort Ferrisma's architecture, license boundary, or maintenance budget.

An in-repo audit of candidate encoder paths established:

1. **`codecs/libjpeg-turbo-rs` (`ferrisma-libjpeg-turbo`, 47,916 LOC, `IJG AND Zlib`):** Contains **0 LOC** of encoder code. All 25 upstream encoder C files (`14,548 LOC` portable C) and all 17 encoder SIMD hooks are excluded in `tools/units.json`, `j_common_ptr` is bound directly to `jpeg_decompress_struct`, and porting the encoder would require ~20,000–25,000 LOC of Rust including rewriting `6,685 LOC` of x86-64 NASM assembly to `core::arch` intrinsics (ADR-0044) and `2,810 LOC` of NEON intrinsics, plus a new C oracle harness and `docs/license-audit.md` source-hash re-binding — disproportionate effort for a secondary fallback format.
2. **`google/jpegli`:** Not present in `codecs/libjxl-rs` (lives in a separate C++ + Highway repository); porting ~25–35k+ LOC of C++ and maintaining a fifth C++ oracle is prohibitive for a low-priority legacy output.
3. **External Rust crates & C FFI wrappers:**
   - `zenjpeg` and legacy `jpegli-rs` are `AGPL-3.0-only` (hard-blocked by `scripts/audit-licenses.py` and ADR-0018 Rule 4).
   - `mozjpeg-sys`, `turbojpeg-sys`, and `Szpadel/jpegli-rs` require C/C++/CMake/NASM assembly and FFI (violating ADR-0044 and Ferrisma's pure-Rust cross-platform targets including Linux musl and Windows MSVC).
   - `jpeg-encoder 0.7.1` carries an `IJG` license (`REVIEW`), has no ARM64 NEON SIMD, and exposes no ICC/EXIF/XMP marker APIs.
   - `mozjpeg-rs 0.10.0` (`BSD-3-Clause`) conflicts with ADR-0018 Rule 2 (zero third-party runtime codecs), pulls in the `archmage` proc-macro stack, lacks native `MemoryBudget` reservation, and notes unreviewed AI-assisted code in its README.

## Decision

### 1. First-party pure-Rust crate `crates/ferrisma-jpeg-enc`

Implement a clean-room, Ferrisma-owned pure-Rust ITU-T.81 / JFIF 1.01 still JPEG encoder in **`crates/ferrisma-jpeg-enc`** (`MIT OR Apache-2.0`, `rust-version = "1.99"`, sole runtime dependency `ferrisma-simd`, published alongside `ferrisma` as an internal crate pinned with `=` in the root `Cargo.toml`, matching `ferrisma-png` in ADR-0050):

- **Scoped exception to ADR-0025 Rule 1 / ADR-0041:** Because JPEG output is an opt-in legacy compatibility fallback (never the default format) and standard ITU-T.81 baseline/progressive DCT encoding is compact (~1,500–2,000 LOC), Ferrisma owns a clean-room pure-Rust encoder rather than porting ~20–25k LOC of `libjpeg-turbo` encoder C and NASM. Correctness and quality are verified via differential round-trip decoding through `ferrisma-libjpeg-turbo` (bit-identical to C `libjpeg-turbo 3.2.1`), exact `f64` ITU-T.81 §A.3.3 DCT reference checks, scalar-vs-SIMD bit-identity across AArch64 NEON and x86-64 SSE2/AVX2, and reproducible throughput/PSNR benchmarks.
- **Zero assembly (`ADR-0044`) and strict `unsafe` isolation:** The root engine keeps `#![forbid(unsafe_code)]`. `crates/ferrisma-jpeg-enc` denies `unsafe_code` across the crate root and allows `unsafe` only inside `src/simd.rs` for runtime-dispatched `core::arch` kernels (`NEON` on AArch64; `SSE2`/`AVX2` on x86-64 via `ferrisma-simd` checked loads/stores; AVX-512 stays off), bit-identical to the scalar reference and `cargo xtask assembly` clean.
- **MCU-strip intake and budgeted memory:** `StreamingEncoder` ingests scanlines one MCU strip at a time (`8` rows for `4:4:4`/`4:2:2`, `16` rows for `4:2:0`), converts each completed strip immediately into quantized `i16` DCT blocks, and discards the strip without materializing a full-frame RGB/RGBA pixel buffer. `JpegSink` reserves the exact quantized block planes plus MCU strip scratch upfront from `MemoryBudget` (`opaque_encoder_memory = false`).
- **2-pass optimal Huffman in Baseline and Progressive modes:** Supports `Baseline` (`SOF0`, default for maximum compatibility with legacy email/PDF/embedded decoders) and `Progressive` (`SOF2`, standard 10-scan universal script), both using ITU-T.81 Annex K.2 16-bit-limited 2-pass optimal canonical Huffman tables. Both modes encode identical quantized DCT blocks and decode to identical pixels in `libjpeg-turbo`.

### 2. Cargo feature, non-default posture, and public API

- Add Cargo feature `jpeg-write = ["dep:ferrisma-jpeg-enc"]` (initially off in `default = []`; included in `portable`, `default = ["full"]`, `cli`, and `[package.metadata.docs.rs]` since 2026-12-23 per [ADR-0018](0018-optional-codec-and-cms-dependencies.md)).
- Keep `OutputFormat::Avif` as `#[default]`; `Recipe` never chooses `OutputFormat::Jpeg` unless the caller explicitly lists it.
- Add `OutputFormat::Jpeg`, `OutputSettings::Jpeg(JpegOptions)`, `JpegOptions` (IJG quality `1..=100`, default `85`; `ChromaSubsampling`, default `Yuv420`; `JpegScanMode`, default `Baseline`), `EncoderOverrides::with_jpeg` / `jpeg`, and CLI `.jpg`/`.jpeg` output support with `--jpeg-quality=`, `--jpeg-chroma=420|422|444`, `--jpeg-baseline`, and `--jpeg-progressive` (mutually exclusive; foreign flags refused before decoding per ADR-0043 D4).

### 3. Output semantics and ADR-0042 / ADR-0043 / ADR-0052 parity

- **No silent alpha loss (`RefusalReason::UnsupportedOutputAlpha`):** JPEG has no alpha channel. If any emitted pixel has `alpha < 255`, `JpegSink` fails closed with `ProcessingErrorKind::UnsupportedInput` and `RefusalReason::UnsupportedOutputAlpha` (CLI `unsupported-output-alpha`) — never silently compositing transparency onto black or white. Inputs whose alpha channel is fully opaque (`alpha == 255` everywhere) encode cleanly with no alpha loss.
- **Strictly 8-bit SDR sRGB:**
  - Deeper SDR inputs (10/12/16-bit) quantize to 8-bit and report `Discarded::PrecisionReduced`.
  - `HdrPolicy::Preserve` on HDR inputs is refused with `ProcessingErrorKind::UnsupportedColor` + `RefusalReason::HdrTransfer` (matching WebP). `HdrPolicy::ToneMapToSdr` tone-maps to SDR sRGB and writes 8-bit JPEG with `Discarded::HdrDynamicRange`.
  - In `Recipe`, `Quality::Lossless` targeting `OutputFormat::Jpeg` (without an explicit `EncoderOverrides::with_jpeg`) is refused by `Recipe::validate` with `ProcessingErrorKind::InvalidOptions` before decoding (ADR-0042: never silently emit lossy JPEG when lossless was requested).
- **Color and metadata markers:**
  - Always emits `APP0` JFIF 1.01 (1:1 aspect ratio, zero `OtherMetadata` discard on round-trip) and chunked `APP2` `ICC_PROFILE\0` carrying Ferrisma's audited `assets/icc/sRGB2014.icc` (matching `webp-write`).
  - Integrates with [ADR-0052](0052-selective-metadata-preservation.md) (`MetadataPolicy::DropAll` default, `RightsOnly`, `KeepSafe`): writes sanitized EXIF into `APP1` (`Exif\0\0`, ≤65,527 B) and sanitized XMP into `APP1` (`http://ns.adobe.com/xap/1.0/\0`, ≤65,502 B). If a sanitized payload exceeds JPEG's 64 KiB `APP1` segment ceiling, it is omitted and accurately reported in `Discarded::{Exif,Xmp}` with `preserved_metadata.{exif,xmp} == false` (zero silent loss).
- **Incremental `max_output_bytes` and single-threaded encoding:** Enforces `max_output_bytes` incrementally while writing markers and entropy scans (`OutputLimitExceeded`), and caps `encoder_threads` to `1` (reported in `ProcessingReport::encoder_threads`).

## Consequences

- **Positive:**
  - Zero external runtime dependencies (`MIT OR Apache-2.0`, `scripts/audit-licenses.py` green, no new `IJG` review burden), zero workspace assembly, full cross-platform support (macOS ARM64, GNU Linux x86-64/ARM64, Linux musl x86-64/ARM64, Windows x86-64 MSVC).
  - Compact, maintainable codebase (~1,800 LOC vs ~20–25k LOC for a `libjpeg-turbo` encoder port) with upfront `MemoryBudget` reservation, exact alpha refusal, and native ADR-0052 EXIF/XMP support.
  - Leaves room for optional future quality improvements (e.g., overshoot deringing or trellis quantization) without breaking an upstream bit-identity pin.
- **Negative / trade-offs:**
  - Does not match C `libjpeg-turbo` `cjpeg` byte-for-byte (clean-room encoder under a scoped ADR-0025 exception).
  - Phase 1 uses standard ITU-T.81 Annex K quantization tables with 2-pass optimal Huffman coding, without trellis quantization or overshoot deringing.
  - JPEG `APP1` segments cap single-segment EXIF at 65,527 B and standard XMP at 65,502 B (sanitized metadata larger than those ceilings cannot fit in standard single-segment `APP1` and is reported as discarded).

## Alternatives considered

1. **Port `libjpeg-turbo 3.2.1`'s encoder into `codecs/libjpeg-turbo-rs`:** Achieves ADR-0041 C-oracle bit-identity, but requires ~20–25k LOC of Rust, refactoring `j_common_ptr`, rewriting 6.7k LOC of x86-64 NASM, and maintaining a new C oracle harness + `IJG` audit hash for a secondary legacy output.
2. **Port `google/jpegli`:** Best JPEG compression efficiency, but ~25–35k+ LOC of C++ + Highway in a separate upstream repo is disproportionate for a fallback format.
3. **Depend on external crates (`mozjpeg-rs`, `jpeg-encoder`, `zenjpeg`) or C FFI (`mozjpeg-sys`, `turbojpeg-sys`):** Disqualified by license policy (`AGPL-3.0`), ADR-0044 (no C/NASM assembly), ADR-0018 Rule 2 (zero third-party runtime codecs), missing NEON/metadata APIs, or unreviewed third-party code.

## Validation

- Crate conformance suite (`crates/ferrisma-jpeg-enc/tests/conformance.rs` and `src/simd.rs`):
  - Exact `f64` ITU-T.81 §A.3.3 2D DCT accuracy check (`<= 1.2` across 200 extreme/random blocks) and 0-diff bit-identity across Scalar, AArch64 NEON, x86-64 SSE2, and x86-64 AVX2 (verified natively on Apple Silicon and under Rosetta 2 with `ROSETTA_ADVERTISE_AVX=1`).
  - Baseline (`SOF0`) and Progressive (`SOF2`) differential round-trip decode via `ferrisma-libjpeg-turbo` across odd/even dimensions (`1×1` through `65×49`), all three subsampling modes (`4:2:0`, `4:2:2`, `4:4:4`), and qualities `10, 50, 85, 100` (identical reconstructed pixels between Baseline and Progressive).
  - Multi-chunk `APP2` ICC (`70,000` B), `APP1` EXIF/XMP, `AlphaNotSupported`, `OutputLimit`, and `InvalidOptions` validation.
- Engine parity suite (`tests/jpeg_write.rs`, `src/refusal_reason_tests.rs`, `src/codecs/mod.rs`, `src/cli.rs`):
  - End-to-end JPEG round-trip (`sRGB2014.icc`, zero unexpected `OtherMetadata` discards), Baseline vs Progressive, `Yuv420`/`Yuv422`/`Yuv444`, alpha refusal (`RefusalReason::UnsupportedOutputAlpha`) vs opaque RGBA acceptance, HDR `Preserve` refusal (`HdrTransfer`) vs `ToneMapToSdr`, 16-bit SDR `PrecisionReduced`, ADR-0052 `KeepSafe`/`RightsOnly` EXIF/XMP round-trip, `Recipe` `Quality::Lossless` refusal & overrides & canonical hash stability, `MemoryBudget` & `max_output_bytes`, and CLI flags/refusals.
- Reproducible release throughput benchmark (`cargo test --release -p ferrisma-jpeg-enc --test conformance bench_jpeg_encode_throughput -- --ignored --nocapture`) recorded on macOS AArch64 (Apple Silicon, NEON, 2026-12-21, best of 5 runs, 3.15 MP 2048×1536 smooth gradient):
  - `baseline-420-q85`: **17.09 ms** (58,002 B)
  - `progressive-420-q85`: **60.31 ms** (64,615 B)
  - `baseline-444-q85`: **29.58 ms** (84,162 B)
- SSIMULACRA 2 `Recipe` quality calibration (`python3 scripts/calibrate-quality.py --jpeg-only`, [record](../benchmarks/quality-calibration-jpeg-2026-12-22.md), 612 encodes across the 9-image 5-class corpus and 1×/2×/3× densities): calibrated `Low` (`43 / 18 / 13`, `4:2:0`), `Medium` (`71 / 33 / 24`, `4:2:0`), and `High` (`87 / 52 / 34`, `4:4:4`), cutting high-DPI JPEG bytes by **33–57%** at equal displayed SSIMULACRA 2.

## Review when

- Users request MozJPEG-style overshoot deringing or trellis quantization for smaller fallback JPEG files.
- Display P3 JPEG output requires an audited permissive Display P3 ICC asset in `assets/icc/`.
- Multi-threaded MCU-strip DCT/color conversion is evaluated for high-MP JPEG output batches.

## Amendment log

- 2026-12-21 — Accepted initial decision for Ferrisma-owned `crates/ferrisma-jpeg-enc` and opt-in `jpeg-write` engine integration (Issue #667).
- 2026-12-22 — Completed SSIMULACRA 2 calibration for `Recipe` JPEG `Quality` tiers and densities ([record](../benchmarks/quality-calibration-jpeg-2026-12-22.md)), replacing the provisional JPEG table in `src/recipe/mod.rs`.
- 2026-12-23 — Included `jpeg-write` in the new `portable` and `default = ["full"]` Cargo feature bundles ([ADR-0018](0018-optional-codec-and-cms-dependencies.md)). `OutputFormat::Avif` remains the default output format and `Recipe` never selects JPEG output unless explicitly requested.
