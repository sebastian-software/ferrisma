//! Chroma-aware native AVIF planar YUV pipeline (ADR-0046, issue #57).
//!
//! This module implements the explicitly opt-in gamma-domain native planar
//! AVIF-to-AVIF path. It stays strictly separate from the default linear-light
//! RGB working-space pipeline (ADR-0014, ADR-0016, ADR-0021) and never enables
//! itself silently.
//!
//! Two execution modes are supported:
//!
//! 1. **Zero-phase-shift crop-only passthrough** (`NativeYuvCropPassthrough`):
//!    when output dimensions equal the crop dimensions and the crop origin is
//!    aligned to the chroma subsampling grid (`crop.x % sub_x == 0` and
//!    `crop.y % sub_y == 0`), active plane row slices are forwarded directly from
//!    the decoded `avifImage` to the encoder `avifImage` with zero RGB
//!    materialization and zero resampling. Odd-origin subsampled crop-only
//!    requests are **never** silently phase-shifted; they are refused with
//!    `ChromaPhaseRequiresResampling` under `GammaDomainStrict` or routed back
//!    to the linear-light RGB path under `GammaDomainOrFallback`.
//! 2. **Chroma-aware gamma-domain planar resize** (`NativeYuvPlanarResize`):
//!    when output dimensions differ from crop dimensions, luma, chroma, and
//!    optional straight alpha are resampled separably in the input's gamma
//!    YCbCr domain using explicit AV1 chroma siting (`Unknown`/centered,
//!    `Vertical`/left, `Colocated`/top-left) so chroma and luma stay phase-
//!    aligned in luma extent space across even/odd dimensions and arbitrary
//!    crop origins. Straight alpha is handled by weighting `(Y - Y_zero)` and
//!    `(Cb/Cr - C_mid)` by alpha so transparent pixels do not bleed hidden
//!    color into edges.

use crate::error::Error;
use crate::geometry::Rect;
use crate::quality::Filter;

#[cfg(all(feature = "avif-read", feature = "avif-write"))]
use std::time::Instant;

#[cfg(all(feature = "avif-read", feature = "avif-write"))]
use ferrisma_avif_read::{YuvFormat as ReadYuvFormat, YuvPlane};
#[cfg(all(feature = "avif-read", feature = "avif-write"))]
use ferrisma_avif_write::{
    Chroma as WriteChroma, ChromaSamplePosition, YuvConfig, YuvFrame as WriteYuvFrame, YuvRange,
};

#[cfg(all(feature = "avif-read", feature = "avif-write"))]
use crate::cancellation::ProcessingControl;
#[cfg(all(feature = "avif-read", feature = "avif-write"))]
use crate::codecs::avif::{AvifNativeYuvInfo, AvifSource};
#[cfg(all(feature = "avif-read", feature = "avif-write"))]
use crate::codecs::memory::{
    DecoderMemoryContext, EncoderMemoryContext, estimate_decoder_internal_memory,
    estimate_encoder_internal_memory,
};
#[cfg(all(feature = "avif-read", feature = "avif-write"))]
use crate::decoder::{DecodeSource, WorkCount};
#[cfg(all(feature = "avif-read", feature = "avif-write"))]
use crate::discarded::Discarded;
#[cfg(all(feature = "avif-read", feature = "avif-write"))]
use crate::geometry::Size;
#[cfg(all(feature = "avif-read", feature = "avif-write"))]
use crate::memory::MemoryBudget;
#[cfg(all(feature = "avif-read", feature = "avif-write"))]
use crate::pipeline::{
    AvifOptions, ChromaSubsampling, ColorSignal, DecodeScaling, DecoderWork, ExecutionPath,
    ImageFormat, KernelLevel, KernelLevelReason, Output, OutputFormat, ProcessingError,
    ProcessingErrorKind, ProcessingReportParams, RefusalReason, SourceAccess, StageTimings,
    TransformOptions, WorkingPrecision, build_processing_report, decoder_backend, public_rect,
};

/// AV1 / H.273 chroma sample siting along horizontal and vertical subsampled
/// axes, in luma-extent units (where luma sample `i` spans `[i, i + 1]` and
/// sits at `i + 0.5`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ChromaSiting {
    /// Unspecified / centered (`0`): horizontal `1.0`, vertical `1.0` for 2×.
    Centered,
    /// Vertically centered, horizontally co-sited (`1`, MPEG-2 / BT.709):
    /// horizontal `0.5`, vertical `1.0` for 2×.
    Vertical,
    /// Co-sited with top-left luma (`2`, UHD BT.2020 / H.265 type 2):
    /// horizontal `0.5`, vertical `0.5` for 2×.
    Colocated,
}

impl ChromaSiting {
    /// Chroma sample center offset within a `2`-luma-pixel cell along `(x, y)`.
    #[must_use]
    pub(crate) const fn luma_extent_offsets(self) -> (f64, f64) {
        match self {
            Self::Centered => (1.0, 1.0),
            Self::Vertical => (0.5, 1.0),
            Self::Colocated => (0.5, 0.5),
        }
    }
}

/// True when `crop`'s origin lies on the subsampling grid `(sub_x, sub_y)`, so
/// a 1:1 crop-only view preserves exact chroma phase without resampling.
#[must_use]
pub(crate) const fn is_aligned_crop_origin(crop: Rect, sub_x: u32, sub_y: u32) -> bool {
    crop.x.is_multiple_of(sub_x) && crop.y.is_multiple_of(sub_y)
}

/// Compact 1D tap table for separable siting-aware resampling.
#[derive(Clone, Debug)]
pub(crate) struct SitingTapTable {
    /// Slice bounds `(start, len)` into `indices` and `weights` per output sample.
    ranges: Vec<(usize, usize)>,
    indices: Vec<u32>,
    weights: Vec<f64>,
    /// Maximum vertical span `(last - first + 1)` across all output positions.
    #[cfg_attr(
        not(all(feature = "avif-read", feature = "avif-write")),
        allow(dead_code, reason = "consumed by the AVIF-to-AVIF planar resampler")
    )]
    max_span: usize,
}

