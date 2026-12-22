//! Opt-in post-downscale sharpening (unsharp mask) in linear light (ADR-0051).
//!
//! Operates on premultiplied linear-light working-space RGBA rows right after
//! vertical resampling and before final output quantization. Both the default
//! `f32` SIMD streaming sharpener ([`LinearSharpenStream`]) and the `f64`
//! reference oracle ([`QualitySharpenStream`]) bound their managed memory to
//! `O(radius * width)` via rolling row ring buffers charged honestly to
//! [`MemoryBudget`].

use ferrisma_kernels::Kernels;

use crate::error::Error;
use crate::fast_execute::kernel_error;
use crate::geometry::Size;
use crate::memory::{ManagedBuffer, MemoryBudget};
use crate::pipeline::{ProcessingError, ProcessingErrorKind, ResizeFilter, WorkingPrecision};

/// Maximum combined horizontal + vertical resampling tap count kept on the
/// `f32` SIMD path when post-downscale sharpening is active on 8-bit outputs.
///
/// By Higham's deterministic summation bound (`|err| <= N * G * u / 2` with
/// `G <= 1.29` for Lanczos3), `N_x + N_y <= 128` bounds even worst-case
/// `amount = 5.0` and `alpha = 0.5` amplification strictly below `0.36` sRGB8
/// codes (`1.1e-4` linear vs. `3.04e-4` per dark-toe sRGB8 code), while keeping
/// every normal web/thumbnail downscale (up to 10×10 Lanczos3 or 60×60 Area) on
/// full-speed `f32` SIMD (ADR-0021, ADR-0051).
const MAX_F32_SHARPEN_RESAMPLE_TAPS: u64 = 128;

/// Maximum combined horizontal + vertical Area resampling tap count kept on
/// the `f32` SIMD path when alpha flattening is active on 8-bit outputs.
///
/// For non-negative normalized Area weights, the worst-case 2D `f32`
/// rounding drift on both premultiplied color and alpha is bounded by
/// `(N_x + N_y + 2) * u_f32` (`u_f32 = 2^-24`), so linear-light `source-over`
/// compositing introduces at most `2 * (N_x + N_y + 2) * 2^-24` linear error.
/// At `N_x + N_y <= 128`, this is `<= 1.55e-5` linear (`<= 0.051` sRGB8 codes
/// even on the steep `12.92x` dark toe), well below ADR-0021's 1-code bound,
/// while long Area downscales (such as `104×104 → 1×1`, `1000×1 → 1×1`, or
/// `40000×1 → 1×1`) promote cleanly to `WorkingPrecision::F64Reference`
/// (ADR-0054).
const MAX_F32_FLATTEN_AREA_TAPS: u64 = 128;

/// True when the decoded/color-converted source may emit linear-light samples
/// outside `[0.0, 1.0]` (negative or >1.0 extended-range values):
/// - Any `SampleType::F32` source (including rendered ICC conversions via
///   `IccSrgbSource`, JPEG XL float/VarDCT streams, and linear-light F32
///   sources), OR
/// - Any non-sRGB-primaries typed encoding (such as Display P3 `[12, 13, 0, 1]`,
///   whose primaries matrix into linear sRGB emits negative channels, or
///   linear sRGB `[1, 8, 0, 1]`).
///
/// Only `SampleType::U8` sRGB `[1, 13, 0, 1]` is strictly bounded in
/// `[0.0, 1.0]` after linearization (preventing opposite-sign cancellation
/// during short `f32` Area resizes when alpha flattening is active; ADR-0054).
#[inline]
pub(crate) fn source_may_have_extended_linear(info: &crate::decoder::DecoderInfo) -> bool {
    info.sample == crate::decoder::SampleType::F32
        || info.semantics().color != crate::color::ColorEncoding::Cicp([1, 13, 0, 1])
}

