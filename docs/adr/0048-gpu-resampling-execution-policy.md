# ADR-0048: GPU resampling execution policy (defer GPU backend; stay CPU-first)

- **Status:** Accepted
- **Date:** 2026-12-08
- **Last reviewed:** 2026-12-18
- **Supersedes:** None (fulfills the post-v1.0 GPU evaluation deferred by [ADR-0006](0006-cpu-first-gpu-capable-execution.md) and [ADR-0021](0021-working-precision-policy.md))
- **Related:** [0004](0004-buffer-ownership-and-budget.md), [0006](0006-cpu-first-gpu-capable-execution.md), [0007](0007-correctness-and-performance-evidence.md), [0014](0014-linear-srgb-straight-alpha.md), [0020](0020-kernel-crate-and-isa-dispatch.md), [0021](0021-working-precision-policy.md), [0022](0022-parallel-row-pipeline-and-engine.md), [0045](0045-recipe-api.md), [0049](0049-hardware-codec-adapters-policy.md), [GPU resampling benchmark record](../benchmarks/gpu-resampling-experiment-2026-12-08.md), [`experiments/gpu-resample/`](../../experiments/gpu-resample/README.md), issue #63, issue #442

## Context

[ADR-0006](0006-cpu-first-gpu-capable-execution.md) established a CPU-first
execution model and deferred GPU acceleration to a bounded post-v1.0
experiment: GPU execution may be adopted only when end-to-end measurements
including upload, submission, synchronization, and readback show a durable win
over Ferrisma's CPU path. [ADR-0021](0021-working-precision-policy.md) further
required that any GPU path using `f16` intermediate storage establish its own
measured error bound against the `f64` oracle.

Issue #63 asks for:

1. One bounded `wgpu` compute pipeline implementing the exact Ferrisma SDR
   RGBA8 row contract (sRGB LUT transfer decode → straight-alpha premultiply →
   separable `f32` Lanczos3/Area/Catmull-Rom resample without intermediate
   clamping → unpremultiply with canonical transparent black → exact sRGB8
   quantization).
2. Explicit CPU vs GPU correctness metrics (`max_abs_f32`, `max_u8_err`, RMSE,
   identical pixel share) and an `f16` intermediate precision decision under
   ADR-0021.
3. End-to-end and per-stage timing and memory measurements across realistic
   sizes (1 MP, 12 MP, 42 MP) and multi-target batches.
4. An evidence-based **keep / drop / defer** decision and planner cost policy.

As [ADR-0006](0006-cpu-first-gpu-capable-execution.md) and issue #63 state
explicitly: *"A measured decision not to adopt GPU execution is a valid
outcome. The CPU path remains usable independently."*

### Verified evidence (Apple M1 Ultra, Metal, 2026-12-08)

The standalone excluded experiment in
[`experiments/gpu-resample/`](../../experiments/gpu-resample/README.md)
(recorded in full in
[the benchmark report](../benchmarks/gpu-resampling-experiment-2026-12-08.md))
measured `wgpu 31.0.1` (Metal) against `ferrisma-kernels` NEON and Ferrisma's
production `pipeline::transcode_with` executor on an Apple M1 Ultra (20 logical
CPUs, 64 GiB unified memory, `800 GB/s`):

- **Single-target latency (Lanczos3, RGBA8):** CPU NEON beats GPU on **every**
  tested geometry (`1 MP`, `12 MP`, `42 MP → 1600×1067`, `42 MP → 3840×2561`):
  - `12 MP → 1600×1200`: Ferrisma 20T **7.83 ms** vs GPU `f32` **11.09 ms**
    warm / **18.00 ms** fresh (**0.71× / 0.44×**).
  - `42 MP → 1600×1067`: Ferrisma 20T **15.00 ms** vs GPU `f32` **38.14 ms**
    warm / **55.77 ms** fresh (**0.39× / 0.27×**).
  - `42 MP → 3840×2561`: Ferrisma 20T **22.53 ms** vs GPU `f32` **39.53 ms**
    warm / **72.86 ms** fresh (**0.57× / 0.31×**).
