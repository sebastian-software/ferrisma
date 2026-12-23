# ADR-0046: Opt-in chroma-aware native AVIF YUV pipeline

- **Status:** Accepted
- **Date:** 2026-12-08
- **Last reviewed:** 2026-12-23
- **Supersedes:** None (extends [ADR-0011](0011-borrowed-planar-surface-contract.md) and resolves [ADR-0023](0023-decode-side-work-and-scaling-policy.md) decision 4 for AVIF native layouts)
- **Related:** [0004](0004-buffer-ownership-and-budget.md), [0011](0011-borrowed-planar-surface-contract.md), [0014](0014-linear-srgb-straight-alpha.md), [0015](0015-typed-output-color-signals.md), [0016](0016-working-color-space-and-transform-boundaries.md), [0023](0023-decode-side-work-and-scaling-policy.md), [0031](0031-workspace-libavif-input-experiment.md), [0037](0037-selectable-workspace-avif-encoder.md), [0042](0042-no-silent-loss-refuse-or-report.md), [0043](0043-formats-behave-alike.md), [0044](0044-no-assembly-acceleration-through-rust-intrinsics.md), [native AVIF YUV measurements](../benchmarks/native-avif-yuv-2026-12-08.md), issue #57

## Context

AV1 has no reduced-resolution decode. On the default AVIF-to-AVIF path,
`ferrisma-avif-read` decodes AV1 into libavif's internal YUV(A) planes, converts
them to a full-frame engine-managed RGB(A) buffer (`avifImageYUVToRGB` using
nearest-neighbor chroma upsampling), streams rows through linear-light sRGB
resampling, and hands quantized RGBA rows to `ferrisma-avif-write`, which
converts them back into YUV(A) planes (`avifImageRGBToYUV`).

For a 1920×2560 10-bit 4:2:0 photograph, that round-trip materializes
**28.13 MiB** of decoded 16-bit RGB pixels plus an encoder RGB conversion strip
and incurs a full YUV→RGB→YUV conversion even for a coordinate-only crop.
However, operating directly on native YCbCr planes is **not** semantically
identical to linear-light RGB resampling (ADR-0014, ADR-0023):

- Resampling in gamma-encoded YCbCr averages encoded luma rather than linear
  light, producing measurable high-contrast edge differences against the
  linear-light RGB oracle.
- Subsampled chroma planes (4:2:0, 4:2:2) carry explicit sample siting
  (`Unknown`/centered, `Vertical`/left, `Colocated`/top-left) and grid phase;
  truncating an odd crop origin or scaling chroma independently of luma shifts
  chroma relative to luma.
- Color metadata (H.273 CICP primaries/transfer/matrix, full/limited range, bit
  depth, chroma siting, and alpha association) must travel with the planes so
  nothing is silently reinterpreted (ADR-0015, ADR-0042).

ADR-0011 established the borrowed planar surface contract and deliberately
restricted it to even-origin crop-only views with no planar resize until a
chroma-aware quality policy was defined and measured. Issue #57 tracks defining,
implementing, and measuring that policy for AVIF-to-AVIF.

## Decision

### 1. Explicit opt-in policy (`NativeYuvPolicy`); default stays linear-light RGB

Add `NativeYuvPolicy` to `TransformOptions` (CLI `--native-yuv=disabled|strict|fallback`),
defaulting to `NativeYuvPolicy::Disabled`:

- **`Disabled` (default):** always executes the unchanged linear-light RGB
  working-space pipeline (`ExecutionPath::LinearRgb`). Native planar YUV is
  never auto-enabled silently.
- **`GammaDomainStrict`:** requires an eligible AVIF-to-AVIF native planar YUV
  path. Refuses non-AVIF input/output or external `EncoderBackend` with
  `ProcessingErrorKind::InvalidOptions`; refuses unmet AVIF preconditions with
  `ProcessingErrorKind::UnsupportedInput` and a typed `RefusalReason`
  (`ChromaPhaseRequiresResampling` or `NativeYuvPrecondition`). Never falls back
  silently to RGB.