impl SitingTapTable {
    /// Build normalized separable filter taps mapping output plane positions
    /// `0..out_plane_len` back into source plane indices `0..plane_len`,
    /// aligned in luma-extent space according to `subsampling` and
    /// `siting_offset_luma`.
    ///
    /// Filter support stays strictly inside the source plane indices covering
    /// the luma crop `[crop_start_luma, crop_start_luma + crop_len_luma)` so
    /// no samples outside the crop leak across crop boundaries (ADR-0003).
    #[allow(clippy::too_many_arguments, clippy::too_many_lines)]
    pub(crate) fn build(
        plane_len: u32,
        crop_start_luma: u32,
        crop_len_luma: u32,
        out_len_luma: u32,
        out_plane_len: u32,
        subsampling: u32,
        siting_offset_luma: f64,
        filter: Filter,
    ) -> Result<Self, Error> {
        if plane_len == 0
            || crop_len_luma == 0
            || out_len_luma == 0
            || out_plane_len == 0
            || !matches!(subsampling, 1 | 2)
        {
            return Err(Error::InvalidDimensions);
        }
        let crop_end_luma = crop_start_luma
            .checked_add(crop_len_luma)
            .ok_or(Error::GeometryOverflow)?;
        let min_index = crop_start_luma / subsampling;
        let max_index = ((crop_end_luma - 1) / subsampling).min(plane_len - 1);
        if min_index > max_index {
            return Err(Error::OutOfBounds);
        }

        let ratio = f64::from(crop_len_luma) / f64::from(out_len_luma);
        let scale = ratio.max(1.0);
        let radius = match filter {
            Filter::Area => scale * 0.5,
            Filter::Lanczos3 => scale * 3.0,
        };
        let offset = if subsampling == 1 {
            0.5
        } else {
            siting_offset_luma
        };

        let out_count = usize::try_from(out_plane_len).map_err(|_| Error::GeometryOverflow)?;
        let mut ranges = Vec::new();
        ranges
            .try_reserve_exact(out_count)
            .map_err(|_| Error::AllocationFailed)?;
        let mut indices = Vec::new();
        let mut weights = Vec::new();
        let mut max_span = 1_usize;

        for at in 0..out_plane_len {
            let start_pos = indices.len();
            let out_luma_ext = f64::from(subsampling) * f64::from(at) + offset;
            let src_luma_ext = f64::from(crop_start_luma) + out_luma_ext * ratio;
            let center = (src_luma_ext - offset) / f64::from(subsampling);

            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let first = (center - radius - 1.0)
                .floor()
                .max(f64::from(min_index))
                .min(f64::from(max_index)) as u32;
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let last = (center + radius + 1.0)
                .ceil()
                .max(f64::from(min_index))
                .min(f64::from(max_index)) as u32;

            let mut sum = 0.0_f64;
            if first <= last {
                for index in first..=last {
                    let sample = f64::from(index);
                    let weight = match filter {
                        Filter::Area => ((sample + 0.5).min(center + radius)
                            - (sample - 0.5).max(center - radius))
                        .max(0.0),
                        Filter::Lanczos3 => {
                            let d = (sample - center) / scale;
                            if d.abs() < 3.0 {
                                sinc(d) * sinc(d / 3.0)
                            } else {
                                0.0
                            }
                        }
                    };
                    if weight.abs() > f64::EPSILON {
                        indices.push(index);
                        weights.push(weight);
                        sum += weight;
                    }
                }
            }

            let count = indices.len() - start_pos;
            if count == 0 || !sum.is_finite() || sum.abs() < f64::EPSILON {
                // Fallback for degenerate single-sample boundaries: snap to
                // the nearest valid index inside the crop.
                indices.truncate(start_pos);
                weights.truncate(start_pos);
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                let nearest = center
                    .round()
                    .clamp(f64::from(min_index), f64::from(max_index))
                    as u32;
                indices.push(nearest);
                weights.push(1.0);
                ranges.push((start_pos, 1));
            } else {
                for w in &mut weights[start_pos..] {
                    *w /= sum;
                }
                let span = usize::try_from(indices[indices.len() - 1] - indices[start_pos] + 1)
                    .map_err(|_| Error::GeometryOverflow)?;
                max_span = max_span.max(span);
                ranges.push((start_pos, count));
            }
        }

        Ok(Self {
            ranges,
            indices,
            weights,
            max_span,
        })
    }

    #[cfg(all(feature = "avif-read", feature = "avif-write"))]
    #[must_use]
    pub(crate) fn len(&self) -> usize {
        self.ranges.len()
    }

    #[must_use]
    pub(crate) fn taps(&self, out_pos: usize) -> (&[u32], &[f64]) {
        let (start, len) = self.ranges[out_pos];
        (
            &self.indices[start..start + len],
            &self.weights[start..start + len],
        )
    }

    #[cfg(all(feature = "avif-read", feature = "avif-write"))]
    #[must_use]
    pub(crate) fn max_span(&self) -> usize {
        self.max_span
    }

    #[cfg(all(feature = "avif-read", feature = "avif-write"))]
    #[must_use]
    pub(crate) fn estimated_bytes(&self) -> usize {
        self.ranges.len() * std::mem::size_of::<(usize, usize)>()
            + self.indices.len() * std::mem::size_of::<u32>()
            + self.weights.len() * std::mem::size_of::<f64>()
    }
}

fn sinc(x: f64) -> f64 {
    if x.abs() < 1.0e-12 {
        1.0
    } else {
        let p = x * std::f64::consts::PI;
        p.sin() / p
    }
}

/// Reason why an AVIF-to-AVIF request cannot execute on the native YUV path.
#[cfg(all(feature = "avif-read", feature = "avif-write"))]
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum NativeYuvIneligible {
    /// Subsampled crop-only request has an odd crop origin, which would
    /// silently shift chroma phase without resampling (ADR-0011, ADR-0046).
    OddOriginCropOnly,
    /// Another precondition (format, depth, chroma layout, ICC, orientation,
    /// premultiplied alpha, monochrome, matrix, or reserved chroma siting)
    /// prevents native YUV execution.
    Precondition(&'static str),
}

/// Validated execution mode for an eligible AVIF-to-AVIF native YUV request.
#[cfg(all(feature = "avif-read", feature = "avif-write"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NativeYuvMode {
    CropPassthrough,
    PlanarResize,
}

#[cfg(all(feature = "avif-read", feature = "avif-write"))]
#[derive(Clone, Copy, Debug)]
pub(crate) struct NativeYuvPlan {
    pub mode: NativeYuvMode,
    pub siting: ChromaSiting,
    pub write_chroma: WriteChroma,
    pub write_range: YuvRange,
    pub write_chroma_pos: ChromaSamplePosition,
    pub sub_x: u32,
    pub sub_y: u32,
    pub output_primaries: u16,
    pub output_transfer: u16,
    pub output_matrix: u16,
}

/// Evaluate whether an already-parsed AVIF source and resolved request meet
/// every precondition for native planar YUV execution (ADR-0046).
#[cfg(all(feature = "avif-read", feature = "avif-write"))]
#[allow(clippy::too_many_arguments)]
pub(crate) fn plan_native_yuv(
    native: AvifNativeYuvInfo,
    orientation_is_identity: bool,
    has_icc: bool,
    color_signal: ColorSignal,
    avif_options: &AvifOptions,
    output_depth: u8,
    crop: Rect,
    target_size: Size,
) -> Result<NativeYuvPlan, NativeYuvIneligible> {
    if !orientation_is_identity {
        return Err(NativeYuvIneligible::Precondition(
            "native YUV requires identity orientation (irot/imir or explicit rotate/flip/flop transforms require RGB reorientation)",
        ));
    }
    if has_icc {
        return Err(NativeYuvIneligible::Precondition(
            "native YUV cannot execute an embedded ICC color transform",
        ));
    }
    if native.has_alpha && native.alpha_premultiplied {
        return Err(NativeYuvIneligible::Precondition(
            "native YUV requires straight alpha; premultiplied alpha requires RGB un-premultiplication",
        ));
    }
    if output_depth != native.depth {
        return Err(NativeYuvIneligible::Precondition(
            "native YUV requires output depth to match the input AVIF bit depth",
        ));
    }
    let (write_chroma, expected_opt_chroma, sub_x, sub_y) = match native.yuv_format {
        ReadYuvFormat::Yuv420 => (WriteChroma::Yuv420, ChromaSubsampling::Yuv420, 2, 2),
        ReadYuvFormat::Yuv422 => (WriteChroma::Yuv422, ChromaSubsampling::Yuv422, 2, 1),
        ReadYuvFormat::Yuv444 => (WriteChroma::Yuv444, ChromaSubsampling::Yuv444, 1, 1),
        ReadYuvFormat::Yuv400 => {
            return Err(NativeYuvIneligible::Precondition(
                "native YUV does not apply to monochrome (YUV 4:0:0) AVIF inputs",
            ));
        }
    };
    if avif_options.chroma() != expected_opt_chroma {
        return Err(NativeYuvIneligible::Precondition(
            "native YUV requires AvifOptions::chroma to match the input AVIF chroma subsampling",
        ));
    }
    let siting = match native.chroma_sample_position {
        ChromaSamplePosition::Unknown => ChromaSiting::Centered,
        ChromaSamplePosition::Vertical => ChromaSiting::Vertical,
        ChromaSamplePosition::Colocated => ChromaSiting::Colocated,
        ChromaSamplePosition::Reserved => {
            return Err(NativeYuvIneligible::Precondition(
                "native YUV refuses reserved AV1 chroma sample position (3)",
            ));
        }
    };
    let write_chroma_pos = native.chroma_sample_position;
    // Admit standard non-constant-luminance YCbCr matrices (BT.709, BT.470BG,
    // BT.601, BT.2020 NCL, or unspecified which AV1/libavif defaults to BT.601).
    // Refuse Identity RGB (matrix 0) and constant-luminance BT.2020 (matrix 10).
    if !matches!(native.matrix_coefficients, 1 | 2 | 5 | 6 | 9) {
        return Err(NativeYuvIneligible::Precondition(
            "native YUV requires a supported non-identity YCbCr matrix (BT.709, BT.601, BT.470BG, or BT.2020 NCL)",
        ));
    }

    let (output_primaries, output_transfer, output_matrix) = match color_signal {
        ColorSignal::AssumedSrgb => (
            1_u16,
            13_u16,
            if native.matrix_coefficients == 2 {
                6
            } else {
                native.matrix_coefficients
            },
        ),
        ColorSignal::Cicp => (
            native.color_primaries,
            native.transfer_characteristics,
            native.matrix_coefficients,
        ),
        _ => {
            return Err(NativeYuvIneligible::Precondition(
                "native YUV cannot execute an ICC-managed color signal",
            ));
        }
    };
    let write_range = native.yuv_range;

    let mode = if crop.width == target_size.width && crop.height == target_size.height {
        if !is_aligned_crop_origin(crop, sub_x, sub_y) {
            return Err(NativeYuvIneligible::OddOriginCropOnly);
        }
        NativeYuvMode::CropPassthrough
    } else {
        NativeYuvMode::PlanarResize
    };

    Ok(NativeYuvPlan {
        mode,
        siting,
        write_chroma,
        write_range,
        write_chroma_pos,
        sub_x,
        sub_y,
        output_primaries,
        output_transfer,
        output_matrix,
    })
}

