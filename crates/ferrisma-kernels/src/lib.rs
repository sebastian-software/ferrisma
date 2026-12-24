//! Runtime-dispatched SIMD kernels for Ferrisma, behind a safe API
//! ([ADR-0020](../../docs/adr/0020-kernel-crate-and-isa-dispatch.md)).
//!
//! Every kernel is written once ([`body`]) against the internal
//! [`lanes::Lanes`] trait and instantiated per instruction-set level inside
//! a `#[target_feature]` entry. [`Kernels::best`] picks the highest level the
//! running machine supports up to [`DEFAULT_CEILING`] (AVX-512 on x86-64,
//! NEON on aarch64; ADR-0020 amendment of 2026-12-21, issue #245).
//! [`Kernels::with_ceiling`] (e.g. `IsaLevel::Avx2` or `IsaLevel::Scalar`)
//! and [`Kernels::for_level`] pin a lower level for cross-host byte pinning,
//! differential tests, benchmarks and bug reports.
//!
//! `unsafe` is confined to two modules: [`lanes`] (intrinsics and their
//! pointer loads and stores) and `dispatch` (calling a `#[target_feature]`
//! entry after runtime detection). Every other file is safe Rust.
//!
//! Kernels:
//!
//! - [`Kernels::horizontal_rgba`]: one row of a separable resample, four
//!   `f32` channels per pixel, with precomputed contiguous taps.
//! - [`Kernels::axpy`]: `acc += row * weight`, a single vertical resample step.
//! - [`Kernels::vertical_rgba`]: fused multi-row vertical resample
//!   `out[i] = sum_t rows[t][i] * weights[t]` fusing up to 4 vertical taps per
//!   `8 KiB` (`2048`-`f32`) column-strip pass (`40 KiB` working set across 5
//!   concurrent streams: 4 input strips + 1 output strip; writing `out` once
//!   for `<= 4` taps and making `ceil(taps / 4)` strip passes for deeper
//!   filters, reducing intermediate output read-modify-write traffic by up to
//!   4× relative to per-tap [`Kernels::axpy`] and improving locality on the
//!   measured ARM64 and x86-64 hosts).
//! - [`Kernels::vertical_rgba_add`]: accumulating variant
//!   `acc[i] += sum_t rows[t][i] * weights[t]`, allowing callers to chunk
//!   arbitrarily deep tap lists across fixed-size stack buffers with zero heap
//!   allocation.
//! - [`Kernels::srgb_to_linear`]: sign-preserving extended sRGB EOTF on `f32`
//!   samples, computed in `f64` lanes and returned as `f64` so callers can
//!   apply a primaries matrix and alpha premultiplication before narrowing once.
//! - [`Kernels::linear_to_srgb_u16`]: sRGB OETF and half-away-from-zero
//!   quantization to `0..=max` (`u16`), computed in `f64` lanes.
//! - [`Kernels::linear_rgba_to_srgb8_opaque`]: the same encoding at 8 bits for
//!   rows of opaque RGBA pixels, computed in `f32` lanes.
//! - [`Kernels::pq_eotf_unit`], [`Kernels::pq_eotf_unit_f64`],
//!   [`Kernels::pq_oetf_unit_f64`], [`Kernels::hlg_inverse_oetf`], and
//!   [`Kernels::pow_positive_f64`]: high-precision `f64`-lane SMPTE ST 2084
//!   (PQ) and ITU-R BT.2100 (HLG) transfer and positive-base power kernels for
//!   HDR pass-through and BT.2408 tone mapping.
//! - [`Kernels::linear_to_pq_u16`] and [`Kernels::linear_to_hlg_u16`]: PQ and
//!   HLG OETF with half-away-from-zero quantization to `0..=max` (`u16`) and
//!   exact `f64` half-code tie refinement.
//! - [`Kernels::yuv_u8_to_rgb_u8_row`] and [`Kernels::yuv_u16_to_rgb_u16_row`]: planar
//!   YUV with optional alpha to packed RGB(A), bit-identical to `libavif`'s
//!   nearest-neighbor `avifImageYUVToRGB` at every ISA level.
//!
//! Equivalence: `axpy`, `vertical_rgba`, `vertical_rgba_add`,
//! `linear_to_srgb_u16`, `linear_rgba_to_srgb8_opaque`, `linear_to_pq_u16`, and
//! `linear_to_hlg_u16` are bit-identical at every ISA level (`vertical_rgba` and chunked
//! `vertical_rgba_add` also match zeroing `out` followed by per-tap `axpy`
//! bit for bit, and the `linear_to_*_u16` kernels match the exact `f64` OETF
//! on every finite `f32` and `max`). The `f64`-output HDR kernels
//! (`pq_eotf_unit`, `pq_eotf_unit_f64`, `pq_oetf_unit_f64`, `hlg_inverse_oetf`,
//! `pow_positive_f64`) are bit-identical across SIMD levels and stay within
//! `< 2e-13` relative error (`< 4e-14` absolute for `pq_oetf_unit_f64`) of the
//! scalar `f64::powf`/`exp` reference so engine callers can narrow to `f32`
//! with exact tie refinement. For in-range inputs `[-1, 1]` (the
//! polynomial path, including tails and in-range lanes of mixed-range vectors),
//! `srgb_to_linear` is bit-identical in full `f64` across all SIMD levels
//! (`Neon`, `Avx2`, `Avx512`) and agrees within `< 1.4e-10` relative error
//! (`<= 1` ULP when narrowed to `f32`) against `Scalar` (which uses separate
//! `a * b + c` to avoid software `libm::fma` on baseline x86-64) and against
//! exact `f64::powf`; outside `[-1, 1]`, every level delegates to the target's
//! `f64::powf` (bit-identical across every ISA level on the same target,
//! subject to platform `libm` differences across targets). `horizontal_rgba`
//! is bit-identical between `Scalar` and `Neon` (`Neon` pipelines four
//! independent output pixels with `vfmaq_laneq_f32` in exact sequential tap
//! order); `Avx2` and `Avx512` pipeline two independent output pixels while
//! preserving each pixel's exact `SLOTS`-strided (`2`- and `4`-tap)
//! accumulation order (bit-identical to single-pixel evaluation at the same
//! ISA level, differing from `Scalar` by rounding only and bounded by the
//! differential tests).

// Kernel bodies and `Lanes` methods must inline into their
// `#[target_feature]` entry; otherwise intrinsics are compiled as calls
// outside the feature context (verified with `--emit=asm`, ADR-0020).
#![allow(clippy::inline_always)]

mod body;
mod dispatch;
mod lanes;
mod rgb_to_yuv;
mod yuv_to_rgb;

use std::fmt;
use std::mem::MaybeUninit;
use std::ops::RangeInclusive;
use std::sync::OnceLock;