/// Effective working precision for a transform target:
/// - When opt-in sharpening (ADR-0051) or image compositing (ADR-0057) is
///   active, deep (`> 8`-bit) outputs and extreme-ratio downscales whose
///   combined resampling tap count exceeds [`MAX_F32_SHARPEN_RESAMPLE_TAPS`]
///   promote to [`WorkingPrecision::F64Reference`] so pre-stage `f32`
///   resampling accumulation never exceeds ADR-0021's 1-code bound.
/// - When opt-in alpha flattening (ADR-0054) is active on a transparent input
///   and resampling occurs (`crop != target_size`):
///   - `ResizeFilter::Lanczos3` promotes to [`WorkingPrecision::F64Reference`]
///     because negative Lanczos3 lobes can cancel alpha across `0.0`
///     differently in `f32` vs `f64`, flipping the `alpha <= 0` cutoff.
///   - `ResizeFilter::Area` promotes to [`WorkingPrecision::F64Reference`] for
///     deep (`> 8`-bit) outputs, extended-range inputs (ICC, Display P3, or
///     `F32` sources whose signed/large linear samples can cancel in `f32`), or
///     when combined horizontal + vertical taps exceed
///     [`MAX_F32_FLATTEN_AREA_TAPS`], preventing `f32` alpha weight-sum drift
///     from leaking background into opaque pixels.
#[inline]
#[allow(clippy::too_many_arguments)]
pub(crate) const fn effective_working_precision(
    requested: WorkingPrecision,
    output_depth: u8,
    crop: Size,
    target_size: Size,
    filter: ResizeFilter,
    sharpen: Option<SharpenOptions>,
    has_composites: bool,
    flatten: Option<crate::flatten::FlattenOptions>,
    has_extended_linear: bool,
) -> WorkingPrecision {
    const fn axis_taps(src: u32, dst: u32, filter: ResizeFilter) -> u64 {
        let s = src as u64;
        let d = if dst == 0 { 1 } else { dst as u64 };
        // Mirror `TapGeometry::new`: `scale = (src / dst).max(1.0)`, capped by `src`.
        let raw = match filter {
            ResizeFilter::Area => {
                let scale_ceil = if s <= d { 1 } else { s.div_ceil(d) };
                scale_ceil.saturating_add(2)
            }
            ResizeFilter::Lanczos3 => {
                let support_ceil = if s <= d {
                    6
                } else {
                    s.saturating_mul(6).div_ceil(d)
                };
                support_ceil.saturating_add(2)
            }
        };
        if raw < s { raw } else { s }
    }
    if sharpen.is_none() && !has_composites && flatten.is_none() {
        return requested;
    }
    let total_taps = axis_taps(crop.width, target_size.width, filter).saturating_add(axis_taps(
        crop.height,
        target_size.height,
        filter,
    ));
    if (sharpen.is_some() || has_composites)
        && (output_depth > 8 || total_taps > MAX_F32_SHARPEN_RESAMPLE_TAPS)
    {
        return WorkingPrecision::F64Reference;
    }
    if flatten.is_some() {
        let is_resizing = crop.width != target_size.width || crop.height != target_size.height;
        if is_resizing {
            match filter {
                ResizeFilter::Lanczos3 => return WorkingPrecision::F64Reference,
                ResizeFilter::Area => {
                    if output_depth > 8
                        || has_extended_linear
                        || total_taps > MAX_F32_FLATTEN_AREA_TAPS
                    {
                        return WorkingPrecision::F64Reference;
                    }
                }
            }
        }
    }
    requested
}

/// Alpha floor matching `ferrisma_kernels` (`UNSHARP_ALPHA_FLOOR`): pixels
/// with `alpha <= 1e-6` or `blurred_alpha <= 0.0` pass through untouched.
const ALPHA_FLOOR_F64: f64 = 1.0e-6;

/// Smooth cubic stability floor matching `ferrisma_kernels`
/// (`UNSHARP_ALPHA_STABILITY_FLOOR = 1/2 = 0.5`).
const ALPHA_STABILITY_FLOOR_F64: f64 = 0.5;

/// Maximum 1D Gaussian half-kernel length: `ceil(3.0 * MAX_SIGMA) + 1 = 31`.
const MAX_HALF_LEN: usize = 31;

/// Maximum 1D Gaussian kernel length: `2 * ceil(3.0 * MAX_SIGMA) + 1 = 61`.
const MAX_KERNEL_LEN: usize = 61;

/// Continuous soft-thresholding dead-zone in `f64`: returns `0.0` for
/// `|diff| <= threshold` and `copysign(|diff| - threshold, diff)` beyond
/// `threshold`, matching `ferrisma_kernels::unsharp_mask_rgba`.
#[inline]
fn soft_threshold_f64(diff: f64, threshold: f64) -> f64 {
    if diff >= threshold {
        diff - threshold
    } else if -diff >= threshold {
        diff + threshold
    } else {
        0.0
    }
}

/// Opt-in post-downscale sharpening (unsharp mask) applied in the linear-light
/// working space after resampling and before output quantization
/// ([ADR-0051](https://github.com/sebastian-software/ferrisma/blob/main/docs/adr/0051-post-downscale-sharpening.md)).
///
/// Off by default (`None` on [`TransformOptions`](crate::pipeline::TransformOptions)
/// and [`Recipe`](crate::recipe::Recipe)), leaving existing output bytes
/// unchanged. When enabled, computes a separable clamp-to-edge Gaussian blur
/// (radius `ceil(3 * sigma)`) and applies continuous soft-thresholded detail
/// enhancement `orig + amount * copysign(max(|diff| - threshold, 0), diff)` per
/// RGB channel. Straight alpha is never sharpened and transparent neighbors are
/// alpha-normalized out of the blur so transparent edges never bleed halos.
///
/// # Linear-light `threshold` units
///
/// `threshold` is evaluated in the pipeline's linear-light working domain:
/// - **SDR outputs & [`HdrPolicy::ToneMapToSdr`](crate::pipeline::HdrPolicy::ToneMapToSdr):**
///   linear sRGB light in `[0.0, 1.0]` (out-of-sRGB-gamut values such as Display
///   P3 may extend slightly outside `[0.0, 1.0]` before final quantization).
/// - **[`HdrPolicy::Preserve`](crate::pipeline::HdrPolicy::Preserve) PQ (ST 2084):**
///   normalized 10,000-nit absolute linear light in `[0.0, 1.0]`, where 203-nit
///   SDR reference white is `~0.0203`.
/// - **[`HdrPolicy::Preserve`](crate::pipeline::HdrPolicy::Preserve) HLG (BT.2100):**
///   normalized scene-linear light in `[0.0, 1.0]`.
///
/// ```
/// use ferrisma::pipeline::{OutputGeometry, SharpenOptions, TransformOptions};
///
/// let sharpen = SharpenOptions::default()
///     .with_sigma(1.0)
///     .with_amount(0.6)
///     .with_threshold(0.01);
/// let options = TransformOptions::new(OutputGeometry::Exact { width: 800, height: 600 })
///     .with_sharpen(Some(sharpen));
/// assert_eq!(options.sharpen(), Some(sharpen));
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct SharpenOptions {
    sigma: f32,
    amount: f32,
    threshold: f32,
}

