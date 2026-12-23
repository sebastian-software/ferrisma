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

Every scenario is implemented identically in the native Rust harness ([`examples/batch_bench.rs`](../../examples/batch_bench.rs)), the experimental Node.js N-API comparator ([`scripts/bench/ferrisma-node-batch-suite.cjs`](../../scripts/bench/ferrisma-node-batch-suite.cjs) using [`bindings/node`](../../bindings/node/README.md)), the Sharp comparator ([`scripts/bench/sharp-batch-suite.cjs`](../../scripts/bench/sharp-batch-suite.cjs)), and three optional ecosystem comparators driven by [`scripts/bench/bench-batch-vs-sharp.py`](../../scripts/bench/bench-batch-vs-sharp.py):

- **`@napi-rs/image`** ([`scripts/bench/napi-rs-image-batch-suite.cjs`](../../scripts/bench/napi-rs-image-batch-suite.cjs), `--include-napi-rs-image`): Rust-backed Node.js N-API alternative using `fastResize(Lanczos3)`, `libwebp`, and `rav1e`. Resizes in gamma-encoded sRGB without ICC conversion (`gamma` context).
- **Rust DIY (`image` + `fast_image_resize` + `rayon`)** ([`scripts/bench/rust-diy-bench/`](../../scripts/bench/rust-diy-bench/Cargo.toml), `--include-rust-diy`): standalone hand-rolled Rust stack (`image 0.25` + `avif-decode 3.0` + `moxcms 0.9` + `fast_image_resize 5.x` linear-light SIMD Lanczos3 + `webp` + `ravif` + `rayon`), decoding once and reusing resized intermediates on `responsive-fanout` (`parity` track).
- **ImageMagick 7 (`@imagemagick/magick-wasm`)** ([`scripts/bench/magick-wasm-batch-suite.cjs`](../../scripts/bench/magick-wasm-batch-suite.cjs), `--include-magick-wasm`): multi-worker (`worker_threads`) ImageMagick 7 in Node.js with linear-light `ColorSpace.RGB` Lanczos resizing and single-decode `.clone()` on `responsive-fanout` (`linear` track; no built-in ICC profile conversion).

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

### Build settings of the native Rust harnesses

`prepare` builds the Ferrisma harness and the Rust DIY harness with fat LTO and one codegen unit (`RELEASE_PROFILE_ENV` in the script), the same for both. The other candidates are released binaries whose publishers chose their own build settings. Records before 2026-12-24 used Cargo's default release profile for both harnesses. The Node.js binding keeps the profile it ships with (`bindings/node/Cargo.toml`, thin LTO and one codegen unit).

## 4. Metrics & Verification

Every timed cell records:

- **Throughput:** `images/s`, `outputs/s` (for fan-out), and `input MP/s` (upright megapixels decoded per second).
- **Batch wall time:** median and raw per-repetition wall times (after warm-up), plus host 1-minute load average before and after each cell.
- **Per-item latency distribution:** `p50`, `p95`, `p99`, and `max` milliseconds per image/recipe across the batch.
- **Peak memory:** external process peak RSS (MiB) via `/usr/bin/time -l` (macOS) or `/usr/bin/time -v` (Linux) in a dedicated measurement run, plus Ferrisma's `peak_managed_bytes`, `decoder_requests`, `resize_executions`, and `shared_intermediate_reuses`.
- **Output volume & geometry parity:** total encoded bytes, failure count (must be `0`), and automated verification that Ferrisma and Sharp emit **identical pixel dimensions** for every single image and fan-out target.
- **Provenance:** host CPU/OS, Rust and Node versions, Sharp/libvips/libaom/libwebp versions, concurrency parameters, and exact CLI settings saved to `results.json`.

## 5. Benchmark Assets Repository (`ferrisma-assets`), Starter Corpus & High-MP Originals

Large benchmark photographs do **not** belong in the main engine repository. The suite supports three reproducible corpus profiles:

