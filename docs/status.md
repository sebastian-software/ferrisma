# Current project status

**Reviewed: 2026-11-23** (`main` at `6205c45f`; before, 2026-11-16 at `abd11e6a` and 2026-11-14 at `5004f34e`). The
statements on distribution, formats, and packages were checked again on
2027-01-01 (`main` at `773aad6c`). Ferrisma is an experimental image engine
and codec workspace. This page summarizes the components and how they fit
together. The [release gates guide](release-gates.md) links the decisions and
checks for publishing a candidate.

**Distribution.** The engine and CLI ship as `0.x` previews on
[crates.io](https://crates.io/crates/ferrisma), together with the workspace
crates they need. The
[GitHub releases](https://github.com/sebastian-software/ferrisma/releases) list
every version since the automation started on 2026-12-08, and
[publishing](publishing.md) describes the process.
The [npm package](https://www.npmjs.com/package/ferrisma)
at 0.0.0 remains a name reservation. The name and domain are recorded in
[ADR-0038](adr/0038-ferrisma-project-name.md). The domain `ferrisma.dev` has
served this project's homepage since 2026-11-20. Before that, on 2026-11-13, it
answered with a GitHub Pages page that was not ours
([#251](https://github.com/sebastian-software/ferrisma/issues/251)).

The repository contains both the pipeline a caller can exercise today and the
codec ports intended for its future backends. A port's coverage, its Rust API,
its integration into the engine, and release acceptance are separate questions.

## What works through the engine

The optional Rust facade and CLI run this supported SDR path by default (with opt-in BT.2100 PQ/HLG HDR handling and opt-in AVIF-to-AVIF native planar YUV):

```mermaid
flowchart TD
  In(["JPEG / WebP / PNG / JPEG XL / AVIF"]) --> Decode["Decode and interpret rendered color"]
  Decode --> Geom["Apply orientation, crop, and resize in linear light"]
  Geom --> Out(["Quantize and encode AVIF, still WebP, PNG, opt-in JPEG, or JPEG XL (lossy or lossless)"])
```

| Format | Current engine path | Workspace port relationship |
| --- | --- | --- |
| JPEG | Input through workspace `ferrisma-libjpeg-turbo` (`jpeg-read`); codec-level crop request and budgeted RGB row; opt-in still output through Ferrisma-owned `ferrisma-jpeg-enc` (`jpeg-write`, in `cli`, Baseline `SOF0` default or Progressive `SOF2`, 8-bit SDR RGB, alpha refused; [ADR-0053](adr/0053-jpeg-output-and-ferrisma-jpeg-enc.md)) | Half-scale IDCT runs only on request (`--jpeg-shrink-on-load`, [ADR-0023](adr/0023-decode-side-work-and-scaling-policy.md)); decoder memory is opaque, while `ferrisma-jpeg-enc` reserves quantized block planes and MCU strip scratch from `MemoryBudget` |
| JPEG XL | Input through workspace `ferrisma-libjxl` via `ferrisma-jxl-decoder` (`jpeg-xl-read`, in `cli`), the only JPEG XL reader since 2026-11-15: `jxl-oxide` left the runtime by owner decision (the former `jpeg-xl-read` reader, `--jxl-decoder=`, `JpegXlDecoder`) and remains a test-only cross-check ([ADR-0032](adr/0032-jpeg-xl-workspace-decoder-input.md)); the feature formerly named `jpeg-xl-own-read` is now `jpeg-xl-read`. Experimental output (`jpeg-xl-write`, in `cli` since 2026-11-12): lossy d1.0 by default through `ferrisma-jxl-encoder`, or lossless | The workspace reader reconstructs the full frame for every crop and reports `FullFrameFallback`. The engine retains and budgets one F32 buffer for the requested region. A full-frame request retains one full-frame output buffer. Decoder-internal allocations remain opaque ([ADR-0032](adr/0032-jpeg-xl-workspace-decoder-input.md)). The external conformance corpus passes on macOS ARM64 ([record](../codecs/libjxl-rs/docs/CONFORMANCE.md)). The owner confirmed it as the default on 2026-11-13 ([ADR-0041](adr/0041-v1-quality-gate-equivalence-with-the-ported-original.md) D1). The decoder runs its NEON path by default on AArch64 since 2026-11-14 and its AVX2 path on x86-64 since `7b48bc81`, and the encoder selects its SIMD path the same way since 2026-11-16 (libjxl-rs [ADR 0004](../codecs/libjxl-rs/docs/adr/0004-simd-paths.md)). Its speed is reported against libjxl, not as a gate: on AArch64, one machine, 1.3–2.9× libjxl's NEON build with one thread, and 1.28× and 1.57× on the two inputs measured again after the render-pipeline changes ([record of 2026-11-14](benchmarks/v1.0-jxl-decode-three-column-2026-11-14.md)); on x86-64 the hosted run 43697684326 after `75c31f0d` measured lossy decode at 1.38× to 1.46× libjxl's AVX2 build. The jxl-oxide gap of 2026-11-11 (about 3.6× slower full, 9.5× slower crop, [one photo](benchmarks/M2-jxl-input-switch.md)) predates the SIMD path and is superseded; it has not been measured again. The external conformance corpus also passes on hosted Linux x86-64 hardware, on the AVX2 and the forced scalar decoder path (run [45343416525](https://github.com/sebastian-software/ferrisma/actions/runs/45343416525), 2026-11-24; [ADR-0032](adr/0032-jpeg-xl-workspace-decoder-input.md)). Lossy output (VarDCT, effort 7, distance 0.05 to below 3.0, XYB with enum sRGB, patches off, straight alpha at the color depth coded losslessly) uses the port's public encoder, byte-identical with libjxl on macOS AArch64, and encodes every still image since the 2026-11-12 alpha/patches amendment; the patches-off policy and its unmeasured size cost on text-like content are pending owner confirmation. Lossless uses the verified effort-2 profile (enum sRGB, straight alpha), is encoded chunked like the original's default since 2026-11-15, and reserves its measured peak; the [supported matrix](supported-matrix.md) lists the largest outputs under the default 2 GiB budget (#223). The engine reads its own straight-alpha lossy output back under `--use-rendered-icc` since 2026-11-13 (#222). The lossy default and the lossy codec-memory estimate are pending owner confirmation ([ADR-0039](adr/0039-jpeg-xl-output-through-the-workspace-encoder.md)) |
| AVIF | Workspace libavif input (`avif-read`), decoding AV1 with the workspace dav1d port by default since 2026-11-22 (owner decision; libaom, the reference decoder every read used before, stays selectable as `TransformOptions::avif_decoder` / `--avif-decoder=libaom`; [ADR-0031](adr/0031-workspace-libavif-input-experiment.md)); workspace libavif/AOM output (`avif-write`, in `cli`), the only AVIF writer since 2026-11-15: rav1e left the runtime by owner decision (the former `avif-write`, `--avif-encoder=`, `AvifEncoder`); the feature formerly named `avif-own-write` is now `avif-write`, and the depth is `AvifOptions::depth` / `--avif-depth=` | Independent read/write wrappers isolate the unsafe ABI. `quality`/`speed` are passed unchanged on libavif's scale (one scale now; rav1e's 70/80/90 ≈ AOM 50/55/78). Since 2026-11-15 the AVIF port builds on stable Rust 1.99 or later (libavif-rs [ADR 0060](../codecs/libavif-rs/docs/adr/0060-build-the-translations-on-stable-rust.md)); the native-target restriction stays. The defaults are `avifenc`'s (#216, [ADR-0037](adr/0037-selectable-workspace-avif-encoder.md)) |
| WebP | Still input and output through workspace `ferrisma-libwebp` (`webp-read`, `webp-write`); lossy crop requests, lossless full-frame internal work | The output sink budgets an ARGB frame and predictable lossy planes, tags sRGB ICC, and reports opaque codec memory; animation is unsupported |
| PNG | Still input and output through Ferrisma-owned `ferrisma-png` (`png-read`, `png-write`, in `cli`), written at 8 or 16 bits ([ADR-0050](adr/0050-png-codec-and-input-output.md)) | Ferrisma's own codec, not a port. Non-interlaced input streams rows; interlaced input uses a budgeted full-frame fallback. Output streams rows; animation is refused |

The `cli` feature enables the current engine adapters and ICC path together.
The authoritative feature selection is in [Cargo.toml](../Cargo.toml); the
[public facade](../src/pipeline.rs) and [CLI](../src/cli.rs) expose the supported
operations. PNG output requires `png-write`, opt-in JPEG output `jpeg-write`,
and JPEG XL output (lossy by default, or lossless) `jpeg-xl-write`; the default
`full` set and `cli` include all three.

Current behavior and boundaries:

- **Color and geometry:** SDR sRGB/Display P3 reference math, Area and Lanczos3
  resizing, and opt-in RGB ICC conversion through `moxcms`. Input color must be
  explicit. The rendered-ICC path accepts opaque RGB and RGBA with straight
  alpha, which bypasses the transform (#222). BT.2100 PQ and HLG inputs fail
  closed by default (`HdrPolicy::Refuse`), with opt-in HDR-to-HDR pass-through
  (`HdrPolicy::Preserve` for 10/12-bit AVIF, 16-bit PNG, and 10–16-bit JPEG XL) and
  HDR-to-SDR tone mapping (`HdrPolicy::ToneMapToSdr` with ITU-R BT.2408
  reference white and display/scene HLG modes; [ADR-0047](adr/0047-hdr-pq-hlg-tone-mapping-and-reference-white.md)).
  Unsupported HDR primaries, embedded HDR ICC profiles, contradictory metadata,
  premultiplied or unspecified alpha under ICC, and other unsupported alpha
  cases fail closed. The JPEG input adapter emits RGB8 and rejects CMYK/YCCK files;
  supported JPEG, WebP, PNG, JPEG XL, and AVIF orientation is applied before crop;
  AVIF `clap` and unsupported transform orderings are rejected.
- **Execution:** the default `f32` executor is checked against an `f64`
  reference. Runtime CPU dispatch, a parallel row pipeline, and batch execution
  exist. Per-image thread requests above 256 fail before decoding; batch worker
  counts are capped at 256. OS worker-start failure returns a resource error
  after joining partially started workers ([ADR-0022](adr/0022-parallel-row-pipeline-and-engine.md)).
  GPU execution and a general multi-output DAG remain design work.
- **Thumbnail facade:** `OutputGeometry::Resize` resolves one or two dimensions,
  inside/centered-cover/fill geometry, and explicit no-enlargement behavior
  after orientation and an optional upright crop. Existing exact-size calls
  retain their pixel behavior. Results report actual dimensions; the public
  `Output` type gains fields in this experimental API. JPEG, WebP, and PNG
  header inspection has byte/pixel limits and does not validate complete pixel
  data or assume a color profile ([ADR-0034](adr/0034-thumbnail-geometry.md)).
- **Output depth:** output depth follows the input (owner decision of
  2026-11-15): AVIF is written at 8, 10 or 12 bits, JPEG XL at 8 to 16
  bits, PNG at 8 or 16, WebP and JPEG at 8; an output shallower than the input reports
  `PrecisionReduced` ([supported matrix](supported-matrix.md#outputs)).
- **Memory:** engine-managed frame, row, and scratch allocations are budgeted
  against one managed budget, 2 GiB by default since 2026-11-16 (1 GiB
  from 2026-11-15, 256 MiB before), and reported. Working-linear resize also reserves a conservative tap-table
  and scheduling allowance before footprint construction; reported peaks now
  include it ([ADR-0004](adr/0004-buffer-ownership-and-budget.md)). Codec
  allocations, graph nodes, allocator/runtime internals, and worker stacks
  remain outside that budget. JPEG and lossless WebP codec internals, AVIF decoding, and AVIF
  encoding may require full frames; there is no process-wide memory-cap guarantee.
  External encoders can declare known simultaneous pixel-frame bytes before
  allocation; the engine holds that reservation through encoder completion.
  The libavif backend declares its RGBA and YUV(A) planes, while codec scratch,
  allocator overhead and encoded bytes remain outside that reservation.
  The AVIF reader charges its full RGB output to the engine budget but retains
  opaque libavif and AV1 decoder scratch. On one measured photo the libaom
  reader took 8–14% longer and about 2× peak RSS versus the former interim
  decoder ([evidence](benchmarks/M2-avif-input.md)); the dav1d default
  takes 0.50–0.69 of the libaom port's decode time at one thread and less
  than half its peak memory ([2026-11-22 record](benchmarks/v1.0-decoders-2026-11-22.md)).
  Since 2026-11-23 the dav1d decode runs on the engine's threads (output
  identical for every count; 12 and 24 MP decode 2–3.5× faster on ten
  threads for a few percent more memory, [record](benchmarks/v1.0-avif-dav1d-threads-2026-11-23.md));
  the libaom reference keeps one decode thread.
- **Native planar YUV and HDR (opt-in):** the standalone borrowed YUV420P10
  experiment ([ADR-0011](adr/0011-borrowed-planar-surface-contract.md)) stays
  even-origin crop-only, while [ADR-0046](adr/0046-chroma-aware-native-avif-yuv-pipeline.md)
  adds an opt-in AVIF-to-AVIF native planar YUV path
  (`NativeYuvPolicy::GammaDomainStrict` / `GammaDomainOrFallback`, CLI
  `--native-yuv=strict|fallback`) supporting aligned crop passthrough
  (`ExecutionPath::NativeYuvCropPassthrough`) and chroma-siting-aligned
  gamma-domain planar resize (`ExecutionPath::NativeYuvPlanarResize`) across
  8/10/12-bit 4:2:0, 4:2:2, and 4:4:4 SDR AVIFs. Opt-in BT.2100 PQ and HLG
  pass-through (`HdrPolicy::Preserve`) and SDR tone mapping
  (`HdrPolicy::ToneMapToSdr`) are implemented under
  [ADR-0047](adr/0047-hdr-pq-hlg-tone-mapping-and-reference-white.md), keeping
  `HdrPolicy::Refuse` as the fail-closed default.

See [architecture](architecture.md), [release gates](release-gates.md),
and [the color contract](design/color-management-contract.md) for the tested
contracts and their limits.

## Components in the workspace

The `members` list in the root [`Cargo.toml`](../Cargo.toml) names every package
of the workspace. The packages in the AVIF row below are separate members; they
are grouped here by their shared port.

| Component | Implemented role | Remaining boundary or adoption gate |
| --- | --- | --- |
| [`ferrisma`](../Cargo.toml) | Feature-gated facade/CLI and the SDR pipeline above | M1 quality, resource, security, license, and release acceptance |
| [`ferrisma-kernels`](../crates/ferrisma-kernels) | Safe API over scalar, NEON, AVX2, and AVX-512 resampling; runtime selection | Host-specific evidence still applies; no SVE2 kernel or GPU backend |
| [`ferrisma-sharpyuv`](../crates/libsharpyuv-core) | One safe SharpYUV numeric conversion shared by WebP and AVIF | WebP adds its SIMD kernels, AVIF uses the scalar ones; both are compared with the original C SharpYUV; the extraction is recorded in [ADR-0033](adr/0033-shared-sharpyuv-conversion-core.md) |
| [`ferrisma-simd`](../crates/ferrisma-simd) | Checked unaligned SIMD loads and stores and cached CPU feature snapshots, shared by the kernels and the codecs | No arithmetic and no shared dispatch rules; each port keeps its original's ([ADR-0020](adr/0020-kernel-crate-and-isa-dispatch.md)) |
| [`ferrisma-png`](../crates/ferrisma-png) | Ferrisma-owned PNG decoder and encoder, used by `png-read` and `png-write` | Not a port, so checked by its own tests instead of an original ([ADR-0050](adr/0050-png-codec-and-input-output.md)) |
| [`ferrisma-jpeg-enc`](../crates/ferrisma-jpeg-enc) | Ferrisma-owned JPEG encoder, used by `jpeg-write` | 8-bit SDR without alpha, baseline or progressive ([ADR-0053](adr/0053-jpeg-output-and-ferrisma-jpeg-enc.md)) |
| [`ferrisma-responsive`](../crates/ferrisma-responsive) | Responsive image renditions for build tools, on top of the engine | Internal (`publish = false`) |
| [`ferrisma-avif-adapter`](../crates/ferrisma-libavif/README.md) | Compatibility adapter and CLI re-exporting the engine's libavif backend | Internal (`publish = false`); delegates to the independent writer; native-target and codec acceptance gates remain |
| [`ferrisma-avif-read`](../crates/ferrisma-avif-read) | Safe, independent read wrapper over libavif with the dav1d decoder by default and the libaom decoder on request (since 2026-11-22; libaom only before); selected by `avif-read` | Stable Rust 1.99 or later (pinned nightly before 2026-11-15) and supported macOS ARM64, GNU Linux x86-64/ARM64, Linux musl x86-64/ARM64, or Windows x86-64 MSVC; the dav1d default rests on bit identity with libaom and stock dav1d, checked on every committed AVIF file in CI; Argon conformance was recorded on 2026-11-23 ([record](benchmarks/v1.0-argon-dav1d-2026-11-23.md)) |
| [`ferrisma-avif-write`](../crates/ferrisma-avif-write) | Independent safe row writer over the workspace AOM encoder; selected by `avif-write` | Isolates unsafe ABI calls; known RGBA/YUV(A) bytes are reserved, codec scratch and encoded output remain opaque |
| [`ferrisma-jxl-decoder`](../crates/ferrisma-jxl-decoder) | Safe, independent wrapper for the engine's only JPEG XL decoder (`jpeg-xl-read`) | Full-frame fallback for every crop; default confirmed (ADR-0041 D1); speed is reported against libjxl, `jxl-oxide` is context; conformance corpus passes on hosted Linux x86-64 (2026-11-24) |
| [`ferrisma-jxl-encoder`](../crates/ferrisma-jxl-encoder) | Safe, independent wrapper for the port's public JPEG XL encoder; lossy output of `jpeg-xl-write` | Admits only the port's lossy profile (straight alpha at the color depth; patches off by default, on only by request, then a typed `PatchDictionary` admission for text-like content); codec memory is a source-derived estimate; x86-64 parity passed on hosted hardware (nightly 44890912987), timing recorded 2026-11-20 |
| [`ferrisma-libjpeg-turbo`](../codecs/libjpeg-turbo-rs/README.md) | 8-bit decoder, scaled decode, crop/skip, metadata, safe scanlines, and SIMD; selected for engine JPEG input | Scaled-IDCT quality policy and deeper cross-platform adoption evidence remain open; encoding, lossless JPEG, and 12/16-bit samples are outside the port's scope |
| [`ferrisma-libwebp`](../codecs/libwebp-rs/README.md) | Safe decode/encode APIs, incremental decode, containers/animation, and SharpYUV | Still-image input and output adopted through `webp-read` and `webp-write`; SIMD paths are gated against libwebp's SIMD build per level ([status](../codecs/libwebp-rs/docs/SIMD-STATUS.md)) |
| [`ferrisma-libjxl`](../codecs/libjxl-rs/README.md#scope) | Incremental decoder with a SIMD translation of every decode-path Highway export (NEON selected by default on AArch64, AVX2 on x86-64; AC groups decode concurrently under a runner) and reference comparison suites | Default engine JPEG XL input since 2026-11-12, confirmed by the owner on 2026-11-13 ([ADR-0041](adr/0041-v1-quality-gate-equivalence-with-the-ported-original.md) D1), and the lossy and lossless `jpeg-xl-write` profiles; public APIs are provisional, encoder incomplete (patch encoding, other efforts); since 2026-11-16 the encoder selects its SIMD path by default (NEON on AArch64, AVX2 on x86-64), compared with the original natively on NEON, under Rosetta 2 on AVX2 and on hosted Linux x86-64 hardware (nightly run 44890912987: 44 `simd_encoder*` tests, 0 failed); the lossless and color-management encoder kernels have no SIMD translation (#243); deeper acceptance remains open |
| [`ferrisma-libavif`](../codecs/libavif-rs/README.md), `ferrisma-libaom`, `ferrisma-dav1d`, `ferrisma-dav1d-kernels` | AVIF container and codec ports, owned single-tree Rust without exported C symbols | No stable safe Rust API claim; validated native targets are macOS ARM64, GNU Linux x86-64/ARM64, Linux musl x86-64/ARM64, and Windows x86-64 MSVC; package-specific deep gates remain |
| [`ferrisma-libavif-oracle`](../codecs/libavif-rs/oracle), [`ferrisma-testkit`](../crates/ferrisma-testkit) | Comparison of the AVIF ports with the original C libraries, and test helpers shared across the workspace | Internal (`publish = false`) |
| [`ferrisma-xtask`](../tools/xtask) | Standard-library Rust control plane, invoked as `cargo xtask`, for affected components and validation stages | Existing Python oracle harnesses migrate incrementally without losing evidence |
| [`ferrisma-unsafe-ratchet`](../tools/unsafe-ratchet) | Measures the safe share and the `unsafe` regions of `ferrisma-libaom` with a Rust parser and compares them with the committed baseline (libavif-rs ADR 0059); started by `cargo xtask aom-unsafe` | Starting point 0.06 % safe function-body lines; the `SAFETY:` comments and reviewed reasons of the regions are open ([`UNSAFE.md`](../codecs/libavif-rs/crates/aom/UNSAFE.md)) |

**Minimum Rust versions** (owner decision 2026-11-15, [ADR-0040](adr/0040-stable-public-contract-and-compatibility-policy.md)
amendment): the engine needs Rust 1.99 or later for every feature, AVIF and
`cli` included, and so do `ferrisma-kernels`, the bridges and the AVIF port.
The ports published on their own declare their floors:
`ferrisma-libjxl` 1.94 (since 2026-11-16, for the NEON half-precision intrinsics
that replace inline assembly; 1.88 before), `ferrisma-sharpyuv` 1.88,
`ferrisma-libjpeg-turbo` 1.93, `ferrisma-libwebp` 1.95. CI builds and tests each group at exactly its declared
version ([minimum Rust versions](supported-matrix.md#minimum-rust-versions)).
The pinned nightly is a development tool, not a requirement.

The engine forbids unsafe code. The kernel, adapter, and codec boundaries have
their own policies; that engine rule does not describe the entire dependency
graph. Published packages share one version ([publishing](publishing.md)); their
licenses remain independent.
All four original codec repositories are retired; work and issue tracking now
live here. [Codec development](codecs.md) owns setup, package selection,
provenance, toolchains, and release boundaries.

## How validation is organized

| Tier | Purpose | What it does not establish |
| --- | --- | --- |
| Scoped PR checks | Affected-component Rust tests, retained reference fixtures, provenance, linting, and MSRV checks | A fresh comparison with every C/C++ oracle on every change |
| Nightly / selected deep branch runs | Live oracle comparisons, sanitizers, profiles, and native architecture checks where supported | Completion of manual exhaustive suites or the M1 release gates |
| Manual exhaustive checks | AOM original-consumer, recovery, translation, and other specifically selected acceptance work | A blanket guarantee for untested platforms or feature combinations |

Required live oracles fail their jobs if unavailable. Changes to oracle pins,
goldens, unsafe ABI, SIMD, or floating-point behavior require the relevant deep
evidence before acceptance. No expected output is refreshed merely to turn a
failure green. [ADR-0027](adr/0027-tiered-validation-and-rust-test-orchestration.md)
owns this policy; [GitHub Actions](https://github.com/sebastian-software/ferrisma/actions)
shows current run results. A green PR check is not full codec certification.

## Next integration and release gates

**v1.0 definition** ([ADR-0041](adr/0041-v1-quality-gate-equivalence-with-the-ported-original.md),
owner decision of 2026-11-13). Version 1.0 is reserved for the state in
which every codec port's results are 1:1 with its ported original: the
port's scalar path bit-identical to the original's scalar build, and its
SIMD paths (NEON on AArch64; AVX2 and the lower x86 levels the original
selects) bit-identical to the original's SIMD build at the same level, on
AArch64 and on x86-64, with NaN payloads the only exemption. A port without
the original's SIMD paths in that scope does not meet it. There is **no
performance gate**: speed is reported against the original in three columns
(scalar one thread, SIMD one thread, SIMD all threads), and third-party
libraries are context. Validation is local first (AArch64 natively, x86-64
under Rosetta 2) with one hosted Linux x86-64 run per release candidate.
Until then, releases are 0.x pre-releases from `main`. No port meets the
full gate on both targets yet; [the quality gate guide](quality-gate.md)
lists what each port can check today and the recorded results.

**Hosted cross-check (state of 2026-11-23, `main` at `6205c45f`).** The
first hosted Linux x86-64 run of the SIMD-against-SIMD gates (nightly run
[43401560676](https://github.com/sebastian-software/ferrisma/actions/runs/43401560676)
on `main` at `dbf7b095`) failed for libwebp-rs and libjxl-rs in the C and C++
oracle processes ([#252](https://github.com/sebastian-software/ferrisma/issues/252)).
Both causes were defects of the test scaffolding (buffers not aligned or
sized like the originals' own) and are fixed on `main`; #252 is settled
(the hosted results are recorded in the quality gate guide).

- **libwebp-rs** passed on hosted Linux x86-64 at every level: run
  [43471093624](https://github.com/sebastian-software/ferrisma/actions/runs/43471093624)
  (`WEBP: Checks`, branch `v1/webp` at `690ad251`, whose `codecs/libwebp-rs`
  tree is identical to `main`'s), `avx2`, `sse41` and `sse2`, 1,131 tests
  each, 0 failed.
- **libjxl-rs** failed its first hosted x86-64 run and has passed since (decoder
  below, encoder in the nightly named at the end of this item). In run
  [43533597186](https://github.com/sebastian-software/ferrisma/actions/runs/43533597186)
  (branch `v1/jxl-merge7` at `718b32d6`) four row tests (CMS, tone mapping,
  splines, blending) differed from the static AVX2 oracle in single
  words (one to three units in the last place, once the sign of a zero); the analysis in port ADR 0004 traces each to a
  function outside Highway's per-target code that the static build
  contracts with FMA and upstream's release build does not.
  The owner decided on 2026-11-14 that the AVX2 reference is upstream's
  dispatch build capped at AVX2 (ADR-0041 section 1). That oracle is on
  `main` since `81d2adab` (port ADR 0004, "AVX2 reference: upstream's
  dispatch build"), with two follow-up fixes. With it, run
  [43558043274](https://github.com/sebastian-software/ferrisma/actions/runs/43558043274)
  (branch `v1/jxl-avx2-fixes`, based on `718b32d6`, before the NEON default
  and the threading and row changes) passed every job, and in run
  [43599382021](https://github.com/sebastian-software/ferrisma/actions/runs/43599382021)
  (the merged tree, with those changes) all four ordinary-oracle test shards
  passed on AVX2; the run then completed with success. Since `7b48bc81` the decoder
  selects the AVX2 path by default on x86-64 as well (port ADR 0004, "Default
  selection on x86-64"; a working decision, delegated and revisable by the
  owner). Its evidence: under Rosetta 2 the full x86-64 test stage and the
  public-decoder gate with the conformance corpus (704 of 704 decodes
  identical with the AVX2 oracle), and the hosted run of that state,
  [43656118559](https://github.com/sebastian-software/ferrisma/actions/runs/43656118559)
  (`JXL: Checks` at `7b48bc81`), which completed with every job successful
  (#96, closed). The encoder's SIMD default passed its first scheduled
  nightly on `main`, [44890912987](https://github.com/sebastian-software/ferrisma/actions/runs/44890912987) at `e85ad0b9` (56 encoder
  SIMD tests against the AVX2 oracle, 0 failed; see the quality gate guide).
- **AOM:** the comparison with the original's SIMD build
  (`tools/check_aom_simd_original.py`) runs on hosted x86-64 hardware since
  2026-11-23 (job `original` of `avif-aom-simd-linux.yml`, run
  [45287751621](https://github.com/sebastian-software/ferrisma/actions/runs/45287751621): `avx2`, `sse4.1` and `scalar` 82 of 82 identical
  each, the AVX2 cap checked on an AVX-512 runner). Locally its levels also run
  under QEMU emulation since 2026-11-14, 82 of 82 identical each; on 2026-11-20, 420 RTCD
  functions (542 kernel assignments) dispatch on x86-64 (libavif-rs ADR 0058; [quality gate
  guide](quality-gate.md)). QEMU is not x86-64 hardware.
- **Nightly AVIF `root / generate` (#204, closed):** the cause, an owned
  source file the root profile checks did not know, is fixed on `main`
  (`63d77626`, libavif-rs ADR 0054 amendment).

**Performance records against the original** (reported, not gated): the
[three-column record of 2026-11-17](benchmarks/v1.0-three-column-2026-11-17.md)
covers every codec on five CI platforms at `f4be1596`, with the JPEG XL
decoder's and encoder's SIMD defaults (column (b), the original's SIMD build
on one thread: 0.91 to 1.63, 91 of 104 cells at or below 1.35); the
[record of 2026-11-13](benchmarks/v1.0-three-column-2026-11-13.md) measured
`e4038a4a`, before the JPEG XL SIMD work; the [JPEG XL decode record of 2026-11-14](benchmarks/v1.0-jxl-decode-three-column-2026-11-14.md)
covers the current decoder on one AArch64 machine, with addenda after the
concurrent AC group decode and the render-pipeline changes. None is a
universal speed claim.

- Follow the [release gates](release-gates.md) for codec equivalence, API
  review, license bundles, and publication. The independent photo corpus is
  tracked in [#61](https://github.com/sebastian-software/ferrisma/issues/61).
- Adopt workspace codecs through real end-to-end cases under
  [ADR-0025](adr/0025-codec-selection-reference-conformance-and-image-scope.md),
  preserving rendered color, orientation, buffer ownership, and conformance.
  Workspace membership alone does not satisfy those gates.
- Meet the quality gate above for each port on both targets. The oracles of
  the originals exist (scalar and SIMD; x86-64 builds under Rosetta for
  libjpeg-turbo-rs, libwebp-rs, libjxl-rs and libaom). Still open: the
  libjxl-rs encoder selects its SIMD path by default since 2026-11-16, every
  kernel of its lossy, lossless and color-management paths is translated
  (#231, #243), and the scheduled nightly 44890912987 passed its SIMD tests
  on hosted x86-64 hardware;
  the AOM port dispatches 631 RTCD functions to Neon on AArch64 (macOS ARM64,
  GNU Linux ARM64, and Linux musl ARM64) and 420 on x86-64 (GNU Linux x86-64,
  Linux musl x86-64, and Windows x86-64 MSVC; historically verified against the C reference on GNU
  Linux x86-64, while its `avx2` level matches the original under QEMU and has
  never run on x86-64 hardware) (#124, #125; #122 and #242 are settled);
  the hosted Linux x86-64 cross-check of the AOM comparison with the original and one hosted run per release candidate (#241; #252 is settled);
  the work that follows from the owner's decisions of 2026-11-15 on O1–O9
  (ADR-0041, "Owner decisions of 2026-11-15";
  [#250](https://github.com/sebastian-software/ferrisma/issues/250)). The
  workspace JPEG XL reader and AVIF writer are the confirmed defaults
  (ADR-0041 D1); x86-64 JPEG XL conformance stays open, and lossy d1.0 JPEG
  XL output with patches off is the owner's decision of 2026-11-15 (ADR-0039);
  the AVIF defaults follow `avifenc` since 2026-11-15 (#216, ADR-0037), and
  the output depth follows the input (owner decision of 2026-11-15, ADR-0037
  amendment, ADR-0043). The
  [supported matrix](supported-matrix.md) lists the current defaults, their
  limits and the 2026-11-12 macOS ARM64 verification.
- Rebuild dav1d's assembly kernels with Rust intrinsics (owner decision of
  2026-11-16, [ADR-0044](adr/0044-no-assembly-acceleration-through-rust-intrinsics.md)
  D2). The oracle, gates and dispatch exist, and all 156 entry points of the
  8 bpc NEON inverse transforms are rebuilt and identical with the original
  (libavif-rs [ADR 0062](../codecs/libavif-rs/docs/adr/0062-rebuild-dav1d-assembly-kernels-with-intrinsics.md));
  the x86-64 AVX2 kernels followed on 2026-11-17 to 2026-11-20. Measured
  on 2026-11-22 ([record](benchmarks/v1.0-decoders-2026-11-22.md)), the
  owner made the dav1d port the default AVIF decoder for 1.0; its removal
  (2026-11-15) and the pause (2026-11-16) are superseded
  ([ADR-0031](adr/0031-workspace-libavif-input-experiment.md), amendment of
  2026-11-22). Argon conformance evidence for the dav1d default is recorded on 2026-11-23 ([record](benchmarks/v1.0-argon-dav1d-2026-11-23.md)). The AV1 decode uses dav1d's threads since 2026-11-23
  ([ADR-0031](adr/0031-workspace-libavif-input-experiment.md), amendment of 2026-11-23).
- Continue verified Rust/TypeScript tooling consolidation. The shared runner
  is Rust already; retained Python harnesses are compatibility assets, not a
  new orchestration layer.

Open work is tracked in the [GitHub issues](https://github.com/sebastian-software/ferrisma/issues).
Historical benchmark results have their own commits, corpora, hardware, and
quality settings; they are not current universal speed claims. Update this
overview when integration or acceptance changes, with a link to the owning
evidence rather than a percentage-complete estimate.
