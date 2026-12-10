// Copyright (c) the JPEG XL Project Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license in LICENSE.

//! PassesEncoderState storage and constructor from lib/jxl/enc_cache.h, and
//! ComputeACMetadata and InitializePassesEncoder (including the recursive
//! progressive-DC branch through EncodeFrame + DecodeFrame) from enc_cache.cc.
//! `std::pow(1.25f, scale - 2.0f)` is the host powf.
use super::base::data_parallel::{ThreadPool, run_on_pool_exclusive_no_init};
use super::base::float::max_f32;
use super::base::override_option::Override;
use super::base::rect::Rect;
use super::base::status::{Status, StatusCode};
use super::cms::jxl_cms::get_default_cms;
use super::cms_interface::JxlCmsInterface;
use super::color_encoding_internal::ColorEncoding;
use super::common::SpeedTier;
use super::compressed_dc::adaptive_dc_smoothing_in;
use super::dct_util::{AcImage, AcType};
use super::dec_frame::SequenceDecoder;
use super::enc_ans::{EntropyEncodingData, Token};
use super::enc_aux_out::{AuxOut, LayerType};
use super::enc_bit_writer::BitWriter;
use super::enc_frame::FrameInfo;
use super::enc_frame_vardct::{FrameResult, encode_frame_image_bundle};
use super::enc_group::compute_coefficients;
use super::enc_modular::ModularFrameEncoder;
use super::enc_params::{CompressParams, MIN_BUTTERAUGLI_DISTANCE};
use super::enc_progressive_split::ProgressiveSplitter;
use super::enc_quant_weights::dequant_matrices_scale_dc_in;
use super::frame_dimensions::GROUP_DIM;
use super::frame_header::{
    FLAG_SKIP_ADAPTIVE_DC_SMOOTHING, FLAG_USE_DC_FRAME, FrameHeader, FrameType,
};
use super::image::Image3;
use super::image::Plane;
use super::image_bundle::ImageBundle;
use super::image_ops::{copy_image3_to, zero_fill_image};
use super::memory_manager_internal::MemoryManagerPtr;
use super::passes_state::{DcSource, PassesSharedState};
#[derive(Default)]
pub struct PassData {
    pub ac_tokens: Vec<Vec<Token>>,
    pub context_map: Vec<u8>,
    pub codes: EntropyEncodingData,
}
pub struct PassesEncoderState<'a> {
    pub shared: PassesSharedState<'a>,
    pub streaming_mode: bool,
    pub initialize_global_state: bool,
    pub dc_group_index: usize,
    pub coeffs: Vec<Option<Box<AcImage>>>,
    pub special_frames: Vec<Option<Box<BitWriter>>>,
    pub progressive_splitter: ProgressiveSplitter,
    pub cparams: CompressParams<'a>,
    pub passes: Vec<PassData>,
    pub histogram_idx: Vec<usize>,
    pub used_acs: u32,
    pub used_orders: Vec<u32>,
    pub x_qm_multiplier: f32,
    pub b_qm_multiplier: f32,
    pub initial_quant_masking1x1: Plane<f32>,
}
impl Drop for PassesEncoderState<'_> {
    /// Matches C++ `PassesEncoderState`'s implicit destructor (reverse member
    /// order and libc++ `std::vector` last-to-first destruction) for all
    /// memory-manager-backed owners before `self.shared` drops.
    fn drop(&mut self) {
        drop(std::mem::take(&mut self.initial_quant_masking1x1));
        super::base::libcpp_vector::clear(&mut self.special_frames);
        super::base::libcpp_vector::clear(&mut self.coeffs);
    }
}
impl Default for PassesEncoderState<'_> {
    fn default() -> Self {
        Self::new()
    }
}
impl<'a> PassesEncoderState<'a> {
    pub fn new() -> Self {
        Self::new_in(MemoryManagerPtr::NATIVE)
    }
    pub fn new_in(memory_manager: MemoryManagerPtr) -> Self {
        Self {
            shared: PassesSharedState::new_in(memory_manager),
            streaming_mode: false,
            initialize_global_state: true,
            dc_group_index: 0,
            coeffs: Vec::new(),
            special_frames: Vec::new(),
            progressive_splitter: ProgressiveSplitter::default(),
            cparams: CompressParams::default(),
            passes: Vec::new(),
            histogram_idx: Vec::new(),
            used_acs: 0,
            used_orders: Vec::new(),
            x_qm_multiplier: 1.0,
            b_qm_multiplier: 1.0,
            initial_quant_masking1x1: Plane::default(),
        }
    }
    pub fn have_memory_manager(&self) -> bool {
        self.shared.have_memory_manager()
    }
}

