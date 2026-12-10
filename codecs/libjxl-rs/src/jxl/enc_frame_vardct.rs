// Copyright (c) the JPEG XL Project Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license in LICENSE.

//! The general frame entry of lib/jxl/enc_frame.cc for the admitted lossy
//! VarDCT profile: EncodeFrame (the JxlEncoderChunkedFrameAdapter overload)
//! with its setting resolution, CanDoStreamingEncoding, EncodeFrameStreaming
//! for output modes 0, 1 and 2 (out-of-order jxlp boxes, with the one-shot
//! path's 12-byte gap) with ComputePermutationForStreaming, TOCBucket,
//! TOCSize, ComputeGroupDataOffset, ComputeDcGlobalPadding, OutputGroups,
//! RemoveUnusedHistograms and OutputAcGlobal, EncodeFrameOneShot,
//! PermuteGroups (default and center-first group ordering), GetBitDepth, general CopyColorChannels,
//! CopyExtraChannels, SimplifyInvisible, the VarDCT branch of ComputeEncodingData, ComputeChromacityAdjustments with
//! PixelStatsForChromacityAdjustment, the reached ComputeNoiseParams and
//! DownsampleColorChannels branches, ComputeVarDCTEncodingData,
//! ComputeAllCoeffOrders, TokenizeAllCoefficients, EncodeGlobalDCInfo,
//! EncodeGlobalACInfo and EncodeGroups, with their streaming branches. The
//! caller's pool (JxlEncoderSetParallelRunner) reaches every RunOnPool
//! schedule of these functions and of the units they call; a task body runs
//! in index order without a runner and under `run_on_pool_exclusive`'s lock
//! with one, on the runner's threads, in its order and with its thread ids
//! (port ADR 0003, "Encoder schedules under a runner"). The fixed lossless
//! Thunder configuration in `enc_frame.rs` remains a separate internal entry.
//! Encoder lossless streaming (issue #223): the same functions also encode
//! the admitted lossless Modular profile at effort 2 (see
//! `admitted_lossless_profile`), one-shot and through EncodeFrameStreaming,
//! with the Modular ComputeEncodingData of `do_color = true` in
//! `enc_modular.rs`.
//!
//! Admission (ADR 0001): a branch of these functions that enters an
//! untranslated unit returns [`EncodeFrameError::Admission`] at that branch;
//! the public encoder converts it into its admission result. The checkpoints
//! are [`FrameAdmission`]. ComputeARHeuristics is reached through the single
//! boundary [`compute_ar_heuristics_entry`].
//!
//! Contraction: PixelStatsForChromacityAdjustment's `cur_b - cur_y * 1.2`
//! (enc_frame.cc 624:33) is one front-end fmuladd site in double precision,
//! fused on AArch64 and separate on x86-64 (`mul_add_f64`); SimplifyInvisible
//! has five f32 sites (see [`simplify_invisible`]). PermuteGroups' center-first
//! angle sum contracts `side * (kPi / 2)` on AArch64 (`mul_add_f64`). The other
//! enc_frame.cc sites are in ComputeNoiseParams' noise estimate, the JPEG
//! transcoding path, and ParamsPostInit (already mapped in `enc_frame.rs`).

use super::ac_strategy::{AcStrategy, AcStrategyImage, AcStrategyType};
use super::base::bits::ceil_log2_nonzero;
use super::base::data_parallel::{
    ThreadPool, run_on_pool_exclusive, run_on_pool_exclusive_no_init,
};
use super::base::float::{max_f32, mul_add_f32, mul_add_f64};
use super::base::libcpp_sort;
use super::base::override_option::{Override, apply_override};
use super::base::rect::Rect;
use super::base::status::{Status, StatusCode, StatusOr};
use super::chroma_from_luma::{
    CFL_FIXED_POINT_PRECISION, CFL_FIXED_POINT_RATIO_MAX, COLOR_TILE_DIM_IN_BLOCKS,
    ColorCorrelation, ColorCorrelationMap, DEFAULT_COLOR_FACTOR,
};
use super::cms_interface::JxlCmsInterface;
use super::coeff_order::COEFF_ORDER_MAX_SIZE;
use super::coeff_order_fwd::{CoeffOrder, NUM_ORDERS};
use super::common::SpeedTier;
use super::dct_util::{AcImage, AcPtrMut, AcType, ConstAcPtr};
use super::dec_external_image::{convert_float_channels_to_buffer, convert_float_to_buffer};
use super::dec_modular::ModularStreamId;
use super::enc_ans::EntropyEncodingData;
use super::enc_ans_params::{HistogramParams, LZ77Method};
use super::enc_aux_out::{AuxOut, LayerType};
use super::enc_bit_writer::BitWriter;
use super::enc_cache::{
    PassesEncoderState, compute_ac_metadata, initialize_passes_encoder_with_cms,
};
use super::enc_checkpoints::{Checkpoint, observe};
use super::enc_chroma_from_luma::color_correlation_encode_dc;
use super::enc_coeff_order::{compute_coeff_order, compute_used_orders, encode_coeff_orders};
use super::enc_context_map::CLUSTERS_LIMIT;
use super::enc_context_map::encode_block_ctx_map;
use super::enc_downsample::{downsample_image2_iterative, downsample_image2_sharper};
use super::enc_entropy::{build_and_encode_histograms, encode_histograms};
use super::enc_entropy_coder::tokenize_coefficients;
use super::enc_external_image::convert_from_external_plane_no_size_check;
use super::enc_fields::{u32_coder, write_frame_header, write_quantizer_params};
use super::enc_frame::{
    FrameInfo, make_frame_header, num_groups_for_frame, params_post_init, set_progressive_mode,
};
use super::enc_group::encode_group_tokenized_coefficients;
use super::enc_heuristics_ar::compute_ar_heuristics;
use super::enc_heuristics_lossy::lossy_frame_heuristics;
use super::enc_modular::ModularFrameEncoder;
use super::enc_noise::{encode_noise, get_noise_parameter};
use super::enc_params::{CompressParams, MIN_BUTTERAUGLI_DISTANCE};
use super::enc_patch_dictionary::PatchDictionaryEncoder;
use super::enc_photon_noise::simulate_photon_noise;
use super::enc_quant_weights::{
    dequant_matrices_encode, dequant_matrices_encode_dc, dequant_matrices_set_custom,
    dequant_matrices_set_custom_dc_in,
};
use super::enc_splines::encode_splines;
use super::enc_toc::{write_toc_permutation, write_toc_sizes};
use super::enc_xyb::to_xyb_with_cms;
use super::encode_internal::{
    JxlEncoderChunkedFrameAdapter, JxlEncoderOutputProcessorWrapper, append_data, bits_per_channel,
    bytes_per_pixel,
};
// encoder container
use super::base::byte_order::store_be32;
use super::encode_internal::{LARGE_BOX_HEADER_SIZE, make_box_type, write_box_header};
use super::fields::u32_coder::can_encode;
use super::frame_dimensions::{
    BLOCK_DIM, DCT_BLOCK_SIZE, FrameDimensions, GROUP_DIM, GROUP_DIM_IN_BLOCKS,
};
use super::frame_header::{
    ColorTransform, FLAG_NOISE, FLAG_PATCHES, FLAG_SPLINES, FLAG_USE_DC_FRAME, FrameEncoding,
    FrameHeader, FrameType, ORDER_ENC, jpeg_order,
};
use super::image::{Image3, Image3F, Plane};
use super::image_bundle::ImageBundle;
use super::image_metadata::{CodecMetadata, ExtraChannel, ImageMetadata, Orientation};
use super::image_ops::{
    copy_image_to, copy_rect3_to, downsample_image, downsample_image3, fill_image,
    pad_image_to_block_multiple_in_place, zero_fill_image, zero_fill_image3,
};
use super::jpeg::jpeg_data::JpegData;
use super::memory_manager_internal::MemoryManagerPtr;
use super::modular::options::{Predictor, TreeMode};
use super::noise::{NUM_NOISE_POINTS, NoiseParams};
use super::padded_bytes::PaddedBytes;
use super::quant_weights::{NUM_QUANT_TABLES, QuantEncoding};
use super::quantizer::{GLOBAL_SCALE_DENOM, Quantizer, ZERO_BIAS_DEFAULT};
use super::toc::{ac_group_index, num_toc_entries};

/// kNumFixedHistograms from enc_ans.h.
const NUM_FIXED_HISTOGRAMS: usize = 1;
use super::types::{JxlBitDepth, JxlBitDepthType, JxlDataType, JxlEndianness, JxlPixelFormat};

/// The source checkpoints of the frame encoder at which the public encoder
/// returns an admission result.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FrameAdmission {
    /// EncodeFrame when CanDoStreamingEncoding selects EncodeFrameStreaming
    /// for a frame outside the admitted profile, and its container output
    /// mode 2.
    StreamingFrame,
    /// EncodeFrame for settings, metadata or input outside the admitted
    /// one-shot profile (see [`admitted_frame_profile`]), and the reached
    /// branches of the one-shot path that enter untranslated units.
    FrameProfile,
    /// FindBestPatchDictionary when FindTextLikePatches returns patches: the
    /// reference-frame encode of step 5.
    PatchDictionary,
}

/// A frame-encoder failure: the source's status, or an admission result.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EncodeFrameError {
    Status(StatusCode),
    Admission(FrameAdmission),
}
impl From<StatusCode> for EncodeFrameError {
    fn from(code: StatusCode) -> Self {
        Self::Status(code)
    }
}
pub type FrameResult<T = ()> = Result<T, EncodeFrameError>;

fn admission<T>(checkpoint: FrameAdmission) -> FrameResult<T> {
    Err(EncodeFrameError::Admission(checkpoint))
}

/// The admitted profile of the public encoder (ADR 0001), decided on the
/// resolved parameters at the point where EncodeFrame chooses
/// EncodeFrameStreaming or EncodeFrameOneShot. A Modular request is decided
/// by `admitted_modular_profile`; the lossy VarDCT profile admits:
///
/// - efforts 1–11 (with effort 11 redirected to Glacier for lossy and effort 1
///   to Thunder), VarDCT with XYB (`uses_original_profile = false`) or
///   original-profile (`uses_original_profile = true`,
///   `color_transform = NONE`) at distances from kMinButteraugliDistance (0.05)
///   upward, with dots, patches, noise, Gaborish, EPF, resampling, progressive
///   AC/DC, and default or center-first group ordering;
/// - gray, RGB or CMYK with any enum color encoding or ICC profile, with the
///   extra channels of [`admitted_extra_channels`];
/// - single-frame stills, multi-frame animations, layered stills, cropped
///   frames with arbitrary offsets/sizes, blending modes and extra-channel
///   blend info, reference slots (`save_as_reference`), durations, timecodes,
///   frame names, and preview frames (`is_preview` / `have_preview`);
/// - the default or a caller memory manager, with or without a parallel runner,
///   with or without statistics collection or debug-image callbacks;
/// - any size, on the one-shot path or on the streaming path, in output modes
///   0, 1 and 2 (plus internal `-1`).
pub fn admitted_frame_profile(
    cparams: &CompressParams<'_>,
    frame_info: &FrameInfo,
    metadata: &CodecMetadata,
    frame_data: &JxlEncoderChunkedFrameAdapter<'_>,
) -> bool {
    if cparams.modular_mode {
        return admitted_modular_profile(cparams, frame_info, metadata, frame_data);
    }
    let m = &metadata.m;
    let is_regular_frame = frame_info.frame_type == FrameType::REGULAR
        && frame_info.dc_level == 0
        && !frame_info.save_before_color_transform
        && frame_info.ib_needs_color_transform;
    let is_dc_frame = frame_info.frame_type == FrameType::DC
        && (1..=2).contains(&frame_info.dc_level)
        && frame_info.save_before_color_transform
        && !frame_info.ib_needs_color_transform
        && !frame_info.is_preview
        && !frame_info.blend
        && frame_info.origin.x0 == 0
        && frame_info.origin.y0 == 0
        && frame_info.duration == 0
        && frame_info.timecode == 0
        && frame_info.name.is_empty();
    !cparams.modular_mode
        && ((cparams.color_transform == ColorTransform::XYB && m.xyb_encoded)
            || (cparams.color_transform == ColorTransform::NONE && !m.xyb_encoded))
        && (cparams.butteraugli_distance >= MIN_BUTTERAUGLI_DISTANCE || frame_data.is_jpeg())
        && (0..=2).contains(&cparams.progressive_dc)
        && cparams.quant_ac_rescale == CompressParams::default().quant_ac_rescale
        // Output modes 0 and 1 (encoder step 2), 2 (encoder container), and internal -1.
        && (-1..=2).contains(&cparams.output_mode)
        && admitted_extra_channels(m)
        && (is_regular_frame || is_dc_frame)
        // A stripped alpha channel keeps its input channel in the adapter;
        // CopyExtraChannels reads only the metadata's extra channels.
        && frame_data.channels().len() > m.num_extra_channels as usize
}

/// The admitted extra channels: any number of extra channels of every type
/// (including black / CMYK), at any `dim_shift` (0–3; larger values are
/// rejected by `ExtraChannelInfo::visit_fields`, and `ec_resampling` smaller
/// than `1 << dim_shift` is rejected by `FrameHeader::visit_fields`). Alpha is
/// straight or premultiplied; a channel is lossless (the default
/// extra-channel distance 0) or lossy (`JxlEncoderSetExtraChannelDistance`),
/// with any `keep_invisible`.
fn admitted_extra_channels(m: &ImageMetadata) -> bool {
    if m.num_extra_channels == 0 {
        return true;
    }
    m.num_extra_channels as usize == m.extra_channel_info.len()
}

/// The admitted general Modular profile (encoder step 5, issue #114; widened
/// for multi-frame, animation, layers, crops and preview frames in step 10,
/// issue #109): lossless (`d = 0`) and lossy Modular at efforts 2–11 (with
/// effort 1 redirected to Thunder when not handled by fast lossless), every
/// predictor and tree option, global/local/channel/lossy/delta palettes, RCT
/// search, Squeeze and `responsive`, `modular_group_size_shift`,
/// `uses_original_profile` (`ColorTransform::NONE`) and XYB
/// (`ColorTransform::XYB`), custom bit depths, float lossless, extra channels,
/// patches, Gaborish/EPF overrides, one-shot and streaming, output modes 0–2
/// (and internal `-1`), multi-frame/animation/layer/crop/preview frames, plus
/// internal `FrameType::REFERENCE_ONLY` patch reference frames and DC frames.
fn admitted_modular_profile(
    cparams: &CompressParams<'_>,
    frame_info: &FrameInfo,
    metadata: &CodecMetadata,
    frame_data: &JxlEncoderChunkedFrameAdapter<'_>,
) -> bool {
    let m = &metadata.m;
    let is_regular_frame = frame_info.frame_type == FrameType::REGULAR
        && frame_info.dc_level == 0
        && !frame_info.save_before_color_transform
        && frame_info.ib_needs_color_transform;
    let is_patch_reference_frame = frame_info.frame_type == FrameType::REFERENCE_ONLY
        && frame_info.save_before_color_transform
        && !frame_info.ib_needs_color_transform
        && frame_info.dc_level == 0
        && !frame_info.is_preview
        && !frame_info.blend
        && frame_info.origin.x0 == 0
        && frame_info.origin.y0 == 0;
    let is_dc_frame = frame_info.frame_type == FrameType::DC
        && (1..=2).contains(&frame_info.dc_level)
        && frame_info.save_before_color_transform
        && !frame_info.ib_needs_color_transform
        && !frame_info.is_preview
        && !frame_info.blend
        && frame_info.origin.x0 == 0
        && frame_info.origin.y0 == 0
        && frame_info.duration == 0
        && frame_info.timecode == 0
        && frame_info.name.is_empty();
    cparams.modular_mode
        && ((cparams.color_transform == ColorTransform::XYB && m.xyb_encoded)
            || (cparams.color_transform == ColorTransform::NONE && !m.xyb_encoded))
        && (!cparams.max_error_mode || is_dc_frame)
        && (cparams.dots == Override::DEFAULT || cparams.dots == Override::OFF)
        && (0..=2).contains(&cparams.progressive_dc)
        && (-1..=2).contains(&cparams.output_mode)
        && admitted_extra_channels(m)
        && (is_regular_frame || is_patch_reference_frame || is_dc_frame)
        && frame_data.channels().len() > m.num_extra_channels as usize
}

/// GetBitDepth.
pub fn get_bit_depth(bit_depth: JxlBitDepth, metadata_bits: u32, format: JxlPixelFormat) -> u32 {
    if bit_depth.depth_type == JxlBitDepthType::FROM_PIXEL_FORMAT {
        bits_per_channel(format.data_type) as u32
    } else if bit_depth.depth_type == JxlBitDepthType::FROM_CODESTREAM {
        metadata_bits
    } else if bit_depth.depth_type == JxlBitDepthType::CUSTOM {
        bit_depth.bits_per_sample
    } else {
        0
    }
}