- **`GammaDomainOrFallback`:** executes native planar YUV when every
  precondition is satisfied; otherwise reuses the already-parsed AVIF decoder
  (single container parse) and falls back explicitly to
  `ExecutionPath::LinearRgb`, reported in `ProcessingReport::execution_path`.

### 2. Native planar metadata and adapter boundary

- **`ferrisma-avif-read`** exposes `YuvFormat` (`Yuv444`, `Yuv422`, `Yuv420`,
  `Yuv400`), `YuvRange` (`Limited`, `Full`), `ChromaSamplePosition` (`Unknown`,
  `Vertical`, `Colocated`, `Reserved`), `YuvPlane<'a>`, `YuvFrame<'a>`, and
  `Decoder::decode_yuv(&mut self) -> Result<YuvFrame<'_>, ReadError>`.
  `decode_yuv` borrows `avifImage`'s decoded Y/U/V and optional alpha planes
  directly with their byte strides and exact CICP/range/siting/depth/alpha
  metadata, without calling `avifImageYUVToRGB` or allocating an RGB frame.
- **`ferrisma-avif-write`** adds `Chroma::Yuv422`, `YuvRange`,
  `ChromaSamplePosition`, `YuvConfig`, `required_yuv_frame_bytes`, and
  `YuvFrame` accepting row slices (`u8` bytes or `u16` samples validated against
  `2^depth - 1`) directly into `avifImage`'s pre-allocated YUV(A) planes with
  exact CICP, range, and chroma siting, avoiding the RGB conversion strip and
  `avifImageRGBToYUV`.
- The engine crate (`src/`) remains `#![forbid(unsafe_code)]`; all raw `avifImage`
  pointer access stays inside the two audited adapter crates.

### 3. Preconditions for native planar YUV admission

An AVIF-to-AVIF request using the built-in `libavif/aom` writer is eligible
only when every precondition holds:

1. **Color signal & no ICC transform:** container/bitstream consistency checks
   pass (`ContradictoryColorSignals`, matrix 10 constant-luminance refused,
   PQ/HLG refused as `HdrTransfer`, untagged input refused under `Strict`).
   Embedded ICC profiles cannot be applied in YCbCr and are ineligible. Only
   supported SDR YCbCr matrices (`1` BT.709, `2` Unspecified, `5` BT.470BG, `6`
   BT.601, `9` BT.2020 NCL) are admitted; Identity RGB (`0`) is ineligible.
2. **Chroma format & option match:** input is 3-plane color (`Yuv420`, `Yuv422`,
   or `Yuv444`; monochrome `Yuv400` is ineligible) and matches
   `AvifOptions::chroma()` (never ignoring an explicit chroma option, ADR-0042).
3. **Bit depth match:** input depth is 8, 10, or 12 and equals resolved
   `output_depth` (`BitDepth::FollowInput` matches automatically).
4. **Straight alpha or opaque:** premultiplied AVIF alpha requires
   un-premultiplication in RGB and is ineligible.
5. **Identity orientation:** `irot`/`imir` transforms are ineligible because
   rotating or mirroring subsampled planes alters chroma siting (including
   siting axes AV1 cannot signal).
6. **Defined chroma siting:** `Unknown` (centered), `Vertical` (left), or
   `Colocated` (top-left); `Reserved` (3) is refused.

Output AVIF preserves the input's depth, subsampling, range, CICP
(`primaries`/`transfer`/`matrix`, or sRGB `1/13` with input matrix/BT.601 under
`AssumeSrgbIfMissing`), chroma siting, and straight alpha.

### 4. Phase-correct crop and chroma-siting-aligned resize policy

