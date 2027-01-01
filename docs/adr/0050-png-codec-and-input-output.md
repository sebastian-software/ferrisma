# ADR-0050: Ferrisma-owned PNG codec (`ferrisma-png`) and `png-read` / `png-write`

- **Status:** Accepted
- **Date:** 2026-12-20
- **Last reviewed:** 2027-01-01
- **Supersedes:** None
- **Related:** [ADR-0010](0010-dual-licensing.md), [ADR-0015](0015-typed-output-color-signals.md), [ADR-0016](0016-working-color-space-and-transform-boundaries.md), [ADR-0018](0018-optional-codec-and-cms-dependencies.md), [ADR-0019](0019-source-side-orientation.md), [ADR-0020](0020-kernel-crate-and-isa-dispatch.md), [ADR-0021](0021-working-precision-policy.md), [ADR-0025](0025-codec-selection-reference-conformance-and-image-scope.md), [ADR-0026](0026-codecs-in-one-repository-and-workspace.md), [ADR-0040](0040-stable-public-contract-and-compatibility-policy.md), [ADR-0042](0042-no-silent-loss-refuse-or-report.md), [ADR-0043](0043-formats-behave-alike.md), [ADR-0044](0044-no-assembly-acceleration-through-rust-intrinsics.md), [ADR-0045](0045-recipe-api.md), [ADR-0047](0047-hdr-pq-hlg-tone-mapping-and-reference-white.md), [Issue #664](https://github.com/sebastian-software/ferrisma/issues/664)

## Context

Ferrisma currently supports still JPEG, WebP, JPEG XL, and AVIF inputs and WebP, JPEG XL, and AVIF outputs. PNG (ISO/IEC 15948, Third Edition 2025) is the most common lossless web, UI, screenshot, transparency, and 16-bit interchange format and is frequently requested as both an input and an output format (Issue #664).

Unlike lossy codecs such as libjpeg-turbo, libwebp, libjxl, and libaom/dav1d — where bit-identical equivalence with a specific reference C/C++ implementation matters because lossy transforms, entropy coding, and deblocking differ across implementations (ADR-0025, ADR-0041) — PNG is a **strictly lossless, compact, finalized standard**:

1. Every conformant PNG decoder produces **bit-identical decoded pixel samples** for any valid PNG file across all five color types (`Grayscale`, `Truecolor`, `Indexed`, `GrayscaleAlpha`, `TruecolorAlpha`), all five bit depths (`1`, `2`, `4`, `8`, `16`), `PLTE`/`tRNS`, all five scanline filters (`None`, `Sub`, `Up`, `Average`, `Paeth`), and Adam7 interlacing.
2. PNG's container format, chunk ordering, CRC-32 validation, scanline filtering, bit packing, and Adam7 interlacing are concise (~2,000–3,000 lines of Rust), while the computationally heavy compression primitives (RFC 1950/1951 zlib/DEFLATE and CRC-32) already have mature, permissive pure-Rust crates (`flate2` + `zlib-rs`, `fdeflate`, `crc32fast`).
3. Ferrisma enforces strict architectural invariants that third-party high-level PNG wrappers do not expose cleanly:
   - Single-pass container and metadata inspection covering both pre-`IDAT` and post-`IDAT` chunks (`eXIf`, `tEXt`/`iTXt`/`zTXt` XMP, unknown ancillary chunks, unknown critical chunks, `acTL` APNG detection) for ADR-0042 ("no silent loss").
   - Strict reader caps before allocation: 16 MiB `iCCP` inflate cap (`CodecFailure::ProfileTooLarge`), 1 MiB on-demand XMP `iTXt` inflate cap under `MemoryBudget` (`Focus::Metadata`), and `max_input_pixels` checked from `IHDR` before decoding.
   - PNG Third Edition (2025) color precedence (`cICP` > `iCCP` > `sRGB` > `gAMA`/`cHRM`), HDR `cICP` + `cLLI` + `mDCV` preservation (ADR-0047), and fail-closed refusal of non-sRGB `gAMA`/`cHRM`-only inputs instead of silently treating them as sRGB.
   - Streaming row-by-row decode (`O(width)` working memory) with mandatory tail CRC and zlib EOF/Adler-32 verification through `IEND` even when only a top crop was requested, plus explicit `MemoryBudget` accounting for Adam7 full-frame buffers.
   - Streaming row-by-row encode (`O(width)` working memory) with incremental `max_output_bytes` enforcement and `core::arch` SIMD scanline filtering/unfiltering via `ferrisma-simd` (ADR-0044).

## Decision

### 1. First-party workspace crate `crates/ferrisma-png`

Implement PNG container parsing, chunk inspection, scanline filtering/unfiltering, Adam7 interlacing, bit packing/unpacking, and streaming encoding/decoding in a new Ferrisma-owned workspace crate **`crates/ferrisma-png`** (`MIT OR Apache-2.0`, `rust-version = "1.99"`, published alongside the engine as an internal crate pinned with `=` in the root `Cargo.toml`, matching `ferrisma-kernels` and the other internal crates in ADR-0040).

The engine crate (`ferrisma`) keeps `#![forbid(unsafe_code)]`. All `core::arch` SIMD scanline filter/unfilter kernels live inside `crates/ferrisma-png` using `ferrisma-simd` checked loads/stores and runtime `CpuFeatures::detect()` (NEON on AArch64; SSE2/SSSE3/AVX2 on x86-64, keeping AVX-512 off by default per ADR-0041/ADR-0044), with `#![deny(unsafe_op_in_unsafe_fn, clippy::undocumented_unsafe_blocks, clippy::multiple_unsafe_ops_per_block)]` and zero inline assembly (`cargo xtask assembly` clean).

### 2. Pure-Rust permissive compression dependencies

`crates/ferrisma-png` delegates RFC 1950/1951 zlib/DEFLATE and ISO 3309 CRC-32 to permissive pure-Rust crates verified against `scripts/audit-licenses.py`:

- `flate2` (`MIT OR Apache-2.0`, `default-features = false, features = ["zlib-rs", "runtime_detection"]`) backed by `zlib-rs` (`Zlib`) for streaming zlib inflate (all PNG decode, bounded `iCCP` and XMP `iTXt` inflate) and standard DEFLATE compression levels `0..=9` (`Fast`, `Balanced`, `Best`, `Level(0..=9)`).
- `fdeflate` (`MIT OR Apache-2.0`, `#![forbid(unsafe_code)]`, transitive dep `simd-adler32` `MIT`) for the `PngCompression::Fastest` encoder preset (single-block PNG-trained Huffman + zero-RLE, 2–5× faster than zlib level 1 for high-throughput lossless PNG output).
- `crc32fast` (`MIT OR Apache-2.0`, 0 `asm!`) for hardware-accelerated PNG chunk CRC-32 verification and emission.

**Assembly transparency note (ADR-0044):** `crates/ferrisma-png`, `fdeflate`, `crc32fast`, and `simd-adler32` contain zero inline assembly. The external dependency `zlib-rs 0.6.9` contains four AArch64 `core::arch::asm!` CRC32 instruction wrappers in `src/crc32/acle.rs` (kept by upstream for MSRV < 1.80 before `core::arch::aarch64::__crc32*` stabilized) and four LoongArch CRC32 wrappers; none are inside Ferrisma's workspace packages (`cargo xtask assembly` scans workspace packages) and PNG does not invoke zlib-rs's gzip CRC-32 path (PNG uses `crc32fast` for chunks and Adler-32 for zlib). Re-evaluate if `zlib-rs` drops those wrappers in a future release or if Ferrisma ever extends ADR-0044 to external crates.

### 3. Cargo features and public surface

- Add optional features `png-read` and `png-write` to `ferrisma` (both enabled by `dep:ferrisma-png`), add both to `cli` and `[package.metadata.docs.rs]` (initially kept out of `default = []`; included in `portable` and `default = ["full"]` since 2026-12-23 per [ADR-0018](0018-optional-codec-and-cms-dependencies.md)).
- Add `ImageFormat::Png`, `OutputFormat::Png`, `OutputSettings::Png(PngOptions)`, `PngOptions`, `PngCompression`, and `PngFilter` following the ADR-0040 `with_*` / getter construction style.
- Enable `pipeline::inspect` for `ImageFormat::Png` alongside JPEG and WebP (header/chunk inspection without pixel decode).
- Extend `Recipe` (`Source::path` `.png`, `OutputFormat::Png`, `EncoderOverrides::with_png`, `Quality::resolve_settings` mapping `Lossless` and lossy quality tiers to lossless `PngOptions` because PNG is strictly lossless — document clearly in rustdoc and ADR-0045).
- Extend the CLI (`src/cli.rs`) with `.png` input/output extensions and format-specific flags (`--png-compression=`, `--png-filter=`, `--png-depth=`), refusing foreign flags before decoding (ADR-0042, ADR-0043).

### 4. Color precedence, HDR, bit depth, and ADR-0042 / ADR-0043 parity

#### Input (`png-read`)

- **Refuse APNG (`acTL`):** Refuse any PNG containing an `acTL` chunk (including single-frame `acTL`) before pixel allocation with `UnsupportedInput` / `RefusalReason::Animation` (`CodecFailure::Animation`), matching WebP, AVIF, and JPEG XL.
- **Unknown critical chunks (uppercase first byte):** Refuse with `UnsupportedInput` / `RefusalReason::UnsupportedEssentialProperty` (`CodecFailure::UnsupportedEssentialProperty(kind)`), matching AVIF unknown essential properties.
- **Unknown ancillary chunks (lowercase first byte):** Walk both pre-`IDAT` and post-`IDAT` chunks and report `Discarded::UnknownContainerData`.
- **Orientation (`eXIf`):** Scan both pre-`IDAT` and post-`IDAT` `eXIf` chunks; parse TIFF IFD0 orientation `1..=8` through `src/codecs/exif.rs` (stripping optional `Exif\0\0` prefix if present, failing closed on invalid orientation `UnsupportedTransform` or malformed TIFF `Malformed`), apply via `OrientedSource`, and report `Discarded::Exif`.
- **Text and XMP (`tEXt`, `iTXt`, `zTXt`):** Inspect keywords without decompressing arbitrary payloads. Classify `iTXt` keyword `XML:com.adobe.xmp` as `Discarded::Xmp` and expose it to `DecodeSource::xmp_packet(&budget)` for `Focus::Metadata` (borrowing uncompressed packets directly; inflating compressed packets on demand up to 1 MiB under `MemoryBudget`). Classify all other `tEXt`/`iTXt`/`zTXt`, plus `pHYs`, `bKGD`, `tIME`, `sBIT`, `hIST`, and `sPLT`, as `Discarded::OtherMetadata`.
- **Color precedence (ISO/IEC 15948:2025 §11.3.3):**
  1. `cICP` (4 bytes): requires `matrix_coefficients == 0` (Identity/RGB) and `full_range` in `{0, 1}` (byte > 1 is `MalformedInput`; narrow range `0` or non-zero matrix is refused as `UnsupportedColor`). Emits `rendered_cicp = Some(cicp)` (normalizing unspecified primaries `2` on grayscale PNG with explicit transfer to sRGB primaries `1`, matching AVIF/JXL gray parity). Supports SDR sRGB `[1,13,0,1]`, Display P3 `[12,13,0,1]`, Linear sRGB `[1,8,0,1]`, and HDR BT.2100 PQ (`16`) / HLG (`18`) with BT.709/P3/BT.2020 D65 primaries under ADR-0047. If `iCCP` is also present alongside `cICP`, `cICP` governs per PNG 3rd Edition and `Discarded::IccProfile` is still reported.
  2. `iCCP` (when no `cICP`): decompress zlib payload under strict `MAX_ICC_BYTES` (16 MiB) cap → `CodecFailure::ProfileTooLarge` on overflow, `MalformedInput` on corrupt zlib or invalid header. Emits `rendered_icc = Some(profile)`, requiring `UseRenderedIcc` and checking gray/RGB profile space match (`IccColorSpaceMismatch`) and embedded `cicp` tag.
  3. `sRGB` (when no `cICP`/`iCCP`): 1-byte rendering intent `0..=3` (otherwise `MalformedInput`). Emits `rendered_cicp = Some([1, 13, 0, 1])`, passing `Strict`, `AssumeSrgbIfMissing`, and `UseRenderedIcc` as `ColorSignal::Cicp` (matching AVIF `nclx` sRGB and JXL enum sRGB).
  4. `gAMA` and/or `cHRM` only (no `cICP`/`iCCP`/`sRGB`): validate chunk lengths (`gAMA` 4 bytes non-zero, `cHRM` 32 bytes), and refuse with `UnsupportedColor` (`UnsupportedColorEncoding` under `Strict`/`AssumeSrgbIfMissing`; `RenderedIccMissing` under `UseRenderedIcc`) — **never** silently treat `gAMA=45455` (power 2.2) or custom chromaticities as untagged sRGB.
  5. Untagged (none of the above): emits `rendered_icc = None, rendered_cicp = None`; refused under `Strict` (`ColorSignalMissing`), accepted under `AssumeSrgbIfMissing` (`AssumedSrgb`).
- **HDR metadata (`cLLI`, `mDCV`):** Parse PNG 3rd Edition `cLLI` (8 bytes, `0.0001` cd/m² units → `HdrContentLightLevel`) and `mDCV` (24 bytes). Report `Discarded::HdrMetadata` whenever dropped by an SDR output or an output container that cannot carry them; preserve `cLLI` across PNG↔AVIF and both `cLLI` and `mDCV` across PNG→PNG under `HdrPolicy::Preserve`.
- **Pixel layouts and bit depths:**
  - `Grayscale` (1/2/4/8-bit → `U8` `Gray`, 16-bit → `F32` `Gray` with `depth = 16`, or `GrayAlpha` when `tRNS` is present; let `src/gray.rs` expand gray to RGB consistently with JPEG/JXL/AVIF).
  - `GrayscaleAlpha` (8-bit → `U8` `GrayAlpha`, 16-bit → `F32` `GrayAlpha` with `depth = 16`).
  - `Truecolor` (8-bit → `U8` `Rgb`, 16-bit → `F32` `Rgb` with `depth = 16`, or `Rgba` when `tRNS` is present).
  - `TruecolorAlpha` (8-bit → `U8` `Rgba`, 16-bit → `F32` `Rgba` with `depth = 16`).
  - `Indexed` (1/2/4/8-bit with `PLTE` and optional `tRNS`): expanded to 8-bit `Rgb` (no `tRNS` or all-255 `tRNS`) or `Rgba` (`tRNS` with alpha < 255), with `depth = 8`. Out-of-bounds palette indices are `MalformedInput`.
  - 1/2/4-bit grayscale samples are linearly scaled to 8-bit (`v * 255 / ((1 << depth) - 1)`), with `tRNS` equality tested against the **raw unscaled** sample value before scaling (below 16 bits, the `tRNS` bits above the sample depth are masked first, ISO/IEC 15948 §11.3.2.1), and `DecoderInfo::depth` recording the original bit depth (`1`, `2`, `4`, `8`, or `16`).
- **Streaming and tail verification:** Non-interlaced PNG streams scanlines in `O(width)` engine-managed memory (`streams_rows() == true`, `DecodeAccess::CodecRegionRequest` with `entropy_rows = Exact(height)` because tail verification validates the full `IDAT` stream and trailing chunk CRCs through `IEND` so truncated or corrupted tails are never silently accepted). Adam7 interlaced PNG charges its full-frame reconstruction buffer to `MemoryBudget` and reports `DecodeAccess::FullFrameFallback` and `known_full_frame_buffers = 1`.

#### Output (`png-write`)

- **Admitted depths:** `8` and `16`. Under `BitDepth::FollowInput`, inputs at `1..=8` bits emit 8-bit PNG and inputs at `9..=16` bits promote losslessly to **16-bit PNG** (preserving 10/12-bit AVIF/JXL precision without `Discarded::PrecisionReduced` and enabling 10/12-bit HDR pass-through to 16-bit HDR PNG). An explicit `BitDepth::Exact(8)` on a deeper SDR input emits 8-bit PNG and reports `Discarded::PrecisionReduced`; `BitDepth::Exact(8)` on an HDR `Preserve` request is refused with `UnsupportedColor` + `RefusalReason::HdrTransfer` (matching AVIF and JPEG XL). Any depth other than 8 or 16 is refused with `InvalidOptions`.
- **Alpha omission:** When the input is known opaque (or all emitted alpha samples are fully opaque when opaque-only), omit alpha (write 3-channel RGB PNG instead of RGBA) — wait: because `PngSink` streams rows directly to DEFLATE without buffering the full frame, it writes RGB when `!may_have_alpha` (opaque input) and RGBA when `may_have_alpha` (transparent-capable input, matching streaming encoder constraints without requiring a full-frame pass).
- **Color signaling:** SDR output writes `sRGB` (rendering intent 1, Relative Colorimetric, matching ADR-0016). HDR `HdrPolicy::Preserve` output (16-bit) writes `cICP` (`[primaries, transfer, 0, 1]`), plus `cLLI` and `mDCV` when carried from input.
- **Native encoder controls (`PngOptions`):**
  - `compression: PngCompression` — `Fastest` (`fdeflate`), `Fast` (`zlib-rs` level 1), `Balanced` (default, `zlib-rs` level 6), `Best` (`zlib-rs` level 9), or `Level(u8)` (`0..=9` via `zlib-rs`).
  - `filter: PngFilter` — `Adaptive` (default, minimum-sum-of-absolute-differences heuristic), `None`, `Sub`, `Up`, `Average`, `Paeth`.
  - `depth: BitDepth` — `FollowInput` (default) or `Exact(8 | 16)`.
- **Streaming sink (`PngSink`):** Encodes scanlines row-by-row directly into chunked `IDAT` frames (32 KiB chunks) in `O(width)` engine-managed memory, enforcing `max_output_bytes` incrementally as compressed bytes are emitted.

## Consequences

- **Positive:**
  - Zero C/C++ build tooling, zero FFI, zero workspace assembly, clean `MIT OR Apache-2.0` + `Zlib` permissive license graph (`scripts/audit-licenses.py` green).
  - Full single-pass ADR-0042 metadata/discard/refusal accuracy, native `MemoryBudget` integration, streaming `O(width)` decode & encode, and full PNG 3rd Edition HDR (`cICP`/`cLLI`/`mDCV`) support.
  - Reusable SIMD filter/unfilter kernels on `ferrisma-simd` and clean foundation for future multi-threaded strip PNG encoding (`Z_SYNC_FLUSH` + `adler32_combine`).
- **Negative / trade-offs:**
  - Ferrisma owns and maintains ~2,500 lines of PNG codec code rather than delegating container parsing to the external `png` crate.
  - Streaming `PngSink` chooses RGB vs RGBA from source alpha capability before the first row arrives (an input with an alpha channel whose pixels happen to all be `255` writes RGBA rather than buffering the full frame to strip alpha; this is documented explicitly in `docs/supported-matrix.md` and `docs/silent-drops-audit-2026-11-15.md`).

## Alternatives considered

1. **Wrap the external `png` crate (`png 0.18`, `MIT OR Apache-2.0`):** Fast to wire up, but requires a separate pre-pass chunk scanner for ADR-0042 (post-`IDAT` `eXIf`, unknown critical vs ancillary chunks, 16 MiB `iCCP` cap, on-demand XMP `iTXt`), lacks native `MemoryBudget` hooks for Adam7, does not expose `cLLI`/`mDCV` or `fdeflate`/`zlib-rs` control on one streaming sink, and puts external crate releases on the critical path of Ferrisma's safety/memory contract. Still used as a **dev-dependency differential oracle** to verify bit-identical decode/encode conformance!
2. **Port C `libpng` or `libspng` into `codecs/`:** `libpng` is ~50k LoC of legacy C with `setjmp`/`longjmp` error handling, progressive APIs, and color transforms Ferrisma forbids; `libspng` is smaller (~4.5k LoC C) but offers no conformance advantage over a clean Rust implementation because PNG is strictly lossless.
3. **Use `miniz_oxide` instead of `zlib-rs`:** `#![forbid(unsafe_code)]` with zero `asm!`, but measurably slower than `zlib-rs` on DEFLATE levels 4–9 and inflate. Because `flate2` abstracts the backend cleanly, switching or feature-gating `miniz_oxide` later remains trivial.

## Validation

- Differential conformance suite in `crates/ferrisma-png/tests/` cross-checking `ferrisma-png` against the independent `png` 0.18 crate across every color type (0, 2, 3, 4, 6), every bit depth (1, 2, 4, 8, 16), `PLTE`/`tRNS`, Adam7 interlacing, all 5 filter types, odd/prime dimensions, 16-bit HDR, and corrupted/truncated/oversized/zip-bomb inputs.
- Fuzz targets `png_decode` (random comparison with the `png` crate) and `transcode_png` ([fuzzing](../fuzzing.md#png-lanes)).
- Scalar vs SIMD (`NEON` on AArch64, `SSE2`/`SSSE3`/`AVX2` on x86-64) bit-identical unit tests for every scanline filter and unfilter kernel.
- Engine parity tests in `tests/format_parity.rs`, `tests/supported_matrix.rs`, `tests/silent_drops.rs`, `tests/discarded_report.rs`, `tests/hdr_tone_mapping.rs`, `tests/recipe.rs`, and `tests/png_codec.rs`.
- Reproducible decode/encode throughput benchmark (`cargo test --release -p ferrisma-png --test conformance bench_png_decode_and_encode_vs_png_crate -- --ignored --nocapture`) recorded on macOS AArch64 (Apple Silicon, NEON, 2026-12-20, best of 5 runs):
  - **3.15 MP RGB8 photo-like (2048×1536, 3ch):**
    - Encode: `ferrisma-png Fastest` 18.88 ms (6,035,425 B) vs `png 0.18 Fast` 15.57 ms (6,033,204 B); `ferrisma-png Balanced` **126.94 ms** (3,370,140 B) vs `png 0.18 Balanced` 128.80 ms (3,368,904 B); `ferrisma-png Best` 308.12 ms (3,317,394 B) vs `png 0.18 High` 307.44 ms (3,316,169 B).
    - Decode (including full container `parse_metadata` + tail CRC/Adler-32 validation + `O(width)` streaming): `ferrisma-png` 16.91 ms vs `png 0.18` 13.16 ms (0.78×).
  - **1080p RGBA8 UI/graphic (1920×1080, 4ch):**
    - Encode: `ferrisma-png Fastest` 2.83 ms (43,389 B) vs `png 0.18 Fast` 1.61 ms (43,364 B); `ferrisma-png Balanced` 5.14 ms (11,129 B) vs `png 0.18 Balanced` 3.66 ms (11,117 B); `ferrisma-png Best` 20.92 ms (10,475 B) vs `png 0.18 High` 19.75 ms (10,462 B).
    - Decode: `ferrisma-png` 1.38 ms vs `png 0.18` 0.88 ms (0.64×).

## Review when

- Multi-threaded strip PNG encoding (`Z_SYNC_FLUSH` + `adler32_combine`) is evaluated for high-MP PNG output throughput.
- `zlib-rs` removes its MSRV < 1.80 AArch64 `asm!` CRC32 wrappers or Ferrisma extends ADR-0044 checks to external dependencies.
- Users request lossy palette quantization (PNG8 / `libimagequant`-style) or metadata preservation (EXIF/XMP pass-through).

## Amendment log

- 2026-12-20 — Accepted initial decision for Ferrisma-owned `crates/ferrisma-png` and `png-read` / `png-write` engine integration (Issue #664).
- 2026-12-23 — Included `png-read` and `png-write` in the new `portable` and `default = ["full"]` Cargo feature bundles ([ADR-0018](0018-optional-codec-and-cms-dependencies.md)).
- 2027-01-01 — PNG input is fuzzed (Issue #857). `parse_metadata` now masks the bits of a gray or truecolor `tRNS` value above the sample depth. Before, such a value matched no pixel, so the color it names stayed opaque.