/// The encoder state and the modular frame encoder of one DC group task.
type DcGroupState<'s, 'e, 'm> = (
    &'s mut PassesEncoderState<'e>,
    &'s mut ModularFrameEncoder<'m>,
);

/// ComputeACMetadata from enc_cache.cc. The DC groups run through RunOnPool:
/// in index order without a runner, serialized under one (port ADR 0003,
/// "Encoder schedules under a runner").
pub fn compute_ac_metadata(
    pool: Option<&ThreadPool>,
    enc_state: &mut PassesEncoderState<'_>,
    modular_frame_encoder: &mut ModularFrameEncoder<'_>,
) -> Status {
    let num_dc_groups = enc_state.shared.frame_dim.num_dc_groups;
    let compute_ac_meta =
        |state: &mut DcGroupState<'_, '_, '_>, group_index: u32, _thread: usize| -> Status {
            let enc_state = &mut *state.0;
            let modular_frame_encoder = &mut *state.1;
            let group_index = group_index as usize;
            let r = enc_state.shared.frame_dim.dc_group_rect(group_index);
            let mut modular_group_index = group_index;
            if enc_state.streaming_mode {
                if group_index != 0 {
                    return Err(StatusCode::GenericError);
                }
                modular_group_index = enc_state.dc_group_index;
            }
            modular_frame_encoder.add_ac_metadata(r, modular_group_index, false, enc_state)
        };
    let mut state: DcGroupState<'_, '_, '_> = (enc_state, modular_frame_encoder);
    // SAFETY: The tasks use only the exclusively borrowed encoder state and
    // modular frame encoder; neither holds a thread-affine value, and nothing
    // else uses them until the call returns.
    unsafe {
        run_on_pool_exclusive_no_init(pool, 0, num_dc_groups as u32, &mut state, compute_ac_meta)
    }
}

fn speed_tier_from_i32(tier: i32) -> SpeedTier {
    match tier {
        -1 => SpeedTier::TectonicPlate,
        0 => SpeedTier::Glacier,
        1 => SpeedTier::Tortoise,
        2 => SpeedTier::Kitten,
        3 => SpeedTier::Squirrel,
        4 => SpeedTier::Wombat,
        5 => SpeedTier::Hare,
        6 => SpeedTier::Cheetah,
        7 => SpeedTier::Falcon,
        8 => SpeedTier::Thunder,
        _ => SpeedTier::Lightning,
    }
}

/// InitializePassesEncoder from enc_cache.cc using the default CMS. Callers
/// that supply a custom CMS call [`initialize_passes_encoder_with_cms`].
pub fn initialize_passes_encoder<'m>(
    frame_header: &FrameHeader<'_>,
    opsin: &Image3<f32>,
    rect: Rect,
    pool: Option<&ThreadPool>,
    enc_state: &mut PassesEncoderState<'m>,
    modular_frame_encoder: &mut ModularFrameEncoder<'_>,
) -> Status {
    // SAFETY: The translated default CMS is a static interface obeying `cms_interface.h`.
    unsafe {
        initialize_passes_encoder_with_cms(
            frame_header,
            opsin,
            rect,
            get_default_cms(),
            pool,
            enc_state,
            modular_frame_encoder,
            None,
        )
    }
}