impl SharpenOptions {
    /// Minimum admitted Gaussian standard deviation in output pixels (`0.3`).
    /// Smaller values collapse the 3σ-truncated Gaussian into an identity
    /// impulse (ADR-0042: options without effect are refused).
    pub const MIN_SIGMA: f32 = 0.3;
    /// Maximum admitted Gaussian standard deviation in output pixels (`10.0`,
    /// bounding kernel radius to `30` rows / `61` taps).
    pub const MAX_SIGMA: f32 = 10.0;
    /// Default Gaussian standard deviation (`1.0` output pixel).
    pub const DEFAULT_SIGMA: f32 = 1.0;

    /// Maximum admitted sharpening strength (`5.0`).
    pub const MAX_AMOUNT: f32 = 5.0;
    /// Default sharpening strength (`0.5`).
    pub const DEFAULT_AMOUNT: f32 = 0.5;

    /// Minimum admitted linear-light contrast threshold (`0.0`).
    pub const MIN_THRESHOLD: f32 = 0.0;
    /// Maximum admitted linear-light contrast threshold (`1.0`).
    pub const MAX_THRESHOLD: f32 = 1.0;
    /// Default linear-light contrast threshold (`0.0`).
    pub const DEFAULT_THRESHOLD: f32 = 0.0;

    /// Construct sharpening options with `sigma` and `amount`, and
    /// [`Self::DEFAULT_THRESHOLD`] (`0.0`). Values are validated before
    /// decoding by [`transcode`](crate::pipeline::transcode) and
    /// [`Recipe::validate`](crate::recipe::Recipe::validate).
    #[must_use]
    pub fn new(sigma: f32, amount: f32) -> Self {
        Self {
            sigma,
            amount,
            threshold: Self::DEFAULT_THRESHOLD,
        }
    }

    /// Gaussian blur standard deviation in output pixels (`0.3..=10.0`);
    /// default `1.0`.
    #[must_use]
    pub fn sigma(&self) -> f32 {
        self.sigma
    }

    /// The same value with another [`Self::sigma`].
    #[must_use]
    pub fn with_sigma(mut self, sigma: f32) -> Self {
        self.sigma = sigma;
        self
    }

    /// Sharpening strength multiplier (strictly positive, `> 0.0` through
    /// `5.0`); default `0.5`.
    #[must_use]
    pub fn amount(&self) -> f32 {
        self.amount
    }

    /// The same value with another [`Self::amount`].
    #[must_use]
    pub fn with_amount(mut self, amount: f32) -> Self {
        self.amount = amount;
        self
    }

    /// Continuous linear-light dead-zone threshold (`0.0..=1.0`); default `0.0`.
    ///
    /// Differences `|orig - blurred| <= threshold` are left untouched; larger
    /// differences smoothly ramp as `amount * copysign(|diff| - threshold, diff)`
    /// without a hard step discontinuity.
    ///
    /// Units follow the linear-light working domain: `[0.0, 1.0]` linear sRGB
    /// for SDR and tone-mapped outputs, normalized 10,000-nit linear for
    /// preserved PQ (203-nit reference white is `~0.0203`), and normalized
    /// scene-linear for preserved HLG.
    #[must_use]
    pub fn threshold(&self) -> f32 {
        self.threshold
    }

    /// The same value with another [`Self::threshold`].
    #[must_use]
    pub fn with_threshold(mut self, threshold: f32) -> Self {
        self.threshold = threshold;
        self
    }

    /// Validate all fields before opening or decoding any input.
    pub(crate) fn validate(self) -> Result<(), ProcessingError> {
        if !self.sigma.is_finite() || !(Self::MIN_SIGMA..=Self::MAX_SIGMA).contains(&self.sigma) {
            return Err(ProcessingError::new(
                ProcessingErrorKind::InvalidOptions,
                format!(
                    "sharpen sigma must be a finite value in {}..={}",
                    Self::MIN_SIGMA,
                    Self::MAX_SIGMA
                ),
            ));
        }
        if !self.amount.is_finite() || self.amount <= 0.0 || self.amount > Self::MAX_AMOUNT {
            return Err(ProcessingError::new(
                ProcessingErrorKind::InvalidOptions,
                format!(
                    "sharpen amount must be a finite value in (0.0, {}]",
                    Self::MAX_AMOUNT
                ),
            ));
        }
        if !self.threshold.is_finite()
            || !(Self::MIN_THRESHOLD..=Self::MAX_THRESHOLD).contains(&self.threshold)
        {
            return Err(ProcessingError::new(
                ProcessingErrorKind::InvalidOptions,
                format!(
                    "sharpen threshold must be a finite value in {}..={}",
                    Self::MIN_THRESHOLD,
                    Self::MAX_THRESHOLD
                ),
            ));
        }
        Ok(())
    }
}

impl Default for SharpenOptions {
    /// `sigma = 1.0`, `amount = 0.5`, `threshold = 0.0`.
    fn default() -> Self {
        Self {
            sigma: Self::DEFAULT_SIGMA,
            amount: Self::DEFAULT_AMOUNT,
            threshold: Self::DEFAULT_THRESHOLD,
        }
    }
}

