# ADR-0049: Hardware codec adapters policy (defer VideoToolbox and VA-API; stay on software ports)

- **Status:** Accepted
- **Date:** 2026-12-09
- **Last reviewed:** 2026-12-09
- **Supersedes:** None (resolves the conditional M2 work package 8 evaluation deferred by the M2 performance architecture plan and [ADR-0006](0006-cpu-first-gpu-capable-execution.md))
- **Related:** [0005](0005-codec-capabilities-and-pixel-contracts.md), [0006](0006-cpu-first-gpu-capable-execution.md), [0007](0007-correctness-and-performance-evidence.md), [0024](0024-pluggable-encoders-and-libavif-rs-backend.md), [0025](0025-codec-selection-reference-conformance-and-image-scope.md), [0031](0031-workspace-libavif-input-experiment.md), [0037](0037-selectable-workspace-avif-encoder.md), [0041](0041-v1-quality-gate-equivalence-with-the-ported-original.md), [0042](0042-no-silent-loss-refuse-or-report.md), [0043](0043-formats-behave-alike.md), [0044](0044-no-assembly-acceleration-through-rust-intrinsics.md), [0046](0046-chroma-aware-native-avif-yuv-pipeline.md), [0048](0048-gpu-resampling-execution-policy.md), [v1.0 three-column benchmark record (2026-12-08)](../benchmarks/v1.0-three-column-2026-12-08.md), [AVIF decoders record (2026-11-22)](../benchmarks/v1.0-decoders-2026-11-22.md), [AVIF dav1d threads record (2026-11-23)](../benchmarks/v1.0-avif-dav1d-threads-2026-11-23.md), [Argon AV1 conformance record (2026-11-23)](../benchmarks/v1.0-argon-dav1d-2026-11-23.md), [parallel JPEG decode record (2026-12-08)](../benchmarks/jpeg-parallel-decode-2026-12-08.md), [unsafe review](../unsafe-review.md), issue #35

## Context

