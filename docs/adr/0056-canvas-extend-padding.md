# ADR-0056: Opt-in streaming canvas padding (`extend`)

- **Status:** Accepted
- **Date:** 2026-12-22
- **Last reviewed:** 2026-12-22
- **Supersedes:** None
- **Related:** [ADR-0004](0004-buffer-ownership-and-budget.md), [ADR-0014](0014-linear-srgb-straight-alpha.md), [ADR-0015](0015-typed-output-color-signals.md), [ADR-0021](0021-working-precision-policy.md), [ADR-0022](0022-parallel-row-pipeline-and-engine.md), [ADR-0040](0040-stable-public-contract-and-compatibility-policy.md), [ADR-0042](0042-no-silent-loss-refuse-or-report.md), [ADR-0043](0043-formats-behave-alike.md), [ADR-0045](0045-recipe-api.md), [ADR-0046](0046-chroma-aware-native-avif-yuv-pipeline.md), [ADR-0047](0047-hdr-pq-hlg-tone-mapping-and-reference-white.md), [ADR-0051](0051-post-downscale-sharpening.md), [ADR-0053](0053-jpeg-output-and-ferrisma-jpeg-enc.md)

## Context

Callers producing thumbnails, social cards, product photography, letterboxed
responsive variants, and fixed-aspect frames frequently need to add symmetric
or asymmetric border padding (`top`, `right`, `bottom`, `left` pixels) around
the processed image canvas.

Adding canvas padding to Ferrisma must satisfy the engine's existing
architectural invariants:

1. **Zero overhead when off or zero:** Callers that leave `extend` as `None`
   or pass all-zero edges `(0, 0, 0, 0)` must see byte-identical outputs and
   zero extra memory, compute, or fast-path penalties.
2. **Exact stage ordering:** Padding must run *after* crop, resampling
   (`Lanczos3` / `Area`), and post-downscale sharpening ([ADR-0051](0051-post-downscale-sharpening.md)),
   immediately before output encoding. Placing padding upstream of resampling
   or sharpening would allow filter lobes and unsharp-mask kernels to bleed
   across the synthetic border.
3. **`O(1 row)` streaming memory ([ADR-0004](0004-buffer-ownership-and-budget.md)):**
   Padding must never materialize a full-frame intermediate. Both solid fills
   and border-pixel replication can stream with a single budgeted output row
   (`extended_width * 4 * sample_bytes`), while encoder sinks and
   `MemoryBudget` admission size their frames and reservations to the
   **extended** output dimensions.
4. **Explicit color, alpha, depth, HDR, and format parity ([ADR-0014](0014-linear-srgb-straight-alpha.md), [ADR-0015](0015-typed-output-color-signals.md), [ADR-0021](0021-working-precision-policy.md), [ADR-0042](0042-no-silent-loss-refuse-or-report.md), [ADR-0043](0043-formats-behave-alike.md), [ADR-0047](0047-hdr-pq-hlg-tone-mapping-and-reference-white.md), [ADR-0053](0053-jpeg-output-and-ferrisma-jpeg-enc.md)):**
   - Translucent solid padding (`a < 255`) must promote opaque outputs to RGBA
     on alpha-capable formats (PNG, WebP, AVIF, JPEG XL) and fail closed with
     `RefusalReason::UnsupportedOutputAlpha` on formats without alpha (JPEG).
   - Constant sRGB8 solid colors must never be silently injected into raw
     preserved HDR PQ/HLG codewords (`HdrPolicy::Preserve`), while edge
     replication works verbatim on HDR inputs and solid padding works cleanly
     on tone-mapped SDR outputs (`HdrPolicy::ToneMapToSdr`).
   - Overflowing dimensions or budgets must fail closed before decoding.

## Decision

### 1. Public API (`src/extend.rs`, re-exported from `ferrisma::pipeline`)