/// Convert an ineligibility reason into a typed `ProcessingError` when
/// `NativeYuvPolicy::GammaDomainStrict` is active.
#[cfg(all(feature = "avif-read", feature = "avif-write"))]
pub(crate) fn strict_ineligible_error(reason: &NativeYuvIneligible) -> ProcessingError {
    match reason {
        NativeYuvIneligible::OddOriginCropOnly => ProcessingError::refused(
            ProcessingErrorKind::UnsupportedInput,
            Some(RefusalReason::ChromaPhaseRequiresResampling),
            "unaligned subsampled crop-only request cannot preserve chroma phase without resampling",
        ),
        NativeYuvIneligible::Precondition(detail) => ProcessingError::refused(
            ProcessingErrorKind::UnsupportedInput,
            Some(RefusalReason::NativeYuvPrecondition),
            *detail,
        ),
    }
}

/// Execute an eligible AVIF-to-AVIF native planar YUV transform directly from
/// `source`'s decoded `avifImage` planes into `ferrisma_avif_write::YuvFrame`.
#[cfg(all(feature = "avif-read", feature = "avif-write"))]
#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
pub(crate) fn execute_native_yuv(
    mut source: AvifSource<'_>,
    plan: NativeYuvPlan,
    avif_options: &AvifOptions,
    options: &TransformOptions,
    color_signal: ColorSignal,
    crop: Rect,
    target_size: Size,
    transform_threads: usize,
    encoder_threads: usize,
    control: ProcessingControl<'_>,
    started: Instant,
) -> Result<Output, ProcessingError> {
    let stored_size = source.info().size;
    let native_info = source.native_yuv_info();
    let mut discarded = source.discarded();
    discarded.insert_if(source.has_embedded_icc(), Discarded::IccProfile);
    discarded.insert_if(
        crate::hdr::sdr_drops_hdr_metadata(source.hdr_metadata(), None),
        Discarded::HdrMetadata,
    );
    let budget = MemoryBudget::new(options.max_managed_bytes());

    let yuv_config = YuvConfig {
        width: target_size.width,
        height: target_size.height,
        has_alpha: native_info.has_alpha,
        quality: avif_options.quality(),
        alpha_quality: avif_options.alpha_quality(),
        speed: avif_options.speed(),
        threads: encoder_threads,
        chroma: plan.write_chroma,
        depth: native_info.depth,
        range: plan.write_range,
        chroma_sample_position: plan.write_chroma_pos,
        color_primaries: plan.output_primaries,
        transfer_characteristics: plan.output_transfer,
        matrix_coefficients: plan.output_matrix,
    };

    let encoder_yuv_bytes =
        ferrisma_avif_write::required_yuv_frame_bytes(&yuv_config).map_err(map_write_error)?;
    let equivalent_rgb_config = ferrisma_avif_write::Config {
        width: target_size.width,
        height: target_size.height,
        has_alpha: native_info.has_alpha,
        quality: avif_options.quality(),
        alpha_quality: avif_options.alpha_quality(),
        speed: avif_options.speed(),
        threads: encoder_threads,
        chroma: plan.write_chroma,
        depth: native_info.depth,
        sample_depth: native_info.depth,
    };
    let equivalent_encoder_rgb_bytes =
        ferrisma_avif_write::required_frame_bytes(&equivalent_rgb_config)
            .map_err(map_write_error)?;
    let avoided_encoder_strip_bytes =
        equivalent_encoder_rgb_bytes.saturating_sub(encoder_yuv_bytes);
    let avoided_decoder_rgb_bytes =
        avoided_decoder_rgb_buffer_bytes(stored_size, native_info.has_alpha, native_info.depth);
    let avoided_rgb_materialization_bytes =
        avoided_decoder_rgb_bytes.saturating_add(avoided_encoder_strip_bytes);

    let frame_reservation = budget.reserve_external(encoder_yuv_bytes)?;
    control.check()?;

    let mut writer = WriteYuvFrame::new(yuv_config).map_err(map_write_error)?;
    let sanitized_metadata = crate::pipeline::extract_and_sanitize_metadata(
        &source,
        options.metadata_policy(),
        &budget,
    )?;
    if let Some(meta) = sanitized_metadata.as_deref() {
        writer
            .set_metadata(meta.exif.as_deref(), meta.xmp.as_deref())
            .map_err(map_write_error)?;
    }
    source.set_decode_threads(transform_threads);

    let decoder_internal_memory = estimate_decoder_internal_memory(DecoderMemoryContext {
        format: ImageFormat::Avif,
        avif_decoder: options.avif_decoder(),
        stored_size,
        layout: source.info().layout,
        depth: native_info.depth,
        access: source.info().access,
        decode_threads: transform_threads,
        jpeg_progressive: false,
    });
    let open = started.elapsed();

    control.check()?;
    let decode_started = Instant::now();
    let yuv_in = source.decode_native_yuv()?;
    let decode_time = decode_started.elapsed();
    control.check()?;

    // Defensive post-decode consistency check against parsed metadata.
    if yuv_in.width != stored_size.width
        || yuv_in.height != stored_size.height
        || yuv_in.depth != native_info.depth
        || yuv_in.yuv_format != native_info.yuv_format
        || yuv_in.alpha.is_some() != native_info.has_alpha
        || yuv_in.alpha_premultiplied
    {
        return Err(ProcessingError::new(
            ProcessingErrorKind::MalformedInput,
            "decoded AVIF YUV planes disagreed with parsed container metadata",
        ));
    }
    let (Some(u_in), Some(v_in)) = (yuv_in.u, yuv_in.v) else {
        return Err(ProcessingError::new(
            ProcessingErrorKind::Internal,
            "decoded color AVIF is missing chroma planes",
        ));
    };

    let transform_started = Instant::now();
    let hidden_color_discarded = match plan.mode {
        NativeYuvMode::CropPassthrough => {
            forward_crop_passthrough(
                &yuv_in.y,
                &u_in,
                &v_in,
                yuv_in.alpha.as_ref(),
                crop,
                plan.sub_x,
                plan.sub_y,
                &mut writer,
                control,
            )?;
            false
        }
        NativeYuvMode::PlanarResize => resize_planar_yuv(
            &yuv_in.y,
            &u_in,
            &v_in,
            yuv_in.alpha.as_ref(),
            native_info.depth,
            native_info.yuv_range,
            plan.siting,
            plan.sub_x,
            plan.sub_y,
            crop,
            target_size,
            options.filter(),
            options.precision(),
            &budget,
            &mut writer,
            control,
        )?,
    };
    let transform_time = transform_started.elapsed();
    let (discarded, preserved_metadata) = crate::pipeline::finalize_target_discarded(
        discarded,
        false,
        native_info.depth,
        native_info.depth,
        hidden_color_discarded,
        sanitized_metadata.as_deref(),
        true,
        None,
    );

    // Release the borrowed decoded frame before encoding.
    drop(source);
    control.check()?;

    let encode_started = Instant::now();
    let encoded_bytes = writer
        .finish_with_limit(options.max_output_bytes())
        .map_err(map_bounded_write_error)?;
    let encode_time = encode_started.elapsed();
    drop(frame_reservation);
    control.check()?;

    if encoded_bytes.len() > options.max_output_bytes() {
        return Err(Error::OutputLimitExceeded {
            needed: encoded_bytes.len(),
            limit: options.max_output_bytes(),
        }
        .into());
    }

    let encoder_backend = "libavif/aom";
    let encoder_internal_memory = estimate_encoder_internal_memory(EncoderMemoryContext {
        output: options.output(),
        encoder_backend,
        is_builtin: true,
        width: target_size.width,
        height: target_size.height,
        has_alpha: native_info.has_alpha,
        depth: native_info.depth,
        encoder_threads,
        jxl_codec_internal_bytes: None,
    });

    let full_frame = Rect::new(0, 0, stored_size.width, stored_size.height)?;
    let full_pixels = u64::from(stored_size.width) * u64::from(stored_size.height);
    let crop_pixels = u64::from(crop.width) * u64::from(crop.height);
    let (execution_path, kernel_level_reason) = match plan.mode {
        NativeYuvMode::CropPassthrough => (
            ExecutionPath::NativeYuvCropPassthrough,
            KernelLevelReason::Bypassed,
        ),
        // The planar resampler runs a dedicated scalar loop and does not
        // dispatch `ferrisma-kernels` (issue #515).
        NativeYuvMode::PlanarResize => (
            ExecutionPath::NativeYuvPlanarResize,
            KernelLevelReason::Bypassed,
        ),
    };

    let report = build_processing_report(ProcessingReportParams {
        input_access: SourceAccess::FullFrameFallback,
        decoder_requests: 1,
        decoder_full_frame_buffers: 0,
        engine_full_frame_intermediates: 0,
        orientation_buffer_bytes: 0,
        encoder_output_frame_bytes: encoder_yuv_bytes,
        peak_managed_bytes: budget.snapshot().peak,
        opaque_decoder_memory: true,
        opaque_encoder_memory: true,
        decoder_internal_memory,
        encoder_internal_memory,
        decoder_work: DecoderWork {
            crop: public_rect(crop),
            requested: public_rect(crop),
            codec_request: public_rect(crop),
            codec_output: public_rect(full_frame),
            overfetch_pixels: full_pixels.saturating_sub(crop_pixels),
            reconstructed_pixels: WorkCount::Exact(full_pixels),
            entropy_rows: WorkCount::Exact(u64::from(stored_size.height)),
            delivered_rows: u64::from(crop.height),
            wrapper_copied_bytes: 0,
            decode_scaling_requested: options.decode_scaling(),
            decode_scaling_achieved: DecodeScaling::FullResolution,
        },
        color_signal,
        working_precision: options.precision(),
        kernel_level: KernelLevel::Scalar,
        kernel_level_reason,
        encoder_threads,
        transform_threads: 1,
        decoder_backend: decoder_backend(ImageFormat::Avif, options.avif_decoder()),
        encoder_backend,
        input_depth: native_info.depth,
        output_depth: native_info.depth,
        native_yuv_policy: options.native_yuv_policy(),
        execution_path,
        avoided_rgb_materialization_bytes,
        hdr_policy: options.hdr_policy(),
        hdr_tone_mapping: None,
        hdr_output: None,
        metadata_policy: options.metadata_policy(),
        preserved_metadata,
        sharpen: None,
        flatten: None,
        composite_layers: 0,
        overlay_decoder_requests: 0,
        overlay_buffer_bytes: 0,
        extend: None,
        discarded,
        timings: StageTimings {
            open,
            decode: decode_time,
            transform: transform_time,
            encode: encode_time,
            total: started.elapsed(),
        },
    });

    Ok(Output {
        format: OutputFormat::Avif,
        bytes: encoded_bytes,
        width: target_size.width,
        height: target_size.height,
        report,
    })
}

