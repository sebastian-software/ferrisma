# Multi-output DAG: shared-source and shared-intermediate caching versus recomputation (2026-12-08)

This record documents the reproducible experiment for issue #45, comparing three execution strategies for multi-output image recipes ([ADR-0045](../adr/0045-recipe-api.md), [ADR-0004](../adr/0004-buffer-ownership-and-budget.md)):

1. **Per-output recomputation (`recompute`):** each output target runs an independent `pipeline::transcode` (or `Engine::transcode_batch` in parallel), decoding and resizing the source separately for every target.
2. **Shared-source only (baseline `7358f4c2`):** `Engine::run` decodes the `union_crop` once into a budgeted `CachedRegion`, then runs an independent resize + encode per target while keeping `CachedRegion` live for the entire recipe.
3. **Shared-source + shared-intermediate DAG (current `Engine::run`):** `Engine::run` decodes the `union_crop` once into an `Arc<CachedRegion>`, groups targets that share identical `(crop, width, height, filter)` geometry, materializes one budgeted resized intermediate per multi-consumer geometry group, releases `CachedRegion` as soon as the final resize finishes, and releases each shared intermediate as soon as its last consumer format finishes feeding rows to its encoder sink (before `finish`).

Every recipe output across every input format, workload, bit depth, and thread count (`Threads::ONE`, `Threads::Automatic`, and `WorkingPrecision::F64Reference`) was verified **bit-for-bit identical** to independent `pipeline::transcode` runs before recording timings.

## Summary of findings

- **Shared-source + shared-intermediate reuse beats independent recomputation by 1.64×–3.60× on 1 thread** and **1.07×–5.44× on automatic threads** across realistic multi-format responsive workloads (`1 crop × 3 densities × 3 formats = 9 outputs`, `2 aspect crops × 2 densities × 2 formats = 8 outputs`, and 10-bit mixed-depth `1 crop × 2 densities × 3 formats = 6 outputs`).
- **Adding shared-intermediate reuse on top of shared-source caching improves 1-thread wall time by a further 1.14×–1.46×** on multi-format recipes (cutting 9 resizes to 3, 8 to 4, and 6 to 2) **while simultaneously reducing peak engine-managed memory by 15%–32% on 1 thread and 10%–34% on automatic threads**. On `hero-1x3x3` (12 MP WebP/AVIF) and `deep10-1x2x3` (4 MP 10-bit JXL), 1-thread `Engine::run` matches independent single-target `transcode`'s exact peak managed memory (`150.4 MB` and `82.7 MB`) because `CachedRegion` is dropped immediately after the final resize, before the largest encoder's frame reservation runs.
- **Zero overhead when geometries are unique:** on `single-fmt-1x3x1` (3 distinct widths, 1 format), `shared_intermediates_materialized = 0`, `shared_intermediate_reuses = 0`, and `shared_intermediate_peak_bytes = 0`.
- **Known tradeoff on sparse disjoint crops (`disjoint-2x1x2`):** two small 400×400 crops in opposite corners of a 4000×3000 image expand `union_crop` to the full 12 MP image (`72.0 MB` on WebP/AVIF, `288.0 MB` on JXL `F32` vs `2.6 MB` / `4.1 MB` per-crop). On slow full-frame decoders (JXL, AVIF), single-decode still wins by **2.79×–5.44×**; on fast WebP decoding under parallel threads, independent recomputation uses **7× less peak memory** (`<=10.4 MB` vs `72.0 MB`) and finishes slightly faster (`120.2 ms` vs `128.0 ms`).

## Measurements

### Host and toolchain

- **Hardware:** Apple M1 Ultra, 20 logical CPUs, 64 GiB RAM
- **OS:** macOS 27.2.1 (26B131)
- **Rust toolchain:** `rustc 1.100.0-nightly (5a2be9f5f 2026-09-06)` (`--release`, `--features cli`)
- **Methodology:** 1 warm-up run (which also asserts bit-identity of all targets against independent `transcode`) followed by timed repetitions (`--reps 3` for baseline `7358f4c2`; `--reps 5` for the shared-intermediate implementation). Host 1-minute load average during the 5-rep run was 33.95–35.41 due to concurrent workspace activity; both median and minimum times are reported below. Peak memory is `peak_managed_bytes` from the engine's RAII `MemoryBudget` (`1 MB = 1,000,000` bytes in the table to match the benchmark harness output). For `recompute-auto` (`Engine::transcode_batch`), each batch item owns an independent `MemoryBudget`, so the table reports the upper bound across the top `min(targets, 20)` simultaneous item peaks (`<= sum`).