Follow [ADR-0040](0040-stable-public-contract-and-compatibility-policy.md)
(`#[non_exhaustive]`, private struct fields, getters + `with_*` builders,
`#![forbid(unsafe_code)]`, `#![warn(missing_docs)]`):

- **`ExtendBackground`** (`Clone`, `Copy`, `Debug`, `PartialEq`, `Eq`, `Hash`,
  `#[non_exhaustive]`):
  - `Solid { r: u8, g: u8, b: u8, a: u8 }` — constant sRGB8 color with
    straight alpha (`0` = transparent, `255` = opaque; `a == 0` emits canonical
    transparent black `[0, 0, 0, 0]` per ADR-0014). Default is opaque black
    (`ExtendBackground::black()`). Constructors: `rgb(r, g, b)`,
    `rgba(r, g, b, a)`, `transparent()`, `black()`, `white()`, and strict
    `from_hex(&str)` accepting `#RGB`, `#RGBA`, `#RRGGBB`, and `#RRGGBBAA`.
  - `Edge` — clamp/replicate the nearest border pixel (top/bottom repeat the
    first/last inner row, left/right repeat the first/last pixel of each row,
    corners replicate the corner pixel).
- **`ExtendOptions`** (`Clone`, `Copy`, `Debug`, `Default`, `PartialEq`, `Eq`,
  `Hash`, `#[non_exhaustive]`):
  - Private `top: u32`, `right: u32`, `bottom: u32`, `left: u32`, and
    `background: ExtendBackground`.
  - Constructors: `ExtendOptions::new(top, right, bottom, left)`,
    `ExtendOptions::uniform(px)`, and `Default` (all zeros, opaque black).
  - Getters and builders: `top`/`with_top`, `right`/`with_right`,
    `bottom`/`with_bottom`, `left`/`with_left`, `background`/`with_background`,
    and `is_zero()`.
- **Integration points:**
  - `TransformOptions::{extend, with_extend}` (default `None`).
  - `ProcessingReport::extend: Option<ExtendOptions>` (reports the active
    non-zero padding that ran, or `None` when disabled or all-zero).
  - `Recipe::{extend, with_extend, variant_extend}` and
    `Variant::{extend, with_extend}`: recipe-wide default with optional
    per-variant override (`Some(ExtendOptions::uniform(0))` overrides a
    recipe-wide default back to no-op for that variant). `Recipe::canonical_json`
    omits `"extend"` when `None` (leaving existing `RecipeHash` digests
    unchanged) and normalizes transparent solid colors (`a == 0`) to
    `[0, 0, 0, 0]`.
  - CLI (`src/cli.rs`): `--extend=<all|top,right,bottom,left>` and
    `--extend-background=<#rgb|#rgba|#rrggbb|#rrggbbaa|black|white|transparent|edge>`
    with strict validation (`--extend-background=` without `--extend=` is
    refused with exit status 2 before reading input; repeated flags are
    refused). The `report:` line emits `extend=none` or
    `extend=<t>,<r>,<b>,<l>:<bg>` immediately before `discarded=`.

### 2. Stage ordering and `O(1 row)` streaming (`ExtendStream`)

`ExtendStream` sits directly between the transform executor output (after
crop, resize, post-downscale sharpening, and final quantization) and the
output encoder sink, so:

- Resampling and unsharp-mask kernels never sample synthetic border pixels.
- Output dimensions equal `(inner_width + left + right, inner_height + top + bottom)`,
  reported on `Output::{width, height}`, `TargetOutput::{width, height}`, and
  used for all sink reservations, format dimension checks, `RecipeLimits::max_output_pixels`,
  and `estimate_encoder_internal_memory`.
