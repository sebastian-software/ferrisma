# Architecture Decision Records

Ferrisma keeps **living ADRs**: decisions are durable and reviewable, not immutable historical monuments. A decision can change when evidence changes, but its previous rationale and the reason for revision must remain discoverable.

For implemented capabilities and package status, use [current status](../status.md).
The [documentation guide](../README.md) also links the codec-local ADR indexes.

## Lifecycle

- **Accepted:** the rule that holds now. ADRs are living records (owner decision, 2026-11-26): none stays Proposed or Experimental; when reality changes, the ADR is amended with a dated log line. Parts not implemented yet are stated as such, and genuinely open owner questions are kept as an "Open questions" list inside the record.
- **Proposed** and **Experimental:** no longer used for ADRs in this directory; the vocabulary remains only for [TEMPLATE.md](TEMPLATE.md) drafts.
- **Superseded:** replaced by a linked ADR.
- **Rejected:** considered and declined, with an explanation.

Every ADR contains **Status**, **Date**, **Last reviewed**, **Context**, **Decision**, **Consequences**, **Alternatives**, **Validation**, **Review when**, and an **Amendment log**. Update this index whenever status or topic changes. Separate measured facts from hypotheses; avoid declaring architecture decisions from attractive diagrams alone. Use [TEMPLATE.md](TEMPLATE.md) for new ADRs.

## Current decisions

