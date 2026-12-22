# ADR-0054: Opt-in alpha flattening (`flatten`)

- **Status:** Accepted
- **Date:** 2026-12-22
- **Last reviewed:** 2026-12-22
- **Supersedes:** None
- **Related:** [ADR-0004](0004-buffer-ownership-and-budget.md), [ADR-0014](0014-linear-srgb-straight-alpha.md), [ADR-0015](0015-typed-output-color-signals.md), [ADR-0016](0016-working-color-space-and-transform-boundaries.md), [ADR-0021](0021-working-precision-policy.md), [ADR-0022](0022-parallel-row-pipeline-and-engine.md), [ADR-0040](0040-stable-public-contract-and-compatibility-policy.md), [ADR-0042](0042-no-silent-loss-refuse-or-report.md), [ADR-0043](0043-formats-behave-alike.md), [ADR-0045](0045-recipe-api.md), [ADR-0046](0046-chroma-aware-native-avif-yuv-pipeline.md), [ADR-0047](0047-hdr-pq-hlg-tone-mapping-and-reference-white.md), [ADR-0050](0050-png-codec-and-input-output.md), [ADR-0051](0051-post-downscale-sharpening.md), [ADR-0053](0053-jpeg-output-and-ferrisma-jpeg-enc.md), [ADR-0056](0056-canvas-extend-padding.md), [ADR-0057](0057-image-compositing-overlays.md)

## Context

Ferrisma preserves straight alpha across PNG, WebP, AVIF, and JPEG XL and fails closed with `RefusalReason::UnsupportedOutputAlpha` whenever a transparent image targets a no-alpha output such as JPEG ([ADR-0053](0053-jpeg-output-and-ferrisma-jpeg-enc.md), [ADR-0042](0042-no-silent-loss-refuse-or-report.md)). Real-world asset pipelines frequently need to deliver opaque images — especially JPEG fallbacks (`og:image`, email, PDF) or solid-background thumbnails — from transparent PNG, WebP, AVIF, or JPEG XL sources without silently guessing a matte color.

Adding alpha flattening must satisfy Ferrisma's architectural invariants:

1. **Strictly opt-in and default-off:** Callers that do not configure `flatten` must observe bit-identical outputs and preserve `RefusalReason::UnsupportedOutputAlpha` for transparent inputs targeting JPEG.
2. **Linear-light compositing accuracy (ADR-0014, ADR-0021):** Compositing in gamma-encoded sRGB darkens anti-aliased edges and semi-transparent overlays (for example, 50% white over black evaluates to gamma-space 128 instead of physical midpoint 188). Compositing must happen in linear light using Ferrisma's exact sRGB EOTF and satisfy ADR-0021's 1-code bound between `WorkingPrecision::F32` and `WorkingPrecision::F64Reference` for both 8-bit and 16-bit outputs.
3. **Zero full-frame extra allocation (ADR-0004):** Flattening must stream in `O(1)` per row without materializing extra full-frame buffers, integrate with sequential, parallel (`parallel_execute`), `F64Reference` (`quality_execute`), and `Recipe` shared-intermediate execution, and allow encoders to reserve smaller opaque frames.
4. **Explicit color and HDR boundaries (ADR-0015, ADR-0042, ADR-0047):** `FlattenOptions` specifies an opaque SDR sRGB8 background color. Mixing SDR sRGB bytes into PQ/HLG HDR optical luminance (`HdrPolicy::Preserve`) is physically meaningless and must fail closed rather than silently producing wrong brightness or primaries.
5. **Grayscale and format parity (ADR-0043):** Default (`flatten: None`) and SDR opaque inputs must remain 100% byte-identical to pre-ADR-0054 output (no change to existing opaque grayscale PNG callers); `GrayAlpha` flattened onto an achromatic background (`r == g == b`) emits opaque `ColorType::Grayscale` where supported (PNG, including after neutral D65 HDR tone mapping or standard TRC gray ICC conversion), while chromatic backgrounds promote cleanly to opaque RGB.

## Decision

### 1. Public API (`src/flatten.rs`, ADR-0040 style)

