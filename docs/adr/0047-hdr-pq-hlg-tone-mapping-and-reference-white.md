# ADR-0047: Opt-in HDR (PQ and HLG) pass-through, tone mapping, and reference white

- **Status:** Accepted
- **Date:** 2026-12-08
- **Last reviewed:** 2026-12-11
- **Supersedes:** None (extends [ADR-0015](0015-typed-output-color-signals.md) and [ADR-0016](0016-working-color-space-and-transform-boundaries.md) rule 7 with explicit opt-in HDR-to-HDR pass-through and HDR-to-SDR tone mapping)
- **Related:** [0014](0014-linear-srgb-straight-alpha.md), [0015](0015-typed-output-color-signals.md), [0016](0016-working-color-space-and-transform-boundaries.md), [0020](0020-kernel-crate-and-isa-dispatch.md), [0021](0021-working-precision-policy.md), [0022](0022-parallel-row-pipeline-and-engine.md), [0040](0040-stable-public-contract-and-compatibility-policy.md), [0042](0042-no-silent-loss-refuse-or-report.md), [0043](0043-formats-behave-alike.md), [0045](0045-recipe-api.md), [0046](0046-chroma-aware-native-avif-yuv-pipeline.md), [supported matrix](../supported-matrix.md), [silent-drops audit](../silent-drops-audit-2026-11-15.md), issue #28, issue #511

## Context

Ferrisma's output pipeline targets SDR linear-light sRGB (`[1, 8, 0, 1]` working
space, quantized to SDR sRGB at 8–16 bits for AVIF, WebP, and JPEG XL). Until
now, [ADR-0016](0016-working-color-space-and-transform-boundaries.md) rule 7
refused every PQ (SMPTE ST 2084, H.273 transfer 16) and HLG (ARIB STD-B67 /
ITU-R BT.2100, H.273 transfer 18) input unconditionally with
`ProcessingErrorKind::UnsupportedColor` and `RefusalReason::HdrTransfer`.

Refusing HDR by default remains essential under
[ADR-0042](0042-no-silent-loss-refuse-or-report.md): converting HDR content to
SDR necessarily compresses dynamic range and requires explicit decisions about
diffuse reference white, nominal display peak luminance, and highlight roll-off.
Doing so implicitly would silently change the picture.

At the same time, real-world still-image pipelines routinely receive BT.2100 PQ
and HLG AVIF and JPEG XL assets (for example smartphone HDR captures and WCG
stills) and need a deterministic, color-accurate, memory-bounded SDR delivery
path without dropping down to an external tool. Issue #28 tracks defining and
implementing PQ and HLG ingestion, reference white, and tone mapping in the
engine crate.

## Decision

### 1. Default stays fail-closed (`HdrPolicy::Refuse`); pass-through and tone mapping are explicitly opt-in

Add `HdrPolicy` to `TransformOptions` and `Recipe` (CLI `--hdr=refuse|preserve|tonemap`),
defaulting to `HdrPolicy::Refuse`:

- **`HdrPolicy::Refuse` (default):** refuses PQ (H.273 transfer 16) and HLG
  (H.273 transfer 18) inputs with `ProcessingErrorKind::UnsupportedColor` and
  `RefusalReason::HdrTransfer` under every `InputProfilePolicy`, preserving
  100% of existing default behavior.
- **`HdrPolicy::Preserve` (added 2026-12-09):** preserves supported typed PQ
  (transfer 16) and HLG (transfer 18) inputs end-to-end as HDR output in
  formats that carry HDR signaling — AVIF (10/12-bit, `nclx` primaries +
  transfer + full-range YCbCr matrix + `clli`) and JPEG XL (10–16-bit lossy
  VarDCT and lossless Modular, enum D65 primaries + PQ/HLG transfer +
  `intensity_target`). Samples are decoded through the exact optical EOTF/inverse
  OETF into optical linear light in the input's native primaries, resampled in
  premultiplied optical linear light (ADR-0014), and re-encoded with the exact
  PQ/HLG OETF at the output depth.
  - **10-bit minimum & SDR-output refusal (ADR-0042, ADR-0043):** BT.2100 PQ
    and HLG require at least 10 bits per channel. Under `HdrPolicy::Preserve`,
    WebP outputs, explicit 8-bit or 9-bit AVIF/JXL depth requests, and external
    `EncoderBackend`s with `supports_hdr_output() == false` are refused
    identically across AVIF and JPEG XL inputs with
    `ProcessingErrorKind::UnsupportedColor` and `RefusalReason::HdrTransfer`
    rather than silently collapsing HDR into SDR or 8-bit. When an HDR input
    reports 8 bits per channel under `BitDepth::FollowInput`, output depth
    promotes to 10 bits. SDR inputs pass through unaffected under
    `HdrPolicy::Preserve`.