/// Instruction-set levels in ascending order. A level a machine supports
/// but this crate does not implement falls back to the next lower one
/// (reason [`LevelReason::Fallback`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[non_exhaustive]
pub enum IsaLevel {
    /// Portable Rust, the reference body.
    Scalar,
    /// 128-bit Advanced SIMD (aarch64 baseline).
    Neon,
    /// Scalable vectors, aarch64. Detected but not implemented: the scalar
    /// body compiled for SVE2 measured slower than `Neon` on Neoverse
    /// (ADR-0020), and stable Rust has no SVE intrinsics.
    Sve2,
    /// 256-bit AVX2 with FMA (x86-64-v3).
    Avx2,
    /// 512-bit AVX-512 F/BW/CD/DQ/VL with FMA (x86-64-v4).
    Avx512,
}

impl IsaLevel {
    /// Whether this crate has kernels for the level.
    #[must_use]
    pub const fn is_implemented(self) -> bool {
        matches!(self, Self::Scalar | Self::Neon | Self::Avx2 | Self::Avx512)
    }

    /// Short lowercase name for reports and logs.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Scalar => "scalar",
            Self::Neon => "neon",
            Self::Sve2 => "sve2",
            Self::Avx2 => "avx2",
            Self::Avx512 => "avx512",
        }
    }
}

impl fmt::Display for IsaLevel {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.name())
    }
}

/// Why a level was chosen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum LevelReason {
    /// The highest level of the machine, and it is implemented.
    Detected,
    /// The machine supports more, but that level is not implemented.
    Fallback,
    /// Limited by a caller-supplied ceiling.
    Ceiling,
    /// Limited by [`DEFAULT_CEILING`]: the machine supports an implemented
    /// level above the v1.0 scope, which runs only on explicit request.
    DefaultCeiling,
}

/// The highest level [`Kernels::best`] selects: `Avx512` on x86-64 and `Neon`
/// on aarch64 (ADR-0020 amendment of 2026-12-21, issue #245; previously capped
/// at `Avx2` under decision D6 until hosted AVX-512 differential tests and
/// A/B benchmarks completed). Callers that require identical `f32` bytes
/// across mixed AVX2/AVX-512 x86-64 hosts can pin [`IsaLevel::Avx2`] via
/// [`Kernels::with_ceiling`] or use `WorkingPrecision::F64Reference`.
pub const DEFAULT_CEILING: IsaLevel = if cfg!(target_arch = "aarch64") {
    IsaLevel::Neon
} else {
    IsaLevel::Avx512
};

/// The highest implemented level not above `ceiling` that `supported`
/// accepts. `supported` is injected so that tests can model machines this
/// host is not.
fn pick(ceiling: IsaLevel, supported: impl Fn(IsaLevel) -> bool) -> IsaLevel {
    [
        IsaLevel::Avx512,
        IsaLevel::Avx2,
        IsaLevel::Sve2,
        IsaLevel::Neon,
    ]
    .into_iter()
    .find(|&level| level <= ceiling && level.is_implemented() && supported(level))
    .unwrap_or(IsaLevel::Scalar)
}

/// Level and reason for an explicit `ceiling`, or for [`DEFAULT_CEILING`]
/// when `ceiling` is `None`, on a machine whose highest level is `machine`.
fn select(
    ceiling: Option<IsaLevel>,
    machine: IsaLevel,
    supported: impl Fn(IsaLevel) -> bool,
) -> (IsaLevel, LevelReason) {
    let explicit = ceiling.unwrap_or(IsaLevel::Avx512);
    let level = pick(ceiling.unwrap_or(DEFAULT_CEILING), &supported);
    let reason = if ceiling.is_none() && level != pick(explicit, &supported) {
        LevelReason::DefaultCeiling
    } else if explicit < machine {
        LevelReason::Ceiling
    } else if level == machine {
        LevelReason::Detected
    } else {
        LevelReason::Fallback
    };
    (level, reason)
}

/// The highest level the running machine supports, implemented or not.
/// Detected once and cached.
#[must_use]
pub fn machine_level() -> IsaLevel {
    static LEVEL: OnceLock<IsaLevel> = OnceLock::new();
    *LEVEL.get_or_init(dispatch::detect_machine)
}

/// Whether the running machine can execute `level`.
#[must_use]
pub fn supports(level: IsaLevel) -> bool {
    dispatch::supports(level)
}

/// Errors of the safe API: shapes that do not match the declared taps, or
/// non-finite samples where finite input is required.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KernelError {
    /// The level is not implemented or not supported by this machine.
    UnsupportedLevel(IsaLevel),
    /// A tap refers outside the source row, or the tap tables are malformed.
    InvalidTaps,
    /// Slice lengths do not match the kernel's declared shapes.
    LengthMismatch,
    /// A sample was `NaN` or infinite where the kernel requires finite input.
    NonFiniteSample,
}

impl fmt::Display for KernelError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnsupportedLevel(level) => {
                write!(formatter, "kernel level {level} is unavailable")
            }
            Self::InvalidTaps => formatter.write_str("invalid resample taps"),
            Self::LengthMismatch => formatter.write_str("kernel slice lengths do not match"),
            Self::NonFiniteSample => formatter.write_str("kernel sample is not finite"),
        }
    }
}

impl std::error::Error for KernelError {}

/// Validated taps of one resample axis: output position `i` reads source
/// pixels `starts[i] .. starts[i] + n` with the `n` contiguous weights
/// `weights[offsets[i] .. offsets[i + 1]]`.
#[derive(Clone, Debug)]
pub struct Taps {
    source_pixels: usize,
    starts: Vec<u32>,
    offsets: Vec<u32>,
    weights: Vec<f32>,
    max_run: u32,
}

impl Taps {
    /// Validate a tap table against the number of source pixels per row.
    ///
    /// # Errors
    /// [`KernelError::InvalidTaps`] if offsets are not ascending from 0 to
    /// `weights.len()`, or any tap run leaves the source row.
    pub fn new(
        source_pixels: usize,
        starts: Vec<u32>,
        offsets: Vec<u32>,
        weights: Vec<f32>,
    ) -> Result<Self, KernelError> {
        if offsets.len() != starts.len() + 1
            || offsets.first() != Some(&0)
            || usize::try_from(*offsets.last().unwrap_or(&0)).ok() != Some(weights.len())
        {
            return Err(KernelError::InvalidTaps);
        }
        let mut max_run = 0_u32;
        for (position, &start) in starts.iter().enumerate() {
            let (begin, end) = (offsets[position], offsets[position + 1]);
            let count = end.checked_sub(begin).ok_or(KernelError::InvalidTaps)?;
            max_run = max_run.max(count);
            let last = usize::try_from(start)
                .ok()
                .and_then(|start| start.checked_add(usize::try_from(count).ok()?))
                .ok_or(KernelError::InvalidTaps)?;
            if last > source_pixels {
                return Err(KernelError::InvalidTaps);
            }
        }
        Ok(Self {
            source_pixels,
            starts,
            offsets,
            weights,
            max_run,
        })
    }