/// InitializePassesEncoder from enc_cache.cc, including the recursive
/// progressive-DC branch (`FLAG_USE_DC_FRAME`) through `EncodeFrame` and
/// `DecodeFrame`. Its schedules run through RunOnPool: in index order without
/// a runner, serialized under one.
///
/// # Safety
/// `cms` callbacks and opaque pointers must satisfy `cms_interface.h` for the
/// duration of this call.
#[expect(
    clippy::too_many_arguments,
    reason = "Preserve the source's InitializePassesEncoder parameters"
)]
pub unsafe fn initialize_passes_encoder_with_cms<'m>(
    frame_header: &FrameHeader<'_>,
    opsin: &Image3<f32>,
    rect: Rect,
    cms: &JxlCmsInterface,
    pool: Option<&ThreadPool>,
    enc_state: &mut PassesEncoderState<'m>,
    modular_frame_encoder: &mut ModularFrameEncoder<'_>,
    aux_out: Option<&mut AuxOut>,
) -> FrameResult {
    let memory_manager = enc_state.shared.memory_manager();

    enc_state.x_qm_multiplier = 1.25f32.powf(frame_header.x_qm_scale as f32 - 2.0f32);
    enc_state.b_qm_multiplier = 1.25f32.powf(frame_header.b_qm_scale as f32 - 2.0f32);

    let num_passes = frame_header.passes.num_passes as usize;
    if enc_state.coeffs.len() < num_passes {
        enc_state.coeffs.reserve(num_passes);
        for _ in enc_state.coeffs.len()..num_passes {
            // Allocate enough coefficients for each group on every row.
            let coeffs = AcImage::make_in(
                memory_manager,
                AcType::I32,
                GROUP_DIM * GROUP_DIM,
                enc_state.shared.frame_dim.num_groups,
            )?;
            enc_state.coeffs.push(Some(coeffs));
        }
    }
    while enc_state.coeffs.len() > num_passes {
        enc_state.coeffs.pop();
    }

    if enc_state.initialize_global_state {
        let shared = &mut enc_state.shared;
        let scale = shared
            .quantizer
            .scale_global_scale(&shared.matrices, enc_state.cparams.quant_ac_rescale);
        dequant_matrices_scale_dc_in(memory_manager, &mut shared.matrices, scale)?;
        shared
            .quantizer
            .recompute_from_global_scale(&shared.matrices);
    }

    let mut dc = Image3::create_in(
        enc_state.shared.frame_dim.xsize_blocks,
        enc_state.shared.frame_dim.ysize_blocks,
        memory_manager,
    )?;
    {
        type State<'s, 'e> = (&'s mut PassesEncoderState<'e>, &'s mut Image3<f32>);
        let process_group = |state: &mut State<'_, '_>, group_idx: u32, _thread: usize| -> Status {
            compute_coefficients(
                group_idx as usize,
                &mut *state.0,
                opsin,
                rect,
                &mut *state.1,
            )
        };
        let num_groups = enc_state.shared.frame_dim.num_groups as u32;
        let mut state: State<'_, '_> = (&mut *enc_state, &mut dc);
        // SAFETY: The tasks write only the exclusively borrowed encoder state
        // and DC image and read the opsin image through a shared borrow; none
        // of them holds a thread-affine value, and nothing else uses these
        // owners until the call returns.
        unsafe { run_on_pool_exclusive_no_init(pool, 0, num_groups, &mut state, process_group) }?;
    }

    if frame_header.flags & FLAG_USE_DC_FRAME != 0 {
        let metadata = enc_state.shared.metadata.ok_or(StatusCode::GenericError)?;
        let mut cparams = enc_state.cparams.clone();
        cparams.dots = Override::OFF;
        cparams.noise = Override::OFF;
        cparams.patches = Override::OFF;
        cparams.gaborish = Override::OFF;
        cparams.epf = 0;
        cparams.resampling = 1;
        cparams.ec_resampling = 1;
        // The DC frame will have alpha=0. Don't erase its contents.
        cparams.keep_invisible = Override::ON;
        if cparams.progressive_dc <= 0 {
            return Err(StatusCode::GenericError);
        }
        cparams.progressive_dc -= 1;
        // Use kVarDCT in max_error_mode for intermediate progressive DC,
        // and kModular for the smallest DC (first in the bitstream).
        if cparams.progressive_dc == 0 {
            cparams.modular_mode = true;
            let tier = (SpeedTier::Tortoise as i32).max(cparams.speed_tier as i32 - 1);
            cparams.speed_tier = speed_tier_from_i32(tier);
            cparams.butteraugli_distance = max_f32(
                MIN_BUTTERAUGLI_DISTANCE * 0.02f32,
                enc_state.cparams.butteraugli_distance * 0.02f32,
            );
        } else {
            cparams.max_error_mode = true;
            let mul_dc = *enc_state.shared.quantizer.mul_dc();
            cparams.max_error = [mul_dc[0], mul_dc[1], mul_dc[2]];
            // Guess a distance that produces good initial results.
            cparams.butteraugli_distance = max_f32(
                MIN_BUTTERAUGLI_DISTANCE,
                enc_state.cparams.butteraugli_distance * 0.1f32,
            );
        }
        let mut ib = ImageBundle::new_in(memory_manager, Some(&metadata.m));
        // This is a lie - dc is in XYB
        // (but EncodeFrame will skip RGB->XYB conversion anyway).
        let mut dc_opt = Some(dc);
        ib.set_from_image(
            &mut dc_opt,
            ColorEncoding::linear_srgb(metadata.m.color_encoding.is_gray()),
        )?;
        if !metadata.m.extra_channel_info.is_empty() {
            // Add placeholder extra channels to the DC frame: dc_level frames
            // do not yet support extra channels, but the codec expects that
            // the amount of extra channels matches the codestream metadata.
            let mut extra_channels = Vec::with_capacity(metadata.m.extra_channel_info.len());
            for _ in 0..metadata.m.extra_channel_info.len() {
                let mut ch = Plane::<f32>::create_in(ib.xsize(), ib.ysize(), 0, memory_manager)?;
                zero_fill_image(&mut ch);
                extra_channels.push(ch);
            }
            ib.set_extra_channels(extra_channels)?;
        }
        let mut special_frame = Box::new(BitWriter::new_in(memory_manager));
        let dc_frame_info = FrameInfo {
            frame_type: FrameType::DC,
            dc_level: frame_header.dc_level as usize + 1,
            ib_needs_color_transform: false,
            save_before_color_transform: true, // Implicitly true
            ..FrameInfo::default()
        };
        let mut dc_aux_out = AuxOut::default();
        let has_aux = aux_out.is_some();
        // SAFETY: Caller guarantees `cms` upholds `cms_interface.h`.
        unsafe {
            encode_frame_image_bundle(
                &cparams,
                &dc_frame_info,
                metadata,
                &mut ib,
                cms,
                pool,
                &mut special_frame,
                has_aux.then_some(&mut dc_aux_out),
            )
        }?;
        if let Some(aux_out) = aux_out {
            for layer in &dc_aux_out.layers {
                aux_out.layer_mut(LayerType::Dc).assimilate(layer);
            }
        }
        let encoded = special_frame.get_span().to_vec();
        enc_state.special_frames.push(Some(special_frame));

        let mut decoder =
            SequenceDecoder::with_rendering_pipeline_in(memory_manager, metadata, false)?;
        let mut offset = 0usize;
        let mut encoded_size = encoded.len();
        for _ in 0..=cparams.progressive_dc {
            let res = decoder.decode_frame_in_current_scope(&encoded[offset..], false);
            res.status?;
            let consumed = decoder.output().decoded_bytes();
            offset += consumed;
            encoded_size -= consumed;
        }
        {
            let dc_frames = decoder.state().shared_storage.dc_frames.borrow();
            let dc_frame = &dc_frames[frame_header.dc_level as usize];
            enc_state.shared.dc_storage =
                Image3::create_in(dc_frame.xsize(), dc_frame.ysize(), memory_manager)?;
            copy_image3_to(dc_frame, &mut enc_state.shared.dc_storage)?;
        }
        zero_fill_image(&mut enc_state.shared.quant_dc);
        enc_state.shared.dc_source = DcSource::Storage;
        if encoded_size != 0 {
            return Err(StatusCode::GenericError);
        }
    } else {
        let num_dc_groups = enc_state.shared.frame_dim.num_dc_groups;
        {
            let dc = &dc;
            let compute_dc_coeffs = |state: &mut DcGroupState<'_, '_, '_>,
                                     group_index: u32,
                                     _thread: usize|
             -> Status {
                let enc_state = &mut *state.0;
                let modular_frame_encoder = &mut *state.1;
                let group_index = group_index as usize;
                let r = enc_state.shared.frame_dim.dc_group_rect(group_index);
                let mut modular_group_index = group_index;
                if enc_state.streaming_mode {
                    if group_index != 0 {
                        return Err(StatusCode::GenericError);
                    }
                    modular_group_index = enc_state.dc_group_index;
                }
                let nl_dc = enc_state.cparams.speed_tier < SpeedTier::Falcon;
                modular_frame_encoder.add_var_dct_dc(
                    frame_header,
                    dc,
                    r,
                    modular_group_index,
                    nl_dc,
                    enc_state,
                    false,
                )
            };
            let mut state: DcGroupState<'_, '_, '_> =
                (&mut *enc_state, &mut *modular_frame_encoder);
            // SAFETY: As for ComputeACMetadata; the DC image is read through a
            // shared borrow.
            unsafe {
                run_on_pool_exclusive_no_init(
                    pool,
                    0,
                    num_dc_groups as u32,
                    &mut state,
                    compute_dc_coeffs,
                )
            }?;
        }
        // TODO(veluca): this is only useful in tests and if inspection is enabled.
        if frame_header.flags & FLAG_SKIP_ADAPTIVE_DC_SMOOTHING == 0 {
            let mul_dc = *enc_state.shared.quantizer.mul_dc();
            // encoder selection: HWY_DYNAMIC_DISPATCH(AdaptiveDCSmoothing), on the
            // encoder's selection inside its entry points (port ADR 0004,
            // "Encoder path", "Encoder selection").
            match super::hwy::decoder_target() {
                Some(t) => super::compressed_dc_simd::adaptive_dc_smoothing_simd(
                    t,
                    memory_manager,
                    &mul_dc,
                    &mut enc_state.shared.dc_storage,
                    &frame_header.chroma_subsampling,
                    pool,
                )?,
                None => adaptive_dc_smoothing_in(
                    memory_manager,
                    &mul_dc,
                    &mut enc_state.shared.dc_storage,
                    &frame_header.chroma_subsampling,
                    pool,
                )?,
            }
        }
    }
    Ok(())
}