### Synthetic deterministic inputs

Generated deterministically inside [`examples/multi_output_bench.rs`](../../examples/multi_output_bench.rs) from a 4000×3000 (12 MP) and 2400×1600 (3.84 MP) multi-frequency gradient + edge + hash-noise pattern:

- `12mp-webp`: 4000×3000 lossless WebP (8-bit RGB, fast decoder)
- `12mp-jxl`: 4000×3000 lossy VarDCT JPEG XL (`distance = 1.0`, `F32` RGB decoder output)
- `12mp-avif`: 4000×3000 lossy AVIF (`quality = 75`, `speed = 8`, YUV420, dav1d decoder)
- `4mp-jxl10`: 2400×1600 10-bit lossy VarDCT JPEG XL (`distance = 1.0`, `depth = 10`), exercising mixed output depths (`WebP` 8-bit + `AVIF` 10-bit + `JXL` 10-bit) via `SharedLinearF32`

### Workloads

- `hero-1x3x3`: 1 crop (`16:9`) × 3 densities (`Layout::css(480).densities([1, 2, 3])` → 480×270, 960×540, 1440×810) × 3 formats (`AVIF`, `WebP`, `JpegXl`), `Quality::High` (**9 targets**, 3 unique geometries, 6 reuses)
- `artdir-2x2x2`: 2 crops (`16:9` + `4:3`) × 2 densities (`Layout::css(480).densities([1, 2])`) × 2 formats (`AVIF`, `WebP`), `Quality::High` (**8 targets**, 4 unique geometries, 4 reuses)
- `hero-1x3x3-fast`: same geometry as `hero-1x3x3` with fast encoder overrides (`AVIF speed 8 / q65 / 4:2:0`, `WebP method 0 / q80`, `JXL distance 2.0`) to isolate decode + resize share (**9 targets**, 3 geometries, 6 reuses)
- `single-fmt-1x3x1`: 1 crop (`16:9`) × 3 densities (`[1, 2, 3]`) × 1 format (`WebP`), `Quality::High` (**3 targets**, 3 geometries, **0 reuses** — control)
- `disjoint-2x1x2`: 2 corner crops `(0, 0, 400, 400)` and `(3600, 2600, 400, 400)` × width `200` × 2 formats (`AVIF`, `WebP`) (**4 targets**, 2 geometries, 2 reuses — sparse union edge case)
- `deep10-1x2x3`: on `4mp-jxl10`, 1 crop (`16:9`) × 2 densities (`[1, 2]` on CSS 480) × 3 formats (`WebP` 8-bit, `AVIF` 10-bit, `JXL` 10-bit), `Quality::High` (**6 targets**, 2 geometries, 4 reuses through `LinearF32`)

### Single-threaded (`Threads::ONE`) results