    /// Number of output positions.
    #[must_use]
    pub fn outputs(&self) -> usize {
        self.starts.len()
    }

    /// Number of source pixels per row these taps were validated for.
    #[must_use]
    pub fn source_pixels(&self) -> usize {
        self.source_pixels
    }
}

/// Chroma subsampling layout for [`Kernels::rgb_u8_to_yuv_u8`],
/// [`Kernels::rgb_u8_to_yuv_u16`], [`Kernels::rgb_u16_to_yuv_u16`],
/// [`Kernels::yuv_u8_to_rgb_u8_row`], and [`Kernels::yuv_u16_to_rgb_u16_row`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum YuvChroma {
    /// Full-resolution chroma (`width` by `height`).
    Yuv444,
    /// Horizontally 2x subsampled chroma (`ceil(width / 2)` by `height`).
    Yuv422,
    /// Horizontally and vertically 2x subsampled chroma (`ceil(width / 2)` by
    /// `ceil(height / 2)`).
    Yuv420,
}

impl YuvChroma {
    const fn chroma_dimensions(self, width: usize, height: usize) -> (usize, usize) {
        match self {
            Self::Yuv444 => (width, height),
            Self::Yuv422 => (width.div_ceil(2), height),
            Self::Yuv420 => (width.div_ceil(2), height.div_ceil(2)),
        }
    }
}

/// Matrix and quantization parameters for RGB-to-YUV conversion matching
/// `libavif`'s `avifReformatState` (`AVIF_REFORMAT_MODE_YUV_COEFFICIENTS`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RgbToYuvParams {
    /// Red luma coefficient `Kr`.
    pub kr: f32,
    /// Green luma coefficient `Kg = 1.0 - Kr - Kb`.
    pub kg: f32,
    /// Blue luma coefficient `Kb`.
    pub kb: f32,
    /// Maximum input RGB sample value as `f32` (`255.0`, `1023.0`, or `4095.0`).
    pub rgb_max: f32,
    /// Luma quantization range (`219 << (depth - 8)` limited, `(1 << depth) - 1` full).
    pub range_y: f32,
    /// Luma quantization bias (`16 << (depth - 8)` limited, `0.0` full).
    pub bias_y: f32,
    /// Chroma quantization range (`224 << (depth - 8)` limited, `(1 << depth) - 1` full).
    pub range_uv: f32,
    /// Chroma quantization bias (`1 << (depth - 1)`).
    pub bias_uv: f32,
    /// Maximum output YUV sample value (`255`, `1023`, or `4095`).
    pub yuv_max: u16,
    /// Output chroma subsampling layout.
    pub chroma: YuvChroma,
    /// Packed input channels per pixel: `3` (RGB) or `4` (RGBA, alpha ignored).
    pub channels: u8,
}

/// Borrowed strided RGB or RGBA input plane for RGB-to-YUV conversion.
#[derive(Clone, Copy, Debug)]
pub struct RgbPlane<'a, T> {
    /// Interleaved RGB or RGBA samples, row-major with row stride `stride` samples.
    pub data: &'a [T],
    /// Distance in samples between consecutive rows (`>= width * channels`).
    pub stride: usize,
    /// Image width in pixels.
    pub width: usize,
    /// Image height in pixels.
    pub height: usize,
}

/// Mutable strided Y, U, and V output planes for RGB-to-YUV conversion.
///
/// Output planes use [`MaybeUninit`] so callers can write directly into freshly
/// allocated codec buffers (such as `libavif`'s `malloc`-backed planes) without
/// pre-initializing pixels or row-stride padding. Every pixel within
/// `width × height` (for `y`) and `chroma_width × chroma_height` (for `u`/`v`)
/// is initialized on return.
#[derive(Debug)]
pub struct YuvPlanesMut<'a, T> {
    /// Luma plane samples, row-major with stride `y_stride` samples.
    pub y: &'a mut [MaybeUninit<T>],
    /// Distance in samples between consecutive `y` rows (`>= width`).
    pub y_stride: usize,
    /// Cb (`U`) plane samples, row-major with stride `u_stride` samples.
    pub u: &'a mut [MaybeUninit<T>],
    /// Distance in samples between consecutive `u` rows (`>= chroma_width`).
    pub u_stride: usize,
    /// Cr (`V`) plane samples, row-major with stride `v_stride` samples.
    pub v: &'a mut [MaybeUninit<T>],
    /// Distance in samples between consecutive `v` rows (`>= chroma_width`).
    pub v_stride: usize,
}

/// Matrix and quantization parameters for YUV-to-RGB conversion matching
/// `libavif`'s `avifReformatState` (`AVIF_REFORMAT_MODE_YUV_COEFFICIENTS`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct YuvToRgbParams {
    /// Red luma coefficient `Kr`.
    pub kr: f32,
    /// Green luma coefficient `Kg = 1.0 - Kr - Kb`.
    pub kg: f32,
    /// Blue luma coefficient `Kb`.
    pub kb: f32,
    /// Luma quantization range (`219 << (depth - 8)` limited, `(1 << depth) - 1` full).
    pub range_y: f32,
    /// Luma quantization bias (`16 << (depth - 8)` limited, `0.0` full).
    pub bias_y: f32,
    /// Chroma quantization range (`224 << (depth - 8)` limited, `(1 << depth) - 1` full).
    pub range_uv: f32,
    /// Chroma quantization bias (`1 << (depth - 1)`).
    pub bias_uv: f32,
    /// Maximum input sample value: `255` for `u8` samples (the only value
    /// accepted), `1023` or `4095` for `u16`. Larger color codes are clamped to
    /// it, as `libavif` does.
    pub yuv_max: u16,
    /// Maximum output sample value (`255` or `65535`).
    pub rgb_max: u16,
    /// Chroma subsampling layout; subsampled chroma is repeated
    /// (nearest-neighbor upsampling).
    pub chroma: YuvChroma,
    /// Interleaved output channels: `3` (RGB) or `4` (RGBA).
    pub channels: u8,
}