- **Crop-only (`crop.width == target.width && crop.height == target.height`):**
  - When `crop.x % sub_x == 0 && crop.y % sub_y == 0` (`sub = (2, 2)` for 4:2:0,
    `(2, 1)` for 4:2:2, `(1, 1)` for 4:4:4), executes
    **`ExecutionPath::NativeYuvCropPassthrough`**: active row slices of Y, U,
    V, and optional alpha are forwarded directly from the borrowed decoded
    planes into `YuvFrame` with zero resampling, zero phase shift, and zero
    intermediate pixel allocations.
  - When the crop origin is odd on a subsampled axis, chroma phase cannot be
    preserved without resampling. It is **never silently shifted**:
    `GammaDomainStrict` refuses with `ProcessingErrorKind::UnsupportedInput` and
    `RefusalReason::ChromaPhaseRequiresResampling`; `GammaDomainOrFallback`
    routes explicitly to `ExecutionPath::LinearRgb`.
- **Resize (`crop.width != target.width || crop.height != target.height`):**
  - Executes **`ExecutionPath::NativeYuvPlanarResize`**: pure safe Rust
    separable resampling (`ResizeFilter::Lanczos3` or `ResizeFilter::Area`,
    `WorkingPrecision::F32` or `F64Reference`) over a budgeted horizontal-row
    ring cache.
  - Chroma coordinates are aligned to luma in luma-extent space using explicit
    chroma siting offset `δ` (`1.0` for centered 2×, `0.5` for cosited 2×,
    `0.5` for unsubsampled axes):
    `u_c(c_out) = (crop_origin + (S * c_out + δ) * (crop_len / out_len) - δ) / S`,
    with filter support clamped to source plane indices covering the crop
    (ADR-0003). This eliminates chroma-luma phase drift across `Centered`,
    `Vertical`, and `Colocated` sitings, odd dimensions, and arbitrary crop
    origins.
  - Straight alpha weights `(Y - Y_zero)` by alpha and `(Cb - C_mid, Cr - C_mid)`
    by block-averaged alpha before filtering, then divides by filtered alpha
    (emitting `Y_zero`/`C_mid` where filtered alpha is zero), preventing hidden
    color under `alpha == 0` from bleeding into edges and reporting
    `Discarded::HiddenColor` when discarded (ADR-0042).

### 5. Report and CLI observability

`ProcessingReport` adds three `#[non_exhaustive]` fields:

- `native_yuv_policy: NativeYuvPolicy`
- `execution_path: ExecutionPath` (`LinearRgb`, `NativeYuvCropPassthrough`, `NativeYuvPlanarResize`)
- `avoided_rgb_materialization_bytes: usize` (sum of avoided decoded RGB(A)
  full-frame bytes and avoided encoder RGB(A) conversion strip bytes; `0` on
  `LinearRgb`)

The CLI `report:` line emits `execution_path=`, `native_yuv_policy=`, and
`avoided_rgb_bytes=` before `discarded=` (preserving `discarded=` as the final
key).

## Consequences

+ Cuts peak engine-managed memory by **83–93%** on measured 8-bit and 10-bit
  4:2:0 AVIF-to-AVIF workloads by eliminating decoded RGB frames and encoder RGB
  conversion strips (`decoder_full_frame_buffers = 0`).
+ Eliminates YUV→RGB→YUV generation loss on even-origin crop-only AVIF edits
  (bit-exact plane passthrough at `quality = 100`) and preserves exact CICP,
  limited/full range, and AV1 chroma siting.
+ Reduces wall-clock time by **6–14%** on measured 10-bit 4:2:0 workloads even
  with a scalar planar resampler.
+ Keeps the default linear-light RGB pipeline 100% unchanged and guarantees
  zero silent chroma phase shifts or silent policy fallbacks.
- `NativeYuvPlanarResize` operates in gamma-encoded YCbCr and differs from the
  linear-light RGB reference on high-contrast edges (~42–44 dB PSNR, 0.993–0.998
  SSIM on measured photos); callers must opt in knowingly.
- `NativeYuvPlanarResize` runs a single-threaded scalar loop today; Lanczos3
  transform time alone is slightly above the NEON-accelerated RGB path, though
  total pipeline time is still lower due to avoided RGB conversions.