- `ExtendStream` allocates exactly **one** budgeted `OutputBuffer` row of
  `extended_width * 4` samples (`u8` at 8-bit, `u16` at 9–16-bit) charged to
  `MemoryBudget` (`engine_full_frame_intermediates = 0`):
  - For `Solid`, `top` solid rows are emitted before inner row `0`, left/right
    margins stay resident in the work row across all inner rows `0..inner_height`,
    and `bottom` solid rows are emitted on `finish()` before releasing the
    buffer prior to sink finalization.
  - For `Edge`, inner row `0` is padded horizontally into the work row and
    emitted `top + 1` times (covering top edge and top corners), subsequent
    inner rows overwrite and emit once each, and `finish()` repeats the already
    padded last inner row `bottom` times (covering bottom edge and bottom
    corners).
- When `top == 0 && right == 0 && bottom == 0 && left == 0`, `active_extend` is
  `None`: no `ExtendStream` is allocated, no fast path is bypassed, and output
  bytes are identical to `extend = None`.
- In multi-target `Recipe` execution, targets with identical inner
  `(crop, target_size)` continue to share `SharedResizedFrame` and stream
  through their own `ExtendStream` into sinks sized and admitted for their
  extended `output_size`.

### 3. Color, depth, alpha, grayscale, HDR, and native YUV semantics

- **Alpha promotion:** When non-zero padding uses `Solid { a, .. }` with
  `a < 255`:
  - Alpha-capable outputs (PNG, WebP, AVIF, JPEG XL) open in alpha mode
    (`has_alpha = true`) so opaque inner pixels emit opaque alpha and border
    pixels emit `a`.
  - Built-in JPEG output (`OutputFormat::Jpeg`, ADR-0053) fails closed before
    decoding with `ProcessingErrorKind::UnsupportedInput` and
    `RefusalReason::UnsupportedOutputAlpha`.
- **Grayscale inputs:** Per [ADR-0043](0043-formats-behave-alike.md) (owner
  decision 2026-11-15), Ferrisma expands Gray and GrayAlpha inputs to RGB and
  RGBA (`R = G = B`) in `src/gray.rs` before the graph, and every built-in
  encoder writes RGB or RGBA. On grayscale inputs, `Edge` and achromatic
  `Solid` (`r == g == b`) preserve `R = G = B` across the entire canvas, while
  chromatic `Solid` (`!(r == g == b)`) emits chromatic border pixels around
  the achromatic inner image (and promotes to RGBA if `a < 255`).