/// Borrowed Y, U, V, and optional alpha samples of one output row for
/// YUV-to-RGB conversion.
///
/// The slices hold the row's samples only. Decoders leave the bytes between
/// rows (stride padding) uninitialized, so the conversion takes rows instead of
/// strided planes: a caller never needs a slice that covers padding.
#[derive(Clone, Copy, Debug)]
pub struct YuvRow<'a, T> {
    /// Luma samples; their count is the row's width in pixels.
    pub y: &'a [T],
    /// Cb (`U`) samples: `width`, or `width.div_ceil(2)` if subsampled.
    pub u: &'a [T],
    /// Cr (`V`) samples, as many as `u`.
    pub v: &'a [T],
    /// Full-range straight alpha for four-channel output, `width` samples.
    /// `None` writes opaque alpha. Three-channel output accepts only `None`, so
    /// alpha is never dropped silently.
    pub alpha: Option<&'a [T]>,
}

fn validate_yuv_to_rgb<T>(
    params: &YuvToRgbParams,
    src: &YuvRow<'_, T>,
    out_len: usize,
    yuv_max: RangeInclusive<u16>,
    max_sample: u16,
) -> Result<(), KernelError> {
    if !matches!(params.channels, 3 | 4)
        || !yuv_max.contains(&params.yuv_max)
        || params.rgb_max > max_sample
        || (params.channels == 3 && src.alpha.is_some())
    {
        return Err(KernelError::LengthMismatch);
    }
    // Bounding every scale keeps all intermediate values finite.
    let scale = |value: f32| value.is_finite() && value.abs() <= 65_536.0;
    if !(scale(params.kr)
        && scale(params.kb)
        && scale(params.kg)
        && params.kg.abs() >= f32::EPSILON
        && scale(params.bias_y)
        && scale(params.bias_uv)
        && scale(params.range_y)
        && params.range_y >= 1.0
        && scale(params.range_uv)
        && params.range_uv >= 1.0)
    {
        return Err(KernelError::NonFiniteSample);
    }
    let width = src.y.len();
    let (chroma_width, _) = params.chroma.chroma_dimensions(width, 1);
    if Some(out_len) != width.checked_mul(usize::from(params.channels))
        || src.u.len() != chroma_width
        || src.v.len() != chroma_width
        || src.alpha.is_some_and(|alpha| alpha.len() != width)
    {
        return Err(KernelError::LengthMismatch);
    }
    Ok(())
}

fn validate_plane_len(len: usize, stride: usize, min_row: usize, height: usize) -> bool {
    if height == 0 || min_row == 0 {
        return true;
    }
    if stride < min_row {
        return false;
    }
    (height - 1)
        .checked_mul(stride)
        .and_then(|rows| rows.checked_add(min_row))
        .is_some_and(|needed| len >= needed)
}

fn validate_rgb_to_yuv<S, D>(
    params: &RgbToYuvParams,
    src: &RgbPlane<'_, S>,
    dst: &YuvPlanesMut<'_, D>,
    max_dst_cap: u16,
) -> Result<(), KernelError> {
    if !matches!(params.channels, 3 | 4) || params.yuv_max > max_dst_cap {
        return Err(KernelError::LengthMismatch);
    }
    if !(params.kr.is_finite()
        && params.kg.is_finite()
        && params.kb.is_finite()
        && params.rgb_max.is_finite()
        && params.rgb_max > 0.0
        && params.range_y.is_finite()
        && params.bias_y.is_finite()
        && params.range_uv.is_finite()
        && params.bias_uv.is_finite()
        && (1.0_f32 - params.kb) != 0.0
        && (1.0_f32 - params.kr) != 0.0)
    {
        return Err(KernelError::NonFiniteSample);
    }
    let Some(min_src_row) = src.width.checked_mul(usize::from(params.channels)) else {
        return Err(KernelError::LengthMismatch);
    };
    let (cw, ch) = params.chroma.chroma_dimensions(src.width, src.height);
    if !validate_plane_len(src.data.len(), src.stride, min_src_row, src.height)
        || !validate_plane_len(dst.y.len(), dst.y_stride, src.width, src.height)
        || !validate_plane_len(dst.u.len(), dst.u_stride, cw, ch)
        || !validate_plane_len(dst.v.len(), dst.v_stride, cw, ch)
    {
        return Err(KernelError::LengthMismatch);
    }
    Ok(())
}

/// A table of kernels for one instruction-set level.
#[derive(Clone, Copy)]
pub struct Kernels {
    level: IsaLevel,
    reason: LevelReason,
    table: dispatch::Table,
}

impl fmt::Debug for Kernels {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Kernels")
            .field("level", &self.level)
            .field("reason", &self.reason)
            .finish_non_exhaustive()
    }
}

impl Kernels {
    /// The highest implemented level this machine supports, up to
    /// [`DEFAULT_CEILING`] (`Avx512` on x86-64, `Neon` on aarch64).
    #[must_use]
    pub fn best() -> Self {
        Self::selected(None)
    }

    /// The highest implemented, supported level not above `ceiling`. An
    /// explicit ceiling may cap an AVX-512 host to `IsaLevel::Avx2` or
    /// `IsaLevel::Scalar` (reporting [`LevelReason::Ceiling`]), or exceed
    /// [`DEFAULT_CEILING`] if future higher levels are gated behind it.
    #[must_use]
    pub fn with_ceiling(ceiling: IsaLevel) -> Self {
        Self::selected(Some(ceiling))
    }

    fn selected(ceiling: Option<IsaLevel>) -> Self {
        let (level, reason) = select(ceiling, machine_level(), supports);
        Self {
            level,
            reason,
            table: dispatch::table(level).unwrap_or_else(dispatch::scalar_table),
        }
    }

    /// Exactly `level`.
    ///
    /// # Errors
    /// [`KernelError::UnsupportedLevel`] if the level is not implemented or
    /// the machine cannot run it.
    pub fn for_level(level: IsaLevel) -> Result<Self, KernelError> {
        let table = dispatch::table(level).ok_or(KernelError::UnsupportedLevel(level))?;
        Ok(Self {
            level,
            reason: if level == machine_level() {
                LevelReason::Detected
            } else {
                LevelReason::Ceiling
            },
            table,
        })
    }

    /// Every implemented level the running machine supports, ascending.
    #[must_use]
    pub fn available() -> Vec<Self> {
        [
            IsaLevel::Scalar,
            IsaLevel::Neon,
            IsaLevel::Sve2,
            IsaLevel::Avx2,
            IsaLevel::Avx512,
        ]
        .into_iter()
        .filter_map(|level| Self::for_level(level).ok())
        .collect()
    }

    /// The selected kernel level.
    #[must_use]
    pub fn level(&self) -> IsaLevel {
        self.level
    }

    /// Why the level was selected.
    #[must_use]
    pub fn reason(&self) -> LevelReason {
        self.reason
    }