/// CopyColorChannels, with the input source of `frame_data`
/// (GetInputSource).
#[expect(
    clippy::too_many_arguments,
    reason = "Preserve the source's CopyColorChannels parameters"
)]
pub fn copy_color_channels(
    frame_data: &JxlEncoderChunkedFrameAdapter<'_>,
    rect: Rect,
    frame_info: &FrameInfo,
    metadata: &ImageMetadata,
    pool: Option<&ThreadPool>,
    color: &mut Image3F,
    alpha: Option<&mut Plane<f32>>,
    has_interleaved_alpha: &mut bool,
) -> Status {
    let input = frame_data.get_input_source();
    let mut format = JxlPixelFormat {
        num_channels: 4,
        data_type: JxlDataType::UINT8,
        endianness: JxlEndianness::NATIVE,
        align: 0,
    };
    input.get_color_channels_pixel_format(&mut format);
    format.align = 0; // align must be ignored.
    *has_interleaved_alpha = format.num_channels == 2 || format.num_channels == 4;
    let bits_per_sample = get_bit_depth(
        frame_info.image_bit_depth,
        metadata.bit_depth.bits_per_sample,
        format,
    ) as usize;
    let mut row_offset = 0;
    let buffer = input.get_color_buffer(
        rect.x0(),
        rect.y0(),
        rect.xsize(),
        rect.ysize(),
        &mut row_offset,
    );
    if buffer.is_null() {
        return Err(StatusCode::GenericError);
    }
    let color_channels = if frame_info.ib_needs_color_transform {
        metadata.color_encoding.channels()
    } else {
        3
    };
    if (format.num_channels as usize) < color_channels {
        return Err(StatusCode::GenericError);
    }
    let data = buffer.bytes(
        rect.ysize(),
        row_offset,
        rect.xsize() * bytes_per_pixel(format),
    );
    for c in 0..color_channels {
        convert_from_external_plane_no_size_check(
            data,
            rect.xsize(),
            rect.ysize(),
            row_offset,
            bits_per_sample,
            format,
            c,
            pool,
            color.plane_mut(c),
        )?;
    }
    if color_channels == 1 {
        let [first, second, third] = color.planes_mut();
        copy_image_to(first, second)?;
        copy_image_to(first, third)?;
    }
    if let Some(alpha) = alpha {
        if *has_interleaved_alpha {
            convert_from_external_plane_no_size_check(
                data,
                rect.xsize(),
                rect.ysize(),
                row_offset,
                bits_per_sample,
                format,
                format.num_channels as usize - 1,
                pool,
                alpha,
            )?;
        } else {
            // if alpha is not passed, but it is expected, then assume
            // it is all-opaque
            super::image_ops::fill_image(1.0, alpha);
        }
    }
    Ok(())
}

/// CopyExtraChannels, with the input source of `frame_data`
/// (GetInputSource).
#[allow(clippy::needless_range_loop, reason = "Keep the source index loops.")]
fn copy_extra_channels(
    frame_data: &JxlEncoderChunkedFrameAdapter<'_>,
    rect: Rect,
    frame_info: &FrameInfo,
    metadata: &ImageMetadata,
    mut has_interleaved_alpha: bool,
    pool: Option<&ThreadPool>,
    extra_channels: &mut [Plane<f32>],
) -> Status {
    let input = frame_data.get_input_source();
    for ec in 0..metadata.num_extra_channels as usize {
        if has_interleaved_alpha
            && metadata.extra_channel_info[ec].channel_type == ExtraChannel::ALPHA
        {
            // Skip this alpha channel, but still request additional alpha
            // channels if they exist.
            has_interleaved_alpha = false;
            continue;
        }
        let mut ec_format = JxlPixelFormat {
            num_channels: 1,
            data_type: JxlDataType::UINT8,
            endianness: JxlEndianness::NATIVE,
            align: 0,
        };
        input.get_extra_channel_pixel_format(ec, &mut ec_format);
        ec_format.num_channels = 1;
        let mut row_offset = 0;
        let scoped = input.get_extra_channel_buffer(
            ec,
            rect.x0(),
            rect.y0(),
            rect.xsize(),
            rect.ysize(),
            &mut row_offset,
        );
        if scoped.is_null() {
            return Err(StatusCode::GenericError);
        }
        let bits_per_sample = get_bit_depth(
            frame_info.image_bit_depth,
            metadata.extra_channel_info[ec].bit_depth.bits_per_sample,
            ec_format,
        ) as usize;
        let buffer = scoped.bytes(
            rect.ysize(),
            row_offset,
            rect.xsize() * bytes_per_pixel(ec_format),
        );
        convert_from_external_plane_no_size_check(
            buffer,
            rect.xsize(),
            rect.ysize(),
            row_offset,
            bits_per_sample,
            ec_format,
            0,
            pool,
            &mut extra_channels[ec],
        )
        .map_err(|_| StatusCode::GenericError)?;
    }
    Ok(())
}

/// SimplifyInvisible. Contraction: the five `row[x] += 2.f * v` sums
/// (enc_frame.cc 570, 574, 578, 583 and 587) are front-end fmuladd sites,
/// fused on AArch64 and separate on x86-64 (`mul_add_f32`).
fn simplify_invisible(image: &mut Image3F, alpha: &Plane<f32>, lossless: bool) {
    let ysize = image.ysize();
    let xsize = image.xsize();
    for c in 0..3 {
        let plane = image.plane_mut(c);
        for y in 0..ysize {
            // The rows above and below are read while this row is written:
            // `prow` as already simplified, `nrow` as not yet simplified.
            let above = (y > 0).then(|| plane.row(y - 1)[..xsize].to_vec());
            let below = (y + 1 < ysize).then(|| plane.row(y + 1)[..xsize].to_vec());
            let prow = above.as_deref();
            let nrow = below.as_deref();
            let row = &mut plane.row_mut(y)[..xsize];
            let a = alpha.row(y);
            let pa = (y > 0).then(|| alpha.row(y - 1));
            let na = (y + 1 < ysize).then(|| alpha.row(y + 1));
            for x in 0..xsize {
                if a[x] == 0.0 {
                    if lossless {
                        row[x] = 0.0;
                        continue;
                    }
                    let mut d = 0.0f32;
                    row[x] = 0.0;
                    if x > 0 {
                        row[x] += row[x - 1];
                        d += 1.0;
                        if a[x - 1] > 0.0 {
                            row[x] += row[x - 1];
                            d += 1.0;
                        }
                    }
                    if x + 1 < xsize {
                        if let Some(prow) = prow {
                            row[x] += prow[x + 1];
                            d += 1.0;
                        }
                        if a[x + 1] > 0.0 {
                            row[x] = mul_add_f32(2.0, row[x + 1], row[x]);
                            d += 2.0;
                        }
                        if let (Some(prow), Some(pa)) = (prow, pa)
                            && pa[x + 1] > 0.0
                        {
                            row[x] = mul_add_f32(2.0, prow[x + 1], row[x]);
                            d += 2.0;
                        }
                        if let (Some(nrow), Some(na)) = (nrow, na)
                            && na[x + 1] > 0.0
                        {
                            row[x] = mul_add_f32(2.0, nrow[x + 1], row[x]);
                            d += 2.0;
                        }
                    }
                    if let (Some(prow), Some(pa)) = (prow, pa)
                        && pa[x] > 0.0
                    {
                        row[x] = mul_add_f32(2.0, prow[x], row[x]);
                        d += 2.0;
                    }
                    if let (Some(nrow), Some(na)) = (nrow, na)
                        && na[x] > 0.0
                    {
                        row[x] = mul_add_f32(2.0, nrow[x], row[x]);
                        d += 2.0;
                    }
                    if d > 1.0 {
                        row[x] /= d;
                    }
                }
            }
        }
    }
}

/// PixelStatsForChromacityAdjustment.
#[derive(Default)]
struct PixelStatsForChromacityAdjustment {
    dx: f32,
    db: f32,
    exposed_blue: f32,
}
impl PixelStatsForChromacityAdjustment {
    fn calc_plane(plane: &Plane<f32>, rect: Rect) -> f32 {
        let mut xmax = 0.0f32;
        let mut ymax = 0.0f32;
        for ty in 1..rect.ysize() {
            let row = &plane.row(rect.y0() + ty)[rect.x0()..];
            let prev_row_v = &plane.row(rect.y0() + ty - 1)[rect.x0()..];
            for tx in 1..rect.xsize() {
                let cur = row[tx];
                let prev_row = prev_row_v[tx];
                let prev = row[tx - 1];
                xmax = max_f32(xmax, (cur - prev).abs());
                ymax = max_f32(ymax, (cur - prev_row).abs());
            }
        }
        max_f32(xmax, ymax)
    }
    fn calc_exposed_blue(&mut self, plane_y: &Plane<f32>, plane_b: &Plane<f32>, rect: Rect) {
        let mut eb = 0.0f32;
        let mut xmax = 0.0f32;
        let mut ymax = 0.0f32;
        for ty in 1..rect.ysize() {
            let row_y = &plane_y.row(rect.y0() + ty)[rect.x0()..];
            let row_b = &plane_b.row(rect.y0() + ty)[rect.x0()..];
            let prow_y = &plane_y.row(rect.y0() + ty - 1)[rect.x0()..];
            let prow_b = &plane_b.row(rect.y0() + ty - 1)[rect.x0()..];
            for tx in 1..rect.xsize() {
                let cur_y = row_y[tx];
                let cur_b = row_b[tx];
                // `cur_b - cur_y * 1.2` in double: one contracted site.
                let mut exposed_b = mul_add_f64(-f64::from(cur_y), 1.2, f64::from(cur_b)) as f32;
                let diff_b = cur_b - cur_y;
                let prev_row = prow_b[tx];
                let prev = row_b[tx - 1];
                let diff_prev_row = prev_row - prow_y[tx];
                let diff_prev = prev - row_y[tx - 1];
                xmax = max_f32(xmax, (diff_b - diff_prev).abs());
                ymax = max_f32(ymax, (diff_b - diff_prev_row).abs());
                if exposed_b >= 0.0 {
                    exposed_b *= (cur_b - prev).abs() + (cur_b - prev_row).abs();
                    eb = max_f32(eb, exposed_b);
                }
            }
        }
        self.exposed_blue = eb;
        self.db = max_f32(xmax, ymax);
    }
    fn calc(&mut self, opsin: &Image3F, rect: Rect) {
        self.dx = Self::calc_plane(opsin.plane(0), rect);
        self.calc_exposed_blue(opsin.plane(1), opsin.plane(2), rect);
    }
    fn how_much_is_x_channel_pixelized(&self) -> i32 {
        if f64::from(self.dx) >= 0.026 {
            return 3;
        }
        if f64::from(self.dx) >= 0.022 {
            return 2;
        }
        if f64::from(self.dx) >= 0.015 {
            return 1;
        }
        0
    }
    fn how_much_is_b_channel_pixelized(&self) -> i32 {
        let add = i32::from(f64::from(self.exposed_blue) >= 0.13);
        if f64::from(self.db) > 0.38 {
            return 2 + add;
        }
        if f64::from(self.db) > 0.33 {
            return 1 + add;
        }
        if f64::from(self.db) > 0.28 {
            return add;
        }
        0
    }
}

/// ComputeChromacityAdjustments.
fn compute_chromacity_adjustments(
    cparams: &CompressParams<'_>,
    opsin: &Image3F,
    rect: Rect,
    frame_header: &mut FrameHeader<'_>,
) {
    if frame_header.encoding != FrameEncoding::VAR_DCT || cparams.max_error_mode {
        return;
    }
    // 1) Distance based approach for chromacity adjustment:
    let x_qm_scale_steps = [2.5f32, 5.5, 9.5];
    frame_header.x_qm_scale = 3;
    for x_qm_scale_step in x_qm_scale_steps {
        if cparams.original_butteraugli_distance > x_qm_scale_step {
            frame_header.x_qm_scale += 1;
        }
    }
    // 2) Pixel-based approach for chromacity adjustment:
    let mut pixel_stats = PixelStatsForChromacityAdjustment::default();
    if cparams.speed_tier <= SpeedTier::Squirrel {
        pixel_stats.calc(opsin, rect);
    }
    // For X take the most severe adjustment.
    frame_header.x_qm_scale = (frame_header.x_qm_scale as i32)
        .max(2 + pixel_stats.how_much_is_x_channel_pixelized())
        as u32;
    // B only adjusted by pixel-based approach.
    frame_header.b_qm_scale = (2 + pixel_stats.how_much_is_b_channel_pixelized()) as u32;
}

/// `ComputeNoiseParams` from `lib/jxl/enc_frame.cc`.
fn compute_noise_params(
    cparams: &CompressParams<'_>,
    streaming_mode: bool,
    color_is_jpeg: bool,
    opsin: &Image3F,
    frame_header: &mut FrameHeader<'_>,
    noise_params: &mut NoiseParams,
) {
    if frame_header.frame_type == FrameType::DC {
        frame_header.flags &= !FLAG_NOISE;
        return;
    }
    if cparams.photon_noise_iso > 0.0 {
        let full_frame_dim = frame_header.to_frame_dimensions();
        *noise_params = simulate_photon_noise(
            full_frame_dim.xsize,
            full_frame_dim.ysize,
            cparams.photon_noise_iso,
        );
    } else if cparams.manual_noise.len() == NUM_NOISE_POINTS {
        noise_params.lut[..NUM_NOISE_POINTS]
            .copy_from_slice(&cparams.manual_noise[..NUM_NOISE_POINTS]);
    } else if frame_header.encoding == FrameEncoding::VAR_DCT
        && frame_header.flags & FLAG_NOISE != 0
        && !color_is_jpeg
        && !streaming_mode
    {
        const NOISE_MODELING_RAMP_UP_DISTANCE_RANGE: f32 = 0.6;
        const NOISE_LEVEL_AT_START_OF_RAMP_UP: f32 = 0.25;
        const NOISE_RAMPUP_START: f32 = 1.0;
        let mut quality_coef = 1.0f32;
        let rampup = (cparams.butteraugli_distance - NOISE_RAMPUP_START)
            / NOISE_MODELING_RAMP_UP_DISTANCE_RANGE;
        if rampup < 1.0 {
            quality_coef = mul_add_f32(
                1.0 - NOISE_LEVEL_AT_START_OF_RAMP_UP,
                rampup,
                NOISE_LEVEL_AT_START_OF_RAMP_UP,
            );
        }
        if rampup < 0.0 {
            quality_coef = NOISE_RAMPUP_START;
        }
        if !get_noise_parameter(opsin, noise_params, quality_coef) {
            frame_header.flags &= !FLAG_NOISE;
        }
    }
}

/// `DownsampleColorChannels` from `lib/jxl/enc_frame.cc`.
fn downsample_color_channels(
    cparams: &CompressParams<'_>,
    frame_header: &FrameHeader<'_>,
    color_is_jpeg: bool,
    opsin: &mut Image3F,
) -> Status {
    if color_is_jpeg || frame_header.upsampling == 1 || cparams.already_downsampled {
        return Ok(());
    }
    if frame_header.encoding == FrameEncoding::VAR_DCT && frame_header.upsampling == 2 {
        if cparams.speed_tier <= SpeedTier::Glacier {
            downsample_image2_iterative(opsin)?;
        } else {
            downsample_image2_sharper(opsin)?;
        }
    } else {
        *opsin = downsample_image3(opsin, frame_header.upsampling as usize)?;
    }
    if frame_header.encoding == FrameEncoding::VAR_DCT {
        pad_image_to_block_multiple_in_place(opsin, BLOCK_DIM)?;
    }
    Ok(())
}

/// The boundary to ComputeARHeuristics (enc_heuristics.cc), called once from
/// ComputeVarDCTEncodingData with the source's arguments: the translation in
/// `enc_heuristics_ar.rs` with the decoder in the loop. Its admission result
/// for a frame with `dc_level != 0` (an LF frame) maps to `FrameProfile`.
pub fn compute_ar_heuristics_entry(
    frame_header: &FrameHeader<'_>,
    enc_state: &mut PassesEncoderState<'_>,
    orig_opsin: &Image3F,
    rect: Rect,
    pool: Option<&ThreadPool>,
) -> FrameResult {
    match compute_ar_heuristics(frame_header, enc_state, orig_opsin, rect, pool) {
        Ok(()) => Ok(()),
        Err(StatusCode::Unsupported) if frame_header.dc_level != 0 => {
            admission(FrameAdmission::FrameProfile)
        }
        Err(code) => Err(code.into()),
    }
}

/// ComputeVarDCTEncodingData.
///
/// # Safety
/// `FindAvgIndexOfSumMaximum` from `lib/jxl/enc_frame.cc`.
fn find_avg_index_of_sum_maximum<const L: usize>(array: &[i32]) -> (i32, i32) {
    const { assert!(L > 0, "Empty arrays have undefined maximum") };
    let mut maxval = 0i32;
    let mut val = 0i32;
    let mut maxidx_begin = 0i32;
    let mut maxidx_end = 0i32;
    for (i, &entry) in array.iter().enumerate().take(L) {
        val += entry;
        if val > maxval {
            maxval = val;
            maxidx_begin = i as i32;
        }
        if val == maxval {
            maxidx_end = i as i32;
        }
    }
    ((maxidx_begin + maxidx_end + 1) >> 1, maxval)
}

