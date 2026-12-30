# Codec architecture and backend selection

*This page summarizes the architectural trade-offs and recorded evidence behind Ferrisma's codec choices, zero-assembly rule, and CPU-first execution model. Each decision is owned by its living ADR and backed by dated benchmark and conformance records.*

Ferrisma targets **still-image transcoding**: reading JPEG, PNG, WebP, JPEG XL, and AVIF, transforming pixels in linear light under an explicit memory budget, and writing WebP, AVIF, PNG, opt-in JPEG, or experimental JPEG XL. Every backend and execution-model choice follows one principle—prefer a single owned, verifiable Rust port per role over optional multi-backend matrices, inline assembly, or unmeasured hardware offload.

## 1. Codec selection and single-backend focus

Under [ADR-0025](adr/0025-codec-selection-reference-conformance-and-image-scope.md), every format pairs **one owned decoder** and, where output is supported, **one owned encoder** (with `libaom` retained as a selectable AV1 reference cross-check alongside the default `dav1d` decoder, and opt-in still JPEG output provided by the clean-room Ferrisma-owned `ferrisma-jpeg-enc` crate under [ADR-0053](adr/0053-jpeg-output-and-ferrisma-jpeg-enc.md)). Each adopted codec follows the **origin rule**: it is either a port of the format's reference implementation or, for decoders only, verified against the format's conformance suite (with scoped first-party exceptions recorded in [ADR-0050](adr/0050-png-codec-and-input-output.md) and [ADR-0053](adr/0053-jpeg-output-and-ferrisma-jpeg-enc.md)).

| Format | Owned port (pinned upstream) | Pipeline role | Primary correctness basis |
| --- | --- | --- | --- |
| **JPEG** | [libjpeg-turbo-rs](../codecs/libjpeg-turbo-rs/README.md) (`libjpeg-turbo 3.2.1`) + `ferrisma-jpeg-enc` ([ADR-0053](adr/0053-jpeg-output-and-ferrisma-jpeg-enc.md)) | Read (with opt-in scaled IDCT shrink-on-load, [ADR-0023](adr/0023-decode-side-work-and-scaling-policy.md)) and opt-in still write (`jpeg-write`, Baseline `SOF0` default or Progressive `SOF2`, 8-bit SDR RGB, alpha refused) | Reference-descended C oracle parity + ISO/IEC 10918-2 validation (read); exact ITU-T.81 `f64` DCT checks, scalar/SIMD bit-identity, and `libjpeg-turbo` round-trip verification (write) |
| **WebP** | [libwebp-rs](../codecs/libwebp-rs/README.md) (`libwebp 1.6.0`) + `ferrisma-sharpyuv` ([ADR-0033](adr/0033-shared-sharpyuv-conversion-core.md)) | Read and write still WebP ([ADR-0029](adr/0029-webp-still-input.md), [ADR-0030](adr/0030-still-webp-output-and-format-neutral-encoder-result.md)) | Reference C oracle parity (scalar + NEON / SSE2 / SSE4.1 / AVX2) |
| **JPEG XL** | [libjxl-rs](../codecs/libjxl-rs/README.md) (`libjxl a16d32d0`) | Sole runtime reader ([ADR-0032](adr/0032-jpeg-xl-workspace-decoder-input.md)) and experimental writer ([ADR-0039](adr/0039-jpeg-xl-output-through-the-workspace-encoder.md)) | Reference C++ oracle parity + JPEG XL conformance suite |
| **AVIF** | [libavif-rs](../codecs/libavif-rs/README.md) (`libavif 1.4.2`, `dav1d 1.5.4`, `libaom 3.15.2`) + `ferrisma-sharpyuv` | Default `dav1d` decoder ([ADR-0031](adr/0031-workspace-libavif-input-experiment.md)); sole `libaom` encoder ([ADR-0037](adr/0037-selectable-workspace-avif-encoder.md)) and selectable reference decoder | Argon v2.1.1 default set (`2,763/2,763` streams, [record](benchmarks/v1.0-argon-dav1d-2026-11-23.md)) + C `dav1d`/`libaom`/`libavif` oracles |

Interim third-party runtime backends (`zune-jpeg`, `jxl-oxide`, `rav1e`) were retired once the owned ports satisfied the owner's v1.0 direction ([ADR-0041](adr/0041-v1-quality-gate-equivalence-with-the-ported-original.md) D1, [ADR-0032](adr/0032-jpeg-xl-workspace-decoder-input.md), [ADR-0037](adr/0037-selectable-workspace-avif-encoder.md)); `jxl-oxide` remains test-only as an independent cross-check.

### Why optional `libavif` backends are out of scope

Upstream `libavif` supports several optional C/C++ codec and helper libraries. Adding a second backend per role multiplies build, SIMD, conformance, security, and upstream maintenance cost, so Ferrisma evaluated and deliberately declined five optional backends ([ADR-0025](adr/0025-codec-selection-reference-conformance-and-image-scope.md), decision 8):