- Native YUV does not apply to oriented (`irot`/`imir`), ICC-profiled,
  premultiplied-alpha, monochrome, or depth-changing transcodes.

## Alternatives considered

- **Enable native YUV by default for AVIF-to-AVIF:** rejected. Gamma-domain
  resampling produces a measurably different image from the linear-light RGB
  oracle (ADR-0014, ADR-0023) and preserves source CICP/primaries rather than
  converting to sRGB.
- **Silently round odd crop origins to even coordinates or truncate `crop.x / 2`:**
  rejected under ADR-0011 and ADR-0042. Silent truncation shifts chroma by half
  a chroma sample (1 full luma pixel in 4:2:0).
- **Crop-only native YUV without planar resize:** considered, but real AVIF
  pipelines frequently resize 10-bit 4:2:0 inputs. Implementing both
  `NativeYuvCropPassthrough` and siting-aligned `NativeYuvPlanarResize` as
  distinct, observable `ExecutionPath` values gives callers full transparency
  and real measurements for both.
- **Support HDR (PQ/HLG) pass-through immediately:** deferred. ADR-0016 rule 7
  refuses PQ/HLG under every policy until HDR transfer and reference-white
  semantics are explicitly reviewed.

## Validation

- Unit tests in `crates/ferrisma-avif-read` (`decode_yuv_borrows_native_planes_with_metadata_for_8_10_12_bit_and_alpha`),
  `crates/ferrisma-avif-write` (`native_yuv_frame_encodes_without_rgb_strip_and_validates_bounds`),
  and `src/native_yuv.rs` (alignment checks, centered/vertical/colocated siting
  taps, crop-boundary clamping, parity with `quality::taps`).
- End-to-end integration suite `tests/native_avif_yuv.rs` covering 8-bit and
  10-bit 4:2:0/4:2:2 crop passthrough (bit-exact lossless plane comparison,
  limited/full range, `Unknown`/`Vertical`/`Colocated` siting, CICP & straight
  alpha), odd-origin crop refusal (`ChromaPhaseRequiresResampling`) and explicit
  fallback parity, siting-aligned planar resize (Lanczos3/Area, F32/F64,
  straight-alpha anti-bleed + `Discarded::HiddenColor`), single container parse
  count, precondition refusal/fallback matrix, budget/cancellation, and CLI
  flags/report keys.
- Exhaustive refusal coverage in `src/refusal_reason_tests.rs`.
- Empirical quality, timing, memory, and avoided-copy measurements recorded in
  [docs/benchmarks/native-avif-yuv-2026-12-08.md](../benchmarks/native-avif-yuv-2026-12-08.md)
  via `examples/native_avif_yuv_bench.rs`.

## Review when

- Real workloads show scalar `NativeYuvPlanarResize` transform time dominating
  over AOM encode time, motivating NEON/AVX2 intrinsics in `ferrisma-kernels`
  (ADR-0020, ADR-0044) or parallel planar row workers.
- HDR (PQ/HLG) crop-only passthrough is requested under a dedicated HDR policy.
- `Recipe` (`ADR-0045`) adds multi-output native YUV sharing across AVIF
  variants.

## Amendment log

- 2026-12-08 — Initial accepted record defining the opt-in chroma-aware native
  AVIF YUV pipeline, adapter boundary, phase-correct crop and siting-aligned
  resize rules, report observability, and benchmark evidence (issue #57).
- 2026-12-23 — **`YuvPlane` exposes rows only.** Its `bytes` slice covered the
  stride padding, which dav1d and libavif leave uninitialized. That is undefined
  behavior for a `&[u8]`, whether or not the padding is read. The plane now keeps
  `MaybeUninit<u8>` storage, its fields are private, and `row` and `row_slice`
  borrow active samples only; `width`, `height`, and `sample_bytes` are methods.
  Zeroing the planes at allocation was rejected because it costs every decode a
  write over the full planes. The native resize reads whole rows instead of single
  samples from the plane; its arithmetic is unchanged.