- Add `ferrisma::pipeline::FlattenOptions` (`#[non_exhaustive]`, `Clone`, `Copy`, `Debug`, `PartialEq`, `Eq`, `Hash`, `PartialOrd`, `Ord`, `Default` = white `#ffffff`, `Display` = `#rrggbb`) in `src/flatten.rs` (zero `unsafe`; crate retains `#![forbid(unsafe_code)]`):
  - Constructors: `FlattenOptions::rgb(r, g, b)`, `FlattenOptions::white()`, `FlattenOptions::black()`, and `FlattenOptions::from_hex(&str) -> Result<Self, ProcessingError>` accepting strict case-insensitive `#RGB`, `RGB`, `#RRGGBB`, and `RRGGBB` without whitespace or alpha components (failing with `ProcessingErrorKind::InvalidOptions` on invalid input).
  - Getters & builders: `r()`, `g()`, `b()`, `to_rgb()`, `is_achromatic()`, `with_r()`, `with_g()`, `with_b()`, `with_rgb()`.
- Wire into:
  - `TransformOptions::flatten(&self) -> Option<FlattenOptions>` / `with_flatten(Option<FlattenOptions>)` (default `None`).
  - `ProcessingReport::flatten: Option<FlattenOptions>`: reports the applied background color when alpha flattening ran on an input with an alpha channel, or `None` when disabled or when the input was already opaque (no-op).
  - `Recipe`: recipe-wide default via `Recipe::flatten()` / `Recipe::with_flatten(Option<FlattenOptions>)` (default `None`), plus per-variant override via `Variant::with_flatten(Option<FlattenOptions>)` / `Variant::effective_flatten(Option<FlattenOptions>)` and fluent `Recipe::variant_flatten(Option<FlattenOptions>)`. A variant with no override inherits the recipe default; `with_flatten(Some(bg))` overrides the background; `with_flatten(None)` explicitly disables flattening for that variant even when the recipe sets a default. Canonical JSON v2 omits `"flatten"` when a variant's effective flatten is `None` (keeping all existing `RecipeHash` values unchanged) and emits `"flatten":"#rrggbb"` when active.
  - CLI (`src/cli.rs`): `--flatten=<color>` supporting `#RGB`, `RGB`, `#RRGGBB`, `RRGGBB`, `white`, and `black` (single-use flag; invalid values fail with exit status 2 before reading input). The `report:` line emits `flatten=none` or `flatten=#rrggbb` alongside `composites=` and `extend=` before `discarded=`.
  - Node.js binding (`bindings/node`): deferred to a focused follow-up PR so the separate napi-rs package and TypeScript definitions stay cleanly decoupled from this core engine change.

### 2. Exact mathematical semantics and pipeline stage order