- **`HdrPolicy::ToneMapToSdr(HdrToneMapOptions)`:** explicitly opts in to
  tone-mapping supported typed HDR inputs into the engine's diffuse-white-relative
  linear-light sRGB working space (`[1, 8, 0, 1]`).

### 2. Supported signals and cross-format parity (ADR-0043)

Any input format that emits a typed, full-range RGB or gray CICP signal with no
conflicting embedded ICC profile takes the exact same HDR tone-mapping stage
(`src/hdr.rs`), regardless of container (AVIF `nclx`, JPEG XL enum color
encoding, or any future format adapter carrying H.273 CICP):

- **Transfers:** PQ (`16`, SMPTE ST 2084 / ITU-R BT.2100) and HLG (`18`, ARIB
  STD-B67 / ITU-R BT.2100).
- **Primaries (D65 white point):** BT.2020 / BT.2100 (`9`), Display P3 (`12`),
  and BT.709 / sRGB (`1`).
- **Layouts:** `Rgb`, `Rgba` (straight alpha), `Gray`, and `GrayAlpha` (straight
  alpha). Straight alpha bypasses the EOTF and tone-mapping curve untouched and
  is premultiplied in linear-light sRGB after tone mapping (ADR-0014).
- **Refusals that stay fail-closed:**
  - Typed PQ/HLG signals whose primaries or white point lie outside `{1, 9, 12}`
    D65 (for example JPEG XL custom primaries or white point E, or AVIF with
    unsupported primaries) remain refused with `RefusalReason::HdrTransfer` in
    every format.
  - Embedded ICC profiles carrying an HDR `cicp` tag remain refused
    (`RenderedIccRequiresOptIn` without `UseRenderedIcc`, `CicpBesideIcc` under
    `UseRenderedIcc`), because arbitrary ICC tables/approximations are not
    authoritative ST 2084 / BT.2100 curves.
  - Native planar AVIF YUV (`NativeYuvPolicy`, ADR-0046) remains SDR-only:
    combining `HdrPolicy::ToneMapToSdr` with `NativeYuvPolicy::GammaDomainStrict`
    refuses an HDR AVIF with `RefusalReason::NativeYuvPrecondition`, while
    `NativeYuvPolicy::GammaDomainOrFallback` routes explicitly to
    `ExecutionPath::LinearRgb` where `HdrToneMapSource` runs.

### 3. Explicit reference white, peak luminance, HLG reference mode, and tone-mapping operators

`HdrToneMapOptions` exposes four explicit, validated controls:

- **`reference_white_nits: f32`** (default **`203.0` cd/m²** per ITU-R BT.2408
  Table 1; CLI `--hdr-reference-white=<nits>`). Admitted range: finite,
  `10.0..=10_000.0` cd/m².
- **`source_peak_nits: Option<f32>`** (default `None`, resolving to the ITU-R
  BT.2408 / BT.2100 nominal mastering/display peak of **`1000.0` cd/m²** under
  display-referred mode, or `reference_white_nits / hlg_inverse_oetf(0.75)`
  under `HlgReferenceMode::SceneReferred`, clamped to
  `reference_white_nits..=10_000.0`; CLI `--hdr-peak-nits=<nits>`). When set,
  must be finite and within `reference_white_nits..=10_000.0` cd/m².
  - Using one deterministic nominal peak across formats preserves exact
    cross-format parity (ADR-0043) regardless of whether container metadata
    (`clli` / `intensity_target`) is present.
- **`hlg_mode: HlgReferenceMode`** (added 2026-12-09; default
  **`HlgReferenceMode::DisplayReferred`**; CLI `--hdr-hlg-mode=display|scene`):
  - **`DisplayReferred` (default):** applies the ITU-R BT.2100-2 scene-to-display
    OOTF (`gamma = 1.2 * 1.111^(log2(L_W / 1000))`) so 75% HLG signal equals
    203 cd/m² at 1000 cd/m² peak (ITU-R BT.2408).
  - **`SceneReferred`:** skips the display OOTF and scales HLG scene-linear
    light directly so 75% HLG (`hlg_inverse_oetf(0.75)`) anchors at
    `reference_white_nits`, matching scene-referred camera workflows. Ignored
    for PQ inputs (`HdrToneMappingReport::hlg_mode == None` for PQ).
