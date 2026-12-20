# Batch Processing Benchmark Suite: Ferrisma vs. Sharp

**Status:** Initial extensible harness and workload design. Complements the single-image and 100-crop AVIF quality-matched comparison in [quality-corpus-comparison-2026-12-09.md](quality-corpus-comparison-2026-12-09.md) and follows the evidence rules in [ADR-0007](../adr/0007-correctness-and-performance-evidence.md) and the multi-output contract in [ADR-0045](../adr/0045-recipe-api.md).

## 1. Motivation: Beyond Single-Image and AVIF-Only Batches

The earlier Sharp comparison (`scripts/bench/compare-sharp.py batch`) measured one narrow batch case: 100 uniform `640×427` untagged JPEG crops transcoded in memory to `320×213` AVIF (`fit: fill`). That workload is dominated by AV1 encoding and does not exercise the full range of classic batch image processing pipelines where teams run Sharp in production:

1. **WebP-first pipelines:** WebP encoding is roughly an order of magnitude faster than AVIF, so JPEG/WebP decoding, EXIF orientation, ICC conversion, linear-light resampling, and thread-pool scheduling become a much larger share of total wall time.
2. **Mixed real-world batches:** Folders containing mixed aspect ratios (portrait and landscape), EXIF orientations (1 and 6), and both ICC-tagged and untagged inputs.
3. **Cover thumbnails and bounded aspect-preserving resizes:** `fit: cover` square thumbnails and `fit: inside` (`withoutEnlargement: true`) bulk web optimization rather than stretched `fit: fill`.
4. **Responsive multi-variant fan-out:** Static-site generators, Vite build plugins, and CMS asset pipelines that turn each uploaded photo into multiple crops, breakpoints, and output formats (`Engine::run` with `Recipe` vs. Sharp `.clone()`).
5. **Memory vs. disk I/O:** Both server/worker in-memory buffer batches and CLI/build-tool disk-to-disk pipelines.

## 2. Canonical Batch Scenarios

Every scenario is implemented identically in the native Rust harness ([`examples/batch_bench.rs`](../../examples/batch_bench.rs)), the experimental Node.js N-API comparator ([`scripts/bench/ferrisma-node-batch-suite.cjs`](../../scripts/bench/ferrisma-node-batch-suite.cjs) using [`bindings/node`](../../bindings/node/README.md)), and the Sharp comparator ([`scripts/bench/sharp-batch-suite.cjs`](../../scripts/bench/sharp-batch-suite.cjs)), driven by [`scripts/bench/bench-batch-vs-sharp.py`](../../scripts/bench/bench-batch-vs-sharp.py).

| Scenario | Classic Use Case | Transform & Output | Scheduling Path |
| --- | --- | --- | --- |
| `thumb-webp` | E-commerce / CMS thumbnail grid | Auto-orient, centered `400×400` `fit: cover`, WebP lossy (`q=80`, method/effort `4`) | Ferrisma `Engine::transcode_batch` vs. Sharp worker pool (`UV_THREADPOOL_SIZE` × `sharp.concurrency`) |
| `thumb-avif` | Modern web thumbnail grid | Auto-orient, centered `400×400` `fit: cover`, 8-bit AVIF 4:2:0 (`q=60, speed=6` vs. Sharp `q=50, effort=4` or calibrated override) | Same as above |
| `resize-webp` | Bulk CMS / DAM web optimization | Auto-orient, `fit: inside` max `1200` px wide (`withoutEnlargement: true`), WebP lossy (`q=80`, method/effort `4`) | Same as above |
| `responsive-fanout` | Responsive `srcset` / SSG build pipeline | Per photo: `16:9` centered crop at widths `[480, 960, 1440]` × `[WebP, AVIF]` + `4:3` centered crop at widths `[320, 640]` × `[WebP, AVIF]` (**10 outputs/photo**) | Ferrisma `Engine::run` (`Recipe`, single decode + shared resized intermediates) vs. Sharp `.clone()` fan-out |

### I/O Modes

- `--io memory`: Preloads all input files into RAM before timing and discards or retains encoded buffers in memory. Isolates decode, color, resize, encode, and thread scheduling (representative of worker queues and CDN origins).
- `--io disk`: Reads each input file from disk and writes every encoded output file to `--output-dir` inside the timed window (representative of build pipelines and CLI batch jobs).

## 3. Fairness Tracks (ADR-0007)

