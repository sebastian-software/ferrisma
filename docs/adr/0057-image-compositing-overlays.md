# ADR-0057: Opt-in image compositing (watermarks and overlays)

- **Status:** Accepted
- **Date:** 2026-12-22
- **Last reviewed:** 2026-12-22
- **Supersedes:** None
- **Related:** [ADR-0004](0004-buffer-ownership-and-budget.md), [ADR-0014](0014-linear-srgb-straight-alpha.md), [ADR-0015](0015-typed-output-color-signals.md), [ADR-0016](0016-working-color-space-and-transform-boundaries.md), [ADR-0019](0019-source-side-orientation.md), [ADR-0021](0021-working-precision-policy.md), [ADR-0022](0022-parallel-row-pipeline-and-engine.md), [ADR-0040](0040-stable-public-contract-and-compatibility-policy.md), [ADR-0042](0042-no-silent-loss-refuse-or-report.md), [ADR-0043](0043-formats-behave-alike.md), [ADR-0045](0045-recipe-api.md), [ADR-0046](0046-chroma-aware-native-avif-yuv-pipeline.md), [ADR-0047](0047-hdr-pq-hlg-tone-mapping-and-reference-white.md), [ADR-0051](0051-post-downscale-sharpening.md), [ADR-0053](0053-jpeg-output-and-ferrisma-jpeg-enc.md)

## Context

Image pipelines frequently apply watermarks, brand logos, or badges onto resized delivery images. Doing this outside the engine forces an extra decode/encode round-trip, risks blending in gamma-encoded sRGB (producing dark fringes on anti-aliased edges and wrong 50% midpoints), and bypasses Ferrisma's color-profile, orientation, limit, and memory-budget contracts.

Adding opt-in image compositing to Ferrisma must preserve all core engine invariants simultaneously:

1. **Default-off bit-identity:** Callers that configure no composite layers receive bit-identical output with zero memory or compute overhead.
2. **Linear-light Porter-Duff semantics (ADR-0014, ADR-0021):** Blending must run in linear-light sRGB with premultiplied straight alpha so anti-aliased watermarks mix light physically (50% white over black encodes to sRGB 188, not 128), and `WorkingPrecision::F32` must agree with `WorkingPrecision::F64Reference` within ADR-0021's 1-code bound at both 8-bit and 16-bit output depths.
3. **Stage order:** Overlays must be applied *after* crop, resize, and optional post-downscale sharpening (ADR-0051), and immediately *before* output quantization, so watermarks and logos stay crisp and un-blurred/un-sharpened.
4. **Uniform codec, color, orientation, and limit enforcement (ADR-0015, ADR-0019, ADR-0042, ADR-0043):** Every overlay must decode through Ferrisma's own codec adapters and source stack, honoring EXIF/AVIF auto-orientation, `InputProfilePolicy`, `HdrPolicy`, `max_input_bytes`, `max_input_pixels`, `CancellationToken`/deadline, and `MemoryBudget`. Malformed, disabled-format, animated, unprofiled-under-Strict, or oversized overlays must fail closed with the exact same error kinds and `RefusalReason`s as primary inputs.
5. **No silent loss and safe HDR/Native-YUV boundaries (ADR-0042, ADR-0046, ADR-0047):** Compositing must never mix SDR overlays with raw PQ/HLG samples under `HdrPolicy::Preserve`, must bypass the 1:1 sRGB identity pass-through and native AVIF YUV fast paths explicitly, and must account for overlay discards honestly.
6. **Zero `unsafe` code:** The engine crate keeps `#![forbid(unsafe_code)]` and zero assembly (ADR-0044).

## Decision

### 1. Public API (`src/composite.rs`, re-exported from `ferrisma::pipeline`)

All public compositing types follow ADR-0040 (`#[non_exhaustive]`, private fields, constructors + `with_*` builders + getters, `#![warn(missing_docs)]`):