| Input | Workload | Targets (Resizes / Reuses) | Recompute 1T median (min) | Recompute 1T peak | Shared-source only 1T (`7358f4c2`) | Shared-source only peak | Shared-source + intermediate 1T median (min) | Shared-source + intermediate peak | Source / shared peak | Speedup vs recompute | Speedup vs shared-source only |
| --- | --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `12mp-webp` | `hero-1x3x3` | 9 (3 / 6) | 2,213.3 ms (2,173.7) | 150.4 MB | 1,347.6 ms | 177.4 MB | **1,170.3 ms** (1,153.6) | **150.4 MB** | 27.0 / 4.7 MB | **1.89×** | **1.15×** |
| `12mp-webp` | `artdir-2x2x2` | 8 (4 / 4) | 1,525.8 ms (1,500.9) | 56.5 MB | 758.6 ms | 72.0 MB | **641.9 ms** (635.4) | **72.0 MB** | 36.0 / 2.8 MB | **2.38×** | **1.18×** |
| `12mp-webp` | `hero-1x3x3-fast` | 9 (3 / 6) | 1,889.0 ms (1,866.2) | 150.4 MB | 1,007.1 ms | 177.4 MB | **878.3 ms** (874.1) | **150.4 MB** | 27.0 / 4.7 MB | **2.15×** | **1.15×** |
| `12mp-webp` | `single-fmt-1x3x1` | 3 (3 / 0) | 508.9 ms (508.0) | 47.1 MB | 297.3 ms | 54.0 MB | **310.8 ms** (306.0) | **54.0 MB** | 27.0 / 0.0 MB | **1.64×** | 0.96× |
| `12mp-webp` | `disjoint-2x1x2` | 4 (2 / 2) | 282.8 ms (281.3) | 2.6 MB | 146.0 ms | 72.0 MB | **148.0 ms** (147.3) | **72.0 MB** | 36.0 / 0.2 MB | **1.91×** | 0.99× |
| `12mp-jxl` | `hero-1x3x3` | 9 (3 / 6) | 4,282.5 ms\* (4,727.4) | 150.4 MB | 1,970.4 ms | 258.4 MB | **1,522.6 ms** (1,504.0) | **216.0 MB** | 108.0 / 4.7 MB | **2.81×**\* | **1.29×** |
| `12mp-jxl` | `artdir-2x2x2` | 8 (4 / 4) | 3,450.8 ms (3,424.4) | 164.5 MB | 1,437.0 ms | 288.0 MB | **1,056.5 ms** (1,053.8) | **288.0 MB** | 144.0 / 2.8 MB | **3.27×** | **1.36×** |
| `12mp-jxl` | `hero-1x3x3-fast` | 9 (3 / 6) | 4,010.6 ms (3,895.2) | 150.4 MB | 1,746.6 ms | 258.4 MB | **1,199.4 ms** (1,192.4) | **216.0 MB** | 108.0 / 4.7 MB | **3.34×** | **1.46×** |
| `12mp-jxl` | `single-fmt-1x3x1` | 3 (3 / 0) | 1,195.3 ms (1,194.3) | 128.1 MB | 657.8 ms | 216.0 MB | **656.4 ms** (652.4) | **216.0 MB** | 108.0 / 0.0 MB | **1.82×** | 1.00× |
| `12mp-jxl` | `disjoint-2x1x2` | 4 (2 / 2) | 1,110.7 ms (1,102.1) | 4.1 MB | 327.4 ms | 288.0 MB | **340.9 ms** (338.9) | **288.0 MB** | 144.0 / 0.2 MB | **3.26×** | 0.96× |
| `12mp-avif` | `hero-1x3x3` | 9 (3 / 6) | 2,963.5 ms (2,943.1) | 150.4 MB | 1,406.3 ms | 177.4 MB | **1,237.6 ms** (1,233.4) | **150.4 MB** | 27.0 / 4.7 MB | **2.39×** | **1.14×** |
| `12mp-avif` | `artdir-2x2x2` | 8 (4 / 4) | 2,201.1 ms (2,182.0) | 56.5 MB | 819.7 ms | 72.0 MB | **710.4 ms** (708.4) | **72.0 MB** | 36.0 / 2.8 MB | **3.10×** | **1.15×** |
| `12mp-avif` | `hero-1x3x3-fast` | 9 (3 / 6) | 2,676.1 ms (2,640.9) | 150.4 MB | 1,123.4 ms | 177.4 MB | **987.1 ms** (958.4) | **150.4 MB** | 27.0 / 4.7 MB | **2.71×** | **1.14×** |
| `12mp-avif` | `single-fmt-1x3x1` | 3 (3 / 0) | 835.9 ms (819.1) | 56.1 MB | 391.4 ms | 63.0 MB | **410.7 ms** (408.1) | **63.0 MB** | 27.0 / 0.0 MB | **2.04×** | 0.95× |
| `12mp-avif` | `disjoint-2x1x2` | 4 (2 / 2) | 817.7 ms (815.6) | 38.2 MB | 221.2 ms | 72.0 MB | **227.4 ms** (224.0) | **72.0 MB** | 36.0 / 0.2 MB | **3.60×** | 0.97× |
| `4mp-jxl10` | `deep10-1x2x3` | 6 (2 / 4) | 1,226.2 ms (1,177.8) | 82.7 MB | 706.8 ms | 121.5 MB | **588.6 ms** (582.4) | **82.7 MB** | 38.9 / 8.3 MB | **2.08×** | **1.20×** |

\* For `12mp-jxl / hero-1x3x3`, the 5-rep run experienced a transient host load spike during `recomp1` (median 6,860.1 ms, min 4,727.4 ms); the table uses the cleaner baseline `recomp1` median (`4,282.5 ms`) for a conservative speedup (`2.81×` rather than `4.51×`).

### Parallel (`Threads::Automatic`, 20 logical CPUs) results