Ferrisma resamples in linear light (`f32` exact sRGB transfer, Lanczos3) and handles ICC profiles explicitly (`UseRenderedIcc` when an ICC profile is present, `AssumeSrgbIfMissing` when untagged). Sharp's out-of-the-box defaults resize in gamma-encoded sRGB and enable JPEG `fastShrinkOnLoad`. Comparing the two without distinguishing their semantics would compare different pictures ([M2-sharp-comparison.md](M2-sharp-comparison.md#gamma-handling-in-sharp)).

The suite therefore supports two explicitly labeled Sharp tracks:

1. **`parity` (primary comparison):** Sharp runs `.autoOrient()`, linear-light `.pipelineColourspace("scrgb")`, `kernel: sharp.kernel.lanczos3`, `fastShrinkOnLoad: false`, `.toColourspace("srgb")`, and two-step ICC conversion on ICC-tagged inputs (avoiding Sharp's `scrgb` + embedded-ICC bug without discarding the profile).
2. **`defaults` (labeled context only):** Sharp's idiomatic out-of-the-box pipeline (gamma-space resize, `fastShrinkOnLoad: true`). Always reported in a separate labeled row/column and never equated with pixel-equivalent linear-light output.

## 4. Metrics & Verification

Every timed cell records:

- **Throughput:** `images/s`, `outputs/s` (for fan-out), and `input MP/s` (upright megapixels decoded per second).
- **Batch wall time:** median and raw per-repetition wall times (after warm-up), plus host 1-minute load average before and after each cell.
- **Per-item latency distribution:** `p50`, `p95`, `p99`, and `max` milliseconds per image/recipe across the batch.
- **Peak memory:** external process peak RSS (MiB) via `/usr/bin/time -l` (macOS) or `/usr/bin/time -v` (Linux) in a dedicated measurement run, plus Ferrisma's `peak_managed_bytes`, `decoder_requests`, `resize_executions`, and `shared_intermediate_reuses`.
- **Output volume & geometry parity:** total encoded bytes, failure count (must be `0`), and automated verification that Ferrisma and Sharp emit **identical pixel dimensions** for every single image and fan-out target.
- **Provenance:** host CPU/OS, Rust and Node versions, Sharp/libvips/libaom/libwebp versions, concurrency parameters, and exact CLI settings saved to `results.json`.

## 5. Starter Corpus, External High-MP Corpus & Storage Strategy

Large benchmark photographs do **not** belong in the Git repository. The suite separates zero-download starter inputs from pinned external high-MP photos:

1. **Starter corpus (zero downloads):** `prepare` builds deterministic `mixed` (default 24 images) and `photos` (full-res) corpora from the committed repository originals (`dog` 12.2 MP EXIF-6 sRGB-ICC and `flower` 3.4 MP untagged) plus deterministic portrait/landscape crops.
2. **External high-MP corpus (`scripts/bench/corpus-batch-external.json`):** Pins verified 24.0 MP (`mountain`, `deer`), 42.2 MP (`elcito`), and 60.2 MP (`beach`, sRGB ICC) real photographs by **SHA-256** and license metadata. `fetch-corpus` downloads them into an external cache directory (default `~/.cache/ferrisma-bench-corpus`, or `actions/cache` on GitHub CI) and rejects any hash mismatch.
3. **Recommended hosting for larger/custom photo sets (including curated Unsplash/Pexels/camera originals):**
   - Avoid hotlinking `images.unsplash.com` directly in SHA-256-pinned manifests: Unsplash's Imgix CDN can re-encode bytes over time, breaking hash reproducibility.
   - Instead, package verified originals into a versioned **GitHub Release asset** (e.g. tag `bench-corpus-v1`) or an object-storage bucket (Cloudflare R2 / S3) and pass `--mirror-base-url` to `fetch-corpus`. That keeps Git lightweight, guarantees immutable bytes, and avoids upstream rate limits on CI runners.
4. **Custom local folders:** Pass `--input-dir /path/to/photos` to `run` to benchmark any local directory directly.

## 6. Quick Start & Interleaved GitHub CI Execution

### Local run

```sh
# Optional: fetch & verify the external 24/42/60 MP photos once into ~/.cache/ferrisma-bench-corpus
python3 -I scripts/bench/bench-batch-vs-sharp.py fetch-corpus

# Optional: build the Node.js N-API binding to include Node-to-Node comparisons
node bindings/node/scripts/build.cjs

# 1. Build the release Ferrisma harness and prepare the batch corpora
export BENCH_SHARP_NODE_MODULES="$HOME/.cache/ferrisma-bench-sharp/node_modules"
python3 -I scripts/bench/bench-batch-vs-sharp.py prepare target/bench/batch-vs-sharp \
  --external-corpus-dir ~/.cache/ferrisma-bench-corpus

# 2. Run interleaved (alternates Ferrisma Rust, Ferrisma Node, and Sharp per round)
python3 -I scripts/bench/bench-batch-vs-sharp.py run target/bench/batch-vs-sharp \
  --scenarios thumb-webp,thumb-avif,resize-webp,responsive-fanout \
  --sharp-modes parity,defaults \
  --io memory \
  --interleaved \
  --include-node \
  --reps 3 --warmup 1
```

### GitHub Actions (`.github/workflows/bench-batch-sharp.yml` & `.github/workflows/node-prebuilds.yml`)

Shared GitHub runners vary from run to run, so cross-day absolute wall times are noisy, while **within-run interleaved comparisons** (`--interleaved`, alternating forward/reverse candidate order on every round) keep Ferrisma Rust, Ferrisma Node, and Sharp under the same machine conditions.

Trigger the **Batch Benchmark (Ferrisma Rust vs. Node vs. Sharp)** workflow manually via `workflow_dispatch` (or push to a `bench/batch-sharp*` branch). It runs with the full `cli` feature set (including AVIF) on `ubuntu-24.04` (x86-64), `ubuntu-24.04-arm` (ARM64), and `macos-26` (ARM64), supports `external-highmp`, `starter`, and `assets-repo` (e.g., `sebastian-software/ferrisma-assets`), prints the comparison tables directly into the GitHub Step Summary, and uploads `results.json` and `summary.md` as artifacts. Prebuilt N-API platform packages across all six Ferrisma 0.3.0+ native targets (`@ferrisma/darwin-arm64`, `@ferrisma/linux-x64-gnu`, `@ferrisma/linux-arm64-gnu`, `@ferrisma/linux-x64-musl`, `@ferrisma/linux-arm64-musl`, `@ferrisma/win32-x64-msvc`) are built and smoke-tested by `.github/workflows/node-prebuilds.yml`.

## 7. In-Memory Transition & Fusion Opportunities

Because Ferrisma owns its decoders, color transforms, resampler, scheduler, and encoders inside one Rust workspace (whereas Sharp bridges Node/V8 → libuv → libvips → separate C libraries), stage transitions are a primary architectural lever:

- **Already fused / shared:**
  - `Recipe` (`src/recipe/execute.rs`) decodes the union crop **once**, shares resized intermediates across formats at identical `(crop, width, height, filter)`, and drops buffers immediately after the last consumer finishes.
  - Single-image AVIF streams rows into a bounded RGB→YUV conversion strip rather than materializing full float scRGB + full sRGB frames.
  - Opt-in native AVIF planar YUV (`src/native_yuv.rs`, ADR-0046) avoids RGB materialization completely for AVIF → AVIF.
- **High-leverage transitions to optimize next (measurable directly by this suite):**
  1. **`WebpSink` (`src/webp_sink.rs`):** Currently packs RGBA rows into a full `u32` ARGB frame before `libwebp` converts ARGB → `YUV420(A)`. Feeding planar YUV420 directly via the shared `ferrisma-sharpyuv` core removes an entire full-frame copy and conversion boundary.
  2. **Shared SharpYUV across WebP + AVIF in `Recipe`:** When a `responsive-fanout` recipe emits both WebP (4:2:0) and AVIF (4:2:0) at the same size, both encoders currently convert the shared RGB intermediate to YUV420 separately despite sharing `crates/libsharpyuv-core`.
  3. **Multi-recipe batch scheduling (`Engine::run_batch`):** Running `responsive-fanout` one photo at a time leaves cores idle on the slowest `1440w` AVIF target; a shared worker pool across multiple recipes eliminates that tail stall without static `K × T` partitioning.

## 8. Planned Extensions

1. **WebP perceptual quality matching:** Extend `scripts/bench/quality-match` to decode `.webp` candidates so `thumb-webp` and `resize-webp` get automated SSIMULACRA2 + Butteraugli bisection alongside AVIF.
2. **Concurrency sweep matrix:** Automate Sharp `(parallel × threads)` grids (`4×default`, `N×1`, `N/2×2`, `1×1`) against Ferrisma `Engine` worker counts and fan-out parallelism to plot throughput-vs-RSS Pareto curves.
3. **Wide-gamut & multi-format inputs:** Add Display P3 / Adobe RGB ICC JPEGs plus WebP and AVIF input folders to the default batch corpus.
4. **Quiet-host & cross-platform runs:** Capture idle-host baselines on macOS ARM64 and hosted Linux x86-64.