- **`CompositeGravity`:** `TopLeft` (default), `Top`, `TopRight`, `Left`, `Center`, `Right`, `BottomLeft`, `Bottom`, `BottomRight`.
- **`CompositeBlendMode`:** `SourceOver` (default). Narrow initial surface per `AGENTS.md`; additional blend modes remain additive without breaking callers.
- **`CompositeSource`:** owned, `'static + Clone` overlay source reusing `pipeline::ImageFormat`:
  - `Bytes { data: Arc<[u8]>, format: ImageFormat }` (`O(1)` clone via `Arc<[u8]>`).
  - `Path { path: PathBuf, format: Option<ImageFormat> }` (infers format from extension unless explicitly supplied).
- **`CompositeLayer`:** `new(source)`, `with_gravity`, `with_offset(x: i32, y: i32)`, `with_opacity(f32)`, `with_blend_mode`, and matching getters. Opacity must be finite and within `[0.0, 1.0]`; invalid values fail closed with `ProcessingErrorKind::InvalidOptions` before opening or decoding any input.
- **Integration points:**
  - `TransformOptions`: `composites(&self) -> &[CompositeLayer]`, `with_composite(CompositeLayer)` (appends), `with_composites(impl IntoIterator<Item = CompositeLayer>)` (replaces). Default empty.
  - `ProcessingReport`: additive `pub composite_layers: usize`, `pub overlay_decoder_requests: u32`, and `pub overlay_buffer_bytes: usize` (all `0` when disabled; base `decoder_requests` and `engine_full_frame_intermediates` remain scoped to the primary image).
  - `RecipeReport`: additive `pub overlay_decoder_requests: u32` and `pub overlay_buffer_bytes: usize` (`0` when disabled; proves single-decode deduplication across multi-target recipes).
  - `Recipe` & `Variant`: recipe-wide `Recipe::with_composite` / `with_composites` / `composites` plus per-variant `Variant::with_composite` / `with_composites` / `composites` and fluent `Recipe::variant_composite` / `variant_composites`. For each target, recipe-wide layers run first in declared order, followed by the variant's layers in declared order. Gravity and pixel offsets are evaluated per target canvas `(target_width, target_height)`. Canonical JSON v2 (`src/recipe/canonical.rs`) omits `"composites"` when empty (preserving existing `RecipeHash` values), embeds SHA-256 digests for `CompositeSource::Bytes`, and losslessly encodes `CompositeSource::Path` (UTF-8 string under `"path"`, or raw OS byte/UTF-16 hex under `"path_bytes_hex"` / `"path_utf16_hex"` when non-UTF-8 so distinct OS paths never collide). Because file-backed paths do not hash file contents, external caches using `RecipeHash` should pair it with any file-backed overlay content digests (or use `CompositeSource::Bytes`).
  - CLI (`src/cli.rs`): `--composite=<path>` with optional `--composite-gravity=top-left|top|top-right|left|center|right|bottom-left|bottom|bottom-right`, `--composite-offset=X,Y`, and `--composite-opacity=0.0..1.0` (single-use per ADR-0042, sub-flags accepted in any order relative to `--composite=`, orphan modifiers and out-of-range/non-finite values refused with exit status 2 before reading input). The `report:` line emits `composites=<count>` immediately before `discarded=`.

### 2. Placement and signed clipping

For canvas `(W, H)` and upright decoded overlay `(w, h)` in signed `i64`:

- Anchor `(ax, ay)`:
  - `TopLeft | Left | BottomLeft` → `ax = 0`; `Top | Center | Bottom` → `ax = (W - w).div_euclid(2)`; `TopRight | Right | BottomRight` → `ax = W - w`.
  - `TopLeft | Top | TopRight` → `ay = 0`; `Left | Center | Right` → `ay = (H - h).div_euclid(2)`; `BottomLeft | Bottom | BottomRight` → `ay = H - h`.
- Origin `(origin_x, origin_y) = (ax + i64::from(offset_x), ay + i64::from(offset_y))`.
- Clipped destination intersection `[dst_x0, dst_x1) × [dst_y0, dst_y1)` clamped to `[0, W) × [0, H)`. Overlays extending partially or completely outside the canvas clip cleanly without overflow or out-of-bounds indexing; completely out-of-bounds layers or `opacity == 0.0` layers still validate and decode fail-closed but incur zero per-pixel blend work.