/// Stack-resident precomputed 1D normalized symmetric Gaussian weights for
/// `sigma` (zero unbudgeted heap allocation; `radius <= 30`, `len <= 61`).
pub(crate) struct GaussianWeights {
    pub(crate) radius: usize,
    half_len: usize,
    full_len: usize,
    half_f64: [f64; MAX_HALF_LEN],
    full_f64: [f64; MAX_KERNEL_LEN],
    half_f32: [f32; MAX_HALF_LEN],
}

impl GaussianWeights {
    pub(crate) fn from_sigma(sigma: f32) -> Result<Self, Error> {
        if !sigma.is_finite()
            || !(SharpenOptions::MIN_SIGMA..=SharpenOptions::MAX_SIGMA).contains(&sigma)
        {
            return Err(Error::InvalidEncodeOptions);
        }
        let sigma_f64 = f64::from(sigma);
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let radius = (3.0 * sigma_f64).ceil().max(1.0) as usize;
        let half_len = radius + 1;
        let full_len = radius * 2 + 1;
        if half_len > MAX_HALF_LEN || full_len > MAX_KERNEL_LEN {
            return Err(Error::PlanInvariant);
        }
        let inv_two_sigma2 = 1.0 / (2.0 * sigma_f64 * sigma_f64);
        let mut raw_half = [0.0_f64; MAX_HALF_LEN];
        raw_half[0] = 1.0_f64;
        let mut sum = 1.0_f64;
        for (k, slot) in raw_half[1..half_len].iter_mut().enumerate() {
            #[allow(clippy::cast_precision_loss)]
            let kf = (k + 1) as f64;
            let w = (-(kf * kf) * inv_two_sigma2).exp();
            *slot = w;
            sum += 2.0 * w;
        }
        let mut half_f64 = [0.0_f64; MAX_HALF_LEN];
        let mut half_f32 = [0.0_f32; MAX_HALF_LEN];
        for i in 0..half_len {
            let w = raw_half[i] / sum;
            half_f64[i] = w;
            #[allow(clippy::cast_possible_truncation)]
            {
                half_f32[i] = w as f32;
            }
        }
        let mut full_f64 = [0.0_f64; MAX_KERNEL_LEN];
        for k in 1..=radius {
            full_f64[radius - k] = half_f64[k];
            full_f64[radius + k] = half_f64[k];
        }
        full_f64[radius] = half_f64[0];
        Ok(Self {
            radius,
            half_len,
            full_len,
            half_f64,
            full_f64,
            half_f32,
        })
    }
}

/// Streaming `f32` unsharp-mask stage backed by `MemoryBudget`-charged row ring
/// buffers (`O(radius * width)` memory, zero full-frame materialization).
pub(crate) struct LinearSharpenStream {
    height: usize,
    row_samples: usize,
    requested_y: u32,
    radius: usize,
    orig_cap: usize,
    hblur_cap: usize,
    half_len: usize,
    half_weights: [f32; MAX_HALF_LEN],
    half_weights_f64: [f64; MAX_HALF_LEN],
    amount: f32,
    threshold: f32,
    premultiplied_alpha: bool,
    orig_rows: ManagedBuffer<f32>,
    hblur_rows: ManagedBuffer<f32>,
    vblur_row: ManagedBuffer<f32>,
    out_row: ManagedBuffer<f32>,
    received: usize,
    emitted: usize,
}

impl LinearSharpenStream {
    pub(crate) fn new(
        row_samples: usize,
        height: usize,
        requested_y: u32,
        options: SharpenOptions,
        premultiplied_alpha: bool,
        budget: &MemoryBudget,
    ) -> Result<Self, Error> {
        if !row_samples.is_multiple_of(4) || height == 0 {
            return Err(Error::InvalidDimensions);
        }
        let weights = GaussianWeights::from_sigma(options.sigma)?;
        let radius = weights.radius;
        let orig_cap = (radius + 1).min(height);
        let hblur_cap = (radius * 2 + 1).min(height);
        let orig_len = orig_cap
            .checked_mul(row_samples)
            .ok_or(Error::GeometryOverflow)?;
        let hblur_len = hblur_cap
            .checked_mul(row_samples)
            .ok_or(Error::GeometryOverflow)?;
        let orig_rows = budget.allocate_typed::<f32>(orig_len)?;
        let hblur_rows = budget.allocate_typed::<f32>(hblur_len)?;
        let vblur_row = budget.allocate_typed::<f32>(row_samples)?;
        let out_row = budget.allocate_typed::<f32>(row_samples)?;
        Ok(Self {
            height,
            row_samples,
            requested_y,
            radius,
            orig_cap,
            hblur_cap,
            half_len: weights.half_len,
            half_weights: weights.half_f32,
            half_weights_f64: weights.half_f64,
            amount: options.amount,
            threshold: options.threshold,
            premultiplied_alpha,
            orig_rows,
            hblur_rows,
            vblur_row,
            out_row,
            received: 0,
            emitted: 0,
        })
    }