    /// Resample one row: `out[i] = sum_k weights[k] * source[start_i + k]`
    /// per channel, four `f32` channels per pixel, taps summed in order.
    ///
    /// # Errors
    /// [`KernelError::LengthMismatch`] unless `source` holds
    /// `taps.source_pixels() * 4` and `out` holds `taps.outputs() * 4` values.
    pub fn horizontal_rgba(
        &self,
        source: &[f32],
        taps: &Taps,
        out: &mut [f32],
    ) -> Result<(), KernelError> {
        if Some(source.len()) != taps.source_pixels.checked_mul(4)
            || Some(out.len()) != taps.outputs().checked_mul(4)
        {
            return Err(KernelError::LengthMismatch);
        }
        (self.table.horizontal_rgba)(source, taps, out);
        Ok(())
    }

    /// `acc[i] = row[i].mul_add(weight, acc[i])` for every element.
    ///
    /// # Errors
    /// [`KernelError::LengthMismatch`] if the slices differ in length.
    pub fn axpy(&self, acc: &mut [f32], row: &[f32], weight: f32) -> Result<(), KernelError> {
        if acc.len() != row.len() {
            return Err(KernelError::LengthMismatch);
        }
        (self.table.axpy)(acc, row, weight);
        Ok(())
    }

    /// Fused multi-row vertical resample:
    /// `out[i] = sum_t rows[t][i] * weights[t]` accumulated in exact tap order
    /// `0..rows.len()` with fused multiply-add starting from `0.0`.
    /// Bit-identical to zeroing `out` and calling [`Self::axpy`] for each
    /// `(row, weight)` in order at every ISA level.
    ///
    /// # Errors
    /// [`KernelError::LengthMismatch`] if `rows.len() != weights.len()` or any
    /// row differs in length from `out`.
    pub fn vertical_rgba(
        &self,
        rows: &[&[f32]],
        weights: &[f32],
        out: &mut [f32],
    ) -> Result<(), KernelError> {
        if rows.len() != weights.len() || rows.iter().any(|row| row.len() != out.len()) {
            return Err(KernelError::LengthMismatch);
        }
        if rows.is_empty() {
            out.fill(0.0);
            return Ok(());
        }
        if out.is_empty() {
            return Ok(());
        }
        (self.table.vertical_rgba)(rows, weights, out);
        Ok(())
    }

    /// Accumulate a chunk of vertical rows into an existing accumulator:
    /// `acc[i] += sum_t rows[t][i] * weights[t]` in exact tap order
    /// `0..rows.len()` with fused multiply-add. Bit-identical to calling
    /// [`Self::axpy`] for each `(row, weight)` in order at every ISA level;
    /// empty `rows` is a no-op that leaves `acc` unchanged.
    ///
    /// # Errors
    /// [`KernelError::LengthMismatch`] if `rows.len() != weights.len()` or any
    /// row differs in length from `acc`.
    pub fn vertical_rgba_add(
        &self,
        rows: &[&[f32]],
        weights: &[f32],
        acc: &mut [f32],
    ) -> Result<(), KernelError> {
        if rows.len() != weights.len() || rows.iter().any(|row| row.len() != acc.len()) {
            return Err(KernelError::LengthMismatch);
        }
        if rows.is_empty() || acc.is_empty() {
            return Ok(());
        }
        (self.table.vertical_rgba_add)(rows, weights, acc);
        Ok(())
    }

    /// Sign-preserving extended sRGB electro-optical transfer function:
    /// `dst[i] = decode_srgb(f64::from(src[i]))` for every sample, returned in
    /// `f64` so callers can apply primaries matrices and alpha premultiplication
    /// before narrowing once to `f32`. Samples in `[-1, 1]` run a vectorized
    /// `f64` minimax polynomial (`< 1.4e-10` relative error) that is
    /// bit-identical across SIMD levels (including tails and in-range lanes of
    /// mixed-range vectors) and within `< 1.4e-10` relative error of `Scalar`
    /// and exact `f64::powf`. Samples outside `[-1, 1]` delegate to the
    /// target's `f64::powf` (bit-identical across every ISA level on the same
    /// target and exact against the target-local `f64::powf` oracle).
    ///
    /// # Errors
    /// [`KernelError::LengthMismatch`] if `src` and `dst` differ in length.
    pub fn srgb_to_linear(&self, src: &[f32], dst: &mut [f64]) -> Result<(), KernelError> {
        if src.len() != dst.len() {
            return Err(KernelError::LengthMismatch);
        }
        (self.table.srgb_to_linear)(src, dst);
        Ok(())
    }

    /// Clamp finite linear-light samples to `[0, 1]`, apply the sRGB OETF in
    /// `f64` lanes, scale by `max` (`2^depth - 1`) and round half away from
    /// zero to `u16`. Any lane whose polynomial value lies inside the half-code
    /// guard band around `k + 0.5` is refined with the exact `f64` OETF, so the
    /// output is bit-identical across every ISA level and matches the exact
    /// `f64` reference for every finite `f32` and `max`.
    ///
    /// # Errors
    /// [`KernelError::LengthMismatch`] if `linear` and `out` differ in length.
    /// [`KernelError::NonFiniteSample`] if any sample in `linear` is `NaN` or
    /// infinite.
    pub fn linear_to_srgb_u16(
        &self,
        linear: &[f32],
        max: u16,
        out: &mut [u16],
    ) -> Result<(), KernelError> {
        if linear.len() != out.len() {
            return Err(KernelError::LengthMismatch);
        }
        let mut max_bits = 0_u32;
        for &sample in linear {
            max_bits = max_bits.max(sample.to_bits() & 0x7FFF_FFFF);
        }
        if max_bits >= 0x7F80_0000 {
            return Err(KernelError::NonFiniteSample);
        }
        (self.table.linear_to_srgb_u16)(linear, max, out);
        Ok(())
    }

    /// Encode rows of opaque linear-light RGBA samples to sRGB8 RGBA: clamp the
    /// color channels to `[0, 1]`, apply the sRGB OETF, scale by 255, round half
    /// away from zero, and set alpha to 255. The fourth input channel must be
    /// finite; its value is ignored.
    ///
    /// The SIMD levels evaluate a polynomial in `f32` lanes and hand every lane
    /// that is near a code boundary to the `f64` reference, so the output is
    /// bit-identical at every ISA level and to the reference.
    ///
    /// # Errors
    /// [`KernelError::LengthMismatch`] if `linear` and `out` differ in length
    /// or do not hold whole pixels.
    /// [`KernelError::NonFiniteSample`] if any sample in `linear` is `NaN` or
    /// infinite.
    pub fn linear_rgba_to_srgb8_opaque(
        &self,
        linear: &[f32],
        out: &mut [u8],
    ) -> Result<(), KernelError> {
        if linear.len() != out.len() || !linear.len().is_multiple_of(4) {
            return Err(KernelError::LengthMismatch);
        }
        let mut max_bits = 0_u32;
        for &sample in linear {
            max_bits = max_bits.max(sample.to_bits() & 0x7FFF_FFFF);
        }
        if max_bits >= 0x7F80_0000 {
            return Err(KernelError::NonFiniteSample);
        }
        (self.table.linear_rgba_to_srgb8_opaque)(linear, out);
        Ok(())
    }