- **Linear-light Porter-Duff `source-over`:** Convert background sRGB `(r, g, b)` to linear-light sRGB `[0.0, 1.0]` in `f64` using Ferrisma's exact piecewise sRGB EOTF (`working_color::decode_srgb`). Given a filtered premultiplied linear-light pixel `(p_r, p_g, p_b, a_raw)`:
  1. Reject any non-finite component with `Error::NonFinitePixelSample`.
  2. Clamp alpha to `[0.0, 1.0]`: `a = a_raw.clamp(0.0, 1.0)` (matching ADR-0014's overshoot rule).
  3. If `a <= 0.0` (including exact zero and negative Lanczos3 alpha lobes): emit `c_out = bg_linear` (preventing negative ringing lobes from darkening or discoloring transparent background regions).
  4. Otherwise (`0.0 < a <= 1.0`): emit `c_out = p_c + bg_linear * (1.0 - a)` with `a_out = 1.0`.
- **Pipeline stage order (`resize → sharpen → composite → flatten → quantize → extend`):**
  - Resampling, optional post-downscale sharpening ([ADR-0051](0051-post-downscale-sharpening.md)), and optional linear-light overlay compositing ([ADR-0057](0057-image-compositing-overlays.md)) run on premultiplied straight-alpha linear-light samples first; flattening composites the finished foreground+overlay pixels onto the opaque background immediately before output quantization, and optional canvas extension ([ADR-0056](0056-canvas-extend-padding.md)) pads the quantized rows afterward.
  - **Rationale & trade-off:** Flattening *before* resizing, sharpening, or compositing would mix background pixels into foreground edges during resampling, cause unsharp-mask halos against the matte color, and prevent translucent watermarks over transparent regions from flattening cleanly onto the same solid background (for example, transparent base + translucent watermark + `flatten` → JPEG). Running `extend` *after* `flatten` preserves explicit translucent padding (`ExtendBackground::Solid` with `a < 255` promotes back to alpha on PNG/WebP/AVIF/JXL and fails closed on JPEG with `UnsupportedOutputAlpha`), while opaque `Solid` and `Edge` padding keep the flattened image opaque. The trade-off is that negative Lanczos3 alpha lobes outside hard transparent boundaries are clamped to `a = 0` (emitting pure background) rather than ringing against the background.
- **Working precision (ADR-0021):** Both `F64Reference` (`quality_execute`) and `F32` (`fast_execute`, `parallel_execute`) convert the sRGB8 background and perform the `p + bg * (1 - a)` blend in `f64` (narrowing once to `f32` on the fast path before exact sRGB8 table / `f64`-lane `linear_to_srgb_u16` quantization). However, two upstream `f32` resampling instabilities can exceed ADR-0021's 1-code bound when fed into alpha flattening:
  1. **Lanczos3 alpha cancellation:** Negative Lanczos3 lobes can cancel filtered alpha across `0.0` with opposite signs in `f32` vs `f64` (for example, a 7×1 → 6×1 RGBA8 row where `+3.05e-9` in `f32` passes the `alpha <= 0` cutoff and emits RGB8 `88` / RGB16 `22506`, while `-5.78e-9` in `f64` emits background `0`).
  2. **Long Area weight-sum drift & extended-range cancellation:** Summing many `f32` Area taps on opaque alpha-1.0 pixels can drift slightly below `1.0` (`delta = 1 - alpha > 0`), leaking `bg * delta` onto the steep 12.92× sRGB dark toe (exceeding 1 RGB16 code on `104×104 → 1×1` and `1000×1 → 1×1`, and exceeding 1 RGB8 code on `40000×1 → 1×1`). Likewise, extended-range linear inputs outside `[0, 1]` (rendered ICC profiles, Display P3 matrices, or `SampleType::F32` streams) can suffer catastrophic opposite-sign cancellation in `f32` even on a 4×1 → 1×1 Area average (losing a small surviving positive channel between two large opposite-sign samples).
  - Therefore `effective_working_precision` promotes flattened transparent targets that actually resample (`crop != target_size`) to `WorkingPrecision::F64Reference` (honestly reported in `ProcessingReport::working_precision` across `transcode`, `Recipe`, and `run_batch`) whenever:
    - `filter == ResizeFilter::Lanczos3`, OR
    - `filter == ResizeFilter::Area` and (`output_depth > 8` OR the source may emit extended-range linear samples (`SampleType::F32` or non-sRGB-primaries CICP) OR combined horizontal + vertical taps exceed `MAX_F32_FLATTEN_AREA_TAPS = 128`).
  - 1:1 flattened transforms (`crop == target_size`, single tap `weight = 1.0`, error `<= 0.05` sRGB16 codes) and short 8-bit bounded-sRGB `Area` resizes (`SampleType::U8`, CICP `[1, 13, 0, 1]`, `N_x + N_y <= 128`, error `<= 0.051` sRGB8 codes on the dark toe) stay on fast `F32` SIMD + parallel execution and share `SharedLinearF32` in `Recipe` when all targets stay `F32`, matching `F64Reference` within `<= 1` code and remaining 100% bit-identical across single-threaded, multi-threaded (`parallel_execute`), `Recipe`, and `run_batch` execution.

### 3. Grayscale, opaque inputs, HDR, native AVIF YUV, and ADR-0042

- **SDR opaque input (no alpha channel):** Strict no-op. Flattening does not run, 1:1 sRGB identity bypass and native AVIF YUV pass-through stay active, `ProcessingReport::flatten` reports `None`, and output bytes (including `ColorType::Truecolor` PNG layout on opaque grayscale inputs) are 100% bit-identical to `flatten: None` and pre-ADR-0054 `main`.
- **Grayscale vs RGB:**
  - Default (`flatten: None`) and opaque `Gray` inputs: unchanged from `main` (PNG emits `ColorType::Truecolor` for opaque inputs and `ColorType::TruecolorAlpha` for `GrayAlpha`).
  - `GrayAlpha` input + achromatic background (`r == g == b`): flattened in linear light (`R == G == B`), emitting opaque `ColorType::Grayscale` (8-bit or 16-bit) in `PngSink` (and neutral `R == G == B` opaque RGB/YUV in WebP, JPEG, AVIF, and JPEG XL, whose current engine sinks emit 3-channel RGB/YCbCr/YUV) whenever no composite layers are active and any `extend` padding is also opaque achromatic (`Edge` or opaque `Solid` with `r == g == b`). Active composite layers or chromatic `Solid` extend promote PNG cleanly to `ColorType::Truecolor`, and translucent `Solid` extend promotes to `ColorType::TruecolorAlpha`. Grayscale provenance is preserved through neutral color conversions (`HdrToneMapSource` on D65 primaries and standard TRC gray ICC profiles in `IccSrgbSource`), while LUT-based gray ICC profiles that can emit chromatic tint keep `ColorType::Truecolor`.
  - `GrayAlpha` input + chromatic background (`!(r == g == b)`): promoted to opaque RGB (`ColorType::Truecolor`, 8-bit or 16-bit in `PngSink`).
  - `RGBA` input + any background: emits opaque RGB (`ColorType::Truecolor` in PNG; opaque RGB/YUV without alpha in WebP, JPEG, AVIF, JPEG XL).
- **Synergy with `jpeg-write` (ADR-0053):** Transparent PNG/WebP/AVIF/JXL inputs with `flatten: Some(...)` emit opaque samples and encode cleanly to JPEG without `UnsupportedOutputAlpha`. Without `flatten`, transparent inputs targeting JPEG continue to fail closed with `RefusalReason::UnsupportedOutputAlpha`.
- **HDR and working color space (ADR-0015, ADR-0047):**
  - Under `HdrPolicy::ToneMapToSdr`: HDR PQ/HLG inputs tone-map to SDR linear-light sRGB first, then `flatten` composites cleanly over the SDR sRGB background.
  - Under `HdrPolicy::Preserve` on **any** HDR input (PQ/HLG, opaque or transparent): **fail closed** before decoding with `ProcessingErrorKind::UnsupportedColor` and `RefusalReason::HdrTransfer`, because the working space is optical PQ/HLG in native HDR primaries rather than SDR sRGB. (When `NativeYuvPolicy::GammaDomainStrict` is also active on an AVIF input, `RefusalReason::NativeYuvPrecondition` takes precedence before the `HdrTransfer` check, matching the existing native-YUV AVIF pipeline order. SDR inputs under `HdrPolicy::Preserve` run in SDR linear sRGB as usual.)
  - Any unsupported / non-sRGB color encoding continues to fail closed before execution.
- **1:1 identity bypass and native AVIF YUV (ADR-0021, ADR-0046):**
  - When an input carries alpha and `flatten` is `Some`, the 1:1 sRGB identity bypass is disabled so linear-light compositing always runs.
  - Under `NativeYuvPolicy::GammaDomainStrict` on an AVIF input with alpha and `flatten: Some`, the pipeline refuses with `RefusalReason::NativeYuvPrecondition`; under `NativeYuvPolicy::GammaDomainOrFallback`, it explicitly falls back to `ExecutionPath::LinearRgb`. Opaque AVIF inputs without alpha continue on native YUV unaffected.
- **No silent loss (ADR-0042):** `flatten` is an explicit caller-requested transform (like `Crop`, `Resize`, and `SharpenOptions`), not a silent drop, so no new `Discarded` variant is added; `ProcessingReport::flatten` and CLI `flatten=` make its application explicit. `Discarded::HiddenColor` continues to be reported whenever an alpha-0 input pixel carried nonzero hidden color (whose hidden RGB is discarded during compositing).
- **Streaming & `Recipe` shared intermediates:** Flattening is fused into quantization (`O(1)` extra memory, zero extra row or frame buffers). In `Recipe`, `GeometryKey` includes the target's effective `flatten`, so targets sharing identical `(crop, width, height, flatten)` share a single resized and flattened intermediate (`SharedQuantized` or `SharedLinearF32`), while targets with different backgrounds or unflattened alpha stay isolated; encoder frame reservations account for the reduced opaque frame size.

## Consequences

- **Positive:**
  - Callers can explicitly composite transparent PNG, WebP, AVIF, and JPEG XL assets onto any sRGB background color in linear light across `transcode`, `Recipe`, and the CLI, unlocking clean transparent-to-JPEG workflows while preserving fail-closed `UnsupportedOutputAlpha` by default.
  - Zero extra managed memory (`O(1)` fused at quantization), smaller opaque output reservations across all encoders, and 1-channel `ColorType::Grayscale` PNG output for achromatically flattened `GrayAlpha` inputs without altering default `flatten: None` output.
  - Full byte-identity across single-threaded, multi-threaded, and multi-target `Recipe` execution.
- **Negative / Trade-offs:**
  - `FlattenOptions` is currently scoped to opaque SDR sRGB8 backgrounds; HDR background colors (in nits/PQ/HLG) and `bindings/node` exposure are deferred until requested.
  - WebP, JPEG, AVIF, and JPEG XL output sinks still emit 3-channel RGB/YCbCr/YUV (with exact neutral `R == G == B`) rather than 1-channel monochrome streams.

## Alternatives considered

1. **Gamma-encoded sRGB compositing:** Rejected; violates ADR-0014 and produces physically darkened semi-transparent edges (128 vs 188 for 50% white over black).
2. **Flatten before resize / sharpen:** Rejected; mixes background pixels into foreground edges during resampling and causes sharpening halos against the matte color.
3. **Implicit white/black fallback for JPEG output:** Rejected under ADR-0042 and ADR-0053; transparency-to-opaque conversion must always be an explicit caller choice.
4. **Silently scale SDR sRGB background into PQ/HLG under `HdrPolicy::Preserve`:** Rejected under ADR-0042 and ADR-0047; reference white and gamut mapping into HDR optical luminance cannot be guessed silently.

## Validation

- Unit tests in `src/flatten.rs`: strict `#RGB`/`RGB`/`#RRGGBB`/`RRGGBB` and CLI color parsing, getters/builders, `is_achromatic`, 50% white/black linear midpoint (`188`), exhaustive 0..=255 sRGB8 background round-trip at 8-bit and 16-bit, Lanczos3 alpha clamping, and non-finite rejection.
- End-to-end integration suite `tests/flatten.rs`:
  - Linear-light `source-over` midpoint accuracy (`188`, not `128`).
  - 8-bit and 16-bit `F32` vs `F64Reference` parity (`<= 1` code) across near-zero alpha, Lanczos3 alpha-cancellation counterexample (`7×1 → 6×1` in both `transcode` and `Recipe`), long Area weight-sum counterexamples (`104×104 → 1×1`, `1000×1 → 1×1`, `40000×1 → 1×1`), and extended-range ICC / Display P3 short Area cancellation (`4×1 → 1×1` in `transcode`, `Recipe::run`, and `Recipe::run_batch`).
  - Opaque RGB and Grayscale no-op byte-identity (explicitly verifying unchanged default `ColorType::Truecolor` PNG output for `flatten: None` and opaque inputs).
  - `GrayAlpha` + achromatic background -> opaque `ColorType::Grayscale` (8-bit, 16-bit, tone-mapped PQ `GrayAlpha`, and neutral TRC gray-ICC `GrayAlpha`); `GrayAlpha` + chromatic background -> opaque `ColorType::Truecolor` RGB (8-bit and 16-bit).
  - Transparent PNG (minimal feature set `png-read,jpeg-read,jpeg-write`) plus WebP, AVIF, and JPEG XL + `flatten` -> JPEG succeeds and decodes to the expected solid background; without `flatten`, JPEG refuses with `RefusalReason::UnsupportedOutputAlpha`.
  - `Recipe` multi-target byte parity with `transcode`, per-variant overrides (including disabling recipe-wide flatten on a PNG variant), 1:1 flattened mixed-depth `SharedLinearF32` sharing, `run_batch` parity, proven tight-`MemoryBudget` fallback (`shared_intermediates_materialized == 0`), and canonical JSON / `RecipeHash` stability.
  - `HdrPolicy::Preserve` fails closed on both transparent and opaque HDR inputs (`RefusalReason::HdrTransfer`); `HdrPolicy::ToneMapToSdr` tone-maps then flattens cleanly.
  - `flatten` + `resize` + `sharpen` post-sharpen compositing order, `Discarded::HiddenColor` reporting, native AVIF YUV strict refusal & fallback vs opaque passthrough, CLI `--flatten` parsing and end-to-end execution, and sequential vs multi-threaded `Area` byte parity.

## Review when

- Callers request HDR-native background colors (luminance in cd/m² + primaries) for `HdrPolicy::Preserve` compositing.
- `bindings/node` adds `flatten` to `JsTransformOptions` and `JsRecipeOptions`.
- Monochrome 1-channel encoding is added to `JpegSink`, `LibavifBackend`, or `JxlSink`.

## Amendment log

- 2026-12-22 — Initial accepted decision implementing opt-in linear-light alpha flattening (`src/flatten.rs`, `TransformOptions`, `Recipe`/`Variant`, `PngSink` grayscale output, `fast_execute`/`parallel_execute`/`quality_execute`, `native_yuv`, and CLI `--flatten`).