    /// Push the next resized linear-light RGBA row (`row_index` in `0..height`)
    /// and emit every sharpened output row whose vertical Gaussian window is
    /// now complete, strictly in top-to-bottom order.
    #[allow(clippy::too_many_lines)]
    pub(crate) fn push_row(
        &mut self,
        row_index: usize,
        row: &[f32],
        kernels: &Kernels,
        mut on_sharpened: impl FnMut(u32, &[f32]) -> Result<(), Error>,
    ) -> Result<(), Error> {
        const VERTICAL_CHUNK: usize = 64;
        if row_index != self.received || row_index >= self.height || row.len() != self.row_samples {
            return Err(Error::PlanInvariant);
        }
        let orig_slot = row_index % self.orig_cap;
        let orig_start = orig_slot * self.row_samples;
        self.orig_rows.as_mut_slice()[orig_start..orig_start + self.row_samples]
            .copy_from_slice(row);

        if self.premultiplied_alpha && row.iter().any(|v| !v.is_finite()) {
            return Err(Error::NonFinitePixelSample);
        }
        let hblur_slot = row_index % self.hblur_cap;
        let hblur_start = hblur_slot * self.row_samples;
        let hblur_dst =
            &mut self.hblur_rows.as_mut_slice()[hblur_start..hblur_start + self.row_samples];
        kernels
            .gaussian_horizontal_rgba(row, &self.half_weights[..self.half_len], hblur_dst)
            .map_err(kernel_error)?;
        self.received += 1;

        let last_row = self.height - 1;
        let mut up_rows: [&[f32]; MAX_HALF_LEN] = [&[]; MAX_HALF_LEN];
        let mut down_rows: [&[f32]; MAX_HALF_LEN] = [&[]; MAX_HALF_LEN];
        while self.emitted < self.height
            && (self.emitted + self.radius).min(last_row) < self.received
        {
            let y_out = self.emitted;
            let hblur_slice = self.hblur_rows.as_slice();
            let center_slot = y_out % self.hblur_cap;
            let center_row =
                &hblur_slice[center_slot * self.row_samples..(center_slot + 1) * self.row_samples];
            for k in 1..self.half_len {
                let uy = y_out.saturating_sub(k);
                let dy = (y_out + k).min(last_row);
                let us = uy % self.hblur_cap;
                let ds = dy % self.hblur_cap;
                up_rows[k] = &hblur_slice[us * self.row_samples..(us + 1) * self.row_samples];
                down_rows[k] = &hblur_slice[ds * self.row_samples..(ds + 1) * self.row_samples];
            }
            // Symmetric `f64` vertical Gaussian accumulation in 64-sample stack
            // tiles (zero extra heap/budget bytes, `r+1 <= 31` steps): prevents
            // multi-ULP `f32` accumulation drift over up to 61 vertical taps on
            // 16-bit outputs (ADR-0021, ADR-0051) while staying 0 ULP identical
            // across all ISAs.
            let w0 = self.half_weights_f64[0];
            let vblur = self.vblur_row.as_mut_slice();
            let mut offset = 0_usize;
            while offset < self.row_samples {
                let len = (self.row_samples - offset).min(VERTICAL_CHUNK);
                let mut acc = [0.0_f64; VERTICAL_CHUNK];
                let c_slice = &center_row[offset..offset + len];
                for (a, &v) in acc[..len].iter_mut().zip(c_slice) {
                    *a = f64::from(v) * w0;
                }
                for k in 1..self.half_len {
                    let w = self.half_weights_f64[k];
                    let u_slice = &up_rows[k][offset..offset + len];
                    let d_slice = &down_rows[k][offset..offset + len];
                    for ((a, &u), &d) in acc[..len].iter_mut().zip(u_slice).zip(d_slice) {
                        *a += (f64::from(u) + f64::from(d)) * w;
                    }
                }
                for (dst, &a) in vblur[offset..offset + len].iter_mut().zip(&acc[..len]) {
                    #[allow(clippy::cast_possible_truncation)]
                    {
                        *dst = a as f32;
                    }
                }
                offset += len;
            }
            let o_slot = y_out % self.orig_cap;
            let o_start = o_slot * self.row_samples;
            let orig_slice = &self.orig_rows.as_slice()[o_start..o_start + self.row_samples];
            kernels
                .unsharp_mask_rgba(
                    orig_slice,
                    self.vblur_row.as_slice(),
                    self.amount,
                    self.threshold,
                    self.premultiplied_alpha,
                    self.out_row.as_mut_slice(),
                )
                .map_err(kernel_error)?;
            let out_y = u32::try_from(y_out)
                .ok()
                .and_then(|offset| self.requested_y.checked_add(offset))
                .ok_or(Error::GeometryOverflow)?;
            on_sharpened(out_y, self.out_row.as_slice())?;
            self.emitted += 1;
        }
        Ok(())
    }

    pub(crate) fn emitted(&self) -> usize {
        self.emitted
    }
}

/// Streaming `f64` reference unsharp-mask stage for [`WorkingPrecision::F64Reference`],
/// using the exact same ring-buffer schedule and alpha-normalized mathematics
/// in double precision.
pub(crate) struct QualitySharpenStream {
    height: usize,
    row_samples: usize,
    requested_y: u32,
    radius: usize,
    orig_cap: usize,
    hblur_cap: usize,
    half_len: usize,
    full_len: usize,
    half_weights: [f64; MAX_HALF_LEN],
    full_weights: [f64; MAX_KERNEL_LEN],
    amount: f64,
    threshold: f64,
    premultiplied_alpha: bool,
    orig_rows: ManagedBuffer<f64>,
    hblur_rows: ManagedBuffer<f64>,
    vblur_row: ManagedBuffer<f64>,
    out_row: ManagedBuffer<f64>,
    received: usize,
    emitted: usize,
}