### 3. Linear-light Porter-Duff `source-over`, alpha, grayscale, and precision

Decoded overlays are converted into upright premultiplied linear-light sRGB RGBA (`[r_s * a_o, g_s * a_o, b_s * a_o, a_o]`, with `a_o == 1.0` for opaque overlays). Blending runs row-by-row on the pipeline's linear-light working rows immediately after resampling (and sharpening if enabled) and before output quantization:

- Effective overlay alpha: `a_s = a_o * layer.opacity`; effective premultiplied overlay color `C_s = C_o * layer.opacity`.
- Pixels with `a_s <= 0.0` skip work cleanly without disturbing base samples.
- **Opaque base (`a_d == 1.0`):** `a_out = 1.0` and `c_out = C_s + c_d * (1.0 - a_s)` (exact replacement `c_out = C_s` when `a_s >= 1.0`). Because `a_out` stays `1.0`, compositing a semi-transparent PNG watermark onto an opaque base produces an opaque output that encodes cleanly to JPEG without triggering `RefusalReason::UnsupportedOutputAlpha` (ADR-0053).
- **Transparent base (`C == 4`, premultiplied linear `(C_d, a_d)`):** clamp `a_d = a_d_raw.clamp(0.0, 1.0)` (matching ADR-0014's clamping rule). If `a_s >= 1.0`, `(C_out, a_out) = (C_s, a_s)`; otherwise `C_out = C_s + C_d * (1.0 - a_s)` and `a_out = a_s + a_d * (1.0 - a_s)` without any discontinuous drop at `a_d == 0` (preventing Lanczos3 zero-crossing alpha ringing from diverging between `f32` and `f64`). Staying premultiplied across stacked layers eliminates intermediate near-zero alpha divisions; final unpremultiplication runs once at output quantization (`quantize_into` / `final_rgba`), yielding `(c_s * a_s + c_d * a_d * (1 - a_s)) / a_out` with ADR-0014 canonical transparent black when output alpha rounds to `0`.
- **Grayscale vs RGB (ADR-0043):** Ferrisma expands grayscale inputs (`Gray`/`GrayAlpha`) to linear RGB/RGBA with `R == G == B` at the source stack (`src/gray.rs`). Compositing a grayscale base with a grayscale overlay keeps `R == G == B` identically on every output pixel across all formats; compositing a grayscale base with an RGB/RGBA overlay promotes the affected pixels to full RGB/RGBA.
- **Precision (ADR-0021):** `WorkingPrecision::F32` blends normal 8-bit targets (`output_depth == 8`, combined resampling taps `<= 128`) in `f32`; deep (`output_depth > 8`) composited outputs and extreme-ratio downscales (`total_taps > 128`, such as long-tap Area downscales) promote automatically to `WorkingPrecision::F64Reference` (matching ADR-0051's precision promotion rule) so pre-composite resampling error never breaches ADR-0021's 1-code bound. Across all 8-bit and 16-bit outputs, `F32` agrees with `F64Reference` within 1 output code.

### 4. Streaming execution, `MemoryBudget`, and multi-target `Recipe` reuse

- **Budgeted overlay storage (ADR-0004):** File-backed overlays (`CompositeSource::Path`) stream in 16 KiB chunks into a `MemoryBudget`-charged `ManagedBuffer<u8>` with `CancellationToken`/deadline checks between chunks (and release that compressed buffer immediately after decode completes), while caller-owned `CompositeSource::Bytes` borrows allocation-free. Every overlay decode runs against the parent `MemoryBudget` (charging decoder/orientation/ICC scratch during decode, then releasing it immediately upon decode completion) and stores its linear pixels in a `MemoryBudget`-owned `ManagedBuffer<f32>` (16 B/px) or `ManagedBuffer<f64>` (32 B/px). Tight budgets reject oversized overlays with `ProcessingErrorKind::ResourceExhausted` and release all reservations on drop.
- **Row-by-row streaming base:** Base images still stream row-by-row with zero base full-frame intermediate (`engine_full_frame_intermediates = 0` for `transcode`). Non-overlapping rows skip compositing completely; overlapping rows touch only `[dst_x0..dst_x1)`. In `parallel_execute` (without sharpening), vertical workers blend rows concurrently and deterministically (bit-identical to `Threads::ONE`); when paired with `SharpenOptions`, ordered driver-side compositing runs immediately after `LinearSharpenStream`.
- **Single overlay decode per `Engine::run`:** `DecodedOverlayCache` deduplicates distinct `CompositeSource` values across all recipe-wide and per-variant layers, computes `need_f32` / `need_f64` **per distinct source** (so an 8-bit variant's overlay never allocates `f64` and a 16-bit variant's overlay never allocates `f32`), decodes each unique overlay once per `Engine::run` (or `run_batch` item), shares `Arc<DecodedOverlay>` across targets and workers, and includes each variant's composite group in `GeometryKey` so formats sharing identical `(crop, target_size, effective_layers)` reuse one composited intermediate while variants with different overlays stay isolated. Recipe worker admission accounts for the non-identity resize path and compositing scratch rows whenever `composite_layers > 0`.

### 5. Pipeline interactions and ADR-0042 reporting

- **1:1 sRGB identity pass-through:** Disabled whenever any composite layer is configured so compositing is never silently skipped.
- **Native AVIF YUV (ADR-0046):** When non-empty composites are configured on AVIF-to-AVIF:
  - `NativeYuvPolicy::GammaDomainStrict` refuses with `ProcessingErrorKind::UnsupportedInput` and `RefusalReason::NativeYuvPrecondition`.
  - `NativeYuvPolicy::GammaDomainOrFallback` routes explicitly to `ExecutionPath::LinearRgb` (`avoided_rgb_materialization_bytes = 0`).
- **HDR (ADR-0047):**
  - `HdrPolicy::Refuse` (default): refuses HDR base or HDR overlay with `UnsupportedColor` / `RefusalReason::HdrTransfer`.
  - `HdrPolicy::Preserve`: refuses compositing when either the base image or any overlay is HDR (`UnsupportedColor` / `RefusalReason::HdrTransfer`) — never silently mixing SDR overlays with raw PQ/HLG samples. SDR base + SDR overlay under `HdrPolicy::Preserve` runs normally in SDR linear sRGB.
  - `HdrPolicy::ToneMapToSdr`: tone-maps HDR base and/or HDR overlays into diffuse-white-relative linear-light sRGB, then composites cleanly and reports `Discarded::HdrDynamicRange`.
- **Overlay metadata & discards (ADR-0042):** Overlay metadata (EXIF, XMP, IPTC, ICC, container data) is never copied into the output file (base `MetadataPolicy` governs only the base image's metadata). Every discard observed while decoding an overlay (`Exif`, `Xmp`, `OtherMetadata`, `IccProfile`, `GainMap`, `UnknownContainerData`, `JpegReconstructionData`, `Preview`, `HiddenColor`, `Unpremultiplied`, `HdrDynamicRange`, `HdrMetadata`), as well as `PrecisionReduced` if any overlay's input depth exceeds `output_depth`, is merged into `ProcessingReport::discarded`.

## Consequences

- **Positive:**
  - Watermarks, logos, and layered overlays run natively in linear light across `transcode`, `Engine::transcode_batch`, `Recipe`, and the CLI without extra encode/decode round-trips.
  - Default uncomposited pipelines stay bit-identical with zero overhead.
  - Full `MemoryBudget`, cancellation, orientation, color-profile, HDR, and ADR-0042/0043 parity across all compiled input and output formats.
  - Watermarking an opaque image with a semi-transparent overlay produces an opaque result compatible with JPEG output.
- **Negative / Costs:**
  - Decoded overlay pixels are buffered in linear RGBA (`16 B/px` for `F32`, `32 B/px` for `F64Reference`) under `MemoryBudget`: released immediately after row execution and before encoder `finish()` in `transcode` and single-target `Recipe` runs, and retained across the recipe's targets in multi-target `Recipe` runs so each unique overlay decodes once before releasing all reservations when the recipe's targets complete.
  - Additional blend modes (e.g. `Multiply`, `Screen`) and automatic overlay scaling relative to canvas size are deferred until a concrete end-to-end use case requires them.

## Alternatives considered

1. **Gamma-encoded (sRGB) compositing:** Rejected; violates ADR-0014 and darkens anti-aliased watermark edges (50% white over black becomes 128 instead of 188).
2. **Compositing before resizing/sharpening:** Rejected; resizing blurs crisp vector/text watermarks and post-downscale sharpening would halo watermark edges.
3. **Bypassing `MemoryBudget` for overlays:** Rejected under ADR-0004; large overlays could exhaust host memory invisibly.
4. **Silently allowing SDR overlays onto `HdrPolicy::Preserve` PQ/HLG:** Rejected under ADR-0042 and ADR-0047; mixing SDR `[0, 1]` samples into 10,000-nit PQ or HLG produces severely wrong brightness without an explicit reference-white mapping.
5. **Silently dropping overlay EXIF/ICC without reporting:** Rejected under ADR-0042; overlay discards are propagated into `ProcessingReport::discarded`.

## Validation

- Unit tests in `src/composite.rs`: all 9 gravity anchors (including oversized overlays), partial/complete/extreme-offset clipping without overflow, opacity validation, linear 50% white over black = sRGB 188 in `f32` and `f64`, and exhaustive near-zero alpha (`0` through `1/65535` through `1.0`) `f32` vs `f64` parity within 1 code at 16-bit.
- CLI unit tests in `src/cli.rs`: `--composite=`, `--composite-gravity=`, `--composite-offset=`, `--composite-opacity=` parsing in any order, orphan modifier refusal, invalid value refusal, repeated flag refusal, and `composites=` key in `report:`.
- Integration suite `tests/composite.rs`:
  - Linear-light `source-over` accuracy (50% white over black = 188, semi-transparent overlay over semi-transparent base, opacity scaling, `opacity = 0.0` no-op, `opacity = 1.0` replacement).
  - All 9 `CompositeGravity` placements, signed positive/negative offsets, partial and complete out-of-bounds clipping.
  - Multi-layer ordering (`layer 2` over `layer 1` over `base`) and post-sharpen stage order.
  - Opaque base + semi-transparent PNG watermark -> JPEG output succeeds without `UnsupportedOutputAlpha`.
  - Transparent base + overlay across PNG, WebP, AVIF, and JPEG XL preserves combined alpha.
  - Grayscale base + RGB overlay promotes to RGB; grayscale base + grayscale overlay preserves `R == G == B` neutrality.
  - 8-bit and 16-bit `F32` vs `F64Reference` parity within 1 code (including near-zero alpha).
  - Overlay EXIF orientation honored; malformed, disabled-format, animated, unprofiled-under-Strict, and HDR-Preserve overlays fail closed; HDR `ToneMapToSdr` composites cleanly and reports `HdrDynamicRange`.
  - Tight `MemoryBudget` rejects oversized overlays cleanly with `ResourceExhausted`.
  - `NativeYuvPolicy::GammaDomainStrict` refuses (`NativeYuvPrecondition`) and `GammaDomainOrFallback` routes to `LinearRgb`.
  - `Recipe` multi-target byte-parity with `transcode`, recipe-wide + per-variant composites, canonical hash stability, parallel vs single-threaded byte-identity, and CLI `--composite` end-to-end execution.

## Review when

- Callers request additional Porter-Duff or separable blend modes (`Multiply`, `Screen`, `DestinationOver`, etc.).
- Callers request proportional overlay scaling (e.g. watermark sized as a percentage of target width across responsive `Recipe` targets).
- Streaming tiled overlays are evaluated for gigapixel overlays that exceed a single `ManagedBuffer`.

## Amendment log

- 2026-12-22 — Initial accepted decision implementing opt-in linear-light image compositing across `pipeline`, `Recipe`, executors (`fast_execute`, `parallel_execute`, `quality_execute`), and `cli`.