    /// Normalized SMPTE ST 2084 PQ EOTF (`[0, 1] -> [0, 1]`, where `1.0` equals
    /// `10,000` cd/m²) on `f32` samples returning `f64`, evaluated in `f64`
    /// SIMD lanes (`< 5e-11` relative error for all normal `f32` outputs,
    /// `< 2e-13` for `e >= 1e-6`, bit-identical across `Neon`/`Avx2`/`Avx512`).
    ///
    /// # Errors
    /// [`KernelError::LengthMismatch`] if `src` and `dst` differ in length.
    pub fn pq_eotf_unit(&self, src: &[f32], dst: &mut [f64]) -> Result<(), KernelError> {
        if src.len() != dst.len() {
            return Err(KernelError::LengthMismatch);
        }
        (self.table.pq_eotf_unit)(src, dst);
        Ok(())
    }

    /// Normalized SMPTE ST 2084 PQ EOTF (`[0, 1] -> [0, 1]`) on `f64` samples
    /// returning `f64`, evaluated in `f64` SIMD lanes.
    ///
    /// # Errors
    /// [`KernelError::LengthMismatch`] if `src` and `dst` differ in length.
    pub fn pq_eotf_unit_f64(&self, src: &[f64], dst: &mut [f64]) -> Result<(), KernelError> {
        if src.len() != dst.len() {
            return Err(KernelError::LengthMismatch);
        }
        (self.table.pq_eotf_unit_f64)(src, dst);
        Ok(())
    }

    /// Normalized SMPTE ST 2084 inverse PQ EOTF (`[0, 1] -> [0, 1]`) on `f64`
    /// samples returning `f64`, evaluated in `f64` SIMD lanes (`< 4e-14`
    /// absolute error across `[0, 1]`).
    ///
    /// # Errors
    /// [`KernelError::LengthMismatch`] if `src` and `dst` differ in length.
    pub fn pq_oetf_unit_f64(&self, src: &[f64], dst: &mut [f64]) -> Result<(), KernelError> {
        if src.len() != dst.len() {
            return Err(KernelError::LengthMismatch);
        }
        (self.table.pq_oetf_unit_f64)(src, dst);
        Ok(())
    }

    /// ITU-R BT.2100 / ARIB STD-B67 HLG inverse OETF (`[0, 1] -> [0, 1]`) on
    /// `f32` samples returning `f64`, evaluated in `f64` SIMD lanes (`< 2e-14`
    /// relative error across `[0, 1]`).
    ///
    /// # Errors
    /// [`KernelError::LengthMismatch`] if `src` and `dst` differ in length.
    pub fn hlg_inverse_oetf(&self, src: &[f32], dst: &mut [f64]) -> Result<(), KernelError> {
        if src.len() != dst.len() {
            return Err(KernelError::LengthMismatch);
        }
        (self.table.hlg_inverse_oetf)(src, dst);
        Ok(())
    }

    /// Positive-base power `base[i].powf(exp)` in `f64` SIMD lanes for
    /// non-negative normal `base` values (inputs `<= 0.0` map to `0.0`), used
    /// for the ITU-R BT.2100 HLG scene-to-display OOTF (`Y_S^(gamma - 1)`).
    ///
    /// # Errors
    /// [`KernelError::LengthMismatch`] if `base` and `dst` differ in length.
    /// [`KernelError::NonFiniteSample`] if `exp` is not finite.
    pub fn pow_positive_f64(
        &self,
        base: &[f64],
        exp: f64,
        dst: &mut [f64],
    ) -> Result<(), KernelError> {
        if base.len() != dst.len() {
            return Err(KernelError::LengthMismatch);
        }
        if !exp.is_finite() {
            return Err(KernelError::NonFiniteSample);
        }
        (self.table.pow_positive_f64)(base, exp, dst);
        Ok(())
    }

    /// Clamp finite normalized linear HDR samples to `[0, 1]`, apply the SMPTE
    /// ST 2084 PQ inverse EOTF in `f64` lanes, scale by `max` (`2^depth - 1`),
    /// and round half away from zero to `u16`. Lanes inside the half-code guard
    /// band around `k + 0.5` are refined with the exact `f64::powf` reference,
    /// guaranteeing bit-identical codes across every ISA level and against the
    /// scalar `f64` reference for every finite `f32` and `max`.
    ///
    /// # Errors
    /// [`KernelError::LengthMismatch`] if `linear` and `out` differ in length.
    /// [`KernelError::NonFiniteSample`] if any sample in `linear` is not finite.
    pub fn linear_to_pq_u16(
        &self,
        linear: &[f32],
        max: u16,
        out: &mut [u16],
    ) -> Result<(), KernelError> {
        if linear.len() != out.len() {
            return Err(KernelError::LengthMismatch);
        }
        let mut max_bits = 0_u32;
        for &sample in linear {
            max_bits = max_bits.max(sample.to_bits() & 0x7FFF_FFFF);
        }
        if max_bits >= 0x7F80_0000 {
            return Err(KernelError::NonFiniteSample);
        }
        (self.table.linear_to_pq_u16)(linear, max, out);
        Ok(())
    }

    /// Clamp finite normalized scene-linear HDR samples to `[0, 1]`, apply the
    /// ITU-R BT.2100 HLG OETF in `f64` lanes, scale by `max` (`2^depth - 1`),
    /// and round half away from zero to `u16`. Lanes inside the half-code guard
    /// band around `k + 0.5` are refined with the exact `f64::ln` reference,
    /// guaranteeing bit-identical codes across every ISA level and against the
    /// scalar `f64` reference for every finite `f32` and `max`.
    ///
    /// # Errors
    /// [`KernelError::LengthMismatch`] if `linear` and `out` differ in length.
    /// [`KernelError::NonFiniteSample`] if any sample in `linear` is not finite.
    pub fn linear_to_hlg_u16(
        &self,
        linear: &[f32],
        max: u16,
        out: &mut [u16],
    ) -> Result<(), KernelError> {
        if linear.len() != out.len() {
            return Err(KernelError::LengthMismatch);
        }
        let mut max_bits = 0_u32;
        for &sample in linear {
            max_bits = max_bits.max(sample.to_bits() & 0x7FFF_FFFF);
        }
        if max_bits >= 0x7F80_0000 {
            return Err(KernelError::NonFiniteSample);
        }
        (self.table.linear_to_hlg_u16)(linear, max, out);
        Ok(())
    }