/// Known RGB(A) decoded frame buffer bytes avoided by skipping
/// `AvifSource::read_region`'s RGB materialization.
#[cfg(all(feature = "avif-read", feature = "avif-write"))]
fn avoided_decoder_rgb_buffer_bytes(stored_size: Size, has_alpha: bool, depth: u8) -> usize {
    let channels: usize = if has_alpha { 4 } else { 3 };
    let sample_bytes: usize = if depth > 8 { 2 } else { 1 };
    let width = usize::try_from(stored_size.width).unwrap_or(usize::MAX);
    let height = usize::try_from(stored_size.height).unwrap_or(usize::MAX);
    width
        .saturating_mul(height)
        .saturating_mul(channels)
        .saturating_mul(sample_bytes)
}

#[cfg(all(feature = "avif-read", feature = "avif-write"))]
fn map_write_error(error: ferrisma_avif_write::EncodeError) -> ProcessingError {
    ProcessingError::from(crate::own_avif::map_writer_error(error))
}

#[cfg(all(feature = "avif-read", feature = "avif-write"))]
fn map_bounded_write_error(error: ferrisma_avif_write::BoundedEncodeError) -> ProcessingError {
    ProcessingError::from(crate::own_avif::map_bounded_writer_error(error))
}

/// Forward exact aligned crop sub-rectangles from borrowed decoded YUV(A)
/// planes directly into the encoder `YuvFrame` without resampling or extra
/// pixel buffers.
#[cfg(all(feature = "avif-read", feature = "avif-write"))]
#[allow(clippy::too_many_arguments)]
fn forward_crop_passthrough(
    y_plane: &YuvPlane<'_>,
    u_plane: &YuvPlane<'_>,
    v_plane: &YuvPlane<'_>,
    alpha_plane: Option<&YuvPlane<'_>>,
    crop: Rect,
    sub_x: u32,
    sub_y: u32,
    writer: &mut WriteYuvFrame,
    control: ProcessingControl<'_>,
) -> Result<(), ProcessingError> {
    let chroma_x = crop.x / sub_x;
    let chroma_y = crop.y / sub_y;
    let chroma_w = crop.width.div_ceil(sub_x);
    let chroma_h = crop.height.div_ceil(sub_y);

    for row in 0..crop.height {
        control.check()?;
        let slice = y_plane
            .row_slice(crop.y + row, crop.x, crop.width)
            .ok_or(Error::OutOfBounds)?;
        writer
            .write_y_row_bytes(row, slice)
            .map_err(map_write_error)?;
    }
    for row in 0..chroma_h {
        control.check()?;
        let u_slice = u_plane
            .row_slice(chroma_y + row, chroma_x, chroma_w)
            .ok_or(Error::OutOfBounds)?;
        writer
            .write_u_row_bytes(row, u_slice)
            .map_err(map_write_error)?;
        let v_slice = v_plane
            .row_slice(chroma_y + row, chroma_x, chroma_w)
            .ok_or(Error::OutOfBounds)?;
        writer
            .write_v_row_bytes(row, v_slice)
            .map_err(map_write_error)?;
    }
    if let Some(alpha) = alpha_plane {
        for row in 0..crop.height {
            control.check()?;
            let slice = alpha
                .row_slice(crop.y + row, crop.x, crop.width)
                .ok_or(Error::OutOfBounds)?;
            writer
                .write_alpha_row_bytes(row, slice)
                .map_err(map_write_error)?;
        }
    }
    Ok(())
}