1. **Dedicated assets repository (`sebastian-software/ferrisma-assets`, default in CI, pinned to `v1`):**
   - `batch/mixed/`: 80 curated CC0-1.0 Pareto benchmark scenes (`22.3 MiB`, `82.5 MP`) spanning baseline/progressive JPEG, embedded sRGB & Display P3 ICC profiles, EXIF orientations (1, 6, 8), WebP, and AVIF.
   - `batch/high-mp/`: 4 verified real high-megapixel camera originals (`53.8 MiB`, `150.4 MP`: 24.0 MP `mountain` & `deer`, 42.2 MP `elcito`, 60.2 MP `beach` with embedded sRGB ICC) with full SPDX license texts and SHA-256 provenance in `manifest.json` and `CREDITS.md`.
   - In CI, `thumb-webp`, `thumb-avif`, and `resize-webp` run against `batch/mixed/` while `responsive-fanout` runs against `batch/high-mp/` (`--fanout-input-dir`), avoiding Wikimedia rate limits while keeping full high-resolution downscale pressure on fan-out recipes.
2. **Starter corpus (zero downloads):** `prepare` builds deterministic `mixed` (default 24 images) and `photos` (full-res) corpora from the committed repository originals (`dog` 12.2 MP EXIF-6 sRGB-ICC and `flower` 3.4 MP untagged) plus deterministic portrait/landscape crops.
3. **External high-MP cache (`scripts/bench/corpus-batch-external.json`):** Pins the same 4 verified 24–60 MP originals by **SHA-256** for `fetch-corpus` (default `~/.cache/ferrisma-bench-corpus`) with optional `--mirror-base-url` fallback.
4. **Custom local folders:** Pass `--input-dir /path/to/photos` (and optionally `--fanout-input-dir /path/to/high-mp`) to `run` to benchmark any local directory directly.

## 6. Quick Start & Interleaved GitHub CI Execution

### Local run

```sh
# 1. Shallow-clone the pinned assets corpus once
git clone --depth 1 --branch v1 https://github.com/sebastian-software/ferrisma-assets.git ~/.cache/ferrisma-assets

# Optional: build the Node.js N-API binding to include Node-to-Node comparisons
node bindings/node/scripts/build.cjs

# 2. Build the release Ferrisma harness (skipping starter corpus generation)
export BENCH_SHARP_NODE_MODULES="$HOME/.cache/ferrisma-bench-sharp/node_modules"
python3 -I scripts/bench/bench-batch-vs-sharp.py prepare target/bench/batch-vs-sharp --skip-corpus

# 3. Run interleaved (alternates Ferrisma Rust, Ferrisma Node, and Sharp per round)
python3 -I scripts/bench/bench-batch-vs-sharp.py run target/bench/batch-vs-sharp \
  --input-dir ~/.cache/ferrisma-assets/batch/mixed \
  --fanout-input-dir ~/.cache/ferrisma-assets/batch/high-mp \
  --scenarios thumb-webp,thumb-avif,resize-webp,responsive-fanout \
  --sharp-modes parity,defaults \
  --io memory \
  --interleaved \
  --include-node \
  --reps 3 --warmup 1
```

### GitHub Actions (`.github/workflows/bench-batch-sharp.yml` & `.github/workflows/node-prebuilds.yml`)

Shared GitHub runners vary from run to run, so cross-day absolute wall times are noisy, while **within-run interleaved comparisons** (`--interleaved`, alternating forward/reverse candidate order on every round) keep Ferrisma Rust, Ferrisma Node, and Sharp under the same machine conditions.