/// `ComputeJPEGTranscodingData` from `lib/jxl/enc_frame.cc`.
#[expect(
    clippy::needless_range_loop,
    reason = "Keep the source coordinate and table index loops."
)]
fn compute_jpeg_transcoding_data(
    jpeg_data: &JpegData,
    frame_header: &FrameHeader<'_>,
    pool: Option<&ThreadPool>,
    enc_modular: &mut ModularFrameEncoder<'_>,
    enc_state: &mut PassesEncoderState<'_>,
) -> Status {
    let memory_manager = enc_state.shared.memory_manager();
    let frame_dim = enc_state.shared.frame_dim;
    let xsize = frame_dim.xsize_padded;
    let ysize = frame_dim.ysize_padded;
    let xsize_blocks = frame_dim.xsize_blocks;
    let ysize_blocks = frame_dim.ysize_blocks;

    // No-op chroma from luma.
    enc_state.shared.cmap = ColorCorrelationMap::create_in(memory_manager, xsize, ysize, false)?;
    enc_state.shared.ac_strategy.fill_dct8_full();
    fill_image(0u8, &mut enc_state.shared.epf_sharpness);

    enc_state.coeffs.clear();
    let num_passes = enc_state.passes.len();
    while enc_state.coeffs.len() < num_passes {
        let coeffs = AcImage::make_in(
            memory_manager,
            AcType::I32,
            GROUP_DIM * GROUP_DIM,
            frame_dim.num_groups,
        )?;
        enc_state.coeffs.push(Some(coeffs));
    }

    // Convert JPEG quantization table to a Quantizer object.
    let mut dcquantization = [0.0f32; 3];
    let mut qe = vec![QuantEncoding::library::<0>(); NUM_QUANT_TABLES as usize];
    let jpeg_c_map = jpeg_order(
        frame_header.color_transform,
        jpeg_data.components.len() == 1,
    );

    let mut qt = vec![0i32; DCT_BLOCK_SIZE * 3];
    let mut qt_dc = [0i32; 3];
    for c in 0..3 {
        let jpeg_c = jpeg_c_map[c] as usize;
        let quant = &jpeg_data.quant[jpeg_data.components[jpeg_c].quant_idx as usize].values;
        dcquantization[c] = (255.0f32 * 8.0f32) / (quant[0] as f32);
        for y in 0..8 {
            for x in 0..8 {
                // JPEG XL transposes the DCT, JPEG doesn't.
                qt[DCT_BLOCK_SIZE * c + 8 * x + y] = quant[8 * y + x];
            }
        }
        qt_dc[c] = qt[DCT_BLOCK_SIZE * c];
    }
    dequant_matrices_set_custom_dc_in(
        memory_manager,
        &mut enc_state.shared.matrices,
        &dcquantization,
    )?;
    let dcquantization_r = [
        1.0f32 / dcquantization[0],
        1.0f32 / dcquantization[1],
        1.0f32 / dcquantization[2],
    ];

    // Not transposed.
    let mut scaled_qtable = vec![0i32; DCT_BLOCK_SIZE * 3];
    for c in 0..3 {
        for y in 0..8 {
            for x in 0..8 {
                let coeffpos = y * 8 + x;
                let ratio = (1i32 << CFL_FIXED_POINT_PRECISION) * qt[DCT_BLOCK_SIZE + coeffpos]
                    / qt[DCT_BLOCK_SIZE * c + coeffpos];
                if ratio > CFL_FIXED_POINT_RATIO_MAX {
                    return Err(StatusCode::GenericError);
                }
                scaled_qtable[DCT_BLOCK_SIZE * c + 8 * x + y] = ratio;
            }
        }
    }

    qe[AcStrategyType::DCT.0 as usize] = QuantEncoding::raw(&qt, 0);
    dequant_matrices_set_custom(&mut enc_state.shared.matrices, &qe, enc_modular)?;

    // Ensure that InvGlobalScale() is 1.
    enc_state.shared.quantizer =
        Quantizer::with_values(&enc_state.shared.matrices, 1, GLOBAL_SCALE_DENOM);
    // Recompute MulDC() and InvMulDC().
    enc_state
        .shared
        .quantizer
        .recompute_from_global_scale(&enc_state.shared.matrices);

    // Per-block dequant scaling should be 1.
    let inv_global_scale = enc_state.shared.quantizer.inv_global_scale() as i32;
    fill_image(inv_global_scale, &mut enc_state.shared.raw_quant_field);

    let jpeg_row = |c: usize, y: usize| -> &[i16] {
        let comp = &jpeg_data.components[jpeg_c_map[c] as usize];
        let start = comp.width_in_blocks as usize * DCT_BLOCK_SIZE * y;
        &comp.coeffs[start..]
    };

    let dc_zero = frame_header.color_transform == ColorTransform::YCBCR;
    // Compute chroma-from-luma for AC (doesn't seem to be useful for DC).
    if frame_header.chroma_subsampling.is_444()
        && enc_state.cparams.force_cfl_jpeg_recompression
        && jpeg_data.components.len() == 3
    {
        for c in [0usize, 2] {
            let k_scale = f32::from(DEFAULT_COLOR_FACTOR);
            let k_offset = 127i32;
            let k_base = if c == 0 {
                enc_state.shared.cmap.base().y_to_x_ratio(0)
            } else {
                enc_state.shared.cmap.base().y_to_b_ratio(0)
            };
            // Just epsilon less for better rounding.
            let k_zero_thresh = k_scale * ZERO_BIAS_DEFAULT[c] * 0.9999f32;
            let map = if c == 0 {
                &mut enc_state.shared.cmap.ytox_map
            } else {
                &mut enc_state.shared.cmap.ytob_map
            };
            let map_ysize = map.ysize();
            let scaled_qtable_ref: &[i32] = &scaled_qtable;
            let process_row = |map: &mut Plane<i8>, task: u32, _thread: usize| -> Status {
                let ty = task as usize;
                let map_xsize = map.xsize();
                let row_out = map.row_mut(ty);
                for tx in 0..map_xsize {
                    let y0 = ty * COLOR_TILE_DIM_IN_BLOCKS;
                    let x0 = tx * COLOR_TILE_DIM_IN_BLOCKS;
                    let y1 = frame_dim
                        .ysize_blocks
                        .min((ty + 1) * COLOR_TILE_DIM_IN_BLOCKS);
                    let x1 = frame_dim
                        .xsize_blocks
                        .min((tx + 1) * COLOR_TILE_DIM_IN_BLOCKS);
                    let mut d_num_zeros = [0i32; 257];
                    for y in y0..y1 {
                        let row_m = jpeg_row(1, y);
                        let row_s = jpeg_row(c, y);
                        for x in x0..x1 {
                            for coeffpos in 1..DCT_BLOCK_SIZE {
                                let scaled_m = f32::from(row_m[x * DCT_BLOCK_SIZE + coeffpos])
                                    * (1.0f32 / (1u32 << CFL_FIXED_POINT_PRECISION) as f32)
                                    * (scaled_qtable_ref[64 * c + coeffpos] as f32);
                                // Two front-end fmuladd sites in enc_frame.cc 932:66 & 933:30.
                                let offset_minus_base =
                                    mul_add_f32(-k_base, k_scale, k_offset as f32);
                                let scaled_s = mul_add_f32(
                                    k_scale,
                                    f32::from(row_s[x * DCT_BLOCK_SIZE + coeffpos]),
                                    offset_minus_base * scaled_m,
                                );
                                if scaled_m.abs() > 1e-8f32 {
                                    let (mut from, mut to) = if scaled_m > 0.0 {
                                        (
                                            (scaled_s - k_zero_thresh) / scaled_m,
                                            (scaled_s + k_zero_thresh) / scaled_m,
                                        )
                                    } else {
                                        (
                                            (scaled_s + k_zero_thresh) / scaled_m,
                                            (scaled_s - k_zero_thresh) / scaled_m,
                                        )
                                    };
                                    if from < 0.0 {
                                        from = 0.0;
                                    }
                                    if to > 255.0 {
                                        to = 255.0;
                                    }
                                    if from <= to {
                                        d_num_zeros[from.ceil() as usize] += 1;
                                        d_num_zeros[(to + 1.0).floor() as usize] -= 1;
                                    }
                                }
                            }
                        }
                    }
                    let (best, best_sum) = find_avg_index_of_sum_maximum::<256>(&d_num_zeros);
                    let mut offset_sum = 0i32;
                    for i in 0..=(k_offset as usize) {
                        offset_sum += d_num_zeros[i];
                    }
                    row_out[tx] = 0;
                    if best_sum > offset_sum + 1 {
                        row_out[tx] = (best - k_offset) as i8;
                    }
                }
                Ok(())
            };
            // SAFETY: `run_on_pool_exclusive_no_init` serializes access to `map`
            // and joins all runner threads before returning.
            unsafe {
                run_on_pool_exclusive_no_init(pool, 0, map_ysize as u32, map, process_row)?;
            }
        }
    }

    let mut dc = Image3F::create_in(xsize_blocks, ysize_blocks, memory_manager)?;
    if !frame_header.chroma_subsampling.is_444() {
        zero_fill_image3(&mut dc);
        for coeff in &mut enc_state.coeffs {
            if let Some(coeff) = coeff.as_deref_mut() {
                coeff.zero_fill();
            }
        }
    }
    // JPEG DC is from -1024 to 1023.
    let mut dc_counts = vec![0usize; 2048];
    let mut total_dc = [0usize; 3];
    let force_cfl = enc_state.cparams.force_cfl_jpeg_recompression;
    let is_444 = frame_header.chroma_subsampling.is_444();
    let dct_acs = AcStrategy::from_raw_strategy(AcStrategyType::DCT);
    for c in [1usize, 0, 2] {
        if jpeg_data.components.len() == 1 && c != 1 {
            for coeff in &mut enc_state.coeffs {
                if let Some(coeff) = coeff.as_deref_mut() {
                    coeff.zero_fill_plane(c);
                }
            }
            zero_fill_image(dc.plane_mut(c));
            // Ensure no division by 0.
            total_dc[c] = 1;
            continue;
        }
        let hshift = frame_header.chroma_subsampling.h_shift(c);
        let vshift = frame_header.chroma_subsampling.v_shift(c);
        let map = if c == 0 {
            &enc_state.shared.cmap.ytox_map
        } else {
            &enc_state.shared.cmap.ytob_map
        };
        for group_index in 0..frame_dim.num_groups {
            let gx = group_index % frame_dim.xsize_groups;
            let gy = group_index / frame_dim.xsize_groups;
            let mut pass_rows: Vec<&mut [i32]> = enc_state
                .coeffs
                .iter_mut()
                .map(|coeff| {
                    match coeff
                        .as_deref_mut()
                        .expect("allocated AC storage")
                        .plane_row_mut(c, group_index, 0)
                    {
                        AcPtrMut::I32(row) => row,
                        AcPtrMut::I16(_) => unreachable!("JPEG transcoding uses i32 AC storage"),
                    }
                })
                .collect();
            let mut block = [0i32; 64];
            let by_end = ysize_blocks.min((gy + 1) * GROUP_DIM_IN_BLOCKS);
            let bx_end = xsize_blocks.min((gx + 1) * GROUP_DIM_IN_BLOCKS);
            for by in (gy * GROUP_DIM_IN_BLOCKS)..by_end {
                if ((by >> vshift) << vshift) != by {
                    continue;
                }
                let inputjpeg = jpeg_row(c, by >> vshift);
                let use_cfl = c != 1 && force_cfl && is_444;
                let inputjpeg_y = if use_cfl { jpeg_row(1, by) } else { &[] };
                let fdc = dc.plane_row_mut(c, by >> vshift);
                let cm = map.row(by / COLOR_TILE_DIM_IN_BLOCKS);
                for bx in (gx * GROUP_DIM_IN_BLOCKS)..bx_end {
                    if ((bx >> hshift) << hshift) != bx {
                        continue;
                    }
                    let base = (bx >> hshift) * DCT_BLOCK_SIZE;
                    let idc = if dc_zero {
                        i32::from(inputjpeg[base])
                    } else {
                        i32::from(inputjpeg[base]) + 1024 / qt_dc[c]
                    };
                    if c == 1 {
                        let bucket = ((idc.wrapping_add(1024)) as u32).min(2047) as usize;
                        dc_counts[bucket] += 1;
                    }
                    total_dc[c] += 1;
                    fdc[bx >> hshift] = (idc as f32) * dcquantization_r[c];
                    if !use_cfl {
                        for y in 0..8 {
                            for x in 0..8 {
                                block[x * 8 + y] = i32::from(inputjpeg[base + y * 8 + x]);
                            }
                        }
                    } else {
                        let scale = ColorCorrelation::ratio_jpeg(i32::from(
                            cm[bx / COLOR_TILE_DIM_IN_BLOCKS],
                        ));
                        for y in 0..8 {
                            for x in 0..8 {
                                let coeffpos = y * 8 + x;
                                let y_val = i32::from(inputjpeg_y[DCT_BLOCK_SIZE * bx + coeffpos]);
                                let q_chroma = i32::from(inputjpeg[DCT_BLOCK_SIZE * bx + coeffpos]);
                                // Fixed-point multiply of CfL scale with quant table ratio
                                // first, and Y value second.
                                let coeff_scale = (scale
                                    * scaled_qtable[DCT_BLOCK_SIZE * c + coeffpos]
                                    + (1 << (CFL_FIXED_POINT_PRECISION - 1)))
                                    >> CFL_FIXED_POINT_PRECISION;
                                let cfl_factor = (y_val * coeff_scale
                                    + (1 << (CFL_FIXED_POINT_PRECISION - 1)))
                                    >> CFL_FIXED_POINT_PRECISION;
                                let qcr = q_chroma - cfl_factor;
                                block[x * 8 + y] = qcr;
                            }
                        }
                    }
                    enc_state.progressive_splitter.split_ac_coefficients(
                        &block,
                        dct_acs,
                        bx,
                        by,
                        &mut pass_rows,
                    );
                    for row in &mut pass_rows {
                        let tail = std::mem::take(row);
                        *row = &mut tail[DCT_BLOCK_SIZE..];
                    }
                }
            }
        }
    }

    {
        let block_ctx_map = &mut enc_state.shared.block_ctx_map;
        for threshold in &mut block_ctx_map.dc_thresholds {
            threshold.clear();
        }
        // Use more contexts for larger and higher quality images.
        let qt_sum = (qt[1] + qt[2] + qt[3] + qt[4] + qt[5]) as u32;
        let num_thresholds =
            (ceil_log2_nonzero(total_dc[1]) as i32 - ceil_log2_nonzero(qt_sum) as i32 - 7)
                .clamp(1, 7) as usize;
        // Up to 8 buckets, based on luma only.
        let mut cumsum = 0usize;
        let mut cut = total_dc[1] / (num_thresholds + 1);
        for (j, &count) in dc_counts.iter().enumerate() {
            cumsum += count;
            if cumsum > cut {
                block_ctx_map.dc_thresholds[1].push(j as i32 - 1025);
                cut =
                    total_dc[1] * (block_ctx_map.dc_thresholds[1].len() + 1) / (num_thresholds + 1);
            }
        }
        let num_dc_ctxs = block_ctx_map.dc_thresholds[1].len() + 1;
        block_ctx_map.num_dc_ctxs = num_dc_ctxs;

        let num_orders = usize::from(NUM_ORDERS);
        block_ctx_map.ctx_map.clear();
        block_ctx_map
            .ctx_map
            .resize(3 * num_orders * num_dc_ctxs, 0);
        for i in 0..num_dc_ctxs {
            // Luma: one context per luma DC bucket.
            block_ctx_map.ctx_map[i] = i as u8;
            if jpeg_data.components.len() == 1 {
                // Grayscale -> one context for all chroma.
                block_ctx_map.ctx_map[num_orders * num_dc_ctxs + i] = num_dc_ctxs as u8;
                block_ctx_map.ctx_map[2 * num_orders * num_dc_ctxs + i] = num_dc_ctxs as u8;
            } else {
                // Color -> multiple contexts per chroma component.
                block_ctx_map.ctx_map[num_orders * num_dc_ctxs + i] = (num_dc_ctxs + i / 2) as u8;
                block_ctx_map.ctx_map[2 * num_orders * num_dc_ctxs + i] =
                    (num_dc_ctxs + (num_dc_ctxs - 1) / 2 + 1 + i / 2) as u8;
            }
        }
        block_ctx_map.num_ctxs =
            usize::from(block_ctx_map.ctx_map.iter().copied().max().unwrap_or(0)) + 1;
        if block_ctx_map.num_ctxs > 16 {
            return Err(StatusCode::GenericError);
        }
    }

    // Disable DC frame for now.
    let num_dc_groups = enc_state.shared.frame_dim.num_dc_groups;
    let mut state = (&mut *enc_modular, &mut *enc_state);
    let compute_dc_coeffs =
        |state: &mut (&mut ModularFrameEncoder<'_>, &mut PassesEncoderState<'_>),
         group_index: u32,
         _thread: usize|
         -> Status {
            let group_index = group_index as usize;
            let r = state.1.shared.frame_dim.dc_group_rect(group_index);
            state.0.add_var_dct_dc(
                frame_header,
                &dc,
                r,
                group_index,
                /*nl_dc=*/ false,
                state.1,
                /*jpeg_transcode=*/ true,
            )?;
            state
                .0
                .add_ac_metadata(r, group_index, /*jpeg_transcode=*/ true, state.1)?;
            Ok(())
        };
    // SAFETY: `run_on_pool_exclusive_no_init` serializes access to `state`
    // and joins all runner threads before returning.
    unsafe {
        run_on_pool_exclusive_no_init(
            pool,
            0,
            num_dc_groups as u32,
            &mut state,
            compute_dc_coeffs,
        )?;
    }
    Ok(())
}

/// `ComputeVarDCTEncodingData` from `lib/jxl/enc_frame.cc`.
///
/// # Safety
/// `cms` callbacks and opaque pointers must satisfy `cms_interface.h` for the
/// duration of this call.
#[expect(
    clippy::manual_is_multiple_of,
    reason = "Mirror the source modulo test."
)]
#[expect(
    clippy::too_many_arguments,
    reason = "Preserve the source's ComputeVarDCTEncodingData parameters"
)]
unsafe fn compute_var_dct_encoding_data(
    frame_header: &FrameHeader<'_>,
    linear: Option<&Image3F>,
    opsin: &mut Image3F,
    rect: Rect,
    cms: &JxlCmsInterface,
    pool: Option<&ThreadPool>,
    enc_modular: &mut ModularFrameEncoder<'_>,
    enc_state: &mut PassesEncoderState<'_>,
    mut aux_out: Option<&mut AuxOut>,
) -> FrameResult {
    if rect.xsize() % BLOCK_DIM != 0 || rect.ysize() % BLOCK_DIM != 0 {
        return Err(StatusCode::GenericError.into());
    }
    let memory_manager = enc_state.shared.memory_manager();
    // Save pre-Gaborish opsin for AR control field heuristics computation.
    let mut orig_opsin = Image3F::create_in(rect.xsize(), rect.ysize(), memory_manager)?;
    let orig_rect = Rect::new(0, 0, orig_opsin.xsize(), orig_opsin.ysize());
    copy_rect3_to(rect, opsin, orig_rect, &mut orig_opsin)?;
    orig_opsin.shrink_to(
        enc_state.shared.frame_dim.xsize,
        enc_state.shared.frame_dim.ysize,
    )?;

    // SAFETY: Caller guarantees `cms` upholds `cms_interface.h`.
    unsafe {
        lossy_frame_heuristics(
            frame_header,
            enc_state,
            enc_modular,
            linear,
            opsin,
            rect,
            cms,
            pool,
            aux_out.as_deref_mut(),
        )
    }?;
    observe(
        Checkpoint::LossyFrameHeuristics,
        frame_header,
        enc_state,
        opsin,
    );

    // SAFETY: Caller guarantees `cms` upholds `cms_interface.h`.
    unsafe {
        initialize_passes_encoder_with_cms(
            frame_header,
            opsin,
            rect,
            cms,
            pool,
            enc_state,
            enc_modular,
            aux_out,
        )
    }?;
    observe(
        Checkpoint::InitializePassesEncoder,
        frame_header,
        enc_state,
        opsin,
    );

    compute_ar_heuristics_entry(frame_header, enc_state, &orig_opsin, rect, pool)?;
    observe(
        Checkpoint::ArHeuristics,
        frame_header,
        enc_state,
        &orig_opsin,
    );

    compute_ac_metadata(pool, enc_state, enc_modular)?;
    Ok(())
}