/// The active samples of one row of a borrowed `YuvPlane`.
#[cfg(all(feature = "avif-read", feature = "avif-write"))]
#[derive(Clone, Copy)]
struct PlaneRow<'a> {
    bytes: &'a [u8],
    wide: bool,
}

#[cfg(all(feature = "avif-read", feature = "avif-write"))]
impl<'a> PlaneRow<'a> {
    fn new(plane: &YuvPlane<'a>, y: u32) -> Result<Self, Error> {
        Ok(Self {
            bytes: plane.row(y).ok_or(Error::OutOfBounds)?,
            wide: plane.sample_bytes() == 2,
        })
    }

    /// Sample `x` as `f64`.
    #[inline]
    fn sample(self, x: u32) -> f64 {
        let x = x as usize;
        if self.wide {
            f64::from(u16::from_ne_bytes([
                self.bytes[2 * x],
                self.bytes[2 * x + 1],
            ]))
        } else {
            f64::from(self.bytes[x])
        }
    }
}

/// Separable chroma-aware gamma-domain planar YUV(A) resampler.
///
/// Returns `true` if transparent pixels (`alpha == 0`) inside the crop carried
/// non-neutral Y/U/V color that alpha-weighted filtering discarded
/// (`Discarded::HiddenColor`, ADR-0042).
#[cfg(all(feature = "avif-read", feature = "avif-write"))]
#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
fn resize_planar_yuv(
    y_plane: &YuvPlane<'_>,
    u_plane: &YuvPlane<'_>,
    v_plane: &YuvPlane<'_>,
    alpha_plane: Option<&YuvPlane<'_>>,
    depth: u8,
    range: YuvRange,
    siting: ChromaSiting,
    sub_x: u32,
    sub_y: u32,
    crop: Rect,
    target_size: Size,
    filter: Filter,
    precision: WorkingPrecision,
    budget: &MemoryBudget,
    writer: &mut WriteYuvFrame,
    control: ProcessingControl<'_>,
) -> Result<bool, ProcessingError> {
    let (siting_x, siting_y) = siting.luma_extent_offsets();
    let max_sample = (1_u32 << depth) - 1;
    let max_sample_f = f64::from(max_sample);
    let y_zero = match range {
        YuvRange::Full => 0.0_f64,
        YuvRange::Limited => f64::from(16_u32 << (depth - 8)),
    };
    let c_mid = f64::from(1_u32 << (depth - 1));

    let luma_h = SitingTapTable::build(
        y_plane.width(),
        crop.x,
        crop.width,
        target_size.width,
        target_size.width,
        1,
        0.5,
        filter,
    )?;
    let luma_v = SitingTapTable::build(
        y_plane.height(),
        crop.y,
        crop.height,
        target_size.height,
        target_size.height,
        1,
        0.5,
        filter,
    )?;

    let out_chroma_w = target_size.width.div_ceil(sub_x);
    let out_chroma_h = target_size.height.div_ceil(sub_y);
    let chroma_h = SitingTapTable::build(
        u_plane.width(),
        crop.x,
        crop.width,
        target_size.width,
        out_chroma_w,
        sub_x,
        siting_x,
        filter,
    )?;
    let chroma_v = SitingTapTable::build(
        u_plane.height(),
        crop.y,
        crop.height,
        target_size.height,
        out_chroma_h,
        sub_y,
        siting_y,
        filter,
    )?;

    let tap_bytes = luma_h.estimated_bytes()
        + luma_v.estimated_bytes()
        + chroma_h.estimated_bytes()
        + chroma_v.estimated_bytes();
    let _tap_reservation = budget.reserve_external(tap_bytes)?;

    if let Some(alpha) = alpha_plane {
        let mut hidden_color = false;
        // Stream Y and A together so straight alpha premultiplies (Y - Y_zero).
        resample_luma_with_alpha(
            y_plane,
            alpha,
            &luma_h,
            &luma_v,
            depth,
            max_sample_f,
            y_zero,
            precision,
            budget,
            writer,
            control,
            &mut hidden_color,
        )?;
        // Stream U and V together weighted by block-averaged straight alpha.
        resample_chroma_with_alpha(
            u_plane,
            v_plane,
            alpha,
            &chroma_h,
            &chroma_v,
            sub_x,
            sub_y,
            depth,
            max_sample_f,
            c_mid,
            precision,
            budget,
            writer,
            control,
            &mut hidden_color,
        )?;
        Ok(hidden_color)
    } else {
        resample_opaque_plane(
            y_plane,
            &luma_h,
            &luma_v,
            depth,
            max_sample_f,
            precision,
            budget,
            control,
            OpaquePlaneTarget::Y,
            writer,
        )?;
        resample_opaque_plane(
            u_plane,
            &chroma_h,
            &chroma_v,
            depth,
            max_sample_f,
            precision,
            budget,
            control,
            OpaquePlaneTarget::U,
            writer,
        )?;
        resample_opaque_plane(
            v_plane,
            &chroma_h,
            &chroma_v,
            depth,
            max_sample_f,
            precision,
            budget,
            control,
            OpaquePlaneTarget::V,
            writer,
        )?;
        Ok(false)
    }
}

#[cfg(all(feature = "avif-read", feature = "avif-write"))]
#[derive(Clone, Copy)]
enum OpaquePlaneTarget {
    Y,
    U,
    V,
}

#[cfg(all(feature = "avif-read", feature = "avif-write"))]
#[inline]
fn quantize_sample(value: f64, max_sample: f64) -> u16 {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    {
        value.round().clamp(0.0, max_sample) as u16
    }
}