    /// Convert packed 8-bit RGB or RGBA rows to 8-bit planar Y, U, and V
    /// samples using `libavif`'s exact IEEE-754 `f32` matrix coefficients,
    /// row-major chroma averaging, and `floor(x + 0.5)` quantization.
    /// Bit-identical across `Scalar`, `Neon`, and `Avx2` and to `libavif`'s
    /// `avifImageRGBToYUV` (`AVIF_REFORMAT_MODE_YUV_COEFFICIENTS`).
    ///
    /// # Errors
    /// [`KernelError::LengthMismatch`] if `params.channels` is not 3 or 4,
    /// `params.yuv_max > 255`, or any plane slice/stride is too short.
    /// [`KernelError::NonFiniteSample`] if any coefficient or scale is
    /// non-finite or causes division by zero.
    pub fn rgb_u8_to_yuv_u8(
        &self,
        params: &RgbToYuvParams,
        src: RgbPlane<'_, u8>,
        dst: YuvPlanesMut<'_, u8>,
    ) -> Result<(), KernelError> {
        validate_rgb_to_yuv(params, &src, &dst, 255)?;
        if src.width == 0 || src.height == 0 {
            return Ok(());
        }
        (self.table.rgb_u8_to_yuv_u8)(params, src, dst);
        Ok(())
    }

    /// Convert packed 8-bit RGB or RGBA rows to 10- or 12-bit (`u16`) planar
    /// Y, U, and V samples, bit-identical to `libavif`'s `avifImageRGBToYUV`.
    ///
    /// # Errors
    /// [`KernelError::LengthMismatch`] if `params.channels` is not 3 or 4,
    /// `params.yuv_max > 4095`, or any plane slice/stride is too short.
    /// [`KernelError::NonFiniteSample`] if any coefficient or scale is
    /// non-finite or causes division by zero.
    pub fn rgb_u8_to_yuv_u16(
        &self,
        params: &RgbToYuvParams,
        src: RgbPlane<'_, u8>,
        dst: YuvPlanesMut<'_, u16>,
    ) -> Result<(), KernelError> {
        validate_rgb_to_yuv(params, &src, &dst, 4095)?;
        if src.width == 0 || src.height == 0 {
            return Ok(());
        }
        (self.table.rgb_u8_to_yuv_u16)(params, src, dst);
        Ok(())
    }

    /// Convert packed 10- or 12-bit (`u16`) RGB or RGBA rows to 10- or 12-bit
    /// (`u16`) planar Y, U, and V samples, bit-identical to `libavif`'s
    /// `avifImageRGBToYUV`.
    ///
    /// # Errors
    /// [`KernelError::LengthMismatch`] if `params.channels` is not 3 or 4,
    /// `params.yuv_max > 4095`, or any plane slice/stride is too short.
    /// [`KernelError::NonFiniteSample`] if any coefficient or scale is
    /// non-finite or causes division by zero.
    pub fn rgb_u16_to_yuv_u16(
        &self,
        params: &RgbToYuvParams,
        src: RgbPlane<'_, u16>,
        dst: YuvPlanesMut<'_, u16>,
    ) -> Result<(), KernelError> {
        validate_rgb_to_yuv(params, &src, &dst, 4095)?;
        if src.width == 0 || src.height == 0 {
            return Ok(());
        }
        (self.table.rgb_u16_to_yuv_u16)(params, src, dst);
        Ok(())
    }

    /// Convert one row of 8-bit planar Y, U, and V samples to packed 8-bit RGB
    /// or RGBA, repeating subsampled chroma horizontally, with `libavif`'s exact IEEE-754 `f32` evaluation order and
    /// rounding. Bit-identical across `Scalar`, `Neon`, and `Avx2` and to
    /// `libavif`'s `avifImageYUVToRGB` with
    /// `AVIF_CHROMA_UPSAMPLING_NEAREST` for `AVIF_REFORMAT_MODE_YUV_COEFFICIENTS`
    /// matrices and straight alpha.
    ///
    /// # Errors
    /// [`KernelError::LengthMismatch`] if `params.channels` is not 3 or 4,
    /// `params.yuv_max` is not 255 (no `u8` code exceeds it, so this kernel
    /// has no clamp), `params.rgb_max` exceeds 255, alpha accompanies
    /// three-channel output, or a slice does not hold exactly one row.
    /// [`KernelError::NonFiniteSample`] if a coefficient or scale is
    /// non-finite, out of range, or causes division by zero.
    pub fn yuv_u8_to_rgb_u8_row(
        &self,
        params: &YuvToRgbParams,
        src: YuvRow<'_, u8>,
        out: &mut [u8],
    ) -> Result<(), KernelError> {
        validate_yuv_to_rgb(params, &src, out.len(), 255..=255, u8::MAX.into())?;
        (self.table.yuv_u8_to_rgb_u8_row)(params, src, out);
        Ok(())
    }

    /// Convert one row of 10- or 12-bit (`u16`) planar Y, U, and V samples to
    /// packed RGB or RGBA `u16` samples of up to 16 bits, repeating subsampled
    /// chroma horizontally, with `libavif`'s exact IEEE-754 `f32` evaluation order and
    /// rounding. Bit-identical across `Scalar`, `Neon`, and `Avx2` and to
    /// `libavif`'s `avifImageYUVToRGB` with
    /// `AVIF_CHROMA_UPSAMPLING_NEAREST` for `AVIF_REFORMAT_MODE_YUV_COEFFICIENTS`
    /// matrices and straight alpha.
    ///
    /// # Errors
    /// [`KernelError::LengthMismatch`] if `params.channels` is not 3 or 4,
    /// `params.yuv_max` is 0, alpha accompanies three-channel output, or a
    /// slice does not hold exactly one row.
    /// [`KernelError::NonFiniteSample`] if a coefficient or scale is
    /// non-finite, out of range, or causes division by zero.
    pub fn yuv_u16_to_rgb_u16_row(
        &self,
        params: &YuvToRgbParams,
        src: YuvRow<'_, u16>,
        out: &mut [u16],
    ) -> Result<(), KernelError> {
        validate_yuv_to_rgb(params, &src, out.len(), 1..=u16::MAX, u16::MAX)?;
        (self.table.yuv_u16_to_rgb_u16_row)(params, src, out);
        Ok(())
    }