| Candidate | Why it is out of scope | Follow-up / re-evaluation trigger |
| --- | --- | --- |
| **SVT-AV1** | `ferrisma-libaom` already runs at `0.85×–0.90×` of single-threaded C `libaom 3.15.2` ([three-column record](benchmarks/v1.0-three-column-2026-12-30.md)). SVT-AV1 is video-oriented (4:2:0 focus), carries a large assembly surface incompatible with [ADR-0044](adr/0044-no-assembly-acceleration-through-rust-intrinsics.md), and duplicates an owned AV1 encoder. | Only if SVT-AV1 shows a clear still-image 4:4:4 / 10-bit win that `ferrisma-libaom` cannot close. |
| **libgav1** | `ferrisma-dav1d` is already the default AV1 decoder with Argon v2.1.1 default-set conformance (`2,763/2,763` streams, excluding large-scale-tile, stress, and error streams; [record](benchmarks/v1.0-argon-dav1d-2026-11-23.md)), running `1.09×–1.55×` faster single-threaded than the `libaom` port ([three-column record](benchmarks/v1.0-three-column-2026-12-30.md)) at about half its peak RSS (`< 0.5×` at 12 MP 8-bit 4:2:0; `~51%–52%` at 12–24 MP 10-bit 4:4:4; [decoder record](benchmarks/v1.0-decoders-2026-11-22.md)), while `libaom` stays selectable as reference cross-check. | Only if `dav1d` hits an unfixable security or conformance defect. |
| **libyuv** | Assembly-heavy helper incompatible with [ADR-0044](adr/0044-no-assembly-acceleration-through-rust-intrinsics.md) that duplicates work already covered by safe `ferrisma-sharpyuv` (`#![forbid(unsafe_code)]`, bit-identical to C SharpYUV 0.4.2; [evaluation](benchmarks/avif-simd-and-crate-evaluation-2026-12-09.md)), targeted bit-identical NEON/AVX2 `RGB->YUV` kernels in `ferrisma-kernels` (`2.48×–12.25×` faster than `libavif`'s scalar path; [benchmark record](benchmarks/libavif-rgb-yuv-2026-12-19.md)), `libavif`'s existing `YUV->RGB` LUT fast paths, and the opt-in native planar AVIF YUV pipeline ([ADR-0046](adr/0046-chroma-aware-native-avif-yuv-pipeline.md)). | Follow-up completed: `libavif` RGB↔YUV was profiled and targeted NEON/AVX2 `RGB->YUV` kernels were added to `ferrisma-kernels` ([benchmark record](benchmarks/libavif-rgb-yuv-2026-12-19.md)); [ADR-0025](adr/0025-codec-selection-reference-conformance-and-image-scope.md) records no `libyuv` re-evaluation trigger. |
| **AVM / AV2** | Pre-deployment research codec with no production still-image AVIF ecosystem; upstream AVM v1.0.0 also pulls TensorFlow Lite (Apache-2.0) and Eigen (**MPL-2.0**) in ML experiment configurations ([native licenses](../codecs/libavif-rs/docs/NATIVE-LICENSES.md)). | Once AV2 and an AV2-in-AVIF container profile stabilize with broad decoder adoption and a clean permissively licensed reference. |
| **libvmaf** | Video quality metric outside Ferrisma's still-image scope (`CONFIG_TUNE_VMAF=0`). Ferrisma calibrates still-image recipes on SSIMULACRA 2 ([ADR-0045](adr/0045-recipe-api.md)). | Only if Ferrisma expands to video transcoding. |

## 2. Equivalence gate and zero assembly

### Bit-identical C/C++ oracle verification (ADR-0041)

[ADR-0041](adr/0041-v1-quality-gate-equivalence-with-the-ported-original.md) defines one release bar for v1.0 across all four ports and both primary architectures (AArch64 and x86-64):

- **Build against build:** a port's scalar path must produce output **bit-identical** to the pinned original built without SIMD, and each SIMD path in v1.0 scope must produce output **bit-identical** to the original's SIMD build at the same level—**NEON** on AArch64, and **AVX2** plus the lower x86 levels (`SSE2`, `SSSE3`, `SSE4.1`) the original selects on x86-64.
- **Floating-point rule:** finite values, infinities, and signed zeros (`+0` vs `−0`) must match bit for bit; NaN must meet NaN, while NaN payload bits are exempt except on copy-only paths.
- **Bounded v1.0 SIMD scope:** AVX-512, SVE/SVE2, and NEON DotProd/I8MM remain off by default in v1.0 so ports and reference builds compare identical instruction-set levels.
- **Performance is reported, not gated:** every port is timed against its original in three columns (scalar 1T, SIMD 1T, SIMD all-threads) on the same machine, never blocking correctness or inviting silent drift.

See the [quality gate guide](quality-gate.md) for current per-port status and commands, and the [supported matrix](supported-matrix.md#simd-instruction-set-levels-v10) for target-level details.

### Rust `core::arch` intrinsics only—no assembly (ADR-0044)

[ADR-0044](adr/0044-no-assembly-acceleration-through-rust-intrinsics.md) bans assembly across the workspace:

- **No inline, global, or linked assembly:** no `asm!`, `global_asm!`, `naked_asm!`, `#[naked]`, NASM, GAS, or `.S`/`.asm` sources exist outside `codecs/*/upstream/` reference snapshots, and no crate links an original's assembly objects (unlike approaches such as linking `dav1d` assembly directly).
- **Mechanical CI enforcement:** `cargo xtask assembly` runs on every change against an empty allowlist (`tools/xtask/assembly-allowlist.txt`) and fails immediately if any assembly site, assembly source, or `cc::` / NASM build invocation reappears.
- **Bounded `unsafe` through `core::arch`:** the root `ferrisma` engine crate keeps `#![forbid(unsafe_code)]`; SIMD acceleration lives in `ferrisma-kernels` ([ADR-0020](adr/0020-kernel-crate-and-isa-dispatch.md)) and codec port SIMD modules using `core::arch` / `std::arch` intrinsics with narrowly scoped, documented `unsafe` boundaries ([unsafe review](unsafe-review.md)).
- **Scalar until proven:** kernels that exist only as assembly in an original run on the translated scalar path until rebuilt with Rust intrinsics and proven bit-identical against the original's SIMD build—as done for `libjpeg-turbo-rs` x86-64 and `dav1d` NEON/x86-64. Where an original's x86 SIMD build uses a vendor-dependent instruction such as `rcpps` (`_mm256_rcp_ps` in `libjxl` AVX2), the port executes the same instruction so same-host parity holds.

## 3. Execution model: CPU-first resampling and software codecs

### CPU-first streaming resampling vs GPU offload (ADR-0048)

[ADR-0006](adr/0006-cpu-first-gpu-capable-execution.md) required end-to-end evidence—including upload, submission, synchronization, and readback—before adopting GPU execution. [ADR-0048](adr/0048-gpu-resampling-execution-policy.md) evaluated a bounded `wgpu 31.0.1` (Metal) compute pipeline ([`experiments/gpu-resample/`](../experiments/gpu-resample/README.md)) against `ferrisma-kernels` NEON and Ferrisma's parallel streaming row executor on an Apple M1 Ultra (20 logical CPUs, 64 GiB unified memory, `800 GB/s`; [benchmark record](benchmarks/gpu-resampling-experiment-2026-12-08.md)):

- **Host↔device transfer dominates single-target jobs:** CPU NEON beat GPU on every tested geometry (`1 MP`, `12 MP`, `42 MP`), including `7.83 ms` (CPU 20T) vs `11.09 ms` warm / `18.00 ms` fresh (GPU `f32`) on `12 MP → 1600×1200`, and `15.00 ms` vs `38.14 ms` warm / `55.77 ms` fresh on `42 MP → 1600×1067`. On 12–42 MP inputs, hardware Metal timestamps showed short shader compute times (`2.31–9.60 ms`; `0.22 ms` at 1 MP), but `write_buffer` upload (`7.11–25.73 ms`; `0.78 ms` at 1 MP) plus sync/readback erased all compute gains. Discrete PCIe GPUs and shared-DDR integrated GPUs face strictly tighter transfer ceilings than M1 Ultra unified memory.
- **Small multi-target gain, higher memory footprint, and heavy dependencies:** a warm 4-target fan-out saved `6.4–9.6 ms` (`< 2.5%` of a `413–510 ms` multi-format recipe), holding `208.5 MiB` (12 MP) and `565.1 MiB` (42 MP) in GPU buffers. On single-target 42 MP jobs, GPU `f32` required `303.8–547.1 MiB` of device/staging buffers (`464.6–708.0 MiB` peak including `StagingBelt` upload copies)—`2.1×–2.6×` higher than Ferrisma 20T `peak_managed_bytes` (`207.5–267.9 MiB`)—while adding `5.1–153.2 ms` cold shader initialization and **114 locked transitive crates** (`wgpu`, Naga, OS graphics HALs).
- **`f16` intermediates failed precision bounds:** switching GPU storage to `f16` broke [ADR-0021](adr/0021-working-precision-policy.md) (`98.18%–99.36%` exact RGB, `4.50e-4` linear error) while changing end-to-end latency by `<= 5%`.

**Policy:** Ferrisma stays **CPU-only** for still-image resampling and keeps `wgpu` out of the root workspace. Under [ADR-0048's review triggers](adr/0048-gpu-resampling-execution-policy.md#review-when), GPU offload is reconsidered only if a GPU-resident pipeline enters scope, compute-heavy per-pixel stages exceed transfer cost by `>= 5×`, `wgpu` gains zero-copy unified-memory mapping with `>= 1.5×` end-to-end gain, or measurements on an Intel/AMD integrated GPU or discrete PCIe GPU clear the `>= 1.5×` end-to-end break-even policy.

### Software ports vs hardware codec adapters (ADR-0049)

[ADR-0049](adr/0049-hardware-codec-adapters-policy.md) evaluated optional Apple VideoToolbox and Linux VA-API adapters and deferred both:

- **Measured software-port timings against stock C:** across all 110 single-threaded cells on five machines in the [2026-12-30 three-column record](benchmarks/v1.0-three-column-2026-12-30.md) (measured as **port time divided by single-threaded SIMD reference time**; below `1.0×` the port is faster, above `1.0×` slower), Ferrisma's zero-assembly ports span **`0.59×–1.38×`** (`102` of `110` cells `<= 1.25×`, `60` of `110` `<= 1.00×`), including JPEG decode at `0.82×–0.95×` of C `libjpeg-turbo` and 12 MP 10-bit 4:4:4 `q75` `speed=6` AVIF encode at `0.85×–0.90×` across all five hosted platforms.
- **Format and platform gaps:** Apple VideoToolbox offers **no** hardware AV1 encoder on any Apple Silicon generation and restricts AV1 decode to M3+; neither VideoToolbox nor VA-API supports JPEG XL or WebP; and Linux VA-API requires `/dev/dri/renderD*`, `libva`, and vendor drivers that do not exist on standard headless CPU servers (AWS Graviton, cloud x86-64 VMs, standard CI containers).
- **Determinism, residency, and safety:** hardware video encoders vary in quantization and output bytes across GPU generations, firmware, and drivers—conflicting with [ADR-0041](adr/0041-v1-quality-gate-equivalence-with-the-ported-original.md) and [ADR-0043](adr/0043-formats-behave-alike.md). Because resampling stays on the CPU ([ADR-0048](adr/0048-gpu-resampling-execution-policy.md)), surface readback and upload copies would offset decode/encode offload while exposing unpinned host C/Objective-C driver FFI directly to untrusted bitstreams.

**Policy:** Ferrisma ships software codec ports exclusively and keeps host media-framework FFI out of the workspace. Specialized GPU deployments can still plug in an out-of-tree experimental encoder through `EncoderBackend` / `RowEncoder` ([ADR-0024](adr/0024-pluggable-encoders-and-libavif-rs-backend.md)).

## 4. Living ADRs and evidence records

| Topic | Living ADR | Underlying evidence |
| --- | --- | --- |
| Codec selection & declined `libavif` backends | [ADR-0025](adr/0025-codec-selection-reference-conformance-and-image-scope.md), [ADR-0031](adr/0031-workspace-libavif-input-experiment.md), [ADR-0037](adr/0037-selectable-workspace-avif-encoder.md) | [Three-column record (2026-12-30)](benchmarks/v1.0-three-column-2026-12-30.md), [AVIF decoders (2026-11-22)](benchmarks/v1.0-decoders-2026-11-22.md), [Argon `dav1d` conformance](benchmarks/v1.0-argon-dav1d-2026-11-23.md), [AVIF RGB↔YUV SIMD (2026-12-19)](benchmarks/libavif-rgb-yuv-2026-12-19.md), [AVIF `libaom` throughput (2026-12-19)](benchmarks/avif-libaom-throughput-2026-12-19.md) |
| Equivalence gate & SIMD scope | [ADR-0041](adr/0041-v1-quality-gate-equivalence-with-the-ported-original.md) | [Quality gate guide](quality-gate.md), [supported matrix](supported-matrix.md) |
| Zero assembly & Rust intrinsics | [ADR-0044](adr/0044-no-assembly-acceleration-through-rust-intrinsics.md), [ADR-0020](adr/0020-kernel-crate-and-isa-dispatch.md) | [Unsafe boundary review](unsafe-review.md), `cargo xtask assembly` |
| CPU-first resampling vs GPU offload | [ADR-0048](adr/0048-gpu-resampling-execution-policy.md) | [GPU resampling experiment (2026-12-08)](benchmarks/gpu-resampling-experiment-2026-12-08.md), [`experiments/gpu-resample/`](../experiments/gpu-resample/README.md) |
| Software ports vs hardware codecs | [ADR-0049](adr/0049-hardware-codec-adapters-policy.md) | [Three-column record (2026-12-30)](benchmarks/v1.0-three-column-2026-12-30.md), [parallel JPEG decode (2026-12-08)](benchmarks/jpeg-parallel-decode-2026-12-08.md) |