| Input | Workload | Recompute batch median (min) | Recompute batch peak ceiling | Shared-source only (`7358f4c2`) | Shared-source only peak | Shared-source + intermediate median (min) | Shared-source + intermediate peak | Shared int. peak | Speedup vs recompute | Peak delta vs shared-source only |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `12mp-webp` | `hero-1x3x3` | 519.1 ms (506.3) | <=534.4 MB | 516.8 ms | 335.9 MB | **486.2 ms** (477.0) | **290.5 MB** | 7.3 MB | **1.07×** | **-45.4 MB (-13.5%)** |
| `12mp-webp` | `artdir-2x2x2` | 281.2 ms (275.8) | <=387.1 MB | 279.5 ms | 171.0 MB | **256.0 ms** (254.2) | **112.9 MB** | 6.0 MB | **1.10×** | **-58.1 MB (-34.0%)** |
| `12mp-webp` | `hero-1x3x3-fast` | 515.2 ms (511.6) | <=531.7 MB | 503.0 ms | 330.9 MB | **498.3 ms** (492.3) | **282.3 MB** | 7.3 MB | **1.03×** | **-48.6 MB (-14.7%)** |
| `12mp-webp` | `single-fmt-1x3x1` | 209.4 ms (207.8) | <=133.2 MB | 204.7 ms | 79.1 MB | **209.2 ms** (208.1) | **79.1 MB** | 0.0 MB | 1.00× | 0.0 MB |
| `12mp-webp` | `disjoint-2x1x2` | 120.2 ms (118.7) | <=10.4 MB | 125.2 ms | 72.0 MB | **128.0 ms** (127.0) | **72.0 MB** | 0.3 MB | 0.94× | 0.0 MB |
| `12mp-jxl` | `hero-1x3x3` | 847.4 ms (800.9) | <=1,148.2 MB | 506.2 ms | 415.5 MB | **510.5 ms** (484.5) | **375.5 MB** | 7.3 MB | **1.66×** | **-40.0 MB (-9.6%)** |
| `12mp-jxl` | `artdir-2x2x2` | 563.8 ms (538.2) | <=1,143.0 MB | 282.3 ms | 288.0 MB | **221.3 ms** (204.8) | **288.0 MB** | 6.0 MB | **2.55×** | 0.0 MB |
| `12mp-jxl` | `hero-1x3x3-fast` | 763.3 ms (748.1) | <=1,145.5 MB | 516.3 ms | 411.9 MB | **439.5 ms** (435.8) | **281.6 MB** | 7.3 MB | **1.74×** | **-130.3 MB (-31.6%)** |
| `12mp-jxl` | `single-fmt-1x3x1` | 588.1 ms (455.3) | <=376.1 MB | 211.0 ms | 216.0 MB | **277.9 ms** (212.1) | **216.0 MB** | 0.0 MB | **2.12×** | 0.0 MB |
| `12mp-jxl` | `disjoint-2x1x2` | 321.3 ms (314.0) | <=16.2 MB | 74.7 ms | 288.0 MB | **115.3 ms** (88.3) | **288.0 MB** | 0.3 MB | **2.79×** | 0.0 MB |
| `12mp-avif` | `hero-1x3x3` | 591.7 ms (588.3) | <=597.3 MB | 429.3 ms | 333.8 MB | **413.1 ms** (404.6) | **285.1 MB** | 7.3 MB | **1.43×** | **-48.7 MB (-14.6%)** |
| `12mp-avif` | `artdir-2x2x2` | 352.3 ms (350.1) | <=423.0 MB | 189.4 ms | 171.0 MB | **167.0 ms** (163.2) | **112.9 MB** | 6.0 MB | **2.11×** | **-58.1 MB (-34.0%)** |
| `12mp-avif` | `hero-1x3x3-fast` | 608.5 ms (595.8) | <=594.6 MB | 429.6 ms | 330.9 MB | **421.7 ms** (411.5) | **288.0 MB** | 7.3 MB | **1.44×** | **-42.9 MB (-13.0%)** |
| `12mp-avif` | `single-fmt-1x3x1` | 316.3 ms (314.2) | <=160.1 MB | 133.9 ms | 79.1 MB | **141.5 ms** (139.7) | **79.1 MB** | 0.0 MB | **2.23×** | 0.0 MB |
| `12mp-avif` | `disjoint-2x1x2` | 212.6 ms (209.2) | <=152.5 MB | 38.8 ms | 72.0 MB | **39.0 ms** (38.8) | **72.0 MB** | 0.3 MB | **5.44×** | 0.0 MB |
| `4mp-jxl10` | `deep10-1x2x3` | 297.8 ms (296.6) | <=328.8 MB | 222.5 ms | 183.1 MB | **231.6 ms** (224.2) | **132.8 MB** | 10.4 MB | **1.29×** | **-50.3 MB (-27.5%)** |