- **`operator: ToneMapOperator`** (default **`ToneMapOperator::Bt2408Eetf`**;
  CLI `--hdr-operator=bt2408|reinhard|hable`):
  - **`Bt2408Eetf`:** ITU-R BT.2390-11 §5.4.1 / BT.2408 Hermite roll-off spline
    in perceptual PQ space with knee start `KS = clamp(1.5 * maxLum - 0.5, 0, maxLum)`
    and monotone tangent clamp `min(1 - KS, 3 * (maxLum - KS))`. Preserves
    shadows and diffuse midtones 1:1 below the knee (for 203/1000 nits, knee
    ~90 cd/m² so 18% diffuse gray at 36.54 cd/m² passes through 1:1 unchanged),
    rolls diffuse white (203 cd/m²) cleanly onto the shoulder (~0.785 linear /
    ~90% sRGB), and maps `source_peak_nits` smoothly to `1.0`.
  - **`Reinhard`:** Extended Reinhard luminance roll-off
    `x * (1 + x / x_max^2) / (1 + x)` in diffuse-white-relative linear light
    (`x = min(L, L_peak) / L_white`, `x_max = L_peak / L_white`), mapping `0` to
    `0` and `L_peak` to `1.0` with unit shadow slope.
  - **`Hable`:** John Hable (Uncharted 2) filmic shoulder curve normalized by
    `Hable(2 * x_max)` so `0` maps to `0` and `L_peak` maps to `1.0`.

Invalid or non-finite option values fail before opening or decoding any input
with `ProcessingErrorKind::InvalidOptions` (CLI exit status 2). On the CLI,
supplying `--hdr-operator=`, `--hdr-reference-white=`, `--hdr-peak-nits=`, or
`--hdr-hlg-mode=` without `--hdr=tonemap` is refused as a usage error (ADR-0042:
options without effect).

### 4. Exact transfer math, gamut conversion, and streaming architecture

All transfer, tone-mapping, and primaries arithmetic executes in pure safe
`f64` Rust (`src/hdr.rs`, `#![forbid(unsafe_code)]`, zero assembly per ADR-0044)
and narrows once to `f32` for the linear-light working pipeline:

1. **Non-finite check:** any `NaN` or `±Inf` input color sample returns
   `Error::NonFinitePixelSample` (`MalformedInput`); any non-finite or
   out-of-`[0, 1]` straight alpha returns `Error::InvalidAlphaValue`. Finite
   color samples slightly outside `[0, 1]` (for example lossy XYB overshoot in
   JPEG XL) are clamped to `[0, 1]` at the transfer boundary so fractional
   powers never produce `NaN`.
2. **EOTF to display linear RGB (cd/m²):**
   - **PQ (ST 2084):** exact constants `m1 = 2610/16384`, `m2 = 2523/4096 * 128`,
     `c1 = 3424/4096`, `c2 = 2413/4096 * 32`, `c3 = 2392/4096 * 32`, scaled by
     `10_000.0` cd/m².
   - **HLG (BT.2100 / ARIB STD-B67):** exact inverse OETF (`a = 0.17883277`,
     `b = 1 - 4a`, `c = 0.5 - a * ln(4a)`) followed by the BT.2100 scene-to-display
     OOTF `F_c = L_W * Y_S^(gamma - 1) * E_c`, where `Y_S` uses the exact CIE
     luminance row of the input primaries and
     `gamma = 1.2 * 1.111^(log2(L_W / 1000))` (ITU-R BT.2100-2 Note 5f; exactly
     `1.2` at `1000.0` cd/m², mapping ITU-R BT.2408 75% HLG white to `203.0`
     cd/m²).
3. **Hue-preserving max-RGB scalar tone mapping:** compute
   `M = max(F_R, F_G, F_B)` in display cd/m², evaluate the selected operator
   `T(M) in [0, 1]`, and scale `F` by `T(M) / M`. This preserves exact D65
   neutral gray (`R = G = B`), preserves exact chromaticity ratios without
   per-channel hue skew, and bounds all source-primary components to `[0, 1]`.
4. **Wide-gamut primaries conversion:** transform linear source RGB into
   linear-light sRGB via the exact W3C CSS Color 4 §19 two-step D65 rational
   matrices (`BT2020_TO_XYZ_D65` or `P3_TO_XYZ_D65`, then `XYZ_D65_TO_SRGB`).
   Consistent with ADR-0016 rule 5, out-of-sRGB-gamut linear values stay
   unclipped through linear-light resampling and are bounded at the final sRGB
   output quantization stage.