Trigger the **Batch Benchmark (Ferrisma Rust vs. Node vs. Sharp)** workflow manually via `workflow_dispatch` (or push to a `bench/batch-sharp*` branch). It defaults to `corpus_profile: assets-repo` (`sebastian-software/ferrisma-assets` pinned to `v1`), runs with the full `cli` feature set (including AVIF) on `ubuntu-24.04` (x86-64), `ubuntu-24.04-arm` (ARM64), and `macos-26` (ARM64), prints the comparison tables directly into the GitHub Step Summary, and uploads `results.json` and `summary.md` as artifacts. Prebuilt N-API platform packages across all six Ferrisma 0.3.0+ native targets (`@ferrisma/darwin-arm64`, `@ferrisma/linux-x64-gnu`, `@ferrisma/linux-arm64-gnu`, `@ferrisma/linux-x64-musl`, `@ferrisma/linux-arm64-musl`, `@ferrisma/win32-x64-msvc`) are built and smoke-tested by `.github/workflows/node-prebuilds.yml`.

## 7. In-Memory Transition & Fusion Opportunities

Because Ferrisma owns its decoders, color transforms, resampler, scheduler, and encoders inside one Rust workspace (whereas Sharp bridges Node/V8 → libuv → libvips → separate C libraries), stage transitions are a primary architectural lever:

- **Already fused / shared:**
  - `Recipe` (`src/recipe/execute.rs`) decodes the union crop **once**, shares resized intermediates across formats at identical `(crop, width, height, filter)`, schedules heaviest formats first (`AVIF > JXL > WebP`), and drops buffers immediately after the last consumer finishes.
  - `Engine::run_batch` (`src/recipe/execute.rs`) executes multiple `(source, recipe)` items on one shared DAG worker pool with a bounded active-decode window (at most 2 live `CachedRegion`s) and global priority-ordered encode/resize lanes, eliminating tail stalls at photo boundaries without linear `K × source` memory growth.
  - `WebpSink` (`src/webp_sink.rs`) uses compact `RGB24` / `RGBA` intake directly into `Picture::import(..., SampleForm::Yuva)` (dropping the intake buffer before VP8 encode) and frames `VP8X`+`ICCP` in one pre-sized buffer bit-identically to `WebPMuxAssemble`.
  - Single-image AVIF streams rows into a bounded RGB→YUV conversion strip rather than materializing full float scRGB + full sRGB frames.
  - Opt-in native AVIF planar YUV (`src/native_yuv.rs`, ADR-0046) avoids RGB materialization completely for AVIF → AVIF.
- **Evaluated and intentionally rejected:**
  - **Shared YUV planes across WebP + AVIF in `Recipe`:** WebP (`VP8`) encodes ITU-R BT.601 **limited-range** YUV (`Y: 16..235`), whereas `ferrisma-avif-write` encodes BT.601 **full-range** YUV (`0..255`, CICP `1/13/6`). Sharing planes across incompatible ranges would break bit-identity with standalone `transcode()` (ADR-0041, ADR-0045) for `< 0.5 ms` of SIMD RGB→YUV work compared to `~150–400 ms` of AV1+VP8 encoding.

## 8. Perceptual Quality Verification & Planned Extensions

- **WebP + AVIF perceptual quality scoring (implemented):** `scripts/bench/quality-match` decodes `.webp` (via workspace `ferrisma-libwebp`, bit-exact libwebp 1.6.0) alongside `.avif` and `.png`, supports `bisect ... --ext webp`, and drives `python3 -I scripts/bench/bench-batch-vs-sharp.py quality` to score Ferrisma vs. Sharp (`parity` and `defaults`) against independent linear-light `f64` Lanczos3 `.ref` ground truth with SSIMULACRA2 and Butteraugli (`max` and `3-norm`).
- **Remaining extensions:**
  1. **Concurrency sweep matrix:** Automate Sharp `(parallel × threads)` grids (`4×default`, `N×1`, `N/2×2`, `1×1`) against Ferrisma `Engine` worker counts to plot throughput-vs-RSS Pareto curves.
  2. **Quiet-host & cross-platform baselines:** Archive periodic quiet-host baselines on macOS ARM64, hosted Linux x86-64, and hosted Linux ARM64 against `sebastian-software/ferrisma-assets@v1`.
