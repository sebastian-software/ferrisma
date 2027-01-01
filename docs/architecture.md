# Architecture sketch

*Status: exploratory. This page summarizes design intent and the current implementation, not a stable API contract. Start with the [documentation guide](README.md) and [current status](status.md). For the rationale behind codec choices, zero assembly, and the CPU-first execution model, see [Codec architecture and backend selection](codec-architecture.md).*

The project is named **Ferrisma**, with `https://ferrisma.dev` as its canonical
website. [ADR-0038](adr/0038-ferrisma-project-name.md) records the rename and the
published `0.0.0` placeholder packages; the engine's release gates still apply.
The domain has served this project's homepage since 2026-11-20. Before that,
on 2026-11-13, it answered with a GitHub Pages page that was not ours
([#251](https://github.com/sebastian-software/ferrisma/issues/251)).

## Core separation

```mermaid
flowchart TD
  Graph["Declarative image graph\nsource — transform — transform — sink"] --> Planner["Capability-aware planner\nformat · color · geometry · cost"]
  Planner --> Plan["Executable region plan\ntask DAG · ownership · memory budget"]
  Plan --> CPU["CPU execution\nscalar / SIMD"]
  Plan --> GPU["Future GPU execution\ndevice tasks / textures"]
  CPU --> Out(["Output consumer"])
  GPU --> Out
```

The architecture has four conceptual layers:

1. **Graph:** immutable semantic image operations, independent of particular hardware and codec implementations. Nodes describe *what image they produce* rather than a buffer they own.
2. **Planner:** combines requested outputs with operation dependencies, codec capabilities, color semantics, and resource constraints. Produces an explainable execution plan; an optimization is valid only if it respects observable semantics.
3. **Executor:** executes work on regions/scanlines or device workloads under explicit lifetime, concurrency, and memory constraints. The CPU backend comes first; GPU execution is conditional on end-to-end benefit.
4. **Adapters:** decoders, encoders, sources, output sinks and device interfaces. Adapters publish real capabilities. The format specification alone is not proof that an implementation supports a fast path.

## Demand-driven example

As a design example, consider cropping an AVIF image, resizing it, and encoding
a JPEG XL thumbnail. The current pipeline writes JPEG XL through the workspace
encoder as an experimental feature, lossy (distance 1.0) by default or lossless
([ADR-0039](adr/0039-jpeg-xl-output-through-the-workspace-encoder.md));
the example illustrates dependency propagation:

```mermaid
flowchart TD
  Out(["Required output region"]) -->|"demands"| Resample["Resampling source footprint, plus filter halo"]
  Resample -->|"demands"| Crop["Crop coordinate mapping (respecting orientation semantics)"]
  Crop -->|"demands"| Decode["Decoder region, rounded to decoder granularity"]
  Decode -->|"reads"| Source(["Encoded source"])
```

The engine must distinguish a decoder that can *avoid reconstructing* irrelevant regions from a decoder that only hides them after full reconstruction. A plan may need full-frame decode for some images. This is an explicit cost, not an invisible violation of the contract.

## A first-class pixel contract

A surface needs more than width and height:

- dimensions and coordinate space, pixel/plane strides and alignment;
- planar or interleaved channel layout and sample representation;
- bit depth and sample range, including float where required;
- color primaries, transfer characteristics, color matrix, chroma subsampling/siting;
- alpha mode (straight/premultiplied) and orientation/metadata semantics;
- residency (CPU / device), ownership, lifetime and synchronization requirements.

These are semantic requirements, not an invitation to implement every possible layout in the first version. Add representations as a real codec-to-operation path requires them.

## Memory and scheduling

- **No full-frame intermediate by default.** Region views and borrowed input should be normal; explicit materialization is permitted when unavoidable or measurably beneficial.
- Use a **memory budget** for engine-managed allocations, including concurrent in-flight tasks. Estimate or constrain opaque decoder/encoder memory separately; never claim total-process bounds that cannot be enforced.
- Working-linear resize reserves a conservative allowance for tap construction and execution tables before planning. The allowance stays live through execution and thread joins; pixel buffers are charged separately. Graph nodes, allocator/runtime internals and worker stacks remain outside this model ([ADR-0004](adr/0004-buffer-ownership-and-budget.md)).
- Represent filter **halos**, alignment and access patterns in dependencies; no single physical tile size is mandated.
- Make cache and intermediate reuse evidence-driven. A region cache is helpful for overlapping consumers, but can hurt one-shot streaming workflows or sparse disjoint crops on ROI-capable decoders; see the [multi-output cache vs recomputation experiment](benchmarks/multi-output-cache-vs-recompute-2026-12-08.md) and [ADR-0045](adr/0045-recipe-api.md).
- CPU/GPU transfers are explicit plan edges with costs. Avoid backend switches that erase gains through copying and synchronization.

## Open questions

1. What is the minimum *semantic* node contract that supports region dependencies without committing to a giant public DAG API?
2. How do we represent decoder capability granularity and quality (exact ROI versus preview versus full-resolution)?
3. How do we preserve color correctness while deciding between planar native fast paths and RGB/linear-light paths?
4. Can executor-owned buffers be borrowed safely across asynchronous tasks without overconstraining scheduling?
5. When does the additional complexity of a GPU path pay for itself over a well-planned CPU path?

These questions are tracked in [the ADRs](adr/README.md), not decided by this sketch.

## First executable experiment (not a stable contract)

The internal Rust implementation in `src/` tests the four layers using a **single-chain Gray8** graph with synthetic random-access source, crop, scalar bilinear resize, and a borrowed scanline sink:

```mermaid
flowchart TD
  Req(["Caller's requested output rectangle"]) --> Row["Schedule one output row"]
  Row --> Footprint["Compute backward region footprint through resize and crop"]
  Footprint --> Source["Synthetic source generates only that footprint"]
  Source --> Crop["Crop rebases the region without copying"]
  Crop --> Resize["Resize allocates just its required output row"]
  Resize --> Sink["Sink borrows that row; input and output reservations are released"]
  Sink -->|"next output row"| Row
```

**Why one row?** With extreme downsampling, two consecutive target rows can sample source rows millions of pixels apart. Taking their union as one source rectangle materializes unnecessary intervening scanlines. Planning each requested row avoids that specific trap; future planners may merge adjacent rows only when doing so is worthwhile.

This experiment has no codec integration, advanced color model, multi-input branching, parallel worker scheduler, or GPU support. The budget currently tracks explicitly allocated **pixel bytes only**, not metadata, codec internals, or sink-owned buffers. This limitation must remain visible when comparing real workloads. See ADRs [0002](adr/0002-semantic-graph-and-planner.md), [0003](adr/0003-demand-driven-regions.md), [0004](adr/0004-buffer-ownership-and-budget.md), and [0008](adr/0008-initial-vertical-slice.md).


## Borrowed planar source experiment (2026-10-31)

The [second executable experiment](adr/0011-borrowed-planar-surface-contract.md) introduces a `Planar10Source` node with format and CICP-like color metadata but **no owned buffer**. Execution binds borrowed byte-strided `Yuv420P10<'a>` planes to that node, then forwards crop-only requests through the existing region planner. This directly tests the graph/storage lifetime boundary. The graph is not lifetime-parametrized by decoder buffers.

Only even-origin YUV 4:2:0 crops are representable as direct views: shifting the chroma phase requires a real resampling policy. Planar resize is intentionally rejected rather than using the existing Gray8 bilinear filter on subsampled/HDR data. All source memory remains caller-owned, and the executor reports no managed *pixel* allocations. This does not assert zero process allocations, universal format support, or a stable API; the experiment itself does not validate an actual decoder.

## Opt-in native AVIF planar YUV path (2026-12-08)

[ADR-0046](adr/0046-chroma-aware-native-avif-yuv-pipeline.md) (issue #57) connects a concrete, explicitly opt-in AVIF-to-AVIF native planar YUV path (`NativeYuvPolicy::GammaDomainStrict` / `GammaDomainOrFallback`, CLI `--native-yuv=strict|fallback`) directly from `ferrisma-avif-read::Decoder::decode_yuv` to `ferrisma-avif-write::YuvFrame`. The default path remains linear-light RGB (`NativeYuvPolicy::Disabled`). Native planar YUV carries bit depth (8/10/12), sample range (full/limited), H.273 CICP, AV1 chroma sample position (`Unknown`/centered, `Vertical`/left, `Colocated`/top-left), strides, and optional straight alpha. Even-origin subsampled crop-only requests forward planes directly (`ExecutionPath::NativeYuvCropPassthrough`); odd-origin subsampled crop-only requests never shift chroma phase silently (`RefusalReason::ChromaPhaseRequiresResampling` in strict mode, explicit `LinearRgb` fallback in fallback mode). Resize requests run a chroma-siting-aligned gamma-domain separable resampler (`ExecutionPath::NativeYuvPlanarResize`) with alpha-weighted straight-alpha filtering. `ProcessingReport` reports `native_yuv_policy`, `execution_path`, and `avoided_rgb_materialization_bytes`.

## Opt-in post-downscale sharpening (2026-12-21)

[ADR-0051](adr/0051-post-downscale-sharpening.md) (issue #665) adds an explicitly opt-in post-downscale unsharp-mask stage (`SharpenOptions`, default `None`) in the linear-light working space immediately after vertical resampling and before quantization. Both `fast_execute`/`parallel_execute` (`LinearSharpenStream`, `f32`) and `quality_execute` (`QualitySharpenStream`, `f64`) stream rows through an `O(radius * width)` ring buffer charged to `MemoryBudget` (`engine_full_frame_intermediates = 0`) using separable clamp-to-edge Gaussian blur and alpha-normalized premultiplied unsharp masking (`ferrisma-kernels::Kernels::{gaussian_horizontal_rgba, vertical_rgba, unsharp_mask_rgba}`) so transparent pixels never bleed RGB halos and alpha passes through unchanged. Enabling sharpening disables the 1:1 sRGB identity bypass, refuses `NativeYuvPolicy::GammaDomainStrict` with `RefusalReason::NativeYuvPrecondition`, routes `GammaDomainOrFallback` explicitly to `ExecutionPath::LinearRgb`, and integrates into `Recipe` (with canonical hash support), the CLI (`--sharpen*`), and `bindings/node`.

## Opt-in linear-light image compositing (2026-12-22)

[ADR-0057](adr/0057-image-compositing-overlays.md) adds opt-in watermark/overlay compositing (`CompositeLayer`, `CompositeSource`, `CompositeGravity`, `CompositeBlendMode::SourceOver`) in the linear-light working space immediately after resampling and optional post-downscale sharpening, right before optional alpha flattening and output quantization (`src/composite.rs`, `#![forbid(unsafe_code)]`). Each overlay decodes through Ferrisma's own codec adapters and `prepare_source_stack` (honoring orientation, `InputProfilePolicy`, `HdrPolicy`, input pixel/byte caps, cancellation, and `MemoryBudget`) into a budgeted premultiplied linear RGBA buffer; in `Recipe`, shared overlays decode once per `Engine::run` and are shared read-only across targets and workers. Blending runs row-by-row over overlapping spans only (zero per-pixel cost outside overlay bounds, parallelized inside `parallel_execute` vertical workers when sharpening is off, and byte-identical across thread counts), keeps opaque bases opaque so watermarked JPEG output succeeds without `UnsupportedOutputAlpha`, disables the 1:1 sRGB identity bypass, refuses `HdrPolicy::Preserve` on HDR bases/overlays and `NativeYuvPolicy::GammaDomainStrict`, and propagates overlay discards into `ProcessingReport::discarded`.

## Opt-in alpha flattening (2026-12-22)

[ADR-0054](adr/0054-alpha-flattening.md) adds an explicitly opt-in linear-light alpha flattening stage (`FlattenOptions`, default `None`) fused immediately before output quantization (after resizing, post-downscale sharpening, and compositing, and before optional `extend` padding) with `O(1)` extra memory (`engine_full_frame_intermediates = 0`). Transparent pixels composite onto an explicit opaque sRGB background via linear-light Porter-Duff `source-over` (`c_premul + bg_linear * (1 - a)`, `a_out = 1.0`), emitting opaque samples across every format (enabling transparent-to-JPEG output while preserving fail-closed `UnsupportedOutputAlpha` when disabled). To uphold ADR-0021's 1-code bound against Lanczos3 alpha cancellation, extended-range cancellation, and long Area weight-sum drift, resizing `Lanczos3` and deep (`> 8`-bit), extended-range (ICC / Display P3 / `F32`), or long-tap (`> 128`) `Area` flattened targets promote to `WorkingPrecision::F64Reference` across `transcode`, `Recipe`, and `run_batch`, while 1:1 and short 8-bit bounded-sRGB `Area` flattened targets stay on `F32` SIMD. SDR opaque inputs are a strict no-op leaving default PNG `Truecolor` output unchanged; `PngSink` emits 1-channel `ColorType::Grayscale` (8- or 16-bit) when achromatically flattening `GrayAlpha` inputs (including after neutral HDR tone mapping or standard TRC gray ICC conversion) without chromatic `composite` overlays or chromatic `extend` padding, promoting chromatic backgrounds to `ColorType::Truecolor`. Combining `flatten` with `HdrPolicy::Preserve` on any HDR input (opaque or transparent) fails closed (`RefusalReason::HdrTransfer`), while `HdrPolicy::ToneMapToSdr` tone-maps to SDR linear sRGB before compositing. On transparent AVIF inputs, flattening disables the 1:1 identity bypass, refuses `NativeYuvPolicy::GammaDomainStrict` (`NativeYuvPrecondition`), and falls back explicitly to `ExecutionPath::LinearRgb` under `GammaDomainOrFallback`; opaque AVIF inputs stay unaffected. Integrates into `TransformOptions`, `Recipe` (recipe-wide default plus per-variant overrides and `GeometryKey`/canonical-hash support), and the CLI (`--flatten=`).

## Opt-in streaming canvas padding (`extend`, 2026-12-22)

[ADR-0056](adr/0056-canvas-extend-padding.md) adds an explicitly opt-in streaming canvas padding stage (`ExtendOptions` + `ExtendBackground::{Solid, Edge}`, default `None`) applied *after* crop, resampling, post-downscale sharpening, compositing, and alpha flattening, immediately before output encoding (`src/extend.rs`, `#![forbid(unsafe_code)]`). `ExtendStream` allocates a single budgeted output row (`O(1 row)`, `engine_full_frame_intermediates = 0`) while encoder sinks, `MemoryBudget` reservations, `estimate_encoder_internal_memory`, `RecipeLimits::max_output_pixels`, and output reports reflect the extended dimensions `(inner_w + left + right, inner_h + top + bottom)`. All-zero padding `(0, 0, 0, 0)` is a zero-overhead no-op. Translucent `Solid` (`a < 255`) promotes opaque inputs (including flattened ones) to RGBA on alpha-capable outputs and fails closed with `RefusalReason::UnsupportedOutputAlpha` on JPEG; `Solid` fails closed with `RefusalReason::HdrTransfer` under `HdrPolicy::Preserve` on HDR inputs while `Edge` replicates PQ/HLG border codewords verbatim and `Solid` works cleanly under `HdrPolicy::ToneMapToSdr`. Non-zero `extend` refuses `NativeYuvPolicy::GammaDomainStrict` (`NativeYuvPrecondition`) and routes `GammaDomainOrFallback` to `ExecutionPath::LinearRgb`, integrates into `Recipe` (recipe-wide and per-variant override, with canonical hash support) and the CLI (`--extend=`, `--extend-background=`).

## Decoder source seam (experimental)

Read-only JPEG, WebP, PNG, JPEG XL and AVIF codecs are optional source adapters, bound to graph nodes only at execution. Their internal ownership remains outside graph semantics; a source reports either a known full-frame decode fallback or a codec-level ROI request. ROI requests do not guarantee avoided reconstruction. See [ADR-0012](adr/0012-codec-source-contract.md) and [ADR-0050](adr/0050-png-codec-and-input-output.md). The managed-memory budget does not cover codec-internal allocations. A full color-profile graph contract is still open.

## Rendered color descriptor and first codec resize (experimental)

Graph nodes now share exact rendered ICC and CICP metadata and alpha-association status, independent of codec-owned pixel buffers. Absent color metadata is explicitly **Unspecified**, never implicitly sRGB. The first decoder-backed resize supports only Gray/RGB U8 or F32 with no alpha, and must be explicitly requested as **encoded-sample-domain bilinear**. It is not a linear-light, color-managed, HDR-tonemapping or alpha-premultiplied resize. A single decoder request streams rows using one budgeted previous scanline and one output scanline. The JPEG adapter asks the codec for an iMCU-expanded horizontal crop with one chroma halo column on each available side, skips leading rows, and finishes the remaining stream for error validation; it does not claim that entropy or coefficient work was avoided. The planner's single bounding ROI may overfetch on large downscales. See [ADR-0013](adr/0013-sample-domain-resize.md).

JPEG shrink-on-load is an explicit opt-in ([ADR-0023](adr/0023-decode-side-work-and-scaling-policy.md)). The facade resolves the thumbnail from the original upright dimensions before admitting half-scale IDCT. Thumbnail geometry and input limits use the original dimensions. The decoder, orientation and color stages process the smaller sample grid. Reports record the requested policy and the actual scale with original-coordinate crop and entropy work.

## Strict linear-light sRGB reference (experimental)

[ADR-0014](adr/0014-linear-srgb-straight-alpha.md) adds an explicitly tagged `LinearSrgb` resize domain to the existing semantic graph. It only accepts RGB8 opaque and RGBA8 straight-alpha samples with sole, unambiguous full-range RGB/sRGB CICP. RGB is transfer-decoded before interpolation; straight alpha is premultiplied in linear light and unpremultiplied for output. ICC/HDR/unknown alpha is deliberately rejected until a real color-management contract exists. This does not change codec ROI semantics, decoder-owned memory, or the CPU-first execution model.

## Typed rendered-color contract (experimental)

[ADR-0015](adr/0015-typed-output-color-signals.md) and [the color contract](design/color-management-contract.md) establish a no-pixel-allocation inspection stage for **decoder output evidence**: typed H.273/CICP code points, bounded ICC header and tag-table inspection, and explicit sRGB/P3/PQ/HLG or unresolved-profile classifications. The planner distinguishes a supported sRGB transfer reference from work that would require gamut conversion, HDR reference-white/tone-mapping policy, an ICC CMM, or profile precedence. ICC plus CICP are not silently merged; a valid header is not a validated ICC color transform. This does not add new codec support or a full ICC engine.

## M1 pipeline, facade and dependencies (experimental)

The current experimental M1 path runs `decoder source → crop → ToLinearSrgb → WorkingLinear(Area | Lanczos3) → ToSrgb8 → AVIF, WebP, PNG, JPEG or JPEG XL sink` through a bounded row-cache executor ([ADR-0016](adr/0016-working-color-space-and-transform-boundaries.md), [ADR-0030](adr/0030-still-webp-output-and-format-neutral-encoder-result.md)). Two executors implement it: the scalar `f64` reference (`quality_execute`) and the default `f32` executor (`fast_execute`), with runtime-dispatched CPU kernels, which linearizes 8-bit inputs and encodes 8-bit outputs through exact lookup tables, decodes sRGB/Display P3 float (`F32`) inputs and encodes deeper (`10..=16`-bit) outputs through `f64`-lane SIMD transfer kernels (`srgb_to_linear`, `linear_to_srgb_u16`), except that opaque sRGB float rows made of exact 8-bit or 16-bit codes are looked up in tables, and keeps filtered rows in an O(1) ring; a differential test holds the second to the first within [ADR-0021](adr/0021-working-precision-policy.md)'s bound. As an exact exception documented in [ADR-0021](adr/0021-working-precision-policy.md), an exact 1:1 sRGB input with no deferred ICC conversion streams single rows directly on the decoder callback thread through one budgeted output row buffer without tap tables, linearization, ring storage, or resample kernel dispatch (reporting `transform_threads = 1` and `KernelLevelReason::Bypassed`). The AVIF and WebP sinks explicitly materialize output frames and report them. One public entry point, `pipeline::transcode`, and a `cli`-gated binary exercise this path; graph, planner and executor stay private ([ADR-0017](adr/0017-minimal-public-facade-and-cli.md)).

Codecs and the ICC CMS are individually feature-gated and enabled by default (`default = ["full"]`, since 2026-12-23, [ADR-0018](adr/0018-optional-codec-and-cms-dependencies.md)), with opt-out via `default-features = false` (codec-free core) or `default-features = false, features = ["portable"]` (every format except AVIF): workspace `ferrisma-libjpeg-turbo` and `ferrisma-libwebp`, the workspace `ferrisma-libjxl` decoder through the independent `ferrisma-jxl-decoder` wrapper (`jpeg-xl-read`, the only JPEG XL reader since 2026-11-15; `jxl-oxide` is a test-only cross-check, [ADR-0032](adr/0032-jpeg-xl-workspace-decoder-input.md)), workspace libavif/AOM through the independent safe `ferrisma-avif-read` input wrapper, the workspace libavif/AOM writer through `ferrisma-avif-write` (`avif-write`, the only AVIF encoder since 2026-11-15; `rav1e` and `avif-serialize` were removed), and `moxcms` for rendered-ICC conversion. Both workspace defaults were confirmed by the owner on 2026-11-13 ([ADR-0041](adr/0041-v1-quality-gate-equivalence-with-the-ported-original.md) D1). The ICC source adapter emits linear-light sRGB and retains signed, out-of-sRGB-gamut samples for supported RGB matrix-shaper profiles until final output quantization; the LUT path retains its prior behavior ([ADR-0023](adr/0023-decode-side-work-and-scaling-policy.md)). Sources describe their rendered color before decoding. For AVIF, a single retained `avifDecoderParse` parses the ISOBMFF container once, and a small same-module libavif seam extracts primary-item `colr`, orientation, essential-property, discarded-item, and AV1 sequence-header metadata before pixel decode; contradictory signals fail closed ([ADR-0031](adr/0031-workspace-libavif-input-experiment.md), issue #21). With `default-features = false`, the core's only unconditional dependency is the first-party kernel crate `crates/ferrisma-kernels` (ADR-0020): `std::arch` SIMD kernels with runtime dispatch behind a safe API, so the engine keeps `#![forbid(unsafe_code)]`. The codec-free core and every feature builds on Rust 1.99 or later (ADR-0040 amendment of 2026-11-15); AVIF reading/writing requires `panic = "unwind"` and a supported native 64-bit target (macOS ARM64, GNU Linux x86-64/ARM64, Linux musl x86-64/ARM64, or Windows x86-64 MSVC). The workspace JPEG XL decoder reconstructs the full frame for every crop ([ADR-0032](adr/0032-jpeg-xl-workspace-decoder-input.md)); its external conformance corpus passes on macOS ARM64 and on hosted Linux x86-64 hardware, there on both the AVX2 and the forced scalar path ([conformance record](../codecs/libjxl-rs/docs/CONFORMANCE.md)). The JPEG XL decoder and encoder both select NEON on AArch64 and AVX2 on x86-64 by default, and use the scalar path when the CPU lacks AVX2; the selection applies only inside their own entry points (libjxl-rs [ADR 0004](../codecs/libjxl-rs/docs/adr/0004-simd-paths.md)). Still WebP input and output use the workspace port through [ADR-0029](adr/0029-webp-still-input.md) and [ADR-0030](adr/0030-still-webp-output-and-format-neutral-encoder-result.md). Still PNG input and output use the Ferrisma-owned `ferrisma-png` crate ([ADR-0050](adr/0050-png-codec-and-input-output.md)), and opt-in fallback still JPEG output (`jpeg-write`, never default) uses the Ferrisma-owned pure-Rust `ferrisma-jpeg-enc` crate ([ADR-0053](adr/0053-jpeg-output-and-ferrisma-jpeg-enc.md)).

Still WebP output carries the unchanged sRGB2014 profile for the emitted
sRGB samples. The [compact profile study](benchmarks/webp-icc-2026-12-28.md)
compares alternative signals outside the production path.

WebP and AVIF use the small safe `ferrisma-sharpyuv` conversion crate through modules of their own ([ADR-0033](adr/0033-shared-sharpyuv-conversion-core.md)).

The workspace AOM encoder is the engine's only AVIF writer since 2026-11-15
(owner decision; rav1e was removed, [ADR-0037](adr/0037-selectable-workspace-avif-encoder.md)). The
independent `ferrisma-avif-write` wrapper owns the unsafe ABI boundary; both the
engine's `avif-write` feature and the compatibility adapter use it without
a dependency cycle. AVIF reading or writing
requires a supported native target; every engine feature builds on Rust 1.99
or later (ADR-0040 amendment of 2026-11-15). Known simultaneous RGBA/YUV(A) frames use the existing
reservation seam; compressed output and opaque codec scratch remain excluded.

## Orientation and selective metadata preservation (experimental)

JPEG, WebP, and PNG sources report EXIF orientation; AVIF reports its `irot`/`imir`
item transforms. Explicit user-requested orthogonal transforms (`Rotation::{None,
Deg90, Deg180, Deg270}` clockwise, `flip` vertical, `flop` horizontal;
[ADR-0055](adr/0055-explicit-flip-flop-and-orthogonal-rotation.md)) compose
algebraically with source orientation in the dihedral group `D4`
(`source_orientation.compose(user_orientation)`, in canonical order
`auto-orient → rotate → flip → flop`). Whenever the fused transform is non-identity,
the source is wrapped once in `OrientedSource`, which streams horizontal mirror
(EXIF 2) row by row in a single row buffer (`orientation_buffer_bytes = 0`) for
row-streaming sources such as JPEG and non-interlaced PNG, and for frame-backed
sources (WebP/AVIF/JXL) or orientations 3–8 maps each post-transform display
rectangle back to its stored rectangle, reads it once into a budgeted buffer
reported as `orientation_buffer_bytes` (so frame-backed decoders release their
frame before downstream resize buffers are allocated), and emits transformed rows
(copying or reversing whole rows for non-transposing orientations and tiling
transposing gathers for 5–8 without nested thread-pool oversubscription). When
source orientation and explicit transform cancel to identity (e.g., EXIF 6 +
`Deg270`), `OrientedSource` is bypassed with zero materialization. The graph
therefore stays orientation-free and crops and `Focus::Metadata` XMP regions
operate in post-transform display coordinates. JPEG XL input applies its
codestream orientation by default and returns upright dimensions and samples,
verified against the eight independent fixtures; explicit user transforms compose
on top of that upright frame. See
[ADR-0019](adr/0019-source-side-orientation.md),
[ADR-0031](adr/0031-workspace-libavif-input-experiment.md),
[ADR-0032](adr/0032-jpeg-xl-workspace-decoder-input.md) and
[ADR-0055](adr/0055-explicit-flip-flop-and-orthogonal-rotation.md).

By default (`MetadataPolicy::DropAll`), non-color metadata is omitted from every
output and reported via `ProcessingReport::discarded` (ADR-0042). Under explicit
opt-in `MetadataPolicy::RightsOnly` or `MetadataPolicy::KeepSafe`
([ADR-0052](adr/0052-selective-metadata-preservation.md)), a bounded pure-Rust
sanitizer (`src/metadata.rs`) extracts EXIF, XMP, and JPEG APP13 IPTC-IIM
attribution fields once from the source, rewrites EXIF and XMP under strict
allowlists (always stripping `Orientation`, contradicting dimensions/crops,
color/ICC tags, GPS, `MakerNote`, and IFD1 thumbnails), and muxes sanitized
blocks into WebP (`EXIF`/`XMP `), AVIF (`Exif`/`mime`), JPEG XL (ISOBMFF
`Exif`/`xml ` + `jxlc`), and PNG (`eXIf`/`iTXt`) under `max_output_bytes`.
`ProcessingReport` records `metadata_policy`, `preserved_metadata`, and exact
partial-strip `discarded` classes.

## Parallel execution (experimental)

[ADR-0022](adr/0022-parallel-row-pipeline-and-engine.md): with `transform_threads > 1` the f32 executor runs a row pipeline (except on the 1:1 sRGB identity pass-through, which streams rows directly on the decoder callback thread and reports `transform_threads = 1` while preserving the decoder and orientation thread allowance). The thread that drives the decoder copies each needed source row and submits it to workers, which linearize it and run the horizontal kernel; output rows whose horizontal inputs all exist are submitted for the vertical pass and quantization; a reorder buffer hands finished rows to the sink in order. A bounded job queue applies backpressure to the decoder, horizontal rows are released by the same rule as the sequential ring, and every buffer is charged to the shared budget. The output is byte-identical to the sequential path. `Engine::transcode_batch` schedules whole images across scoped workers instead, each with one transform and one encoder thread.

The built-in JPEG XL writer uses `encoder_threads` as a ceiling for the workers
that encode tiles and groups concurrently, lossy and lossless
([ADR-0039](adr/0039-jpeg-xl-output-through-the-workspace-encoder.md)). An image
of one lossy tile or one lossless group uses one thread. The engine
reserves codec scratch for the active worker limit before encoding.

Worker creation is fallible for batch, row, and orientation-gather execution.
Partial startup closes its queue or start gate before scoped workers are
joined, and returns `ResourceExhausted`. Batch workers do not start images until
all workers exist. Resolved worker counts are capped at 256; this admission
policy does not put OS thread stacks under the managed-memory budget.

## Repository and verification boundaries

[ADR-0026](adr/0026-codecs-in-one-repository-and-workspace.md) places the four
codec ports under `codecs/` in the engine's Cargo workspace. The AVIF input
wrapper and optional encoder adapter both use the local libavif package; the
workspace libavif/AOM writer is the engine's AVIF encoder (`avif-write`). The engine, adapters, codec APIs,
licenses and unsafe boundaries remain distinct; membership alone does not
select a pipeline backend. The root owns the lockfile, development toolchain, profiles and active
CI workflows. Component checks retain their independent C/C++ references,
upstream pins and comparison rules, with a common entry point in
`cargo xtask codecs`. See [codec development](codecs.md) for supported
feature combinations, reference setup, and independent publication.

[ADR-0027](adr/0027-tiered-validation-and-rust-test-orchestration.md) defines scoped PR validation and deeper scheduled and manual reference checks. Rust owns the shared orchestration; existing Python oracle harnesses remain until evidence-preserving ports replace them.

## Documentation delivery

The [benchmark evidence policy](adr/0007-correctness-and-performance-evidence.md)
requires quality gates before timing. Encoder comparisons retain their attempted
calibration settings and actual selected workloads, including host differences;
benchmark tooling does not change the engine's output or codec selection.

The Ardo website in `homepage/` presents the engine and ports through the shared
Ferramenta theme. Technical pages are generated from this repository's Markdown;
the website has a separate Node/pnpm dependency graph and build, outside Cargo.
[ADR-0028](adr/0028-ardo-documentation-site.md) records the content ownership and
presentation boundary. It adds no engine API or codec capability.

## Thumbnail requests and encoder frame reservations (2026-11-11)

[ADR-0034](adr/0034-thumbnail-geometry.md) adds a narrow thumbnail request to
that same pipeline: orient the source, apply an explicit upright crop, resolve
inside, cover, or fill geometry with integer rounding, then construct the
existing private graph. Cover is centered by default, with named edge and corner
anchors available. One supplied dimension preserves aspect ratio;
no-enlargement behavior is explicit, and the result reports actual dimensions.
The old exact-size calls retain their pixel behavior. This experimental API adds
fields to `Output`; it does not promise exhaustive-struct source compatibility.
JPEG, WebP, and PNG header inspection reads emitted-sample evidence without requesting
pixels, applying profile assumptions or establishing full-image validity.

The external encoder seam also accepts a known pixel-frame requirement before
`begin`. The engine reserves those bytes before backend allocation and keeps
the reservation through `finish` or partial-sink destruction. The libavif
adapter declares the bounded RGB(A) conversion strip (`min(height, 64 × min(threads, 8))`
rows, 3 channels opaque or 4 channels with alpha, 1 B/sample at 8-bit or 2 B/sample
deeper; full RGBA frame before 2026-11-27, issue #60) plus tightly packed YUV(A)
planes, including rounded-up chroma dimensions. This is conservative reservation
accounting; allocator overhead, conversion scratch, encoded output and AOM
internals remain opaque. Backends that do not declare frames retain a zero
requirement. See the amendment to [ADR-0024](adr/0024-pluggable-encoders-and-libavif-rs-backend.md).

## Responsive renditions

[ADR-0058](adr/0058-responsive-renditions.md) puts framing and target
selection in a separate [build-time adapter](../crates/ferrisma-responsive/README.md).
It plans from upright dimensions and passes resolved crops to the existing
CPU transcode path. Consumers choose which slots use the results and own
the HTML and delivery policy. The adapter stages serialized results and
does not alter the engine's default features. The adapter defaults to AVIF
and accepts explicit WebP and JPEG requests. Optional WebP method and
quality controls apply across the requested WebP widths. The host decides
whether to use preview settings or publish the default WebP rendition.

[ADR-0059](adr/0059-responsive-cache.md) adds an optional private disk
cache to the adapter. Each resolved output has an independent key that
accounts for its effective encoder settings. On each invocation the worker
checks the original and the plan, then reads verified entries or encodes
missing variants. The host manages retention.

[ADR-0060](adr/0060-responsive-vite-imports.md) introduces experimental
ESM entry points in the [Node package](../bindings/node/README.md).
`ferrisma/responsive` invokes the local worker independently of the native
addon. `ferrisma/vite` turns explicit `?responsive` imports into source sets,
using data URLs for development and emitted assets for production. The page
owns alt text. Both modes can use the same private worker cache. Each plugin
instance queues imports before opening their masters. The default is serial.
Opt-in [parallel scheduling](../bindings/node/vite-scheduling.md) limits
active imports by count and by fixed memory reservations per worker.
