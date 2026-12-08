# ADR-0047: Opt-in HDR (PQ and HLG) tone mapping and reference white

- **Status:** Accepted
- **Date:** 2026-12-08
- **Last reviewed:** 2026-12-08
- **Supersedes:** None (extends [ADR-0015](0015-typed-output-color-signals.md) and [ADR-0016](0016-working-color-space-and-transform-boundaries.md) rule 7 with an explicit opt-in HDR-to-SDR ingestion path)
- **Related:** [0014](0014-linear-srgb-straight-alpha.md), [0015](0015-typed-output-color-signals.md), [0016](0016-working-color-space-and-transform-boundaries.md), [0021](0021-working-precision-policy.md), [0022](0022-parallel-row-pipeline-and-engine.md), [0040](0040-stable-public-contract-and-compatibility-policy.md), [0042](0042-no-silent-loss-refuse-or-report.md), [0043](0043-formats-behave-alike.md), [0045](0045-recipe-api.md), [0046](0046-chroma-aware-native-avif-yuv-pipeline.md), [supported matrix](../supported-matrix.md), [silent-drops audit](../silent-drops-audit-2026-11-15.md), issue #28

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

### 1. Default stays fail-closed (`HdrPolicy::Refuse`); tone mapping is explicitly opt-in

Add `HdrPolicy` to `TransformOptions` and `Recipe` (CLI `--hdr=refuse|tonemap`),
defaulting to `HdrPolicy::Refuse`:

- **`HdrPolicy::Refuse` (default):** refuses PQ (H.273 transfer 16) and HLG
  (H.273 transfer 18) inputs with `ProcessingErrorKind::UnsupportedColor` and
  `RefusalReason::HdrTransfer` under every `InputProfilePolicy`, preserving
  100% of existing default behavior.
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

### 3. Explicit reference white, peak luminance, and tone-mapping operators

`HdrToneMapOptions` exposes three explicit, validated controls:

- **`reference_white_nits: f32`** (default **`203.0` cd/m²** per ITU-R BT.2408
  Table 1; CLI `--hdr-reference-white=<nits>`). Admitted range: finite,
  `10.0..=10_000.0` cd/m².
- **`source_peak_nits: Option<f32>`** (default `None`, resolving to the ITU-R
  BT.2408 / BT.2100 nominal mastering/display peak of **`1000.0` cd/m²**, raised
  to `reference_white_nits` if diffuse white exceeds `1000.0` cd/m²; CLI
  `--hdr-peak-nits=<nits>`). When set, must be finite and within
  `reference_white_nits..=10_000.0` cd/m².
  - Automatic extraction from container mastering/content light level metadata
    (AVIF `clli` / JPEG XL `intensity_target`) is not yet wired because
    container readers currently treat `clli` as uninterpreted container data
    (`Discarded::UnknownContainerData`); using one deterministic nominal peak
    across formats preserves exact cross-format parity (ADR-0043).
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
supplying `--hdr-operator=`, `--hdr-reference-white=`, or `--hdr-peak-nits=`
without `--hdr=tonemap` is refused as a usage error (ADR-0042: options without
effect).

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
5. **Zero-full-frame streaming and parallel deferral:** `HdrToneMapSource`
   implements `DecodeSource` and emits `ColorEncoding::Cicp([1, 8, 0, 1])`
   (`SampleType::F32`), implementing `RowConversion::convert_to_linear_rgba`
   with `(0, 0)` scratch channels so `execute_fast` / `parallel_execute` and
   `Recipe` execute tone mapping directly on worker threads with zero extra
   full-frame or per-thread scratch allocations.

### 5. Zero silent loss observability (ADR-0042)

- Add `Discarded::HdrDynamicRange` (CLI `hdr-dynamic-range`), inserted into
  `ProcessingReport::discarded` **only** when HDR tone mapping actually ran on
  an HDR input (never on SDR inputs).
- Add `ProcessingReport::hdr_policy: HdrPolicy` and
  `ProcessingReport::hdr_tone_mapping: Option<HdrToneMappingReport>` (reporting
  `transfer`, `primaries`, `operator`, `reference_white_nits`, and resolved
  `source_peak_nits`).
- Emit `hdr_policy=` and `hdr_tone_mapping=` on the CLI `report:` line before
  the final `discarded=` key.
- Include `hdr_policy` in `Recipe::canonical_json()` and `Recipe::hash()`.

## Consequences

+ Callers can explicitly ingest and resize BT.2100 PQ and HLG images (AVIF and
  JPEG XL, Rec. 2020 / Display P3 / sRGB primaries, opaque / straight alpha /
  monochrome) into SDR AVIF, WebP, or JPEG XL through `transcode`,
  `Engine::transcode_batch`, `Recipe`, and the CLI.
+ Default behavior (`HdrPolicy::Refuse`) is 100% unchanged: no existing caller
  can experience silent HDR dynamic-range loss.
+ Zero `unsafe` code, zero assembly, zero full-frame intermediate allocation,
  and deterministic bit-identical output across thread counts and `Recipe`
  multi-target execution.
+ Full ADR-0042 and ADR-0043 compliance: identical math and reporting across
  AVIF and JPEG XL, with `Discarded::HdrDynamicRange` and `hdr_tone_mapping`
  always present when tone mapping ran.
- HDR output encoding (writing PQ/HLG AVIF or JPEG XL, or preserving/applying
  gain maps) is intentionally out of scope for this ADR; outputs remain SDR
  sRGB.
- Container `clli` (MaxCLL) metadata is not yet auto-read from AVIF containers;
  callers with mastering peaks above 1000 cd/m² pass `source_peak_nits`
  explicitly.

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
  - CLI `--hdr=tonemap`, `--hdr-operator=`, `--hdr-reference-white=`,
    `--hdr-peak-nits=`, `report:` line keys (`hdr_policy=`, `hdr_tone_mapping=`,
    `discarded=hdr-dynamic-range`), and usage-error refusals.
- Existing refusal, parity, and discarded-report suites (`tests/color_signal_and_refusals.rs`,
  `tests/format_parity.rs`, `tests/supported_matrix.rs`, `tests/discarded_report.rs`,
  `src/refusal_reason_tests.rs`, `src/jxl_color_tests.rs`) remain green.

## Review when

- Container adapters expose validated `clli` / `MaxCLL` or JPEG XL
  `intensity_target` metadata and automatic peak derivation is considered.
- HDR output encoding (PQ/HLG AVIF or JPEG XL output) or gain-map generation /
  application is added to the pipeline.
- Soft gamut compression (chroma-preserving Rec. 2020 → sRGB gamut mapping
  beyond linear-light out-of-gamut preservation + final output clamp) is
  evaluated for wide-gamut SDR outputs.

## Amendment log

- 2026-12-08 — Initial accepted record defining opt-in PQ and HLG HDR-to-SDR
  tone mapping, ITU-R BT.2408 reference white, exact EOTF/primaries arithmetic,
  streaming `HdrToneMapSource`, `Discarded::HdrDynamicRange`, report/CLI
  observability, and cross-format parity (issue #28).