- **Per-stage bottleneck:** hardware Metal timestamp queries confirm the shader
  compute itself is fast (`2.31 ms` at 12 MP, `7.29–9.60 ms` at 42 MP), but
  `wgpu::Queue::write_buffer` upload (`7.11 ms` at 12 MP, `24.64–25.73 ms` at
  42 MP) plus sync/readback (`3.89 ms` / `13.48–14.02 ms` warm; `10.28 ms` /
  `30.27–46.99 ms` fresh) erases all compute gains.
- **Cold initialization:** `5.13 ms` p50 / `153.21 ms` p95 (first Metal shader
  compilation), disqualifying one-shot CLI usage.
- **Multi-target batch (1 upload → 4 target sizes):** GPU `f32` warm reaches
  **1.42×** over CPU 20T on 12 MP (`22.65` vs `32.20 ms`, saving `9.55 ms`)
  and **1.09×** on 42 MP (`73.06` vs `79.46 ms`, saving `6.40 ms`). Across a
  full multi-format recipe (`413–510 ms` including decode and AVIF/WebP/JXL
  encode), `6–10 ms` is `< 2.5%` of total wall time.
- **Multi-image throughput (`Engine::transcode_batch`):** 20 CPU cores running
  1T/image achieve `2.85 ms/image` (`351 resizes/s`) on 12 MP and
  `6.25 ms/image` (`160 resizes/s`) on `42 MP → 1600×1067`, outperforming a
  single GPU capped by upload bandwidth (`7.11 ms/image` / `24.64 ms/image`).
- **Memory footprint:** GPU `f32` requires `303.8–547.1 MiB` of device/staging
  buffers at 42 MP (`464.6–708.0 MiB` peak including `StagingBelt` upload copy)
  — **2.1×–2.6×** higher than Ferrisma 20T `peak_managed_bytes` (`207.5–267.9
  MiB`, which includes both decoded input and output frames) — and exceeds
  default WebGPU `128 MiB` storage-buffer binding limits.
- **Dependency weight:** pulling `wgpu 31.0.1` adds **114 locked transitive
  packages** (including OS graphics frameworks, Naga shader compiler, Vulkan/DX12/Metal
  HAL layers) to a crate that currently has one unconditional dependency
  (`ferrisma-kernels`) and `#![forbid(unsafe_code)]`.
- **Precision (`f32` vs `f16`):** GPU `f32` satisfies ADR-0021 cleanly
  (`max_u8_err <= 1`, `max_abs_f32 <= 3.6e-7`, `99.9995%–100.000%` identical
  pixels on 12–42 MP, `0` transparent-black violations). GPU `f16` intermediate
  storage **fails ADR-0021** (`max_abs_f32 = 4.50e-4`, photo exact RGB
  `99.30%–99.36% < 99.9%`, checkerboard `98.18% < 99.5%`, low-alpha
  `98.73% < 99.5%`) while yielding only `-3%` to `+5%` end-to-end timing
  change.

### Unmeasured hardware classes (scope note)

Only Apple M1 Ultra unified memory (Metal) was measured locally. Because a
discrete PCIe GPU incurs physical PCIe DMA (`~12–25 GB/s` sustained) on top of
host staging copies, its upload and readback latency is strictly worse than
Apple unified memory (`~800 GB/s`) for host-decoded images; integrated Intel/AMD
GPUs (`~40–100 GB/s` shared DDR) face the same transfer ceiling against AVX2 CPU
kernels. By owner decision on 2026-12-18 (closing `#442` as `wontfix`), the
Apple M1 Ultra unified-memory upper bound is sufficient to hold this CPU-first
policy without requiring additional PCIe or iGPU benchmark runs.
[`experiments/gpu-resample/`](../../experiments/gpu-resample/README.md) remains
in the repository as a reproducible harness if any zero-copy or high-arithmetic
review trigger below fires.

## Decision