5. **Zero-full-frame streaming, parallel deferral, and SIMD / exact-table acceleration (amended 2026-12-11, issue #511):** both `HdrToneMapSource`
   (SDR tone mapping) and `HdrLinearSource` (HDR pass-through, added 2026-12-09)
   implement `DecodeSource` (`SampleType::F32`) and
   `RowConversion::convert_to_linear_rgba` with `(0, 0)` scratch channels so
   `execute_fast` / `parallel_execute`, `execute_quality`, and `Recipe` run
   linearization/tone mapping directly on worker threads with zero extra
   full-frame or per-thread scratch allocations. On the fast path, HDR row
   decoding and BT.2408 tone mapping run in L1-resident 64-pixel chunks using
   `ferrisma-kernels` `LanesF64` SIMD kernels (`pq_eotf_unit`,
   `pq_eotf_unit_f64`, `pq_oetf_unit_f64`, `hlg_inverse_oetf`,
   `pow_positive_f64`), 256-entry exact `f64` LUTs for `U8` inputs, and
   narrowing tie-refinement (`narrow_hdr_linear_sample`, `narrow_tonemap_rgb`,
   `narrow_tonemap_gray`) so emitted `f32` working samples remain bit-identical
   to the scalar `f64::powf`/`exp` reference while avoiding per-sample scalar
   transcendentals. Under `HdrPolicy::Preserve`, the output quantizer
   (`quantize_into` / `quantize_linear_row` / `final_rgba`) dispatches on
   `OutputTransfer::{Srgb, Pq, Hlg}` and bypasses the 1:1 sRGB identity
   shortcut so PQ/HLG pass-through always encodes exact PQ/HLG samples at the
   resolved 10–16-bit output depth: 10-bit (`max_code = 1023`) and 12-bit
   (`max_code = 4095`) PQ and HLG outputs use lazily built `OnceLock`
   IEEE-754 bit-prefix bucketed exact monotone threshold tables (10–25 KiB
   each, bit-identical to the scalar `f64` OETF across every `f32` in `[0, 1]`),
   while 11-bit and 13–16-bit HDR outputs use `ferrisma-kernels`
   `linear_to_pq_u16` / `linear_to_hlg_u16` with half-code tie refinement.

### 5. Zero silent loss observability & HDR metadata (ADR-0042)

- Add `Discarded::HdrDynamicRange` (CLI `hdr-dynamic-range`), inserted into
  `ProcessingReport::discarded` **only** when HDR tone mapping actually ran on
  an HDR input (never on SDR inputs or under `HdrPolicy::Preserve`).
- Add `Discarded::HdrMetadata` (CLI `hdr-metadata`, added 2026-12-09), inserted
  whenever container HDR metadata cannot be carried into the output:
  - AVIF `clli` (Content Light Level Information) is preserved verbatim on
    AVIF-to-AVIF `HdrPolicy::Preserve` (never reported as `HdrMetadata` or
    `UnknownContainerData`), and reported as `Discarded::HdrMetadata` when
    writing JPEG XL or SDR outputs.
  - AVIF `mdcv` (Mastering Display Colour Volume) is inspected separately from
    other unknown container properties and reported as `Discarded::HdrMetadata`
    until writer support exists.
  - JPEG XL non-standard `intensity_target` (neither the transfer's standard
    target — 10,000 cd/m² for PQ, 1,000 cd/m² for HLG — nor libjxl's 255 cd/m²
    SDR placeholder) is preserved verbatim on JXL-to-JXL `HdrPolicy::Preserve`
    and reported as `Discarded::HdrMetadata` when writing AVIF or SDR outputs.
- Add `ProcessingReport::hdr_policy: HdrPolicy`,
  `ProcessingReport::hdr_tone_mapping: Option<HdrToneMappingReport>` (reporting
  `transfer`, `primaries`, `operator`, `reference_white_nits`,
  `source_peak_nits`, and `hlg_mode: Option<HlgReferenceMode>`), and
  `ProcessingReport::hdr_output: Option<HdrOutputReport>` (reporting preserved
  `transfer`, `primaries`, `clli: Option<HdrContentLightLevel>`, and
  `intensity_target_nits: Option<f32>`).
- Emit `hdr_policy=`, `hdr_tone_mapping=`, and `hdr_output=` on the CLI
  `report:` line before the final `discarded=` key.
- Include `hdr_policy` (including `preserve` and `hlg_mode` when
  `SceneReferred`) in `Recipe::canonical_json()` and `Recipe::hash()`.

## Consequences

+ Callers can explicitly **preserve** BT.2100 PQ and HLG images end-to-end
  across AVIF (10/12-bit) and JPEG XL (10–16-bit lossy and lossless), including
  cross-format AVIF <-> JXL with crop and true optical linear-light resize, OR
  explicitly **tone-map** them into SDR AVIF, WebP, or JPEG XL with configurable
  reference white, nominal peak, operator, and scene/display HLG mode through
  `transcode`, `Engine::transcode_batch`, `Recipe`, and the CLI.
+ Default behavior (`HdrPolicy::Refuse`) is 100% unchanged: no existing caller
  can experience silent HDR dynamic-range loss, and `HdrPolicy::Preserve`
  refuses SDR-only outputs (WebP, 8/9-bit depth, SDR-only backends) explicitly
  with `RefusalReason::HdrTransfer`.
+ Zero `unsafe` code in the engine crate, zero assembly, zero full-frame
  intermediate allocation, and deterministic bit-identical output across thread
  counts and `Recipe` multi-target execution.
+ Full ADR-0042 and ADR-0043 compliance: identical math, refusal reasons, and
  reporting across AVIF and JPEG XL, with `Discarded::HdrDynamicRange` and
  `Discarded::HdrMetadata` distinguishing preserved vs dropped HDR properties.
- Gain-map synthesis/application (`tmap` / Ultra HDR / `jhgm`) and AVIF `mdcv`
  writing remain outside the scope of this ADR; any present gain map or `mdcv`
  is explicitly reported via `Discarded::GainMap` / `Discarded::HdrMetadata`.
- Automatic peak derivation from `clli` / `intensity_target` during SDR tone
  mapping remains intentionally opt-in via explicit `source_peak_nits` so AVIF
  and JPEG XL inputs without matching metadata stay strictly symmetric.

## Alternatives considered

- **Tone-map HDR inputs by default:** rejected under ADR-0016 rule 7 and
  ADR-0042. Dynamic-range compression changes pixel brightness and contrast
  materially and must remain an informed caller choice.
- **Per-channel tone mapping (`T(R), T(G), T(B)`):** rejected because independent
  channel roll-off shifts saturated highlight hues (for example red/orange
  toward yellow). Max-RGB scalar gain preserves chromaticity ratios and keeps
  source channels bounded in `[0, 1]`.
- **Pure CIE luminance (`Y`) scaling without channel bound:** rejected because
  highly saturated bright primaries (for example pure Rec. 2020 blue at
  1000 cd/m², whose `Y` is only 59.3 cd/m²) receive gain `1.0` and hard-clip
  in the blue channel with complete loss of highlight gradation.
- **Accept embedded HDR ICC profiles via `moxcms`:** rejected under ADR-0015;
  arbitrary ICC profile curves/LUTs do not guarantee exact ST 2084 / BT.2100
  transfer semantics or reference-white scaling.

## Validation

- Unit tests in `src/hdr.rs`: ST 2084 PQ EOTF/OETF round-trip and BT.2408
  203-nit anchor (58.07% signal); BT.2100 HLG inverse OETF continuity at 0.5,
  system gamma 1.2 at 1000 nits, and BT.2408 75% signal = 203 cd/m²; W3C CSS
  Color 4 BT.2020 → linear sRGB D65 white invariance and primary entries;
  strict monotonicity and bounds across `Bt2408Eetf`, `Reinhard`, and `Hable`
  (including extreme white/peak ratios); option validation; and bit-identity
  between direct `DecodeSource::read_region` and deferred
  `RowConversion::convert_to_linear_rgba` across `U8`/`F32` and all four
  channel layouts.
- End-to-end integration suite `tests/hdr_tone_mapping.rs`:
  - Default `HdrPolicy::Refuse` regression checks across AVIF and JPEG XL PQ/HLG
    fixtures (`RefusalReason::HdrTransfer`).
  - Opt-in tone mapping across real AVIF HDR fixtures (`cicp-p3-hlg.avif`,
    `cicp-pq-identity.avif`, `cicp-hlg-limited.avif`, `cicp-hlg.avif`,
    `colors_hdr_rec2020.avif`, `colors_hdr_p3.avif`, `colors_hdr_srgb.avif`,
    `seine_hdr_rec2020.avif`, `seine_hdr_gainmap_srgb.avif`) and JPEG XL HDR
    fixtures (`lossless-pq.jxl`, `lossless-hlg.jxl`, `xyb-pq.jxl`).
  - Cross-format parity (ADR-0043): identical color-signal, discarded-set, and
    tone-mapping behavior across AVIF and JPEG XL, and identical refusal of
    unsupported primaries / embedded HDR ICC profiles.
  - Straight alpha preservation without color bleed on HDR RGBA inputs and
    `F32` vs `F64Reference` / single-thread vs multi-thread / `Recipe`
    single-decode parity.
  - CLI `--hdr=preserve`, `--hdr=tonemap`, `--hdr-operator=`,
    `--hdr-reference-white=`, `--hdr-peak-nits=`, `--hdr-hlg-mode=display|scene`,
    `report:` line keys (`hdr_policy=`, `hdr_tone_mapping=`, `hdr_output=`,
    `discarded=hdr-dynamic-range` / `hdr-metadata`), and usage-error refusals.
  - End-to-end HDR-to-HDR pass-through (`HdrPolicy::Preserve`) across 10/12-bit
    AVIF -> AVIF, JXL -> JXL (lossy & lossless), and cross-format AVIF <-> JXL
    with crop and optical linear-light resize (verifying exact CICP, unclipped
    4000-nit PQ / 100% HLG luminance preservation, optical 500-nit averaging of
    0/1000-nit stripes, straight alpha, and 12-bit Display P3 / sRGB primaries).
  - Refusal parity under `HdrPolicy::Preserve` for WebP, explicit 8/9-bit
    AVIF/JXL, and SDR-only external `EncoderBackend`s (`RefusalReason::HdrTransfer`).
  - Quantitative AVIF/JXL tone-mapping symmetry across reference whites
    (`100`, `203`, `300` nits) and `HlgReferenceMode::DisplayReferred` vs
    `SceneReferred`.
  - HDR metadata preservation vs `Discarded::HdrMetadata` for AVIF `clli`
    (roundtripped AVIF -> AVIF, reported on AVIF -> JXL / SDR) and JPEG XL
    custom `intensity_target` (roundtripped JXL -> JXL, reported on JXL -> AVIF
    / SDR), plus `tests/discarded_report.rs`.
  - Single-decode multi-target `Recipe` HDR `Preserve` (AVIF + JXL) matching
    standalone `transcode` byte-for-byte.
- Existing refusal, parity, and discarded-report suites (`tests/color_signal_and_refusals.rs`,
  `tests/format_parity.rs`, `tests/supported_matrix.rs`, `tests/discarded_report.rs`,
  `src/refusal_reason_tests.rs`, `src/jxl_color_tests.rs`) remain green.

## Review when

- AVIF `mdcv` (Mastering Display Colour Volume) writing or gain-map generation /
  application (`tmap`, Ultra HDR, `jhgm`) is added to the pipeline.
- Soft gamut compression (chroma-preserving Rec. 2020 → sRGB gamut mapping
  beyond linear-light out-of-gamut preservation + final output clamp) is
  evaluated for wide-gamut SDR outputs.
- Automatic peak derivation from `clli` / `intensity_target` is requested as an
  explicit opt-in mode.

## Amendment log

- 2026-12-08 — Initial accepted record defining opt-in PQ and HLG HDR-to-SDR
  tone mapping, ITU-R BT.2408 reference white, exact EOTF/primaries arithmetic,
  streaming `HdrToneMapSource`, `Discarded::HdrDynamicRange`, report/CLI
  observability, and cross-format parity (issue #28).
- 2026-12-09 — Completed HDR PQ and HLG pipeline for issue #28: added
  `HdrPolicy::Preserve` (10/12-bit AVIF and 10–16-bit lossy/lossless JPEG XL
  HDR pass-through with optical linear-light resampling, CICP/enum signaling,
  AVIF `clli` and JXL `intensity_target` preservation, and explicit refusal of
  WebP / 8–9-bit / SDR-only backends with `RefusalReason::HdrTransfer`),
  `HlgReferenceMode::{DisplayReferred, SceneReferred}` (`--hdr-hlg-mode=`),
  `HdrOutputReport` / `HdrContentLightLevel` (`hdr_output=`), and
  `Discarded::HdrMetadata` (`hdr-metadata`) across `transcode`, `Recipe`, and
  the CLI.
- 2026-12-11 — **Issue #511: eliminate per-sample scalar `f64::powf` / `ln` / `exp` on HDR input, BT.2408 tone mapping, and HDR output quantization.**
  - **Change:**
    - **HDR output (`src/hdr.rs::quantize_row_hdr`):** added lazily initialized `OnceLock` exact monotone `u32` threshold tables (`HdrOutputTable`, 10–25 KiB L1-resident with IEEE-754 `f32` bit-prefix bucket indexing; max bucket span `1` for PQ 10-bit, `2` for HLG 10-bit, `4` for PQ 12-bit, `7` for HLG 12-bit) for 10-bit (`max_code = 1023`) and 12-bit (`max_code = 4095`) PQ and HLG outputs, and routed 11-bit and 13–16-bit HDR outputs through `Kernels::linear_to_pq_u16` and `Kernels::linear_to_hlg_u16` (with per-lane half-code tie refinement).
    - **HDR input & tone mapping (`crates/ferrisma-kernels` + `src/hdr.rs`):** added `LanesF64` division-free `fast_log2` (`m in [2/3, 4/3)`, degree-15 Estrin, `< 5e-14` abs), `exp2_small` (degree-7 on `[-0.26, 0.0]`, `< 2e-15` rel), `log2_pq_ratio` (degree-8 on `[PQ_C1, 1.0]`, `< 4e-14` abs), direct `hlg_inverse_oetf` polynomial (degree-14 on `[0.5, 1.0]`, `< 2.4e-14` rel, plus fast all-`<= 0.5` branch), and 4× vector unrolling across 7 safe kernels (`pq_eotf_unit`, `pq_eotf_unit_f64`, `pq_oetf_unit_f64`, `hlg_inverse_oetf`, `pow_positive_f64`, `linear_to_pq_u16`, `linear_to_hlg_u16`) at `Scalar`, `Neon`, `Avx2`, and opt-in `Avx512` (zero assembly, `#![forbid(unsafe_code)]` preserved in the engine crate). `RowConversion::convert_to_linear_rgba` now receives `&Kernels`, processes 64-pixel L1-resident chunks (`HdrRowConversion`, `HdrLinearRowConversion`), precomputes `ToneMapParams` constants (removing per-pixel `hlg_system_gamma` and `hlg_inverse_oetf(0.75)` calls), bypasses `pq_oetf` and below-knee BT.2408 roll-off on PQ inputs, eliminates per-channel rescale copies in `map_linear_chunk_rgb`, uses exact 256-entry `f64` LUTs for `U8` inputs, and refines only samples near an `f32` rounding boundary so outputs remain **bit-identical** to the scalar `f64` reference.
  - **Correctness & accuracy evidence:**
    - Exhaustive sweep over all **1,065,353,217** `f32` values in `[0.0, 1.0]` (`cargo test --release -p ferrisma --lib hdr_output_tables_match_reference_exhaustively_over_all_unit_f32 -- --ignored`): **0 mismatches** across all 4 tables (PQ 10-bit, PQ 12-bit, HLG 10-bit, HLG 12-bit), plus edge-case tests for `NaN`, `±Inf`, `-0.0`, subnormals, and every rounding midpoint (`hdr_output_tables_match_reference_on_every_threshold_and_edge_case`).
    - Kernel differential tests (`crates/ferrisma-kernels/tests/differential.rs`) verified on both native AArch64 NEON and Rosetta 2 x86-64 AVX2 (`ROSETTA_ADVERTISE_AVX=1 --target x86_64-apple-darwin`): **0 code mismatches** for `linear_to_pq_u16` and `linear_to_hlg_u16` across all half-code neighborhoods at 8/10/12/16-bit, and `< 2e-13` relative error (`< 4e-14` absolute for `pq_oetf_unit_f64`) across `Scalar`/`Neon`/`Avx2`.
    - Engine unit tests (`accelerated_hdr_conversions_are_bit_identical_to_scalar_f64_reference`, `deferred_and_direct_conversions_are_bit_identical_across_layouts`, `hdr_linear_source_direct_matches_deferred_across_layouts`): **exact bit-identity** (`0` ULP difference) against the scalar `f64::powf`/`exp` reference across PQ/HLG, `U8`/`F32`, all 4 layouts, and all 3 operators.
  - **Reproducible microbenchmarks** (Apple M1 Ultra, 20 CPUs, 64 GiB RAM, macOS 27.2.0, `rustc 1.100.0-nightly (5a2be9f5f 2026-09-06)`, NEON, best of 3; baseline at commit `56fcf930` vs after #511):

    ```sh
    cargo test --release -p ferrisma --lib bench_issue_511 -- --ignored --nocapture
    ```

    | Case | Baseline (`56fcf930`) | After #511 | Speedup |
    | --- | ---: | ---: | ---: |
    | `quantize_row_hdr` PQ 10-bit (1.71 MP) | 147.54 ms | 6.74 ms | 21.89× |
    | `quantize_row_hdr` PQ 12-bit (1.71 MP) | 148.45 ms | 9.16 ms | 16.21× |
    | `quantize_row_hdr` PQ 16-bit (1.71 MP) | 146.51 ms | 47.03 ms | 3.12× |
    | `quantize_row_hdr` HLG 10-bit (1.71 MP) | 17.68 ms | 7.72 ms | 2.29× |
    | `quantize_row_hdr` HLG 12-bit (1.71 MP) | 17.65 ms | 11.64 ms | 1.52× |
    | `quantize_row_hdr` HLG 16-bit (1.71 MP) | 17.64 ms | 14.15 ms | 1.25× |
    | `quantize_row_deep` SDR sRGB 10-bit (ref, 1.71 MP) | 11.10 ms | 11.33 ms | 0.98× |
    | `PQ BT.2020 -> sRGB BT.2408` (mixed, 24 MP F32) | 6377.48 ms | 975.28 ms | 6.54× |
    | `PQ BT.2020 -> sRGB BT.2408` (bright, 24 MP F32) | 6570.55 ms | 938.13 ms | 7.00× |
    | `HLG Display BT.2020 -> sRGB BT.2408` (mixed, 24 MP F32) | 4189.08 ms | 635.26 ms | 6.59× |
    | `HLG Scene BT.2020 -> sRGB BT.2408` (mixed, 24 MP F32) | 3218.37 ms | 498.99 ms | 6.45× |
    | `PQ BT.2020 -> sRGB Reinhard` (mixed, 24 MP F32) | 2796.55 ms | 742.29 ms | 3.77× |
    | `HdrLinear PQ Preserve` (mixed, 24 MP F32) | 2145.38 ms | 586.52 ms | 3.66× |
    | `HdrLinear HLG Preserve` (mixed, 24 MP F32) | 197.90 ms | 158.27 ms | 1.25× |
    | `linearize_row` SDR F32 sRGB (ref, 24 MP F32) | 150.37 ms | 156.58 ms | 0.96× |

  - **Reproducible 24 MP end-to-end CLI benchmarks** (same host; 3 runs each under `/usr/bin/time -l`, minimum `transform_us`/`total_us`, maximum RSS; inputs generated from committed `codecs/libavif-rs/upstream/libavif/tests/data/seine_hdr_rec2020.avif` and `tests/fixtures/avif-color/cicp-hlg.avif` scaled to `6000×4000` 10-bit AVIF; baseline binary at `56fcf930` vs after #511):

    ```sh
    # Generate 24 MP 10-bit AVIF test inputs from committed fixtures:
    ferrisma codecs/libavif-rs/upstream/libavif/tests/data/seine_hdr_rec2020.avif /tmp/bench-24mp-pq-10b.avif 6000 4000 --hdr=preserve --avif-depth=10 --avif-speed=10 --encoder-threads=0
    ferrisma tests/fixtures/avif-color/cicp-hlg.avif /tmp/bench-24mp-hlg-10b.avif 6000 4000 --hdr=preserve --avif-depth=10 --avif-speed=10 --encoder-threads=0
    ferrisma codecs/libavif-rs/upstream/libavif/tests/data/seine_hdr_rec2020.avif /tmp/bench-24mp-sdr-10b.avif 6000 4000 --hdr=tonemap --avif-depth=10 --avif-speed=10 --encoder-threads=0

    # Timed invocations (3 reps each under /usr/bin/time -l):
    ferrisma /tmp/bench-24mp-pq-10b.avif /tmp/out.webp 1600 1067 --hdr=tonemap --transform-threads=1 --encoder-threads=1
    ferrisma /tmp/bench-24mp-pq-10b.avif /tmp/out.webp 1600 1067 --hdr=tonemap --transform-threads=8 --encoder-threads=1
    ferrisma /tmp/bench-24mp-pq-10b.avif /tmp/out.avif 1600 1067 --hdr=preserve --avif-depth=10 --avif-speed=10 --transform-threads=1 --encoder-threads=1
    ferrisma /tmp/bench-24mp-pq-10b.avif /tmp/out.avif 1600 1067 --hdr=preserve --avif-depth=10 --avif-speed=10 --transform-threads=8 --encoder-threads=1
    ferrisma /tmp/bench-24mp-hlg-10b.avif /tmp/out.webp 1600 1067 --hdr=tonemap --transform-threads=1 --encoder-threads=1
    ferrisma /tmp/bench-24mp-hlg-10b.avif /tmp/out.webp 1600 1067 --hdr=tonemap --transform-threads=8 --encoder-threads=1
    ```

    | Case | Baseline `transform` | After #511 `transform` | Speedup | Baseline `total` | After #511 `total` | RSS before → after | `peak_managed` | Output SHA-256 |
    | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | --- |
    | PQ 24 MP → 1600×1067 WebP (tonemap, `t=1`) | 6246.5 ms | 913.1 ms | 6.84× | 6619.5 ms | 1291.2 ms | 310.5 → 310.6 MiB | 166.1 MiB | identical |
    | PQ 24 MP → 1600×1067 WebP (tonemap, `t=8`) | 819.4 ms | 109.6 ms | 7.48× | 1004.8 ms | 298.6 ms | 339.7 → 339.1 MiB | 175.7 MiB | identical |
    | PQ 24 MP → 1600×1067 PQ 10-bit AVIF (preserve, `t=1`) | 2260.9 ms | 613.4 ms | 3.69× | 2579.8 ms | 931.9 ms | 357.8 → 358.9 MiB | 169.4 MiB | identical |
    | PQ 24 MP → 1600×1067 PQ 10-bit AVIF (preserve, `t=8`) | 268.0 ms | 52.8 ms | 5.07× | 403.2 ms | 182.7 ms | 389.2 → 388.8 MiB | 179.0 MiB | identical |
    | HLG 24 MP → 1600×1067 WebP (tonemap, `t=1`) | 4402.5 ms | 1048.7 ms | 4.20× | 4738.2 ms | 1390.9 ms | 308.7 → 309.0 MiB | 166.1 MiB | identical |
    | HLG 24 MP → 1600×1067 WebP (tonemap, `t=8`) | 567.8 ms | 127.7 ms | 4.45× | 726.6 ms | 288.0 ms | 338.6 → 339.5 MiB | 176.3 MiB | identical |
    | SDR 24 MP → 1600×1067 SDR 10-bit AVIF (control, `t=1`) | 206.9 ms | 206.8 ms | 1.00× | 566.8 ms | 567.3 ms | 359.4 → 359.2 MiB | 169.4 MiB | identical |
    | SDR 24 MP → 1600×1067 WebP (control, `t=1`) | 204.1 ms | 204.2 ms | 1.00× | 612.6 ms | 618.3 ms | 310.8 → 310.9 MiB | 166.1 MiB | identical |