/// Resample one opaque plane using a budgeted horizontal-row ring cache.
#[cfg(all(feature = "avif-read", feature = "avif-write"))]
#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
fn resample_opaque_plane(
    plane: &YuvPlane<'_>,
    h_taps: &SitingTapTable,
    v_taps: &SitingTapTable,
    depth: u8,
    max_sample: f64,
    precision: WorkingPrecision,
    budget: &MemoryBudget,
    control: ProcessingControl<'_>,
    target: OpaquePlaneTarget,
    writer: &mut WriteYuvFrame,
) -> Result<(), ProcessingError> {
    let out_w = h_taps.len();
    let out_h = v_taps.len();
    let ring_rows = v_taps.max_span().max(1);
    let ring_len = ring_rows
        .checked_mul(out_w)
        .ok_or(Error::GeometryOverflow)?;
    let use_f64 = precision == WorkingPrecision::F64Reference;

    let mut ring_f64 = if use_f64 {
        Some(budget.allocate_typed::<f64>(ring_len)?)
    } else {
        None
    };
    let mut ring_f32 = if use_f64 {
        None
    } else {
        Some(budget.allocate_typed::<f32>(ring_len)?)
    };
    let mut tags = vec![u32::MAX; ring_rows];

    let mut out_u8 = if depth == 8 {
        Some(budget.allocate(out_w)?)
    } else {
        None
    };
    let mut out_u16 = if depth > 8 {
        Some(budget.allocate_typed::<u16>(out_w)?)
    } else {
        None
    };

    for oy in 0..out_h {
        control.check()?;
        let (v_indices, v_weights) = v_taps.taps(oy);
        // Ensure every source row referenced by vertical taps is horizontally
        // resampled in the ring cache.
        for &src_y in v_indices {
            let slot = (src_y as usize) % ring_rows;
            if tags[slot] != src_y {
                let row_offset = slot * out_w;
                let row = PlaneRow::new(plane, src_y)?;
                if let Some(ref mut buf) = ring_f64 {
                    let dst = &mut buf.as_mut_slice()[row_offset..row_offset + out_w];
                    for (ox, out_slot) in dst.iter_mut().enumerate() {
                        let (h_idx, h_w) = h_taps.taps(ox);
                        let mut acc = 0.0_f64;
                        for (&sx, &w) in h_idx.iter().zip(h_w) {
                            acc += row.sample(sx) * w;
                        }
                        *out_slot = acc;
                    }
                } else if let Some(ref mut buf) = ring_f32 {
                    let dst = &mut buf.as_mut_slice()[row_offset..row_offset + out_w];
                    for (ox, out_slot) in dst.iter_mut().enumerate() {
                        let (h_idx, h_w) = h_taps.taps(ox);
                        let mut acc = 0.0_f32;
                        for (&sx, &w) in h_idx.iter().zip(h_w) {
                            #[allow(clippy::cast_possible_truncation)]
                            {
                                acc += (row.sample(sx) as f32) * (w as f32);
                            }
                        }
                        *out_slot = acc;
                    }
                }
                tags[slot] = src_y;
            }
        }

        // Vertical pass and quantization.
        let oy_u32 = u32::try_from(oy).map_err(|_| Error::GeometryOverflow)?;
        if let Some(ref mut row_buf) = out_u8 {
            let dst = row_buf.as_mut_slice();
            for (ox, out_slot) in dst.iter_mut().enumerate() {
                let acc = vertical_eval(
                    ring_f64
                        .as_ref()
                        .map(crate::memory::ManagedBuffer::as_slice),
                    ring_f32
                        .as_ref()
                        .map(crate::memory::ManagedBuffer::as_slice),
                    ring_rows,
                    out_w,
                    ox,
                    v_indices,
                    v_weights,
                );
                #[allow(clippy::cast_possible_truncation)]
                {
                    *out_slot = quantize_sample(acc, max_sample) as u8;
                }
            }
            match target {
                OpaquePlaneTarget::Y => writer.write_y_row_bytes(oy_u32, row_buf.as_slice()),
                OpaquePlaneTarget::U => writer.write_u_row_bytes(oy_u32, row_buf.as_slice()),
                OpaquePlaneTarget::V => writer.write_v_row_bytes(oy_u32, row_buf.as_slice()),
            }
            .map_err(map_write_error)?;
        } else if let Some(ref mut row_buf) = out_u16 {
            let dst = row_buf.as_mut_slice();
            for (ox, out_slot) in dst.iter_mut().enumerate() {
                let acc = vertical_eval(
                    ring_f64
                        .as_ref()
                        .map(crate::memory::ManagedBuffer::as_slice),
                    ring_f32
                        .as_ref()
                        .map(crate::memory::ManagedBuffer::as_slice),
                    ring_rows,
                    out_w,
                    ox,
                    v_indices,
                    v_weights,
                );
                *out_slot = quantize_sample(acc, max_sample);
            }
            match target {
                OpaquePlaneTarget::Y => writer.write_y_row_u16(oy_u32, row_buf.as_slice()),
                OpaquePlaneTarget::U => writer.write_u_row_u16(oy_u32, row_buf.as_slice()),
                OpaquePlaneTarget::V => writer.write_v_row_u16(oy_u32, row_buf.as_slice()),
            }
            .map_err(map_write_error)?;
        }
    }
    Ok(())
}

#[cfg(all(feature = "avif-read", feature = "avif-write"))]
#[inline]
fn vertical_eval(
    ring_f64: Option<&[f64]>,
    ring_f32: Option<&[f32]>,
    ring_rows: usize,
    out_w: usize,
    ox: usize,
    v_indices: &[u32],
    v_weights: &[f64],
) -> f64 {
    if let Some(buf) = ring_f64 {
        let mut acc = 0.0_f64;
        for (&src_y, &w) in v_indices.iter().zip(v_weights) {
            let slot = (src_y as usize) % ring_rows;
            acc += buf[slot * out_w + ox] * w;
        }
        acc
    } else if let Some(buf) = ring_f32 {
        let mut acc = 0.0_f32;
        for (&src_y, &w) in v_indices.iter().zip(v_weights) {
            let slot = (src_y as usize) % ring_rows;
            #[allow(clippy::cast_possible_truncation)]
            {
                acc += buf[slot * out_w + ox] * (w as f32);
            }
        }
        f64::from(acc)
    } else {
        0.0
    }
}

/// Resample luma `Y` and straight alpha `A` together, weighting `(Y - y_zero)`
/// by normalized straight alpha so transparent pixels do not bleed hidden luma
/// across edges.
#[cfg(all(feature = "avif-read", feature = "avif-write"))]
#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
fn resample_luma_with_alpha(
    y_plane: &YuvPlane<'_>,
    alpha_plane: &YuvPlane<'_>,
    h_taps: &SitingTapTable,
    v_taps: &SitingTapTable,
    depth: u8,
    max_sample: f64,
    y_zero: f64,
    precision: WorkingPrecision,
    budget: &MemoryBudget,
    writer: &mut WriteYuvFrame,
    control: ProcessingControl<'_>,
    hidden_color: &mut bool,
) -> Result<(), ProcessingError> {
    let out_w = h_taps.len();
    let out_h = v_taps.len();
    let ring_rows = v_taps.max_span().max(1);
    // Two channels per sample: [y_premult, alpha_norm].
    let row_elems = out_w.checked_mul(2).ok_or(Error::GeometryOverflow)?;
    let ring_len = ring_rows
        .checked_mul(row_elems)
        .ok_or(Error::GeometryOverflow)?;
    let use_f64 = precision == WorkingPrecision::F64Reference;
    let inv_max = 1.0_f64 / max_sample;

    let mut ring_f64 = if use_f64 {
        Some(budget.allocate_typed::<f64>(ring_len)?)
    } else {
        None
    };
    let mut ring_f32 = if use_f64 {
        None
    } else {
        Some(budget.allocate_typed::<f32>(ring_len)?)
    };
    let mut tags = vec![u32::MAX; ring_rows];

    let mut luma_out_u8 = if depth == 8 {
        Some(budget.allocate(out_w)?)
    } else {
        None
    };
    let mut alpha_out_u8 = if depth == 8 {
        Some(budget.allocate(out_w)?)
    } else {
        None
    };
    let mut luma_out_u16 = if depth > 8 {
        Some(budget.allocate_typed::<u16>(out_w)?)
    } else {
        None
    };
    let mut alpha_out_u16 = if depth > 8 {
        Some(budget.allocate_typed::<u16>(out_w)?)
    } else {
        None
    };

    for oy in 0..out_h {
        control.check()?;
        let (v_indices, v_weights) = v_taps.taps(oy);
        for &src_y in v_indices {
            let slot = (src_y as usize) % ring_rows;
            if tags[slot] != src_y {
                let row_offset = slot * row_elems;
                let y_row = PlaneRow::new(y_plane, src_y)?;
                let alpha_row = PlaneRow::new(alpha_plane, src_y)?;
                for ox in 0..out_w {
                    let (h_idx, h_w) = h_taps.taps(ox);
                    let mut acc_y = 0.0_f64;
                    let mut acc_a = 0.0_f64;
                    for (&sx, &w) in h_idx.iter().zip(h_w) {
                        let y_s = y_row.sample(sx);
                        let a_s = alpha_row.sample(sx);
                        if a_s == 0.0 && (y_s - y_zero).abs() > 0.5 {
                            *hidden_color = true;
                        }
                        let a_norm = a_s * inv_max;
                        acc_y += (y_s - y_zero) * a_norm * w;
                        acc_a += a_norm * w;
                    }
                    if let Some(ref mut buf) = ring_f64 {
                        buf.as_mut_slice()[row_offset + ox * 2] = acc_y;
                        buf.as_mut_slice()[row_offset + ox * 2 + 1] = acc_a;
                    } else if let Some(ref mut buf) = ring_f32 {
                        #[allow(clippy::cast_possible_truncation)]
                        {
                            buf.as_mut_slice()[row_offset + ox * 2] = acc_y as f32;
                            buf.as_mut_slice()[row_offset + ox * 2 + 1] = acc_a as f32;
                        }
                    }
                }
                tags[slot] = src_y;
            }
        }

        let oy_u32 = u32::try_from(oy).map_err(|_| Error::GeometryOverflow)?;
        for ox in 0..out_w {
            let mut y_pre = 0.0_f64;
            let mut a_val = 0.0_f64;
            if let Some(ref buf) = ring_f64 {
                let slice = buf.as_slice();
                for (&src_y, &w) in v_indices.iter().zip(v_weights) {
                    let base = ((src_y as usize) % ring_rows) * row_elems + ox * 2;
                    y_pre += slice[base] * w;
                    a_val += slice[base + 1] * w;
                }
            } else if let Some(ref buf) = ring_f32 {
                let slice = buf.as_slice();
                let mut yp = 0.0_f32;
                let mut av = 0.0_f32;
                for (&src_y, &w) in v_indices.iter().zip(v_weights) {
                    let base = ((src_y as usize) % ring_rows) * row_elems + ox * 2;
                    #[allow(clippy::cast_possible_truncation)]
                    let wf = w as f32;
                    yp += slice[base] * wf;
                    av += slice[base + 1] * wf;
                }
                y_pre = f64::from(yp);
                a_val = f64::from(av);
            }
            let a_clamped = a_val.clamp(0.0, 1.0);
            let y_out = if a_clamped > 1.0e-6 {
                y_zero + y_pre / a_clamped
            } else {
                y_zero
            };
            let qy = quantize_sample(y_out, max_sample);
            let qa = quantize_sample(a_clamped * max_sample, max_sample);
            if let (Some(ry), Some(ra)) = (&mut luma_out_u8, &mut alpha_out_u8) {
                #[allow(clippy::cast_possible_truncation)]
                {
                    ry.as_mut_slice()[ox] = qy as u8;
                    ra.as_mut_slice()[ox] = qa as u8;
                }
            } else if let (Some(ry), Some(ra)) = (&mut luma_out_u16, &mut alpha_out_u16) {
                ry.as_mut_slice()[ox] = qy;
                ra.as_mut_slice()[ox] = qa;
            }
        }

        if let (Some(ry), Some(ra)) = (&luma_out_u8, &alpha_out_u8) {
            writer
                .write_y_row_bytes(oy_u32, ry.as_slice())
                .map_err(map_write_error)?;
            writer
                .write_alpha_row_bytes(oy_u32, ra.as_slice())
                .map_err(map_write_error)?;
        } else if let (Some(ry), Some(ra)) = (&luma_out_u16, &alpha_out_u16) {
            writer
                .write_y_row_u16(oy_u32, ry.as_slice())
                .map_err(map_write_error)?;
            writer
                .write_alpha_row_u16(oy_u32, ra.as_slice())
                .map_err(map_write_error)?;
        }
    }
    Ok(())
}