/// ComputeAllCoeffOrders.
fn compute_all_coeff_orders(
    enc_state: &mut PassesEncoderState<'_>,
    frame_dim: &FrameDimensions,
) -> Status {
    let raw = &enc_state.shared.raw_quant_field;
    let used_orders_info = compute_used_orders(
        enc_state.cparams.speed_tier,
        &enc_state.shared.ac_strategy,
        Rect::new(0, 0, raw.xsize(), raw.ysize()),
    );
    let num_passes = enc_state.progressive_splitter.get_num_passes();
    enc_state.used_orders.resize(num_passes, 0);
    for i in 0..num_passes {
        let size = enc_state.shared.coeff_order_size;
        let shared = &mut enc_state.shared;
        compute_coeff_order(
            enc_state.cparams.speed_tier,
            enc_state.coeffs[i]
                .as_ref()
                .ok_or(StatusCode::GenericError)?,
            &shared.ac_strategy,
            frame_dim,
            &mut enc_state.used_orders[i],
            enc_state.used_acs,
            used_orders_info.0,
            used_orders_info.1,
            &mut shared.coeff_orders[i * size..],
        )?;
    }
    enc_state.used_acs |= used_orders_info.0;
    Ok(())
}

/// TokenizeAllCoefficients with its per-thread EncCache.
fn tokenize_all_coefficients(
    frame_header: &FrameHeader<'_>,
    pool: Option<&ThreadPool>,
    enc_state: &mut PassesEncoderState<'_>,
) -> Status {
    let memory_manager = enc_state.shared.memory_manager();
    let num_groups = enc_state.shared.frame_dim.num_groups;
    // std::vector<EncCache> group_caches: one per thread, sized by the
    // init function; InitOnce allocates a cache's num_nzeroes on first use.
    type State<'s, 'e> = (
        &'s mut PassesEncoderState<'e>,
        &'s mut Vec<Option<Image3<i32>>>,
    );
    let mut group_caches: Vec<Option<Image3<i32>>> = Vec::new();
    let tokenize_group_init = |state: &mut State<'_, '_>, num_threads: usize| -> Status {
        state.1.resize_with(num_threads, || None);
        Ok(())
    };
    let tokenize_group = |state: &mut State<'_, '_>, group_index: u32, thread: usize| -> Status {
        let enc_state = &mut *state.0;
        let num_nzeroes = &mut state.1[thread];
        let group_index = group_index as usize;
        let rect = enc_state.shared.frame_dim.block_group_rect(group_index);
        for idx_pass in 0..enc_state.passes.len() {
            let coeffs = enc_state.coeffs[idx_pass]
                .as_ref()
                .ok_or(StatusCode::GenericError)?;
            if coeffs.image_type() != AcType::I32 {
                return Err(StatusCode::GenericError);
            }
            let rows: [&[i32]; 3] =
                std::array::from_fn(|c| match coeffs.plane_row(c, group_index, 0) {
                    ConstAcPtr::I32(row) => row,
                    ConstAcPtr::I16(_) => unreachable!("checked I32 above"),
                });
            // Ensure group cache is initialized.
            if num_nzeroes.is_none() {
                *num_nzeroes = Some(Image3::create_in(
                    GROUP_DIM_IN_BLOCKS,
                    GROUP_DIM_IN_BLOCKS,
                    memory_manager,
                )?);
            }
            let shared = &enc_state.shared;
            let mut tokens = std::mem::take(&mut enc_state.passes[idx_pass].ac_tokens[group_index]);
            let result = tokenize_coefficients(
                &shared.coeff_orders[idx_pass * shared.coeff_order_size..],
                rect,
                rows,
                &shared.ac_strategy,
                &frame_header.chroma_subsampling,
                num_nzeroes.as_mut().expect("initialized above"),
                &mut tokens,
                &shared.quant_dc,
                &shared.raw_quant_field,
                &shared.block_ctx_map,
            );
            enc_state.passes[idx_pass].ac_tokens[group_index] = tokens;
            result?;
        }
        Ok(())
    };
    let mut state: State<'_, '_> = (enc_state, &mut group_caches);
    // SAFETY: The tasks use only the exclusively borrowed encoder state and
    // the per-thread caches; neither holds a thread-affine value, and nothing
    // else uses them until the call returns.
    unsafe {
        run_on_pool_exclusive(
            pool,
            0,
            num_groups as u32,
            &mut state,
            tokenize_group_init,
            tokenize_group,
        )
    }
}

/// EncodeGlobalDCInfo.
fn encode_global_dc_info(
    enc_state: &PassesEncoderState<'_>,
    writer: &mut BitWriter,
    mut aux_out: Option<&mut AuxOut>,
) -> Status {
    let shared = &enc_state.shared;
    // Encode quantizer DC and global scale.
    let mut params = shared.quantizer.get_params();
    write_quantizer_params(
        &mut params,
        writer,
        LayerType::Quant,
        aux_out.as_deref_mut(),
    )?;
    encode_block_ctx_map(&shared.block_ctx_map, writer, aux_out.as_deref_mut())?;
    color_correlation_encode_dc(&shared.cmap.base(), writer, LayerType::Dc, aux_out)?;
    Ok(())
}

/// `EncodeGlobalACInfo` from `lib/jxl/enc_frame.cc`. In streaming mode it only
/// clusters and stores the histograms; OutputAcGlobal writes the AC global section.
fn encode_global_ac_info(
    enc_state: &mut PassesEncoderState<'_>,
    writer: &mut BitWriter,
    enc_modular: &mut ModularFrameEncoder<'_>,
    mut aux_out: Option<&mut AuxOut>,
) -> FrameResult {
    dequant_matrices_encode(
        &enc_state.shared.matrices,
        writer,
        LayerType::Quant,
        aux_out.as_deref_mut(),
        Some(enc_modular),
    )?;
    let num_histo_bits = ceil_log2_nonzero(enc_state.shared.frame_dim.num_groups);
    if !enc_state.streaming_mode && num_histo_bits != 0 {
        let num_histograms = enc_state.shared.num_histograms;
        writer.with_max_bits(
            num_histo_bits,
            LayerType::Ac,
            aux_out.as_deref_mut(),
            |w, _| {
                w.write(num_histo_bits, num_histograms as u64 - 1);
                Ok(())
            },
            false,
        )?;
    }

    for i in 0..enc_state.progressive_splitter.get_num_passes() {
        // Encode coefficient orders.
        if !enc_state.streaming_mode {
            let used_orders = enc_state.used_orders[i];
            let mut order_bits = 0;
            can_encode(ORDER_ENC, used_orders, &mut order_bits)?;
            writer.with_max_bits(
                order_bits,
                LayerType::Order,
                aux_out.as_deref_mut(),
                |w, _| u32_coder::write(ORDER_ENC, used_orders, w),
                false,
            )?;
            let size = enc_state.shared.coeff_order_size;
            encode_coeff_orders(
                used_orders as u16,
                &enc_state.shared.coeff_orders[i * size..],
                writer,
                LayerType::Order,
                aux_out.as_deref_mut(),
            )?;
        }

        // Encode histograms.
        let num_ac_contexts = enc_state.shared.block_ctx_map.num_ac_contexts() as usize;
        let mut hist_params =
            HistogramParams::with_tier(enc_state.cparams.speed_tier, num_ac_contexts);
        if enc_state.cparams.speed_tier > SpeedTier::Tortoise {
            hist_params.lz77_method = LZ77Method::None;
        }
        if enc_state.cparams.decoding_speed_tier >= 1 {
            hist_params.max_histograms = 6;
        }
        let mut num_histogram_groups = enc_state.shared.num_histograms;
        if enc_state.streaming_mode {
            let mut prev_num_histograms = enc_state.passes[i].codes.encoding_info.len();
            if enc_state.initialize_global_state {
                prev_num_histograms += NUM_FIXED_HISTOGRAMS;
                hist_params.add_fixed_histograms = true;
            }
            let remaining_histograms = CLUSTERS_LIMIT.wrapping_sub(prev_num_histograms);
            // Heuristic to assign budget of new histograms to DC groups.
            let max_histograms = if remaining_histograms < 20 {
                remaining_histograms.min(4)
            } else {
                remaining_histograms / 4
            };
            hist_params.max_histograms = max_histograms.min(hist_params.max_histograms);
            num_histogram_groups = 1;
        }
        hist_params.streaming_mode = enc_state.streaming_mode;
        hist_params.initialize_global_state = enc_state.initialize_global_state;
        let pass = &mut enc_state.passes[i];
        build_and_encode_histograms(
            &hist_params,
            num_histogram_groups * num_ac_contexts,
            &mut pass.ac_tokens,
            &mut pass.codes,
            Some(writer),
            LayerType::Ac,
            aux_out.as_deref_mut(),
        )?;
    }
    Ok(())
}

fn resize_group_aux_outs(
    aux_outs: &mut Vec<Option<Box<AuxOut>>>,
    num_threads: usize,
    aux_out: Option<&mut AuxOut>,
) -> Status {
    if let Some(aux) = aux_out {
        while aux_outs.len() > num_threads {
            aux.assimilate(aux_outs.last().unwrap().as_deref().unwrap());
            aux_outs.pop();
        }
        while num_threads > aux_outs.len() {
            aux_outs.push(Some(Box::new(AuxOut::default())));
        }
    } else {
        aux_outs.resize_with(num_threads, || None);
    }
    Ok(())
}

/// EncodeGroups from `lib/jxl/enc_frame.cc`.
fn encode_groups(
    frame_header: &FrameHeader<'_>,
    enc_state: &mut PassesEncoderState<'_>,
    enc_modular: &mut ModularFrameEncoder<'_>,
    pool: Option<&ThreadPool>,
    group_codes: &mut Vec<BitWriter>,
    mut aux_out: Option<&mut AuxOut>,
) -> FrameResult {
    let frame_dim = enc_state.shared.frame_dim;
    let num_groups = frame_dim.num_groups;
    let num_passes = enc_state.progressive_splitter.get_num_passes();
    let global_ac_index = frame_dim.num_dc_groups + 1;
    let is_small_image = !enc_state.streaming_mode && num_groups == 1 && num_passes == 1;
    let num_toc_entries = if is_small_image {
        1
    } else {
        ac_group_index(0, 0, num_groups, frame_dim.num_dc_groups)
            .wrapping_add(num_groups.wrapping_mul(num_passes))
    };
    if !group_codes.is_empty() {
        return Err(StatusCode::GenericError.into());
    }
    let memory_manager = enc_state.shared.memory_manager();
    group_codes.reserve(num_toc_entries);
    for _ in 0..num_toc_entries {
        group_codes.push(BitWriter::new_in(memory_manager));
    }
    let output_index = |index: usize| if is_small_image { 0 } else { index };

    if enc_state.initialize_global_state {
        let out = &mut group_codes[output_index(0)];
        if frame_header.flags & FLAG_PATCHES != 0 {
            let patches = enc_state.shared.image_features.patches.borrow();
            PatchDictionaryEncoder::encode(
                &patches,
                out,
                LayerType::Dictionary,
                aux_out.as_deref_mut(),
            )?;
        }
        if frame_header.flags & FLAG_SPLINES != 0 {
            let splines = enc_state.shared.image_features.splines.borrow();
            encode_splines(
                &splines,
                out,
                LayerType::Splines,
                &HistogramParams::default(),
                aux_out.as_deref_mut(),
            )?;
        }
        if frame_header.flags & FLAG_NOISE != 0 {
            let noise_params = enc_state.shared.image_features.noise_params.borrow();
            encode_noise(&noise_params, out, LayerType::Noise, aux_out.as_deref_mut())?;
        }
        dequant_matrices_encode_dc(
            &enc_state.shared.matrices,
            out,
            LayerType::Quant,
            aux_out.as_deref_mut(),
        )?;
        if frame_header.encoding == FrameEncoding::VAR_DCT {
            encode_global_dc_info(enc_state, out, aux_out.as_deref_mut())?;
        }
        enc_modular.encode_global_info(enc_state.streaming_mode, out, aux_out.as_deref_mut())?;
        enc_modular.encode_stream(
            out,
            aux_out.as_deref_mut(),
            LayerType::ModularGlobal,
            &ModularStreamId::global(),
        )?;
    }

    let mut aux_outs: Vec<Option<Box<AuxOut>>> = Vec::new();
    // The section writers, frame encoder, encoder state, per-thread AuxOuts,
    // and optional destination AuxOut of one group task.
    type State<'s, 'm, 'e> = (
        &'s mut Vec<BitWriter>,
        &'s mut ModularFrameEncoder<'m>,
        &'s PassesEncoderState<'e>,
        &'s mut Vec<Option<Box<AuxOut>>>,
        Option<&'s mut AuxOut>,
    );
    let resize_aux_outs = |state: &mut State<'_, '_, '_>, num_threads: usize| -> Status {
        resize_group_aux_outs(state.3, num_threads, state.4.as_deref_mut())
    };
    let process_dc_group =
        |state: &mut State<'_, '_, '_>, group_index: u32, thread: usize| -> Status {
            let group_codes = &mut *state.0;
            let enc_modular = &mut *state.1;
            let enc_state = state.2;
            let mut my_aux_out = state.3[thread].as_deref_mut();
            let group_index = group_index as usize;
            let input_index = if enc_state.streaming_mode {
                0
            } else {
                group_index
            };
            let output = &mut group_codes[output_index(input_index + 1)];
            if frame_header.encoding == FrameEncoding::VAR_DCT
                && frame_header.flags & FLAG_USE_DC_FRAME == 0
            {
                let precision = enc_modular.extra_dc_precision[group_index];
                output.with_max_bits(
                    2,
                    LayerType::Dc,
                    my_aux_out.as_deref_mut(),
                    |w, _| {
                        w.write(2, u64::from(precision));
                        Ok(())
                    },
                    false,
                )?;
                enc_modular.encode_stream(
                    output,
                    my_aux_out.as_deref_mut(),
                    LayerType::Dc,
                    &ModularStreamId::var_dct_dc(group_index),
                )?;
            }
            enc_modular.encode_stream(
                output,
                my_aux_out.as_deref_mut(),
                LayerType::ModularDcGroup,
                &ModularStreamId::modular_dc(group_index),
            )?;
            if frame_header.encoding == FrameEncoding::VAR_DCT {
                let rect = enc_state.shared.frame_dim.dc_group_rect(input_index);
                let nb_bits = ceil_log2_nonzero(rect.xsize() * rect.ysize());
                if nb_bits != 0 {
                    let size = enc_modular.ac_metadata_size[group_index];
                    output.with_max_bits(
                        nb_bits,
                        LayerType::ControlFields,
                        my_aux_out.as_deref_mut(),
                        |w, _| {
                            w.write(nb_bits, size as u64 - 1);
                            Ok(())
                        },
                        false,
                    )?;
                }
                enc_modular.encode_stream(
                    output,
                    my_aux_out,
                    LayerType::ControlFields,
                    &ModularStreamId::ac_metadata(group_index),
                )?;
            }
            Ok(())
        };
    if enc_state.streaming_mode {
        if frame_dim.num_dc_groups != 1 {
            return Err(StatusCode::GenericError.into());
        }
        resize_group_aux_outs(&mut aux_outs, 1, aux_out.as_deref_mut())?;
        let dc_group_index = enc_state.dc_group_index as u32;
        let mut state: State<'_, '_, '_> = (
            &mut *group_codes,
            &mut *enc_modular,
            &*enc_state,
            &mut aux_outs,
            aux_out.as_deref_mut(),
        );
        process_dc_group(&mut state, dc_group_index, 0)?;
    } else {
        let mut state: State<'_, '_, '_> = (
            &mut *group_codes,
            &mut *enc_modular,
            &*enc_state,
            &mut aux_outs,
            aux_out.as_deref_mut(),
        );
        // SAFETY: The tasks write only the exclusively borrowed section
        // writers, frame encoder, and per-thread AuxOuts and read the encoder
        // state through a shared borrow; none of them holds a thread-affine
        // value, and nothing else uses these owners until the call returns.
        unsafe {
            run_on_pool_exclusive(
                pool,
                0,
                frame_dim.num_dc_groups as u32,
                &mut state,
                resize_aux_outs,
                process_dc_group,
            )
        }?;
    }
    if frame_header.encoding == FrameEncoding::VAR_DCT {
        let output = &mut group_codes[output_index(global_ac_index)];
        encode_global_ac_info(enc_state, output, enc_modular, aux_out.as_deref_mut())?;
    }

    let process_group =
        |state: &mut State<'_, '_, '_>, group_index: u32, thread: usize| -> Status {
            let group_codes = &mut *state.0;
            let enc_modular = &mut *state.1;
            let enc_state = state.2;
            let mut my_aux_out = state.3[thread].as_deref_mut();
            let group_index = group_index as usize;
            let ac_group_id = if enc_state.streaming_mode {
                enc_modular.compute_streaming_absolute_ac_group_id(
                    enc_state.dc_group_index,
                    group_index,
                    &enc_state.shared.frame_dim,
                )
            } else {
                group_index
            };
            for i in 0..num_passes {
                let output = &mut group_codes[output_index(ac_group_index(
                    i,
                    group_index,
                    frame_dim.num_groups,
                    frame_dim.num_dc_groups,
                ))];
                if frame_header.encoding == FrameEncoding::VAR_DCT {
                    encode_group_tokenized_coefficients(
                        group_index,
                        i,
                        enc_state.histogram_idx[group_index],
                        enc_state,
                        output,
                        my_aux_out.as_deref_mut(),
                    )?;
                }
                // Write all modular encoded data (color?, alpha, depth, extra channels)
                enc_modular.encode_stream(
                    output,
                    my_aux_out.as_deref_mut(),
                    LayerType::ModularAcGroup,
                    &ModularStreamId::modular_ac(ac_group_id, i),
                )?;
            }
            Ok(())
        };
    {
        let mut state: State<'_, '_, '_> = (
            &mut *group_codes,
            &mut *enc_modular,
            &*enc_state,
            &mut aux_outs,
            aux_out.as_deref_mut(),
        );
        // SAFETY: As for the DC groups above.
        unsafe {
            run_on_pool_exclusive(
                pool,
                0,
                num_groups as u32,
                &mut state,
                resize_aux_outs,
                process_group,
            )
        }?;
    }
    // Resizing aux_outs to 0 also Assimilates the array.
    let _ = resize_group_aux_outs(&mut aux_outs, 0, aux_out.as_deref_mut());

    for bw in group_codes.iter_mut() {
        bw.with_max_bits(
            8,
            LayerType::Ac,
            aux_out.as_deref_mut(),
            |w, _| {
                w.zero_pad_to_byte(); // end of group.
                Ok(())
            },
            false,
        )?;
    }
    Ok(())
}