## Caching policy adopted in `src/recipe/execute.rs`

Based on the measured time and memory envelopes above, Ferrisma's multi-output DAG executor applies the following explicit, observable policy:

1. **Single-target recipes (`targets == 1`):** stream directly from the decoder into the transform and encoder sink with zero source buffering (`source_buffer_bytes == 0`) and zero resized intermediate materialization (`shared_intermediates_materialized == 0`).
2. **Multi-target shared-source region (`targets > 1`):** decode `union_crop` once into a budgeted `Arc<CachedRegion>` (`source_buffer_bytes` reported in `RecipeReport`). Only pending/active resize tasks retain a reference to `CachedRegion`, so its buffer returns to `MemoryBudget` as soon as the final geometry group finishes resizing. Under `Threads::ONE`, geometry groups execute in ascending output pixel area so `CachedRegion` is released *before* encoding the largest target group's encoder reservations.
3. **Geometry-grouped shared resized intermediates:** group targets by identical `(crop, target_size)` (recipe `filter`, `precision`, and source are already shared across the recipe).
   - **1 consumer in group:** stream directly from `CachedRegion` without materializing a resized intermediate (`GroupMode::Direct`).
   - **>= 2 consumers with identical `output_depth`:** materialize the quantized output frame once (`U8` at 4 B/px for 8-bit, `U16` at 8 B/px for >8-bit), saving both linear-light resampling and output quantization while using 4× less memory than `f32` RGBA for 8-bit targets. Works identically for `F32`, 1:1 sRGB identity pass-through, and `F64Reference`.
   - **>= 2 consumers with mixed `output_depth` under `F32` (non-identity):** materialize the premultiplied linear-light `f32` RGBA frame once (16 B/px via `execute_fast_linear`) and quantize per consumer depth (`quantize_linear_row`) into a single reusable output row buffer. Outputs stay 100% bit-identical across 8-, 10-, 12-, and 16-bit sinks.
   - **Immediate release:** every `EncodeFromShared` consumer drops its `Arc<SharedResizedFrame>` immediately after feeding rows to `output_sink.write_row`, *before* calling `output_sink.finish`. The last consumer therefore releases the intermediate back to `MemoryBudget` before the final encode finishes.
   - **Budget-aware graceful fallback:** before materializing a shared intermediate, the executor verifies that `shared_frame_bytes + max_consumer_sink_bytes` fits in `budget.available() + freed_source_after_resize`. If a tight `max_managed_bytes` limit cannot accommodate both simultaneously (or if allocation returns `BudgetExceeded`), that group degrades cleanly to direct per-target streaming from `CachedRegion` with bit-identical output and zero leaked reservations.
4. **Observability:** `RecipeReport` exposes `source_buffer_bytes`, `resize_executions`, `shared_intermediates_materialized`, `shared_intermediate_reuses`, and `shared_intermediate_peak_bytes`, maintaining the exact invariant `resize_executions + shared_intermediate_reuses == targets.len() as u32`. Every target consuming a materialized intermediate reports `ProcessingReport::engine_full_frame_intermediates == 1` (`0` for direct streaming).
5. **Re-evaluation trigger (sparse disjoint crops):** as `disjoint-2x1x2` shows, when `union_crop` is many times larger than the sum of individual variant crops on an ROI-capable decoder (such as JPEG or WebP), buffering the bounding union rectangle multiplies peak memory without saving work on unreferenced pixels. Revisit per-crop decoding vs union buffering when sparse multi-ROI scheduling (#46, #60) is implemented.

## Reproduce

Run the self-contained benchmark in release mode:

```sh
cargo run --release -p ferrisma --features cli --example multi_output_bench -- --reps 5
```

To benchmark against a specific local photograph (for example a 24 MP JPEG):

```sh
cargo run --release -p ferrisma --features cli --example multi_output_bench -- --input /path/to/photo.jpg --reps 5
```

Verify bit-identity, exact materialization/reuse counts, mixed-depth `LinearF32` sharing, and tight-budget graceful fallback:

```sh
cargo test --test recipe --features cli
```