- **Bit depth (8–16 bits):** `Edge` replicates quantized `u8` or `u16` border
  samples verbatim at any depth (`8..=16`). `Solid` emits `[r, g, b, a]` at
  8-bit and scales each 8-bit channel `v` to `0..=2^depth - 1` (`v * 257` at
  16-bit, `round((v / 255.0) * (2^depth - 1))` at 9–15-bit, matching
  `fast_execute`'s exact sRGB identity table).
- **HDR (`HdrPolicy::Preserve` vs `ToneMapToSdr`, ADR-0047):**
  - `ExtendBackground::Edge` preserves PQ/HLG codewords verbatim across 10/12-bit
    AVIF, 16-bit PNG, and 10–16-bit JPEG XL.
  - Non-zero `ExtendBackground::Solid` under `HdrPolicy::Preserve` on an HDR
    input fails closed before decoding with `ProcessingErrorKind::UnsupportedColor`
    and `RefusalReason::HdrTransfer`.
  - Under `HdrPolicy::ToneMapToSdr`, `ExtendBackground::Solid` pads the
    tone-mapped SDR sRGB output cleanly.
- **Native AVIF YUV (`NativeYuvPolicy`, ADR-0046):** Non-zero `extend` refuses
  `NativeYuvPolicy::GammaDomainStrict` with `RefusalReason::NativeYuvPrecondition`
  and routes `GammaDomainOrFallback` cleanly to `ExecutionPath::LinearRgb`.
- **Overflow & dimension bounds:** `left + right`, `top + bottom`,
  `inner_width + left + right`, and `inner_height + top + bottom` use checked
  `u32` arithmetic (`Error::GeometryOverflow` -> `InvalidOptions`), and
  extended dimensions are validated against every encoder's dimension ceiling,
  `RecipeLimits::max_output_pixels`, and `MemoryBudget`.

## Consequences

- **Positive:**
  - Callers gain deterministic, format-consistent asymmetric and uniform canvas
    padding across `transcode`, `Recipe` (recipe-wide and per-variant), and CLI.
  - Zero full-frame intermediates (`O(1 row)` managed buffer) and zero overhead
    when disabled or zero-width.
  - Zero border halo bleed when combined with `Lanczos3` and post-downscale
    sharpening.
  - Preserves 1:1 sRGB identity pass-through for unresized padded images and
    full sequential-vs-parallel byte-identity.
- **Negative / trade-offs:**
  - `ExtendBackground::Solid` is intentionally restricted to SDR sRGB8
    (refused under `HdrPolicy::Preserve` on HDR inputs) rather than accepting
    linear-nit or PQ/HLG tuples in this version.
  - Native AVIF YUV fast path is bypassed when non-zero padding is active.

## Alternatives considered

1. **Pad in linear light before resampling/sharpening:** Rejected because
   `Lanczos3` and unsharp-mask kernels would ring and bleed across the synthetic
   border, and padding would inflate resample/sharpen compute and ring buffers.
2. **Allow `ExtendBackground::Solid` on `HdrPolicy::Preserve` by converting
   sRGB8 at 203 nits:** Deferred to keep `ExtendBackground::Solid` unambiguous
   without introducing a hidden reference-white assumption when no tone-map
   options are configured; callers needing HDR padding can use `Edge` or tone-map
   to SDR.
3. **Materialize an extended full-frame buffer before encoding:** Rejected under
   ADR-0004 (`O(width * height)` vs `O(1 row)`).

## Validation

- Unit tests in `src/extend.rs`: strict `#RGB`/`#RGBA`/`#RRGGBB`/`#RRGGBBAA`
  hex parsing, 8/10/12/16-bit depth scaling and ADR-0014 transparent black,
  asymmetric `Solid` and `Edge` streaming pixel accuracy, exact `O(1 row)`
  `MemoryBudget` peak and release, and `u32` overflow detection.
- CLI unit tests in `src/cli.rs`: `--extend=<all|t,r,b,l>` and
  `--extend-background=` parsing, strict rejections, orphan
  `--extend-background=` refusal, repeated-flag refusal, and `report:` formatting.
- Integration suite `tests/extend.rs`: exact asymmetric pixel checks for
  `Solid` opaque, `Solid` transparent/semi-transparent, and `Edge` (including
  corners), zero-padding byte-identical no-op, grayscale achromatic/chromatic
  solid and alpha promotion across PNG/WebP/AVIF/JPEG XL, JPEG
  `UnsupportedOutputAlpha` refusal, 16-bit PNG & 10/12-bit AVIF/JXL depth
  parity, HDR `Preserve` (`Edge` succeeds, `Solid` fails closed) and
  `ToneMapToSdr` (`Solid` succeeds), `NativeYuvPolicy` strict refusal and
  fallback, overflow & tight `MemoryBudget` refusal, `resize` + `sharpen` +
  `extend` zero-halo border verification, `Recipe` multi-target/per-variant
  override byte-parity with `transcode`, sequential vs parallel parity, and
  end-to-end CLI execution.

## Review when

- Callers need explicit HDR-nit solid background colors under `HdrPolicy::Preserve`.
- Callers request native AVIF YUV planar border padding without leaving the YUV domain.
- Additional extend modes (such as `Mirror` / `Reflect` or `Wrap`) are motivated
  by real downstream workloads.

## Amendment log

- 2026-12-22 — Initial accepted decision implementing opt-in streaming canvas
  padding (`ExtendOptions`, `ExtendBackground`, `ExtendStream`) across
  `TransformOptions`, `Recipe` / `Variant`, and CLI.