/// ComputeEncodingData for a VarDCT or Modular frame of the admitted profile,
/// whole or one DC group in streaming mode, with its extra channels coded by
/// the modular frame encoder.
///
/// # Safety
/// `cms` callbacks and opaque pointers must satisfy `cms_interface.h` for the
/// duration of this call.
#[expect(
    clippy::too_many_arguments,
    reason = "Preserve the source's ComputeEncodingData parameters"
)]
unsafe fn compute_encoding_data<'m>(
    cparams: &CompressParams<'m>,
    frame_info: &FrameInfo,
    metadata: &'m CodecMetadata,
    frame_data: &JxlEncoderChunkedFrameAdapter<'_>,
    jpeg_data: Option<&JpegData>,
    x0: usize,
    y0: usize,
    xsize: usize,
    ysize: usize,
    cms: &JxlCmsInterface,
    pool: Option<&ThreadPool>,
    mutable_frame_header: &mut FrameHeader<'m>,
    enc_modular: &mut ModularFrameEncoder<'m>,
    enc_state: &mut PassesEncoderState<'m>,
    group_codes: &mut Vec<BitWriter>,
    mut aux_out: Option<&mut AuxOut>,
) -> FrameResult {
    if x0 + xsize > frame_data.xsize() || y0 + ysize > frame_data.ysize() {
        return Err(StatusCode::GenericError.into());
    }
    let memory_manager = enc_state.shared.memory_manager();
    {
        let shared = &mut enc_state.shared;
        shared.metadata = Some(metadata);
        if enc_state.streaming_mode {
            shared.frame_dim.set(
                xsize,
                ysize,
                mutable_frame_header.group_size_shift as usize,
                0,
                0,
                mutable_frame_header.encoding == FrameEncoding::MODULAR,
                1,
            );
        } else {
            shared.frame_dim = mutable_frame_header.to_frame_dimensions();
        }
        shared.bind_own_reference_frames();
        let dim = shared.frame_dim;
        shared.ac_strategy =
            AcStrategyImage::create_in(memory_manager, dim.xsize_blocks, dim.ysize_blocks)?;
        shared.raw_quant_field =
            Plane::create_in(dim.xsize_blocks, dim.ysize_blocks, 0, memory_manager)?;
        shared.epf_sharpness =
            Plane::create_in(dim.xsize_blocks, dim.ysize_blocks, 0, memory_manager)?;
        // ColorCorrelationMap::Create's default XYB=true.
        shared.cmap = ColorCorrelationMap::create_in(memory_manager, dim.xsize, dim.ysize, true)?;
        shared.coeff_order_size = COEFF_ORDER_MAX_SIZE;
        if mutable_frame_header.encoding == FrameEncoding::VAR_DCT {
            shared.coeff_orders.resize(
                mutable_frame_header.passes.num_passes as usize * COEFF_ORDER_MAX_SIZE,
                0,
            );
        }
        shared.quant_dc = Plane::create_in(dim.xsize_blocks, dim.ysize_blocks, 0, memory_manager)?;
        shared.dc_storage = Image3::create_in(dim.xsize_blocks, dim.ysize_blocks, memory_manager)?;
        shared.dc_source = super::passes_state::DcSource::Storage;
    }
    let frame_dim = enc_state.shared.frame_dim;

    let num_extra_channels = metadata.m.num_extra_channels as usize;
    let alpha_idx = metadata
        .m
        .extra_channel_info
        .iter()
        .position(|eci| eci.channel_type == ExtraChannel::ALPHA);
    let black_idx = metadata
        .m
        .extra_channel_info
        .iter()
        .position(|eci| eci.channel_type == ExtraChannel::BLACK);
    let c_enc = metadata.m.color_encoding.clone();

    // Make the image patch bigger than the currently processed group in
    // streaming mode so that we can take into account border pixels around
    // the group when computing inverse Gaborish and adaptive quantization map.
    let max_border = if enc_state.streaming_mode {
        BLOCK_DIM
    } else {
        0
    };
    let frame_rect = Rect::new(0, 0, frame_data.xsize(), frame_data.ysize());
    let frame_area_rect = Rect::new(x0, y0, xsize, ysize);
    let patch_rect = frame_area_rect.extend(max_border, frame_rect);
    if !patch_rect.is_inside(frame_rect) {
        return Err(StatusCode::GenericError.into());
    }

    // Allocating a large enough image avoids a copy when padding.
    let round_up = |n: usize| n.div_ceil(BLOCK_DIM) * BLOCK_DIM;
    let mut color = Image3F::create_in(
        round_up(patch_rect.xsize()),
        round_up(patch_rect.ysize()),
        memory_manager,
    )?;
    color.shrink_to(patch_rect.xsize(), patch_rect.ysize())?;
    let mut extra_channels = Vec::with_capacity(num_extra_channels);
    for _ in 0..num_extra_channels {
        extra_channels.push(Plane::<f32>::create_in(
            patch_rect.xsize(),
            patch_rect.ysize(),
            0,
            memory_manager,
        )?);
    }
    let mut has_interleaved_alpha = false;
    if jpeg_data.is_none() {
        copy_color_channels(
            frame_data,
            patch_rect,
            frame_info,
            &metadata.m,
            pool,
            &mut color,
            alpha_idx.map(|i| &mut extra_channels[i]),
            &mut has_interleaved_alpha,
        )?;
    }
    copy_extra_channels(
        frame_data,
        patch_rect,
        frame_info,
        &metadata.m,
        has_interleaved_alpha,
        pool,
        &mut extra_channels,
    )?;

    enc_state.cparams = cparams.clone();

    let mut linear_storage: Option<Image3F> = None;
    if jpeg_data.is_none() {
        if mutable_frame_header.color_transform == ColorTransform::XYB
            && frame_info.ib_needs_color_transform
        {
            if mutable_frame_header.encoding == FrameEncoding::VAR_DCT
                && cparams.speed_tier <= SpeedTier::Kitten
            {
                linear_storage = Some(Image3F::create_in(
                    patch_rect.xsize(),
                    patch_rect.ysize(),
                    memory_manager,
                )?);
            }
            // SAFETY: Caller guarantees `cms` upholds `cms_interface.h`.
            unsafe {
                to_xyb_with_cms(
                    &c_enc,
                    metadata.m.intensity_target(),
                    black_idx.map(|i| &extra_channels[i]),
                    pool,
                    &mut color,
                    cms,
                    linear_storage.as_mut(),
                )
            }?;
        } else {
            // Nothing to do: original-profile RGB/CMYK/gray (`ColorTransform::NONE`),
            // YCbCr, or a special frame already in XYB.
        }
        let lossless = cparams.is_lossless();
        if let Some(alpha_idx) = alpha_idx
            && !metadata.m.extra_channel_info[alpha_idx].alpha_associated
            && mutable_frame_header.frame_type == FrameType::REGULAR
            && !apply_override(cparams.keep_invisible, cparams.is_lossless())
            && cparams.ec_resampling == cparams.resampling
            && !cparams.disable_perceptual_optimizations
        {
            // simplify invisible pixels
            simplify_invisible(&mut color, &extra_channels[alpha_idx], lossless);
            if let Some(linear) = linear_storage.as_mut() {
                simplify_invisible(linear, &extra_channels[alpha_idx], lossless);
            }
        }
        pad_image_to_block_multiple_in_place(&mut color, BLOCK_DIM)?;
    }

    // Rectangle within color that corresponds to the currently processed group
    // in streaming mode.
    let mut group_rect = Rect::new(
        x0.wrapping_sub(patch_rect.x0()),
        y0.wrapping_sub(patch_rect.y0()),
        round_up(xsize),
        round_up(ysize),
    );

    if enc_state.initialize_global_state && jpeg_data.is_none() {
        compute_chromacity_adjustments(cparams, &color, group_rect, mutable_frame_header);
    }

    let has_jpeg_data = jpeg_data.is_some();
    compute_noise_params(
        cparams,
        enc_state.streaming_mode,
        has_jpeg_data,
        &color,
        mutable_frame_header,
        &mut enc_state.shared.image_features.noise_params.borrow_mut(),
    );

    downsample_color_channels(cparams, mutable_frame_header, has_jpeg_data, &mut color)?;

    if cparams.ec_resampling != 1 && !cparams.already_downsampled {
        for ec in &mut extra_channels {
            *ec = downsample_image(ec, cparams.ec_resampling as usize)?;
        }
    }

    if !enc_state.streaming_mode {
        group_rect = Rect::new(0, 0, color.xsize(), color.ysize());
    }

    let linear = linear_storage.as_ref();

    let num_passes = enc_state.progressive_splitter.get_num_passes();
    let frame_header: &FrameHeader<'_> = mutable_frame_header;
    if frame_header.encoding == FrameEncoding::VAR_DCT {
        enc_state.passes.resize_with(num_passes, Default::default);
        for pass in &mut enc_state.passes {
            pass.ac_tokens.resize_with(frame_dim.num_groups, Vec::new);
        }
        if let Some(jpeg_data) = jpeg_data {
            compute_jpeg_transcoding_data(jpeg_data, frame_header, pool, enc_modular, enc_state)?;
        } else {
            // SAFETY: Caller guarantees `cms` upholds `cms_interface.h`.
            unsafe {
                compute_var_dct_encoding_data(
                    frame_header,
                    linear,
                    &mut color,
                    group_rect,
                    cms,
                    pool,
                    enc_modular,
                    enc_state,
                    aux_out.as_deref_mut(),
                )
            }?;
        }
        compute_all_coeff_orders(enc_state, &frame_dim)?;
        if !enc_state.streaming_mode {
            enc_state.shared.num_histograms = 1;
            enc_state.histogram_idx.resize(frame_dim.num_groups, 0);
        }
        tokenize_all_coefficients(frame_header, pool, enc_state)?;
    }

    if cparams.modular_mode || !extra_channels.is_empty() {
        // SAFETY: Caller guarantees `cms` upholds `cms_interface.h`.
        unsafe {
            enc_modular.compute_encoding_data(
                frame_header,
                &metadata.m,
                &mut color,
                &extra_channels,
                group_rect,
                &frame_dim,
                frame_area_rect,
                enc_state,
                cms,
                pool,
                aux_out.as_deref_mut(),
                /*do_color=*/ cparams.modular_mode,
            )
        }?;
    }

    if !enc_state.streaming_mode {
        // If checks pass here and CanDoStreamingEncoding returns false
        // a Global MA tree is used.
        if cparams.speed_tier < SpeedTier::Tortoise
            || !cparams.modular_part_is_lossless()
            || cparams.lossy_palette
            || (!(cparams.responsive == 1 && cparams.is_lossless()) && cparams.buffering < 3)
            || !cparams.custom_fixed_tree.is_empty()
        {
            enc_modular.compute_tree(pool)?;
            enc_modular.compute_tokens(pool)?;
        }
        let has_patches = enc_state.shared.image_features.patches.borrow().has_any();
        let has_splines = enc_state.shared.image_features.splines.borrow().has_any();
        mutable_frame_header.update_flag(has_patches, FLAG_PATCHES);
        mutable_frame_header.update_flag(has_splines, FLAG_SPLINES);
    }

    encode_groups(
        mutable_frame_header,
        enc_state,
        enc_modular,
        pool,
        group_codes,
        aux_out,
    )?;
    if enc_state.streaming_mode {
        let group_index = enc_state.dc_group_index;
        enc_modular.clear_stream_data(&ModularStreamId::var_dct_dc(group_index));
        enc_modular.clear_stream_data(&ModularStreamId::ac_metadata(group_index));
        enc_modular.clear_modular_stream_data();
    }
    Ok(())
}

/// IEEE 754 `std::remainder(x, y)` for finite `x` and normal `y > 0` where
/// `2.0 * y` does not overflow (here `y = 2 * kPi`).
fn remainder_f64(x: f64, y: f64) -> f64 {
    let y = y.abs();
    let r = x % (2.0 * y);
    let half = 0.5 * y;
    let three_half = 1.5 * y;
    if r >= 0.0 {
        if r <= half {
            r
        } else if r < three_half {
            r - y
        } else {
            r - 2.0 * y
        }
    } else if r >= -half {
        r
    } else if r > -three_half {
        r + y
    } else {
        r + 2.0 * y
    }
}

/// PermuteGroups from lib/jxl/enc_frame.cc: center-first group ordering.
fn permute_groups(
    cparams: &CompressParams<'_>,
    frame_dim: &FrameDimensions,
    num_passes: usize,
    dc_level: usize,
    permutation: &mut Vec<CoeffOrder>,
    group_codes: Option<&mut Vec<BitWriter>>,
) -> FrameResult {
    const K_PI: f64 = std::f64::consts::PI;
    let num_groups = frame_dim.num_groups;
    if !cparams.centerfirst || (num_passes == 1 && num_groups == 1) {
        return Ok(());
    }
    // Don't permute global DC/AC or DC.
    permutation.clear();
    permutation.extend(0..(frame_dim.num_dc_groups + 2) as CoeffOrder);
    let mut ac_group_order: Vec<CoeffOrder> = (0..num_groups as CoeffOrder).collect();
    let group_dim = frame_dim.group_dim;

    // The center of the image is either given by parameters or chosen
    // to be the middle of the image by default if center_x, center_y resp.
    // are not provided.

    // Calculate the coordinate scaling for LF frames.
    // libjxl only implements 2 LF frames, so won't overflow.
    let dc_scale = 1usize << (3 * dc_level);

    let imag_cx: i64 = if cparams.center_x != usize::MAX {
        let v = (cparams.center_x / dc_scale) as i64;
        if v >= frame_dim.xsize as i64 {
            return Err(StatusCode::GenericError.into());
        }
        v
    } else {
        (frame_dim.xsize / 2) as i64
    };

    let imag_cy: i64 = if cparams.center_y != usize::MAX {
        let v = (cparams.center_y / dc_scale) as i64;
        if v >= frame_dim.ysize as i64 {
            return Err(StatusCode::GenericError.into());
        }
        v
    } else {
        (frame_dim.ysize / 2) as i64
    };

    // The center of the group containing the center of the image.
    let cx = ((imag_cx as usize / group_dim) * group_dim + group_dim / 2) as i64;
    let cy = ((imag_cy as usize / group_dim) * group_dim + group_dim / 2) as i64;
    // This identifies in what area of the central group the center of the image
    // lies in.
    let direction = -((imag_cy - cy) as f64).atan2((imag_cx - cx) as f64);
    // This identifies the side of the central group the center of the image
    // lies closest to. This can take values 0, 1, 2, 3 corresponding to left,
    // bottom, right, top.
    let side = (((direction + 5.0 * K_PI / 4.0) % (2.0 * K_PI)) * 2.0 / K_PI) as i64;
    let get_distance_from_center = |gid: usize| -> (i64, f64) {
        let r = frame_dim.group_rect(gid);
        let gcx = (r.x0() + group_dim / 2) as i64;
        let gcy = (r.y0() + group_dim / 2) as i64;
        let dx = gcx - cx;
        let dy = gcy - cy;
        // The angle is determined by taking atan2 and adding an appropriate
        // starting point depending on the side we want to start on.
        let angle_sum = mul_add_f64(
            side as f64,
            K_PI / 2.0,
            (dy as f64).atan2(dx as f64) + K_PI / 4.0,
        );
        let angle = remainder_f64(angle_sum, 2.0 * K_PI);
        // Concentric squares in clockwise order.
        (dx.abs().max(dy.abs()), angle)
    };
    libcpp_sort::sort_by(&mut ac_group_order, |&a, &b| {
        get_distance_from_center(a as usize) < get_distance_from_center(b as usize)
    });
    let mut inv_ac_group_order = vec![0 as CoeffOrder; ac_group_order.len()];
    for (i, &g) in ac_group_order.iter().enumerate() {
        inv_ac_group_order[g as usize] = i as CoeffOrder;
    }
    for _ in 0..num_passes {
        let pass_start = permutation.len() as CoeffOrder;
        for &v in &inv_ac_group_order {
            permutation.push(pass_start + v);
        }
    }
    if let Some(group_codes) = group_codes {
        if group_codes.len() != permutation.len() {
            return Err(StatusCode::GenericError.into());
        }
        let mut new_group_codes: Vec<Option<BitWriter>> =
            (0..group_codes.len()).map(|_| None).collect();
        for (i, code) in group_codes.drain(..).enumerate() {
            new_group_codes[permutation[i] as usize] = Some(code);
        }
        *group_codes = new_group_codes
            .into_iter()
            .map(|g| g.ok_or(StatusCode::GenericError))
            .collect::<Result<Vec<_>, _>>()?;
    }
    Ok(())
}