impl QualitySharpenStream {
    pub(crate) fn new(
        row_samples: usize,
        height: usize,
        requested_y: u32,
        options: SharpenOptions,
        premultiplied_alpha: bool,
        budget: &MemoryBudget,
    ) -> Result<Self, Error> {
        if !row_samples.is_multiple_of(4) || height == 0 {
            return Err(Error::InvalidDimensions);
        }
        let weights = GaussianWeights::from_sigma(options.sigma)?;
        let radius = weights.radius;
        let orig_cap = (radius + 1).min(height);
        let hblur_cap = (radius * 2 + 1).min(height);
        let orig_len = orig_cap
            .checked_mul(row_samples)
            .ok_or(Error::GeometryOverflow)?;
        let hblur_len = hblur_cap
            .checked_mul(row_samples)
            .ok_or(Error::GeometryOverflow)?;
        let orig_rows = budget.allocate_typed::<f64>(orig_len)?;
        let hblur_rows = budget.allocate_typed::<f64>(hblur_len)?;
        let vblur_row = budget.allocate_typed::<f64>(row_samples)?;
        let out_row = budget.allocate_typed::<f64>(row_samples)?;
        Ok(Self {
            height,
            row_samples,
            requested_y,
            radius,
            orig_cap,
            hblur_cap,
            half_len: weights.half_len,
            full_len: weights.full_len,
            half_weights: weights.half_f64,
            full_weights: weights.full_f64,
            amount: f64::from(options.amount),
            threshold: f64::from(options.threshold),
            premultiplied_alpha,
            orig_rows,
            hblur_rows,
            vblur_row,
            out_row,
            received: 0,
            emitted: 0,
        })
    }

    #[allow(clippy::too_many_lines)]
    pub(crate) fn push_row(
        &mut self,
        row_index: usize,
        row: &[f64],
        mut on_sharpened: impl FnMut(u32, &[f64]) -> Result<(), Error>,
    ) -> Result<(), Error> {
        if row_index != self.received || row_index >= self.height || row.len() != self.row_samples {
            return Err(Error::PlanInvariant);
        }
        if self.premultiplied_alpha && row.iter().any(|v| !v.is_finite()) {
            return Err(Error::NonFinitePixelSample);
        }
        let orig_slot = row_index % self.orig_cap;
        let orig_start = orig_slot * self.row_samples;
        self.orig_rows.as_mut_slice()[orig_start..orig_start + self.row_samples]
            .copy_from_slice(row);
        let blur_src = row;

        let width = self.row_samples / 4;
        let last_col = width - 1;
        let hblur_slot = row_index % self.hblur_cap;
        let hblur_start = hblur_slot * self.row_samples;
        let hblur_dst =
            &mut self.hblur_rows.as_mut_slice()[hblur_start..hblur_start + self.row_samples];
        let half = &self.half_weights[..self.half_len];
        let w0 = half[0];
        for (x, dst_px) in hblur_dst.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let base = x * 4;
            let mut acc = [
                blur_src[base] * w0,
                blur_src[base + 1] * w0,
                blur_src[base + 2] * w0,
                blur_src[base + 3] * w0,
            ];
            for (idx, &w) in half[1..].iter().enumerate() {
                let k = idx + 1;
                let lx = x.saturating_sub(k) * 4;
                let rx = (x + k).min(last_col) * 4;
                for c in 0..4 {
                    acc[c] += (blur_src[lx + c] + blur_src[rx + c]) * w;
                }
            }
            *dst_px = acc;
        }
        self.received += 1;