| ADR | Topic | Status |
| --- | --- | --- |
| [0001](0001-project-thesis.md) | Pipeline-first project principles and modern-format scope | Accepted |
| [0002](0002-semantic-graph-and-planner.md) | Semantic graph separated from capability-aware planner | Accepted |
| [0003](0003-demand-driven-regions.md) | Demand propagation, region footprints and fallback | Accepted |
| [0004](0004-buffer-ownership-and-budget.md) | Ownership, allocation, conservative resize-plan admission and realistic memory budgets | Accepted |
| [0005](0005-codec-capabilities-and-pixel-contracts.md) | Modern codec adapters, color and layout contracts | Accepted |
| [0006](0006-cpu-first-gpu-capable-execution.md) | Execution scheduling, SIMD and conditional GPU | Accepted |
| [0007](0007-correctness-and-performance-evidence.md) | Correctness, reproducible benchmark evidence and bounded quality calibration before optimization | Accepted |
| [0008](0008-initial-vertical-slice.md) | Minimal architecture-validating implementation | Accepted (partly superseded by 0017 and 0026) |
| [0009](0009-living-adr-process.md) | Decision lifecycle and amendment policy | Accepted |
| [0010](0010-dual-licensing.md) | Dual-license Ferrisma under MIT OR Apache-2.0 | Accepted |
| [0011](0011-borrowed-planar-surface-contract.md) | Borrowed, byte-strided YUV420P10 source contract | Accepted |
| [0012](0012-codec-source-contract.md) | Real decoder sources: explicit ROI capabilities and workspace JPEG scanlines | Accepted |
| [0013](0013-sample-domain-resize.md) | Preserve rendered metadata and validate sample-domain codec resize | Accepted |
| [0014](0014-linear-srgb-straight-alpha.md) | Explicit sRGB linear-light resize and premultiplied filtering | Accepted |
| [0015](0015-typed-output-color-signals.md) | Inspect CICP and ICC output evidence; describe required conversions | Accepted |
| [0016](0016-working-color-space-and-transform-boundaries.md) | Region-capable working-color transform and output semantics | Accepted |
| [0017](0017-minimal-public-facade-and-cli.md) | Minimal `pipeline::transcode` facade and feature-gated CLI; partially supersedes 0008 | Accepted |
| [0018](0018-optional-codec-and-cms-dependencies.md) | Feature-gated codec/CMS dependencies, batteries-included `default = ["full"]` with `portable` / `default-features = false` opt-out, port adoption gates, MSRV 1.99, committed lockfile | Accepted |
| [0019](0019-source-side-orientation.md) | Apply EXIF/AVIF orientation through an explicit, budgeted source-side materialization | Accepted |
| [0020](0020-kernel-crate-and-isa-dispatch.md) | Separate `ferrisma-kernels` crate, `std::arch` intrinsics behind a safe API, runtime ISA dispatch reported in the plan, scalar/SIMD differential tests | Accepted |
| [0021](0021-working-precision-policy.md) | Working precision: `f32` filtering with exact 8-bit LUTs, `f64`-lane SIMD transfer kernels for `F32` inputs and deeper outputs, 1:1 sRGB callback-thread identity pass-through, single-pass tap planning and a testable error bound against the `f64` oracle; the Q1.14 path was measured and dropped | Accepted |
| [0022](0022-parallel-row-pipeline-and-engine.md) | Parallel row pipeline with ordered emission (byte-identical to the sequential executor, standard library only) and an `Engine` for batches | Accepted |
| [0023](0023-decode-side-work-and-scaling-policy.md) | Full-resolution decode by default, opt-in JPEG half-scale IDCT, decoder SIMD, extended-range linear ICC matrix-shaper output, cheaper orientation, and opt-in native AVIF YUV (0046) | Accepted |
| [0024](0024-pluggable-encoders-and-libavif-rs-backend.md) | Pluggable row-level encoder backends; libavif-rs (Rust AOM) as an isolated adapter crate (workspace placement superseded by 0026); `rav1e` was removed on 2026-11-15 and the workspace AOM port is the only AVIF writer | Accepted |
| [0025](0025-codec-selection-reference-conformance-and-image-scope.md) | Codec selection: reference implementation or proven conformance, ports reduced to the still-image scope, deviations and removals only after measurement, mechanical oracle for later optimization; JPEG decode before encode | Accepted |
| [0026](0026-codecs-in-one-repository-and-workspace.md) | One repository and Cargo workspace for the engine, adapter and four codec ports; imported PRs, common verification entry point and early SharpYUV consolidation review | Accepted |
| [0027](0027-tiered-validation-and-rust-test-orchestration.md) | Scoped PR checks, deep validation cadence and Rust orchestration | Accepted |
| [0028](0028-ardo-documentation-site.md) | Ardo website with the shared Ferramenta theme and canonical repository Markdown | Accepted |
| [0029](0029-webp-still-input.md) | Still WebP input through the workspace port with explicit crop cost, color, orientation and memory limits | Accepted |
| [0030](0030-still-webp-output-and-format-neutral-encoder-result.md) | Still WebP output with sRGB2014, format-tagged encoder results, and backend use without `avif-write` | Accepted |
| [0031](0031-workspace-libavif-input-experiment.md) | AVIF input through an isolated safe reader: the workspace dav1d port by default since 2026-11-22, the libaom reference decoder selectable | Accepted |
| [0032](0032-jpeg-xl-workspace-decoder-input.md) | JPEG XL input through the workspace decoder, with full-frame reconstruction and region-sized crop buffers | Accepted |
| [0033](0033-shared-sharpyuv-conversion-core.md) | One safe SharpYUV conversion core with WebP and AVIF boundary adapters | Accepted |
| [0034](0034-thumbnail-geometry.md) | Upright thumbnail geometry, cover anchors, explicit no-enlargement behavior and bounded JPEG/WebP header inspection | Accepted |
| [0037](0037-selectable-workspace-avif-encoder.md) | Workspace libavif/AOM AVIF writer through an independent writer boundary; sole AVIF writer since 2026-11-15 (`rav1e` removed; `--avif-encoder=` refused) | Accepted |
| [0038](0038-ferrisma-project-name.md) | Ferrisma project identity, technical rename, ferrisma.dev, and published placeholder packages | Accepted |
| [0039](0039-jpeg-xl-output-through-the-workspace-encoder.md) | JPEG XL output through the workspace libjxl-rs encoder: lossy VarDCT by default (straight alpha, patches off, optional parallel tiles and groups) and the verified lossless profile; explicit output semantics and license gate; `jxl-encoder` stays excluded | Accepted |
| [0040](0040-stable-public-contract-and-compatibility-policy.md) | Stable 1.0 public contract tiers, SemVer, Rust version, deprecation and upgrade policy; facade review recommendations | Accepted (tiers bind from 1.0.0; undecided tiers are experimental) |
| [0041](0041-v1-quality-gate-equivalence-with-the-ported-original.md) | v1.0 quality gate: bit identity with the ported original per execution kind and target, NaN payloads excluded, NEON/AVX2 SIMD scope with AVX-512 off by default, local-first validation, three-column performance reporting without a performance gate, 0.x until the gate is met; partially supersedes 0007, 0020, 0025, 0027, 0032, 0037, 0040 | Accepted (open questions O1–O9 decided 2026-11-15) |
| [0042](0042-no-silent-loss-refuse-or-report.md) | No silent loss: the pipeline carries a part of the input over, refuses the input, or names in the result what it left out; errors keep their true class; readers of one format agree on refusals | Accepted (open questions pending) |
| [0043](0043-formats-behave-alike.md) | Formats behave alike where the format allows: the same property of an image gets the same outcome, conversion and wording in every format; encoder controls stay native per format; the supported matrix is where parity is checked | Accepted |
| [0044](0044-no-assembly-acceleration-through-rust-intrinsics.md) | No assembly in the project: acceleration only through Rust intrinsics with narrowly bounded `unsafe`; assembly-only kernels of an original run scalar until rebuilt with intrinsics; vendor-dependent instructions stay as in the original; linking an original's assembly is excluded | Accepted (no assembly sites remain; `tools/xtask/assembly-allowlist.txt` is empty and guarded by `cargo xtask assembly`) |
| [0045](0045-recipe-api.md) | Recipe API: one source, several crops, several outputs; one quality scale calibrated on SSIMULACRA 2, quality as displayed for dense screens; encoder settings only through configuration | Accepted |
| [0046](0046-chroma-aware-native-avif-yuv-pipeline.md) | Opt-in chroma-aware native AVIF YUV pipeline: zero-phase-shift aligned crop passthrough, siting-aligned gamma-domain planar resize, strict odd-origin refusal, and observable report fields | Accepted |
| [0047](0047-hdr-pq-hlg-tone-mapping-and-reference-white.md) | Opt-in HDR (BT.2100 PQ and HLG) tone mapping and ITU-R BT.2408 reference white into linear-light sRGB, preserving default fail-closed refusal (`HdrTransfer`) and reporting `Discarded::HdrDynamicRange` | Accepted |
| [0048](0048-gpu-resampling-execution-policy.md) | GPU resampling execution policy: defer GPU backend based on `wgpu`/Metal measurements (CPU NEON wins single-target latency and batch throughput; transfer/sync dominate; 2.1×–2.6× memory footprint; `f16` intermediate fails ADR-0021); keep `wgpu` excluded from root workspace | Accepted |
| [0049](0049-hardware-codec-adapters-policy.md) | Hardware codec adapters policy: defer VideoToolbox and VA-API adapters for M2 and v1.0 based on measured software port parity (`0.90×–1.35×` stock C, JPEG faster on 13/14 workloads, AVIF 10-bit 4:4:4 encode at `1.05×`), hardware/determinism/FFI gaps, and CPU-only resampling (ADR-0048); keep zero-assembly software ports as sole default path | Accepted |
| [0050](0050-png-codec-and-input-output.md) | Ferrisma-owned PNG codec (`crates/ferrisma-png`) with `core::arch` SIMD scanline filters and permissive pure-Rust compression (`flate2`/`zlib-rs`, `fdeflate`, `crc32fast`), `png-read`/`png-write` features, PNG 3rd Edition color/HDR (`cICP`/`cLLI`/`mDCV`), and ADR-0042/0043 parity | Accepted |
| [0051](0051-post-downscale-sharpening.md) | Opt-in post-downscale sharpening (separable Gaussian unsharp mask) in linear light with alpha-normalized straight-alpha halo safety, `O(radius * width)` streaming ring buffer, `core::arch` NEON/AVX2 kernels, `Recipe`/CLI/Node exposure, and default-off bit-identity | Accepted |
| [0052](0052-selective-metadata-preservation.md) | Opt-in selective metadata preservation (`MetadataPolicy::DropAll` default, `RightsOnly`, `KeepSafe`), pure-Rust EXIF/XMP/IPTC sanitization, per-format muxing (WebP, AVIF, JPEG XL, PNG), and ADR-0042 reporting | Accepted |
| [0053](0053-jpeg-output-and-ferrisma-jpeg-enc.md) | Opt-in still JPEG output (`jpeg-write`) via Ferrisma-owned pure-Rust `crates/ferrisma-jpeg-enc` (`MIT OR Apache-2.0`, `ferrisma-simd` NEON/SSE2/AVX2, Baseline + Progressive 2-pass Huffman, `UnsupportedOutputAlpha` refusal, ADR-0052 EXIF/XMP, non-default fallback) | Accepted |
| [0054](0054-alpha-flattening.md) | Opt-in linear-light alpha flattening (`FlattenOptions`, `--flatten=`) via Porter-Duff `source-over` after resize/sharpen/composite, opaque no-op & PNG grayscale preservation, `Recipe` per-variant overrides, JPEG alpha synergy, and fail-closed HDR `Preserve` refusal | Accepted |
| [0055](0055-explicit-flip-flop-and-orthogonal-rotation.md) | Explicit flip, flop, and 90°/180°/270° clockwise rotation fused algebraically with source EXIF/AVIF auto-orientation in `D4`, before crop and `Focus::Metadata`, across `TransformOptions`, `Recipe`, and CLI | Accepted |
| [0056](0056-canvas-extend-padding.md) | Opt-in streaming canvas padding (`extend`): asymmetric/uniform `Solid` sRGB8 + straight alpha and `Edge` pixel replication after crop/resize/sharpen in `O(1 row)` budgeted memory, alpha promotion + JPEG `UnsupportedOutputAlpha` refusal, HDR `Preserve` safety, `Recipe`/per-variant overrides, and CLI | Accepted |
| [0057](0057-image-compositing-overlays.md) | Opt-in linear-light image compositing (watermarks and overlays): Porter-Duff `source-over`, 9-point gravity + signed offsets + clipping, `MemoryBudget`-backed overlay decode, `pipeline`/`Recipe`/CLI exposure, fail-closed HDR `Preserve` and native YUV boundaries, and ADR-0042/0043 parity | Accepted |
| [0058](0058-responsive-renditions.md) | Build-time responsive rendition planning for upright images with a protected subject | Accepted |
| [0059](0059-responsive-cache.md) | Cache each encoded responsive variant separately | Accepted |
| [0060](0060-responsive-vite-imports.md) | Responsive Vite imports with bounded scheduling through the build worker | Accepted |

*Numbering note:* numbers 0035 and 0036 belong to imported `libavif-rs` codec ADRs (commits `d9ef39e5` and `54f07bb1`, now [`codecs/libavif-rs/docs/adr/0035-retain-libaom-vmaf-modes-during-the-codec-port.md`](../../codecs/libavif-rs/docs/adr/0035-retain-libaom-vmaf-modes-during-the-codec-port.md) and [`0036-map-libaom-nonlocal-errors-to-rust-unwinding.md`](../../codecs/libavif-rs/docs/adr/0036-map-libaom-nonlocal-errors-to-rust-unwinding.md)) and were not reused in this directory.

## Changing an ADR

Edit the original if refining or correcting the same decision; update **Last reviewed** and append the key change to the amendment log. Write a new ADR when fundamentally replacing a decision or choosing a materially different direction, and cross-link `Supersedes`/`Superseded by`. Significant changes should include a small experiment or empirical motivation.