/// EncodeFrameOneShot. The frame bytes reach the output processor through
/// AppendData, as in the source.
///
/// # Safety
/// `cms` callbacks and opaque pointers must satisfy `cms_interface.h` for the
/// duration of this call.
#[expect(clippy::too_many_arguments, reason = "Matches upstream EncodeFrame")]
unsafe fn encode_frame_one_shot<'m>(
    memory_manager: MemoryManagerPtr,
    cparams: &CompressParams<'m>,
    frame_info: &FrameInfo,
    metadata: &'m CodecMetadata,
    frame_data: &JxlEncoderChunkedFrameAdapter<'_>,
    cms: &JxlCmsInterface,
    pool: Option<&ThreadPool>,
    output_processor: &mut JxlEncoderOutputProcessorWrapper,
    mut aux_out: Option<&mut AuxOut>,
) -> FrameResult {
    let mut enc_state = Box::new(PassesEncoderState::new_in(memory_manager));
    set_progressive_mode(cparams, &mut enc_state.progressive_splitter);
    let mut frame_header = FrameHeader::new(Some(metadata));
    let jpeg_data = frame_data.jpeg_data();
    make_frame_header(
        frame_data.xsize(),
        frame_data.ysize(),
        cparams,
        &enc_state.progressive_splitter,
        frame_info,
        jpeg_data,
        false,
        &mut frame_header,
    )?;
    let num_passes = enc_state.progressive_splitter.get_num_passes();
    let mut enc_modular =
        ModularFrameEncoder::create_in(memory_manager, &frame_header, cparams, false)?;
    let mut group_codes = Vec::new();
    // SAFETY: Caller guarantees `cms` upholds `cms_interface.h`.
    unsafe {
        compute_encoding_data(
            cparams,
            frame_info,
            metadata,
            frame_data,
            jpeg_data,
            0,
            0,
            frame_data.xsize(),
            frame_data.ysize(),
            cms,
            pool,
            &mut frame_header,
            &mut enc_modular,
            &mut enc_state,
            &mut group_codes,
            aux_out.as_deref_mut(),
        )
    }?;

    let mut writer = BitWriter::new_in(memory_manager);
    let special: Vec<&BitWriter> = enc_state
        .special_frames
        .iter()
        .map(|frame| {
            frame
                .as_deref()
                .expect("source special-frame writer must be non-null")
        })
        .collect();
    writer.append_byte_aligned_writers(&special)?;
    write_frame_header(&mut frame_header, &mut writer, aux_out.as_deref_mut())?;

    let mut permutation = Vec::new();
    permute_groups(
        cparams,
        &enc_state.shared.frame_dim,
        num_passes,
        frame_info.dc_level,
        &mut permutation,
        Some(&mut group_codes),
    )?;

    let mut group_sizes = Vec::with_capacity(group_codes.len());
    for bw in &group_codes {
        if bw.bits_written() % 8 != 0 {
            return Err(StatusCode::GenericError.into());
        }
        group_sizes.push(bw.bits_written() / 8);
    }
    write_toc_permutation(&permutation, &mut writer, aux_out.as_deref_mut())?;
    write_toc_sizes(&group_sizes, &mut writer, aux_out)?;

    let refs: Vec<&BitWriter> = group_codes.iter().collect();
    writer.append_byte_aligned_writers(&refs)?;
    let frame_bytes = writer.take_bytes();
    append_data(output_processor, frame_bytes.as_slice())?;
    Ok(())
}

/// ComputePermutationForStreaming.
fn compute_permutation_for_streaming(
    xsize: usize,
    ysize: usize,
    group_size: usize,
    num_passes: usize,
    permutation: &mut Vec<CoeffOrder>,
    dc_group_order: &mut Vec<usize>,
) -> Status {
    // This is only valid in VarDCT mode, otherwise there can be group shift.
    let dc_group_size = group_size * BLOCK_DIM;
    let group_xsize = xsize.div_ceil(group_size);
    let group_ysize = ysize.div_ceil(group_size);
    let dc_group_xsize = xsize.div_ceil(dc_group_size);
    let dc_group_ysize = ysize.div_ceil(dc_group_size);
    let num_groups = group_xsize * group_ysize;
    let num_dc_groups = dc_group_xsize * dc_group_ysize;
    let num_sections = 2 + num_dc_groups + num_passes * num_groups;
    permutation.resize(num_sections, 0);
    let mut new_ix = 0usize;
    // DC Global is first
    permutation[0] = new_ix as CoeffOrder;
    new_ix += 1;
    for dc_y in 0..dc_group_ysize {
        for dc_x in 0..dc_group_xsize {
            let dc_ix = dc_y * dc_group_xsize + dc_x;
            dc_group_order.push(dc_ix);
            permutation[1 + dc_ix] = new_ix as CoeffOrder;
            new_ix += 1;
            let ac_y0 = dc_y * BLOCK_DIM;
            let ac_x0 = dc_x * BLOCK_DIM;
            let ac_y1 = group_ysize.min(ac_y0 + BLOCK_DIM);
            let ac_x1 = group_xsize.min(ac_x0 + BLOCK_DIM);
            for pass in 0..num_passes {
                for ac_y in ac_y0..ac_y1 {
                    for ac_x in ac_x0..ac_x1 {
                        let group_ix = ac_y * group_xsize + ac_x;
                        let old_ix = ac_group_index(pass, group_ix, num_groups, num_dc_groups);
                        permutation[old_ix] = new_ix as CoeffOrder;
                        new_ix += 1;
                    }
                }
            }
        }
    }
    // AC Global is last
    permutation[1 + num_dc_groups] = new_ix as CoeffOrder;
    new_ix += 1;
    if new_ix != num_sections {
        return Err(StatusCode::GenericError);
    }
    Ok(())
}

const GROUP_SIZE_OFFSET: [usize; 4] = [0, 1024, 17408, 4211712];
const TOC_BITS: [usize; 4] = [12, 16, 24, 32];

/// TOCBucket.
fn toc_bucket(group_size: usize) -> usize {
    let mut bucket = 0;
    while bucket < 3 && group_size >= GROUP_SIZE_OFFSET[bucket + 1] {
        bucket += 1;
    }
    bucket
}

/// TOCSize.
fn toc_size(group_sizes: &[usize]) -> usize {
    let toc_bits: usize = group_sizes.iter().map(|&s| TOC_BITS[toc_bucket(s)]).sum();
    toc_bits.div_ceil(8)
}

/// ComputeGroupDataOffset.
fn compute_group_data_offset(
    frame_header_size: usize,
    dc_global_size: usize,
    num_sections: usize,
    min_dc_global_size: &mut usize,
    group_offset: &mut usize,
) -> Status {
    let mut max_toc_bits = (num_sections - 1) * 32;
    let min_toc_bits = (num_sections - 1) * 12;
    let max_padding = (max_toc_bits - min_toc_bits).div_ceil(8);
    *min_dc_global_size = dc_global_size;
    let mut dc_global_bucket = toc_bucket(*min_dc_global_size);
    while toc_bucket(*min_dc_global_size + max_padding) > dc_global_bucket {
        dc_global_bucket = toc_bucket(*min_dc_global_size + max_padding);
        *min_dc_global_size = GROUP_SIZE_OFFSET[dc_global_bucket];
    }
    if toc_bucket(*min_dc_global_size) != dc_global_bucket
        || toc_bucket(*min_dc_global_size + max_padding) != dc_global_bucket
    {
        return Err(StatusCode::GenericError);
    }
    max_toc_bits += TOC_BITS[dc_global_bucket];
    let max_toc_size = max_toc_bits.div_ceil(8);
    *group_offset = frame_header_size + max_toc_size + *min_dc_global_size;
    Ok(())
}

/// ComputeDcGlobalPadding.
fn compute_dc_global_padding(
    group_sizes: &[usize],
    frame_header_size: usize,
    group_data_offset: usize,
    min_dc_global_size: usize,
) -> usize {
    let mut new_group_sizes = group_sizes.to_vec();
    new_group_sizes[0] = min_dc_global_size;
    let toc = toc_size(&new_group_sizes);
    let actual_offset = frame_header_size + toc + group_sizes[0];
    group_data_offset.wrapping_sub(actual_offset)
}

/// RemoveUnusedHistograms.
fn remove_unused_histograms(codes: &mut EntropyEncodingData) {
    let mut remap = vec![-1i32; 256];
    let mut inv_remap: Vec<u8> = Vec::new();
    for context in codes.context_map.iter_mut() {
        let histo_ix = *context;
        if remap[usize::from(histo_ix)] == -1 {
            remap[usize::from(histo_ix)] = inv_remap.len() as i32;
            inv_remap.push(histo_ix);
        }
        *context = remap[usize::from(histo_ix)] as u8;
    }
    let mut new_codes = EntropyEncodingData {
        use_prefix_code: codes.use_prefix_code,
        lz77: codes.lz77.clone(),
        context_map: std::mem::take(&mut codes.context_map),
        ..EntropyEncodingData::default()
    };
    let mut encoding_info: Vec<Option<_>> = std::mem::take(&mut codes.encoding_info)
        .into_iter()
        .map(Some)
        .collect();
    let mut encoded: Vec<Option<_>> = std::mem::take(&mut codes.encoded_histograms)
        .into_iter()
        .map(Some)
        .collect();
    for &histo_idx in &inv_remap {
        let h = usize::from(histo_idx);
        new_codes
            .encoding_info
            .push(encoding_info[h].take().unwrap_or_default());
        new_codes.uint_config.push(codes.uint_config[h]);
        new_codes
            .encoded_histograms
            .push(encoded[h].take().unwrap_or_else(BitWriter::new));
    }
    *codes = new_codes;
}

/// OutputAcGlobal.
fn output_ac_global(
    enc_state: &mut PassesEncoderState<'_>,
    frame_dim: &FrameDimensions,
    mut aux_out: Option<&mut AuxOut>,
) -> StatusOr<BitWriter> {
    if frame_dim.num_groups <= 1 {
        return Err(StatusCode::GenericError);
    }
    let memory_manager = enc_state.shared.memory_manager();
    let mut writer = BitWriter::new_in(memory_manager);
    {
        let num_histo_bits = ceil_log2_nonzero(frame_dim.num_groups);
        let num_dc_groups = frame_dim.num_dc_groups;
        writer.with_max_bits(
            num_histo_bits + 1,
            LayerType::Ac,
            aux_out.as_deref_mut(),
            |w, _| {
                w.write(1, 1); // default dequant matrices
                w.write(num_histo_bits, num_dc_groups as u64 - 1);
                Ok(())
            },
            false,
        )?;
    }
    for i in 0..enc_state.progressive_splitter.get_num_passes() {
        // Encode coefficient orders.
        let used_orders = enc_state.used_orders[i];
        let mut order_bits = 0;
        can_encode(ORDER_ENC, used_orders, &mut order_bits)?;
        writer.with_max_bits(
            order_bits,
            LayerType::Order,
            aux_out.as_deref_mut(),
            |w, _| u32_coder::write(ORDER_ENC, used_orders, w),
            false,
        )?;
        let size = enc_state.shared.coeff_order_size;
        encode_coeff_orders(
            used_orders as u16,
            &enc_state.shared.coeff_orders[i * size..],
            &mut writer,
            LayerType::Order,
            aux_out.as_deref_mut(),
        )?;
        // Fix up context map and entropy codes to remove any fix histograms
        // that were not selected by clustering.
        remove_unused_histograms(&mut enc_state.passes[i].codes);
        encode_histograms(
            &mut enc_state.passes[i].codes,
            &mut writer,
            LayerType::Ac,
            aux_out.as_deref_mut(),
        )?;
    }
    writer.with_max_bits(
        8,
        LayerType::Ac,
        aux_out,
        |w, _| {
            w.zero_pad_to_byte(); // end of group.
            Ok(())
        },
        false,
    )?;
    Ok(writer)
}

// encoder container
/// EncodeFrameStreaming's `write_jxlp` lambda: one jxlp box with its counter.
fn write_jxlp(
    output_processor: &mut JxlEncoderOutputProcessorWrapper,
    counter: u32,
    is_last: bool,
    data: &[u8],
) -> Status {
    let mut hdr = [0u8; LARGE_BOX_HEADER_SIZE + 4];
    let hdr_size = write_box_header(
        &make_box_type(b"jxlp"),
        4 + data.len(),
        /*unbounded=*/ false,
        /*force_large_box=*/ false,
        &mut hdr,
    );
    store_be32(
        counter | if is_last { 0x8000_0000 } else { 0 },
        &mut hdr[hdr_size..],
    );
    append_data(output_processor, &hdr[..hdr_size + 4])?;
    append_data(output_processor, data)
}

/// The state EncodeFrameStreaming's `write_group_section` lambda captures
/// for out-of-order output (output mode 2).
struct OutOfOrderSections<'a> {
    ooo: bool,
    inv_perm: &'a [usize],
    encoding_pos: usize,
    group_order_perm: &'a [CoeffOrder],
    total_sections: usize,
    is_last_frame: bool,
    jxlp_base: u32,
}

/// EncodeFrameStreaming's `write_group_section` lambda.
fn write_group_section(
    bytes: &[u8],
    group_sizes: &mut Vec<usize>,
    sections: &mut OutOfOrderSections<'_>,
    output_processor: &mut JxlEncoderOutputProcessorWrapper,
) -> Status {
    group_sizes.push(bytes.len());
    if sections.ooo {
        let canonical_idx = sections.inv_perm[sections.encoding_pos];
        sections.encoding_pos += 1;
        let cs_pos = if sections.group_order_perm.is_empty() {
            canonical_idx
        } else {
            sections.group_order_perm[canonical_idx] as usize
        };
        let is_last = (cs_pos + 1 == sections.total_sections) && sections.is_last_frame;
        return write_jxlp(
            output_processor,
            sections
                .jxlp_base
                .wrapping_add(cs_pos as u32)
                .wrapping_add(2),
            is_last,
            bytes,
        );
    }
    append_data(output_processor, bytes)
}
// end encoder container