        let window = self.full_len;
        let last_row = self.height - 1;
        while self.emitted < self.height
            && (self.emitted + self.radius).min(last_row) < self.received
        {
            let y_out = self.emitted;
            let vblur = self.vblur_row.as_mut_slice();
            vblur.fill(0.0);
            let hblur_slice = self.hblur_rows.as_slice();
            for tap_idx in 0..window {
                let sample_y = if tap_idx < self.radius {
                    y_out.saturating_sub(self.radius - tap_idx)
                } else {
                    (y_out + (tap_idx - self.radius)).min(last_row)
                };
                let slot = sample_y % self.hblur_cap;
                let start = slot * self.row_samples;
                let w = self.full_weights[tap_idx];
                for (dst, &src) in vblur
                    .iter_mut()
                    .zip(&hblur_slice[start..start + self.row_samples])
                {
                    *dst += src * w;
                }
            }

            let o_slot = y_out % self.orig_cap;
            let o_start = o_slot * self.row_samples;
            let orig_slice = &self.orig_rows.as_slice()[o_start..o_start + self.row_samples];
            let vblur_slice = self.vblur_row.as_slice();
            let out_slice = self.out_row.as_mut_slice();
            for ((o, b), dst) in orig_slice
                .as_chunks::<4>()
                .0
                .iter()
                .zip(vblur_slice.as_chunks::<4>().0.iter())
                .zip(out_slice.as_chunks_mut::<4>().0.iter_mut())
            {
                if self.premultiplied_alpha {
                    let a = o[3];
                    let ba = b[3];
                    if a > ALPHA_FLOOR_F64 && ba > 0.0 {
                        let min_a = a.min(ba);
                        let (o_scale, b_scale, eff_thresh) = if min_a >= ALPHA_STABILITY_FLOOR_F64 {
                            (1.0_f64, a / ba, self.threshold * a)
                        } else if ba <= a {
                            let t = ba / ALPHA_STABILITY_FLOOR_F64;
                            let t2 = t * t;
                            let t3 = t2 * t;
                            (
                                t3,
                                (a / ALPHA_STABILITY_FLOOR_F64) * t2,
                                self.threshold * a * t3,
                            )
                        } else {
                            let t = a / ALPHA_STABILITY_FLOOR_F64;
                            let t3 = t * t * t;
                            (t3, (a / ba) * t3, self.threshold * a * t3)
                        };
                        for c in 0..3 {
                            let d = o[c] * o_scale - b[c] * b_scale;
                            let excess = soft_threshold_f64(d, eff_thresh);
                            dst[c] = o[c] + excess * self.amount;
                        }
                        dst[3] = a;
                    } else {
                        *dst = *o;
                    }
                } else {
                    for c in 0..3 {
                        let d = o[c] - b[c];
                        let excess = soft_threshold_f64(d, self.threshold);
                        dst[c] = o[c] + excess * self.amount;
                    }
                    dst[3] = o[3];
                }
            }

            let out_y = u32::try_from(y_out)
                .ok()
                .and_then(|offset| self.requested_y.checked_add(offset))
                .ok_or(Error::GeometryOverflow)?;
            on_sharpened(out_y, self.out_row.as_slice())?;
            self.emitted += 1;
        }
        Ok(())
    }

    pub(crate) fn emitted(&self) -> usize {
        self.emitted
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Extended-range linear-light RGB (e.g. `[0.625, 5.0]` at full opacity and
    /// `[0.625, 48.0]` at partial opacity `alpha == 0.5`) must match the
    /// unclipped opaque RGB path in straight-alpha space in both `f32` and
    /// `f64` precision (ADR-0051).
    #[test]
    #[allow(clippy::too_many_lines)]
    fn extended_range_opaque_and_partial_alpha_rgba_matches_rgb_in_f32_and_f64() {
        let budget = MemoryBudget::new(1024 * 1024);
        let kernels = Kernels::best();

        let cases: &[(&str, [f64; 2], f64, SharpenOptions)] = &[
            (
                "full-opacity [0.625, 5.0]",
                [0.625, 5.0],
                1.0,
                SharpenOptions::default(),
            ),
            (
                "partial-opacity [0.625, 48.0] alpha=0.5",
                [0.625, 48.0],
                0.5,
                SharpenOptions::new(1.0, 0.05),
            ),
        ];

        for &(label, straight, alpha, opts) in cases {
            #[allow(clippy::cast_possible_truncation)]
            let a32 = alpha as f32;
            #[allow(clippy::cast_possible_truncation)]
            let (s0_32, s1_32) = (straight[0] as f32, straight[1] as f32);
            let opaque_row_f32 = [s0_32, s0_32, s0_32, 1.0, s1_32, s1_32, s1_32, 1.0];
            let premul_row_f32 = [
                s0_32 * a32,
                s0_32 * a32,
                s0_32 * a32,
                a32,
                s1_32 * a32,
                s1_32 * a32,
                s1_32 * a32,
                a32,
            ];
            let mut opaque_f32 = Vec::new();
            let mut alpha_f32 = Vec::new();
            let mut opaque_stream =
                LinearSharpenStream::new(opaque_row_f32.len(), 1, 0, opts, false, &budget).unwrap();
            opaque_stream
                .push_row(0, &opaque_row_f32, &kernels, |_, out| {
                    opaque_f32.extend_from_slice(out);
                    Ok(())
                })
                .unwrap();
            let mut alpha_stream =
                LinearSharpenStream::new(premul_row_f32.len(), 1, 0, opts, true, &budget).unwrap();
            alpha_stream
                .push_row(0, &premul_row_f32, &kernels, |_, out| {
                    alpha_f32.extend_from_slice(out);
                    Ok(())
                })
                .unwrap();
            for px in 0..2 {
                for ch in 0..3 {
                    let expected = opaque_f32[px * 4 + ch];
                    let actual = alpha_f32[px * 4 + ch] / a32;
                    assert!(
                        (expected - actual).abs() <= 1.0e-4,
                        "{label} f32 mismatch at px={px} ch={ch}: opaque={expected}, rgba={actual}"
                    );
                }
            }

            let opaque_row_f64 = [
                straight[0],
                straight[0],
                straight[0],
                1.0,
                straight[1],
                straight[1],
                straight[1],
                1.0,
            ];
            let premul_row_f64 = [
                straight[0] * alpha,
                straight[0] * alpha,
                straight[0] * alpha,
                alpha,
                straight[1] * alpha,
                straight[1] * alpha,
                straight[1] * alpha,
                alpha,
            ];
            let mut opaque_f64 = Vec::new();
            let mut alpha_f64 = Vec::new();
            let mut quality_opaque =
                QualitySharpenStream::new(opaque_row_f64.len(), 1, 0, opts, false, &budget)
                    .unwrap();
            quality_opaque
                .push_row(0, &opaque_row_f64, |_, out| {
                    opaque_f64.extend_from_slice(out);
                    Ok(())
                })
                .unwrap();
            let mut quality_alpha =
                QualitySharpenStream::new(premul_row_f64.len(), 1, 0, opts, true, &budget).unwrap();
            quality_alpha
                .push_row(0, &premul_row_f64, |_, out| {
                    alpha_f64.extend_from_slice(out);
                    Ok(())
                })
                .unwrap();
            for px in 0..2 {
                for ch in 0..3 {
                    let expected = opaque_f64[px * 4 + ch];
                    let actual = alpha_f64[px * 4 + ch] / alpha;
                    assert!(
                        (expected - actual).abs() <= 1.0e-11,
                        "{label} f64 mismatch at px={px} ch={ch}: opaque={expected}, rgba={actual}"
                    );
                }
            }
        }
    }

    #[test]
    #[allow(clippy::too_many_lines)]
    fn mixed_axis_lanczos3_upscale_respects_clamped_scale_tap_bound() {
        let sharpen = Some(SharpenOptions::new(1.0, 5.0));
        // 205x6 -> 10x36 Lanczos3: X uses 123 taps (est 125), upscaled Y uses
        // 6 taps (scale clamped to 1.0, est 6) -> total 131 > 128 -> F64Reference.
        assert_eq!(
            effective_working_precision(
                WorkingPrecision::F32,
                8,
                Size {
                    width: 205,
                    height: 6,
                },
                Size {
                    width: 10,
                    height: 36,
                },
                ResizeFilter::Lanczos3,
                sharpen,
                false,
                None,
                false,
            ),
            WorkingPrecision::F64Reference
        );
        // Normal 8-bit 2x Lanczos3 downscale stays on F32 SIMD.
        assert_eq!(
            effective_working_precision(
                WorkingPrecision::F32,
                8,
                Size {
                    width: 2400,
                    height: 1600,
                },
                Size {
                    width: 1200,
                    height: 800,
                },
                ResizeFilter::Lanczos3,
                sharpen,
                false,
                None,
                false,
            ),
            WorkingPrecision::F32
        );
        // Composited 16-bit and long-tap Area downscales promote identically.
        assert_eq!(
            effective_working_precision(
                WorkingPrecision::F32,
                16,
                Size {
                    width: 16,
                    height: 16,
                },
                Size {
                    width: 16,
                    height: 16,
                },
                ResizeFilter::Lanczos3,
                None,
                true,
                None,
                false,
            ),
            WorkingPrecision::F64Reference
        );
        assert_eq!(
            effective_working_precision(
                WorkingPrecision::F32,
                8,
                Size {
                    width: 50_000,
                    height: 1,
                },
                Size {
                    width: 1,
                    height: 1,
                },
                ResizeFilter::Area,
                None,
                true,
                None,
                false,
            ),
            WorkingPrecision::F64Reference
        );
        assert_eq!(
            effective_working_precision(
                WorkingPrecision::F32,
                8,
                Size {
                    width: 1200,
                    height: 800,
                },
                Size {
                    width: 600,
                    height: 400,
                },
                ResizeFilter::Lanczos3,
                None,
                true,
                None,
                false,
            ),
            WorkingPrecision::F32
        );
    }

    #[test]
    #[allow(clippy::too_many_lines)]
    fn flatten_precision_promotes_lanczos3_deep_area_and_long_area_resizes() {
        let white = Some(crate::flatten::FlattenOptions::white());
        // Resizing Lanczos3 with flatten promotes to F64Reference (even 7x1 -> 6x1 8-bit).
        assert_eq!(
            effective_working_precision(
                WorkingPrecision::F32,
                8,
                Size {
                    width: 7,
                    height: 1,
                },
                Size {
                    width: 6,
                    height: 1,
                },
                ResizeFilter::Lanczos3,
                None,
                false,
                white,
                false,
            ),
            WorkingPrecision::F64Reference
        );
        // 1:1 with flatten stays on F32 for both 8-bit and 16-bit (single tap = 1.0),
        // even for extended-range sources (no multi-tap cancellation).
        for depth in [8_u8, 16_u8] {
            for extended in [false, true] {
                assert_eq!(
                    effective_working_precision(
                        WorkingPrecision::F32,
                        depth,
                        Size {
                            width: 32,
                            height: 32,
                        },
                        Size {
                            width: 32,
                            height: 32,
                        },
                        ResizeFilter::Lanczos3,
                        None,
                        false,
                        white,
                        extended,
                    ),
                    WorkingPrecision::F32
                );
            }
        }
        // Short 8-bit bounded sRGB Area downscale stays on F32 SIMD; deep Area
        // or extended-range (ICC/P3/F32) Area promotes to F64Reference.
        assert_eq!(
            effective_working_precision(
                WorkingPrecision::F32,
                8,
                Size {
                    width: 128,
                    height: 128,
                },
                Size {
                    width: 64,
                    height: 64,
                },
                ResizeFilter::Area,
                None,
                false,
                white,
                false,
            ),
            WorkingPrecision::F32
        );
        assert_eq!(
            effective_working_precision(
                WorkingPrecision::F32,
                8,
                Size {
                    width: 4,
                    height: 1,
                },
                Size {
                    width: 1,
                    height: 1,
                },
                ResizeFilter::Area,
                None,
                false,
                white,
                true,
            ),
            WorkingPrecision::F64Reference
        );
        assert_eq!(
            effective_working_precision(
                WorkingPrecision::F32,
                16,
                Size {
                    width: 128,
                    height: 128,
                },
                Size {
                    width: 64,
                    height: 64,
                },
                ResizeFilter::Area,
                None,
                false,
                white,
                false,
            ),
            WorkingPrecision::F64Reference
        );
        // Long Area downscales (104x104->1x1, 1000x1->1x1, 40000x1->1x1) promote to F64Reference.
        for (w, h) in [(104_u32, 104_u32), (1000, 1), (40_000, 1)] {
            assert_eq!(
                effective_working_precision(
                    WorkingPrecision::F32,
                    8,
                    Size {
                        width: w,
                        height: h,
                    },
                    Size {
                        width: 1,
                        height: 1,
                    },
                    ResizeFilter::Area,
                    None,
                    false,
                    white,
                    false,
                ),
                WorkingPrecision::F64Reference
            );
        }
    }
}
