# ADR-0051: Opt-in post-downscale sharpening (unsharp mask)

- **Status:** Accepted
- **Date:** 2026-12-21
- **Last reviewed:** 2026-12-21
- **Supersedes:** —
- **Related:** [ADR-0004](0004-buffer-ownership-and-budget.md), [ADR-0014](0014-linear-srgb-straight-alpha.md), [ADR-0016](0016-working-color-space-and-transform-boundaries.md), [ADR-0020](0020-kernel-crate-and-isa-dispatch.md), [ADR-0021](0021-working-precision-policy.md), [ADR-0022](0022-parallel-row-pipeline-and-engine.md), [ADR-0040](0040-stable-public-contract-and-compatibility-policy.md), [ADR-0041](0041-v1-quality-gate-equivalence-with-the-ported-original.md), [ADR-0042](0042-no-silent-loss-refuse-or-report.md), [ADR-0043](0043-formats-behave-alike.md), [ADR-0044](0044-no-assembly-acceleration-through-rust-intrinsics.md), [ADR-0045](0045-recipe-api.md), [ADR-0046](0046-chroma-aware-native-avif-yuv-pipeline.md), [ADR-0047](0047-hdr-pq-hlg-tone-mapping-and-reference-white.md)

## Context

Downscaling photographic and UI images with anti-aliased reconstruction filters (`Lanczos3`, `Area`) naturally attenuates high-frequency edge detail near the target Nyquist limit. Thumbnail and responsive-image pipelines commonly apply a mild post-downscale unsharp mask (USM) to restore perceived crispness before encoding (GitHub issue #665).

Adding sharpening to Ferrisma must satisfy several architectural invariants simultaneously:

1. **Default-off bit-identity:** Callers that do not request sharpening must receive bit-identical bytes and zero extra memory or compute overhead.
2. **Color-domain consistency (ADR-0014, ADR-0016, ADR-0043, ADR-0047):** Ferrisma resamples in premultiplied linear light and supports 8–16-bit SDR outputs (AVIF, WebP, PNG, JPEG XL) as well as HDR (`HdrPolicy::ToneMapToSdr` and `HdrPolicy::Preserve`). A sharpening stage must work identically across all output formats and bit depths without introducing extra transfer round-trips or silently collapsing extended-range / HDR values.
3. **Straight-alpha halo safety (ADR-0014):** Naive unsharp masking on straight-alpha RGBA bleeds arbitrary hidden RGB behind transparent pixels into visible edges; naive unsharp masking on premultiplied RGBA without alpha normalization produces bright or dark halos along opaque-to-transparent boundaries because blurring premultiplied RGB attenuates color toward zero where alpha drops.
4. **Streaming memory discipline (ADR-0004):** Sharpening must operate over a bounded sliding ring buffer charged honestly to `MemoryBudget`, with zero full-frame engine intermediates.
5. **No silent loss or no-op acceptance (ADR-0042):** Invalid, non-finite, or no-op parameters (such as `amount == 0.0` or CLI `--sharpen-threshold=` alone) must fail closed before decoding; sharpening must never be silently skipped by the 1:1 sRGB identity bypass or by the opt-in gamma-domain native AVIF YUV path.
6. **Safety and SIMD parity (ADR-0020, ADR-0041, ADR-0044):** The `ferrisma` engine crate stays `#![forbid(unsafe_code)]`; SIMD acceleration lives in `crates/ferrisma-kernels` using `core::arch` intrinsics (NEON on AArch64, AVX2 on x86-64, opt-in AVX-512; zero `asm!`) with 0 ULP bit-identity against the scalar reference path.

## Decision

### 1. Mathematical operator: separable Gaussian unsharp mask

Post-downscale sharpening uses a separable 2D Gaussian blur followed by a per-channel thresholded unsharp mask:

1. **Symmetric Gaussian weights:** Given `sigma`, the discrete half-radius is `r = ceil(3 * sigma)` clamped to `1..=30`, yielding an odd kernel length `2r + 1 <= 61` (which fits within `VERTICAL_STACK_TAPS = 64` for single-pass vertical accumulation). Unnormalized weights `g(k) = exp(-0.5 * (k / sigma)^2)` for `k = 0..=r` are summed and normalized in `f64` (`w[0] + 2 * sum_{k=1..r} w[k] = 1.0`), then narrowed to `f32` for the `f32` executor (kept in `f64` for `WorkingPrecision::F64Reference`).
2. **Boundary handling:** Both horizontal and vertical passes clamp out-of-bounds indices to `[0, width - 1]` and `[0, height - 1]` (clamp-to-edge), ensuring constant flat images remain exactly invariant under Gaussian blur.
3. **Horizontal pass (`gaussian_horizontal_rgba`):** Symmetric center-outward Ogita-Rump-Oishi compensated `Dot2` accumulation (`TwoSum` + FMA `TwoProd` over `(x[clamp(i-k)] + x[clamp(i+k)]) * w[k]`) across all four interleaved RGBA lanes, eliminating multi-ULP `f32` accumulation drift across up to 61 taps while keeping 0 ULP bit-identity across `Scalar`, `Neon`, `Avx2`, and `Avx512`.
4. **Vertical pass (`LinearSharpenStream`):** Symmetric stack-tiled `f64` accumulation (`r + 1 <= 31` pairs using normalized `f64` half-weights) over the horizontally-blurred `f32` rows in the ring buffer before narrowing once to `f32` (`vblur_row`), avoiding multi-ULP `f32` vertical drift with zero additional `MemoryBudget` footprint.
5. **Deep (`> 8`-bit) and extreme-ratio working-precision promotion:** When `sharpen.is_some()`, the pipeline promotes the target to `WorkingPrecision::F64Reference` (reported honestly in `ProcessingReport::working_precision`) whenever either `output_depth > 8` (10–16-bit SDR or HDR) or the combined horizontal + vertical resampling tap upper bound exceeds `128` (`N_x + N_y > 128`, mirroring `TapGeometry`'s clamped `scale = max(src / dst, 1)` with `N = min(src, ceil(scale) + 2)` for `Area` and `min(src, ceil(6 * scale) + 2)` for `Lanczos3`). This ensures pre-sharpening `f32` resampling accumulation over high-ratio or mixed-axis resizes (such as `256×1 → 2×1` Area at 16-bit, `32768×1 → 2×1` Area at 8-bit, or `205×6 → 10×36` Lanczos3 at 8-bit with `amount = 5.0`) cannot be amplified beyond ADR-0021's 1-code bound, while keeping every normal 8-bit web/thumbnail downscale (up to 10×10 `Lanczos3` or 60×60 `Area`, where Higham's deterministic summation bound stays strictly below `0.36` sRGB8 codes) on full-speed `f32` SIMD.
6. **Unsharp mask (`unsharp_mask_rgba`):** Applied per RGB channel using **continuous soft-thresholding** (`soft_threshold(diff, t) = copysign(max(|diff| - t, 0), diff)`) while preserving alpha (lane 3) verbatim:
   - **Opaque (`C == 3`):**
     ```text
     diff_c   = orig_c - blur_c
     excess_c = soft_threshold(diff_c, threshold)
     out_c    = orig_c + amount * excess_c
     ```
   - **Straight alpha via premultiplied linear samples (`C == 4`):**
     All four raw premultiplied linear-light channels `(R*a, G*a, B*a, a)` are blurred unmodified with the same separable Gaussian kernel (with non-finite samples failing closed as `NonFinitePixelSample`), producing `(blur_r, blur_g, blur_b, blur_a)`. For each pixel:
     ```text
     if orig_a > 1e-6 && blur_a > 0.0:
         min_a = min(orig_a, blur_a)
         if min_a >= 0.5:
             diff_premul = orig_c - blur_c * (orig_a / blur_a)
             eff_thresh  = threshold * orig_a
         else if blur_a <= orig_a:
             // Evaluated in f64 on tapered semi-transparent pixels for 16-bit precision.
             t           = blur_a / 0.5
             diff_premul = orig_c * t^3 - blur_c * (orig_a / 0.5) * t^2
             eff_thresh  = threshold * orig_a * t^3
         else:
             t           = orig_a / 0.5
             diff_premul = (orig_c - blur_c * (orig_a / blur_a)) * t^3
             eff_thresh  = threshold * orig_a * t^3
         excess_c = soft_threshold(diff_premul, eff_thresh)
         out_c    = orig_c + amount * excess_c
     else:
         out_c = orig_c
     out_a = orig_a
     ```
     **Why raw premultiplied blur + symmetric `C^1` cubic stability taper at `min(orig_a, blur_a) < 0.5`:** Blurring raw premultiplied `(R*a, G*a, B*a, a)` preserves exact linearity: on any constant-color object `orig_c = C * orig_a` over any alpha mask (including negative Lanczos3 alpha lobes), `blur_c = C * blur_a` so `diff_premul == 0` identically (**zero RGB halo** across transparent edges). Every uniform-opacity image with `alpha >= 0.5` (including full opacity `alpha == 1.0` and partial opacity `alpha == 0.5`) takes the fast `f32` SIMD `min_a >= 0.5` branch with zero clamping, leaving extended-range linear RGB of arbitrary magnitude completely unclipped and identical to the opaque RGB path. Below `0.5` in either `orig_a` or `blur_a`, the `f64`-evaluated cubic taper `t^3` is `C^1`-smooth (`diff_premul = 0` and derivative `0` as `orig_a -> 0` or `blur_a -> 0`), keeping Lanczos3 rounding errors well within ADR-0021's 1-code bound in both 8-bit and 16-bit outputs.
     **Why continuous soft-thresholding instead of a hard `|diff| >= threshold` step:** A hard step amplifies a 1-ULP difference between `f32`/`f64` or `Scalar`/`Avx2` resampling (for example `[125, 125, 226, 226]` 4×1→2×1 Area with `sigma=0.75, amount=1.0, threshold=0.13`, or `[128, 48, 75, 165, 226, 226, 226, 226]` 8×1→2×1 Area with `threshold=0.1375056`) into a 48–62 sRGB8 code discontinuity, violating ADR-0021's 1-code oracle bound. Soft-thresholding is identical to classic unsharp masking at `threshold == 0.0`, suppresses `|diff| <= threshold` to exact `orig_c`, and ramps continuously with Lipschitz constant `1 + amount` above `threshold` so 1-ULP rounding stays strictly within ADR-0021's 1-code bound.
     On any constant-color object over transparency (`orig_c = C * orig_a`), `blur_c = C * blur_a`, so `blur_c * (orig_a / blur_a) = C * orig_a = orig_c` and `diff_premul = 0`: **zero RGB halo bleeding** across transparent edges, even under Lanczos3 overshoot. Transparent pixels (`orig_a == 0`) remain canonical transparent black `[0, 0, 0, 0]`, and the alpha channel is untouched.

### 2. Color-space domain: linear-light working space

Sharpening runs in the **linear-light working space** immediately after vertical resampling and immediately before final transfer encoding / quantization (`quantize_into` / `final_rgba`).

- **Why linear light instead of perceptual/display domain:**
  - Matches Ferrisma's linear-light resampling contract (ADR-0014, ADR-0016, ADR-0021) without an extra encode/decode round-trip.
  - Preserves out-of-sRGB-gamut and extended-range samples (Display P3, ICC extended matrix-shaper, Lanczos3 lobes) until final output quantization.
  - Works uniformly across 8-, 10-, 12-, and 16-bit SDR outputs and both `HdrPolicy::ToneMapToSdr` and `HdrPolicy::Preserve` (PQ/HLG in native linear primaries) without per-format or per-transfer divergence (ADR-0043).
  - Avoids gamma-curve brightening bias on high-contrast black-to-white edges.
- **Trade-off & linear-light `threshold` units:** `threshold` is evaluated in the pipeline's linear-light working domain (`[0.0, 1.0]`):
  - **SDR outputs & `HdrPolicy::ToneMapToSdr`:** linear sRGB light in `[0.0, 1.0]` (out-of-sRGB-gamut values such as Display P3 may extend slightly outside `[0.0, 1.0]` before final quantization); small values such as `0.01..=0.05` correspond to visibly wider perceptual steps in shadows than in highlights.
  - **`HdrPolicy::Preserve` PQ (SMPTE ST 2084):** normalized 10,000-nit absolute linear light in `[0.0, 1.0]`, where 203-nit SDR reference white is `~0.0203`.
  - **`HdrPolicy::Preserve` HLG (ITU-R BT.2100):** normalized scene-linear light in `[0.0, 1.0]`.
  This is documented explicitly on `SharpenOptions` and `SharpenOptions::threshold`.

### 3. Public API, parameter bounds, and default-off contract

- New public struct `ferrisma::pipeline::SharpenOptions` (`#[non_exhaustive]`, `Clone`, `Copy`, `Debug`, `PartialEq`), using ADR-0040 `with_*` builders and getters:
  - `sigma: f32` — Gaussian standard deviation in `[0.3, 10.0]` (`MIN_SIGMA = 0.3`, `MAX_SIGMA = 10.0`; default `1.0`). Below `0.3`, a 3σ discrete Gaussian collapses to a near-identity impulse; above `10.0`, the vertical support would exceed `VERTICAL_STACK_TAPS = 64`.
  - `amount: f32` — unsharp-mask gain in `(0.0, 5.0]` (`MAX_AMOUNT = 5.0`; default `0.5`). `amount <= 0.0` (including `0.0` and `-0.0`) is refused as a no-op under ADR-0042; callers disable sharpening with `None`.
  - `threshold: f32` — minimum absolute linear-light difference in `[0.0, 1.0]` (`MIN_THRESHOLD = 0.0`, `MAX_THRESHOLD = 1.0`; default `0.0`).
  - Non-finite (`NaN`, `±Inf`) or out-of-range values are refused with `ProcessingErrorKind::InvalidOptions` before opening or decoding any input bytes.
- `TransformOptions::sharpen(&self) -> Option<SharpenOptions>` / `with_sharpen(Option<SharpenOptions>)`: defaults to `None` (off).
- `ProcessingReport::sharpen: Option<SharpenOptions>`: reports the sharpening configuration that ran, or `None`.
- `Recipe::sharpen(&self) -> Option<SharpenOptions>` / `with_sharpen(Option<SharpenOptions>)`: defaults to `None`. Validated in `Recipe::validate()` before decoding. Canonical JSON v2 (`src/recipe/canonical.rs`) omits `"sharpen"` when `None` (keeping existing `RecipeHash` values 100% unchanged) and emits `"sharpen":{"amount":...,"sigma":...,"threshold":...}` (with `-0.0` normalized to `0`) when `Some`. Same-depth targets share `GroupMode::SharedQuantized` intermediates across formats, while mixed-depth sharpened recipes split by output depth (so 8-bit targets run `F32` SIMD and `>8`-bit targets promote to `F64Reference`), matching standalone `transcode` byte-for-byte.
- CLI (`src/cli.rs`): `--sharpen` (defaults `sigma=1.0, amount=0.5, threshold=0.0`), `--sharpen-sigma=<f32>`, `--sharpen-amount=<f32>`, `--sharpen-threshold=<f32>`. Each flag is single-use; `--sharpen-threshold=` without `--sharpen`, `--sharpen-sigma=`, or `--sharpen-amount=` is rejected before reading input (exit status 2); invalid or out-of-range values are rejected before opening input (exit status 2). The `report:` line prints `sharpen=none` or `sharpen=<sigma>:<amount>:<threshold>` immediately before `discarded=`.
- Node.js binding (`bindings/node`): `JsSharpenOptions` (`sigma?`, `amount?`, `threshold?`) exposed as optional `sharpen?: SharpenOptions` on both `TransformOptions` and `RecipeOptions`. Numeric bounds are validated in `f64` before narrowing to `f32` (and before input format detection or profile inspection) across single, batch, and recipe APIs, rejecting invalid values with `Status::InvalidArg`.

### 4. Streaming ring-buffer memory accounting

`LinearSharpenStream` (`f32`) and `QualitySharpenStream` (`f64`) store precomputed Gaussian weights in fixed-size stack arrays (`MAX_HALF_LEN = 31`, `MAX_KERNEL_LEN = 61`, zero unbudgeted heap allocations) and stream rows in output order using a bounded ring buffer charged to `MemoryBudget` (`engine_full_frame_intermediates = 0`):

- `orig_ring`: `(radius + 1).min(height)` rows of resized linear RGBA (`f32` or `f64`).
- `hblur_ring`: `(2 * radius + 1).min(height)` rows of horizontally Gaussian-blurred RGBA.
- `vblur_row` and `out_row`: 2 single-row scratch buffers.

Total managed sharpening buffer footprint for an `f32` image of width `W` and height `H >= 2r + 1` is `(3r + 4) * W * 16` bytes, i.e., strictly `O(radius * width)` independent of image height. For `sigma = 1.0` (`r = 3`) on a 1200-pixel-wide image, this is `13 * 1200 * 16 = 249,600` bytes (~244 KiB) regardless of image height.

### 5. Pipeline interactions (ADR-0042)

- **1:1 sRGB identity bypass:** Disabled whenever `sharpen.is_some()` so sharpening always executes and is never silently skipped (`KernelLevelReason` is not `Bypassed`).
- **`NativeYuvPolicy` (ADR-0046):** On AVIF-to-AVIF with `sharpen.is_some()`:
  - `NativeYuvPolicy::GammaDomainStrict` refuses with `ProcessingErrorKind::UnsupportedInput` and `RefusalReason::NativeYuvPrecondition` (never silently drops sharpening or silently switches domains).
  - `NativeYuvPolicy::GammaDomainOrFallback` routes explicitly to `ExecutionPath::LinearRgb` (`avoided_rgb_materialization_bytes = 0`), reported in `ProcessingReport`.
- **Parallel row pipeline (`src/parallel_execute.rs`):** When `plan.sharpen.is_some()`, vertical worker jobs write resized linear `f32` rows into `VerticalBuffer::Linear` buffers and recycle them through the driver; the driver feeds rows in order into `LinearSharpenStream` and quantizes each sharpened row, guaranteeing 100% byte-identity with sequential (`Threads::ONE`) execution.

### 6. Kernel architecture (`crates/ferrisma-kernels`)

- Added `add`, `sub`, `mul`, `select_ge`, and `blend_alpha` to the private `Lanes` trait across `Scalar`, `Neon`, `Avx2`, and `Avx512` (all using `core::arch` intrinsics; zero `asm!`).
- Implemented portable generic bodies `gaussian_horizontal_rgba<L: Lanes>` and `unsharp_mask_rgba<L: Lanes>` in `crates/ferrisma-kernels/src/body.rs`, exposed through `Kernels::gaussian_horizontal_rgba` and `Kernels::unsharp_mask_rgba`.
- `ferrisma` stays `#![forbid(unsafe_code)]`; `crates/ferrisma-kernels` unsafe budget updated to **384 blocks** (330 in `src/lanes.rs`, 54 in `src/dispatch.rs`), amended in [ADR-0020](0020-kernel-crate-and-isa-dispatch.md) and verified by `cargo xtask unsafe-kernels` and `cargo xtask assembly`.

## Consequences

- **Positive:**
  - Callers gain opt-in, halo-safe, format-consistent post-downscale sharpening across `transcode`, `Recipe`, CLI, and Node.js bindings without any change to default unsharpened outputs.
  - Streaming `O(radius * width)` memory accounting integrates cleanly with `MemoryBudget` and avoids full-frame materialization.
  - 0 ULP scalar-vs-SIMD parity across NEON and AVX2, plus byte-identity across thread counts and Recipe shared intermediates.
- **Negative / Costs:**
  - In multi-threaded single-image `parallel_execute` mode, ordered `LinearSharpenStream` + quantization currently runs on the driver thread, limiting multi-core speedup when sharpening is active on a single large image (measured below).
  - `threshold` operates in linear light rather than perceptual sRGB units, which requires smaller numerical values than perceptual tools like ImageMagick/Photoshop when targeting shadow noise.

## Alternatives considered

1. **Perceptual/display-domain unsharp mask (after sRGB/PQ/HLG encoding):** Rejected for the primary operator because it would require per-transfer handling across sRGB, PQ, and HLG, introduce display-gamma brightening bias on edges, and lose out-of-gamut linear headroom before sharpening.
2. **Fixed 3×3 Laplacian sharpening kernel:** Rejected because fixed-radius kernels cannot adapt cleanly across downscale factors or output resolutions and lack a continuous `sigma` control.
3. **Full-frame linear intermediate before sharpening:** Rejected because it violates ADR-0004's streaming memory contract (`O(width * height)` instead of `O(radius * width)`).
4. **Automatic sharpening on downscale (enabled by default):** Rejected because sharpening alters pixel values beyond ideal anti-aliased resampling and would break default-off reproducibility and caller expectations.

## Validation and benchmark evidence

### Correctness and parity
- **Cross-ISA kernel differential tests (`crates/ferrisma-kernels/tests/differential.rs`):** `gaussian_horizontal_and_unsharp_mask_are_bit_identical_across_all_levels` passes with **0 ULP bit-identity** on AArch64 NEON natively and x86-64 AVX2 under Rosetta 2 (`ROSETTA_ADVERTISE_AVX=1 cargo test --offline -p ferrisma-kernels --target x86_64-apple-darwin`).
- **Engine integration tests (`tests/sharpen.rs`):** 12 tests covering default-off bit-identity, edge contrast enhancement, `F32` vs `F64Reference` agreement (`<= 1` sRGB8 code), continuous soft-threshold boundary regressions (`[125,125,226,226]` 4×1→2×1 Area `threshold=0.13` and `[128,48,75,165,226,226,226,226]` 8×1→2×1 Area `threshold=0.1375056` verified on both native AArch64 NEON and Rosetta 2 x86-64 AVX2), sequential vs 4-thread parallel byte-identity, `Scalar` vs SIMD byte-identity, 1:1 identity bypass disablement, threshold suppression, straight-alpha halo safety under both `Area` and `Lanczos3`, streaming `MemoryBudget` accounting & `ResourceExhausted`, `Recipe` parity & canonical hash, CLI flags & exit status 2, invalid parameter refusal before decoding, multi-format output (PNG, WebP, JPEG XL, AVIF), `NativeYuvPolicy` strict refusal & explicit fallback, and pixel-level HDR (`Preserve` PQ, `Preserve` HLG, `ToneMapToSdr`) and Display P3 extended-gamut sharpening + linear-light threshold suppression.
- **Node.js binding tests (`bindings/node/test/smoke.test.cjs`):** 7 tests covering end-to-end sharpening and pre-inspection `f64` validation (`amount: 5.00000001`, `sigma: 0.29999999`, `threshold: 1.00000001`, `amount: 1e-50`, `amount: 0`) returning `InvalidArg` across `transcode`, `transcodeBatch`, `runRecipe`, and `runRecipeBatch`.
- **Safety & assembly gates:** `cargo xtask unsafe-kernels` (384 blocks, engine `#![forbid(unsafe_code)]`) and `cargo xtask assembly` (0 sites) pass.

### Batch throughput and visual-quality comparison vs. Sharp (historical pre-Dot2 baseline, 2026-12-21)

> **Historical note:** The 80-photograph Node batch throughput table below was measured on the earlier uncompensated `f32` horizontal/vertical Gaussian kernels prior to the compensated `Dot2` horizontal kernel and stack-tiled `f64` vertical pass. See the fresh release-mode throughput benchmark immediately below for current kernel timings.

Measured on **Apple M1 Ultra (`aarch64-apple-darwin`, NEON)** comparing Ferrisma (`bindings/node` release build, `transcodeBatch(..., 8)`) against **Sharp `0.35.6` (`libvips 8.18.8`)** (`UV_THREADPOOL_SIZE=8`, `sharp.cache(false)`, `sharp.concurrency(1)`, `pipelineColourspace("scrgb")` + `resize(800, 800, { fit: "inside", kernel: "lanczos3" })` + `toColourspace("srgb")` + `.sharpen({ sigma })` + `webp({ quality: 80, effort: 4 })`) over the **80-photograph corpus** (`target/ferrisma-assets/raw`, JPEG → 800×800 inside WebP q80 m4, 1 warmup + 5 timed passes, median):

| Engine & configuration | Batch median (ms) | Throughput (img/s) | Overhead vs unsharpened | Output bytes | Peak managed bytes (Ferrisma) |
| --- | ---: | ---: | ---: | ---: | ---: |
| Ferrisma unsharpened | 577.2 | 138.6 | baseline | 5,688,616 | 9,827,568 |
| Ferrisma `sharpen(sigma=1.0, amount=0.5, threshold=0.0)` *(pre-Dot2)* | 623.9 | 128.2 | +46.7 ms (+8.1%) | 7,042,694 | 9,993,968 (+166 KiB) |
| Ferrisma `sharpen(sigma=1.5, amount=0.75, threshold=0.02)` *(pre-Dot2)* | 627.0 | 127.6 | +49.8 ms (+8.6%) | 6,890,500 | 10,070,768 (+243 KiB) |
| Sharp `0.35.6` unsharpened | 667.8 | 119.8 | baseline | 5,446,274 | — |
| Sharp `0.35.6` `sharpen({ sigma: 1.0 })` | 879.8 | 90.9 | +211.9 ms (+31.7%) | 7,944,060 | — |
| Sharp `0.35.6` `sharpen({ sigma: 1.5 })` | 893.8 | 89.5 | +226.0 ms (+33.8%) | 8,228,772 | — |

On the pre-Dot2 baseline, Ferrisma's linear-light streaming sharpening added **+8.1%–8.6%** total batch wall time (vs. Sharp's **+31.7%–33.8%**, because `vips_sharpen` converts through CIELAB), giving **1.41×** higher sharpened throughput at `sigma = 1.0` (`128.2` vs `90.9 img/s`) and **1.43×** at `sigma = 1.5` (`127.6` vs `89.5 img/s`).

Visual quality & halo spot checks on matched 800 px downscales (`webpQuality: 100` / lossless raw compare):
- **Product photograph (`01_product_coffee_dripper.jpg`, 800×533):** Luminance Laplacian RMS rises from `9.38 → 13.41 (+43.0%)` with Ferrisma default `(sigma=1.0, amount=0.5)` vs. `9.35 → 19.21 (+105.3%)` with Sharp default `{ sigma: 1.0 }` (`m2=2.0`, stronger default gain, also reflected in the 12.8% larger q80 WebP batch output).
- **Typography / graphic poster (`71_graphic_typo_poster.jpg`, 533×800):** Luminance Laplacian RMS rises from `31.93 → 38.23 (+19.7%)` with Ferrisma vs. `32.38 → 41.89 (+29.4%)` with Sharp.
- **Transparent-edge halo test (128×128 → 64×64 constant opaque red `(200, 40, 40, 255)` over transparent yellow `(255, 255, 0, 0)`, `sigma = 1.5`):** Ferrisma produces **0 sRGB8 codes** max opaque RGB delta along the alpha boundary (alpha-normalized premultiplied USM), whereas Sharp `.sharpen({ sigma: 1.5, m2: 1.5 })` exhibits up to **32 sRGB8 codes** of edge halo shift.

### Release-mode throughput benchmark (current Dot2 + tiled `f64` vertical kernels, 2026-12-21)

Measured on **Apple M1 Ultra (`aarch64-apple-darwin`, 20 cores, NEON)** with `cargo test --offline --release -p ferrisma --no-default-features --features png-read --test sharpen bench_post_downscale_sharpening_throughput -- --ignored --nocapture`.

Workload: 2400×1600 → 1200×800 (`Lanczos3`, 0.96 MP 8-bit output, `Discard` sink isolating decode + transform, 7 runs, median):

| Configuration | Threads | Transform (ms) | Total (ms) | Overhead vs unsharpened (transform / total) | Peak managed bytes | Delta vs unsharpened |
| --- | ---: | ---: | ---: | --- | ---: | ---: |
| Unsharpened | 1 | 19.15 | 21.10 | baseline | 10,004,912 | baseline |
| Sharpen `sigma=1.0, amount=0.5, threshold=0.0` (`r=3`) | 1 | 29.57 | 31.53 | +10.42 ms (+54.4% / +49.4%) | 10,254,512 | +249,600 B (13 rows) |
| Sharpen `sigma=1.5, amount=0.75, threshold=0.02` (`r=5`) | 1 | 34.51 | 36.50 | +15.36 ms (+80.2% / +73.0%) | 10,369,712 | +364,800 B (19 rows) |
| Unsharpened | 20 (`Automatic`) | 2.90 | 5.74 | baseline | 13,604,912 | baseline |
| Sharpen `sigma=1.0, amount=0.5, threshold=0.0` (`r=3`) | 20 (`Automatic`) | 19.93 | 23.16 | +17.03 ms | 14,075,312 | +470,400 B |
| Sharpen `sigma=1.5, amount=0.75, threshold=0.02` (`r=5`) | 20 (`Automatic`) | 25.15 | 28.29 | +22.25 ms | 14,305,712 | +700,800 B |

For comparison, a full-frame `f32` RGBA intermediate at 1200×800 would require `15,360,000` bytes; the streaming ring buffer at `sigma=1.0` adds `249,600` bytes (`61.5×` smaller than full-frame).

## Review when

- Single-image multi-threaded sharpening latency becomes a measured bottleneck in real workloads (candidate optimization: offload horizontal Gaussian blur to vertical worker threads and parallelize vertical blur + unsharp mask + quantization over strip batches in `parallel_execute` while preserving exact ordered byte-identity).
- Real-world callers require a perceptual-domain threshold mode or per-variant `Recipe` sharpening overrides (e.g., different `sigma` per target width/density).
- AVX-512 default selection policy changes under ADR-0041 / `#245`.

## Amendment log

- **2026-12-21:** Initial accepted decision implementing issue #665 across `ferrisma-kernels`, `ferrisma` (`TransformOptions`, `fast_execute`, `parallel_execute`, `quality_execute`, `Recipe`, `cli`), and `bindings/node`.