1. **Defer GPU resampling (do not adopt a GPU backend in the `ferrisma` engine).**
   Ferrisma remains **CPU-only** for still-image resampling, keeping the
   streaming row pipeline (`ferrisma-kernels` NEON/AVX2 + ADR-0022 parallel row
   executor) as the sole production executor.
2. **Keep `wgpu` out of the root workspace.** Neither `wgpu` nor any graphics
   API crate is added to root `Cargo.toml`, root `Cargo.lock`, public feature
   flags, or the root license inventory. The bounded experiment remains
   isolated in [`experiments/gpu-resample/`](../../experiments/gpu-resample/) as
   reproducible evidence and a harness for future integrated/discrete GPU
   measurements.
3. **Reject `f16` intermediate storage under ADR-0021.** If a future GPU path
   is ever reopened, its linear-light working intermediate must remain `f32`
   (or a higher-precision representation proven against the `f64` oracle);
   IEEE-754 `f16` fails ADR-0021 Rules B, C, and C' on SDR sRGB and straight
   alpha without delivering a meaningful end-to-end speedup.
4. **Planner cost policy and analytical break-even threshold.** The planner
   adds **no runtime GPU dispatch branch** today because host-decoded still
   images do not reach break-even. For future evaluation, GPU offload for an
   `N`-target resize job from one source frame of size `S_bytes` only breaks
   even against Ferrisma's parallel CPU executor when:

   ```text
   T_init_amortized + T_upload(S_bytes) + sum_i (T_kernel_i + T_readback_i) + T_sync
       <  (1 / 1.5) * sum_i T_cpu_parallel_i
   ```

   requiring a >= 1.5× end-to-end wall-time margin to justify the `2.1×–2.6×`
   memory amplification, driver-variance risk, and graphics dependency graph.
   On Apple M1 Ultra unified memory, `T_upload(S_bytes) ≈ 0.16 ms/MiB` already
   exceeds `T_cpu_parallel_1` for `N = 1`, so **break-even is impossible for
   single-target host-decoded images** and requires **either**:
   - **Zero-copy GPU residency** (`T_upload ≈ 0` and `T_readback ≈ 0`, e.g.,
     hardware-decoded GPU textures consumed directly by a GPU encoder or
     compositor), **or**
   - **High fan-out (`N >= 6–8` distinct target geometries)** from a single
     large (`>= 12 MP`) source on a long-lived warm device where resize (rather
     than codec decode/encode) dominates end-to-end wall time.

## Consequences

+ **Zero complexity and dependency bloat in `ferrisma`:** root `Cargo.lock`,
  MSRV 1.99, `#![forbid(unsafe_code)]`, deterministic cross-platform CI, and
  the license audit remain completely unaffected.
+ **Memory efficiency preserved:** Ferrisma keeps its bounded streaming row
  ring (`~1.3 MiB` 1T / `~69 MiB` 20T transform working set at 42 MP) instead of
  materializing `304–708 MiB` of full-frame GPU storage and staging buffers.
+ **Honest architectural alignment:** [ADR-0006](0006-cpu-first-gpu-capable-execution.md)'s
  requirement to prove end-to-end benefit before adopting GPU execution is
  fulfilled with reproducible measurements rather than speculation.
+ **Reproducible reference harness preserved:** [`experiments/gpu-resample/`](../../experiments/gpu-resample/)
  remains available to run unchanged on Linux Vulkan or Windows DX12 hosts if a
  review trigger below fires.
- **No GPU acceleration for extreme single-source multi-target or GPU-resident
  pipelines** unless one of the review triggers below fires.

## Alternatives considered

- **Adopt an opt-in `gpu-wgpu` Cargo feature with a runtime planner threshold.**
  Rejected: even in the single best measured case (`12mp_4targets`, warm
  pre-allocated buffers, unified memory), GPU saves only `9.55 ms` (`< 2.3%` of
  a multi-format recipe's wall time) while adding 114 crates, Metal/Vulkan/DX12
  driver-bug surface, `5–153 ms` cold init, and `2.1×–2.6×` peak memory.
- **Use `f16` intermediate storage to cut GPU memory and bandwidth.** Rejected
  by measurement: fails ADR-0021 Rules B, C, and C' (`98.18%–99.36%` exact RGB,
  `4.50e-4` linear error) while changing end-to-end latency by `<= 5%`.
