# ADR-0016: Model a composable working-color transform boundary

- **Status:** Accepted
- **Date:** 2026-10-31
- **Last reviewed:** 2026-12-08
- **Supersedes:** None
- **Related:** [0002](0002-semantic-graph-and-planner.md), [0004](0004-buffer-ownership-and-budget.md), [0005](0005-codec-capabilities-and-pixel-contracts.md), [0014](0014-linear-srgb-straight-alpha.md), [0015](0015-typed-output-color-signals.md), [M1](https://github.com/sebastian-software/ferrisma/blob/ca3c3b721b5889edfa06906e180bc39e853771ae/docs/milestones/M1-complete-image-pipeline.md)

## Context

The current scalar `LinearSrgb` reference handles only explicitly tagged SDR sRGB samples and straight alpha. The typed color-signalling contract now distinguishes P3, PQ/HLG and ICC evidence but deliberately cannot execute conversions. The next several milestones need a coherent place for profile transforms, higher-quality resampling and encoder input negotiation.

Neither always-converting to RGBA8 nor making every codec emit a full-frame floating-point RGB buffer is consistent with Ferrisma's pipeline-first, memory-conscious design.

## Proposed decision

Investigate a **composable, semantic color-transform stage**, in which:

1. Each image edge carries independent descriptors of **pixel layout**, **color encoding or linear-light domain**, **alpha association**, **precision**, **residency** and **ownership**.
2. A transform node declares its **source and destination color meaning** (including profile/gamut, transfer, white point, and intent where relevant). It is not a side-effect or unchecked metadata rewrite.
3. The planner can choose small CPU working regions (e.g., `f32` or high-precision reference scalar pixels) while preserving the option of codec-native planar work and future GPU-resident kernels. A universal eager `RGBAf32` frame is **not** mandatory.
4. Resampling on color channels follows the declared working domain; when alpha is straight, it is made premultiplied **in linear light before filtering**. The planner makes linearization, association and final quantization explicit.
5. Out-of-gamut linear samples are **not silently clipped** in intermediate transforms. Gamut mapping/clamping and target output encoding are separate, visible decisions with tests and output metadata.
6. ICC and CICP conflicts do not get silently prioritized. Decoder adapters must declare the profile of their **rendered output**, and a future CMS backend must be supplied only after its license, safety and precision are audited.
7. PQ/HLG and HDR tone mapping require distinct reference-white/scene-display decisions, and stay unsupported by default through the SDR M1 milestone.

Initial implementation should start with a scalar SDR Display P3 (D65, sRGB transfer) to linear-sRGB reference, independently verified color matrices, and a minimal region-based transform contract. The first native ICC backend can then be evaluated (e.g. `moxcms`), but its API must not dictate graph semantics.

The reference and a real output profile are validated (oracles; `tests/icc_photo.rs`).

## Consequences

+ A sound foundation for multiple codecs and output color spaces without recreating eager full-frame buffers.
+ Color management and resampling become composable stages, leaving room for fusion without exposing backend details in the graph.
+ The planner can explain exact transforms and output profile changes.
- More explicit metadata and test fixtures; source metadata from an arbitrary codec may be inadequate.
- Floating-point working colors require precision, gamut and quantization policy.
- A conservative initial implementation will reject many real-world HDR and ICC workflows rather than guessing.

## Alternatives considered

- **Normalize all input to full-frame RGBA8:** simplest API, but discards precision and adds expensive copies.
- **Make `f32`/linear RGB the only internal pixel format:** elegant kernels but unnecessary conversions for format-native or copy-free steps.
- **Let the encoder/decoder decide all color handling:** prevents the planner from reasoning about transfer, work and quality.
- **Add ICC transforms as an invisible effect of `resize`:** hides semantic changes and cannot be reliably tested.
- **GPU-first universal shader IR:** speculative and unnecessary for the first working SDR pipeline.

## Validation

- Reference D65 Display P3-to-linear-sRGB matrix tests, gray/white invariance, out-of-gamut preservation and near-reversible transforms.
- Alpha association tests through conversion, filtering and encoding, including fully transparent pixels.
- Working-row/region memory and copy accounting, cancellation, and explicit output color metadata.
- Cross-check with an independent ICC/CMS oracle where profiles are supported.
- Exercise real JPEG and JPEG XL emitted data without ungrounded assumptions about sRGB.
- Reject missing/conflicting ICC/CICP and PQ/HLG when no explicit policy is supplied.

## Review when

Real codec and encoder dataflow makes the proposed format contract too expensive, if a CMS exposes a better typed interface, or when HDR and GPU residency require distinct working-space semantics.

## Open questions

- Data residency on image edges is not implemented, and transform nodes carry no declared source and destination meaning (it lives in the semantics descriptor).
- Broader post-v1.0 color management (HDR tone mapping, wide-gamut outputs, arbitrary ICC output profiles) is tracked under #113.

## Amendment log

- 2026-10-31 — Proposed an explicit, region-capable working-color transform boundary for M1.
- 2026-11-12 — Independent resize oracle (#18), CICP checks beside the rendered ICC (#17, #41), and real-photograph LittleCMS evidence.
- 2026-11-12 — PQ/HLG rejection from the JPEG XL transfer function itself, independent of CICP (review of the v1.0 integration).
- 2026-11-12 — 8-bit matrix-shaper input is evaluated through a per-channel table built from and checked against moxcms (issue #219); bound 1.19e-7 linear over all 2^24 triplets for five profiles. Confirmed by the owner on 2026-11-15 (see that section).
- 2026-11-15 — Rendering intent: relative colorimetric, set explicitly (owner decision; see the section of that date below).
- 2026-11-15 — The per-channel table for 8-bit matrix-shaper input (#219) is confirmed by the owner (owner decision of 2026-11-15); the "pending owner confirmation" labels of its section are replaced by a pointer to that decision.
- 2026-11-15 — Gray ICC profiles are converted through their tone curve, and a profile of the other color space than the channels is refused (`IccColorSpaceMismatch`), with gray input accepted by the owner's grayscale decision (ADR-0043); see the section of that date below.
- 2026-11-27 — Remaining #219 optimizations: batch-scoped, `MemoryBudget`-backed `IccTableCache` inside multi-item `Engine::transcode_batch` calls (0 bytes retained between calls; caches only fallibly allocated `Vec<u8>` profile keys and `ChannelTable`/`GrayTable` — never `moxcms` executors or ineligible LUT profiles — with `Vec` capacity and alignment-padded `Arc` headers accounted, configurable via `Engine::with_icc_cache_bytes` and observable via `ProcessingReport::batch_icc_cache_peak_bytes`), crop-invariant full-image RGB cutoff (`< 10,000` full source px for `ChannelTable`) and cache-invariant gray cutoff (`< 512` resolved crop px for `GrayTable`), exact 256-entry `GrayTable` for 8-bit gray profiles, fused direct-to-linear conversion with zero `ConversionScratch` allocations, and deferred Gray/GrayAlpha ICC conversion on worker threads (see the section of that date below).
- 2026-12-08 — Extended rendered-color evidence (#211): real `mAB ` (`sRGB_v4_ICC_preference_displayclass.icc`) and `mft2` (`adobe-rgb-lut16.icc`) LUT profile rendering-intent evidence against `moxcms` and LittleCMS 2.20 plus fail-closed `cmyk-lut16.icc` / `devicelink-lut16.icc` refusal tests (`cms::tests::real_lut_profiles_select_relative_colorimetric_and_match_littlecms`, `unsupported_lut_profile_classes_and_color_spaces_fail_closed`, `tests/icc_photo.rs`); four-photograph ICC/Display P3 corpus and cross-format WebP/AVIF/JPEG XL Display P3 ICC parity (`tests/icc_photo.rs`); expanded AVIF CICP Display P3 `[12,13,0,1]` resize coverage (`tests/resize_oracle.rs`); 11-fixture AVIF PQ/HLG + embedded HDR ICC rejection corpus across AVIF and JPEG XL (`tests/color_signal_and_refusals.rs`, `src/jxl_color_tests.rs`); and multi-group lossy JPEG XL orientation and honest `FullFrameFallback` / `decoder_work` evidence (`src/orientation_tests.rs`, `tests/decoder_work.rs`).

## 2026-10-31: narrow reference experiment (not acceptance)

A dependency-free scalar `src/working_color.rs` proof now decodes tagged sRGB or Display P3 (D65, sRGB transfer) samples into unclipped linear sRGB triples using the W3C CSS Color 4 rational reference matrices. A separate helper converts explicitly straight alpha into linear-light premultiplied samples. These values are not tied to a graph, decoder or full-frame buffer; ICC and PQ/HLG still fail closed. Independent unit fixtures verify D65 neutral preservation, a known out-of-gamut P3 red, extended signed transfer, alpha and profile rejection. **This does not yet implement the proposed composable graph transform or an encoder-ready color-managed path.** The ADR remains Proposed until real source and sink integration is proven.

## 2026-10-31: pipeline implementation, still under review

PR #11 experimentally connects `ToLinearSrgb → WorkingLinear(Area/Lanczos3) → ToSrgb8` with real decoder rows and an explicit AVIF frame-materialization sink. The scalar reference preserves out-of-gamut intermediate colors and alpha association until final output quantization. A contract test uncovered **nonmonotonic minimum input indices at exact Lanczos zero crossings**, requiring the scanline cache to retain any row needed by *any remaining* output row. No general planner optimization, unlimited-memory guarantee, full orientation handling or arbitrary profile conversion is implied. Independent quality validation followed (see the amendments below).

### Region footprint correction

Differential testing exposed that the minimum *nonzero* tap of Lanczos3 can move backward at exact sinc zero crossings. Besides delaying row-cache eviction, the region planner must take the union of **every output sample's** filter support, not assume that the first and last output points bound all interior taps. The current reference planner now does so. For large regions, the O(number of output positions) planning overhead is an explicit optimization opportunity; a future analytical conservative bound must prove it contains the reference tap union.
- 2026-11-06 — The rendered-ICC adapter converts directly into the linear-light working space (moxcms with an identity-TRC sRGB destination), so no transfer curve is encoded and decoded again between CMS and resampler (ADR-0023). Known limitation: moxcms' matrix-shaper path clamps to `[0, 1]`, so out-of-sRGB-gamut colors are clipped before resampling, contrary to this ADR's "no premature clipping"; a test documents the clamping on a Display P3 profile. The ICC stage still runs serially in front of the row pipeline; moving it into the workers is the next step for this boundary.
- 2026-11-10 — The ICC adapter now opts into moxcms 0.9.1's floating-point extended-range matrix-shaper path (ADR-0023). Its input remains the decoder's rendered RGB ICC, and its output remains linear-light sRGB with signed values until final output quantization. The prior clamping test now requires preservation and fails on the old path. Selected samples from CC0 Display P3 and Adobe-compatible ICC files, plus independently generated variants, are checked against a LittleCMS 2.19 float transform; provenance and hashes are in `tests/fixtures/icc/README.md`. LUT-profile and intent-specific gamut behavior, P3/ICC photographs, and HDR rejection corpus remain open. This corrects the 2026-11-06 limitation without claiming that the proposed general graph transform is complete.

## 2026-11-12: independent oracle evidence for the working-linear stage

**Resize (#18).** `tests/resize_oracle.rs` compares the public facade's Area and Lanczos3 output (lossless WebP input, captured final rows, `F32` and `F64Reference`) with two oracles that share no code with `src/quality.rs` or the executors: retained ImageMagick 7.1.2-35 Q16-HDRI linear-light results and a separately written direct 2D summation (`tests/support/resize_oracle.rs`). ImageMagick's Lanczos is forced to the exact sinc; Ferrisma's Area equals ImageMagick `-scale` on downscaled axes and `-filter Triangle` on upscaled ones (a unit box integrated over unit pixels is a tent), so the fixtures apply the matching operator per axis. Cases: 2.1x and 2.2x upscale, 80x and 60x downscale, odd crops, mixed axis scales, a one-pixel column, opaque edges, a checkerboard, straight-alpha stripes, fully transparent pixels with saturated hidden color, and random alpha. Results: oracle and ImageMagick agree within `1.7e-7` linear (bound `1e-6`, derived from float32 storage); the engine matches both on all 73,119 compared RGB samples, alpha differs by one code only at exact rounding ties (asserted); a broader sweep (identity, 1.5x, 2.37x, 16x, 120x/160x, 1 x 1, anisotropic, far-corner crop, one- and two-pixel sources) matches the in-tree oracle on all 138,606 RGB samples. Every sRGB8 code round-trips at identity geometry. Tolerances are ADR-0021 rule 4, adopted unchanged. One intentional output-step difference is recorded in ADR-0014. Display P3 input through the rendered-ICC policy stays within a derived `1.66e-3` linear bound around the oracle on 108,888 samples, while an oracle that clips before filtering leaves that bound on 24,884, so out-of-gamut values provably survive until the output step. Provenance and regeneration: `tests/fixtures/resize/README.md`.

**ICC and CICP (#17, #41).** The rendered-ICC adapter no longer ignores CICP beside the profile. Decoder CICP, and a well-formed RGB `cicp` tag inside the profile, must be sRGB, linear sRGB or Display P3 and must agree with the profile transform on seven probe colors within `2e-3` linear; PQ, HLG, unknown and contradicting signals are a controlled `UnsupportedColor`. Before this change a PQ or HLG JPEG XL file was converted through the decoder's synthesized ICC as if it were SDR. Miscoded profile tags (moxcms 0.9.1 writes `[11, 13, 1, 0]` into its own Display P3 profile) are not trusted as descriptions, but a PQ/HLG transfer in them still rejects. The bounded ICC header check of ADR-0015 now runs before moxcms, which accepted a declared size beyond the data. A real photograph (the libavif Paris JPEG with its compact sRGB ICC v4 profile) and the same crop tagged as Display P3 match a LittleCMS 2.19 float transform within ADR-0023's `8e-4` on all samples (`tests/icc_photo.rs`). LUT-based profiles, intents other than relative colorimetric and a photograph corpus remain open; this ADR stays Proposed.

## 2026-11-12: HDR transfer rejection independent of CICP

Rule 7's PQ/HLG rejection is now applied from the transfer function itself
by both JPEG XL adapters, not only through CICP evidence. Before this change,
an enum-signalled PQ or HLG image with custom primaries (or, for libjxl-rs,
a non-D65, non-DCI white point) had no CICP anywhere, and the rendered-ICC
stage converted its approximation profile as SDR. Refusals in the
CICP-beside-ICC check now name their reason (`CicpBesideIcc`). Evidence and
the pending AVIF `nclx`-beside-ICC decision are recorded in ADR-0015
(2026-11-12, review of the v1.0 integration).

## 2026-11-12: per-channel table for 8-bit matrix-shaper input (issue #219; confirmed 2026-11-15)

**Confirmed by the owner on 2026-11-15** (until then pending owner
confirmation, with the instruction to revert the commit `perf(icc): evaluate
8-bit matrix-shaper profiles through a channel table` to restore exact
moxcms output if rejected). The table stays, and moxcms stays the CMS: the
table is built from and checked against moxcms, and deeper inputs, LUT
profiles and gray profiles go through moxcms directly. Extending the table to
10- and 12-bit input was discussed (technically possible, about 36 KiB and
147 KiB); it is not done now and is a post-1.0 idea, to be measured first.

**Mechanism.** A matrix-shaper profile converted into linear sRGB computes
`M · [trc_r(r), trc_g(g), trc_b(b)]`. Each output is a sum of three
independent per-channel terms, so for 8-bit input the whole transform is the
sum of three entries of a 768-entry table (`cms::ChannelTable`). The entries
are moxcms's own outputs for single-channel input (`[v, 0, 0]`, `[0, v, 0]`,
`[0, 0, v]`): the table carries moxcms's curves and matrix, and only the
order of the final float additions differs. The table is built only on the
existing extended-range matrix-shaper path (XYZ PCS, matrix-shaper, no
device-to-PCS LUT tags) and only for 8-bit decoder rows; float input,
LUT-based profiles and every other path stay on moxcms unchanged. At
construction the table must map black to zero for each channel and must
match moxcms within `CHANNEL_TABLE_BOUND = 2.5e-7` linear on 1,024
single-channel and gray probes and a 17³ grid; otherwise the adapter keeps
the moxcms path. The table is 9 KiB, unbudgeted like the moxcms transform
object it sits beside.

This changes *how* the rendered profile is evaluated, not *what* is evaluated:
the profile stays the input's only color description, no profile is
recognized as sRGB by name or header, and ADR-0015's rule that an ICC header
is not a transform is unchanged. CICP beside the profile is still checked
against the moxcms transform.

**Measured bound.** Largest |table − moxcms| over all 2^24 8-bit triplets
(`cms::tests::channel_table_exhaustive_deviation`, run in release, ignored by
default): 5.96e-8 for moxcms's sRGB and the Paris photograph's sRGB v4
profile, 1.19e-7 for Display P3 v4, Adobe RGB (1998) and Display P3 gamma
2.2. That is one unit in the last place of f32 near 1.0. The always-run
`channel_table_stays_within_the_bound_of_moxcms` checks the same bound on
348,416 deterministic triplets per profile (every R against 65 G and 17 B
values, plus 65,536 pseudo-random triplets) and that every table column is
monotone; the argument for why a sample bounds the cube is in its comment.
Existing LittleCMS and reference-matrix tolerances (`8e-4`, `1e-5` at the
sRGB knee, `2e-3` for CICP agreement) are unchanged and pass.

**Output effect.** The difference can flip a final rounding. On a synthetic
6000×4000 JPEG to lossless WebP 1600×1067 on one transform thread, 1 of
5,121,600 RGB samples changed by one code with a Display P3 profile and 6 with
the sRGB profile; the lossy WebP bytes of the sRGB case changed, the Display P3
case's did not, and 8- and 10-bit AVIF output with all cores did not change.
The earlier experiment saw 10-bit AVIF bytes change on another input. Speed
is in ADR-0023 and the
[performance analysis](../benchmarks/v1.0-engine-performance-analysis-2026-11-12.md#applied-fixes-2026-11-12-evening).
Re-evaluate if moxcms changes its matrix-shaper evaluation, if a profile
class is admitted to the extended path whose transform is not separable, or
if the owner revises the confirmation of 2026-11-15 (then revert).

## 2026-11-15: gray ICC profiles (owner decision on grayscale, ADR-0043)

Gray input is accepted in every format since 2026-11-15. Under
`UseRenderedIcc` a gray (`GRAY`) profile beside gray samples is converted
by moxcms from `Layout::Gray` into linear-light sRGB RGB with the same
destination, intent and extended range as RGB profiles: the profile's tone
curve gives the luminance Y, which a D50 neutral carries to R = G = B in
linear sRGB. Alpha bypasses the transform as for RGBA; the conversion is
not deferred to the executor because its rows grow. A gray profile is not
an RGB profile and the reverse: a profile whose data color space is not
the one of the decoded channels is refused with `IccColorSpaceMismatch`,
not reinterpreted. A CICP code point beside a gray profile cannot be
checked with RGB probes and is refused (`CicpBesideIcc`); no built-in
reader reports one. A gray profile's own `cicp` tag is honored only as an
HDR refusal. Evidence: `cms::tests::gray_profiles_convert_gray_into_rgb_like_moxcms`
(bit for bit against moxcms called directly, and within 1e-5 of the gamma
curve computed independently) and `format_parity::a_gray_icc_profile_is_converted_by_its_tone_curve`
(JPEG and JPEG XL files carrying the same gamma-2.2 profile).

## 2026-11-15: rendering intent is relative colorimetric (owner decision)

**Decision (owner, 2026-11-15; not a working decision).** The rendered-ICC
stage converts with the **relative colorimetric** intent. `src/cms.rs`
sets `TransformOptions::rendering_intent` to `RelativeColorimetric`
explicitly; the intent is neither the library default nor read from the
profile header. It is a fixed part of the color contract, documented here
and in the [supported matrix](../supported-matrix.md#color-policy); it is
not per-input information, so the processing report does not carry it.
This resolves open question 1 of [ADR-0042](0042-no-silent-loss-refuse-or-report.md).

**What it means.**

- *Matrix/TRC profiles* (colorants and tone curves, no `A2B*` tables;
  every profile the repository's tests use): moxcms 0.9.1 does not read
  the intent on its matrix-shaper path (`transform.rs`, the branch taken
  when source and destination are both matrix shapers without LUTs). The
  output does not change by one code value; the existing color tests and
  oracles (`tests/resize_oracle.rs`, `tests/icc_photo.rs`,
  `jxl_color_tests`, `cms::tests`, `tests/supported_matrix.rs`) pass
  unchanged.
- *LUT-based profiles* (`A2B0`/`A2B1`/`A2B2`, `mAB `): moxcms selects the
  table by intent (`get_device_to_pcs`: `A2B0` for perceptual, `A2B1` for
  relative colorimetric). Before this decision the engine used moxcms'
  default, perceptual, so `A2B0`; now it uses `A2B1`. In moxcms 0.9.1 the
  perceptual (and saturation) intent also triggers black-point detection
  and scaling inside the LUT path (`conversions/bpc.rs`,
  `lut_transforms.rs`); relative colorimetric applies none. moxcms has no
  separate black-point-compensation switch (`TransformOptions` lists one
  only as a comment), so there is nothing else to keep at its former
  value; the other options (`allow_use_cicp_transfer`,
  `prefer_fixed_point`, the interpolation method and weight scale) are
  unchanged at moxcms' defaults.
- Evidence: `cms::tests::lut_profiles_convert_with_the_relative_colorimetric_table`
  builds an sRGB profile with distinct `A2B0` and `A2B1` lut16 tables
  through moxcms' writer and shows that the engine's output equals moxcms
  with `RelativeColorimetric` and differs from `Perceptual` (and fails
  with the former default). The repository has no real LUT-based profile
  fixture; one stays open under #17 and #211.

**Alternatives considered.**

- *Perceptual* (moxcms' default, used implicitly until now). Its
  gamut-compression tables are vendor-defined and not uniquely specified,
  so the same source differs between profile authors, and it brought
  moxcms' black-point scaling with it.
- *The intent in the profile header.* The header field is often an unset
  default rather than an author's choice, so it is not a reliable signal
  of intent.
- 2026-11-26 — Finalized as a living record, owner decision: status Accepted; stale passages corrected in place, dropped decisions marked, open questions limited to open issues.

## 2026-11-27: `IccTableCache`, small-image cutoff, fused linear writes, and deferred 8-bit `GrayTable` (issue #219)

Four remaining optimizations from issue #219 are now implemented while preserving ADR-0015 (exact profile-byte matching, full `moxcms` verification, and CICP-beside-ICC enforcement) and ADR-0022 (sequential == parallel and `Engine::transcode_batch` == single-image `transcode` byte-identity):

1. **Batch-scoped, `MemoryBudget`-backed ICC cache (`cms::IccTableCache`):** Created inside multi-item `Engine::transcode_batch` calls (`0` allowance for single-item batches) and dropped before returning, so a long-lived `Engine` retains **0 bytes** between calls (ADR-0004). Stores at most 32 validated profiles (each ≤ 256 KiB) under a separate batch cache allowance (default `min(512 KiB, smallest_item_budget / 16)`, configurable via `Engine::with_icc_cache_bytes`, observable via `ProcessingReport::batch_icc_cache_peak_bytes`), giving a combined batch managed memory bound of `workers × largest_item_budget + batch_icc_cache_allowance` ([ADR-0022](0022-parallel-row-pipeline-and-engine.md)). Every retained heap allocation (`Vec<CachedProfile>` capacity, fallibly allocated `Vec<u8>` profile keys, alignment-padded `Arc` allocations, and `ChannelTable` / `GrayTable` payloads) is reserved against the cache's internal `MemoryBudget` — never `moxcms::TransformF32Executor` instances and never ineligible LUT RGB profiles (which skip probing on a miss anyway). Positive 8-bit table conversions also drop the temporary `moxcms` executor immediately after table verification, so batch cache hits skip `moxcms` entirely. Keyed by a 64-bit FNV-1a digest plus exact raw profile-byte equality so hash collisions are impossible; cache hits return only `Arc` handles without copying profile bytes. Decoder-reported CICP beside the profile and color-space layout checks still run on every cache hit. The lock is never held across `moxcms` calls.
2. **Crop- and cache-invariant small-image cutoffs:** For 8-bit RGB/RGBA (`ChannelTable`, where `ChannelTable::build` probes 7,473 pixels), table selection depends solely on full pre-crop source dimensions (`source_pixels >= RGB_TABLE_MIN_PIXELS = 10_000`) and applies identically on cache hits and cache misses, preserving crop-region byte-identity (ADR-0020) and batch == single-image `transcode` identity (ADR-0022). For 8-bit gray/gray+alpha (`GrayTable`, which is bit-identical to `moxcms` on all 256 codes), table selection uses the resolved upright source crop (`resolved_crop_pixels >= GRAY_TABLE_MIN_PIXELS = 512`) and likewise applies identically on cache hits and cache misses so managed-memory budget admission never depends on cache warmth or batch worker scheduling.
3. **Fused table lookup directly into `linear` (`RowConversion::convert_to_linear_rgba`):** `ChannelTable` (768 × `[f32; 4]`, 12 KiB) and `GrayTable` (256 × `[f32; 4]`, 4 KiB) validate finiteness (and overflow safety for the three-term RGB sum) once at table construction, report `scratch_channels() == (0, 0)` so `ConversionScratch` allocates zero per-thread scratch or converted-row buffers, and write premultiplied linear-sRGB RGBA directly into `linear` (bit-identical to `convert` + `linearize_row`). Eligible 8-bit RGB (`ChannelTable`, 12 KiB) and grayscale (`GrayTable`, 4 KiB) conversions both reserve their table payload against the image's own `MemoryBudget` identically across standalone transcodes, cache-disabled batches, cold misses, and warm cache hits so admission and `peak_managed_bytes` never depend on cache warmth.
4. **Exact 256-entry `GrayTable` and deferred Gray/GrayAlpha ICC conversion:** `RowPlan` now tracks `conversion.input_channels()` separately from output channels `C`, allowing 1-channel Gray (`1 → 3`) and 2-channel GrayAlpha (`2 → 4`) ICC conversions — both 8-bit `GrayTable` and `F32` `moxcms` paths — to defer onto `parallel_execute` worker threads.

Evidence: `cms::tests::{icc_table_cache_reuses_positive_and_negative_entries_and_checks_exact_bytes, small_image_cutoff_skips_tables_below_threshold, fused_channel_and_gray_tables_are_bit_identical_to_two_pass_linearize}`, `fast_execute_tests::deferred_gray_and_gray_alpha_icc_are_byte_identical_across_thread_counts`, `pipeline_tests::engine_batch_with_shared_icc_matches_single_transcode_byte_for_byte`, runnable benchmark `examples/icc_orientation_bench.rs`, and interleaved A/B timings and RSS in [ADR-0023](0023-decode-side-work-and-scaling-policy.md).
