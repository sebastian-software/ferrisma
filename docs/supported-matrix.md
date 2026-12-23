# Supported input, output, backend, and feature matrix

**Reviewed: 2026-11-15; remainder (#275: x86-64 AVIF record, CMYK JPEG XL, cross-check with #26) 2026-11-24** (issue #67, base `aba85c54`): every input, output and
limit row was checked against the code and against
[`tests/supported_matrix.rs`](../tests/supported_matrix.rs), which exercises
each claim through the public processing API with a real file from the
repository; the corrections of that review are listed under
[Corrections of 2026-11-15](#corrections-of-2026-11-15). Earlier: 2026-11-12
(issues #67 and #26; base `1593d6a8` plus the default switches of the same
day) and 2026-11-14 (straight-alpha rendered-ICC path #222, lossless JPEG XL
reservation #223, the libjxl-rs decoder's run-time SIMD selection). The
[verification records](#verification-record-2026-11-15-macos-arm64-and-x86-64-under-rosetta-2)
are at the end. This page is the single place that says what
Ferrisma accepts, what it rejects, which backend does the work, and which
build provides it. It does not promise a stable API: the stability tiers come
from [ADR-0040](adr/0040-stable-public-contract-and-compatibility-policy.md)
and the [compatibility guide](compatibility.md).

What a *successful* transcode leaves out is named in the result
(`ProcessingReport::discarded`, CLI `discarded=`; [ADR-0042](adr/0042-no-silent-loss-refuse-or-report.md)
D2, see [Discarded report](#discarded-report)); everything it drops,
ignores or changes, reported or not, is listed with its test in the
[silent-drop audit of 2026-11-15](silent-drops-audit-2026-11-15.md),
the inventory of ADR-0042.

Every row names the test or fixture that supports it. A claim without a named
test is marked **untested** and is a statement about the code path only. Header
inspection alone is never treated as proof that a file decodes or is
supported. A name of the form `supported_matrix::<case>` is a case of
`tests/supported_matrix.rs`: it runs `transcode` (or `inspect` on an engine
output) with a real file, a supported case decodes and encodes completely, and
a rejected case asserts the public `ProcessingErrorKind`, the engine's
reason in the message **and** the typed `ProcessingError::refusal_reason()`
(since 2026-11-15, issue #212; `None` for malformed data, limits and invalid
options), because one kind is shared by unrelated causes. Run it with
`cargo test -p ferrisma --features cli --test supported_matrix`.

Two defaults changed on 2026-11-12 under the owner's v1.0 direction, and the
owner confirmed both on 2026-11-13
([ADR-0041](adr/0041-v1-quality-gate-equivalence-with-the-ported-original.md) D1):
JPEG XL input defaults to the workspace libjxl-rs reader
([ADR-0032](adr/0032-jpeg-xl-workspace-decoder-input.md)), the only JPEG XL
reader since 2026-11-15 (owner decision; `jxl-oxide` left the runtime and is a
test-only cross-check), and AVIF output to
the workspace libavif/AOM writer
([ADR-0037](adr/0037-selectable-workspace-avif-encoder.md)), the only AVIF
writer since 2026-11-15 (owner decision; rav1e left the engine). Lossy d1.0
with patches off is the confirmed JPEG XL output default (owner decision
2026-11-15, ADR-0039); the AVIF defaults follow `avifenc` since 2026-11-15
(owner decision, #216).

## Cargo features and builds

`default = ["full"]` (since 2026-12-23, [ADR-0018](adr/0018-optional-codec-and-cms-dependencies.md)):
out of the box, `cargo add ferrisma` enables every built-in format (JPEG, PNG,
WebP, AVIF, JPEG XL) and ICC color management. Opt out with
`default-features = false` for the codec-free core (only `ferrisma-kernels`,
`#![forbid(unsafe_code)]`), or use `default-features = false, features = ["portable"]`
(or individual features) when targeting `panic = "abort"` or platforms outside
AVIF's 6 supported native 64-bit targets. Since 2026-11-15 every format has one
reader and one writer (ADR-0043 D5), so no backend follows feature unification
any more.

| Feature | Provides | Backend | Default role | Toolchain | Extra prerequisites | Tier (ADR-0040) |
| --- | --- | --- | --- | --- | --- | --- |
| `default` | batteries-included library build | `full` (`portable` + `avif-read` + `avif-write`) | enabled unless `default-features = false` | stable 1.99 | `panic = "unwind"` and one of AVIF's 6 supported native 64-bit targets | Stable bundle |
| `full` | all built-in formats and ICC | `portable`, `avif-read`, `avif-write` | default library bundle | stable 1.99 | `panic = "unwind"` and one of AVIF's 6 supported native 64-bit targets | Stable bundle |
| `portable` | all non-AVIF formats and ICC | `jpeg-read`, `jpeg-write`, `webp-read`, `webp-write`, `png-read`, `png-write`, `jpeg-xl-read`, `jpeg-xl-write`, `icc` | opt-in non-AVIF bundle (`default-features = false, features = ["portable"]`); also `[package.metadata.docs.rs]` | stable 1.99 | 64-bit atomics (for `jpeg-xl-read`); no AVIF target or `panic = "unwind"` constraint | Stable bundle (experimental members keep their tiers) |
| `jpeg-read` | JPEG input | workspace `ferrisma-libjpeg-turbo` | only JPEG reader | stable 1.99 | none | Stable |
| `jpeg-write` | still JPEG output (8-bit SDR sRGB, no alpha, Baseline + Progressive) | workspace `ferrisma-jpeg-enc` | only JPEG writer ([ADR-0053](adr/0053-jpeg-output-and-ferrisma-jpeg-enc.md)); never default output format | stable 1.99 | none | Experimental |
| `webp-read` | still WebP input | workspace `ferrisma-libwebp` | only WebP reader | stable 1.99 | none | Stable |
| `webp-write` | still WebP output | workspace `ferrisma-libwebp` | only WebP writer | stable 1.99 | none | Stable |
| `png-read` | still PNG input (ISO/IEC 15948:2025 3rd Ed.) | workspace `ferrisma-png` | only PNG reader ([ADR-0050](adr/0050-png-codec-and-input-output.md)) | stable 1.99 | none | Experimental |
| `png-write` | still PNG output (8/16-bit, SDR + HDR `cICP`/`cLLI`/`mDCV`) | workspace `ferrisma-png` | only PNG writer ([ADR-0050](adr/0050-png-codec-and-input-output.md)) | stable 1.99 | none | Experimental |
| `jpeg-xl-read` | JPEG XL input | workspace `ferrisma-libjxl` via `ferrisma-jxl-decoder` | only JPEG XL reader (since 2026-11-15; this name selected `jxl-oxide` before, and the workspace reader was `jpeg-xl-own-read`) | stable 1.99 | 64-bit atomics (`AtomicU64`) | Stable as capability |
| `avif-read` | still AVIF input | workspace libavif via `ferrisma-avif-read`, AV1 by the dav1d port (default since 2026-11-22) or the libaom port (`--avif-decoder=libaom`; the only decoder before) | only AVIF reader | stable 1.99 | `panic = "unwind"` and native macOS ARM64, GNU Linux x86-64/ARM64, Linux musl x86-64/ARM64, or Windows x86-64 MSVC | Stable on supported targets |
| `avif-write` | AVIF output | workspace libavif/AOM via `ferrisma-avif-write` | only AVIF writer (since 2026-11-15; this name selected `rav1e` 0.8 + `avif-serialize` before, and the workspace writer was `avif-own-write`) | stable 1.99 | `panic = "unwind"` and native macOS ARM64, GNU Linux x86-64/ARM64, Linux musl x86-64/ARM64, or Windows x86-64 MSVC | Stable on supported targets |
| `jpeg-xl-write` | JPEG XL output: lossy d1.0 (default) or lossless | workspace `ferrisma-libjxl`: public encoder through `ferrisma-jxl-encoder` (lossy), fixed-profile entry point (lossless) | only JPEG XL writer; in `portable`, `default`, and `cli` | stable 1.99 | none | Experimental |
| `icc` | rendered-ICC → sRGB conversion | `moxcms` 0.9 | needed for `UseRenderedIcc` / `--use-rendered-icc` | stable 1.99 | none | Stable |
| `cli` | the `ferrisma` binary | `full` (`jpeg-read`, `jpeg-write`, `webp-read`, `webp-write`, `png-read`, `png-write`, `jpeg-xl-read`, `jpeg-xl-write`, `avif-read`, `avif-write`, `icc`) | — | stable 1.99 | `panic = "unwind"` and native macOS ARM64, GNU Linux x86-64/ARM64, Linux musl x86-64/ARM64, or Windows x86-64 MSVC | Stable command line, experimental backends |

Since 2026-11-15 every feature builds on stable Rust, and the engine's
minimum is **Rust 1.99 for every feature** (owner decision 2026-11-15,
[ADR-0040](adr/0040-stable-public-contract-and-compatibility-policy.md)
amendment): AVIF is the preferred output format, and the AVIF port defines
C-variadic functions, which are stable Rust since 1.99 (libavif-rs
[ADR 0060](../codecs/libavif-rs/docs/adr/0060-build-the-translations-on-stable-rust.md)).
Until that day the engine declared 1.98, with 1.99 only for the AVIF
features, and before the AVIF translations were rewritten for stable
(`tools/stable_rust.py`) they needed the pinned nightly (`extern_types`,
`core_intrinsics`, `c_variadic`). The pinned nightly `nightly-2026-09-07`
from [`rust-toolchain.toml`](../rust-toolchain.toml) remains the workspace's
development default (rustfmt options, AddressSanitizer, fuzzing), not a
requirement for users. NASM is no longer needed. On 2026-12-08 the owner
promoted `avif-read`, `avif-write`, and `cli` to the Stable tier on supported
native targets ([ADR-0040](adr/0040-stable-public-contract-and-compatibility-policy.md)).

### Minimum Rust versions

Each package declares `rust-version`; a CI job builds and tests each group at
exactly that version. A minimum is raised only deliberately, in its own change
with a changelog entry, and the new minimum is then at least three months old
(ADR-0040 decision 4 and its 2026-11-15 amendment).

| Package group | `rust-version` | What forces it | Checked at exactly that version by |
| --- | --- | --- | --- |
| `ferrisma` (every feature, `cli` included), `ferrisma-kernels`, `ferrisma-png`, `ferrisma-jpeg-enc`, `ferrisma-jxl-decoder`, `ferrisma-jxl-encoder`, `ferrisma-avif-read`, `ferrisma-avif-write`, `ferrisma-xtask` | 1.99 | the AVIF port's C-variadic functions (the product's one number; the bridges, `ferrisma-png`, `ferrisma-jpeg-enc`, and kernels are aligned with the engine) | CI `minimum-rust` (`cargo +1.99.0`, GNU Linux x86-64): check and test of `ferrisma`, `ferrisma-kernels`, `ferrisma-png`, and `ferrisma-jpeg-enc` with `cli`, check of the non-AVIF set, the bridges and `ferrisma-xtask` |
| `ferrisma-libavif`, `ferrisma-libaom`, `ferrisma-dav1d` | 1.99 | C-variadic function definitions | through the engine's `cli` in `minimum-rust` |
| `ferrisma-libavif-sharpyuv` | 1.95 | unchanged with the AVIF port | not checked separately at 1.95 |
| `ferrisma-libwebp` | 1.95 | x86 SIMD calls `__cpuid_count` without an `unsafe` block, rejected with `E0133` by 1.93, accepted by 1.95 | `check.py --msrv` (codec PR job, `webp-check.yml`) |
| `ferrisma-libjpeg-turbo` | 1.93 | x86 SIMD calls `_mm_sfence` without an `unsafe` block, rejected with `E0133` by 1.88, accepted by 1.93 | `check.py --msrv` (codec PR job), `jpeg-check.yml` `msrv` |
| `ferrisma-libjxl` | 1.94 | the AArch64 half-precision conversions use `vcvt_f16_f32` and `vcvt_f32_f16` with the `float16x4_t` type instead of inline assembly (ADR-0044), stable since 1.94.0, `E0658` on 1.93; raised from the measured floor 1.88 on 2026-11-16 (owner decision; 1.94.0 was released on 2026-03-05) | `check.py --msrv` (codec PR job, `jxl-check.yml`); the codec PR job also runs the port's no-oracle tests at this version |
| `ferrisma-sharpyuv` | 1.88 | lowest installed toolchain tested; edition 2024 allows nothing below 1.85 | CI `workspace` (check and Clippy) |

Evidence (2026-11-15, macOS ARM64, with the installed toolchains 1.88, 1.93,
1.95; none in between): `cargo +<version> check --locked -p <package>
--all-targets --all-features` passes at the declared version for
`aarch64-apple-darwin`, `x86_64-apple-darwin`, `x86_64-unknown-linux-gnu`
and `aarch64-unknown-linux-gnu`, and the next lower installed toolchain
fails where the table names a cause. `cargo +<version> test --locked -p <package> --profile checked` without the
C/C++ oracle, natively and for `x86_64-apple-darwin` under Rosetta 2
(`ROSETTA_ADVERTISE_AVX=1` except for `ferrisma-libjxl`, as its `check.py` does),
with and without default features for JPEG and WebP: JPEG 96 and 95 tests
(x86-64: 114 and 95), WebP 410 and 367 (x86-64: 376 and 368), `ferrisma-libjxl`
x86-64 436, all passed; `ferrisma-sharpyuv` has no tests of its own (its
cross-port tests run through `ferrisma-libavif-sharpyuv`). `ferrisma-libjxl` on AArch64:
444 passed and one failed, `patches::selected_original_alpha_max_retains_comparison_result`
(a signaling-NaN alpha: the port should keep `kSmallAlpha` as libjxl's
`std::max` does and returns the NaN instead). It fails identically with
1.93, 1.95 and stable 1.98.1 and passes with the pinned nightly, so it does
not separate the floors; it is a stable-versus-nightly code generation
difference for a NaN input, recorded as a finding (the working NaN rule O1
applies), not a reason for a higher floor. The engine without
AVIF would need 1.89 on its own (`moxcms` 0.9.1 declares 1.89; a 1.88 check
with `--ignore-rust-version` hides that), and `ferrisma-kernels` 1.93 on
x86-64 (AVX-512 target features and `stdarch_x86_avx512`, `E0658` on 1.88).
Versions 1.85 to 1.87, 1.89 to 1.92 and 1.94 were not tested. The `rust`
job checks each feature alone (`cargo check --no-default-features
--features <feature>`) on the pinned nightly.

`ferrisma-libjxl` at 1.94 (2026-11-16, macOS ARM64, after replacing its
half-precision inline assembly): `cargo +1.94.0 check --locked --all-targets
--all-features` passes, and with 1.94 (1.94.1) also for
`x86_64-unknown-linux-gnu` and `x86_64-apple-darwin`; `cargo +1.93 check
--lib` fails with `E0658` (`stdarch_neon_f16`) at the ten uses of
`float16x4_t`, `vcvt_f16_f32` and `vcvt_f32_f16`; `cargo +1.94 test --locked
-p ferrisma-libjxl --profile checked` without the oracle passes 449 tests natively.
x86-64 was checked, not run (Rosetta 2 unavailable that day); the port's
x86-64 code did not change with the raise.

The `ferrisma-libjxl` difference is fixed since 2026-11-16: LLVM 20 to 22 (Rust
1.88 to 1.98) lower the port's `std::max` compare-and-select to AArch64
`FMAXNM` when the other operand is known not to be a NaN (a constant), and
the port now spells out the unordered case (libjxl-rs ADR 0002, "Results
that depend on the Rust compiler"). The codec PR job runs the port's
no-oracle tests at its `rust-version` and on stable.

## Inputs

All inputs are still images. Every decoder's emitted samples, not the file's
original profile, define the color meaning (ADR-0015). Orientation is applied
before crop; crop coordinates are upright display coordinates (ADR-0019).

| | JPEG | still WebP | still PNG | JPEG XL | still AVIF |
| --- | --- | --- | --- | --- | --- |
| Feature | `jpeg-read` | `webp-read` | `png-read` | `jpeg-xl-read` (libjxl-rs) | `avif-read` |
| Samples delivered | 8-bit RGB; grayscale JPEG as 8-bit gray (libjpeg's own component), expanded to RGB by the pipeline | 8-bit RGB or RGBA | 8-bit RGB/RGBA/Gray/GrayAlpha (1/2/4-bit scaled to 8-bit, indexed `PLTE` expanded to 8-bit RGB/RGBA with `tRNS`), and 16-bit normalized F32 RGB/RGBA/Gray/GrayAlpha; gray expanded to RGB(A) by the pipeline | F32 RGB, RGBA, gray or gray+alpha at the file's integer depth (`bits_per_sample`, alpha's `alpha_bits`; 1 to 16, float samples refused); gray expanded to RGB(A) by the pipeline (since 2026-11-15, owner decision; refused before) | 8-bit RGB(A); 10/12-bit as normalized float (`v / 65535` from libavif's 16-bit RGB output), with the depth of the sequence header carried as the input depth; 4:2:0, 4:2:2 and 4:4:4 at 8, 10 and 12 bits; monochrome (4:0:0) as gray through libavif's `GRAY`/`GRAYA` output, expanded to RGB(A) by the pipeline (since 2026-11-15; refused before) |
| Alpha | none | straight | straight (from color types 4/6 or `tRNS`) | straight; associated (premultiplied) alpha converted to straight by libjxl's own step and reported as `Discarded::Unpremultiplied` (since 2026-11-15, owner decision; refused with `AlphaAssociation` before) | straight; `prem` converted to straight by libavif and reported as `Discarded::Unpremultiplied` |
| Color evidence | embedded ICC (RGB, or `GRAY` for grayscale JPEG) | embedded RGB ICC | PNG 3rd Edition precedence ([ADR-0050](adr/0050-png-codec-and-input-output.md)): `cICP` (typed CICP; overrides `iCCP` and reports `Discarded::IccProfile`) > `iCCP` (embedded ICC) > `sRGB` (typed sRGB CICP `[1, 13, 0, 1]`) > `gAMA`/`cHRM` without `cICP`/`iCCP`/`sRGB` (never treated as untagged sRGB; refused as `UnsupportedColorEncoding` / `RenderedIccMissing`) > untagged; HDR `cLLI` + `mDCV` carried | an enum `DATA` encoding with an H.273 code point is reported as that CICP alone, a typed signal like AVIF `nclx` (owner decision 2026-11-15, #222); an embedded profile, or an enum encoding without a code point (custom primaries or white point, a gamma exponent), is reported as the `DATA` ICC of the emitted samples | container `nclx`/ICC cross-checked with the AV1 sequence header; `nclx` reported as rendered CICP, or, beside an ICC `colr`, the profile alone (MIAF: the profile governs primaries and transfer, `nclx` gives matrix and range; owner decision 2026-11-15); monochrome (4:0:0) AVIF with D65 primaries (`1, 5, 6, 7, 9, 12, 22`) or unspecified primaries (`2`) beside an explicit transfer normalizes primaries to sRGB (`1`), matching gray JPEG XL (including under `HdrPolicy::Preserve`, where emitted HDR primaries report `1`; #519) |
| Orientation | EXIF 1–8 | EXIF 1–8 | pre- or post-`IDAT` `eXIf` 1–8 | codestream orientation, rendered upright by the decoder | `irot`/`imir` applied by the pipeline |
| Decode scaling | explicit half-resolution IDCT for uncropped sequential JPEGs with even dimensions and a ≥2× residual downscale on both upright axes (ADR-0023) | full resolution | full resolution | full resolution | full resolution |
| Crop access | codec crop request, iMCU column overfetch | lossy: full-width rows, with a packed row callback when retaining just the RGB or RGBA crop plus scratch needs less managed memory; lossless: full reconstruction | non-interlaced: streaming `O(width)` rows (`CodecRegionRequest`, zero full-frame buffers) with tail CRC/Adler-32 validation through `IEND`; Adam7 interlaced: `MemoryBudget`-reserved full-frame fallback (`FullFrameFallback`) | **full-frame fallback for every crop** | full-frame fallback |
| Rejected | CMYK/YCCK (`UnsupportedInput`, `UnsupportedLayout`); untagged under `Strict` (`ColorSignalMissing`); ICC without `UseRenderedIcc` (`RenderedIccRequiresOptIn`); under `UseRenderedIcc`, an RGB profile beside gray samples or a gray profile beside RGB samples (`IccColorSpaceMismatch`, since 2026-11-15); EXIF orientation outside 1–8 (`GeometricTransform`, **untested** through the API); malformed ICC; truncated data | animation (`UnsupportedInput`, `Animation`); malformed containers (including `ICCP`/`EXIF` chunks without their `VP8X` flag); canvas above the pixel cap; ICC > 16 MiB (`UnsupportedColor`, no reason; unified via `CodecFailure::ProfileTooLarge`, `format_parity::oversized_icc_above_reader_cap_is_refused_alike_in_every_format`) | APNG (`acTL` even with 1 frame → `Animation`); unknown critical chunks (`UnsupportedEssentialProperty`); `gAMA`/`cHRM`-only without `cICP`/`iCCP`/`sRGB` (`UnsupportedColorEncoding` / `RenderedIccMissing`); PQ/HLG under default `HdrPolicy::Refuse` (`HdrTransfer`); `iCCP` > 16 MiB (`UnsupportedColor`, no reason via `ProfileTooLarge`); invalid `eXIf` orientation outside 1–8 (`GeometricTransform`); bad CRC-32, bad Adler-32, or truncated `IDAT`/`IEND` (`MalformedInput`); canvas above `max_input_pixels` (`InputLimitExceeded`) | animation (`Animation`); declared canvas, per-frame upsampled area (including hidden/reference/DC frames), or cumulative frame area (`4× max_input_pixels`) above the pixel cap, or more than 64 still-image frames (`InputLimitExceeded`, no reason); codec-internal allocations above the declared-size-derived allocator cap (`ResourceExhausted`, no reason); an embedded ICC profile, or an enum encoding without an H.273 code point, without `UseRenderedIcc` (`RenderedIccRequiresOptIn`); an enum encoding outside sRGB, Display P3 and linear sRGB (`UnsupportedColorEncoding`; `RenderedIccMissing` under `UseRenderedIcc`, as AVIF CICP); CMYK, spot colors, float/HDR exponent channels, extra channels (`UnsupportedLayout` under `UseRenderedIcc`; the former jxl-oxide reader accepted some of these files while dropping or compositing their channels until 2026-11-15, [audit](silent-drops-audit-2026-11-15.md) X6 to X9); PQ/HLG under default `HdrPolicy::Refuse` or with unsupported primaries (`HdrTransfer`; opt-in `Preserve` / `ToneMapToSdr` in [ADR-0047](adr/0047-hdr-pq-hlg-tone-mapping-and-reference-white.md)); an unknown colour space (`MalformedInput`, no reason, as libjxl; `UnsupportedColorEncoding` on jxl-oxide until 2026-11-15); ICC > 16 MiB (`UnsupportedColor`, no reason; unified with WebP and AVIF via `CodecFailure::ProfileTooLarge`, `format_parity::oversized_icc_above_reader_cap_is_refused_alike_in_every_format`) | animation/`avis` (`Animation`), `clap` and `imir` before `irot` (`GeometricTransform`), contradictory `nclx` (`ContradictoryColorSignals`), PQ/HLG under default `HdrPolicy::Refuse` or with unsupported primaries (`HdrTransfer`; opt-in `Preserve` / `ToneMapToSdr` in [ADR-0047](adr/0047-hdr-pq-hlg-tone-mapping-and-reference-white.md)), SDR CICP outside sRGB/P3/linear sRGB (`UnsupportedColorEncoding`; `RenderedIccMissing` under `UseRenderedIcc`), an unknown essential property of the primary item (`UnsupportedEssentialProperty`), unmet native YUV preconditions (`ChromaPhaseRequiresResampling` / `NativeYuvPrecondition` under `NativeYuvPolicy::GammaDomainStrict`) ([details](#avif-input-transforms-animation-channels-and-caps)) |

The names in parentheses after a kind are the `RefusalReason` that
`refusal_reason()` returns (the [compatibility guide](compatibility.md#refusal-reasons)
lists all fifteen); where one input meets several classes, the reason names the
check that refused it first, which can depend on the policy. Every reason is
produced by a fixture in `refusal_reason_tests::every_refusal_reason_is_produced_by_a_fixture`
and `tests/color_signal_and_refusals.rs`.

Evidence per format:

- **JPEG** — `codecs::jpeg::tests::does_not_label_cmyk_samples_as_rgb`
  (`tests/fixtures/cmyk.jpg`), `reports_embedded_icc_without_changing_rgb_samples`,
  `malformed_icc_is_not_treated_as_untagged_color`,
  `exif_orientation_is_reported_and_invalid_values_fail_closed`,
  `cropped_read_rejects_a_truncated_tail`;
  `orientation_tests::jpeg_exif_orientations_match_imagemagick`,
  `every_exif_orientation_matches_the_reference_for_every_crop`;
  `pipeline_tests::exif_rotated_jpeg_is_cropped_in_display_coordinates`;
  `tests/decoder_work.rs::jpeg_crop_reports_imcu_column_overfetch_and_whole_entropy_pass`.
  Through the public API: `supported_matrix::jpeg_rgb_is_accepted_when_srgb_is_assumed`,
  `jpeg_untagged_is_rejected_under_the_strict_policy`,
  `jpeg_cmyk_is_rejected_as_a_layout` (`decoder pixel or color layout is not
  supported`), `jpeg_grayscale_is_expanded_to_rgb`
  (`codecs/libjxl-rs/tests/data/ycbcr-jpeg-gray.jpg`), `jpeg_truncated_is_malformed`,
  `jpeg_embedded_icc_needs_the_rendered_icc_policy` (libavif's
  `paris_exif_xmp_icc.jpg`), `jpeg_exif_orientations_are_applied_before_crop`
  (all eight orientation fixtures).
  12-bit, 16-bit and lossless JPEG are outside the port's scope (**untested**
  in the engine). JPEG has no animation; MPF secondary images are not read.
- **WebP** — `codecs::webp::tests::keeps_rgb_icc_and_reports_source_orientation`,
  `rejects_malformed_animation_and_excessive_canvas_before_output`,
  `retained_libwebp_reference_matches_full_and_cropped_rgb`,
  `opaque_lossy_low_crop_preserves_pixels_with_a_smaller_buffer`,
  `lossy_alpha_crop_fits_its_pixel_budget_and_releases_it_after_cancellation`;
  `webp_pipeline_tests::straight_alpha_webp_reaches_avif`,
  `still_webp_reaches_avif_and_untagged_color_requires_policy`;
  `tests/animated_input.rs::animated_webp_is_rejected`
  (`tests/fixtures/decoder-work/animated.webp`);
  `tests/decoder_work.rs::lossy_webp_crop_decodes_full_width_rows_from_the_top`,
  `lossless_webp_crop_is_small_but_reconstruction_is_not`. Through the public
  API: `supported_matrix::webp_lossy_still_is_accepted`,
  `webp_exif_orientation_is_applied_lossy_and_lossless`,
  `webp_animation_is_rejected_without_a_first_frame_fallback`,
  `webp_straight_alpha_input_keeps_alpha` (an engine-written transparent WebP
  read back through its embedded ICC), `webp_canvas_above_the_pixel_limit_is_rejected_from_the_header`.
- **PNG** — `crates/ferrisma-png/tests/conformance.rs` (differential verification against `png 0.18` across all color types, 1/2/4/8/16-bit depths, `PLTE`/`tRNS`, all 5 filter types on scalar/NEON/SSSE3/SSE4.1/AVX2, Adam7 interlacing, malformed/truncated/bad-CRC/APNG/unknown-critical hardening); `codecs::failure_tests::png_adapter_maps_every_codec_error_variant`, `png_sink_maps_every_encode_error_variant`, `codecs::tests::resource_failure_parity_across_adapters`. Through the public API (`tests/png_codec.rs`): `srgb_png_round_trips_losslessly_and_inspect_reports_metadata`, `color_precedence_and_refusals_follow_adr_0015_and_adr_0050`, `apng_unknown_critical_and_discarded_metadata_follow_adr_0042`, `sixteen_bit_and_hdr_png_preserve_precision_cicp_clli_and_mdcv`, `recipe_supports_png_input_output_overrides_and_xmp_focus`, `invalid_png_options_are_refused_before_decoding`, `sub_byte_grayscale_palette_trns_and_gray_alpha_decode_accurately`, `adam7_interlaced_png_reports_full_frame_fallback_and_respects_budget`, `png_limits_corruption_hidden_color_and_iccp_cap_match_contract`, `ten_bit_avif_promotes_to_sixteen_bit_png_under_follow_input`, and `cli_transcodes_png_end_to_end`.
- **JPEG XL** — the only reader (libjxl-rs): `pipeline_tests::jpeg_xl_icc_is_explicitly_transformed_and_encoded_from_a_full_frame`;
  `tests/decoder_work.rs::libjxl_rs_crop_reports_the_full_frame_fallback`;
  `ferrisma_jxl_decoder` unit tests `preserves_grayscale_and_alpha_association`,
  `rejects_layouts_outside_the_engine_contract_before_pixels`,
  `checks_pixel_limit_before_output`; `jxl_color_tests::rendered_icc_reproduces_known_samples_for_sdr_families`,
  `hdr_and_unverifiable_encodings_are_rejected`,
  `the_reader_agrees_with_jxl_oxide_on_xyb_rendered_into_display_p3` (jxl-oxide
  as a test-only cross-check);
  `orientation_tests::jpeg_xl_orientations_are_rendered_upright_for_every_crop`,
  `lossy_jpeg_xl_orientations_and_crops_through_libjxl_rs`,
  `multigroup_lossy_jpeg_xl_orientations_and_cross_group_crops`;
  `tests/decoder_work.rs::multigroup_lossy_jxl_oriented_crop_records_honest_full_frame_fallback`;
  `jxl_color_tests::unrecognized_hdr_icc_jxl_is_not_enum_and_fails_closed_via_profile_cicp`;
  `tests/animated_input.rs::animated_jpeg_xl_is_rejected`;
  `hardening_tests::workspace_jxl_unknown_colour_space_is_a_controlled_error`,
  `public_transcode_rejects_unknown_jxl_colour_space` (`MalformedInput`),
  `workspace_jxl_oversized_frames_layer_flood_and_allocator_cap_fail_with_true_errors`,
  `public_transcode_rejects_oversized_jxl_frames_layer_flood_and_allocator_cap`
  (`InputLimitExceeded` for oversized custom-size regular/reference frames and
  zero-duration layer floods, `ResourceExhausted` for the codec allocator cap);
  `jxl_alpha_tests::associated_alpha_is_unpremultiplied_by_libjxl`
  (premultiplied alpha, read under every policy and checked bit for bit
  against libjxl's step; until 2026-11-15 `associated_alpha_is_refused`). Through the public API:
  `supported_matrix::jpeg_xl_enum_rgb_is_typed_and_embedded_icc_needs_the_rendered_icc_policy`
  (`sample.jxl` under every policy, `tests/fixtures/parity/rgb-p3-icc.jxl`
  only under `UseRenderedIcc`; also pins the full-frame fallback; until
  2026-11-15 `jpeg_xl_rgb_needs_the_rendered_icc_policy`, which refused
  `sample.jxl` without `UseRenderedIcc`),
  `jpeg_xl_straight_alpha_is_kept_through_rendered_icc`,
  `jpeg_xl_grayscale_is_expanded_to_rgb_under_every_policy` (gray and
  gray+alpha, enum gray sRGB read under every policy; until 2026-11-15
  `jpeg_xl_grayscale_is_rejected_under_every_policy`, `UnsupportedColor`
  under `Strict`/`AssumeSrgbIfMissing` and `UnsupportedLayout` under
  `UseRenderedIcc`),
  `jpeg_xl_float_alpha_spot_and_extra_channels_are_rejected`,
  `jpeg_xl_animation_is_rejected`,
  `jpeg_xl_pq_and_hlg_are_rejected`,
  `jpeg_xl_pixel_limit_is_checked_before_decoding`. CMYK JPEG XL:
  `jpeg_xl_cmyk_is_rejected_as_a_layout` (`tests/fixtures/jxl-cmyk/cmyk_layers.jxl`,
  the conformance corpus's CC0 `cmyk_layers`, RGB plus a Black extra channel
  and alpha; [provenance](../tests/fixtures/jxl-cmyk/README.md)) expects
  `UnsupportedInput`, `UnsupportedLayout` under every policy, before pixel
  allocation. Behavior against the original: the original libjxl decodes the
  file (the Black channel arrives as an extra channel, and the corpus
  reference is that frame), and the decoder port reproduces the corpus
  reference within the corpus's tolerance (conformance record below,
  `cmyk_layers` pass). The refusal is therefore the engine's policy, not a
  decoder error: no CMYK-to-RGB conversion is defined for the Black channel,
  so the engine refuses it, as it refuses CMYK JPEG (ADR-0042). No
  bit-comparison with a C++ decoder of this file ran for this item (the
  libjxl submodule is not checked out here).
  External: the pinned JPEG XL conformance corpus passes 27/27 level-10 and
  24/24 level-5 entries on macOS ARM64; through the engine wrapper 32 accepted
  cases pass and 8 (animation, CMYK, spot colors, float samples) are rejected
  before pixel allocation ([record](../codecs/libjxl-rs/docs/CONFORMANCE.md)).
  Until 2026-11-15 these cases also ran on the jxl-oxide reader; its own
  tests (region requests, its allocation bound, its refusals) left with it.
- **AVIF** — `codecs::avif::tests::pinned_grid_and_twelve_bit_still_images_read_through_engine`,
  `explicit_nclx_ten_bit_rgb_is_normalized_and_reported_as_srgb`,
  `container_signal_that_contradicts_the_bitstream_is_rejected`;
  `codecs::avif_meta_tests::hdr_signals_are_reported_and_never_treated_as_srgb`,
  `records_mirror_before_rotation_association_order`,
  `rejects_ambiguous_and_unknown_essential_properties`,
  `oversized_icc_property_is_rejected_before_copy`;
  `orientation_tests::avif_irot_imir_match_libheif`,
  `avif_rotation_and_mirror_compose_in_association_order`;
  `tests/animated_input.rs::animated_avif_is_rejected`;
  `hardening_tests::upstream_libavif_corpus_returns_controlled_public_results`
  (every upstream libavif test file under all three color policies; pins
  `clap_irot_imir_non_essential.avif` and `colors-animated-8bpc.avif` as
  `UnsupportedInput`, the grid/alpha stills as accepted, and
  `colors_hdr_rec2020.avif`/`seine_hdr_rec2020.avif` as `UnsupportedColor`);
  `ferrisma_avif_read` unit tests `twelve_bit_native_fixture_emits_sixteen_bit_rgb`,
  `animation_is_not_accepted_as_a_still_image`,
  `coded_pixel_limit_reports_exact_sequence_geometry`. Through the public API:
  see [AVIF input](#avif-input-transforms-animation-channels-and-caps).
  The AV1 decoder is the dav1d port by default since 2026-11-22 (owner
  decision, ADR-0031); every test above runs through it with its expected
  values unchanged. Its evidence is bit identity with the libaom reference:
  `ferrisma_avif_read` `dav1d_and_libaom_decode_the_avif_corpus_identically`
  (every committed AVIF file, 95 on 2026-11-22, 81 decoded: YUV and alpha
  planes and RGB equal, the rest refused alike) and
  `both_decoders_reproduce_the_pinned_c_oracle` (the C libavif/libaom
  SHA-256 of seven fixtures, [record of 2026-11-11](benchmarks/M2-avif-input.md),
  unchanged); `codecs::avif::tests::dav1d_default_rows_equal_the_libaom_reference`
  for the engine rows; and stock dav1d, 994 of 994 (libavif-rs ADR 0062).
  Argon AV1 conformance was run on 2026-11-23 over the 2,763 streams of the
  default set: every configuration passes for the stock C dav1d and the port
  ([record](benchmarks/v1.0-argon-dav1d-2026-11-23.md)). This closes the
  exception to ADR-0025 point 1 recorded on 2026-11-22.

### AVIF input: transforms, animation, channels and caps

Checked in `AvifSource::new_bounded` (`src/codecs/avif.rs`) from the container
and the AV1 sequence header, before any pixel is decoded. Fixtures are
libavif's (`codecs/libavif-rs/upstream/libavif/tests/data/` and its Android
test assets) and the libheif orientation set (`tests/fixtures/orientation/`).

| Configuration | Behavior | Evidence (`supported_matrix::…` unless noted) |
| --- | --- | --- |
| `irot` and `imir`, all eight combinations | supported: reported as the source orientation and applied by the pipeline before crop; crops are upright display coordinates | `avif_irot_and_imir_are_applied_for_all_eight_orientations` (`avif-1…8.avif`, display size pinned by the crop bounds); `orientation_tests::avif_irot_imir_match_libheif` (pixels against libheif) |
| `imir` associated before `irot` | `UnsupportedInput`, `GeometricTransform`, "orientation, mirroring or clean-aperture transforms are not supported yet" | `avif_imir_before_irot_is_rejected` (`avif-5.avif` with the two `ipma` associations swapped); `codecs::avif_meta_tests::records_mirror_before_rotation_association_order` |
| `clap` (essential or not) | `UnsupportedInput`, `GeometricTransform`, same message | `avif_clean_aperture_is_rejected` (`clap_irot_imir_non_essential.avif`, Android `blue-and-magenta-crop.avif`) |
| Unknown essential property of an item the reader uses (primary, grid cells, alpha and its cells) | `UnsupportedInput`, `UnsupportedEssentialProperty`, "an essential container property is not supported: '…'" (since 2026-11-15; before, `MalformedInput` without a reason, corrected under #67). A broken property association (index outside `ipco`) stays `MalformedInput`. Alpha items and grid cells are checked since 2026-11-15 (ADR-0042 D1; before, libavif skipped such an alpha item and the image came out opaque, a grid cell surfaced as `MalformedInput`); a property of an item the reader never decodes (gain-map image, other auxiliary images) is not a reason to refuse | `avif_unknown_essential_property_is_refused_as_unsupported` (`avif-1.avif` with `pixi` renamed and marked essential), `avif_property_association_outside_ipco_is_malformed`; `codecs::avif_meta_tests::rejects_ambiguous_and_unknown_essential_properties`; `silent_drops::avif_alpha_item_with_an_unknown_essential_property_is_refused`, `avif_grid_cell_with_an_unknown_essential_property_is_refused`, `avif_unknown_essential_property_on_an_unused_item_is_not_a_refusal` |
| Image sequence (`avis`), with or without alpha, depth, audio, EXIF/XMP | `UnsupportedInput`, `Animation`, "animated input is not supported; only still images are decoded"; **no first-frame fallback** | `avif_image_sequences_are_rejected_without_a_first_frame_fallback` (five `colors-animated-*.avif` files and `alpha_video.avif`); `tests/animated_input.rs::animated_avif_is_rejected` |
| Monochrome (4:0:0) at 8, 10, 12 bits | supported since 2026-11-15 (owner decision, ADR-0043): libavif's `GRAY` output (the range-converted Y plane, equal bit for bit to each channel of its RGB output) expanded to RGB by the pipeline, as grayscale JPEG and JPEG XL; before, `UnsupportedInput`, `UnsupportedLayout`. Monochrome with an alpha item and with a gray ICC profile: **untested** (no fixture) | `avif_monochrome_is_expanded_to_rgb_at_every_depth` (Android `fox.*.monochrome.avif`; until 2026-11-15 `avif_monochrome_is_rejected_at_every_depth`); `ferrisma_avif_read::monochrome_gray_output_equals_each_channel_of_the_rgb_output`; `format_parity::gray_is_expanded_to_rgb_in_every_format_that_carries_it` |
| Color 4:2:0, 4:2:2, 4:4:4 at 8, 10, 12 bits | supported | `avif_eight_ten_and_twelve_bit_in_every_chroma_layout_are_accepted` (nine Android `fox.*.avif`) |
| Lossless identity-matrix RGB with Display P3 CICP (12/13/0, full range) | supported, converted to linear sRGB for resampling (Area and Lanczos3, F32 and F64Reference, full-frame and cropped, all three policies) | `resize_oracle::avif_identity_display_p3_matches_the_independent_resize_oracle` (`identity-display-p3.avif`, both backends) |
| Alpha auxiliary image with matching orientation | supported, straight. Identical `irot` and `imir` are applied to both items. Both can omit these properties for an unoriented image | `avif_alpha_and_grid_stills_are_accepted` (`abc_color_irot_alpha_irot.avif`, alpha read back from the WebP output). `orientation_tests::avif_matching_alpha_orientation_is_applied_to_pixels` (unoriented, quarter-turn and mirror pixels, both backends) |
| Rotation or mirroring of the selected alpha differs from the primary color item | `UnsupportedInput`, `GeometricTransform`, "AVIF alpha orientation does not match the primary color image". The check covers presence, value and order before decode. This includes files written by libavif through 1.3.0 that omit the alpha item's transform association. See [ADR-0031](adr/0031-workspace-libavif-input-experiment.md#amendment-log) | `avif_mismatched_alpha_orientation_is_rejected` (`abc_color_irot_alpha_NOirot.avif`, `clop_irot_imor.avif`, both backends). `orientation_tests::avif_mismatched_alpha_orientation_fails_before_pixel_decode` (missing mirror, rotation carried by alpha alone). `orientation_tests::avif_unequal_alpha_orientation_values_and_order_are_rejected` (angle, axis, order on both backends) |
| Grid stills | supported | `avif_alpha_and_grid_stills_are_accepted` (`color_grid_alpha_grid_shared_tiles.avif`, `sofa_grid1x5_420.avif`) |
| Gain map (`tmap`) | ignored: the SDR base image is read, no tone mapping; reported as `Discarded::GainMap` | `avif_gain_map_is_ignored_and_the_base_image_is_read` (`seine_sdr_gainmap_srgb.avif` under `Strict`) |
| Other extra channels | only alpha is read; depth auxiliary images occur only in the rejected sequence fixture (**untested** for stills); unknown non-essential properties and `pasp` of a used item are ignored and reported as `Discarded::UnknownContainerData`; a `sato` alternative is ignored without a signal ([audit](silent-drops-audit-2026-11-15.md), V6 to V8) | `discarded_report::avif::avif_properties_the_engine_does_not_interpret_are_reported`; `silent_drops::avif_sample_transform_alternative_is_ignored_today` |
| Constant-luminance BT.2020 matrix (code 10) | `UnsupportedInput`, `UnsupportedLayout` (**untested**, code path) | `codecs::avif_meta_tests::contradictory_container_and_bitstream_signals_fail_closed` (synthetic sequence header, internal error only) |
| Container `nclx` that contradicts the AV1 sequence header | `UnsupportedColor`, `ContradictoryColorSignals`, "container color information contradicts the coded bitstream" | `codecs::avif::tests::container_signal_that_contradicts_the_bitstream_is_rejected` (engine-written file, patched); `tests/color_signal_and_refusals.rs::contradictory_avif_color_signals_are_refused_with_their_reason` (`colors_sdr_srgb.avif` with its `nclx` matrix patched to 1) |
| PQ (`colors_hdr_rec2020.avif`, `colors_hdr_p3.avif`, `colors_hdr_srgb.avif`, `colors_wcg_hdr_rec2020.avif`, `seine_hdr_rec2020.avif`, `seine_hdr_srgb.avif`, `seine_hdr_gainmap_srgb.avif`, `cicp-pq-identity.avif`) | `UnsupportedColor`, `HdrTransfer`, under default `HdrPolicy::Refuse` (every `InputProfilePolicy` and both AV1 backends); supported via opt-in `HdrPolicy::Preserve` (10/12-bit AVIF or 10–16-bit JPEG XL) or `HdrPolicy::ToneMapToSdr` ([ADR-0047](adr/0047-hdr-pq-hlg-tone-mapping-and-reference-white.md)) | `avif_pq_is_rejected_under_every_policy`; `color_signal_and_refusals::avif_pq_and_hlg_are_refused_as_hdr_under_every_policy`; `tests/hdr_tone_mapping.rs` |
| HLG (`cicp-hlg.avif`, `cicp-hlg-limited.avif`, `cicp-p3-hlg.avif`) | `UnsupportedColor`, `HdrTransfer`, under default `HdrPolicy::Refuse` (every `InputProfilePolicy` and both AV1 backends); supported via opt-in `HdrPolicy::Preserve` or `HdrPolicy::ToneMapToSdr` (display- or scene-referred via `HlgReferenceMode`, [ADR-0047](adr/0047-hdr-pq-hlg-tone-mapping-and-reference-white.md)) | `color_signal_and_refusals::avif_pq_and_hlg_are_refused_as_hdr_under_every_policy`; `tests/hdr_tone_mapping.rs` |
| Embedded PQ/HLG ICC (`icc-pq.avif`, `icc-hlg.avif`) | `RenderedIccRequiresOptIn` without opt-in; `CicpBesideIcc` under `UseRenderedIcc`, both AV1 backends | `color_signal_and_refusals::embedded_hdr_icc_profiles_fail_closed_across_avif_and_jpeg_xl` |
| SDR CICP outside sRGB, Display P3 and linear sRGB, no ICC (`colors_text_wcg_sdr_rec2020.avif`, BT.2020 SDR) | `UnsupportedColor`, `UnsupportedColorEncoding` under `Strict`/`AssumeSrgbIfMissing`; `RenderedIccMissing` under `UseRenderedIcc` | `tests/color_signal_and_refusals.rs::sdr_cicp_outside_the_supported_families_is_refused_with_its_reason` |
| Container ICC | needs `UseRenderedIcc` (`RenderedIccRequiresOptIn` otherwise) | `avif_container_icc_needs_the_rendered_icc_policy` (`paris_icc_exif_xmp.avif`) |
| Container ICC beside `nclx` | follows MIAF since 2026-11-15 (owner decision): the profile governs color primaries and transfer, `nclx` matrix and range (libavif applies them in its YUV-to-RGB step); converted through the profile under `UseRenderedIcc` (`RenderedIcc`), `RenderedIccRequiresOptIn` otherwise. The `nclx` primaries and transfer are not used and not reported (the standard defines them as superseded, not as left-out information). Checked on what is refused before the change: `nclx` 2/2/6, which avifenc writes for an ICC source (`paris_icc_exif_xmp.avif`, `seine_sdr_gainmap_srgb_icc.avif`), and the agreeing 1/13/6 converted already; 1/1/6 and 12/13/6 were refused with `CicpBesideIcc`. The container is still checked against the AV1 sequence header (`ContradictoryColorSignals`) | `tests/avif_icc_nclx.rs::every_nclx_beside_an_icc_profile_converts_through_the_profile` (1/13, 1/1, 2/2, 12/13; equal rows for 1/13 against 1/1 and 2/2 against 12/13), `icc_tagged_files_need_the_rendered_icc_policy`; `format_parity::an_icc_profile_beside_nclx_governs_like_any_embedded_profile` |
| Signalled sRGB | passes every policy as `ColorSignal::Cicp`, as JPEG XL enum sRGB (until 2026-11-15 refused under `UseRenderedIcc` with `RenderedIccMissing`; working decision 2026-11-15, delegated, revisable by the owner) | `avif_signalled_srgb_passes_the_strict_policy` (`colors_sdr_srgb.avif`); `tests/color_signal_and_refusals.rs::rendered_icc_policy_without_a_profile_is_refused_with_its_reason`; `tests/format_parity.rs::typed_srgb_is_read_under_every_policy` |
| Rendered size, then coded sequence size, above `max_input_pixels` | `InputLimitExceeded` before decoding | `avif_pixel_limit_checks_the_rendered_and_the_coded_size`; `ferrisma_avif_read::coded_pixel_limit_reports_exact_sequence_geometry` |
| ICC property above the parser's cap | `UnsupportedColor` before the copy, no `RefusalReason` | `codecs::avif_meta_tests::oversized_icc_property_is_rejected_before_copy` (synthetic); `format_parity::oversized_icc_above_reader_cap_is_refused_alike_in_every_format` |
| AV1 decoder (since 2026-11-22) | the dav1d port by default; the libaom port with `TransformOptions::avif_decoder = AvifDecoder::Libaom` / `--avif-decoder=libaom`, no fallback between them; the report's `decoder=` is `libavif/dav1d` or `libavif/aom`; a nondefault choice with other input is `InvalidOptions` | `tests/report_backends.rs::avif_reader_is_reported`, `avif_decoder_choice_for_other_input_is_refused`; `tests/own_avif_cli.rs::cli_reads_avif_with_dav1d_by_default_and_libaom_on_request` (same output bytes) |
| Opt-in native planar YUV path (since 2026-12-08, [ADR-0046](adr/0046-chroma-aware-native-avif-yuv-pipeline.md)) | `NativeYuvPolicy::Disabled` by default (linear-light RGB). Explicit `GammaDomainStrict` / `GammaDomainOrFallback` (`--native-yuv=strict\|fallback`) stays in native 8/10/12-bit 4:2:0/4:2:2/4:4:4 YUV(A) for AVIF-to-AVIF when orientation is identity, no ICC transform applies, alpha is opaque or straight, depth and chroma subsampling match, matrix is a supported YCbCr matrix, and chroma siting is not reserved. Aligned crop-only runs `NativeYuvCropPassthrough`; odd-origin subsampled crop-only refuses with `ChromaPhaseRequiresResampling` in strict mode (or falls back to `LinearRgb` in fallback mode). Resize runs siting-aligned `NativeYuvPlanarResize`. Reported in `ProcessingReport::{native_yuv_policy, execution_path, avoided_rgb_materialization_bytes}` | `tests/native_avif_yuv.rs`, `refusal_reason_tests::every_refusal_reason_is_produced_by_a_fixture` |

## Discarded report

`ProcessingReport::discarded` (experimental; [ADR-0042](adr/0042-no-silent-loss-refuse-or-report.md)
D2, working decision 2026-11-15, delegated, revisable by the owner) names
each class of input information a successful transcode left out of a
correct picture, only when it applied to this input; the CLI's `report:`
line ends with `discarded=` and the names, comma-separated, or `none`
(the CLI's lower-case hyphenated names since 2026-11-16, for example
`discarded=exif,xmp,icc-profile`; the variant names before).
Every class has a test with a fixture that has it and one that does not
(`tests/discarded_report.rs`).

| `Discarded` | Reported when | Inputs |
| --- | --- | --- |
| `GainMap` | a gain map exists and the base image was read | AVIF `tmap`, JPEG MPF secondary image, JPEG XL `jhgm` |
| `Exif` | EXIF exists and was not preserved verbatim without stripping (under default `MetadataPolicy::DropAll`, always reported when present; under `RightsOnly` / `KeepSafe`, reported if any non-orientation tag/IFD1/GPS/MakerNote was stripped or if no EXIF block was written, absent when all non-orientation EXIF tags survived intact; [ADR-0052](adr/0052-selective-metadata-preservation.md)) | JPEG, WebP, PNG (`eXIf`, pre- or post-`IDAT`), AVIF item, JPEG XL box |
| `Xmp` | XMP exists, including extended XMP, and was not preserved verbatim without stripping (under default `MetadataPolicy::DropAll`, always reported when present; under `RightsOnly` / `KeepSafe`, reported if any property or extended XMP chunk was stripped or no XMP block was written, absent when all properties survived intact; [ADR-0052](adr/0052-selective-metadata-preservation.md)) | JPEG, WebP, PNG (`iTXt` `XML:com.adobe.xmp`), AVIF `mime` item, JPEG XL `xml ` |
| `OtherMetadata` | IPTC, comments, JUMBF, other JPEG application segments, a JFIF density other than 1:1 aspect, PNG `tEXt`/`zTXt`/`iTXt`/`pHYs`/`tIME`/`bKGD`/`sBIT`/`sPLT`/`hIST`/`eXIf`-adjacent metadata, other AVIF `mime`/`uri ` items, JPEG XL `jumb` | JPEG, PNG, AVIF, JPEG XL |
| `IccProfile` | an embedded profile, converted under `UseRenderedIcc` (or superseded by PNG `cICP`) and not written | JPEG, WebP, PNG (`iCCP`), AVIF, ICC-signalled JPEG XL |
| `UnknownContainerData` | data the format lets a reader ignore: AVIF properties of a used item the engine does not interpret (`pasp`, custom; HDR `clli`/`mdcv` are classified under `HdrMetadata`), unknown WebP chunks, unknown PNG ancillary chunks, unknown JPEG XL boxes | AVIF, WebP, PNG, JPEG XL |
| `JpegReconstructionData` | a `jbrd` box | JPEG XL |
| `Preview` | a preview frame | JPEG XL |
| `HiddenColor` | an input pixel of the processed region with alpha exactly 0 and nonzero color (written as transparent black, ADR-0014) | any RGBA/GrayAlpha input |
| `Unpremultiplied` | premultiplied alpha converted to straight by the decoder: libavif (`prem`), libjxl (`alpha_associated`, since 2026-11-15) | AVIF, JPEG XL |
| `PrecisionReduced` | the output holds fewer bits per sample than the input's color or alpha (since 2026-11-15 reported by the pipeline after the depth rule, not by the readers): any deep input to WebP, 16-bit (13 to 16) to AVIF, or an explicit depth below the input's (note: PNG admits `[8, 16]`, so 9–16-bit inputs promote to 16-bit PNG under `FollowInput` with zero precision loss) | PNG, AVIF, JPEG XL |
| `HdrDynamicRange` | HDR dynamic range (BT.2100 PQ or HLG) was tone-mapped into SDR linear-light sRGB under explicit `HdrPolicy::ToneMapToSdr` (since 2026-12-08, [ADR-0047](adr/0047-hdr-pq-hlg-tone-mapping-and-reference-white.md)); never reported on SDR inputs or under `HdrPolicy::Preserve` | PNG, AVIF, JPEG XL |
| `HdrMetadata` | HDR container metadata (`clli`/`cLLI`, `mdcv`/`mDCV`, or a non-standard JPEG XL `intensity_target`) could not be carried into the output (since 2026-12-09, [ADR-0047](adr/0047-hdr-pq-hlg-tone-mapping-and-reference-white.md)): absent when AVIF `clli` is preserved on AVIF-to-AVIF `Preserve`, when PNG `cLLI`/`mDCV` are preserved on PNG-to-PNG `Preserve`, or when JPEG XL `intensity_target` is preserved on JXL-to-JXL `Preserve`; reported whenever dropped across formats or by SDR tone mapping | PNG, AVIF, JPEG XL |

Not reported, and documented here instead (open under ADR-0042 D6): values
clipped to [0, 1] at quantization or inside moxcms' LUT path (not
detectable cheaply and exactly apart from resampling overshoot), JPEG XL
`intrinsic_size`, an XMP-only JPEG orientation and an AVIF `sato`
alternative.

## Color policy

| `InputProfilePolicy` / CLI | Behavior | Evidence |
| --- | --- | --- |
| `Strict` (default, no flag) | Accept only a typed signal the engine converts itself: sRGB, Display P3 or linear sRGB from AVIF `nclx` or a JPEG XL enum encoding (since 2026-11-15, owner decision, #222; the engine reads its own JPEG XL output under it); untagged or ICC-tagged input fails with `UnsupportedColor` | `pipeline_tests::missing_color_information_requires_an_explicit_override`, `signalled_srgb_avif_transcodes_under_the_strict_profile_policy`; `tests/format_parity.rs::the_engine_reads_its_own_jpeg_xl_output_with_default_settings`, `typed_srgb_is_read_under_every_policy` |
| `AssumeSrgbIfMissing` / `--assume-srgb` | Treat input as sRGB **only** when it reports neither ICC nor CICP; an ICC-tagged file still needs `--use-rendered-icc` | same tests; upstream corpus pins `paris_icc_exif_xmp.avif` as `UnsupportedColor` without `UseRenderedIcc` |
| `UseRenderedIcc` / `--use-rendered-icc` | A typed sRGB, Display P3 or linear sRGB signal without a profile is converted as under `Strict` (`ColorSignal::Cicp`; working decision 2026-11-15, delegated, revisable by the owner: the policy permits a profile conversion, it does not require one, so AVIF `nclx` and JPEG XL enum files get the same outcome under every policy); otherwise convert the decoder's rendered RGB ICC to the working space through `moxcms` (`icc`) with the **relative colorimetric** intent, set explicitly (owner decision 2026-11-15, [ADR-0016](adr/0016-working-color-space-and-transform-boundaries.md); matrix/TRC profiles are not affected by the intent, LUT profiles use their `A2B1` table); opaque RGB and RGB with straight alpha (the alpha sample bypasses the transform); since 2026-11-15 also gray and gray with straight alpha through a gray (`GRAY`) profile, whose tone curve moxcms applies into RGB (R = G = B); a profile of the other color space than the channels (RGB beside gray, gray beside RGB, CMYK beside RGB) is refused (`UnsupportedColor`, `IccColorSpaceMismatch`); unsupported profile classes (e.g. DeviceLink) fail closed (`UnsupportedColor`); premultiplied or unspecified alpha is rejected | `tests/icc_photo.rs::real_srgb_icc_photograph_matches_littlecms`, `photograph_as_display_p3_matches_littlecms_out_of_gamut`, `photograph_with_preference_lut_matches_littlecms`, `multi_photograph_icc_and_display_p3_corpus_matches_littlecms`, `real_lut16_profile_matches_littlecms_and_unsupported_luts_fail_closed`, `cross_format_display_p3_icc_photos_agree_across_webp_jxl_and_avif`; `tests/resize_oracle.rs::icc_tagged_straight_alpha_input_converts_color_and_keeps_alpha`; `cms::tests::malformed_and_hostile_profiles_are_controlled_errors`, `lut_profiles_convert_with_the_relative_colorimetric_table`, `real_lut_profiles_select_relative_colorimetric_and_match_littlecms`, `unsupported_lut_profile_classes_and_color_spaces_fail_closed`, `gray_profiles_convert_gray_into_rgb_like_moxcms`; `format_parity::a_gray_icc_profile_is_converted_by_its_tone_curve`, `an_icc_profile_of_the_other_color_space_is_refused` |
| PQ, HLG, unverifiable or contradictory signals | Under default `HdrPolicy::Refuse`: always `UnsupportedColor` (`HdrTransfer`, `CicpBesideIcc` for a `cicp` tag inside the profile that is HDR or contradicts it, `ContradictoryColorSignals`, `UnsupportedColorEncoding`); never reinterpreted as sRGB. Under explicit opt-in `HdrPolicy::Preserve` / `--hdr=preserve` (since 2026-12-09, [ADR-0047](adr/0047-hdr-pq-hlg-tone-mapping-and-reference-white.md)): typed full-range PQ (16) and HLG (18) inputs with BT.2020 (9), Display P3 (12), or sRGB (1) D65 primaries are resampled in optical linear light in their native primaries and written as 10/12-bit HDR AVIF (`nclx` + `clli`) or 10–16-bit HDR JPEG XL (enum CICP + `intensity_target`), recorded in `ProcessingReport::hdr_output`; WebP, 8/9-bit HDR requests, and SDR-only backends are refused with `HdrTransfer`. Under explicit opt-in `HdrPolicy::ToneMapToSdr` / `--hdr=tonemap`: typed PQ/HLG inputs are tone-mapped into linear-light sRGB (`ColorSignal::Cicp`, `Discarded::HdrDynamicRange`, `ProcessingReport::hdr_tone_mapping`, display-referred or scene-referred HLG via `HlgReferenceMode`). Unsupported HDR primaries/white points and embedded HDR ICC profiles stay refused (`HdrTransfer` / `CicpBesideIcc`) under all policies | `jxl_color_tests::hdr_and_unverifiable_encodings_are_rejected`, `unrecognized_hdr_icc_jxl_is_not_enum_and_fails_closed_via_profile_cicp`; `color_signal_and_refusals::avif_pq_and_hlg_are_refused_as_hdr_under_every_policy`, `embedded_hdr_icc_profiles_fail_closed_across_avif_and_jpeg_xl`; `tests/hdr_tone_mapping.rs`; `codecs::avif_meta_tests::contradictory_container_and_bitstream_signals_fail_closed`; `color_contract_tests::two_present_signals_require_explicit_precedence_even_when_both_look_srgb` |

Output is SDR sRGB by default, straight-alpha RGBA rows handed to the encoder
(ADR-0024, ADR-0030): 8-bit `u8`, or since 2026-11-15 `u16` at the output
depth (10 to 16 bits, ADR-0021 amendment). Under explicit `HdrPolicy::Preserve`
(since 2026-12-09, [ADR-0047](adr/0047-hdr-pq-hlg-tone-mapping-and-reference-white.md)),
HDR PQ/HLG inputs write 10/12-bit HDR AVIF or 10–16-bit HDR JPEG XL with
preserved primaries, transfer function, and supported HDR metadata (`clli` on
AVIF, `intensity_target` on JPEG XL); under `HdrPolicy::ToneMapToSdr`, HDR
inputs are tone-mapped to SDR sRGB.

## Format parity (ADR-0043)

One row per property that several input formats can carry; each cell is
the outcome for that format, and `tests/format_parity.rs` runs the row's
case for every format that has one (fixtures in `tests/fixtures/parity`,
provenance in its README). A dash means the format cannot carry the
property. Where the cells of a row differ, the last column names the
format reason (ADR-0043 D1, D5); a cell marked **untested** has no fixture
and is not claimed as supported.

| Property | JPEG | WebP | JPEG XL | AVIF | Format reason where cells differ | Test (`format_parity::…`) |
| --- | --- | --- | --- | --- | --- | --- |
| Gray | expanded to RGB (copy, R = G = B) | — | expanded | expanded (libavif `GRAY` output) | WebP: VP8/VP8L code RGB(A) only | `gray_is_expanded_to_rgb_in_every_format_that_carries_it` |
| Gray with alpha | — | — | expanded to RGBA, alpha kept | **untested** (no fixture; code path as JPEG XL through `GRAYA`) | JPEG has no alpha | `gray_with_alpha_is_expanded_to_rgba` |
| Gray ICC profile | converted by its tone curve under `UseRenderedIcc` (`RenderedIcc`); otherwise `RenderedIccRequiresOptIn` | — | same | **untested** (no fixture) | WebP's `ICCP` describes RGB data | `a_gray_icc_profile_is_converted_by_its_tone_curve` |
| ICC profile of the other color space | `IccColorSpaceMismatch` under `UseRenderedIcc` | not tested | cannot occur: the codestream requires a gray profile for gray channels | **untested** | JPEG XL validates the profile's color space itself | `an_icc_profile_of_the_other_color_space_is_refused` |
| Straight alpha | — | kept | kept | kept | JPEG has no alpha | `straight_alpha_is_kept_in_every_format` |
| Premultiplied alpha | — | — | converted to straight by libjxl's step, `Discarded::Unpremultiplied` | converted to straight by libavif's step, `Discarded::Unpremultiplied` | JPEG and WebP have no associated alpha. The outcome is the same; the arithmetic is each original's (ADR-0041 keeps each port identical with it), and they differ: libavif divides integers at the decoded depth, `min(round(c · max / a), max)`, and writes color 0 under alpha 0 (`avifRGBImageUnpremultiplyAlpha`); libjxl multiplies floats by `1 / max(a, 2⁻²⁶)` without rounding or clamping (`UnpremultiplyAlpha`), so lossy color above its alpha stays above 1 into the working space and nonzero color under alpha 0 becomes large (and is then written as transparent black and reported as `HiddenColor`, which AVIF never reports for it). A format (original) reason under ADR-0043 D1, not hidden | `premultiplied_alpha_is_converted_and_reported_alike`; `jxl_alpha_tests::associated_alpha_is_unpremultiplied_by_libjxl` |
| Typed sRGB, Display P3, linear sRGB | — | — | `Cicp` under every policy (enum encoding) | `Cicp` under every policy (`nclx`) | JPEG and WebP have no typed color signal, only ICC | `typed_srgb_is_read_under_every_policy`, `the_engine_reads_its_own_jpeg_xl_output_with_default_settings` |
| Typed HDR (PQ 16, HLG 18 with BT.2020, Display P3, or sRGB D65 primaries) | — | — | `HdrTransfer` by default (`HdrPolicy::Refuse`); preserved end-to-end as 10/12-bit HDR AVIF or 10–16-bit HDR JPEG XL under `HdrPolicy::Preserve` (`ProcessingReport::hdr_output`, refusing WebP / 8–9-bit with `HdrTransfer`); tone-mapped into linear-light sRGB under `HdrPolicy::ToneMapToSdr` with `ColorSignal::Cicp`, `Discarded::HdrDynamicRange`, and `hdr_tone_mapping` ([ADR-0047](adr/0047-hdr-pq-hlg-tone-mapping-and-reference-white.md)) | same | JPEG and WebP have no typed HDR CICP signal | `hdr_pq_and_hlg_are_refused_alike_under_default_policy`; `tests/hdr_tone_mapping.rs`; `color_signal_and_refusals::avif_pq_and_hlg_are_refused_as_hdr_under_every_policy`, `hdr_transfer_is_refused_with_its_reason_under_every_policy` |
| Typed signal outside those three | — | — | `UnsupportedColorEncoding`; `RenderedIccMissing` under `UseRenderedIcc` | same | as above | `typed_signal_outside_the_supported_families_is_refused_alike` |
| Typed signal without an H.273 code point (custom primaries or white point, gamma) | — | — | the exact profile libjxl synthesizes: `RenderedIccRequiresOptIn`, converted under `UseRenderedIcc` | cannot be signaled | `nclx` has only code points | `jxl_color_tests::rendered_icc_reproduces_known_samples_for_sdr_families` (enum files), source review |
| Embedded ICC profile | `RenderedIccRequiresOptIn`; converted under `UseRenderedIcc`, `Discarded::IccProfile` | same | same | same | — | `embedded_icc_needs_the_rendered_icc_policy_in_every_format` |
| Embedded HDR ICC profile (PQ/HLG `cicp` tag) | `RenderedIccRequiresOptIn` without opt-in; `CicpBesideIcc` under `UseRenderedIcc` | same | same | same | — | `embedded_hdr_icc_profiles_are_refused_alike`; `color_signal_and_refusals::embedded_hdr_icc_profiles_fail_closed_across_avif_and_jpeg_xl` |
| ICC profile beside a typed signal | — | — | cannot occur: a codestream signals an enum or a profile | the profile governs (MIAF), same outcome as an embedded profile, whatever the `nclx` primaries and transfer | JPEG and WebP have no typed signal; JPEG XL has one color encoding | `an_icc_profile_beside_nclx_governs_like_any_embedded_profile` |
| `cicp` tag inside the profile that contradicts it | `CicpBesideIcc` under `UseRenderedIcc` | same code path, no fixture | same code path, no fixture | same code path, no fixture | — (one rendered-ICC stage for every format) | `a_contradicting_cicp_tag_inside_the_profile_is_refused` |
| Orientation | EXIF, applied by the pipeline | EXIF, applied by the pipeline | codestream, rendered upright by libjxl | `irot`/`imir`, applied by the pipeline | the outcome is the same exact permutation; libjxl applies the codestream orientation itself, as its API does by default | `orientation_is_applied_before_crop_in_every_format` |
| Animation | — | `Animation` | `Animation` | `Animation` | JPEG cannot animate | `animation_is_refused_alike` |
| Bit depth (input; the output columns are in Outputs) | 8 | 8 | 1 to 16 (integer), kept to 16 in JPEG XL output, 12 in AVIF, 8 in WebP | 8, 10, 12, kept in AVIF and JPEG XL output, 8 in WebP | one rule for every output: the largest depth the output admits that is at most the input's (owner decision of 2026-11-15); `PrecisionReduced` exactly when it is below. WebP is 8-bit by its format (VP8/VP8L); AV1 ends at 12 bits | `depth_follows_the_input_in_every_output` |
| Metadata discards: EXIF | `Discarded::Exif` when present (even after orientation is applied); absent when clean | same | same | same | — | `metadata_exif_discard_is_reported_only_when_present_in_every_format` |
| Metadata discards: XMP | `Discarded::Xmp` when present (including extended XMP); absent when clean | same (`XMP ` chunk) | same (`xml ` box) | same (`mime` item) | — | `metadata_xmp_discard_is_reported_only_when_present_in_every_format` |
| Metadata discards: ICC | `Discarded::IccProfile` when present under `UseRenderedIcc`; absent when untagged | same | same (absent for enum-only codestreams) | same (absent for `nclx`-only files) | — | `metadata_icc_discard_is_reported_only_when_present_in_every_format` |
| Metadata discards: Preview | — | — | `Discarded::Preview` when `have_preview` is set; absent otherwise | — | only JPEG XL defines a codestream-level preview frame; JPEG EXIF thumbnails are part of `Exif`, WebP carries a single still image chunk, and AVIF has no preview-frame class | `metadata_preview_discard_is_reported_only_when_present` |
| Oversized ICC profile (> 4 MiB, up to 16 MiB) | `RenderedIccRequiresOptIn` under `Strict`/`AssumeSrgbIfMissing`; `UnsupportedColor` (no reason) under `UseRenderedIcc` (CMS 4 MiB cap) | same | same | same | — | `oversized_icc_above_cms_cap_is_refused_alike_in_every_format` |
| Oversized ICC profile (> 16 MiB) | — | `UnsupportedColor`, no reason under every policy (rejected at open before copy via `CodecFailure::ProfileTooLarge`) | same | same | JPEG cannot exceed 16 MiB in APP2 (`255 × 65,519 = 16,707,345` B < 16 MiB; format reason) | `oversized_icc_above_reader_cap_is_refused_alike_in_every_format` |
| `max_input_pixels` exceeded | `InputLimitExceeded`, no reason before decoding under every policy (`transcode_with`, `Engine::run`, `inspect`) | same (`transcode_with`, `Engine::run`, `inspect`) | same (`transcode_with`, `Engine::run`, plus oversized internal regular/reference frames) | same (`transcode_with`, `Engine::run`, plus coded sequence and alpha `ispe`/sequence-header limits) | `inspect` supports JPEG and WebP only (`src/pipeline.rs`) | `max_input_pixels_exceeded_is_refused_alike_in_every_format` |
| Resource exhaustion (budget, allocation, thread spawn; #491) | `ResourceExhausted`, no reason (managed budget via `transcode_with`; adapter OOM/thread-spawn mappings and engine worker spawn failure in unit parity) | same (libwebp reports both OOM and worker spawn failure as `VP8_STATUS_OUT_OF_MEMORY`) | same, plus codec-internal allocation cap via `jxl-skinny-allocator-cap.jxl` through `transcode_with` | same (dav1d/libaom allocation and thread-spawn failures) | only JPEG XL's capped codec allocator can be tripped by input bytes alone; OS allocation and thread-spawn failures cannot be induced by input bytes in JPEG, WebP, or AVIF | `resource_exhaustion_is_reported_alike_in_every_format`; `codecs::tests::resource_failure_parity_across_adapters` |
| Truncated input | `MalformedInput`, no reason (empty, truncated header under every policy; mid-file and `-2` byte tail under accepting policy) | same (lossy and lossless) | same (lossy and lossless) | same | — | `truncated_input_is_malformed_in_every_format` |
| Opt-in canvas padding (`ExtendOptions`, [ADR-0056](adr/0056-canvas-extend-padding.md)) | `Solid` opaque/translucent and `Edge` applied after crop, resize, and sharpen in `O(1 row)` memory; JPEG outputs refuse translucent `Solid` (`a < 255`) with `UnsupportedOutputAlpha` (no alpha channel) | same (`Solid` translucent promotes to RGBA on WebP, PNG, AVIF, JXL) | same (`Edge` works verbatim on HDR `Preserve`; `Solid` refused on HDR `Preserve` with `HdrTransfer`, accepted under `ToneMapToSdr`) | same (non-zero `extend` refuses `NativeYuvPolicy::GammaDomainStrict` with `NativeYuvPrecondition`, falls back to `LinearRgb` under `GammaDomainOrFallback`) | JPEG cannot carry alpha (`UnsupportedOutputAlpha`) | `tests/extend.rs` |

## Outputs

| | AVIF, libavif/AOM (the only AVIF writer; rav1e until 2026-11-15) | still WebP | still PNG | JPEG XL |
| --- | --- | --- | --- | --- |
| Feature / selection | `avif-write`; `.avif`; `AvifOptions` (`--avif-*`) | `webp-write`; `.webp`; `WebpOptions` (`--webp-*`) | `png-write`; `.png`; `PngOptions` (`--png-compression=`, `--png-filter=`, `--png-depth=`) | `jpeg-xl-write`; `.jxl`; `JpegXlOptions::Lossy { distance, depth }` (default 1.0, `--jxl-distance=`) or `Lossless { effort: 2, depth }` (`--jxl-lossless`); `--jxl-depth=` |
| Bit depth (since 2026-11-15, owner decision; ADR-0021 amendment) | the input's: 8, 10 or 12 (16-bit input becomes 12, as `avifenc` writes a 16-bit PNG); `depth: Some(8 \| 10 \| 12)` / `--avif-depth=` explicit. Samples quantized at that depth by the engine, `u16` rows, libavif's RGB to YUV at that depth. Until 2026-11-15: 8 or 10 with 8-bit content | 8 (the format's limit); a deeper input reports `PrecisionReduced` | 8 or 16 (`BitDepth::FollowInput` keeps ≤8-bit at 8 and promotes 9–16-bit inputs losslessly to 16-bit PNG; explicit `BitDepth::Exact(8 \| 16)` / `--png-depth=8\|16`) | the input's, 8 to 16 integer bits (`cjxl`'s rule), `depth` in either `JpegXlOptions` variant / `--jxl-depth=`; lossless color or any alpha above 12 bits is written as the ISOBMFF container with a `jxll` box (codestream level 10), as `cjxl` does; byte-identical with `cjxl` at 10, 12 and 16 bits (`jxl_output_tests::deep_output_equals_the_original_cjxl_bytes`) |
| Chroma | 4:4:4 (default), 4:2:2, or 4:2:0 (`chroma`, `--avif-chroma=`) | lossy YUV 4:2:0 / lossless ARGB | RGB or RGBA (lossless, no subsampling) | lossy: XYB VarDCT, no subsampling, patches off (equals `cjxl --patches=0 -e 7`); lossless: RGB Modular |
| Quality | `quality` 0–100 (default 60), libavif's integer scale unchanged (`--avif-quality=`) | `WebpOptions::Lossy { quality 1–100 (default 75), method }` (`--webp-quality=`) or `Lossless { level 0–9 }` (`--webp-level=`) | lossless; compression effort `PngCompression::{Fastest, Fast, Balanced (default), Best, Level(0..=9)}` and scanline filter `PngFilter::{Adaptive (default), None, Sub, Up, Average, Paeth}` | lossy: Butteraugli distance 0.05 to below 3.0; `--avif-*`/`--webp-*`/`--png-*` are rejected |
| Speed | `speed` 0–10 (AOM `cpu-used`, default 6, `--avif-speed=`) | lossy: libwebp `method` 0 (fastest)–6, default 4 (`--webp-method=`); lossless uses the level | selected by `PngCompression` (`Fastest` uses `fdeflate`, `Fast`/`Balanced`/`Best`/`Level(0..=9)` use `flate2` + `zlib-rs`) | fixed: effort 7 lossy, effort 2 lossless |
| Alpha | auxiliary item at `alpha_quality` (0–100, default 60, `--avif-alpha-quality=`; its own setting since 2026-11-15, it does not follow `quality`), omitted when opaque or flattened | straight alpha (omitted when opaque or flattened) | straight alpha (`TruecolorAlpha` color type 6; opaque RGB and chromatically flattened `GrayAlpha` write `Truecolor` color type 2; opaque `Gray` and achromatically flattened `GrayAlpha` write `Grayscale` color type 0, 8- or 16-bit) | unassociated (straight) alpha at the color depth (8 bits until 2026-11-15), coded losslessly in both profiles (lossy since 2026-11-12); lossy replaces color under zero alpha (libjxl's `keep_invisible` default); fully opaque or flattened alpha is omitted by the engine in both |
| Color signaling | SDR: AV1 header 1/13/6 full range **and** container `colr nclx`; HDR (`HdrPolicy::Preserve`, 10/12-bit): preserved primaries (`9`/`12`/`1`), transfer (`16`/`18`), full-range matrix (`9` for BT.2020, `1` for P3/sRGB), and `clli` when present in input | embedded sRGB ICC (SDR-only; refused with `HdrTransfer` under `HdrPolicy::Preserve` on HDR inputs) | SDR: `sRGB` chunk (relative colorimetric); HDR (`HdrPolicy::Preserve`, 16-bit): `cICP` (primaries `9`/`12`/`1`, transfer `16`/`18`, matrix `0`, full range) plus `cLLI` and `mDCV` when present in input | SDR: enum sRGB (lossy: XYB-encoded); HDR (`HdrPolicy::Preserve`, 10–16-bit lossy or lossless): enum D65 BT.2100/P3/sRGB + PQ/HLG transfer and preserved/standard `intensity_target` |
| Metadata | default `MetadataPolicy::DropAll`: source EXIF/XMP/ICC not copied (no `Exif`/`mime` item, no `prof` `colr`); orientation applied, no `irot`/`imir`/`clap` written. Opt-in `MetadataPolicy::RightsOnly` / `KeepSafe` ([ADR-0052](adr/0052-selective-metadata-preservation.md)): attaches sanitized `Exif` (4-byte offset 0 + raw TIFF, `Orientation` omitted, `irot`/`imir` cleared) and `mime` (`application/rdf+xml`) items | default `DropAll`: source EXIF/XMP dropped, only the engine's sRGB `ICCP` chunk; orientation applied. Opt-in `RightsOnly` / `KeepSafe`: muxes sanitized `EXIF` and `XMP ` RIFF chunks with `VP8X` flags (`0x08`/`0x04`) | default `DropAll`: source EXIF/XMP/`tEXt`/`iTXt`/ICC not copied; orientation applied, written upright. Opt-in `RightsOnly` / `KeepSafe`: emits sanitized `eXIf` (raw TIFF) and uncompressed `iTXt` (`XML:com.adobe.xmp`) chunks before `IDAT` | default `DropAll`: raw codestream, orientation applied (written as 1), no EXIF/XMP boxes. Opt-in `RightsOnly` / `KeepSafe`: wraps codestream in ISOBMFF container (`JXL `, `ftyp`, `Exif` with 4-byte offset 0 + raw TIFF, `xml `, `jxlc`) when metadata is emitted |
| Materialization | bounded RGB(A) conversion strip (`min(height, 64 × min(threads, 8))` rows; 3 ch opaque / 4 ch alpha, 1 B/sample at 8 bits or 2 B/sample deeper; issue #60, full RGBA frame before 2026-11-27) plus libavif YUV(A) planes (1 or 2 B/sample), reserved before encoding; encoded output briefly twice | ARGB frame and lossy planes reserved | streaming `O(width)` scanlines (`encoder_output_frame_bytes = 0`, zero full-frame materialization) | lossless: the measured one-shot peak, 76 bytes per pixel of opaque RGB including the input frame (scaled by 4/3 with alpha, derived, not measured), at least the codec planes known from the source path; lossy: input frame plus a source-derived codec estimate; reserved before encoding |
| Determinism | bytes can depend on thread count and host | bytes do not depend on `encoder_threads` (`webp_output_tests::webp_bytes_and_managed_memory_are_the_same_for_every_encoder_thread_count`) | fully deterministic across targets and thread counts | both profiles byte-identical with the C++ encoder on the port's recorded requests (macOS AArch64) |
| Threads (`encoder_threads` is the most threads the encoder may run; an encoder control, so each output uses what its original can, ADR-0043 D4) | `Threads::Automatic` or 1–256, passed to libavif as its thread limit; the report states the count | `Threads::Automatic` or 1–256; libwebp has a switch (`thread_level`), not a count: any count above one turns it on and the report states 2, libwebp's limit (since 2026-12-03, ADR-0030; every count but one was refused before). The second thread runs half of the lossy analysis, the alpha plane beside the lossy picture, and half of the configurations a lossless search tries (level 9, and level 8 for a palette picture; the other levels try one and stay on one thread). Encoder scratch outside the budget can grow: a level 9 search then holds two encoders | single-threaded (`MAX_THREADS = 1`); counts above 1 are capped to 1 and reported in `ProcessingReport::encoder_threads` | `Threads::Automatic` or 1–256; lossy output can use up to the number of 64×64 tiles, and lossless output (since 2026-12-23) up to the number of 256×256 groups, in the image or largest streaming DC group. The report states the actual worker count, or 1 for caller-thread encoding (a single tile or group, or a ceiling of one). Extra worker scratch is estimated and reserved from the budget. Output bytes are identical across thread counts (ADR-0039) |
| `max_output_bytes` | checked against the libavif output buffer before copying | checked while collecting encoded chunks and when assembling the container | checked incrementally on every chunk and zlib output block while streaming | both profiles check while draining bytes from libjxl |

**AVIF reference build** (owner decision of 2026-11-15, #203; libavif-rs
[ADR 0056](../codecs/libavif-rs/docs/adr/0056-dispatch-hand-translated-aom-simd-through-translated-rtcd.md)).
The AVIF port (writer and reader) is gated against libavif and libaom built with
`-ffp-contract=off`, one reference for AArch64 and x86-64. A libavif built
with the compiler's default contraction (Apple clang fuses the RGB-to-YUV
sums of `reformat.c` on AArch64) can write different bytes from the same
pixels; that build is not the reference.

**JPEG XL lossy output is distance 1.0 with patches off** (owner decision
2026-11-15, [ADR-0039](adr/0039-jpeg-xl-output-through-the-workspace-encoder.md)).
Measured cost, from the original `cjxl -e 7`: none above 8 groups of 256×256
pixels (its default skips patches there too); 1.1× to 3.8× larger below, on
generated text-like images; photographs unchanged
([record](benchmarks/v1.0-jxl-patches-cost-2026-11-15.md)).

**Native encoder settings since 2026-11-15** (owner decision, ADR-0043
D4): each output has its encoder's own settings on its own scale
(`AvifOptions`, `WebpOptions`, `JpegXlOptions`), and the settings of another
output must stay at their defaults. The AVIF defaults are `avifenc`'s for
8-bit input (quality 60, alpha quality 60, speed 6, 8 bits, 4:4:4; sources
in ADR-0037), the WebP defaults libwebp's (quality 75, method 4).
**One AVIF quality scale since 2026-11-15:** `quality` and `speed` go
unchanged to libavif. A quality tuned for the former rav1e encoder is not
comparable: at equal SSIMULACRA2 on the recorded photographs, rav1e 70/80/90
matched roughly libavif 50/55/78; at `--quality=80` on the 800×533 flower,
rav1e wrote 55,682 bytes (SSIMULACRA2 77.455) and libavif 10-bit 100,512
bytes (88.307) ([evidence](benchmarks/M2-avif-encoder-default-evidence-2026-11-12.md)).
The default `quality` was 75 at 10 bits until the native options of
2026-11-15 (#216); it is 60 at 8 bits since.

Evidence through the public API (`supported_matrix::…`): libavif —
`libavif_is_the_default_avif_encoder_at_avifenc_defaults_with_nclx` (encoder name
`libavif/aom`, `libavif-rs/aom` until 2026-11-16, `av1C` 8-bit 4:4:4, `colr nclx` 1/13/6 full range, no alpha
item when opaque, read back under `Strict`),
`libavif_writes_ten_bit_and_420_on_request`,
`libavif_alpha_quality_is_its_own_setting`,
`libavif_writes_an_alpha_item_only_for_transparent_input`,
`libavif_quality_alpha_quality_speed_and_depth_ranges` (0–100, 0–100, 0–10,
depth 8/10, each rejection with libavif's reason),
`avif_output_drops_source_metadata_and_writes_upright_pixels`,
`output_byte_limit_applies_at_the_exact_byte_for_avif`,
`avif_settings_select_avif_output` (until 2026-11-16
`avif_settings_conflict_with_other_outputs`: AVIF settings beside another
output were refused, "encoder options do not match the selected output
format"; since then the settings are one `OutputSettings` value that selects
the output; the rav1e cases and the encoder selection were removed with
rav1e on 2026-11-15); WebP —
`webp_lossy_and_lossless_carry_srgb_icc_and_no_exif_or_xmp` (`VP8 `/`VP8L`
plus `ICCP`, no `EXIF`/`XMP `, read back through the ICC),
`webp_straight_alpha_output_in_both_profiles` (`ALPH` for lossy),
`webp_quality_method_and_level_ranges`,
`silent_drops::webp_lossy_methods_are_libwebps_own_and_distinct`
(`avif_settings_with_webp_output_are_mismatched_options` was removed on
2026-11-16 with the state it refused); JPEG XL —
`jpeg_xl_output_is_a_raw_codestream_that_reads_back` (the reader, and jxl-oxide as a test-only independent decoder),
`jpeg_xl_output_keeps_straight_alpha_in_both_profiles`,
`jpeg_xl_output_is_written_upright`,
`jpeg_xl_distance_and_effort_are_checked_before_decoding`
(distance 0.05 and 2.99 accepted, 0.049 and 3.0 rejected, effort 3 rejected;
until 2026-11-16 `jpeg_xl_distance_effort_and_foreign_settings_are_checked_before_decoding`,
which also rejected AVIF settings with JPEG XL output),
`output_byte_limit_applies_at_the_exact_byte_for_webp_and_jpeg_xl`.
The AVIF alpha quality and the materialization rows are
read from the code (`src/own_avif.rs`, `src/webp_sink.rs`, `src/jxl_sink.rs`)
and pinned by the unit tests below, not by the public-API cases.

Evidence: AVIF/libavif — `crates/ferrisma-libavif/tests/encode.rs`
(`encodes_what_ferrisma_produced_with_the_same_color_signals`,
`straight_alpha_survives_the_encode`, `invalid_settings_are_rejected_before_decoding`,
`frame_preflight_counts_odd_chroma_and_alpha_planes`,
`backend_enforces_the_requested_output_limit`,
`own_encoder_facade_handles_reference_batch_and_invalid_settings`,
`independent_oriented_avif_reference_reaches_own_encoder`);
`tests/own_avif_cli.rs::cli_writes_avif_through_libavif_at_either_depth`;
`hardening_tests::api_rejects_invalid_quality_and_mismatched_input_format`.
`pipeline_tests::produced_avif_is_accepted_by_an_independent_decoder`
(the `avif_sink_tests` of rav1e were removed with it).
The signaling and alpha-quality differences were observed with FFmpeg/libdav1d,
libheif and rav1d in the evidence record above. WebP —
`webp_output_tests::still_webp_outputs_decode_with_straight_alpha_and_srgb_metadata`,
`webp_output_frame_and_file_limits_fail_before_retaining_result`,
`lossy_converted_planes_are_reserved_before_encoding`. JPEG XL —
`jxl_output_tests::sink_round_trips_exactly_through_the_workspace_decoder`,
`sink_round_trips_exactly_through_jxl_oxide`,
`oriented_input_is_written_upright_with_orientation_one`,
`rejects_requests_outside_the_admitted_profile_before_allocating`,
`facade_rejects_unadmitted_settings_before_decoding` (until 2026-11-16
`facade_rejects_mismatched_and_disabled_settings_before_decoding`),
`input_frame_and_measured_lossless_peaks_are_reserved`,
`lossless_output_equals_the_original_cjxl_bytes`; lossy —
`jxl_lossy_tests::lossy_output_decodes_within_the_pinned_error` (one-shot and
streaming), `the_workspace_decoder_agrees_with_jxl_oxide`,
`photograph_thumbnail_decodes_near_the_finished_rows`,
`oriented_input_is_written_upright_with_orientation_one`,
`real_alpha_encodes_and_opaque_alpha_is_omitted_by_the_sink`,
`lossy_alpha_decodes_exactly_and_color_within_the_pinned_error` (one-shot and
streaming), `the_workspace_decoder_reads_straight_alpha_exactly`,
`transparent_input_encodes_with_exact_alpha`,
`text_like_content_encodes_with_patches_off`,
`text_like_input_encodes_with_patches_off`,
`distances_outside_the_admitted_range_are_rejected_before_allocating`,
`input_frame_and_codec_estimate_are_reserved`,
`the_output_limit_applies_at_the_exact_byte`;
`tests/jxl_cli.rs::transparent_and_text_like_input_encode_to_lossy_jpeg_xl_by_default`;
the `ferrisma-jxl-encoder` unit tests
([ADR-0039](adr/0039-jpeg-xl-output-through-the-workspace-encoder.md)).
Lossy output always turns libjxl's patch search off, so text-like content
encodes; its size cost against libjxl's default is not measured. Since
2026-11-13 the engine reads its own transparent lossy output back with
`--use-rendered-icc`: the rendered-ICC stage accepts RGBA with straight
alpha, and the reader declares straight alpha only when the alpha channel
is not associated (#222,
[ADR-0015](adr/0015-typed-output-color-signals.md)). Whether the default
`Strict` policy should read that output (XYB with enum sRGB) was decided by
the owner on 2026-11-15 (#222): it does, and the engine reads its own JPEG XL
output under the default options. Evidence:
`jxl_alpha_tests::rendered_icc_reads_engine_written_straight_alpha`,
`strict_policy_reads_engine_written_jpeg_xl` (until 2026-11-15
`strict_policy_still_refuses_engine_written_jpeg_xl`),
`associated_alpha_is_unpremultiplied_by_libjxl` (until 2026-11-15
`associated_alpha_is_refused`).

Lossless JPEG XL output is chunked like the original's default since
2026-11-15 (#223, ADR-0039 amendment; the default budget, 256 MiB then,
was 1 GiB from a later owner decision of 2026-11-15 and is 2 GiB since the
owner decision of 2026-11-16, ADR-0004 amendments): above 8 groups the encoder works one 2048x2048 DC
group at a time, and the file equals `cjxl -d 0 -e 2 -x
color_space=RGB_D65_SRG_Rel_SRG` (`jxl_output_tests::lossless_output_equals_the_original_cjxl_bytes`).
The sink reserves the measured peak of that path, and the lossy sink the
measured peak of its encode, since 2026-11-16 as one model per mode, alpha
and depth fitted 10 % above every peak on record, photographs and noise
([record](benchmarks/v1.0-jxl-encoder-memory-2026-11-16.md); before, the
lossless model of [2026-11-15](benchmarks/v1.0-jxl-lossless-chunked-memory-2026-11-15.md)
was up to about 10 % below measured 12.2 MP peaks, and lossy reserved a
source-derived estimate at a tenth of its peak). Under the default 2 GiB
the largest opaque 8-bit lossless output is 125.8 MP. Larger requests
fail with `BudgetExceeded` (`ResourceExhausted`, "managed buffer needs …")
before encoding
(`supported_matrix::default_budget_rejects_lossless_jpeg_xl_above_about_126_megapixels`:
an 11300×11200 request; at 1 GiB it was `…_above_about_49_megapixels`,
7100×7000, and at 256 MiB `…_above_about_3_7_megapixels`, 1920×1920).

What the JPEG XL encoder's reservation admits under the default 2 GiB
`--budget-mb` (since 2026-11-16; encoder side: the engine's frame plus the
codec reservation, which together are the modeled peak; the decoder and
resampling buffers of the input come on top). "At 1 GiB" gives the limit
under the default from 2026-11-15 to 2026-11-16 with the same model; the
models are `LOSSLESS_PEAK` and `LOSSY_PEAK` (`PeakModel` in
`src/jxl_sink.rs`), and the largest admitted pixel count is
`(budget - constant - (first + second DC group term) × 2048²) / frame term`:

| Output | Largest output at 2 GiB | At 1 GiB | Inside the measured range (up to 24 MP)? | Source of the reservation |
| --- | ---: | ---: | --- | --- |
| JPEG XL lossless, opaque | 125,829,120 px (≈ 11217×11217) | 49,133,275 | no: extrapolated, 5.2 times the largest measurement | measured peak + 10 %: 87 B/px + 12 MiB one-shot; 14 B/px + 51 B/px of the first DC group + 38 B/px of the second + 12 MiB streaming |
| JPEG XL lossless, with alpha | 97,779,712 px (≈ 9888×9888) | 30,670,848 | no: extrapolated, 4.1 times | measured peak + 10 %: 119 B/px + 12 MiB one-shot; 16 B/px + 69 B/px of the first DC group + 67 B/px of the second + 12 MiB streaming |
| JPEG XL lossless, opaque above 8 bits (`u16` frame) | 69,031,253 px (≈ 8308×8308) | 24,292,010 | no: extrapolated, 2.9 times | measured peak + 10 %: 111 B/px + 12 MiB one-shot; 24 B/px + 58 B/px of the first DC group + 56 B/px of the second + 12 MiB streaming |
| JPEG XL lossless, with alpha above 8 bits (`u16` frame) | 45,520,534 px (≈ 6746×6746) | 13,939,892 | no: extrapolated, 1.9 times (the 1 GiB limit was inside) | measured peak + 10 %: 135 B/px + 12 MiB one-shot; 34 B/px + 71 B/px of the first DC group + 69 B/px of the second + 12 MiB streaming |
| JPEG XL lossy, opaque | 159,849,585 px (≈ 12643×12643) | 40,544,938 | no: extrapolated, 6.7 times | measured peak + 10 %: 100 B/px + 20 MiB one-shot; 9 B/px + 102 B/px of the first DC group + 62 B/px of the second + 20 MiB streaming |
| JPEG XL lossy, with alpha | 123,160,017 px (≈ 11097×11097) | 25,547,124 | no: extrapolated, 5.1 times | measured peak + 10 %: 143 B/px + 20 MiB one-shot; 11 B/px + 114 B/px of the first DC group + 70 B/px of the second + 20 MiB streaming |
| JPEG XL lossy, opaque above 8 bits (`u16` frame) | 89,391,104 px (≈ 9454×9454) | 22,282,240 | no: extrapolated, 3.7 times (the 1 GiB limit was inside) | measured peak + 10 %: 103 B/px + 20 MiB one-shot; 16 B/px + 103 B/px of the first DC group + 63 B/px of the second + 20 MiB streaming |
| JPEG XL lossy, with alpha above 8 bits (`u16` frame) | 54,190,407 px (≈ 7361×7361) | 11,240,734 | no: extrapolated, 2.3 times (the 1 GiB limit was inside) | measured peak + 10 %: 143 B/px + 20 MiB one-shot; 25 B/px + 114 B/px of the first DC group + 70 B/px of the second + 20 MiB streaming |
| AVIF above 8 bits | bounded RGB(A) conversion strip (`min(height, 64 × min(threads, 8))` rows at 6 B/px opaque / 8 B/px alpha, since 2026-11-27, issue #60; full 8 B/px RGBA frame before) plus YUV(A) planes at 2 B/sample (the writer's `required_frame_bytes`); AOM's own memory is opaque | | | source-derived; historical 2026-11-16 measurements under the pre-streaming full-frame formula ran 2.4 to 9 times that reservation ([record](benchmarks/v1.0-jxl-encoder-memory-2026-11-16.md#avif-and-webp-writers-indicative)), updated strip formula recorded in ADR-0037 |

The JPEG XL limits are measured on one host (macOS AArch64), and every
limit at 2 GiB lies above the largest measured frame (24 MP): each
extrapolates the per-frame slope, which the streaming encoder's one DC group
at a time makes linear in the measured range, but which has not been
measured at those sizes. None exceeds JPEG XL's level-5 pixel bound
(2^28 = 268 MP). The default input
pixel limit (100 MP) bounds the input, not the output, so an upscale can
reach these sizes. Opt-in still JPEG output (`jpeg-write`,
[ADR-0053](adr/0053-jpeg-output-and-ferrisma-jpeg-enc.md)) reserves its exact
quantized `i16` DCT block planes plus MCU strip scratch upfront in
`MemoryBudget` (`~3 B/px` at 4:2:0, `~4 B/px` at 4:2:2, `~6 B/px` at 4:4:4;
never the default output format).

## Limits and memory

| Option / CLI | Default | Checked | Evidence |
| --- | --- | --- | --- |
| `max_input_bytes` / `--max-input-mb` (MiB) | 64 MiB | before any codec starts (`InputLimitExceeded`, "compressed image exceeds max_input_bytes"); zero is `InvalidOptions`; CLI stream read is capped | `supported_matrix::input_byte_limit_accepts_the_exact_size_and_rejects_one_byte_less`, `zero_input_limits_are_invalid_options`; `pipeline_tests::compressed_bytes_and_decoded_pixel_caps_reject_before_processing`; `cli::tests::accepts_input_at_the_limit_and_rejects_one_byte_more` |
| `max_input_pixels` / `--max-input-mpx` (10^6 px) | 100,000,000 | from headers before pixel allocation (`InputLimitExceeded`, `"input has N pixels, exceeding the configured M pixel limit"` across all formats and `inspect`): WebP, AVIF and libjxl-rs in the adapter (AVIF checks primary, alpha, and grid container extents plus every color/alpha tile's coded AV1 sequence header before decode, and lowers libavif/dav1d/libaom decode frame-size limits to reject crafted AV1 `frame_size_override_flag` overrides before allocation), JPEG by the facade after the header | `supported_matrix::jpeg_pixel_limit_is_checked_after_the_header`, `webp_canvas_above_the_pixel_limit_is_rejected_from_the_header`, `jpeg_xl_pixel_limit_is_checked_before_decoding`, `avif_pixel_limit_checks_the_rendered_and_the_coded_size`; `ferrisma_avif_read::coded_pixel_limit_reports_exact_sequence_geometry`, `oversized_alpha_ispe_is_rejected_before_decode`, `oversized_alpha_sequence_header_is_rejected_before_decode`, `color_frame_size_override_is_bounded_during_decode`, `alpha_frame_size_override_is_bounded_during_decode`; `hardening_tests::public_transcode_blocks_crafted_avif_pixel_limit_bypasses_on_both_decoders`; `ferrisma_jxl_decoder::checks_pixel_limit_before_output` |
| JPEG scan budget | 100 scans | JPEG pixel decoding counts the first scan and stops before decoding any scan beyond the budget (`InputLimitExceeded`). JPEG header inspection does not decode scans. The standalone port exposes `Decoder::start_with_scan_limit` for callers that need another positive budget. | `codecs::jpeg::tests::jpeg_scan_limit_maps_to_input_limit_and_leaves_headers_inspectable`, `ferrisma-libjpeg-turbo::scan_limit_accepts_exact_count_and_preserves_samples` |
| `max_managed_bytes` / `--budget-mb` | 2 GiB (since 2026-11-16; 1 GiB from 2026-11-15, 256 MiB before; owner decisions, ADR-0004 amendments) | engine buffers, known encoder frames, the measured JPEG XL peak of its one-shot or streaming path, lossless and lossy (since 2026-11-16; lossless only before), plus a scratch estimate for parallel lossy workers (`ResourceExhausted`, "managed buffer needs …") | `supported_matrix::managed_budget_exhaustion_is_reported`, `default_budget_rejects_lossless_jpeg_xl_above_about_126_megapixels`; `jxl_output_tests::input_frame_and_measured_lossless_peaks_are_reserved`, `model_covers_every_measured_peak_with_margin`; `jxl_lossy_tests::input_frame_and_measured_lossy_peaks_are_reserved`; `tests.rs::insufficient_budget_releases_all_owned_buffers`; `avif_sink_tests::the_encoder_frame_is_charged_to_the_budget` |
| `max_output_bytes` / `--max-output-mb` | 256 MiB | `OutputLimitExceeded` for excess output. WebP and JPEG XL check while draining encoded output, and AVIF checks its codec buffer before copying it. External backends receive the limit, and the facade checks all returned sizes. CLI exit status 1, `failure: kind=output-limit-exceeded`. Zero is `InvalidOptions`. | `supported_matrix::output_byte_limit_applies_at_the_exact_byte_for_webp_and_jpeg_xl`, `output_byte_limit_applies_at_the_exact_byte_for_avif`; `processing_control::forwards_the_encoded_limit_and_checks_the_final_result`; `ferrisma_avif_write::tests::finish_applies_the_output_limit_to_the_codec_buffer` |
| `cancellation_token`, `deadline` | `None` | `Cancelled` at stage boundaries and as decoded and transformed rows are delivered. A deadline uses the monotonic clock and includes time queued in a batch. Opaque codec calls complete before the next check. | `tests/processing_control.rs` |
| threads (`Threads`; CLI `--transform-threads=`, `--encoder-threads=`, 0 = automatic) | `transform_threads` `Threads::Automatic` (all cores), `encoder_threads` `Threads::ONE`; a count at most 256; WebP output uses at most two encoder threads and reports that (since 2026-12-03; it needed one before), JPEG XL encodes tiles and groups concurrently (lossless since 2026-12-23) and reports its worker count; `Engine::transcode_batch` runs each image with 1 and 1 (reported) and refuses counts above 256 as `transcode` does (since 2026-11-15); `Engine::new` refuses a count above 256 with the same validation (since 2026-11-16; it clamped to 256 before) | before decoding (`InvalidOptions`, "a thread count must be at most 256"; "transform and encoder threads must be between 0 and 256" until 2026-11-16) | `supported_matrix::thread_counts_above_256_are_invalid_and_each_encoder_uses_what_it_can` (`thread_counts_above_256_and_parallel_webp_encoding_are_invalid` until 2026-12-03); `silent_drops::batch_refuses_thread_counts_that_transcode_rejects`, `webp_encoder_thread_counts_above_two_are_capped_and_reported`; `webp_output_tests::webp_encoder_threads_above_one_report_two_and_keep_the_bytes`; `pipeline::worker_limit_tests::batch_worker_count_is_validated_for_explicit_and_automatic_requests`; `pipeline_tests::encoder_threads_trade_determinism_for_latency_explicitly` |
| `OutputGeometry` (`TransformOptions::new`) | none; the constructor takes it | one setting, exact or resize, since 2026-11-16; a zero exact size is `InvalidOptions`. Until then `output_width`/`output_height` (default 1) beside `transcode_resized` were refused (`InvalidOptions`, ignored until 2026-11-15) | `thumbnail_facade::the_geometry_is_one_setting` (until 2026-11-16 `resize_entry_points_refuse_an_exact_output_size`) |
| `rotation`, `flip`, `flop` (`Rotation`; CLI `--rotate=0\|90\|180\|270`, `--flip`, `--flop`, [ADR-0055](adr/0055-explicit-flip-flop-and-orthogonal-rotation.md)) | `Rotation::None`, `flip = false`, `flop = false` | fused algebraically with source EXIF/AVIF orientation in `D4` in canonical order `auto-orient → rotate (CW) → flip (vertical) → flop (horizontal)` before `Crop`, `Resize`, and `Focus::Metadata`; at most one budgeted materialization pass (`0` when cancelling to identity, O(1 row) streaming for horizontal mirror on streaming decoders); native AVIF YUV checks fused identity (`NativeYuvPrecondition` in strict mode, explicit `LinearRgb` fallback in fallback mode); JPEG shrink-on-load resolves post-transform display dimensions; emitted EXIF omits `Orientation` (ADR-0052); CLI rejects non-orthogonal angles and repeated flags with exit status 2 | `orientation_tests::d4_composition_matches_sequential_application_for_all_64_pairs`, `orientation_tests::user_transform_composition_order_and_cancellations`, `geometry_transforms::asymmetric_image_pixel_exact_rotate_flip_flop_and_combinations`, `geometry_transforms::exif_orientation_fusion_and_zero_materialization_cancellation`, `geometry_transforms::crop_resize_and_focus_metadata_follow_post_transform_coordinates`, `geometry_transforms::sixteen_bit_png_and_hdr_preserve_and_tonemap_permute_bit_identically`, `geometry_transforms::avif_native_yuv_never_bypasses_explicit_transform`, `geometry_transforms::jpeg_output_with_exif_preservation_omits_orientation_after_transform`, `geometry_transforms::all_five_output_formats_preserve_transformed_geometry_and_quadrants`, `geometry_transforms::recipe_parity_parallel_parity_and_tight_memory_budget`, `geometry_transforms::cli_rotate_flip_flop_end_to_end_and_rejects_non_orthogonal_angles`, `cli::tests::geometry_transform_flags_parse_and_reject_invalid_angles_or_repeats` |
| `sharpen` (`SharpenOptions`; CLI `--sharpen`, `--sharpen-sigma=`, `--sharpen-amount=`, `--sharpen-threshold=`, [ADR-0051](adr/0051-post-downscale-sharpening.md)) | `None` (disabled; bit-identical default output) | validated before decoding (`InvalidOptions`): `sigma` in `[0.3, 10.0]` (default `1.0`), `amount` in `(0.0, 5.0]` (default `0.5`; `0.0` refused as no-op), `threshold` in `[0.0, 1.0]` (default `0.0`, linear-light units), all finite; CLI rejects `--sharpen-threshold=` alone and repeated flags with exit status 2. Runs in linear light with alpha-normalized halo-safe unsharp masking in an `O(radius * width)` ring buffer charged to `MemoryBudget`, disables 1:1 sRGB identity bypass, refuses `NativeYuvPolicy::GammaDomainStrict` (`NativeYuvPrecondition`), routes `GammaDomainOrFallback` to `ExecutionPath::LinearRgb`, and works uniformly across PNG, WebP, JPEG XL, AVIF, SDR, and HDR (`Preserve`/`ToneMapToSdr`), reported via `ProcessingReport::sharpen` and CLI `sharpen=` | `sharpen::invalid_sharpen_options_are_refused_before_decoding`, `sharpen::default_off_sharpen_is_bit_identical_to_unsharpened_output`, `sharpen::sharpening_enhances_downscaled_edge_contrast_and_matches_f64_parallel_and_scalar`, `sharpen::threshold_suppresses_low_contrast_regions_while_sharpening_strong_edges`, `sharpen::straight_alpha_sharpening_prevents_transparent_halo_bleeding`, `sharpen::streaming_sharpen_charges_ring_buffer_to_memory_budget_without_full_frame_intermediate`, `sharpen::recipe_sharpen_matches_transcode_and_updates_canonical_hash`, `sharpen::cli_sharpen_flags_run_end_to_end_and_match_api`, `sharpen::multi_format_sharpen_outputs_produce_distinct_sharpened_files`, `sharpen::native_yuv_policy_strict_refuses_and_fallback_routes_to_linear_rgb_when_sharpening`, `sharpen::hdr_preserve_and_tonemap_compose_with_linear_light_sharpening`, `cli::tests::sharpen_flags_parse_validate_and_reject_invalid_or_repeated_values` |
| `composites` (`CompositeLayer`, `CompositeSource`, `CompositeGravity`, `CompositeBlendMode`; CLI `--composite=`, `--composite-gravity=`, `--composite-offset=`, `--composite-opacity=`, [ADR-0057](adr/0057-image-compositing-overlays.md)) | empty (disabled; bit-identical default output) | validated before decoding (`InvalidOptions`): `opacity` finite in `[0.0, 1.0]` (default `1.0`); CLI rejects orphan modifier flags, empty path, invalid gravity/offset/opacity, and repeated flags with exit status 2. Overlays decode through Ferrisma's codec stack (file-backed overlays stream in bounded chunks into `MemoryBudget` with cancellation checks; honoring orientation, `InputProfilePolicy`, `HdrPolicy`, `max_input_bytes`, `max_input_pixels`, cancellation, and `MemoryBudget`), blend row-by-row in linear-light Porter-Duff `source-over` after resize and sharpening (before optional `flatten` and quantization), clip cleanly to canvas bounds, promote deep (`> 8`-bit) and long-tap (`> 128`) composited targets to `F64Reference` for ADR-0021 1-code parity, keep opaque bases opaque for JPEG output, disable 1:1 sRGB identity bypass, refuse `HdrPolicy::Preserve` on HDR bases/overlays (`HdrTransfer`) and `NativeYuvPolicy::GammaDomainStrict` (`NativeYuvPrecondition`), route `GammaDomainOrFallback` to `ExecutionPath::LinearRgb`, propagate overlay discards to `ProcessingReport::discarded`, decode unique overlays once per `Recipe` run with per-source precision allocation, and report `ProcessingReport::{composite_layers, overlay_decoder_requests, overlay_buffer_bytes}`, `RecipeReport::{overlay_decoder_requests, overlay_buffer_bytes}`, and CLI `composites=` | `tests/composite.rs`, `composite::tests::*`, `recipe::canonical::tests::non_utf8_overlay_paths_keep_distinct_canonical_json_and_hashes`, `cli::tests::composite_flags_parse_validate_and_reject_invalid_or_orphan_values` |
| `flatten` (`FlattenOptions`; CLI `--flatten=#RGB\|RGB\|#RRGGBB\|RRGGBB\|white\|black`, [ADR-0054](adr/0054-alpha-flattening.md)) | `None` (disabled; alpha preserved, transparent-to-JPEG refused with `UnsupportedOutputAlpha`) | invalid hex / color strings refused before decoding (`InvalidOptions`, CLI exit status 2; single-use flag). Composites transparent inputs in linear-light sRGB via Porter-Duff `source-over` (`c_premul + bg * (1 - a)`) after resize, sharpening, and compositing (before optional `extend`) with `O(1)` extra memory; SDR opaque inputs are a strict no-op (default `ColorType::Truecolor` PNG layout unchanged). Resizing `Lanczos3` and deep (`> 8`-bit), extended-range (ICC / Display P3 / `F32`), or long-tap (`> 128`) `Area` flattened targets promote to `WorkingPrecision::F64Reference` to prevent alpha cancellation, extended-range cancellation, and weight-sum drift. `GrayAlpha` + achromatic bg (without chromatic overlays or chromatic `extend`) emits opaque `ColorType::Grayscale` in PNG (including after neutral HDR tone mapping or standard TRC gray ICC conversion); chromatic bg / overlays / `extend` promote to opaque RGB (`ColorType::Truecolor`). Enables transparent PNG/WebP/AVIF/JXL -> JPEG output. Refuses `HdrPolicy::Preserve` on any HDR input (opaque or transparent, `UnsupportedColor` / `HdrTransfer`); works after `HdrPolicy::ToneMapToSdr`. On transparent AVIF inputs, disables 1:1 identity bypass, refuses `NativeYuvPolicy::GammaDomainStrict` (`NativeYuvPrecondition`), and falls back explicitly to `ExecutionPath::LinearRgb` under `GammaDomainOrFallback`; opaque AVIF stays on native YUV. Reported via `ProcessingReport::flatten` and CLI `flatten=` | `flatten::linear_light_source_over_midpoint_is_188_not_128`, `flatten::f32_matches_f64_reference_within_one_code_for_8bit_and_16bit`, `flatten::lanczos3_alpha_cancellation_and_long_area_resizes_match_f64_reference`, `flatten::extended_range_icc_short_area_resize_promotes_and_matches_f64_reference`, `flatten::opaque_inputs_are_noop_and_preserve_default_png_layout`, `flatten::gray_alpha_achromatic_emits_gray_and_chromatic_promotes_to_rgb`, `flatten::gray_alpha_preserves_grayscale_after_neutral_hdr_tonemap_and_gray_icc`, `flatten::png_transparent_flattens_to_jpeg_and_refuses_without_flatten`, `flatten::transparent_inputs_flatten_to_jpeg_and_refuse_without_flatten`, `flatten::recipe_flatten_parity_per_variant_override_shared_intermediates_and_budget`, `flatten::hdr_preserve_fails_closed_and_tonemap_flattens_cleanly`, `flatten::flatten_composes_after_resize_and_sharpen_with_parallel_parity`, `flatten::native_yuv_bypasses_on_transparent_avif_and_keeps_opaque_unaffected`, `flatten::cli_flatten_parsing_and_end_to_end_execution`, `flatten::composite_then_flatten_and_flatten_then_extend_interactions` |

What the budget covers: the engine's own buffers and the frames the encoders
reserve are counted against it (`ProcessingReport::peak_managed_bytes`,
`encoder_output_frame_bytes`). Memory that codecs allocate internally is outside
direct allocator enforcement (except where the JPEG XL sink pre-reserves its
measured peak model), so the budget is a bound on what the engine manages, not
on the process's resident memory; protection against decompression bombs is the
input pixel limit.

Codec-internal allocations (all four decoders, all encoders) remain unbudgeted
at the allocator level: the report sets `opaque_decoder_memory` /
`opaque_encoder_memory` and, since 2026-12-08 (issue #48, ADR-0004 amendment),
reports deterministic, unenforced estimates separately in
`ProcessingReport::decoder_internal_memory`,
`ProcessingReport::encoder_internal_memory`, and
`RecipeReport::decoder_internal_memory` (`CodecMemoryEstimate::Estimated { bytes, basis }`
for built-in codecs, `CodecMemoryEstimate::Opaque { note }` for external
`EncoderBackend` implementations). The CLI prints them on the `report:` line
before `discarded=` as `decoder_internal_bytes=`, `decoder_internal_basis=`,
`encoder_internal_bytes=`, and `encoder_internal_basis=` (`opaque` for the
byte key when unmodeled). Full-frame decoders (`libjxl`, AVIF, lossless WebP
internals) reconstruct the whole frame for any crop, and their internal
estimates remain full-frame even when engine-managed crop buffers shrink.

| Stage | Codec / mode | `basis` / `note` | Scaling & evidence (`tests/codec_internal_memory.rs`) |
| --- | --- | --- | --- |
| Decode | JPEG baseline (`libjpeg-turbo`) | `jpeg-baseline-imcu-strip` | O(width) iMCU strip + fixed tables (`jpeg_baseline_and_progressive_decoders_report_distinct_estimates_and_external_backend_is_opaque`) |
| Decode | JPEG progressive (`libjpeg-turbo`) | `jpeg-progressive-coeff-frame` | Full stored frame quantized DCT coefficients + iMCU strip (same test) |
| Decode | WebP lossy (`libwebp`, VP8) | `webp-lossy-vp8-strip` / `webp-lossy-vp8-strip-with-alpha` | O(width) VP8 macroblock strip (+ full ALPH plane when alpha is present) (`webp_decoder_reports_lossy_strip_versus_lossless_full_frame_unbounded_by_crop`, `webp_encoder_reports_lossy_alpha_and_lossless_modes_and_is_not_a_budget_cap`) |
| Decode | WebP lossless (`libwebp`, VP8L) | `webp-lossless-vp8l-frame` | Full stored frame ARGB + transform scratch, unbounded by crop (`webp_decoder_reports_lossy_strip_versus_lossless_full_frame_unbounded_by_crop`) |
| Decode | PNG non-interlaced (`ferrisma-png`) | `png-streaming-scanlines` | O(width) scanline buffers + zlib sliding window (`tests/png_codec.rs`) |
| Decode | PNG Adam7 interlaced (`ferrisma-png`) | `png-adam7-inflate-state` | zlib sliding window + scanline scratch; full reconstructed frame is additionally reserved from `MemoryBudget` (`tests/png_codec.rs`) |
| Decode | JPEG XL (`libjxl`) | `jxl-full-frame-decode` | Full frame internal planes + per-thread 256×256 group scratch, independent of crop (`jpeg_xl_decoder_reports_full_frame_estimate_independent_of_crop_and_scales_with_threads`) |
| Decode | AVIF (`libavif/dav1d`, `libavif/aom`) | `avif-dav1d-frame-buffers` / `avif-libaom-frame-and-mi-grid` | Full stored frame YUV(A) planes (+ per-thread scratch for dav1d; + 4×4 mode-info grid per AV1 stream for libaom) (`avif_decoder_distinguishes_dav1d_libaom_and_bit_depth`) |
| Encode | AVIF (`libavif/aom`) | `avif-libaom-encode-state` | Reference frames, mode-info/RD state, optional alpha AV1 instance, and thread scratch beyond `required_frame_bytes` (`avif_encoder_reports_chroma_depth_and_thread_scaling`) |
| Encode | WebP (`libwebp`) | `webp-lossy-vp8-encode` / `webp-lossy-vp8-encode-with-alpha` / `webp-lossless-vp8l-encode` | VP8 macroblock/token state (+ VP8L alpha search scaling with method) or VP8L hash/transform state scaling with preset level (`webp_encoder_reports_lossy_alpha_and_lossless_modes_and_is_not_a_budget_cap`) |
| Encode | PNG (`ferrisma-png`) | `png-fdeflate-streaming` / `png-zlib-streaming` | O(width) scanline filter scratch + fdeflate/zlib-rs streaming compressor state (`tests/png_codec.rs`) |
| Encode | JPEG (`ferrisma-jpeg-enc`) | `jpeg-2pass-baseline-tables` / `jpeg-2pass-progressive-tables` | Huffman frequency/code tables (+ progressive EOB scratch) beyond quantized DCT blocks & MCU strip reserved in `MemoryBudget` (`tests/jpeg_write.rs`) |
| Encode | JPEG XL (`libjxl`) | `jxl-lossy-vardct-measured-model` / `jxl-lossless-modular-measured-model` | Measured codec-internal `PeakModel` (+ the scratch of parallel workers), matching `JxlSink`'s reservation (`jpeg_xl_encoder_reports_lossy_and_lossless_measured_models`) |
| Encode | External `EncoderBackend` | `external-encoder-backend` (`Opaque`) | Explicitly unmodeled (`jpeg_baseline_and_progressive_decoders_report_distinct_estimates_and_external_backend_is_opaque`) |

The [AVIF input memory measurements](benchmarks/avif-input-memory-2026-12-02.md)
record managed bytes and peak process RSS for the same 12 and 24 MP inputs
with dav1d and libaom. RSS includes the process, compressed input, codec
allocations, and encoding work. The managed peak and the RSS peak can occur at
different stages, so their difference is unsuitable as a decoder reservation.

## Native targets

| Target | Engine features on stable (Rust 1.99 or later) | `avif-read`, `avif-write`, `cli` | Verified by / status |
| --- | --- | --- | --- |
| macOS ARM64 (`aarch64-apple-darwin`) | yes | yes (stable 1.99; before 2026-11-15 pinned nightly) | local run below; CI `native-adapters` (`macos-26`) |
| GNU Linux x86-64 (`x86_64-unknown-linux-gnu`) | yes | yes (stable 1.99; before 2026-11-15 pinned nightly) | CI `rust`, `minimum-rust`, `workspace`, `codecs` (`ubuntu-24.04`), green on main (CI run 45303780332 at `01dfdc80`, job `rust` 138142689404: `supported_matrix` 55, `avif_icc_nclx` 2, `own_avif_cli` 2, `animated_input` 3, `report_backends` 8 passed, `ferrisma_avif_read` lib 10 passed, no NASM installed in that job); local re-run: [record of 2026-11-24](#verification-record-2026-11-24-gnu-linux-x86-64-avif-cases-275-26) |
| GNU Linux ARM64 (`aarch64-unknown-linux-gnu`) | yes | yes (stable 1.99; admitted 2026-12-18 via `#627` / `#158`) | CI `kernels-arm` (full engine, kernels, and AVIF adapters) and `codecs` (`ubuntu-24.04-arm`, including `avif` release suites and C-confirmed Rust golden check) ([ADR-0026](adr/0026-codecs-in-one-repository-and-workspace.md)) |
| Linux musl (`x86_64-unknown-linux-musl`, `aarch64-unknown-linux-musl`) | yes | yes (stable 1.99; admitted 2026-12-18 via `#627` / `#158`) | CI `linux-musl` (`ubuntu-24.04` and `ubuntu-24.04-arm`: debug check plus native static-musl `symbol_isolation`, `dispatch_scope`, `dav1d`, `ferrisma-avif-read`/`write`, `supported_matrix`, `own_avif_cli`, and `avif_icc_nclx`) ([ADR-0026](adr/0026-codecs-in-one-repository-and-workspace.md)) |
| Windows x86-64 MSVC (`x86_64-pc-windows-msvc`) | yes | yes (stable 1.99; admitted 2026-12-19 via `#159`) | CI `windows-msvc` (`windows-2025`: `ferrisma-kernels`, `ferrisma-simd`, `ferrisma-sharpyuv`, `ferrisma-testkit`, `ferrisma-libjpeg-turbo`, `ferrisma-libwebp`, `ferrisma-libjxl`, `ferrisma-libavif-sharpyuv`, `ferrisma-dav1d`, `ferrisma-libaom`, `ferrisma-libavif` `symbol_isolation`, AVIF adapters, full `ferrisma --all-features` / `cli`, 68-case C-confirmed AV1 golden check, and `clippy --all-features -- -D warnings`) ([ADR-0026](adr/0026-codecs-in-one-repository-and-workspace.md)) |
| macOS x86-64 (`x86_64-apple-darwin`) | local Rosetta 2 cross-check only (non-AVIF) | not supported (explicitly out of scope) | dropped by owner decision 2026-12-18 ([ADR-0026](adr/0026-codecs-in-one-repository-and-workspace.md)) |

## SIMD instruction-set levels (v1.0)

**Reviewed: 2026-12-21** ([ADR-0020](adr/0020-kernel-crate-and-isa-dispatch.md), issue #245, [hosted evaluation](benchmarks/issue-245-simd-eval-2026-12-21.md)). By default:
- **Engine kernels (`crates/ferrisma-kernels`):** execute up to **AVX-512 on x86-64** (`avx512f/bw/cd/dq/vl + avx2 + fma`, falling back to AVX2 / Scalar) and **baseline NEON on AArch64** (`DEFAULT_CEILING = Avx512` on x86-64, `Neon` on AArch64; verified 22/22 differential tests and 1.14×–2.00× speedups on hosted AMD EPYC 9V45, run `50782168031`).
- **Codec ports:** execute up to **AVX2 on x86-64** (including the SSE2/SSSE3/SSE4.1 kernels an original selects on an AVX2 machine) and **baseline NEON on AArch64** by default. Hosted C-original A/B measurements under `#245` showed **0%–3%** still-image headroom for `libaom` (AVX-512, ARM64 DotProd/I8MM) and `dav1d` (AVX-512, ARM64 DotProd/I8MM), so those levels are not ported; `ferrisma-libjxl/skcms-skx` (1.19×–1.40×) remains opt-in behind its Cargo feature, and `libjxl` Highway VarDCT AVX-512 (~5%–14%, bitstream-divergent from AVX2) is deferred. **SVE/SVE2** stays explicitly parked until stable Rust stabilizes `stdarch_aarch64_sve`. Every place in the workspace that selects code at run time:

| Component | Run-time selection | Above-scope code in the tree | Default | Opt-in / override | Upstream equivalent of the default |
| --- | --- | --- | --- | --- | --- |
| Engine kernels (`crates/ferrisma-kernels`) | `src/dispatch.rs` `supports`/`detect_machine`; `src/lib.rs` `select` | `Sve2` detected only | `Avx512` on x86-64 (`Avx2` / `Scalar` fallback), `Neon` on AArch64 (`DEFAULT_CEILING`) | `kernel_level_ceiling = Some(KernelLevel::Avx2)` or `Scalar`, `--kernel-level=avx2`, `Kernels::with_ceiling(...)` to pin a lower level | first-party |
| skcms in `ferrisma-libjxl` (ICC transforms) | `src/skcms/transform.rs` `cpu_type` and `engine` | SKX engine, `src/skcms/transform_x86.rs` `run_program_skx` (AVX-512F/DQ/CD/BW/VL; 9/9 tests and 1.19×–1.40× measured on EPYC 9V45) | HSW (AVX2/F16C) on AVX-512 CPUs; baseline NEON on AArch64 | Cargo feature `ferrisma-libjxl/skcms-skx` | skcms built with `-DSKCMS_DISABLE_SKX` |
| `ferrisma-libjxl` decoder outside skcms | `src/jxl/hwy/mod.rs` `decoder_default_target` (`Target::detect()` when `DECODER_SELECTS_SIMD`), applied only inside decoder entry points (port ADR 0004, "Scope of the selection") | none: only `HWY_NEON` and `HWY_AVX2` are translated, and `Target::detect` never selects AVX-512 or SVE | NEON on AArch64 since 2026-11-14; AVX2 on x86-64 since `7b48bc81` (AVX2 output can differ between CPU vendors exactly as the original's AVX2 build does); the encoder runs scalar on every target | none for callers; tests use `set_decoder_simd_for_test` and, in oracle builds, `JXL_DECODER_TARGET=scalar` | Highway dispatch with every target above `HWY_NEON`/`HWY_AVX2` in `HWY_DISABLED_TARGETS` |
| AOM (`libavif-rs/crates/aom`) | translated RTCD: `x86_simd_caps()` (`src/libaom/…_rtcd.rs`, reports `HAS_AVX512`), `aom_arm_cpu_caps()` (`src/simd/aom_ports/aarch64_cpudetect.rs`, reports DotProd and I8MM) | none: no AVX-512, DotProd, I8MM or SVE kernel is translated (hosted still-image A/B under `#245` measured `1.00×` / `-0.6%..+0.4%` for C `libaom` AVX-512, DotProd, and I8MM), and the RTCD generator runs with `--disable-avx512` and `--disable-neon_dotprod/neon_i8mm/sve/sve2`, so no table entry dispatches on those flags (`tests/dispatch_scope.rs`) | SSE2/SSE4.1/AVX2; Neon | none (nothing to opt into; `AOM_SIMD_CAPS`/`AOM_SIMD_CAPS_MASK` only lower the selection) | CMake `-DENABLE_AVX512=0` (x86-64); `-DENABLE_NEON_DOTPROD=0 -DENABLE_NEON_I8MM=0 -DENABLE_SVE=0 -DENABLE_SVE2=0` (arm64); at run time `AOM_SIMD_CAPS_MASK=0x1ff` (x86-64) or `0x3` (arm64) |
| dav1d (`libavif-rs/crates/dav1d`) | owned `dav1d_init_cpu` (`src/simd/cpu.rs`: NEON on AArch64; CPUID/XCR0 through `core::arch` on x86-64, as `src/x86/cpu.c`) and the dispatch of `tools/enable_dav1d_dispatch.py` (libavif-rs ADR 0062); no assembly | none: DotProd/I8MM/SVE are not reported (inter-frame `mc.h` only; 0% on still images), no AVX-512 kernel is rebuilt (hosted C `dav1d` AVX-512 ICL measured only `1.00×–1.03×` on 12 MP still decode under `#245`) | NEON for msac, the inverse transforms, loop filter, CDEF, intra prediction and loop restoration; AVX2 for msac (its SSE2 entry points as in the original), the inverse transforms, loop filter, CDEF and intra prediction; CDEF and the inverse transforms are written from the algorithm on `fearless_simd` (since 2026-11-20), whose `Avx2` level needs x86-64-v3, so an AVX2 CPU without it runs C there; C for the rest; SSSE3/SSE4.1 (CPUs without AVX2) are a stated gap | `dav1d_set_cpu_flags_mask(0)` selects C | the original with its assembly, restricted with `dav1d_set_cpu_flags_mask` (NEON `0x1`, AVX2 `0x2f`) |
| SharpYUV (`libavif-rs/crates/sharpyuv`, `crates/libsharpyuv-core`) | CPU query translated, SIMD conversion disabled | none | scalar | — | — |
| `ferrisma-libwebp` | `src/dsp/cpu.rs` `vp8_get_cpu_info` | none (libwebp has nothing above `kAVX2`/`kNEON`) | up to AVX2 / NEON | — | — |
| `ferrisma-libjpeg-turbo` | `src/jsimdcpu.rs` `jpeg_simd_cpu_support` | none (libjpeg-turbo has nothing above AVX2/NEON) | up to AVX2 / NEON | — | — |
| `ferrisma-png` | `ferrisma-simd` + `is_x86_feature_detected!` (`crates/ferrisma-png/src/filter.rs`); `zlib-rs` / `crc32fast` runtime detection | none (zero `asm!`, ADR-0044) | NEON on AArch64; SSSE3/SSE4.1/AVX2 on x86-64 | — | first-party (differential-tested bit-for-bit against scalar and `png 0.18`) |
| `ferrisma-jpeg-enc` | `ferrisma-simd::cpu::CpuFeatures::detect()` (`crates/ferrisma-jpeg-enc/src/simd.rs`) | none (zero `asm!`, ADR-0044) | NEON on AArch64; SSE2/AVX2 on x86-64 | — | first-party (differential-tested bit-for-bit against scalar and round-trip decoded with `ferrisma-libjpeg-turbo`) |
| rav1e 0.8.1 (third-party; until 2026-11-15 the `avif-write` encoder with `asm`; no longer in any build of this repository) | `src/cpu_features/x86.rs` in the crate | AVX-512 and AVX512ICL assembly | **not capped by Ferrisma**: AVX-512 hosts ran its AVX-512 assembly | — | set `RAV1E_CPU_TARGET=avx2` in the process environment to cap it |
| moxcms 0.9.1 (third-party, `icc`) | crate-internal | `avx512` feature, not enabled | up to AVX2 / NEON | — | — |
| jxl-oxide 0.12.6 (third-party; a test-only dev-dependency since 2026-11-15, not linked into the engine) | crate-internal | none (its detection stops at AVX2/FMA/SSE4.1/NEON) | up to AVX2 / NEON | — | — |

Comparisons against an original (D4) must use the original with the switch
in the last column. The skcms reference tools (`tools/skcms_transform_reference.py`,
`tools/default_cms_reference.py`) and `tools/check.py` build `ferrisma-libjxl` with
`--all-features`, which includes `skcms-skx`, so on an AVX-512 host they keep
comparing SKX against the unchanged original's SKX; the default HSW selection
is compared on AVX2 hosts. On hosts without AVX-512 (all local hosts,
including Rosetta 2) the default and the opt-in select the same code.

**Reproducibility across hosts (issue #239, updated under #245).** Per
[ADR-0021](adr/0021-working-precision-policy.md) rule 1, `f32` resampling paths
are bounded within 1 quantized code of the `f64` reference oracle rather than
required to be byte-identical across ISA widths (`Neon` uses 1-slot sequential
accumulation, `Avx2` 2-slot, and `Avx512` 4-slot; every other `ferrisma-kernels`
operation is 0-ULP bit-identical across `Avx2` and `Avx512`). Since 2026-12-21
(`#245`), x86-64 hosts with AVX-512 run `avx512` by default (reported in
`ProcessingReport::kernel_level`), while AVX2-only hosts run `avx2`,
non-AVX2 x86-64 hosts run `scalar`, and AArch64 hosts run `neon`. Callers that
require identical bytes across heterogeneous hosts can pin `--kernel-level=avx2`
(across x86-64 AVX2/AVX-512 hosts), `--kernel-level=scalar` (across x86-64 and
AArch64), or `--reference` (`WorkingPrecision::F64Reference`).

**Reproducibility across CPU vendors** (owner decision of 2026-11-15,
[ADR-0044](adr/0044-no-assembly-acceleration-through-rust-intrinsics.md)
D3). Where an original's SIMD build executes an instruction whose result
depends on the CPU vendor, the port executes the same instruction: the AVX2
paths of `ferrisma-libjxl` use `rcpps` (`_mm256_rcp_ps`) as libjxl's AVX2 build
does. On one machine port and original give the same bytes; on an Intel and
an AMD machine (or under Rosetta 2) the AVX2 output of the JPEG XL decoder
can differ, as the original's does. The scalar path does not depend on the
vendor.

## Examples

Supported (output of the debug `cli` build on 2026-11-12, report line
abbreviated):

```sh
# Build identity: version, target, compiled-in features, FERRISMA_BUILD_ID
ferrisma --version          # or -V; takes precedence over every other argument
#   ferrisma 0.1.0
#   target: aarch64-macos
#   features: jpeg-read, webp-read, webp-write, jpeg-xl-read, jpeg-xl-write, avif-read, avif-write, icc
#   build: unknown
# JPEG → AVIF with the libavif/AOM encoder at avifenc's defaults (8-bit 4:4:4, quality 60)
ferrisma photo.jpg out.avif 64 48 --assume-srgb
#   report: … encoder=libavif/aom
# libavif at 10 bits, 4:2:0, quality 70, alpha quality 90
ferrisma photo.jpg out.avif 64 48 --assume-srgb --avif-depth=10 --avif-chroma=420 --avif-quality=70 --avif-alpha-quality=90
# Lossy WebP at libwebp's quality and method
ferrisma photo.jpg out.webp 64 48 --assume-srgb --webp-quality=80 --webp-method=6
# ICC-tagged AVIF through the rendered-ICC path
ferrisma paris_icc_exif_xmp.avif out.webp 64 48 --use-rendered-icc
# JPEG XL through its only reader (full-frame fallback); enum sRGB needs no
# policy flag since 2026-11-15 (#222), an embedded profile --use-rendered-icc
ferrisma sample.jxl out.avif 6 4  # decoder_full_frames=1
# Lossless WebP; lossy JPEG XL d1.0, also with alpha (needs --features cli,jpeg-xl-write)
ferrisma photo.jpg out.webp 64 48 --assume-srgb --webp-lossless --webp-level=6
ferrisma photo.jpg out.jxl 64 48 --assume-srgb
```

Rejected, with the error the CLI prints (exit status 1 for a refused or
malformed input, 2 for a wrong command line, including an `InvalidOptions`
value; since 2026-11-16):

| Command | Error | What to do |
| --- | --- | --- |
| `ferrisma photo.jpg out.avif 64 48` (untagged) | `UnsupportedColor` (`ColorSignalMissing`) "unsupported or ambiguous rendered color profile…" | add `--assume-srgb` if that assumption is acceptable |
| `ferrisma rgb-p3-icc.jxl out.avif 6 4 --assume-srgb` (embedded ICC; `sample.jxl` until 2026-11-15, whose enum sRGB is now read under every policy) | `UnsupportedColor` (`RenderedIccRequiresOptIn`) | use `--use-rendered-icc` (needs `icc`) |
| `ferrisma cmyk.jpg out.avif 64 48 --assume-srgb` | `UnsupportedInput` (`UnsupportedLayout`) "decoder pixel or color layout is not supported" | convert CMYK to RGB first |
| `ferrisma animated.webp out.avif 64 48 --assume-srgb` | `UnsupportedInput` (`Animation`) "animated input is not supported…" | extract one frame first |
| `ferrisma colors-animated-8bpc.avif …` | `UnsupportedInput` (`Animation`) | same |
| `ferrisma clap_irot_imir_non_essential.avif …` | `UnsupportedInput` (`GeometricTransform`) "orientation, mirroring or clean-aperture transforms are not supported yet" | remove `clap` or crop explicitly with `--crop` on a file without it |
| `ferrisma colors_hdr_rec2020.avif …` (PQ, default `--hdr=refuse`) | `UnsupportedColor` (`HdrTransfer`) | add `--hdr=tonemap` for SDR output or `--hdr=preserve` for 10/12-bit AVIF or 10–16-bit JPEG XL output ([ADR-0047](adr/0047-hdr-pq-hlg-tone-mapping-and-reference-white.md)) |
| `ferrisma photo.jpg out.avif … --avif-quality=101` | `InvalidOptions` | libavif's scale is 0–100 |
| `ferrisma photo.jpg out.webp … --avif-depth=8` | "--avif-depth requires .avif output" (every `--avif-*` and `--webp-*` flag with another output) | drop AVIF flags for WebP |
| `ferrisma photo.jpg out.avif … --quality=80` | "unknown option: --quality=80 (removed on 2026-11-15; encoder settings are per format: …)" (likewise `--speed=`, `--chroma=`) | use `--avif-quality=`, `--webp-quality=` or `--jxl-distance=` |
| `ferrisma photo.jpg out.webp … --transform-threads=4 --transform-threads=1` | "--transform-threads may only be given once" (every flag; owner decision of 2026-11-15) | give each flag once |
| `ferrisma photo.jpg out.webp … --use-rendered-icc --assume-srgb` | "--assume-srgb and --use-rendered-icc are mutually exclusive" (likewise `--jxl-lossless`/`--jxl-distance=`, `--webp-lossless`/`--webp-level=` with `--webp-quality=`/`--webp-method=`) | choose one |
| `ferrisma photo.jpg out.avif … --avif-encoder=rav1e` | "unknown option: --avif-encoder=rav1e" (removed 2026-11-15) | drop the flag; libavif is the only AVIF writer |
| `ferrisma photo.jpg out.jxl … --avif-quality=80` | "--avif-quality requires .avif output" | use `--jxl-distance` (lossy) or `--jxl-lossless` |
| `ferrisma photo.jpg out.bmp …` | "output must have a .avif, .webp, .png or .jxl extension" | choose a supported output |
| `ferrisma photo.jpg out.avif … --max-input-mpx=0` | `InvalidOptions` "input byte/pixel limits must be nonzero" | use a positive limit |
| `ferrisma photo.jpg out.png … --rotate=45` | exit status 2, "invalid value in --rotate=45: expected 0, 90, 180, or 270 (clockwise degrees)" | use 0, 90, 180, or 270 ([ADR-0055](adr/0055-explicit-flip-flop-and-orthogonal-rotation.md)) |

The CLI prints the message on an `error:` line and, for an error the
engine returned, the kind and the reason in parentheses on a second line,
for example `failure: kind=unsupported-color reason=color-signal-missing`
(since 2026-11-16; before, only Rust's `Debug` form of the error). The
reason is what `refusal_reason()` returns through the Rust facade. The facade returns the
same `ProcessingErrorKind` values;
[`examples/consumer.rs`](../examples/consumer.rs) maps each kind to a
reject/retry/alert decision and its `--self-check` asserts them.

## Corrections of 2026-11-15

The review against the code and `tests/supported_matrix.rs` changed these
statements of the 2026-11-12/14 matrix to what the code does. None of them
changed engine code; whether the behavior or the earlier text was the defect
is left to the owner.

1. **Grayscale JPEG XL** was listed as delivered (gray, gray+alpha). Both
   readers deliver it, but the pipeline refuses it under every policy:
   `UnsupportedColor` under `Strict` and `AssumeSrgbIfMissing` (the decoder
   reports an ICC profile, not sRGB CICP), `UnsupportedInput` under
   `UseRenderedIcc`, whose transform takes RGB(A) only.
2. **Premultiplied JPEG XL alpha** was listed as accepted ("straight or
   premultiplied"). JPEG XL input needs `UseRenderedIcc`, which refuses
   premultiplied (libjxl-rs) and unspecified (jxl-oxide) association, so only
   straight alpha is transcoded.
3. **`max_output_bytes` for JPEG XL** was "after the encoder returns". That
   holds for lossless; lossy JPEG XL is stopped while writing, like WebP, with
   "managed buffer needs … bytes with … available". Every output-limit
   failure is `ResourceExhausted`; the reason differs by encoder.
4. **Monochrome AVIF** had no named test; it is now pinned at 8, 10 and 12
   bits, as are `imir` before `irot` (previously only a synthetic unit test),
   4:2:2 input (not listed before) and the gain-map behavior (the SDR base
   image is read; not stated before).
5. **The pixel-limit reason** differs by reader: the adapter checks WebP,
   AVIF and libjxl-rs input, the facade checks JPEG and jxl-oxide input after
   the header, with a different message. Both are `InputLimitExceeded` before
   any pixel is decoded.
6. An unknown essential AVIF property is rejected as `MalformedInput`, not
   `UnsupportedInput`; this was not stated before. (Corrected in the code
   later the same day: it is now `UnsupportedInput` with
   `UnsupportedEssentialProperty`, see the AVIF input table.)
7. The CLI's `--version` (`d9146dd0`) was missing from the examples.

Still pending owner decisions, described as today's behavior above: the
default AVIF quality per encoder (#216; 75 on the selected scale; decided later the
same day: `avifenc`'s defaults, see Outputs), lossy d1.0
as the JPEG XL output default (ADR-0041 O5), and whether the strict policy
should accept transparent XYB JPEG XL written by the engine (#222, ADR-0015;
today refused under `Strict`). Open questions of #250 are not decided here.

## Verification record (2026-11-24, GNU Linux x86-64, AVIF cases; #275, #26)

What the hosted job already covers: the `rust` job of `ci.yml` (Ubuntu 24.04
x86-64, no NASM installed) runs `cargo test -p ferrisma -p ferrisma-kernels
--all-targets --all-features`, which contains every AVIF case of
[`tests/supported_matrix.rs`](../tests/supported_matrix.rs) with the default
dav1d reader, plus `own_avif_cli` (dav1d by default, libaom on request),
`avif_icc_nclx`, `animated_input` and `report_backends`; a second step runs the
`ferrisma-avif-read` unit tests (`dav1d_and_libaom_decode_the_avif_corpus_identically`,
`both_decoders_reproduce_the_pinned_c_oracle`). Run 45303780332 (`main`,
`01dfdc80`) passed all of them (counts in the Native targets row); the log
does not name the runner's CPU, so which SIMD level it exercised is not
recorded. Nothing in the matrix is gated to another target.

Local x86-64 re-run, the same five test binaries with the same command
(`cargo test -p ferrisma --all-features --offline --locked --test
supported_matrix --test avif_icc_nclx --test own_avif_cli --test animated_input
--test report_backends`), in the Colima profile `dav1dx86` (Debian trixie
container, `linux/amd64` under Rosetta 2, `uname -m` x86_64, `avx2` advertised,
nightly-2026-09-07, debug profile, offline from cached crates) on this branch
before the CMYK case was added to the Linux copy: all 70 tests passed
(`supported_matrix` 55, `own_avif_cli` 2, `avif_icc_nclx` 2, `animated_input`
3, `report_backends` 8). This is a green only; Rosetta is not authoritative
for AVX2 correctness (a red would have needed QEMU or a hosted run), so the
hosted green above stays the proof of record and no extra hosted run was
dispatched. Log: `.orch/evidence/matrix-rest-275/x86-colima-run.log`.

Cross-check with #26 (2026-11-24): the pinned-nightly item is obsolete (stable
1.99 since 2026-11-15); the NASM item is answered by the `rust` job, which
builds and tests every feature, AVIF included, on a clean Ubuntu 24.04 checkout
without NASM (only the `workspace` job installs it, for the reference and
translation tooling, not for the engine build); the CI revisions are linked
above; clean builds on macOS ARM64 are `native-adapters` (`macos-15`). The
x86-64 JPEG XL conformance run and the AVX-512 hosts stay with #276 and #270.

## Verification record (2026-11-15, macOS ARM64 and x86-64 under Rosetta 2)

Host: Apple Silicon, macOS (Darwin 27.2.0) arm64, shared with other build
jobs (no timing recorded); pinned `nightly-2026-09-07`, `CARGO_BUILD_JOBS=4`,
branch `v1/matrix` on `aba85c54`.

| Command | Result |
| --- | --- |
| `cargo test -p ferrisma --features cli --test supported_matrix` | pass, 57 tests |
| `cargo test -p ferrisma --features jpeg-read,webp-read,webp-write,jpeg-xl-read,jpeg-xl-own-read,jpeg-xl-write,icc --test supported_matrix` | pass, 35 tests (the AVIF cases are gated on their adapters) |
| the same with `--target x86_64-apple-darwin` under Rosetta 2 (`ROSETTA_ADVERTISE_AVX=1`, `SDKROOT` set) | pass, 35 tests. The AVIF adapters cannot be built for x86-64 macOS (the generated libaom/dav1d/SharpYUV sources `compile_error!` outside macOS ARM64 and GNU Linux x86-64), so the AVIF cases had no local x86-64 run that day; the [2026-11-24 record](#verification-record-2026-11-24-gnu-linux-x86-64-avif-cases-275-26) adds one in a Linux container |
| `cargo clippy -p ferrisma --features cli --test supported_matrix --no-deps -- -D warnings`, and with the non-AVIF set | pass |
| `cargo test -p ferrisma --all-targets --features cli` (under the gate lock) | pass: 326 tests in 18 binaries, 0 failed, 1 ignored (pre-existing `#[ignore]`) |

## Verification record (2026-11-12, macOS ARM64)

Host: Apple M1 Ultra, macOS 27.0 (Darwin 27.0.0) arm64, shared with other
build jobs (no timing recorded). Toolchains: pinned `nightly-2026-09-07`
(`rustc 1.100.0-nightly (5a2be9f5f 2026-09-06)`) and `1.98.0`. NASM is
installed but not needed on ARM64. Commands ran from this branch with
`CARGO_BUILD_JOBS=4`; the shared `target/` was reused, so these are not
from-scratch clean builds.

| Command | Result |
| --- | --- |
| `cargo test -p ferrisma --all-targets --features cli,jpeg-xl-write` | pass (204 lib tests + integration tests) |
| `cargo test -p ferrisma --all-targets --all-features` (scoped to the engine) | pass |
| `cargo test -p ferrisma --all-targets --no-default-features --features <set>` for `jpeg-read`; `jpeg-read,avif-write`; `jpeg-read,avif-own-write`; `jpeg-read,webp-read,webp-write,jpeg-xl-read,avif-write,icc`; the same with `jpeg-xl-own-read` instead of `jpeg-xl-read`; and with both | pass |
| `cargo test -p ferrisma-libavif --all-targets --features cli` | pass (11 tests) |
| `cargo test -p ferrisma-avif-write -p ferrisma-avif-read -p ferrisma-jxl-decoder --lib` | pass |
| `cargo test --manifest-path fuzz/Cargo.toml --lib --features own-jxl` | pass (5 tests) |
| `cargo run -p ferrisma --example consumer --features cli -- --self-check` | `self-check passed` |
| `cargo clippy -p ferrisma --all-targets --no-deps -- -D warnings` with `--all-features`, `--features cli,jpeg-xl-write`, no features, `jpeg-read,avif-own-write`, and the stable set without `jpeg-xl-own-read` | pass |
| `cargo clippy -p ferrisma --all-targets --no-deps --no-default-features --features jpeg-read,avif-write -- -D warnings`, and the same with `jpeg-read,webp-read,webp-write,jpeg-xl-own-read,avif-write,icc` | **fails**: pre-existing `dead_code` on `CodecWork::region_at_least`, which only jxl-oxide uses outside tests; CI does not lint these combinations |
| `cargo check -p ferrisma --no-default-features --features <feature>` for each of the 11 features, `jpeg-xl-write` included | pass |
| `cargo +1.98.0 check -p ferrisma -p ferrisma-kernels --features jpeg-read,webp-read,webp-write,jpeg-xl-read,jpeg-xl-own-read,avif-write,icc --locked` | pass |
| `cargo +1.98.0 check -p ferrisma --no-default-features --features jpeg-xl-write --locked` | pass (one warning) |
| `cargo +1.98.0 check -p ferrisma-xtask --all-targets --locked` | pass |
| `cargo +1.98.0 check -p ferrisma --no-default-features --features avif-own-write --locked` | fails as expected (`E0554`, `c_variadic`): nightly only |
| `cargo xtask codecs --codec avif --stage pr --tests-only` (the ARM64 form CI uses) | pass: release tests of `libavif-rs`, `libavif-aom`, `libavif-dav1d`, `libavif-sharpyuv` (5 + 63 + 3 + 1 tests), the checked SharpYUV cross-port test, and `check_aom_golden.py`: 62 of 62 cases match `golden/release.json` for macos-aarch64-release |
| `cargo xtask codecs --codec jpeg --stage pr --tests-only` | pass |
| `cargo xtask codecs --codec jxl --stage pr --tests-only` | pass (exit 0, 114 test binaries) |
| `cargo xtask codecs --codec webp --stage pr --tests-only` | **fails here for setup reasons**: `wp12_incremental` reads `codecs/libwebp-rs/upstream/libwebp-test-data/*.webp`, and that pinned submodule is not initialized in this worktree; CI initializes it first |

Not verified here: GNU Linux x86-64 (including NASM and the x86-64 JPEG XL
conformance run), clean from-scratch builds, the full (not `--tests-only`) codec `pr`
stages, and the WebP `pr` stage, which need the pinned upstream submodules
(`codecs/*/upstream`) that are not initialized in this worktree. The x86-64 claims
above rest on these CI workflows, which still need a hosted run on this
branch: `ci.yml` jobs `rust` (Ubuntu 24.04 x86-64 with NASM: engine tests with
and without all features, per-feature checks, consumer self-check),
`minimum-rust` (stable 1.98 set), `workspace`, `codecs` (per-codec
`cargo xtask codecs --stage pr`, x86-64 full and ARM64 `--tests-only`), and
`native-adapters` (macOS 15 ARM64 adapter tests); `nightly-avif.yml` and
`avif-aom-golden-c.yml` for the AVIF port; `jxl-check.yml` for libjxl-rs.