Work package 8 of the M2 performance architecture plan
([issue #35](https://github.com/sebastian-software/ferrisma/issues/35),
originally defined in
[`docs/milestones/M2-performance-architecture.md`](https://github.com/sebastian-software/ferrisma/blob/a56478d8d4838c37b7b1e33116ce612a6cde0455/docs/milestones/M2-performance-architecture.md#L56-L71))
was explicitly conditional:

> *"Work package 8 of M2: FFI-isolated, feature-gated hardware decode/encode
> adapters with honest capability reporting, **only if package 2 shows the
> software encoder is the ceiling**."*

When M2 began in November 2026, Ferrisma encoded AVIF through single-threaded
scalar `rav1e` (`2.7–3.9 s` per 1600-wide photograph, accounting for 86%–100%
of end-to-end wall time after work package 1). Hardware codec offload through
Apple VideoToolbox and Linux VA-API was kept as an optional escape hatch in
case software AVIF encoding stayed fundamentally bottlenecked after work
package 2 (encoder throughput) and depended on work package 7 (GPU resampling
residency) to avoid host↔device surface copies.

Both prerequisites have now been resolved by measurement:

1. **Work package 2** ([ADR-0024](0024-pluggable-encoders-and-libavif-rs-backend.md),
   [ADR-0037](0037-selectable-workspace-avif-encoder.md)) replaced `rav1e` with
   Ferrisma's workspace `libavif-rs` / `libaom 3.15.2` encoder port with
   runtime-dispatched NEON/AVX2 intrinsics, parallel tiling, and strip-streaming
   YUV intake, while [ADR-0031](0031-workspace-libavif-input-experiment.md)
   adopted the Argon-conformant `dav1d` port as the default AVIF decoder.
2. **Work package 7** ([ADR-0048](0048-gpu-resampling-execution-policy.md))
   measured `wgpu` GPU resampling on Apple M1 Ultra unified memory and deferred
   GPU resampling in favor of Ferrisma's CPU-first streaming row pipeline,
   leaving no GPU-resident resampling stage to amortize hardware surface
   transfers.

### Verified software codec evidence on `main`

Measurements on `main` across the [2026-12-08 three-column record](../benchmarks/v1.0-three-column-2026-12-08.md)
(`4b6d7bde`, Apple M1 Ultra, AArch64 NEON),
[PR #432](https://github.com/sebastian-software/ferrisma/pull/432) (`fe67208b`,
`libjpeg-turbo-rs` wave 2), the
[2026-12-08 parallel JPEG decode record](../benchmarks/jpeg-parallel-decode-2026-12-08.md),
and the [2026-11-22 AVIF decoders record](../benchmarks/v1.0-decoders-2026-11-22.md)
show that Ferrisma's zero-assembly software ports already match or beat stock C
reference libraries:

- **AVIF 10-bit 4:4:4 encode (`libaom 3.15.2` port):** **`1.05×`** of NEON
  stock C (`3,690 ms` vs `3,513 ms` single-threaded column (b) on 12 MP q75 s6;
  `0.35×` of scalar `10,620 ms` in
  [v1.0-three-column-2026-12-08.md](../benchmarks/v1.0-three-column-2026-12-08.md)).
  In an end-to-end 20-core `42.2 MP JPEG → 1600×1067` 10-bit 4:4:4 AVIF
  pipeline ([jpeg-parallel-decode-2026-12-08.md](../benchmarks/jpeg-parallel-decode-2026-12-08.md)),
  the encode stage completes in **`88.4–123.7 ms`**, with 5%–13% smaller files
  than `rav1e` at matched SSIMULACRA2 ([ADR-0024](0024-pluggable-encoders-and-libavif-rs-backend.md)).
  The software encoder is within 5% of stock C `libaom` and is no longer the
  ceiling that motivated issue #35.
- **AVIF decode (`libaom` and default `dav1d` ports):** The `libaom` port runs
  at **`1.01×–1.10×`** of NEON stock C (`210 ms` vs `207 ms` at 12 MP;
  `431 ms` vs `394 ms` at 24 MP). The default `dav1d` port runs at
  **`1.20×–1.28×`** of stock NEON `dav1d` single-threaded (`164 ms` vs `137 ms`
  at 12 MP; `324 ms` vs `253 ms` at 24 MP; 22%–25% faster than the `libaom`
  port) at **`< 50%` peak RSS** of `libaom` (`104–105 MB` vs `251 MB` on 12 MP
  8-bit 4:2:0, single-threaded,
  [v1.0-decoders-2026-11-22.md](../benchmarks/v1.0-decoders-2026-11-22.md);
  `306 → 326 MB` across 10 threads vs `597 MB` 1T / `~2,045 MB` threaded for
  `libaom` on 24 MP 10-bit 4:4:4), scaling `2.15–3.45×` on 10 cores
  ([v1.0-avif-dav1d-threads-2026-11-23.md](../benchmarks/v1.0-avif-dav1d-threads-2026-11-23.md))
  with `2,763/2,763` Argon conformance streams bit-identical
  ([v1.0-argon-dav1d-2026-11-23.md](../benchmarks/v1.0-argon-dav1d-2026-11-23.md)).
- **JPEG decode (`libjpeg-turbo-rs`, PR #432 at `fe67208b`):** Runs at
  **`0.899×–0.979×`** of stock C (`libjpeg-turbo 3.2.1`) in AArch64 NEON
  (`0.936×–0.992×` in portable scalar) — strictly faster than stock C on
  **13 of 14 workloads** (the sole exception being 5.7 KiB `testorig.jpg` at
  `1.024×` / `+1.5 µs`), with 100% bit-identical output, warnings, and
  suspension parity. Multi-threaded decode reaches **`0.728×–0.876×` of stock C
  `t1`** on 4–8 threads in PR #432 and up to `7.20×–8.89×` speedup on 42.2 MP
  DRI JPEGs ([jpeg-parallel-decode-2026-12-08.md](../benchmarks/jpeg-parallel-decode-2026-12-08.md)).
- **WebP and JPEG XL:** Across all 22 column-(b) rows of
  [v1.0-three-column-2026-12-08.md](../benchmarks/v1.0-three-column-2026-12-08.md),
  Ferrisma's ports span **`0.99×–1.35×`** of NEON stock C (21 of 22 rows
  `<= 1.25×`, 10 of 22 rows `<= 1.10×`): WebP `1.10×–1.35×` across lossy and
  lossless decode/encode, and JPEG XL `0.99×–1.23×` across VarDCT and lossless
  decode/encode (`0.64×–0.92×` of `jxl-oxide` on decode).

*Platform evidence note:* The 2026-12-08 three-column record and PR #432 runs
were measured on native Apple M1 Ultra (AArch64). Native Linux x86-64
measurements for AVIF already exist in
[v1.0-decoders-2026-11-22.md](../benchmarks/v1.0-decoders-2026-11-22.md)
(`libaom` port `1.05×–1.24×` and `dav1d` port `1.13×–1.28×` of stock C on
hosted Intel and AMD x86-64) and [ADR-0024](0024-pluggable-encoders-and-libavif-rs-backend.md)
(AVX2 `libaom` encoder 41%–47% faster and 5%–13% smaller than `rav1e` on AMD
EPYC 7763). A post-Wave-4 native Linux x86-64 three-column refresh remains
tracked in
[v1.0-three-column-2026-12-08.md](../benchmarks/v1.0-three-column-2026-12-08.md#open-native-x86-64-measurements).

### Hardware codec reality: Apple VideoToolbox and Linux VA-API

Even if software encoding were still the bottleneck, Apple VideoToolbox and
Linux VA-API conflict directly with Ferrisma's format scope, deployment targets,
determinism gate, and safety boundary:

| Dimension | Apple VideoToolbox | Linux VA-API | Ferrisma requirement |
| --- | --- | --- | --- |
| **AV1 decode** | Apple M3+ only (absent on M1/M2) | Recent Intel/AMD GPUs with `/dev/dri/renderD*` + driver stack; absent on headless CPU servers | Portable AArch64 + x86-64 server and workstation execution |
| **AV1 encode** | **None** on any Apple Silicon generation | Intel Arc / Meteor Lake+ and AMD RDNA3+ only; video-oriented 8/10-bit 4:2:0 profiles; absent on AWS Graviton / standard cloud x86-64 CPUs | 8/10-bit 4:2:0 & 4:4:4 still-image AVIF with matched SSIMULACRA2 |
| **JPEG XL & WebP** | **None** | **None** | Uniform multi-format pipeline ([ADR-0043](0043-formats-behave-alike.md)) |
| **Determinism & quality** | Non-deterministic across macOS & silicon revisions; no 10-bit 4:4:4 still tuning | Rate control, quantization, and output bytes vary per GPU generation, firmware, and Mesa/iHD driver version | Bit-identity with ported original ([ADR-0041](0041-v1-quality-gate-equivalence-with-the-ported-original.md)) and matched-quality reproducibility ([ADR-0007](0007-correctness-and-performance-evidence.md)) |
| **Safety & FFI boundary** | Objective-C/C FFI (`unsafe`) into `VideoToolbox` / `CoreMedia` / `CoreVideo` | Host C `libva` + vendor `.so` drivers + kernel DRM ioctls exposed to untrusted bitstreams | `#![forbid(unsafe_code)]` engine, zero assembly ([ADR-0044](0044-no-assembly-acceleration-through-rust-intrinsics.md)), audited boundaries ([unsafe review](../unsafe-review.md)) |
| **Pixel residency** | Requires `CVPixelBuffer` / `IOSurface` lock and copy to/from host RAM | Requires `vaDeriveImage` / `vaGetImage` / `vaPutImage` or DMA-BUF staging copies to/from host RAM | CPU-only streaming row pipeline ([ADR-0048](0048-gpu-resampling-execution-policy.md)) |

Specific platform constraints:

- **Apple VideoToolbox:**
  - Provides **zero** hardware AV1 encoding on Apple Silicon and limits hardware
    AV1 decoding to M3+ (unavailable on M1/M2, including the M1 Ultra
    development host).
  - Has no hardware JPEG XL or WebP codecs. (Apple hardware JPEG decoding via
    ImageIO/AppleJPEG covers baseline JPEG only, where Ferrisma's safe Rust
    `libjpeg-turbo-rs` already outperforms stock C `libjpeg-turbo` at
    `0.899×–0.979×` single-threaded and `0.728×–0.876×` multi-threaded.)
  - Targets real-time video rather than still images: it lacks 10-bit 4:4:4
    still-image AVIF tuning, ISOBMFF primary-item/alpha/grid semantics
    (`irot`, `imir`, `clap`, `colr`), and deterministic bit-exact output across
    OS and silicon revisions.
  - Requires `unsafe` Objective-C/C FFI bindings plus `CoreVideo`/`IOSurface`
    pixel-buffer copies because [ADR-0048](0048-gpu-resampling-execution-policy.md)
    keeps resampling on the CPU.
- **Linux VA-API:**
  - Depends on a host GPU, kernel DRM device access (`/dev/dri/renderD*`),
    `libva`, and vendor-specific userspace drivers (Intel `intel-media-driver` /
    iHD, AMD Mesa Gallium VA-API, or non-portable out-of-tree backends; NVIDIA
    provides no official VA-API backend). None of these exist on standard
    headless CPU servers (AWS Graviton, standard cloud x86-64 VMs, or standard
    CI containers).
  - Produces hardware-, firmware-, and driver-dependent quality and rate
    control, breaking [ADR-0041](0041-v1-quality-gate-equivalence-with-the-ported-original.md)
    determinism, [ADR-0007](0007-correctness-and-performance-evidence.md)
    reproducible quality-matched benchmarks, and
    [ADR-0043](0043-formats-behave-alike.md) uniform cross-platform behavior.
  - Introduces a large, unpinned host C FFI and kernel-driver security boundary
    directly exposed to untrusted hostile image inputs, conflicting with
    Ferrisma's memory-safety posture and zero-assembly architecture
    ([ADR-0044](0044-no-assembly-acceleration-through-rust-intrinsics.md),
    [unsafe review](../unsafe-review.md)).
- **Coupling with [ADR-0048](0048-gpu-resampling-execution-policy.md):**
  Because GPU resampling is deferred, Ferrisma has no GPU-resident image
  pipeline. Any hardware decoder would have to read decoded surfaces back into
  host memory for CPU color management and resampling, and any hardware encoder
  would have to upload host-resampled planes back into GPU/surface memory —
  reintroducing the exact host↔device copy and synchronization overhead that
  [ADR-0048](0048-gpu-resampling-execution-policy.md) measured as defeating
  single-target GPU acceleration even on `800 GB/s` unified memory.

## Decision

1. **Defer Apple VideoToolbox and Linux VA-API hardware codec adapters as out of
   scope for M2 and v1.0.** The precondition of issue #35 (*"only if package 2
   shows the software encoder is the ceiling"*) is not met, and hardware
   platform constraints make built-in adapters counterproductive for still-image
   transcoding. Issue #35 is closed by this recorded architectural decision.
2. **Do not add `libva`, `VideoToolbox`, `CoreVideo`, or platform hardware-codec
   FFI crates to the workspace.** Root `Cargo.toml`, root `Cargo.lock`, public
   feature flags, the `unsafe` boundary inventory, and the production license
   audit remain free of host media-framework FFI dependencies.
3. **Keep Ferrisma's zero-assembly, memory-safe / isolated-port software codecs
   as the sole default execution path.** All four workspace ports
   (`ferrisma-libjpeg-turbo`, `ferrisma-libwebp`, `ferrisma-libjxl`, and
   `libavif-rs` with `dav1d` decode and `libaom` encode) continue to accelerate
   exclusively through `core::arch` / `std::arch` Rust intrinsics
   ([ADR-0044](0044-no-assembly-acceleration-through-rust-intrinsics.md)) under
   the [ADR-0041](0041-v1-quality-gate-equivalence-with-the-ported-original.md)
   bit-identity quality gate.
4. **Keep the `EncoderBackend` / `RowEncoder` extension point for out-of-tree
   experiments.** Callers operating specialized GPU fleets who want an
   experimental, non-deterministic hardware encoder can plug in an out-of-tree
   adapter through `pipeline::transcode_with` and `Engine::transcode_batch_with`
   ([ADR-0024](0024-pluggable-encoders-and-libavif-rs-backend.md)) without
   bringing host driver FFI or non-determinism into Ferrisma's workspace or
   public contract.
5. **Admission gates for any future reopening.** Before any hardware codec
   adapter is reconsidered in-tree, it must satisfy all four conditions:
   - An explicit opt-in non-bit-exact quality policy approved as an ADR
     amendment, preserving [ADR-0041](0041-v1-quality-gate-equivalence-with-the-ported-original.md)
     for default paths and forbidding silent fallback between hardware and
     software under [ADR-0042](0042-no-silent-loss-refuse-or-report.md).
   - Honest capability reporting per
     [ADR-0005](0005-codec-capabilities-and-pixel-contracts.md) (explicit typed
     refusal when chroma subsampling, 10/12-bit depth, alpha, color signaling,
     or container features exceed hardware capabilities, rather than silent
     downgrade).
   - End-to-end SSIMULACRA2-matched file-size and wall-time benchmarks on target
     hardware including all surface upload/readback copies, container
     muxing/demuxing, and device initialization.
   - Strict FFI isolation in a dedicated, audited adapter crate outside the
     `#![forbid(unsafe_code)]` engine, with fuzzing coverage for hostile inputs.

## Consequences

+ **Deterministic, bit-exact behavior across hosts:** [ADR-0041](0041-v1-quality-gate-equivalence-with-the-ported-original.md)
  equivalence and [ADR-0043](0043-formats-behave-alike.md) uniform format
  semantics hold identically across Apple Silicon (M1–M4), AWS Graviton, and
  x86-64 Linux without GPU-generation or driver-version divergence.
+ **Zero host media-driver FFI attack surface:** Untrusted image inputs stay
  inside Ferrisma's audited Rust workspace and never cross into unpinned host
  `libva`, Mesa, Intel iHD, or Apple VideoToolbox C/Objective-C driver stacks,
  preserving [ADR-0044](0044-no-assembly-acceleration-through-rust-intrinsics.md)
  and [docs/unsafe-review.md](../unsafe-review.md).
+ **Portable server, container, and CI builds:** No `/dev/dri/renderD*` device
  passthrough, `pkg-config` `libva` headers, macOS framework linking, or
  specialized GPU CI runners are required to build, test, or deploy Ferrisma.
+ **Engineering effort focused on universal wins:** Optimization stays invested
  in portable NEON/AVX2 intrinsics, parallel decoding/encoding, and native
  planar paths ([ADR-0046](0046-chroma-aware-native-avif-yuv-pipeline.md)) that
  benefit every supported CPU target.
- **No built-in hardware codec offload on specialized GPU hosts:** Deployments
  running on hosts with dedicated Intel Arc / AMD RDNA3+ hardware AV1 encoders
  or Apple M3+ hardware AV1 decoders do not get built-in hardware codec
  acceleration unless a review trigger below fires or they supply an
  out-of-tree `EncoderBackend`.

## Alternatives considered

- **Ship feature-gated `hw-videotoolbox` and `hw-vaapi` adapters with automatic
  software fallback.** Rejected: automatic fallback violates
  [ADR-0042](0042-no-silent-loss-refuse-or-report.md) because silently falling
  back changes output bytes, compression efficiency, and feature support
  depending on host hardware and driver state; VideoToolbox lacks AV1 encode
  entirely and lacks AV1 decode on M1/M2; and maintaining two platform-specific
  C/Objective-C FFI crates plus GPU-equipped CI runners is unjustified when
  software codecs already run at `0.90×–1.35×` of stock C.
- **Implement a decode-only hardware adapter (VideoToolbox M3+ AV1 / ImageIO
  JPEG, or VA-API AV1).** Rejected: Ferrisma's default `dav1d` port is already
  `1.20×–1.28×` of stock NEON `dav1d` at `< 50%` of `libaom`'s peak RSS,
  scales across CPU cores, and passes `2,763/2,763` Argon conformance streams;
  `libjpeg-turbo-rs` already beats stock C `libjpeg-turbo` (`0.899×–0.979×`
  single-threaded, `0.728×–0.876×` multi-threaded); and without GPU-resident
  resampling ([ADR-0048](0048-gpu-resampling-execution-policy.md)), readback
  from `IOSurface` or VA surfaces into host RAM offsets decode gains while
  forfeiting deterministic conformance.
- **Implement an encode-only Linux VA-API AV1 adapter for Intel Arc / AMD
  RDNA3+.** Deferred: hardware video encoders optimize for real-time 8/10-bit
  4:2:0 streaming rather than 10-bit 4:4:4 still-image compression efficiency,
  vary in quality-per-byte across GPU generations and driver releases, and are
  unavailable on standard headless cloud CPU hosts. Revisit only under the
  quantitative triggers below.
- **Adopt Vulkan Video (`VK_KHR_video_*`) as a unified hardware codec API.**
  Deferred: pulls in the Vulkan/graphics dependency graph already deferred by
  [ADR-0048](0048-gpu-resampling-execution-policy.md), still lacks Apple
  Silicon AV1 encoding and JPEG XL / WebP codecs, and still pays host↔device
  surface copy overhead without a GPU-resident pipeline.

## Validation

- **Existing evidence supporting deferral:**
  - [v1.0 three-column benchmark record (2026-12-08)](../benchmarks/v1.0-three-column-2026-12-08.md)
    (`main` at `4b6d7bde`, Apple M1 Ultra): all 22 column-(b) rows fall within
    `0.99×–1.35×` of NEON stock C (`21/22 <= 1.25×`, `10/22 <= 1.10×`),
    including AVIF 10-bit 4:4:4 encode at `1.05×`, AVIF `libaom` decode at
    `1.01×–1.10×`, and default `dav1d` decode at `1.20×–1.28×` of stock NEON
    `dav1d`.
  - [AVIF decoders record (2026-11-22)](../benchmarks/v1.0-decoders-2026-11-22.md),
    [AVIF dav1d threads record (2026-11-23)](../benchmarks/v1.0-avif-dav1d-threads-2026-11-23.md),
    and [Argon AV1 conformance record (2026-11-23)](../benchmarks/v1.0-argon-dav1d-2026-11-23.md):
    confirm `dav1d` reaches `1.13×–1.28×` of stock `dav1d` on hosted x86-64 and
    `1.16×–1.33×` on macOS ARM64 at `< 50%` peak RSS of `libaom` on 12 MP
    (`104–105 MB` vs `251 MB`), scales `2.15–3.45×` across 10 cores, and
    matches all `2,763/2,763` Argon streams bit-identically.
  - [PR #432](https://github.com/sebastian-software/ferrisma/pull/432)
    (`fe67208b`) and
    [parallel JPEG decode record (2026-12-08)](../benchmarks/jpeg-parallel-decode-2026-12-08.md):
    confirm `libjpeg-turbo-rs` runs at `0.899×–0.979×` of stock C
    `libjpeg-turbo 3.2.1` on 13 of 14 workloads in AArch64 NEON
    (`0.936×–0.992×` scalar), `0.728×–0.876×` of stock C `t1` on 4–8 threads,
    and up to `7.20×–8.89×` speedup on 42.2 MP DRI JPEGs, while the full
    20-core `42.2 MP JPEG → 1600×1067` 10-bit 4:4:4 AVIF pipeline encodes in
    `88.4–123.7 ms`.
  - [ADR-0048](0048-gpu-resampling-execution-policy.md) and
    [GPU resampling benchmark record](../benchmarks/gpu-resampling-experiment-2026-12-08.md):
    confirm CPU-only resampling and quantify host↔device pixel-buffer copy
    overhead (`~0.16 ms/MiB` even on `800 GB/s` Apple unified memory).
- **Falsification criteria:** This decision is falsified if a reproducible,
  quality-matched benchmark (equal SSIMULACRA2 and encoded size within ±5% of
  software `libaom`) on target hardware shows an FFI-isolated hardware codec
  adapter — including all `CVPixelBuffer`/`IOSurface` or VA-API/DMA-BUF surface
  copies, ISOBMFF container muxing/demuxing, and device initialization —
  achieving `>= 2.0×` end-to-end throughput or latency improvement over
  Ferrisma's multi-threaded software codecs on a workload where software codec
  time exceeds `70%` of wall time, without violating
  [ADR-0042](0042-no-silent-loss-refuse-or-report.md).
- **Open validation note:** Refreshing the native Linux x86-64 three-column
  benchmark after Wave 1–4 remains open in
  [v1.0-three-column-2026-12-08.md](../benchmarks/v1.0-three-column-2026-12-08.md#open-native-x86-64-measurements);
  existing hosted x86-64 evidence (`v1.0-decoders-2026-11-22.md`,
  [ADR-0024](0024-pluggable-encoders-and-libavif-rs-backend.md)) already shows
  software AVIF ports near stock C on x86-64 AVX2, so the deferral policy does
  not wait on that refresh.

## Review when

- A high-volume server-side AVIF encoding workload on hosts with verified
  hardware AV1 encoders (such as Intel Arc / Meteor Lake+, AMD RDNA3+, or a
  future Apple Silicon generation that adds hardware AV1 encode) shows software
  encoding dominating **> 70% of end-to-end wall time** at full CPU saturation,
  **and** a prototype achieves SSIMULACRA2-matched file-size parity (within
  ±5% bytes of software `libaom`) at **>= 2.0× end-to-end throughput**
  including surface copies and ISOBMFF muxing, **and** an explicit opt-in
  non-bit-exact quality policy is approved as an ADR amendment.
- Apple Silicon adds hardware AV1 encoding (and still-image 10-bit 4:4:4
  support) in VideoToolbox alongside a zero-copy GPU resampling pipeline that
  reopens [ADR-0048](0048-gpu-resampling-execution-policy.md), eliminating
  host↔device pixel copies end to end.
- Ferrisma's scope expands from still images to animated AVIF, multi-frame
  image sequences, or video transcoding where hardware codecs amortize setup
  and surface residency across many frames.
- A native Linux x86-64 three-column refresh exposes a structural
  software-codec ceiling (`> 2.0×` slower than stock C) that cannot be closed
  with Rust SIMD intrinsics under
  [ADR-0044](0044-no-assembly-acceleration-through-rust-intrinsics.md).

## Amendment log

- 2026-12-09 — Initial accepted record resolving issue #35 ([M2-8]): defer
  Apple VideoToolbox and Linux VA-API hardware codec adapters as out of scope
  for M2 and v1.0 based on measured software codec performance
  ([v1.0-three-column-2026-12-08.md](../benchmarks/v1.0-three-column-2026-12-08.md),
  [v1.0-decoders-2026-11-22.md](../benchmarks/v1.0-decoders-2026-11-22.md),
  [jpeg-parallel-decode-2026-12-08.md](../benchmarks/jpeg-parallel-decode-2026-12-08.md),
  PR #432 `fe67208b`), hardware feature/determinism/FFI constraints, and the
  CPU-only resampling policy of [ADR-0048](0048-gpu-resampling-execution-policy.md);
  keep workspace software ports as the sole default execution path and define
  quantitative re-evaluation triggers.