/// EncodeFrameStreaming for output modes 0 (collected sections), 1
/// (streaming output with the TOC written after the groups) and 2
/// (out-of-order jxlp boxes, encoder container).
///
/// # Safety
/// `cms` callbacks and opaque pointers must satisfy `cms_interface.h` for the
/// duration of this call.
#[expect(clippy::needless_range_loop, reason = "Keep the source index loops.")]
#[expect(
    clippy::too_many_arguments,
    reason = "Preserve the source's EncodeFrameStreaming parameters"
)]
unsafe fn encode_frame_streaming<'m>(
    memory_manager: MemoryManagerPtr,
    cparams: &CompressParams<'m>,
    frame_info: &FrameInfo,
    metadata: &'m CodecMetadata,
    frame_data: &JxlEncoderChunkedFrameAdapter<'_>,
    cms: &JxlCmsInterface,
    pool: Option<&ThreadPool>,
    output_processor: &mut JxlEncoderOutputProcessorWrapper,
    mut aux_out: Option<&mut AuxOut>,
    jxlp_counter: Option<&mut u32>,
) -> FrameResult {
    let output_mode = cparams.output_mode;
    let mut enc_state = Box::new(PassesEncoderState::new_in(memory_manager));
    set_progressive_mode(cparams, &mut enc_state.progressive_splitter);
    let mut frame_header = FrameHeader::new(Some(metadata));
    let jpeg_data = frame_data.jpeg_data();
    make_frame_header(
        frame_data.xsize(),
        frame_data.ysize(),
        cparams,
        &enc_state.progressive_splitter,
        frame_info,
        jpeg_data,
        true,
        &mut frame_header,
    )?;
    let num_passes = enc_state.progressive_splitter.get_num_passes();
    let mut enc_modular =
        ModularFrameEncoder::create_in(memory_manager, &frame_header, cparams, true)?;
    let mut permutation = Vec::new();
    let mut dc_group_order = Vec::new();
    let full_dim = frame_header.to_frame_dimensions();
    let group_size = full_dim.group_dim;
    compute_permutation_for_streaming(
        frame_data.xsize(),
        frame_data.ysize(),
        group_size,
        num_passes,
        &mut permutation,
        &mut dc_group_order,
    )?;
    enc_state.shared.num_histograms = dc_group_order.len();
    let dc_group_size = group_size * BLOCK_DIM;
    let dc_group_xsize = frame_data.xsize().div_ceil(dc_group_size);
    let mut min_dc_global_size = 0;
    let mut group_data_offset = 0;
    let mut frame_header_bytes = PaddedBytes::new(memory_manager);
    let mut dc_global_bytes = PaddedBytes::new(memory_manager);
    let mut group_sizes: Vec<usize> = Vec::new();
    let streaming_output = output_mode == 1;
    let streaming = output_mode >= 1;
    let ooo = output_mode == 2 && jxlp_counter.is_some(); // encoder container
    let start_pos = if streaming_output {
        output_processor.current_position()
    } else {
        0
    };
    let total_sections = num_toc_entries(full_dim.num_groups, dc_group_order.len(), num_passes);
    let mut global_group_codes: Vec<Option<BitWriter>> = if streaming {
        Vec::new()
    } else {
        (0..total_sections).map(|_| None).collect()
    };

    // Compute group_order_perm for all modes (centerfirst, if requested).
    let mut group_order_perm: Vec<CoeffOrder> = Vec::new();
    permute_groups(
        cparams,
        &full_dim,
        num_passes,
        frame_info.dc_level,
        &mut group_order_perm,
        None,
    )?;
    // encoder container
    // For ooo mode, also compute inv_perm (encoding_pos -> canonical_idx).
    let mut inv_perm: Vec<usize> = Vec::new();
    if ooo {
        inv_perm.resize(permutation.len(), 0);
        for j in 0..permutation.len() {
            inv_perm[permutation[j] as usize] = j;
        }
    }
    let jxlp_base = jxlp_counter.as_deref().copied().unwrap_or(0);
    let mut sections = OutOfOrderSections {
        ooo,
        inv_perm: &inv_perm,
        encoding_pos: 0,
        group_order_perm: &group_order_perm,
        total_sections,
        is_last_frame: frame_info.is_last,
        jxlp_base,
    };
    // end encoder container

    for i in 0..dc_group_order.len() {
        let dc_ix = dc_group_order[i];
        let dc_y = dc_ix / dc_group_xsize;
        let dc_x = dc_ix % dc_group_xsize;
        let y0 = dc_y * dc_group_size;
        let x0 = dc_x * dc_group_size;
        let ysize = dc_group_size.min(frame_data.ysize() - y0);
        let xsize = dc_group_size.min(frame_data.xsize() - x0);
        let group_xsize = xsize.div_ceil(group_size);
        let group_ysize = ysize.div_ceil(group_size);
        enc_state.streaming_mode = true;
        enc_state.initialize_global_state = i == 0;
        enc_state.dc_group_index = dc_ix;
        enc_state.histogram_idx = vec![i; group_xsize * group_ysize];
        let mut group_codes = Vec::new();
        // SAFETY: Caller guarantees `cms` upholds `cms_interface.h`.
        unsafe {
            compute_encoding_data(
                cparams,
                frame_info,
                metadata,
                frame_data,
                jpeg_data,
                x0,
                y0,
                xsize,
                ysize,
                cms,
                pool,
                &mut frame_header,
                &mut enc_modular,
                &mut enc_state,
                &mut group_codes,
                aux_out.as_deref_mut(),
            )
        }?;
        if !enc_state.special_frames.is_empty() {
            return Err(StatusCode::GenericError.into());
        }
        if i == 0 {
            let mut writer = BitWriter::new_in(memory_manager);
            write_frame_header(&mut frame_header, &mut writer, aux_out.as_deref_mut())?;
            write_toc_permutation(
                if streaming_output {
                    &permutation
                } else {
                    &group_order_perm
                },
                &mut writer,
                aux_out.as_deref_mut(),
            )?;
            frame_header_bytes = writer.take_bytes();
            if streaming_output {
                dc_global_bytes = std::mem::take(&mut group_codes[0]).take_bytes();
                compute_group_data_offset(
                    frame_header_bytes.len(),
                    dc_global_bytes.len(),
                    permutation.len(),
                    &mut min_dc_global_size,
                    &mut group_data_offset,
                )?;
                group_sizes.push(dc_global_bytes.len());
                output_processor.seek(start_pos + group_data_offset)?;
            } else if ooo {
                // encoder container
                write_jxlp(
                    output_processor,
                    jxlp_base,
                    /*is_last=*/ false,
                    frame_header_bytes.as_slice(),
                )?;
                let bytes = std::mem::take(&mut group_codes[0]).take_bytes();
                write_group_section(
                    bytes.as_slice(),
                    &mut group_sizes,
                    &mut sections,
                    output_processor,
                )?;
                // end encoder container
            }
        }
        if streaming {
            // OutputGroups.
            if group_codes.len() < 4 {
                return Err(StatusCode::GenericError.into());
            }
            let bytes = std::mem::take(&mut group_codes[1]).take_bytes();
            write_group_section(
                bytes.as_slice(),
                &mut group_sizes,
                &mut sections,
                output_processor,
            )?;
            for code in group_codes.iter_mut().skip(3) {
                let bytes = std::mem::take(code).take_bytes();
                write_group_section(
                    bytes.as_slice(),
                    &mut group_sizes,
                    &mut sections,
                    output_processor,
                )?;
            }
        } else {
            if group_codes.len() < 4 {
                return Err(StatusCode::GenericError.into());
            }
            if i == 0 {
                group_codes[0].shrink()?;
                global_group_codes[0] = Some(std::mem::take(&mut group_codes[0]));
            }
            group_codes[1].shrink()?;
            global_group_codes[1 + i] = Some(std::mem::take(&mut group_codes[1]));
            for j in 3..group_codes.len() {
                let mut patch_dim = FrameDimensions::default();
                patch_dim.set(
                    xsize,
                    ysize,
                    frame_header.group_size_shift as usize,
                    0,
                    0,
                    frame_header.encoding == FrameEncoding::MODULAR,
                    1,
                );
                let global_ac_idx =
                    enc_modular.compute_streaming_absolute_ac_group_id(i, j - 3, &patch_dim);
                group_codes[j].shrink()?;
                global_group_codes[2 + dc_group_order.len() + global_ac_idx] =
                    Some(std::mem::take(&mut group_codes[j]));
            }
        }
    }
    if frame_header.encoding == FrameEncoding::VAR_DCT {
        let mut writer = output_ac_global(&mut enc_state, &full_dim, aux_out.as_deref_mut())?;
        writer.shrink()?;
        if streaming {
            let bytes = writer.take_bytes();
            write_group_section(
                bytes.as_slice(),
                &mut group_sizes,
                &mut sections,
                output_processor,
            )?;
        } else {
            global_group_codes[1 + dc_group_order.len()] = Some(writer);
        }
    } else if streaming {
        // encoder lossless streaming: a Modular frame's AC global section is
        // empty.
        write_group_section(&[], &mut group_sizes, &mut sections, output_processor)?;
    } else {
        global_group_codes[1 + dc_group_order.len()] = Some(BitWriter::new_in(memory_manager));
    }
    if streaming_output {
        if group_sizes.len() != permutation.len() {
            return Err(StatusCode::GenericError.into());
        }
        let end_pos = output_processor.current_position();
        output_processor.seek(start_pos)?;
        let padding_size = compute_dc_global_padding(
            &group_sizes,
            frame_header_bytes.len(),
            group_data_offset,
            min_dc_global_size,
        );
        group_sizes[0] += padding_size;
        let mut toc_writer = BitWriter::new_in(memory_manager);
        write_toc_sizes(&group_sizes, &mut toc_writer, aux_out)?;
        let toc_bytes = toc_writer.take_bytes();
        let padding_bytes = vec![0u8; padding_size];
        append_data(output_processor, frame_header_bytes.as_slice())?;
        append_data(output_processor, toc_bytes.as_slice())?;
        append_data(output_processor, dc_global_bytes.as_slice())?;
        append_data(output_processor, &padding_bytes)?;
        if output_processor.current_position() != start_pos + group_data_offset {
            return Err(StatusCode::GenericError.into());
        }
        output_processor.seek(end_pos)?;
    } else if ooo {
        // encoder container
        // Write TOC (in codestream order) as jxlp[jxlp_base+1]; counter +1
        // means the decoder processes it before the group sections (counters
        // >= +2).
        if group_sizes.len() != permutation.len() {
            return Err(StatusCode::GenericError.into());
        }
        let mut codestream_sizes = vec![0usize; permutation.len()];
        for canonical_idx in 0..permutation.len() {
            let cs_pos = if group_order_perm.is_empty() {
                canonical_idx
            } else {
                group_order_perm[canonical_idx] as usize
            };
            codestream_sizes[cs_pos] = group_sizes[permutation[canonical_idx] as usize];
        }
        let mut toc_writer = BitWriter::new_in(memory_manager);
        write_toc_sizes(&codestream_sizes, &mut toc_writer, aux_out)?;
        let toc_bytes = toc_writer.take_bytes();
        write_jxlp(
            output_processor,
            jxlp_base.wrapping_add(1),
            /*is_last=*/ false,
            toc_bytes.as_slice(),
        )?;
        if let Some(jxlp_counter) = jxlp_counter {
            *jxlp_counter = jxlp_base
                .wrapping_add(total_sections as u32)
                .wrapping_add(2);
        }
        // end encoder container
    } else {
        let mut codes = Vec::with_capacity(global_group_codes.len());
        for g in global_group_codes {
            let g = g.ok_or(StatusCode::GenericError)?;
            group_sizes.push(g.bits_written() / 8);
            codes.push(g);
        }
        if group_sizes.len() != permutation.len() {
            return Err(StatusCode::GenericError.into());
        }
        if !group_order_perm.is_empty() {
            let mut reordered: Vec<Option<BitWriter>> =
                (0..group_order_perm.len()).map(|_| None).collect();
            let mut reordered_sizes = vec![0usize; group_sizes.len()];
            for (i, (code, size)) in codes.into_iter().zip(group_sizes).enumerate() {
                let dst = group_order_perm[i] as usize;
                reordered[dst] = Some(code);
                reordered_sizes[dst] = size;
            }
            codes = reordered
                .into_iter()
                .map(|g| g.ok_or(StatusCode::GenericError))
                .collect::<Result<Vec<_>, _>>()?;
            group_sizes = reordered_sizes;
        }
        let mut combined = BitWriter::new_in(memory_manager);
        write_frame_header(&mut frame_header, &mut combined, aux_out.as_deref_mut())?;
        write_toc_permutation(&group_order_perm, &mut combined, aux_out.as_deref_mut())?;
        write_toc_sizes(&group_sizes, &mut combined, aux_out)?;
        append_data(output_processor, combined.take_bytes().as_slice())?;
        for g in codes {
            append_data(output_processor, g.take_bytes().as_slice())?;
        }
    }
    Ok(())
}

/// CanDoStreamingEncoding.
#[allow(
    clippy::needless_bool,
    reason = "Keep the source's early-return shape."
)]
pub fn can_do_streaming_encoding(
    cparams: &CompressParams<'_>,
    frame_info: &FrameInfo,
    metadata: &CodecMetadata,
    frame_data: &JxlEncoderChunkedFrameAdapter<'_>,
) -> bool {
    if cparams.buffering == -1 {
        if cparams.speed_tier < SpeedTier::Tortoise {
            return false;
        }
        if cparams.speed_tier < SpeedTier::Squirrel && cparams.butteraugli_distance > 0.5 {
            return false;
        }
        if cparams.speed_tier == SpeedTier::Squirrel && cparams.butteraugli_distance >= 3.0 {
            return false;
        }
    }
    if cparams.buffering == 0 {
        return false;
    }
    if cparams.buffering == 1 && frame_data.xsize() <= 2048 && frame_data.ysize() <= 2048 {
        return false;
    }
    // Random heuristic: disable streaming for frames with less than 8 groups.
    if num_groups_for_frame(frame_data.xsize(), frame_data.ysize(), cparams) <= 8 {
        return false;
    }
    if frame_data.is_jpeg() {
        return false;
    }
    if cparams.noise == Override::ON || cparams.patches == Override::ON {
        return false;
    }
    if cparams.progressive_dc != 0 || frame_info.dc_level != 0 {
        return false;
    }
    if cparams.custom_progressive_mode.is_some()
        || cparams.qprogressive_mode == Override::ON
        || cparams.progressive_mode == Override::ON
    {
        return false;
    }
    if cparams.resampling != 1 || cparams.ec_resampling != 1 {
        return false;
    }
    if cparams.lossy_palette {
        return false;
    }
    if cparams.max_error_mode {
        return false;
    }
    // Progressive lossless uses Local MA trees, but requires a full
    // buffer to compress well, so no special check.
    if (!cparams.modular_part_is_lossless() || cparams.responsive > 0)
        && (metadata.m.num_extra_channels > 0 || cparams.modular_mode)
    {
        return false;
    }
    let ok_color_transform = if cparams.modular_mode {
        ColorTransform::NONE
    } else {
        ColorTransform::XYB
    };
    if cparams.color_transform != ok_color_transform {
        return false;
    }
    true
}

/// TectonicPlateSettingsLessPalette from lib/jxl/enc_frame.cc.
fn tectonic_plate_settings_less_palette<'c>(
    cparams_orig: &CompressParams<'c>,
) -> Vec<CompressParams<'c>> {
    let mut all_params = Vec::with_capacity(24);
    let mut cparams_attempt = cparams_orig.clone();
    cparams_attempt.speed_tier = SpeedTier::Glacier;

    cparams_attempt.options.max_properties = 4;
    cparams_attempt.options.nb_repeats = 1.0;
    cparams_attempt.modular_group_size_shift = 0;
    cparams_attempt.channel_colors_percent = 0.0;
    cparams_attempt.options.predictor = Predictor::VARIABLE;
    cparams_attempt.channel_colors_pre_transform_percent = 95.0;
    cparams_attempt.palette_colors = 1024;
    cparams_attempt.options.wp_tree_mode = TreeMode::Default;
    cparams_attempt.patches = Override::DEFAULT;
    all_params.push(cparams_attempt.clone());
    cparams_attempt.channel_colors_percent = 80.0;
    cparams_attempt.modular_group_size_shift = 1;
    cparams_attempt.palette_colors = 0;
    cparams_attempt.channel_colors_pre_transform_percent = 0.0;
    all_params.push(cparams_attempt.clone());
    cparams_attempt.channel_colors_pre_transform_percent = 95.0;
    cparams_attempt.modular_group_size_shift = 2;
    all_params.push(cparams_attempt.clone());
    cparams_attempt.modular_group_size_shift = 3;
    cparams_attempt.patches = Override::OFF;
    cparams_attempt.options.wp_tree_mode = TreeMode::NoWP;
    all_params.push(cparams_attempt.clone());
    cparams_attempt.palette_colors = 1024;
    cparams_attempt.options.wp_tree_mode = TreeMode::Default;
    all_params.push(cparams_attempt.clone());
    cparams_attempt.patches = Override::DEFAULT;
    cparams_attempt.options.wp_tree_mode = TreeMode::NoWP;
    all_params.push(cparams_attempt.clone());
    cparams_attempt.options.wp_tree_mode = TreeMode::Default;
    cparams_attempt.channel_colors_pre_transform_percent = 0.0;
    all_params.push(cparams_attempt.clone());
    cparams_attempt.channel_colors_pre_transform_percent = 95.0;
    cparams_attempt.options.nb_repeats = 0.9;
    cparams_attempt.modular_group_size_shift = 2;
    all_params.push(cparams_attempt.clone());
    cparams_attempt.modular_group_size_shift = 3;
    cparams_attempt.palette_colors = 0;
    cparams_attempt.options.wp_tree_mode = TreeMode::NoWP;
    all_params.push(cparams_attempt.clone());
    cparams_attempt.options.wp_tree_mode = TreeMode::Default;
    cparams_attempt.channel_colors_pre_transform_percent = 0.0;
    all_params.push(cparams_attempt.clone());
    cparams_attempt.palette_colors = 1024;
    cparams_attempt.options.nb_repeats = 0.95;
    cparams_attempt.modular_group_size_shift = 1;
    cparams_attempt.channel_colors_percent = 0.0;
    all_params.push(cparams_attempt.clone());
    cparams_attempt.modular_group_size_shift = 2;
    cparams_attempt.palette_colors = 0;
    all_params.push(cparams_attempt.clone());
    cparams_attempt.channel_colors_percent = 80.0;
    cparams_attempt.options.wp_tree_mode = TreeMode::NoWP;
    all_params.push(cparams_attempt.clone());
    cparams_attempt.palette_colors = 1024;
    cparams_attempt.channel_colors_pre_transform_percent = 95.0;
    cparams_attempt.options.wp_tree_mode = TreeMode::Default;
    cparams_attempt.modular_group_size_shift = 3;
    all_params.push(cparams_attempt.clone());
    cparams_attempt.palette_colors = 0;
    cparams_attempt.patches = Override::OFF;
    all_params.push(cparams_attempt.clone());
    cparams_attempt.patches = Override::DEFAULT;
    cparams_attempt.options.wp_tree_mode = TreeMode::NoWP;
    all_params.push(cparams_attempt.clone());
    cparams_attempt.palette_colors = 1024;
    cparams_attempt.patches = Override::OFF;
    all_params.push(cparams_attempt.clone());
    cparams_attempt.options.nb_repeats = 0.5;
    cparams_attempt.patches = Override::DEFAULT;
    cparams_attempt.options.wp_tree_mode = TreeMode::Default;
    all_params.push(cparams_attempt.clone());
    cparams_attempt.options.predictor = Predictor::ZERO;
    cparams_attempt.options.nb_repeats = 0.0;
    cparams_attempt.channel_colors_percent = 0.0;
    cparams_attempt.channel_colors_pre_transform_percent = 0.0;
    cparams_attempt.patches = Override::OFF;
    all_params.push(cparams_attempt.clone());
    cparams_attempt.channel_colors_percent = 80.0;
    cparams_attempt.channel_colors_pre_transform_percent = 95.0;
    cparams_attempt.options.nb_repeats = 1.0;
    cparams_attempt.palette_colors = 0;
    all_params.push(cparams_attempt.clone());
    cparams_attempt.patches = Override::DEFAULT;
    cparams_attempt.options.predictor = Predictor::BEST;
    all_params.push(cparams_attempt.clone());
    cparams_attempt.options.nb_repeats = 0.9;
    cparams_attempt.patches = Override::OFF;
    all_params.push(cparams_attempt.clone());
    cparams_attempt.palette_colors = 1024;
    cparams_attempt.patches = Override::DEFAULT;
    cparams_attempt.options.predictor = Predictor::WEIGHTED;
    cparams_attempt.options.nb_repeats = 1.0;
    all_params.push(cparams_attempt.clone());
    cparams_attempt.options.nb_repeats = 0.95;
    cparams_attempt.modular_group_size_shift = 2;
    cparams_attempt.palette_colors = 0;
    cparams_attempt.channel_colors_pre_transform_percent = 0.0;
    all_params.push(cparams_attempt);
    all_params
}

