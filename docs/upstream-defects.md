# Upstream Defect Register

*Status: living register. Last verified against `main` at `fbfa026e` (2026-12-09). Consolidates triaged external upstream-report candidates from GitHub issues [#80](https://github.com/sebastian-software/ferrisma/issues/80), [#84](https://github.com/sebastian-software/ferrisma/issues/84), [#87](https://github.com/sebastian-software/ferrisma/issues/87), and [#213](https://github.com/sebastian-software/ferrisma/issues/213), plus the `moxcms 0.9.2` transform-validation gap mitigated in PR #446.*

## Purpose and Policy

During codec porting, oracle verification, and color-management hardening, Ferrisma occasionally uncovers defects or undefined behavior in external upstream projects (`libwebp`, `jxl-oxide`/`jxl-image`/`jxl-color`, `moxcms`). When a defect is already cleanly mitigated, isolated, or governed by an accepted ADR inside Ferrisma:

- **Do not keep an open Ferrisma backlog ticket solely to remind maintainers to file an external report.** Open tickets that require no repository change accumulate as stale backlog items.
- **Record the defect in this living register** with its exact pinned upstream version, file and line citations, minimal reproducer, Ferrisma mitigation and regression tests, and a ready-to-file upstream summary.
- **Re-verify when upgrading a pinned upstream version or crate.** Update the verification status and date here when an upstream release fixes a defect or changes its behavior (as `moxcms 0.9.2` did for Display P3 primaries and `A2B0` fallback).

## Triage Summary

| ID | Upstream Project & Pinned Version | Ferrisma Issue | Status at Pinned Version (`fbfa026e`) | Ferrisma Runtime Exposure | Mitigation / Policy |
| --- | --- | --- | --- | --- | --- |
| [WEBP-1](#webp-1-neon-rescaler-export-rows-not-bit-exact-with-c-functions) | `libwebp v1.6.0` (`4fa21912`) | [#80](https://github.com/sebastian-software/ferrisma/issues/80) | Present (unchanged) | `ferrisma-libwebp` AArch64 NEON build (matches upstream SIMD by design) | Follows upstream NEON/scalar split per [ADR-0041](adr/0041-v1-quality-gate-equivalence-with-the-ported-original.md) D4 |
| [WEBP-2](#webp-2-demuxer-addframe-guard-against-frames-after-an-incomplete-frame-never-fires) | `libwebp v1.6.0` (`4fa21912`) | [#84](https://github.com/sebastian-software/ferrisma/issues/84) | Present (dead code; caught later) | None (same caller-visible rejection) | Port mirrors C behavior (`add_frame`); `is_valid_extended_format` rejects invalid sequences |
| [WEBP-3](#webp-3-chunkemit-calls-memcpy-with-a-null-source-for-a-copied-empty-chunk) | `libwebp v1.6.0` (`4fa21912`) | [#87](https://github.com/sebastian-software/ferrisma/issues/87) | Present (C UB under glibc UBSan) | None in Rust port (`copy_from_slice` on empty slice) | Safe slice copy in `chunk_emit`; excluded from C oracle comparison |
| [JXL-1](#jxl-1-jxl-image-enumcolourencodingcicp-ignores-white-point) | `jxl-oxide 0.12.6` / `jxl-image 0.13.0` | [#213](https://github.com/sebastian-software/ferrisma/issues/213) | Present | None (`jxl-oxide` is test-only since 2026-11-15) | Runtime uses `ferrisma-libjxl` (`src/codecs/jxl.rs::h273`) |
| [JXL-2](#jxl-2-jxl-color-icc-synthesis-panics-or-divides-by-zero) | `jxl-color 0.11.0` | [#213](https://github.com/sebastian-software/ferrisma/issues/213) | Present | None (`jxl-color` is test-only via `jxl-oxide`) | Runtime uses `ferrisma-libjxl` with controlled error mapping |
| [JXL-3](#jxl-3-jxl-image-signed-overflow-on-31-bit-integer-samples) | `jxl-image 0.13.0` | [#213](https://github.com/sebastian-software/ferrisma/issues/213) | Present (debug / overflow-checked builds) | None (`jxl-image` is test-only via `jxl-oxide`) | Runtime uses `ferrisma-libjxl`, which decodes `modular-rgb31.jxl` cleanly |
| [CMS-1](#cms-1-moxcms-new_display_p3-writes-miscoded-cicp-tag) | `moxcms 0.9.2` | [#213](https://github.com/sebastian-software/ferrisma/issues/213) | Partially fixed in `0.9.2` (primaries `11 -> 12`, matrix/range still `[1, 0]`) | Mitigated in `icc` feature | `check_cicp_beside` ignores non-RGB/limited-range `cicp` tags except HDR transfers |
| [CMS-2](#cms-2-moxcms-parser-ignores-icc-header-declared-size) | `moxcms 0.9.2` | [#213](https://github.com/sebastian-software/ferrisma/issues/213) | Present (unchanged in `0.9.2`) | Mitigated in `icc` feature | `IccHeader::inspect` validates declared size before `ColorProfile::new_from_slice` |
| [CMS-3](#cms-3-moxcms-3-channel-lut-transform-skips-profile-class-and-pcs-validation) | `moxcms 0.9.2` | PR #446 | Exposed in `0.9.2` (`A2B0` fallback) | Mitigated in `icc` feature | `build_moxcms_transform` enforces allowed `ProfileClass` and XYZ/Lab PCS fail-closed |

---

## `libwebp v1.6.0`

Pinned revision: `4fa21912338357f89e4fd51cf2368325b59e9bd9` (tag `v1.6.0`), recorded in [codecs/libwebp-rs/upstream.json](../codecs/libwebp-rs/upstream.json).

### WEBP-1: NEON rescaler export rows not bit-exact with C functions

- **Tracking issue:** [#80](https://github.com/sebastian-software/ferrisma/issues/80)
- **Upstream version:** `libwebp v1.6.0` (`4fa21912338357f89e4fd51cf2368325b59e9bd9`)
- **Verification status on `main` (`fbfa026e`):** Present and unchanged in pinned `libwebp v1.6.0`. Note that the original issue description's "What the port does" section was superseded on 2026-11-13 (commit `fc7b932e`, [ADR-0041](adr/0041-v1-quality-gate-equivalence-with-the-ported-original.md) D4): the port's AArch64 SIMD build now selects upstream's NEON export rows so it stays bit-identical to upstream's NEON build.
- **Exact file and line:**
  - Upstream C (NEON): `libwebp` `src/dsp/rescaler_neon.c:37-46` (`MAKE_HALF_CST`, `MULT_FIX`, `MULT_FIX_FLOOR`), `63-115` (`RescalerExportRowExpand_NEON`), `117-171` (`RescalerExportRowShrink_NEON`), `183-186` (`WebPRescalerDspInitNEON`).
  - Upstream C (scalar reference): `libwebp` `src/dsp/rescaler.c:25-27` (`ROUNDER`, `MULT_FIX`, `MULT_FIX_FLOOR`).
  - Upstream C (SSE2 comparison): `libwebp` `src/dsp/rescaler_sse2.c:157-207` (uses `_mm_mul_epu32`, which preserves full 32×32→64-bit products and stays bit-exact with C).
  - Ferrisma port: [codecs/libwebp-rs/src/dsp/rescaler_neon.rs](../codecs/libwebp-rs/src/dsp/rescaler_neon.rs) (lines 36–48 doc comment, lines 163–188 `make_half_cst`/`mult_fix`/`mult_fix_floor`, lines 203–334 export functions) and dispatch in [codecs/libwebp-rs/src/dsp/rescaler.rs](../codecs/libwebp-rs/src/dsp/rescaler.rs) (lines 273–320).
- **Minimal reproducer and root cause:**
  - For `WEBP_RESCALER_RFIX == 32`, `rescaler_neon.c` computes `MAKE_HALF_CST(C) = vdupq_n_s32((int32_t)((C) >> 1))` and multiplies with `vqrdmulhq_s32` (`MULT_FIX`) and `vqdmulhq_s32` (`MULT_FIX_FLOOR`). Shifting the scale right by 1 drops its least-significant bit and alters rounding relative to the 64-bit `((uint64_t)(x) * (y) + ROUNDER) >> 32` arithmetic in `rescaler.c` (and relative to the scalar tail loop inside `rescaler_neon.c` itself).
  - Measured during WP20 across 600 random size pairs (widths 1–300, heights 1–80, 1–4 channels) through the `wp4/rescaler` probe against upstream `libwebp` built with `WEBP_ENABLE_SIMD=ON` on macOS ARM64: 6 pairs differ from the C functions by `-1` on 1–2 bytes.
  - Whole-pipeline reproducer: scaled decode of `vp80-05-sharpness-1443.webp` (from `libwebp-test-data`) to `640x48` produces different output bytes between upstream `dwebp` with NEON enabled versus `dwebp -noasm`. Upstream's `test_dwebp.sh` and `test_cwebp.sh` do not test scaling, so upstream CI does not surface the divergence.
- **Ferrisma mitigation and regression tests:**
  - Governed by [ADR-0041](adr/0041-v1-quality-gate-equivalence-with-the-ported-original.md) D4 and [codecs/libwebp-rs/docs/adr/0008-simd-modules.md](../codecs/libwebp-rs/docs/adr/0008-simd-modules.md) (lines 184–205): the AArch64 SIMD build matches upstream's NEON build (`rescaler_neon.rs`), while the scalar build (`--no-default-features`) matches upstream's scalar C build (`rescaler.rs`).
  - Guarded by `rescaler_matches_the_c_functions` in [codecs/libwebp-rs/tests/wp4_rescaler.rs](../codecs/libwebp-rs/tests/wp4_rescaler.rs), plus scaled decode/encode differential oracle suites in [codecs/libwebp-rs/tests/wp12_decode.rs](../codecs/libwebp-rs/tests/wp12_decode.rs) and [codecs/libwebp-rs/tests/wp16_decode.rs](../codecs/libwebp-rs/tests/wp16_decode.rs).
- **Ready-to-file upstream summary:**
  > In `libwebp v1.6.0`, `RescalerExportRowExpand_NEON` and `RescalerExportRowShrink_NEON` (`src/dsp/rescaler_neon.c:38-43`) compute `MAKE_HALF_CST(C)` as `(int32_t)((C) >> 1)` and multiply via `vqrdmulhq_s32`/`vqdmulhq_s32`. Dropping the LSB of the 32-bit scale causes outputs to differ by `-1` from `WebPRescalerExportRowExpand_C`/`WebPRescalerExportRowShrink_C` (and from the scalar tail loop in `rescaler_neon.c` and the exact `_mm_mul_epu32` SSE2 path in `rescaler_sse2.c`). Reproducible end-to-end by decoding `vp80-05-sharpness-1443.webp` scaled to `640x48` with default NEON versus `-noasm`. Clarify whether this 1-LSB approximation is intentional for `WEBP_RESCALER_RFIX == 32` or switch the NEON path to full 32×32→64 widening multiplies (`vmull_u32` + `vrshrn_n_u64`).

### WEBP-2: Demuxer `AddFrame` guard against frames after an incomplete frame never fires

- **Tracking issue:** [#84](https://github.com/sebastian-software/ferrisma/issues/84)
- **Upstream version:** `libwebp v1.6.0` (`4fa21912338357f89e4fd51cf2368325b59e9bd9`)
- **Verification status on `main` (`fbfa026e`):** Present and unchanged in pinned `libwebp v1.6.0`.
- **Exact file and line:**
  - Upstream C: `libwebp` `src/demux/demux.c:188-196` (`AddFrame`), initialized at `src/demux/demux.c:668` (`dmux->frames_tail = &dmux->frames`); later validation check at `src/demux/demux.c:607-647` (`IsValidExtendedFormat`, line 646 `if (f->next != NULL) return 0;`).
  - Ferrisma port: [codecs/libwebp-rs/src/demux/demux.rs](../codecs/libwebp-rs/src/demux/demux.rs) (lines 44–54 deviation note 1, lines 680–691 `add_frame`).
- **Minimal reproducer and root cause:**
  - `AddFrame` initializes `const Frame* const last_frame = *dmux->frames_tail;` and checks `if (last_frame != NULL && !last_frame->complete) return 0;` (`demux.c:189-190`).
  - Immediately after linking a frame, however, `AddFrame` sets `frame->next = NULL; dmux->frames_tail = &frame->next;` (`demux.c:193-194`). Therefore, on every subsequent call, `*dmux->frames_tail` dereferences the `next` field of the tail frame, which is always `NULL`. The guard is unreachable dead code and `AddFrame` appends unconditionally.
  - Reproducer: an extended animated WebP (`VP8X` + `ANIM`) containing an incomplete `ANMF` chunk (for example, an `ALPH` sub-chunk without a following `VP8 `/`VP8L` bitstream) followed by a second valid `ANMF` chunk. `ParseAnimationFrame` calls `AddFrame`, which succeeds instead of rejecting immediately; the file is only rejected later when `IsValidExtendedFormat` checks `if (f->next != NULL) return 0;` (`demux.c:646`). Caller-visible rejection is preserved, but the `AddFrame` guard is dead code.
- **Ferrisma mitigation and regression tests:**
  - To preserve exact parity with upstream C's parser state transitions, `WebPDemuxer::add_frame` ([codecs/libwebp-rs/src/demux/demux.rs](../codecs/libwebp-rs/src/demux/demux.rs), lines 680–691) appends unconditionally and documents the upstream dead guard, relying on `is_valid_extended_format` to reject the file identically to C.
  - Guarded by `animations_match_the_c_demuxer` in [codecs/libwebp-rs/tests/wp8_demux.rs](../codecs/libwebp-rs/tests/wp8_demux.rs) (lines 248–263 construct an `ALPH`-only incomplete `ANMF` followed by a `VP8 ` `ANMF` and verify exact parity against the C demuxer).
- **Ready-to-file upstream summary:**
  > In `libwebp v1.6.0` (`src/demux/demux.c:188-196`), `AddFrame` checks `const Frame* const last_frame = *dmux->frames_tail; if (last_frame != NULL && !last_frame->complete) return 0;`. Because `frames_tail` always points to `&frame->next` of the last inserted frame (which `AddFrame` sets to `NULL` on line 193), `*dmux->frames_tail` is always `NULL` and the guard never fires. An incomplete `ANMF` (e.g., `ALPH` without `VP8`/`VP8L`) followed by another `ANMF` is linked into `dmux->frames` and only rejected later by `IsValidExtendedFormat` (`demux.c:646`). Either track a `Frame* last_frame` pointer directly (or remove the dead guard if `IsValidExtendedFormat` is intended to be the sole check).

### WEBP-3: `ChunkEmit` calls `memcpy` with a `NULL` source for a copied empty chunk

- **Tracking issue:** [#87](https://github.com/sebastian-software/ferrisma/issues/87)
- **Upstream version:** `libwebp v1.6.0` (`4fa21912338357f89e4fd51cf2368325b59e9bd9`)
- **Verification status on `main` (`fbfa026e`):** Present and unchanged in pinned `libwebp v1.6.0`.
- **Exact file and line:**
  - Upstream C: `libwebp` `src/mux/muxinternal.c:197-208` (`ChunkEmit`, line 204 `memcpy(dst + CHUNK_HEADER_SIZE, chunk->data.bytes, chunk_size);`), `src/webp/mux_types.h:83-94` (`WebPDataCopy`), `src/mux/muxedit.c:610-658` (`WebPMuxAssemble`, calling `ChunkListEmit` at lines 643–649 before `MuxValidate` at line 653), and `src/mux/muxread.c:401-435` (`SynthesizeBitstream`, called by `WebPMuxGetFrame`, emitting `wpi->alpha` at line 424).
  - Ferrisma port: [codecs/libwebp-rs/src/mux/muxinternal.rs](../codecs/libwebp-rs/src/mux/muxinternal.rs) (lines 48–67 excluded-UB note 2, lines 455–471 `chunk_emit`).
- **Minimal reproducer and root cause:**
  - `WebPDataCopy` (`src/webp/mux_types.h:86-93`) initializes `dst` to `{ NULL, 0 }` and skips allocation when `src->size == 0`, leaving `dst->bytes == NULL`.
  - When a caller adds an empty chunk with `copy_data = 1` (e.g., via `WebPMuxSetChunk`) and calls `WebPMuxAssemble`, `WebPMuxAssemble` emits all chunks via `ChunkListEmit` (`muxedit.c:643-649`) *before* `MuxValidate` (`muxedit.c:653`) runs. `ChunkEmit` unconditionally calls `memcpy(dst + CHUNK_HEADER_SIZE, NULL, 0)` (`muxinternal.c:204`), even when assembly will subsequently fail with `WEBP_MUX_INVALID_ARGUMENT`. The same UB occurs in `SynthesizeBitstream` (`muxread.c:424`) when `WebPMuxGetFrame` emits a frame with a copied empty `ALPH` chunk.
  - Under C11 §7.24.1p2, passing `NULL` to `memcpy` is undefined behavior even when `n == 0`. Found by Linux glibc ASan/UBSan CI (`runtime error: null pointer passed as argument 2, which is declared to never be null`); macOS libc headers omit `nonnull` on `memcpy` and do not report it.
- **Ferrisma mitigation and regression tests:**
  - The Rust translation `chunk_emit` ([codecs/libwebp-rs/src/mux/muxinternal.rs](../codecs/libwebp-rs/src/mux/muxinternal.rs), line 466) uses `dst[payload..payload + chunk_size].copy_from_slice(&chunk.data.bytes)` on safe slices, which is completely well-defined for empty slices (`&[]`).
  - Differential tests against the C oracle exclude assembling a mux that holds a copied empty chunk so the C oracle stays UB-free under glibc UBSan; see `edit_sequence` and `edit_scripts` in [codecs/libwebp-rs/tests/wp15_support/mod.rs](../codecs/libwebp-rs/tests/wp15_support/mod.rs) (lines 991–1010 and 1101–1102) invoked by `edit_sequences_match_the_c_mux` in [codecs/libwebp-rs/tests/wp15_mux.rs](../codecs/libwebp-rs/tests/wp15_mux.rs).
- **Ready-to-file upstream summary:**
  > In `libwebp v1.6.0`, `WebPDataCopy` (`src/webp/mux_types.h:83-94`) leaves `dst->bytes == NULL` for zero-length payloads. When such a chunk is serialized by `WebPMuxAssemble` (`src/mux/muxedit.c:643-649`, which emits chunks prior to `MuxValidate`) or `SynthesizeBitstream` (`src/mux/muxread.c:424`), `ChunkEmit` (`src/mux/muxinternal.c:204`) calls `memcpy(dst + CHUNK_HEADER_SIZE, NULL, 0)`. This triggers undefined behavior under UBSan on glibc (`null pointer passed as argument 2, which is declared to never be null`). Fix by guarding `if (chunk_size > 0) memcpy(...);` in `ChunkEmit`.

---

## `jxl-oxide 0.12.6`, `jxl-image 0.13.0`, and `jxl-color 0.11.0`

Pinned versions in [Cargo.lock](../Cargo.lock): `jxl-oxide 0.12.6`, `jxl-image 0.13.0`, `jxl-color 0.11.0`.

> **Runtime scope note:** Since 2026-11-15 ([ADR-0032](adr/0032-jpeg-xl-workspace-decoder-input.md)), Ferrisma's sole runtime JPEG XL decoder is the workspace `ferrisma-libjxl` port accessed through `ferrisma-jxl-decoder` ([src/codecs/jxl.rs](../src/codecs/jxl.rs)). `jxl-oxide` (and transitively `jxl-image` and `jxl-color`) is a **test-only dev-dependency** in [Cargo.toml](../Cargo.toml) (line 164) kept solely as an independent decoder cross-check. None of the three defects below can affect Ferrisma production code.

### JXL-1: `jxl-image` `EnumColourEncoding::cicp` ignores white point

- **Tracking issue:** [#213](https://github.com/sebastian-software/ferrisma/issues/213)
- **Upstream version:** `jxl-image 0.13.0` (re-exported by `jxl-oxide 0.12.6`)
- **Verification status on `main` (`fbfa026e`):** Present in pinned `jxl-image 0.13.0` / `jxl-oxide 0.12.6`.
- **Exact file and line:**
  - Upstream Rust: `jxl-image-0.13.0/src/color.rs:300-308` (`EnumColourEncoding::cicp`) and `jxl-image-0.13.0/src/color.rs:491-498` (`Primaries::cicp`).
  - Ferrisma runtime implementation: [src/codecs/jxl.rs](../src/codecs/jxl.rs) (`h273`, lines 129–152).
- **Minimal reproducer and root cause:**
  - `EnumColourEncoding::cicp` delegates directly to `self.primaries.cicp()` and `self.tf.cicp()` without inspecting `self.white_point` or `self.colour_space`.
  - `Primaries::cicp` unconditionally maps `Primaries::P3 => Some(11)` (H.273 SMPTE RP 431-2, DCI white point). Consequently, a standard Display P3 JPEG XL image (`ColourSpace::Rgb`, `WhitePoint::D65`, `Primaries::P3`, `TransferFunction::Srgb`) is misreported as `[11, 13, 0, 1]` instead of `[12, 13, 0, 1]` (H.273 SMPTE EG 432-1, D65). Likewise, `Srgb` or `Bt2100` primaries combined with a non-D65 white point (such as `WhitePoint::E` or `WhitePoint::Custom`) still produce a CICP tuple as if the white point were D65.
  - Reproducer: inspect `tests/fixtures/jxl-color/lossless-p3.jxl` or `tests/fixtures/jxl-color/lossless-e-white-pq.jxl` with `jxl_oxide::JxlImage::builder().read(...)` and call `image_header().metadata.colour_encoding.cicp()`.
- **Ferrisma mitigation and regression tests:**
  - `jxl-oxide` is no longer a runtime decoder. Ferrisma's `JxlSource` maps enum encodings in `h273` ([src/codecs/jxl.rs](../src/codecs/jxl.rs), lines 129–152) by explicitly matching `(encoding.color_space, encoding.white_point, encoding.primaries)`: `(Rgb, D65, P3) => 12`, `(Rgb, Dci, P3) => 11`, and returning `None` for any non-H.273 white point or color space.
  - Guarded by `adapters_declare_the_emitted_encoding`, `hdr_transfer_is_rejected_without_any_cicp_equivalent`, and `hdr_fixtures_without_cicp_declare_their_enum_encoding` in [src/jxl_color_tests.rs](../src/jxl_color_tests.rs) (lines 78–99, 285–303, 316–353).
- **Ready-to-file upstream summary:**
  > In `jxl-image 0.13.0` (`src/color.rs:300-308`, `491-498`), `EnumColourEncoding::cicp()` ignores `self.white_point` and `self.colour_space`, and `Primaries::P3` unconditionally returns H.273 code `11` (SMPTE RP 431-2, DCI white point). Display P3 (`WhitePoint::D65` + `Primaries::P3`) is therefore misreported as primaries `11` instead of `12` (SMPTE EG 432-1), and non-D65 white points (such as `WhitePoint::E` or `WhitePoint::Custom`) spuriously return D65 H.273 primaries. Match `(colour_space, white_point, primaries)` in `EnumColourEncoding::cicp()` and return `None` when no exact H.273 code point exists.

### JXL-2: `jxl-color` ICC synthesis panics or divides by zero

- **Tracking issue:** [#213](https://github.com/sebastian-software/ferrisma/issues/213)
- **Upstream version:** `jxl-color 0.11.0`
- **Verification status on `main` (`fbfa026e`):** Present in pinned `jxl-color 0.11.0`.
- **Exact file and line:**
  - Upstream Rust: `jxl-color-0.11.0/src/icc/synthesize.rs`:
    - Line 98 & line 273: `ColourSpace::Xyb => todo!("ICC profile for XYB color space is not supported yet")`
    - Line 213: `TransferFunction::Unknown => panic!()`
    - Line 274: `ColourSpace::Unknown => panic!("Unknown color space, ICC profile not embedded?")`
    - Lines 197–202: `TransferFunction::Gamma { g, inverted: true }` computes `((65536u64 * 10000000u64 + adj) / g) as u32` with no check for `g == 0` (integer division by zero panic).
  - Ferrisma regression fixture: `tests/fixtures/hostile/jxl-unknown-colour-space.jxl` (minimized from fuzz campaign run 43117625746).
- **Minimal reproducer and root cause:**
  - `colour_encoding_to_icc(&EnumColourEncoding)` returns `Vec<u8>` rather than `Result<Vec<u8>, _>` and panics on untrusted or unsupported enum values (`ColourSpace::Xyb`, `ColourSpace::Unknown`, `TransferFunction::Unknown`, or `TransferFunction::Gamma { g: 0, inverted: true }`).
  - Reproducer: decode `tests/fixtures/hostile/jxl-unknown-colour-space.jxl` with `jxl-oxide` and request its synthesized ICC profile (`rendered_icc()`), or pass `EnumColourEncoding` with `TransferFunction::Gamma { g: 0, inverted: true }` to `jxl_color::icc::colour_encoding_to_icc`.
- **Ferrisma mitigation and regression tests:**
  - `jxl-color` is outside Ferrisma's runtime dependency graph. The workspace `ferrisma-libjxl` decoder handles unknown or malformed color encodings with controlled errors and never panics.
  - Guarded by `workspace_jxl_unknown_colour_space_is_a_controlled_error` in [src/hardening_tests.rs](../src/hardening_tests.rs) (lines 241–251).
- **Ready-to-file upstream summary:**
  > In `jxl-color 0.11.0` (`src/icc/synthesize.rs`), `colour_encoding_to_icc` panics on untrusted codestreams via `todo!()` (`ColourSpace::Xyb`, lines 98 and 273), `panic!()` (`TransferFunction::Unknown`, line 213; `ColourSpace::Unknown`, line 274), and unchecked integer division by zero (`TransferFunction::Gamma { g: 0, inverted: true }`, lines 197–202). Return `Option<Vec<u8>>` or `Result<Vec<u8>, Error>` instead of panicking on unsupported or invalid enum encodings.

### JXL-3: `jxl-image` signed overflow on 31-bit integer samples

- **Tracking issue:** [#213](https://github.com/sebastian-software/ferrisma/issues/213) (added 2026-11-15; CLI reproducer noted outdated 2026-11-23 after `--jxl-decoder=jxl-oxide` was removed)
- **Upstream version:** `jxl-image 0.13.0` (used by `jxl-oxide 0.12.6` in `src/fb.rs:103, 105, 487, 490, 523, 526, 557, 560`)
- **Verification status on `main` (`fbfa026e`):** Present in pinned `jxl-image 0.13.0`.
- **Exact file and line:**
  - Upstream Rust: `jxl-image-0.13.0/src/lib.rs:457-462` (`BitDepth::parse_integer_sample`: `let div = (1i32 << bits_per_sample) - 1;`).
  - Valid 31-bit reproducer fixture in repository: `codecs/libjxl-rs/tests/data/modular-rgb31.jxl`.
- **Minimal reproducer and root cause:**
  - For `BitDepth::IntegerSample { bits_per_sample: 31 }`, `1i32 << 31` evaluates to `i32::MIN` (`-2_147_483_648`). Subtracting `1` overflows signed 32-bit integer arithmetic: in debug builds (or release builds with `overflow-checks = true`), Rust panics with `attempt to subtract with overflow`. In default release builds without overflow checks, two's-complement wrap-around accidentally yields `i32::MAX` (`2^31 - 1`), hiding the bug.
  - Current reproducer (the `--jxl-decoder=jxl-oxide` CLI flag cited in the 2026-11-15 issue comment no longer exists in [src/cli.rs](../src/cli.rs)): in a debug build, decode `codecs/libjxl-rs/tests/data/modular-rgb31.jxl` with `jxl_oxide::JxlImage::builder().read(bytes)?.render_frame(0)?`, or call `jxl_image::BitDepth::IntegerSample { bits_per_sample: 31 }.parse_integer_sample(1)`.
- **Ferrisma mitigation and regression tests:**
  - Ferrisma's runtime JPEG XL reader uses `ferrisma-libjxl` ([src/codecs/jxl.rs](../src/codecs/jxl.rs)), which does not depend on `jxl-image` and decodes `modular-rgb31.jxl` cleanly in both debug and release builds.
  - Guarded by `captured_original_general_modular_files_decode_without_cpp` and `explicit_integer_export_retains_original_failure_after_decoding_large_depth` in [codecs/libjxl-rs/tests/modular_image.rs](../codecs/libjxl-rs/tests/modular_image.rs) (lines 31–115).
- **Ready-to-file upstream summary:**
  > In `jxl-image 0.13.0` (`src/lib.rs:457-462`), `BitDepth::parse_integer_sample` computes `let div = (1i32 << bits_per_sample) - 1;`. When `bits_per_sample == 31`, `1i32 << 31` is `i32::MIN`, so subtracting `1` panics with `attempt to subtract with overflow` in debug or `overflow-checks = true` builds (reproducible by rendering a valid 31-bit modular JPEG XL image via `jxl-oxide`, or calling `BitDepth::IntegerSample { bits_per_sample: 31 }.parse_integer_sample(1)`). Compute the divisor in `u32`/`u64`, e.g. `let div = (1u64 << bits_per_sample) - 1; sample as f32 / div as f32`.

---

## `moxcms 0.9.2`

Pinned version in [Cargo.toml](../Cargo.toml) (line 150) and [Cargo.lock](../Cargo.lock) (lines 390–394): `moxcms 0.9.2` (upgraded from `0.9.1` in PR #446, commit `c2ca60a0`).

### CMS-1: `moxcms` `new_display_p3` writes miscoded `cicp` tag

- **Tracking issue:** [#213](https://github.com/sebastian-software/ferrisma/issues/213)
- **Upstream version:** `moxcms 0.9.2` (partially changed from `0.9.1`)
- **Verification status on `main` (`fbfa026e`):** **Partially fixed in `moxcms 0.9.2`, defect still present.**
  - In `moxcms 0.9.1` (`src/defaults.rs:340-345`), `ColorProfile::new_display_p3()` wrote `[11, 13, 1, 0]` (`Smpte431`, `Srgb`, `Bt709`, `full_range: false`).
  - In `moxcms 0.9.2` (`src/defaults.rs:337-342`), `color_primaries` was fixed from `Smpte431` (`11`, DCI-P3) to `Smpte432` (`12`, Display P3; same fix in `new_display_p3_pq` at lines 366–371). **However, `matrix_coefficients` is still `MatrixCoefficients::Bt709` (`1`) and `full_range` is still `false` (`0`)**, so `new_display_p3().encode()` writes `[12, 13, 1, 0]` instead of `[12, 13, 0, 1]` (H.273 RGB identity matrix `0`, full range `1`). The same `[_, _, 1, 0]` matrix/range miscoding also remains in `new_srgb()` (`src/defaults.rs:265-270`) and `new_display_p3_pq()` (`src/defaults.rs:366-371`).
- **Exact file and line:**
  - Upstream Rust: `moxcms-0.9.2/src/defaults.rs:265-270` (`new_srgb`), `337-342` (`new_display_p3`), `366-371` (`new_display_p3_pq`), serialized verbatim by `write_cicp_entry` at `moxcms-0.9.2/src/writer.rs:333-341`.
  - Ferrisma mitigation: [src/cms.rs](../src/cms.rs) (`check_cicp_beside`, lines 1652–1683).
- **Minimal reproducer and root cause:**
  - Calling `moxcms::ColorProfile::new_display_p3().encode().unwrap()` and reading its `cicp` tag produces `[12, 13, 1, 0]` (YCbCr BT.709 matrix, narrow/video range) on an RGB display profile, contradicting ICC.1:2022 §10.2 (`cicp` tag for RGB profiles uses matrix `0` = Identity and full range `1`).
- **Ferrisma mitigation and regression tests:**
  - `check_cicp_beside` ([src/cms.rs](../src/cms.rs), lines 1669–1681) evaluates a profile's embedded `cicp` tag against the ICC transform only when it is a well-formed full-range RGB tag (`tag[2] == 0 && tag[3] == 1 && !gray`), so miscoded matrix/range tags do not cause false refusals on otherwise valid profiles, while still refusing any `cicp` tag carrying PQ (`16`) or HLG (`18`) transfer characteristics even if its matrix or range is non-RGB/limited.
  - Guarded by `cicp_beside_the_rendered_icc_must_agree` in [src/cms.rs](../src/cms.rs) (lines 1923–1969).
- **Ready-to-file upstream summary:**
  > In `moxcms 0.9.2` (`src/defaults.rs:265-270`, `337-342`, `366-371`), `ColorProfile::new_srgb()`, `new_display_p3()`, and `new_display_p3_pq()` build RGB display profiles whose `cicp` tag sets `matrix_coefficients: MatrixCoefficients::Bt709` (`1`) and `full_range: false` (`0`). While `0.9.2` fixed `new_display_p3` primaries from `Smpte431` (`11`) to `Smpte432` (`12`), the encoded `cicp` tag is still `[12, 13, 1, 0]` rather than `[12, 13, 0, 1]` (H.273 Identity matrix `0` and full range `true` for RGB). Set `matrix_coefficients: MatrixCoefficients::Identity` and `full_range: true` for RGB profile constructors.

### CMS-2: `moxcms` parser ignores ICC header declared size

- **Tracking issue:** [#213](https://github.com/sebastian-software/ferrisma/issues/213)
- **Upstream version:** `moxcms 0.9.2`
- **Verification status on `main` (`fbfa026e`):** **Still present in `moxcms 0.9.2`.**
- **Exact file and line:**
  - Upstream Rust: `moxcms-0.9.2/src/profile.rs:689-735` (`ProfileHeader::new_from_slice` reads `header.size` from `buffer[0..4]` at line 700) and `moxcms-0.9.2/src/profile.rs:984-1003` (`ColorProfile::new_from_slice_with_options` checks `slice.len() >= options.max_profile_size` and `slice.len() < tags_end`, but never compares `header.size` against `slice.len()` or `tags_end`).
  - Ferrisma mitigation: [src/color_contract.rs](../src/color_contract.rs) (`IccHeader::inspect`, lines 86–128) called from `build_moxcms_transform` in [src/cms.rs](../src/cms.rs) (lines 1568–1571).
- **Minimal reproducer and root cause:**
  - Take any valid ICC profile (e.g., `let mut icc = ColorProfile::new_srgb().encode().unwrap();`), overwrite `icc[0..4]` with `u32::MAX.to_be_bytes()` (or any value `< 132` or `> icc.len()`), and pass it to `ColorProfile::new_from_slice(&icc)`. Because `header.size` is never validated after decoding, `moxcms 0.9.2` returns `Ok(profile)` on a truncated or size-corrupted ICC header.
- **Ferrisma mitigation and regression tests:**
  - `build_moxcms_transform` ([src/cms.rs](../src/cms.rs), lines 1570–1571) runs `crate::color_contract::IccHeader::inspect(bytes)` before `ColorProfile::new_from_slice(bytes)`. `IccHeader::inspect` ([src/color_contract.rs](../src/color_contract.rs), lines 94–116) rejects any profile with `declared < 132 || declared > bytes.len()` (`IccHeaderError::InvalidDeclaredSize`) or `table_end > declared` (`IccHeaderError::InvalidTagTable`), failing closed with `Error::UnsupportedColorEncoding`.
  - Guarded by `malformed_and_hostile_profiles_are_controlled_errors` in [src/cms.rs](../src/cms.rs) (lines 1973–2006, specifically lines 1981–1984 testing `u32::MAX` declared size) and `truncated_or_corrupt_icc_headers_fail_bounded_inspection` in [src/color_contract_tests.rs](../src/color_contract_tests.rs) (lines 110–148).
- **Ready-to-file upstream summary:**
  > In `moxcms 0.9.2` (`src/profile.rs:689-735`, `984-1003`), `ProfileHeader::new_from_slice` parses `header.size` from bytes `0..4`, but `ColorProfile::new_from_slice_with_options` never validates `header.size` against `slice.len()`, the 132-byte header+tag-count minimum, or `tags_end`. A profile whose declared size is `u32::MAX` (truncated data) or smaller than its tag table is accepted as valid. Reject profiles when `(header.size as usize) < tags_end || (header.size as usize) > slice.len()`.

### CMS-3: `moxcms` 3-channel LUT transform skips profile-class and PCS validation

- **Tracking issue:** Discovered and mitigated during the `moxcms 0.9.2` upgrade in PR #446 (commit `c2ca60a0`).
- **Upstream version:** `moxcms 0.9.2`
- **Verification status on `main` (`fbfa026e`):** **Present in `moxcms 0.9.2`.**
- **Exact file and line:**
  - Upstream Rust: `moxcms-0.9.2/src/transform.rs:1212-1221` (`ColorProfile::get_device_to_pcs`, which added the ICC.1:2022 §8.10.2 c) fallback `lut.or(self.lut_a_to_b_perceptual.as_ref())` in `0.9.2`) and `moxcms-0.9.2/src/conversions/lut_transforms.rs:822-945` (`make_lut_transform` 3-channel branch, which omits the `source.pcs` check present in the 4-channel branch at lines 577–582 and never checks `source.profile_class`).
  - Ferrisma mitigation: [src/cms.rs](../src/cms.rs) (`build_moxcms_transform`, lines 1573–1588).
- **Minimal reproducer and root cause:**
  - In `moxcms 0.9.1`, a `DeviceLink` (`link`) RGB→RGB LUT16 profile containing only `A2B0` (such as `tests/fixtures/icc/devicelink-lut16.icc`) failed `create_transform_f32` under `RenderingIntent::RelativeColorimetric` only incidentally because `A2B1` was absent.
  - `moxcms 0.9.2` implemented the ICC.1:2022 §8.10.2 c) fallback from a missing intent LUT (`A2B1`) to `A2B0` (`transform.rs:1220`). Because the 3-channel → 3-channel branch of `make_lut_transform` (`lut_transforms.rs:822-945`) does not verify `source.profile_class` or `source.pcs` (unlike the 4-channel branch at `lut_transforms.rs:577-582`), `create_transform_f32` silently accepts `DeviceLink` (`link`), `Abstract` (`abst`), and `Named` (`nmcl`) profiles — including a `DeviceLink` whose header PCS is `RGB ` rather than `XYZ ` or `Lab ` — and connects its `A2B0` output directly into the destination profile as if it were PCS XYZ.
  - Reproducer: parse `tests/fixtures/icc/devicelink-lut16.icc` with `moxcms::ColorProfile::new_from_slice` and call `create_transform_f32(Layout::Rgb, &ColorProfile::new_srgb(), Layout::Rgb, TransformOptions { rendering_intent: RenderingIntent::RelativeColorimetric, ..Default::default() })` on `moxcms 0.9.2` — it returns `Ok(...)` instead of `Err(CmsError::UnsupportedProfileConnection)`.
- **Ferrisma mitigation and regression tests:**
  - `build_moxcms_transform` ([src/cms.rs](../src/cms.rs), lines 1579–1588) explicitly rejects any source profile whose `profile_class` is not in `{InputDevice, DisplayDevice, OutputDevice, ColorSpace}` or whose `pcs` is not in `{Xyz, Lab}` before calling `create_transform_f32`, failing closed with `Error::UnsupportedColorEncoding` ([ADR-0042](adr/0042-no-silent-loss-refuse-or-report.md)).
  - Guarded by unit test `unsupported_lut_profile_classes_and_color_spaces_fail_closed` in [src/cms.rs](../src/cms.rs) (lines 3261–3345) and public-facade integration test `real_lut16_profile_matches_littlecms_and_unsupported_luts_fail_closed` in [tests/icc_photo.rs](../tests/icc_photo.rs) (lines 350–413).
- **Ready-to-file upstream summary:**
  > In `moxcms 0.9.2`, `get_device_to_pcs` (`src/transform.rs:1212-1221`) falls back to `A2B0` when a requested intent LUT is absent. Because the 3-channel branch of `make_lut_transform` (`src/conversions/lut_transforms.rs:822-945`) does not check `source.profile_class` or `source.pcs` (unlike the 4-channel branch at lines 577–582), `create_transform_*` silently connects a `DeviceLink` (`link`, even with `pcs == DataColorSpace::Rgb`), `Abstract` (`abst`), or `Named` (`nmcl`) profile to a destination profile as if `A2B0` produced PCS XYZ. Validate `profile_class` and require `pcs` in `{Xyz, Lab}` in two-profile transforms (rejecting `DeviceLink`/`Abstract`/`Named` and non-XYZ/Lab PCS with `CmsError::UnsupportedProfileConnection`).