/// Average the source alpha over the `sub_x x sub_y` luma footprint of chroma
/// column `cx`. `alpha_rows` holds the one or two luma rows of the chroma row.
#[cfg(all(feature = "avif-read", feature = "avif-write"))]
#[inline]
fn chroma_block_alpha(
    alpha_rows: &[PlaneRow<'_>],
    alpha_width: u32,
    cx: u32,
    sub_x: u32,
    inv_max: f64,
) -> f64 {
    let lx0 = cx * sub_x;
    let lx1 = (lx0 + sub_x).min(alpha_width);
    let mut sum = 0.0_f64;
    let mut count = 0_u32;
    for row in alpha_rows {
        for lx in lx0..lx1 {
            sum += row.sample(lx);
            count += 1;
        }
    }
    if count == 0 {
        0.0
    } else {
        (sum / f64::from(count)) * inv_max
    }
}

/// Resample `U` and `V` planes together, weighting `(Cb/Cr - c_mid)` by
/// block-averaged straight alpha so transparent blocks do not bleed chroma into
/// opaque edges.
#[cfg(all(feature = "avif-read", feature = "avif-write"))]
#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
fn resample_chroma_with_alpha(
    u_plane: &YuvPlane<'_>,
    v_plane: &YuvPlane<'_>,
    alpha_plane: &YuvPlane<'_>,
    h_taps: &SitingTapTable,
    v_taps: &SitingTapTable,
    sub_x: u32,
    sub_y: u32,
    depth: u8,
    max_sample: f64,
    c_mid: f64,
    precision: WorkingPrecision,
    budget: &MemoryBudget,
    writer: &mut WriteYuvFrame,
    control: ProcessingControl<'_>,
    hidden_color: &mut bool,
) -> Result<(), ProcessingError> {
    let out_w = h_taps.len();
    let out_h = v_taps.len();
    let ring_rows = v_taps.max_span().max(1);
    // Three channels per sample: [u_premult, v_premult, alpha_chroma].
    let row_elems = out_w.checked_mul(3).ok_or(Error::GeometryOverflow)?;
    let ring_len = ring_rows
        .checked_mul(row_elems)
        .ok_or(Error::GeometryOverflow)?;
    let use_f64 = precision == WorkingPrecision::F64Reference;
    let inv_max = 1.0_f64 / max_sample;

    let mut ring_f64 = if use_f64 {
        Some(budget.allocate_typed::<f64>(ring_len)?)
    } else {
        None
    };
    let mut ring_f32 = if use_f64 {
        None
    } else {
        Some(budget.allocate_typed::<f32>(ring_len)?)
    };
    let mut tags = vec![u32::MAX; ring_rows];

    let mut blue_diff_u8 = if depth == 8 {
        Some(budget.allocate(out_w)?)
    } else {
        None
    };
    let mut red_diff_u8 = if depth == 8 {
        Some(budget.allocate(out_w)?)
    } else {
        None
    };
    let mut blue_diff_u16 = if depth > 8 {
        Some(budget.allocate_typed::<u16>(out_w)?)
    } else {
        None
    };
    let mut red_diff_u16 = if depth > 8 {
        Some(budget.allocate_typed::<u16>(out_w)?)
    } else {
        None
    };

    for oy in 0..out_h {
        control.check()?;
        let (v_indices, v_weights) = v_taps.taps(oy);
        for &src_cy in v_indices {
            let slot = (src_cy as usize) % ring_rows;
            if tags[slot] != src_cy {
                let row_offset = slot * row_elems;
                let u_row = PlaneRow::new(u_plane, src_cy)?;
                let v_row = PlaneRow::new(v_plane, src_cy)?;
                // Chroma is subsampled by at most two rows; the last block of an
                // odd height has one.
                let first = src_cy * sub_y;
                let last = (first + sub_y - 1).min(alpha_plane.height() - 1);
                let alpha_block = [
                    PlaneRow::new(alpha_plane, first)?,
                    PlaneRow::new(alpha_plane, last)?,
                ];
                let alpha_rows = &alpha_block[..if last > first { 2 } else { 1 }];
                for ox in 0..out_w {
                    let (h_idx, h_w) = h_taps.taps(ox);
                    let mut acc_u = 0.0_f64;
                    let mut acc_v = 0.0_f64;
                    let mut acc_a = 0.0_f64;
                    for (&src_cx, &w) in h_idx.iter().zip(h_w) {
                        let u_s = u_row.sample(src_cx);
                        let v_s = v_row.sample(src_cx);
                        let a_c = chroma_block_alpha(
                            alpha_rows,
                            alpha_plane.width(),
                            src_cx,
                            sub_x,
                            inv_max,
                        );
                        if a_c == 0.0 && ((u_s - c_mid).abs() > 0.5 || (v_s - c_mid).abs() > 0.5) {
                            *hidden_color = true;
                        }
                        acc_u += (u_s - c_mid) * a_c * w;
                        acc_v += (v_s - c_mid) * a_c * w;
                        acc_a += a_c * w;
                    }
                    if let Some(ref mut buf) = ring_f64 {
                        buf.as_mut_slice()[row_offset + ox * 3] = acc_u;
                        buf.as_mut_slice()[row_offset + ox * 3 + 1] = acc_v;
                        buf.as_mut_slice()[row_offset + ox * 3 + 2] = acc_a;
                    } else if let Some(ref mut buf) = ring_f32 {
                        #[allow(clippy::cast_possible_truncation)]
                        {
                            buf.as_mut_slice()[row_offset + ox * 3] = acc_u as f32;
                            buf.as_mut_slice()[row_offset + ox * 3 + 1] = acc_v as f32;
                            buf.as_mut_slice()[row_offset + ox * 3 + 2] = acc_a as f32;
                        }
                    }
                }
                tags[slot] = src_cy;
            }
        }

        let oy_u32 = u32::try_from(oy).map_err(|_| Error::GeometryOverflow)?;
        for ox in 0..out_w {
            let mut u_pre = 0.0_f64;
            let mut v_pre = 0.0_f64;
            let mut a_val = 0.0_f64;
            if let Some(ref buf) = ring_f64 {
                let slice = buf.as_slice();
                for (&src_cy, &w) in v_indices.iter().zip(v_weights) {
                    let base = ((src_cy as usize) % ring_rows) * row_elems + ox * 3;
                    u_pre += slice[base] * w;
                    v_pre += slice[base + 1] * w;
                    a_val += slice[base + 2] * w;
                }
            } else if let Some(ref buf) = ring_f32 {
                let slice = buf.as_slice();
                let mut up = 0.0_f32;
                let mut vp = 0.0_f32;
                let mut av = 0.0_f32;
                for (&src_cy, &w) in v_indices.iter().zip(v_weights) {
                    let base = ((src_cy as usize) % ring_rows) * row_elems + ox * 3;
                    #[allow(clippy::cast_possible_truncation)]
                    let wf = w as f32;
                    up += slice[base] * wf;
                    vp += slice[base + 1] * wf;
                    av += slice[base + 2] * wf;
                }
                u_pre = f64::from(up);
                v_pre = f64::from(vp);
                a_val = f64::from(av);
            }
            let a_clamped = a_val.clamp(0.0, 1.0);
            let (u_out, v_out) = if a_clamped > 1.0e-6 {
                (c_mid + u_pre / a_clamped, c_mid + v_pre / a_clamped)
            } else {
                (c_mid, c_mid)
            };
            let qu = quantize_sample(u_out, max_sample);
            let qv = quantize_sample(v_out, max_sample);
            if let (Some(ru), Some(rv)) = (&mut blue_diff_u8, &mut red_diff_u8) {
                #[allow(clippy::cast_possible_truncation)]
                {
                    ru.as_mut_slice()[ox] = qu as u8;
                    rv.as_mut_slice()[ox] = qv as u8;
                }
            } else if let (Some(ru), Some(rv)) = (&mut blue_diff_u16, &mut red_diff_u16) {
                ru.as_mut_slice()[ox] = qu;
                rv.as_mut_slice()[ox] = qv;
            }
        }

        if let (Some(ru), Some(rv)) = (&blue_diff_u8, &red_diff_u8) {
            writer
                .write_u_row_bytes(oy_u32, ru.as_slice())
                .map_err(map_write_error)?;
            writer
                .write_v_row_bytes(oy_u32, rv.as_slice())
                .map_err(map_write_error)?;
        } else if let (Some(ru), Some(rv)) = (&blue_diff_u16, &red_diff_u16) {
            writer
                .write_u_row_u16(oy_u32, ru.as_slice())
                .map_err(map_write_error)?;
            writer
                .write_v_row_u16(oy_u32, rv.as_slice())
                .map_err(map_write_error)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{ChromaSiting, SitingTapTable, is_aligned_crop_origin};
    use crate::geometry::Rect;
    use crate::quality::Filter;

    #[test]
    fn crop_origin_alignment_matches_subsampling_grid() {
        assert!(is_aligned_crop_origin(
            Rect::new(0, 0, 16, 16).unwrap(),
            2,
            2
        ));
        assert!(is_aligned_crop_origin(
            Rect::new(4, 6, 15, 13).unwrap(),
            2,
            2
        ));
        assert!(!is_aligned_crop_origin(
            Rect::new(1, 0, 16, 16).unwrap(),
            2,
            2
        ));
        assert!(!is_aligned_crop_origin(
            Rect::new(0, 3, 16, 16).unwrap(),
            2,
            2
        ));
        // 4:2:2 allows odd Y, requires even X.
        assert!(is_aligned_crop_origin(
            Rect::new(4, 3, 16, 16).unwrap(),
            2,
            1
        ));
        assert!(!is_aligned_crop_origin(
            Rect::new(3, 4, 16, 16).unwrap(),
            2,
            1
        ));
        // 4:4:4 allows any origin.
        assert!(is_aligned_crop_origin(
            Rect::new(3, 5, 16, 16).unwrap(),
            1,
            1
        ));
    }

    #[test]
    fn siting_taps_preserve_exact_phase_for_centered_vertical_and_colocated() {
        for filter in [Filter::Area, Filter::Lanczos3] {
            // 1:1 identity on even-origin crop produces exact unit taps at
            // `crop.x / 2 + at` for every chroma siting.
            for siting in [
                ChromaSiting::Centered,
                ChromaSiting::Vertical,
                ChromaSiting::Colocated,
            ] {
                let (ox, _) = siting.luma_extent_offsets();
                let table = SitingTapTable::build(32, 8, 16, 16, 8, 2, ox, filter).unwrap();
                for at in 0..8_u32 {
                    let (idx, w) = table.taps(at as usize);
                    assert_eq!(idx, &[4 + at]);
                    assert!((w[0] - 1.0).abs() < 1e-12);
                }
            }
        }

        // 2x downscale: colocated (offset 0.5) maps out_c=0 (luma ext 0.5) to
        // src luma ext 1.0 -> src chroma index (1.0 - 0.5)/2 = 0.25, whereas
        // centered (offset 1.0) maps out_c=0 (luma ext 1.0) to src luma ext
        // 2.0 -> src chroma index (2.0 - 1.0)/2 = 0.5 (symmetric between 0 & 1).
        let centered = SitingTapTable::build(16, 0, 32, 16, 8, 2, 1.0, Filter::Area).unwrap();
        let (idx_c, w_c) = centered.taps(0);
        assert_eq!(idx_c, &[0, 1]);
        assert!((w_c[0] - 0.5).abs() < 1e-12 && (w_c[1] - 0.5).abs() < 1e-12);

        let colocated = SitingTapTable::build(16, 0, 32, 16, 8, 2, 0.5, Filter::Area).unwrap();
        let (idx_k, w_k) = colocated.taps(0);
        assert_eq!(idx_k, &[0, 1]);
        // At center 0.25 with Area radius 1.0 (interval [-0.75, 1.25]):
        // sample 0 covers [-0.5, 0.5] => overlap 1.0; sample 1 covers [0.5, 1.5] => overlap 0.75.
        assert!(
            w_k[0] > w_k[1],
            "colocated siting must bias toward left/top sample 0: {w_k:?}"
        );
    }

    #[test]
    fn siting_taps_match_quality_taps_for_luma_and_stay_inside_crop() {
        let luma = SitingTapTable::build(64, 0, 64, 32, 32, 1, 0.5, Filter::Lanczos3).unwrap();
        for at in 0..32_u32 {
            let expected = crate::quality::taps(64, 32, at, Filter::Lanczos3).unwrap();
            let (idx, w) = luma.taps(at as usize);
            assert_eq!(idx.len(), expected.len());
            for ((&i, &wt), exp) in idx.iter().zip(w).zip(&expected) {
                assert_eq!(i, exp.index);
                assert!((wt - exp.weight).abs() < 1e-12);
            }
        }

        // Crop [16, 48) in a 64-wide image must never sample chroma indices outside [8, 23].
        let cropped = SitingTapTable::build(32, 16, 32, 16, 8, 2, 1.0, Filter::Lanczos3).unwrap();
        for at in 0..8 {
            let (idx, w) = cropped.taps(at);
            assert!(idx.iter().all(|&i| (8..=23).contains(&i)), "{idx:?}");
            let sum: f64 = w.iter().sum();
            assert!((sum - 1.0).abs() < 1e-12, "sum={sum}");
        }
    }
}