/// TectonicPlateSettingsMorePalette from lib/jxl/enc_frame.cc.
fn tectonic_plate_settings_more_palette<'c>(
    cparams_orig: &CompressParams<'c>,
) -> Vec<CompressParams<'c>> {
    let mut all_params = Vec::with_capacity(20);
    let mut cparams_attempt = cparams_orig.clone();
    cparams_attempt.speed_tier = SpeedTier::Glacier;

    cparams_attempt.options.max_properties = 4;
    cparams_attempt.options.nb_repeats = 1.0;
    cparams_attempt.modular_group_size_shift = 0;
    cparams_attempt.palette_colors = 70000;
    cparams_attempt.options.predictor = Predictor::VARIABLE;
    cparams_attempt.channel_colors_percent = 80.0;
    cparams_attempt.channel_colors_pre_transform_percent = 95.0;
    cparams_attempt.options.wp_tree_mode = TreeMode::Default;
    cparams_attempt.patches = Override::DEFAULT;
    all_params.push(cparams_attempt.clone());
    cparams_attempt.modular_group_size_shift = 2;
    cparams_attempt.channel_colors_percent = 0.0;
    cparams_attempt.patches = Override::OFF;
    cparams_attempt.options.wp_tree_mode = TreeMode::NoWP;
    all_params.push(cparams_attempt.clone());
    cparams_attempt.channel_colors_percent = 80.0;
    cparams_attempt.options.wp_tree_mode = TreeMode::Default;
    cparams_attempt.modular_group_size_shift = 3;
    all_params.push(cparams_attempt.clone());
    cparams_attempt.options.nb_repeats = 0.9;
    all_params.push(cparams_attempt.clone());
    cparams_attempt.patches = Override::DEFAULT;
    cparams_attempt.options.nb_repeats = 0.95;
    cparams_attempt.modular_group_size_shift = 0;
    all_params.push(cparams_attempt.clone());
    cparams_attempt.modular_group_size_shift = 3;
    all_params.push(cparams_attempt.clone());
    cparams_attempt.patches = Override::OFF;
    cparams_attempt.options.wp_tree_mode = TreeMode::NoWP;
    all_params.push(cparams_attempt.clone());
    cparams_attempt.options.nb_repeats = 0.5;
    all_params.push(cparams_attempt.clone());
    cparams_attempt.options.wp_tree_mode = TreeMode::Default;
    cparams_attempt.options.predictor = Predictor::ZERO;
    cparams_attempt.options.nb_repeats = 0.0;
    all_params.push(cparams_attempt.clone());
    cparams_attempt.patches = Override::DEFAULT;
    cparams_attempt.channel_colors_pre_transform_percent = 0.0;
    all_params.push(cparams_attempt.clone());
    cparams_attempt.options.nb_repeats = 0.01;
    cparams_attempt.palette_colors = 0;
    cparams_attempt.patches = Override::OFF;
    cparams_attempt.options.wp_tree_mode = TreeMode::NoWP;
    all_params.push(cparams_attempt.clone());
    cparams_attempt.channel_colors_pre_transform_percent = 95.0;
    cparams_attempt.options.wp_tree_mode = TreeMode::Default;
    cparams_attempt.palette_colors = 70000;
    all_params.push(cparams_attempt.clone());
    cparams_attempt.options.nb_repeats = 1.0;
    cparams_attempt.modular_group_size_shift = 0;
    cparams_attempt.channel_colors_percent = 0.0;
    cparams_attempt.channel_colors_pre_transform_percent = 0.0;
    cparams_attempt.options.wp_tree_mode = TreeMode::NoWP;
    all_params.push(cparams_attempt.clone());
    cparams_attempt.channel_colors_pre_transform_percent = 95.0;
    cparams_attempt.modular_group_size_shift = 1;
    all_params.push(cparams_attempt.clone());
    cparams_attempt.modular_group_size_shift = 2;
    all_params.push(cparams_attempt.clone());
    cparams_attempt.channel_colors_percent = 80.0;
    cparams_attempt.options.wp_tree_mode = TreeMode::Default;
    cparams_attempt.modular_group_size_shift = 3;
    all_params.push(cparams_attempt.clone());
    cparams_attempt.options.nb_repeats = 0.5;
    cparams_attempt.modular_group_size_shift = 1;
    cparams_attempt.channel_colors_percent = 0.0;
    cparams_attempt.options.wp_tree_mode = TreeMode::NoWP;
    all_params.push(cparams_attempt.clone());
    cparams_attempt.options.wp_tree_mode = TreeMode::Default;
    cparams_attempt.modular_group_size_shift = 2;
    all_params.push(cparams_attempt.clone());
    cparams_attempt.channel_colors_percent = 80.0;
    cparams_attempt.modular_group_size_shift = 3;
    cparams_attempt.options.wp_tree_mode = TreeMode::NoWP;
    all_params.push(cparams_attempt.clone());
    cparams_attempt.options.wp_tree_mode = TreeMode::Default;
    cparams_attempt.options.predictor = Predictor::SELECT;
    cparams_attempt.options.nb_repeats = 1.0;
    all_params.push(cparams_attempt);
    all_params
}

/// EncodeFrame for the buffer-backed input adapter: the setting resolution,
/// then the streaming or one-shot path.
///
/// # Safety
/// `cms` callbacks and opaque pointers must satisfy `cms_interface.h` for the
/// duration of this call.
#[expect(
    clippy::too_many_arguments,
    reason = "Preserve the source's EncodeFrame parameters"
)]
pub unsafe fn encode_frame<'m>(
    memory_manager: MemoryManagerPtr,
    cparams_orig: &CompressParams<'m>,
    frame_info: &FrameInfo,
    metadata: &'m CodecMetadata,
    frame_data: &JxlEncoderChunkedFrameAdapter<'_>,
    cms: &JxlCmsInterface,
    pool: Option<&ThreadPool>,
    output_processor: &mut JxlEncoderOutputProcessorWrapper,
    mut aux_out: Option<&mut AuxOut>,
    jxlp_counter: Option<&mut u32>, // encoder container
) -> FrameResult {
    let mut cparams = cparams_orig.clone();
    if cparams.speed_tier == SpeedTier::TectonicPlate && !cparams.is_lossless() {
        cparams.speed_tier = SpeedTier::Glacier;
    }
    // Lightning mode is handled externally, so switch to Thunder mode to
    // handle potentially weird cases.
    if cparams.speed_tier == SpeedTier::Lightning {
        cparams.speed_tier = SpeedTier::Thunder;
    }
    if cparams.speed_tier == SpeedTier::TectonicPlate {
        // Test palette performance to inform later trials.
        let mut all_params = Vec::with_capacity(2);
        let mut cparams_attempt = cparams.clone();
        cparams_attempt.speed_tier = SpeedTier::Glacier;

        cparams_attempt.options.max_properties = 4;
        cparams_attempt.options.nb_repeats = 1.0;
        cparams_attempt.modular_group_size_shift = 3;
        cparams_attempt.palette_colors = 0;
        cparams_attempt.options.predictor = Predictor::VARIABLE;
        cparams_attempt.channel_colors_percent = 80.0;
        cparams_attempt.channel_colors_pre_transform_percent = 95.0;
        cparams_attempt.options.wp_tree_mode = TreeMode::Default;
        cparams_attempt.patches = Override::DEFAULT;
        all_params.push(cparams_attempt.clone());
        cparams_attempt.options.predictor = Predictor::ZERO;
        cparams_attempt.options.nb_repeats = 0.01;
        cparams_attempt.palette_colors = 70000;
        cparams_attempt.patches = Override::OFF;
        cparams_attempt.options.wp_tree_mode = TreeMode::NoWP;
        all_params.push(cparams_attempt);

        let run_trials = |trials: &[CompressParams<'m>],
                          aux_out: Option<&mut AuxOut>|
         -> FrameResult<Vec<usize>> {
            let mut sizes = vec![0usize; trials.len()];
            let mut trial_err: Option<EncodeFrameError> = None;
            let mut state = (&mut sizes, &mut trial_err, aux_out);
            let process_variant = |state: &mut (
                &mut Vec<usize>,
                &mut Option<EncodeFrameError>,
                Option<&mut AuxOut>,
            ),
                                   task: u32,
                                   _thread: usize|
             -> Status {
                let mut local_output = JxlEncoderOutputProcessorWrapper::new_in(memory_manager);
                // SAFETY: Caller guarantees `cms` upholds `cms_interface.h`.
                match unsafe {
                    encode_frame(
                        memory_manager,
                        &trials[task as usize],
                        frame_info,
                        metadata,
                        frame_data,
                        cms,
                        None,
                        &mut local_output,
                        state.2.as_deref_mut(),
                        None,
                    )
                } {
                    Ok(()) => {
                        state.0[task as usize] = local_output.current_position();
                        Ok(())
                    }
                    Err(err) => {
                        *state.1 = Some(err);
                        Err(StatusCode::GenericError)
                    }
                }
            };
            // SAFETY: Tasks run exclusively via `run_on_pool_exclusive_no_init`,
            // reading shared borrows of `trials`, `frame_info`, `metadata`,
            // `frame_data`, and `cms` until this call returns.
            let status = unsafe {
                run_on_pool_exclusive_no_init(
                    pool,
                    0,
                    trials.len() as u32,
                    &mut state,
                    process_variant,
                )
            };
            if let Some(err) = trial_err {
                return Err(err);
            }
            status?;
            Ok(sizes)
        };

        let size_test = run_trials(&all_params, aux_out.as_deref_mut())?;
        let all_params_test = all_params;
        let mut best_idx_test = 0usize;

        let all_params = if size_test[0] <= size_test[1] {
            tectonic_plate_settings_less_palette(&cparams)
        } else {
            best_idx_test = 1;
            tectonic_plate_settings_more_palette(&cparams)
        };

        let size = run_trials(&all_params, aux_out.as_deref_mut())?;

        let mut best_idx = 0usize;
        for i in 1..all_params.len() {
            if size[best_idx] > size[i] {
                best_idx = i;
            }
        }
        if size[best_idx] < size_test[best_idx_test] {
            cparams = all_params[best_idx].clone();
        } else {
            cparams = all_params_test[best_idx_test].clone();
        }
    }

    params_post_init(&mut cparams)?;

    if cparams.butteraugli_distance < 0.0 {
        return Err(StatusCode::GenericError.into());
    }

    if cparams.progressive_dc < 0 {
        if cparams.progressive_dc != -1 {
            return Err(StatusCode::GenericError.into());
        }
        cparams.progressive_dc = 0;
    }
    if cparams.ec_resampling < cparams.resampling {
        cparams.ec_resampling = cparams.resampling;
    }
    if cparams.resampling > 1 || frame_info.is_preview || metadata.m.num_extra_channels > 0 {
        cparams.progressive_dc = 0;
    }

    if frame_info.dc_level + cparams.progressive_dc as usize > 4 {
        return Err(StatusCode::GenericError.into());
    }

    if !cparams.modular_mode && cparams.butteraugli_distance < MIN_BUTTERAUGLI_DISTANCE {
        return Err(StatusCode::GenericError.into());
    }

    if frame_data.is_jpeg() {
        cparams.gaborish = Override::OFF;
        cparams.epf = 0;
        cparams.modular_mode = false;
    }

    if frame_data.xsize() == 0 || frame_data.ysize() == 0 {
        return Err(StatusCode::GenericError.into());
    }

    // Assert that this metadata is correctly set up for the compression
    // params.
    if metadata.m.xyb_encoded != (cparams.color_transform == ColorTransform::XYB) {
        return Err(StatusCode::GenericError.into());
    }

    if frame_data.is_jpeg() && cparams.color_transform == ColorTransform::XYB {
        return Err(StatusCode::GenericError.into());
    }

    let streaming = can_do_streaming_encoding(&cparams, frame_info, metadata, frame_data);
    if !admitted_frame_profile(&cparams, frame_info, metadata, frame_data) {
        return admission(if streaming {
            FrameAdmission::StreamingFrame
        } else {
            FrameAdmission::FrameProfile
        });
    }
    if streaming {
        // SAFETY: Caller guarantees `cms` upholds `cms_interface.h`.
        return unsafe {
            encode_frame_streaming(
                memory_manager,
                &cparams,
                frame_info,
                metadata,
                frame_data,
                cms,
                pool,
                output_processor,
                aux_out,
                jxlp_counter,
            )
        };
    }
    // encoder container
    if cparams.output_mode == 2 && jxlp_counter.is_some() {
        // Leave a 12-byte gap for the jxlp box header; encode.cc fills it in.
        output_processor.seek(output_processor.current_position() + 12)?;
    }
    // end encoder container
    // SAFETY: Caller guarantees `cms` upholds `cms_interface.h`.
    unsafe {
        encode_frame_one_shot(
            memory_manager,
            &cparams,
            frame_info,
            metadata,
            frame_data,
            cms,
            pool,
            output_processor,
            aux_out,
        )
    }
}

/// EncodeFrame (ImageBundle overload) from lib/jxl/enc_frame.cc, used by
/// `RoundtripPatchFrame` to encode patch reference frames.
///
/// # Safety
/// `cms` callbacks and opaque pointers must satisfy `cms_interface.h` for the
/// duration of this call.
#[expect(
    clippy::too_many_arguments,
    reason = "Preserve the source's EncodeFrame(ImageBundle) parameters"
)]
pub unsafe fn encode_frame_image_bundle<'m>(
    cparams_orig: &CompressParams<'m>,
    frame_info: &FrameInfo,
    metadata: &'m CodecMetadata,
    ib: &mut ImageBundle<'_>,
    cms: &JxlCmsInterface,
    pool: Option<&ThreadPool>,
    writer: &mut BitWriter,
    aux_out: Option<&mut AuxOut>,
) -> FrameResult {
    let xsize = ib.xsize();
    let ysize = ib.ysize();
    let num_ec = ib.extra_channels().len();
    let mut color = Vec::new();
    let mut frame_data = JxlEncoderChunkedFrameAdapter::new(xsize, ysize, num_ec);
    let color_format = if let Some(jpeg_data) = ib.jpeg_data.take() {
        frame_data.set_jpeg_data(jpeg_data);
        None
    } else {
        let num_channels: u32 = if ib.c_current().is_gray() && frame_info.ib_needs_color_transform {
            1
        } else {
            3
        };
        let stride = xsize * num_channels as usize * 4;
        let color_len = ysize * stride;
        color.resize(color_len, 0u8);
        convert_float_to_buffer(
            ib,
            32,
            num_channels as usize,
            JxlEndianness::NATIVE,
            stride,
            &mut color,
            color_len,
            Orientation::IDENTITY,
            false,
        )?;
        Some(JxlPixelFormat {
            num_channels,
            data_type: JxlDataType::FLOAT,
            endianness: JxlEndianness::NATIVE,
            align: 0,
        })
    };
    if let Some(color_format) = color_format
        && !frame_data.set_from_buffer(0, Some(&color), color.len(), color_format)
    {
        return Err(StatusCode::GenericError.into());
    }
    let mut ec_buffers: Vec<Vec<u8>> = Vec::with_capacity(num_ec);
    let ec_stride = xsize * 4;
    let ec_len = ysize * ec_stride;
    for ec in 0..num_ec {
        let mut ec_data = vec![0u8; ec_len];
        let channel = &ib.extra_channels()[ec];
        convert_float_channels_to_buffer(
            &[Some(channel)],
            32,
            JxlEndianness::NATIVE,
            ec_stride,
            &mut ec_data,
            ec_len,
            Orientation::IDENTITY,
        )?;
        ec_buffers.push(ec_data);
    }
    let ec_format = JxlPixelFormat {
        num_channels: 1,
        data_type: JxlDataType::FLOAT,
        endianness: JxlEndianness::NATIVE,
        align: 0,
    };
    for (ec, ec_data) in ec_buffers.iter().enumerate() {
        if !frame_data.set_from_buffer(1 + ec, Some(ec_data), ec_data.len(), ec_format) {
            return Err(StatusCode::GenericError.into());
        }
    }

    let mut fi = frame_info.clone();
    fi.origin = ib.origin;
    fi.blend = ib.blend;
    fi.blendmode = ib.blendmode;
    fi.duration = ib.duration;
    fi.timecode = ib.timecode;
    fi.name = ib.name.clone();

    let memory_manager = ib.memory_manager();
    let mut output_processor = JxlEncoderOutputProcessorWrapper::new_in(memory_manager);
    // SAFETY: Caller guarantees `cms` upholds `cms_interface.h`.
    unsafe {
        encode_frame(
            memory_manager,
            cparams_orig,
            &fi,
            metadata,
            &frame_data,
            cms,
            pool,
            &mut output_processor,
            aux_out,
            None,
        )
    }?;
    output_processor.set_finalized_position()?;
    let mut output = Vec::new();
    output_processor.copy_output(&mut output)?;
    writer.append_byte_aligned(&output)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ar_boundary_fills_sharpness_below_dynamic_ar() {
        let metadata = CodecMetadata::default();
        let header = FrameHeader::new(Some(&metadata));
        let mut state = PassesEncoderState::new();
        state.cparams.butteraugli_distance = 0.4;
        state.shared.epf_sharpness = Plane::create(3, 2).unwrap();
        let orig = Image3F::default();
        assert_eq!(
            compute_ar_heuristics_entry(&header, &mut state, &orig, Rect::new(0, 0, 0, 0), None),
            Ok(())
        );
        assert!((0..2).all(|y| state.shared.epf_sharpness.row(y)[..3] == [4, 4, 4]));
    }
}