- **Use tiled GPU execution to stay under default 128 MiB storage-buffer limits.**
  Not pursued: tiling reduces intermediate VRAM but does not eliminate
  `src_rgba` upload (`160.9 MiB` at 42 MP) or per-tile synchronization/halo
  overhead, which is already slower than CPU NEON.
- **Use platform-specific zero-copy Metal (`MTLResourceStorageModeShared`)
  instead of `wgpu`.** Deferred: eliminating `wgpu::Queue::write_buffer`'s
  staging copy on Apple Silicon could recover `~15–25 ms` on 42 MP, bringing
  single-target warm GPU (`~10–15 ms` kernel+sync) close to Ferrisma 20T
  (`15–22.5 ms`), but it is Apple-only, requires `unsafe` Objective-C/Metal FFI,
  still leaves GPU slower than 20-core CPU on decode+encode-bound pipelines,
  and violates the cross-platform `wgpu` premise of issue #63.

## Validation

- **Existing evidence:**
  - [`experiments/gpu-resample/`](../../experiments/gpu-resample/README.md):
    5 unit/correctness tests pass in `--release` on Apple M1 Ultra, proving
    100% bit-identity between the standalone CPU NEON reference and
    `ferrisma::pipeline::transcode_with`, ADR-0021 compliance for GPU `f32`
    across `Lanczos3`, `Area`, `CatmullRom`, `dark_noise`, `alpha_noise`, and
    `checkerboard`, bit-identity between single and 4-target GPU batch outputs,
    and measurable `f16` quantization loss.
  - Full p50/p95 timing, hardware GPU timestamp, memory footprint, and
    correctness tables recorded in
    [`docs/benchmarks/gpu-resampling-experiment-2026-12-08.md`](../benchmarks/gpu-resampling-experiment-2026-12-08.md).
- **Optional additional hardware runs:** Not gated (`#442` closed as `wontfix`
  on 2026-12-18). If a future contributor runs `experiments/gpu-resample` on an
  Intel/AMD integrated GPU or discrete PCIe GPU and observes a workload clearing
  the 1.5× end-to-end break-even policy, revisit this ADR.

## Review when

- A GPU-resident pipeline enters Ferrisma's scope (hardware video/image decode
  outputting GPU textures directly into GPU resampling and GPU encoding or
  display, eliminating host upload and readback; see [ADR-0049](0049-hardware-codec-adapters-policy.md)).
- Ferrisma adds compute-heavy per-pixel GPU-friendly stages (such as large 2D
  non-separable convolutions, neural super-resolution, or multi-pass HDR
  local tone mapping) where GPU arithmetic exceeds transfer cost by >= 5×.
- `wgpu` gains safe, zero-copy unified-memory buffer mapping on Apple Silicon /
  APUs that eliminates `StagingBelt` upload copies, **and** end-to-end
  measurements including codec decode/encode show >= 1.5× wall-time improvement
  within Ferrisma's memory budget.
- Measurements on an Intel/AMD integrated GPU or discrete PCIe GPU show a
  workload class that clears the 1.5× end-to-end break-even policy.

## Amendment log

- 2026-12-08 — Initial accepted record based on Apple M1 Ultra (`wgpu 31.0.1` / Metal) experiment (`experiments/gpu-resample/`) and benchmark report (`docs/benchmarks/gpu-resampling-experiment-2026-12-08.md`); decision: defer GPU resampling, keep CPU-first streaming execution, reject `f16` intermediate storage under ADR-0021, and record integrated/discrete GPU runs as open validation items under issue #63.
- 2026-12-18 — Closed optional Intel/AMD iGPU and discrete PCIe GPU benchmark follow-up (`#442`) as `wontfix`; Apple M1 Ultra unified-memory bounds suffice to hold the CPU-first policy while retaining `experiments/gpu-resample/` and the zero-copy / ADR-0049 review triggers.