    /// Symmetric horizontal 1D Gaussian blur over one RGBA `f32` row (four
    /// channels per pixel) with clamp-to-edge boundaries.
    ///
    /// `half_weights` holds `[w_0, w_1, ..., w_radius]` where `w_0` is the
    /// center tap and `w_k` is the symmetric weight applied to `(x - k, x + k)`.
    /// Bit-identical (`0 ULP`) across `Scalar`, `Neon`, `Avx2`, and `Avx512`.
    ///
    /// # Errors
    /// [`KernelError::LengthMismatch`] if `source.len() != out.len()`, if
    /// `source.len()` is not a multiple of 4, or if `half_weights` is empty.
    /// [`KernelError::NonFiniteSample`] if any weight in `half_weights` is not
    /// finite.
    pub fn gaussian_horizontal_rgba(
        &self,
        source: &[f32],
        half_weights: &[f32],
        out: &mut [f32],
    ) -> Result<(), KernelError> {
        if source.len() != out.len() || !source.len().is_multiple_of(4) || half_weights.is_empty() {
            return Err(KernelError::LengthMismatch);
        }
        if half_weights.iter().any(|w| !w.is_finite()) {
            return Err(KernelError::NonFiniteSample);
        }
        (self.table.gaussian_horizontal_rgba)(source, half_weights, out);
        Ok(())
    }

    /// Unsharp mask combine over one RGBA `f32` row (four channels per pixel):
    /// applies continuous soft-thresholded detail enhancement
    /// `orig + amount * copysign(max(|diff| - threshold, 0), diff)` to RGB
    /// channels while preserving channel 3 (alpha) verbatim.
    ///
    /// When `premultiplied_alpha` is `true`, `orig` and `blurred` are
    /// premultiplied linear-light RGBA rows; the blurred color is normalized by
    /// `blurred[3]` (with effective threshold `threshold * orig[3]`) so
    /// transparent neighbors never bleed halos into opaque or semi-transparent
    /// edges (ADR-0051). Bit-identical (`0 ULP`) across `Scalar`, `Neon`,
    /// `Avx2`, and `Avx512`.
    ///
    /// # Errors
    /// [`KernelError::LengthMismatch`] if `orig`, `blurred`, and `out` differ
    /// in length or are not multiples of 4.
    /// [`KernelError::NonFiniteSample`] if `amount` or `threshold` is not
    /// finite or is negative.
    pub fn unsharp_mask_rgba(
        &self,
        orig: &[f32],
        blurred: &[f32],
        amount: f32,
        threshold: f32,
        premultiplied_alpha: bool,
        out: &mut [f32],
    ) -> Result<(), KernelError> {
        if orig.len() != blurred.len() || orig.len() != out.len() || !orig.len().is_multiple_of(4) {
            return Err(KernelError::LengthMismatch);
        }
        if !amount.is_finite() || amount < 0.0 || !threshold.is_finite() || threshold < 0.0 {
            return Err(KernelError::NonFiniteSample);
        }
        (self.table.unsharp_mask_rgba)(orig, blurred, amount, threshold, premultiplied_alpha, out);
        Ok(())
    }
}

/// Selection logic against injected feature sets (decision D6): this host
/// cannot execute AVX-512 or SVE2, so machines with those levels are
/// modeled rather than detected.
#[cfg(test)]
mod selection_tests {
    use super::{DEFAULT_CEILING, IsaLevel, LevelReason, select};

    /// A machine supporting exactly `levels` (plus `Scalar`), whose highest
    /// level is the last entry.
    fn machine(levels: &[IsaLevel]) -> (IsaLevel, impl Fn(IsaLevel) -> bool + '_) {
        let highest = levels.last().copied().unwrap_or(IsaLevel::Scalar);
        (highest, move |level| {
            level == IsaLevel::Scalar || levels.contains(&level)
        })
    }

    const X86_AVX512: &[IsaLevel] = &[IsaLevel::Avx2, IsaLevel::Avx512];
    const X86_AVX2: &[IsaLevel] = &[IsaLevel::Avx2];
    const ARM_SVE2: &[IsaLevel] = &[IsaLevel::Neon, IsaLevel::Sve2];
    const ARM_NEON: &[IsaLevel] = &[IsaLevel::Neon];

    #[test]
    fn the_default_ceiling_is_avx512_on_x86_64_and_neon_on_aarch64() {
        if cfg!(target_arch = "aarch64") {
            assert_eq!(DEFAULT_CEILING, IsaLevel::Neon);
            assert!(DEFAULT_CEILING < IsaLevel::Avx512);
        } else {
            assert_eq!(DEFAULT_CEILING, IsaLevel::Avx512);
        }
        assert_ne!(DEFAULT_CEILING, IsaLevel::Sve2);
    }

    #[test]
    fn an_avx512_machine_runs_avx512_by_default_and_can_pin_avx2() {
        let (highest, supported) = machine(X86_AVX512);
        assert_eq!(
            select(Some(IsaLevel::Avx2), highest, &supported),
            (IsaLevel::Avx2, LevelReason::Ceiling)
        );
        if cfg!(target_arch = "x86_64") {
            assert_eq!(
                select(None, highest, &supported),
                (IsaLevel::Avx512, LevelReason::Detected)
            );
        }
    }

    #[test]
    fn an_explicit_avx512_ceiling_selects_avx512() {
        let (highest, supported) = machine(X86_AVX512);
        assert_eq!(
            select(Some(IsaLevel::Avx512), highest, &supported),
            (IsaLevel::Avx512, LevelReason::Detected)
        );
    }

    #[test]
    fn an_avx2_machine_is_unaffected_by_the_default_ceiling() {
        let (highest, supported) = machine(X86_AVX2);
        let expected = (IsaLevel::Avx2, LevelReason::Detected);
        assert_eq!(
            select(Some(IsaLevel::Avx512), highest, &supported),
            expected
        );
        if cfg!(target_arch = "x86_64") {
            assert_eq!(select(None, highest, &supported), expected);
        }
    }

    #[test]
    fn aarch64_machines_run_neon_by_default_and_with_any_explicit_ceiling() {
        for levels in [ARM_NEON, ARM_SVE2] {
            let (highest, supported) = machine(levels);
            let reason = if highest == IsaLevel::Neon {
                LevelReason::Detected
            } else {
                // SVE2 is detected but not implemented.
                LevelReason::Fallback
            };
            if cfg!(target_arch = "aarch64") {
                assert_eq!(select(None, highest, &supported), (IsaLevel::Neon, reason));
            }
            assert_eq!(
                select(Some(IsaLevel::Avx512), highest, &supported),
                (IsaLevel::Neon, reason)
            );
            assert_eq!(
                select(Some(IsaLevel::Neon), highest, &supported).0,
                IsaLevel::Neon
            );
        }
    }

    #[test]
    fn a_machine_without_simd_runs_scalar() {
        let (highest, supported) = machine(&[]);
        assert_eq!(
            select(None, highest, &supported),
            (IsaLevel::Scalar, LevelReason::Detected)
        );
        assert_eq!(
            select(Some(IsaLevel::Avx512), highest, &supported),
            (IsaLevel::Scalar, LevelReason::Detected)
        );
    }
}
