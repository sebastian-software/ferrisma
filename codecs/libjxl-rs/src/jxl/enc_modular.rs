// Copyright (c) the JPEG XL Project Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license in LICENSE.

//! Modular frame encoder from lib/jxl/enc_modular.{h,cc}:
//! `ModularFrameEncoder` (`Create`, `Init`, `ComputeEncodingData` for both
//! color and extra channels, `PrepareStreamParams`, `ComputeTree`,
//! `ComputeTokens`, `EncodeGlobalInfo`, `EncodeStream`, `ClearStreamData`,
//! `ClearModularStreamData`, `ComputeStreamingAbsoluteAcGroupId`,
//! `AddVarDCTDC`, `AddACMetadata`, `AddQuantTable`, `EncodeQuantTable`),
//! `MergeTrees`, `QuantizeChannel`,
//! `float_to_int`, `EstimateWPCost`, `do_transform`, `maybe_do_transform`, and
//! `try_palettes`.
//! The general entries take the caller's pool: their RunOnPool schedules run in
//! index order without a runner and concurrently under one, each task owning
//! the row, stream or tree it writes (port ADR 0003, "Concurrent encoder
//! tasks"). The fixed Thunder
//! entry keeps the null-pool configuration. Owning vectors replace their C++
//! owners; borrowed custom
//! parameter views retain their original lifetime obligations. Disjoint slices
//! replace the source's row pointers. Source-undefined floating conversions and
//! shifts remain caller preconditions, checked with assertions. A failed
//! custom-float conversion retains its already written output prefix.

use super::base::bits::ceil_log2_nonzero;
use super::base::data_parallel::{ThreadPool, run_on_pool_parts_no_init};
use super::base::float::{min_f32, mul_add_f32, mul_add_f64};
use super::base::rect::Rect;
use super::base::status::{Status, StatusCode, StatusOr};
use super::cms_interface::JxlCmsInterface;
use super::common::SpeedTier;
use super::compressed_dc::dequant_dc;
use super::dec_ans::HybridUintConfig;
use super::dec_modular::ModularStreamId;
use super::enc_ans::{
    EntropyEncodingData, Token, build_and_encode_histograms_in, write_tokens_with_allotment,
};
use super::enc_ans_params::{Histogram, HistogramParams};
use super::enc_aux_out::{AuxOut, LayerType};
use super::enc_bit_writer::BitWriter;
use super::enc_cache::PassesEncoderState;
use super::enc_frame::LosslessThunderConfig;
use super::enc_frame_vardct::FrameResult;
use super::enc_gaborish::gaborish_inverse;
use super::enc_modular_simd::estimate_cost;
use super::enc_params::CompressParams;
use super::enc_patch_dictionary::{PatchDictionaryEncoder, find_best_patch_dictionary};
use super::enc_progressive_split::ProgressiveSplitter;
use super::enc_quant_weights::dequant_matrices_set_custom_dc_in;
use super::fields::bundle;
use super::frame_dimensions::FrameDimensions;
use super::frame_header::{ColorTransform, FrameHeader};
use super::image::{Image3, Plane};
use super::memory_manager_internal::MemoryManagerPtr;
use super::modular::encoding::context_predict::{
    NUM_NONREF_PROPERTIES, PixelPosition, predict_no_tree_no_wp, predict_no_tree_wp,
    predictor_has_weighted, weighted,
};
use super::modular::encoding::dec_ma::{PropertyDecisionNode, Tree};
use super::modular::encoding::enc_encoding::{
    learn_tree, modular_compress, modular_generic_compress, predefined_tree,
};
use super::modular::encoding::enc_ma::tokenize_tree;
use super::modular::encoding::encoding::{GroupHeader, validate_channel_dimensions};
use super::modular::encoding::ma_common::NUM_TREE_CONTEXTS;
use super::modular::modular_image::{Channel, Image};
use super::modular::options::{
    ModularMultiplierInfo, ModularOptions, Predictor, TreeKind, TreeMode, UNDEFINED_PREDICTOR,
};
use super::modular::transform::enc_rct::fwd_rct_channels;
use super::modular::transform::enc_transform::{compute_minmax, transform_forward};
use super::modular::transform::squeeze::default_squeeze_parameters;
use super::modular::transform::transform::{Transform, TransformId};
use super::pack_signed::pack_signed;
use std::sync::{Mutex, PoisonError};

// Squeeze default quantization factors.
const SQUEEZE_QUALITY_FACTOR: f32 = 0.35;
const SQUEEZE_LUMA_FACTOR: f32 = 1.1;
const SQUEEZE_QUALITY_FACTOR_XYB: f32 = 4.0;
const SQUEEZE_QUALITY_FACTOR_Y: f32 = 1.5;
const SQUEEZE_XYB_QTABLE: [[f32; 16]; 3] = [
    [
        163.84, 81.92, 40.96, 20.48, 10.24, 5.12, 2.56, 1.28, 0.64, 0.32, 0.16, 0.08, 0.04, 0.02,
        0.01, 0.005,
    ], // Y
    [
        1024.0, 512.0, 256.0, 128.0, 64.0, 32.0, 16.0, 8.0, 4.0, 2.0, 1.0, 0.5, 0.5, 0.5, 0.5, 0.5,
    ], // X
    [
        2048.0, 1024.0, 512.0, 256.0, 128.0, 64.0, 32.0, 16.0, 8.0, 4.0, 2.0, 1.0, 0.5, 0.5, 0.5,
        0.5,
    ], // B-Y
];
const SQUEEZE_LUMA_QTABLE: [f32; 16] = [
    163.84, 81.92, 40.96, 20.48, 10.24, 5.12, 2.56, 1.28, 0.64, 0.32, 0.16, 0.08, 0.04, 0.02, 0.01,
    0.005,
];
const SQUEEZE_CHROMA_QTABLE: [f32; 16] = [
    1024.0, 512.0, 256.0, 128.0, 64.0, 32.0, 16.0, 8.0, 4.0, 2.0, 1.0, 0.5, 0.5, 0.5, 0.5, 0.5,
];

/// Internal source state; these fields are exposed for differential fixtures,
/// like other translated codec-internal storage. This is not the C API.
pub struct ModularFrameEncoder<'a> {
    pub memory_manager: MemoryManagerPtr,
    pub ac_metadata_size: Vec<usize>,
    pub extra_dc_precision: Vec<u8>,
    pub stream_images: Vec<Image>,
    pub stream_options: Vec<ModularOptions>,
    pub quants: Vec<u32>,
    pub tree: Tree,
    pub tree_tokens: Vec<Vec<Token>>,
    pub stream_headers: Vec<GroupHeader>,
    pub tokens: Vec<Vec<Token>>,
    pub code: EntropyEncodingData,
    pub context_map: Vec<u8>,
    pub frame_dim: FrameDimensions,
    pub cparams: CompressParams<'a>,
    pub tree_splits: Vec<usize>,
    pub gi_channel: Vec<Vec<u32>>,
    pub image_widths: Vec<usize>,
    pub stream_params: Vec<GroupParams>,
}

impl Drop for ModularFrameEncoder<'_> {
    /// Matches C++ `std::vector<Image> stream_images_` destruction order
    /// (last element to first).
    fn drop(&mut self) {
        super::base::libcpp_vector::clear(&mut self.stream_images);
    }
}

#[derive(Clone, Copy)]
pub struct GroupParams {
    pub rect: Rect,
    pub min_shift: i32,
    pub max_shift: i32,
    pub id: ModularStreamId,
}

impl<'a> ModularFrameEncoder<'a> {
    pub fn memory_manager(&self) -> MemoryManagerPtr {
        self.memory_manager
    }

    pub fn create(
        frame_header: &FrameHeader<'_>,
        cparams_orig: &CompressParams<'a>,
        streaming_mode: bool,
    ) -> StatusOr<Self> {
        Self::create_in(
            MemoryManagerPtr::NATIVE,
            frame_header,
            cparams_orig,
            streaming_mode,
        )
    }

    pub fn create_in(
        memory_manager: MemoryManagerPtr,
        frame_header: &FrameHeader<'_>,
        cparams_orig: &CompressParams<'a>,
        streaming_mode: bool,
    ) -> StatusOr<Self> {
        let mut result = Self {
            memory_manager,
            ac_metadata_size: Vec::new(),
            extra_dc_precision: Vec::new(),
            stream_images: Vec::new(),
            stream_options: Vec::new(),
            quants: Vec::new(),
            tree: Vec::new(),
            tree_tokens: Vec::new(),
            stream_headers: Vec::new(),
            tokens: Vec::new(),
            code: EntropyEncodingData::default(),
            context_map: Vec::new(),
            frame_dim: FrameDimensions::default(),
            cparams: CompressParams::default(),
            tree_splits: Vec::new(),
            gi_channel: Vec::new(),
            image_widths: Vec::new(),
            stream_params: Vec::new(),
        };
        result.init(frame_header, cparams_orig, streaming_mode)?;
        Ok(result)
    }

    fn init(
        &mut self,
        frame_header: &FrameHeader<'_>,
        cparams_orig: &CompressParams<'a>,
        streaming_mode: bool,
    ) -> Status {
        self.frame_dim = frame_header.to_frame_dimensions();
        self.cparams = cparams_orig.clone();
        let num_streams =
            ModularStreamId::num(&self.frame_dim, frame_header.passes.num_passes as usize);
        let p = &mut self.cparams;
        if p.responsive == 1 && p.is_lossless() && p.decoding_speed_tier == 1 {
            p.decoding_speed_tier = 2;
        }
        #[expect(
            clippy::collapsible_if,
            reason = "Preserve the source's nested progressive-lossless policy."
        )]
        if p.responsive == 1 && p.is_lossless() {
            if p.colorspace < 0 {
                p.colorspace = 6;
            }
        }
        if p.modular_part_is_lossless() {
            let disable_wp = |p: &mut CompressParams<'_>| {
                p.options.wp_tree_mode = TreeMode::NoWP;
                if p.options.predictor == Predictor::WEIGHTED {
                    p.options.predictor = Predictor::GRADIENT;
                }
            };
            match p.decoding_speed_tier {
                0 => p.options.fast_decode_multiplier = 1.001,
                1 => {
                    p.options.fast_decode_multiplier = 1.005;
                    disable_wp(p);
                }
                2 => {
                    p.options.fast_decode_multiplier = 1.015;
                    disable_wp(p);
                }
                3 => {
                    p.options.wp_tree_mode = TreeMode::GradientOnly;
                    p.options.predictor = Predictor::GRADIENT;
                }
                _ => {
                    p.options.wp_tree_mode = TreeMode::GradientOnly;
                    p.options.predictor = Predictor::GRADIENT;
                    p.options.nb_repeats = 0.0;
                }
            }
        }
        for _ in 0..num_streams {
            self.stream_images
                .push(Image::empty_in(self.memory_manager));
        }
        if p.responsive < 0 {
            p.responsive = if p.modular_part_is_lossless() { 0 } else { 1 };
        }
        p.options.splitting_heuristics_node_threshold = ((75 + 14 * p.speed_tier as i32) as usize)
            .wrapping_add(10usize.wrapping_mul(p.decoding_speed_tier))
            as f32;
        {
            let mut prop_order = if p.responsive != 0 {
                vec![0, 1, 4, 5, 6, 7, 8, 15, 9, 10, 11, 12, 13, 14, 2, 3]
            } else {
                vec![0, 1, 15, 9, 10, 11, 12, 13, 14, 2, 3, 4, 5, 6, 7, 8]
            };
            if p.responsive == 0
                && num_streams < 30
                && p.speed_tier > SpeedTier::Tortoise
                && cparams_orig.modular_part_is_lossless()
            {
                prop_order.remove(1);
            }
            let metadata = &frame_header
                .nonserialized_metadata
                .expect("source Init requires metadata")
                .m;
            let max_properties = p.options.max_properties.min(
                (metadata.num_extra_channels as i32)
                    .checked_add(if metadata.color_encoding.is_gray() {
                        0
                    } else {
                        2
                    })
                    .expect("source property count must fit int"),
            );
            match p.speed_tier {
                SpeedTier::Hare => {
                    p.options.splitting_heuristics_properties = prop_order[..4].to_vec();
                    p.options.max_property_values = 48;
                    p.options.nb_repeats *= 0.5;
                }
                SpeedTier::Wombat => {
                    p.options.splitting_heuristics_properties = prop_order[..5].to_vec();
                    p.options.max_property_values = 64;
                    p.options.nb_repeats *= 0.7;
                }
                SpeedTier::Squirrel => {
                    p.options.splitting_heuristics_properties = prop_order[..7].to_vec();
                    p.options.max_property_values = 96;
                }
                SpeedTier::Kitten => {
                    p.options.splitting_heuristics_properties = prop_order[..10].to_vec();
                    p.options.max_property_values = 128;
                    p.options.nb_repeats *= 1.1;
                }
                SpeedTier::Glacier | SpeedTier::Tortoise => {
                    p.options.splitting_heuristics_properties = prop_order;
                    p.options.max_property_values = 256;
                    p.options.nb_repeats *= 1.3;
                }
                _ => {
                    p.options.splitting_heuristics_properties = prop_order[..3].to_vec();
                    p.options.max_property_values = 32;
                    p.options.nb_repeats *= 0.3;
                }
            }
            if p.speed_tier > SpeedTier::Tortoise {
                for i in 0..max_properties {
                    p.options
                        .splitting_heuristics_properties
                        .push((NUM_NONREF_PROPERTIES + i as usize * 4 + 3) as u32);
                }
            } else {
                for i in 0..max_properties
                    .checked_mul(4)
                    .expect("source property count must fit int")
                {
                    p.options
                        .splitting_heuristics_properties
                        .push((NUM_NONREF_PROPERTIES + i as usize) as u32);
                }
            }
        }
        p.options.nb_repeats = min_f32(1.0, p.options.nb_repeats);
        if matches!(
            p.options.predictor,
            Predictor::AVERAGE0
                | Predictor::AVERAGE1
                | Predictor::AVERAGE2
                | Predictor::AVERAGE3
                | Predictor::AVERAGE4
                | Predictor::WEIGHTED
        ) && !p.modular_part_is_lossless()
        {
            p.options.predictor = UNDEFINED_PREDICTOR;
        }
        if p.options.predictor == UNDEFINED_PREDICTOR {
            if (p.speed_tier <= SpeedTier::Glacier || !p.modular_mode)
                && p.is_lossless()
                && p.responsive == 0
            {
                p.options.predictor = Predictor::VARIABLE;
            } else if p.responsive != 0 || p.lossy_palette {
                p.options.predictor = Predictor::ZERO;
            } else if !p.is_lossless() {
                p.options.predictor = Predictor::GRADIENT;
            } else if p.speed_tier < SpeedTier::Falcon {
                p.options.predictor = Predictor::BEST;
            } else if p.speed_tier == SpeedTier::Falcon {
                p.options.predictor = Predictor::WEIGHTED;
            } else if p.speed_tier > SpeedTier::Falcon {
                p.options.predictor = Predictor::GRADIENT;
            }
        } else if p.lossy_palette {
            p.options.predictor = Predictor::ZERO;
        }
        if !p.modular_part_is_lossless()
            && matches!(
                p.options.predictor,
                Predictor::WEIGHTED | Predictor::VARIABLE | Predictor::BEST
            )
        {
            p.options.predictor = Predictor::ZERO;
        }
        self.tree_splits.push(0);
        if !p.modular_mode {
            let qt0 = ModularStreamId::quant_table(0)?;
            p.options.fast_decode_multiplier = 1.0;
            self.tree_splits.extend([
                ModularStreamId::var_dct_dc(0).id(&self.frame_dim),
                ModularStreamId::modular_dc(0).id(&self.frame_dim),
                ModularStreamId::ac_metadata(0).id(&self.frame_dim),
                qt0.id(&self.frame_dim),
                ModularStreamId::modular_ac(0, 0).id(&self.frame_dim),
            ]);
            self.ac_metadata_size
                .resize(self.frame_dim.num_dc_groups, 0);
            self.extra_dc_precision
                .resize(self.frame_dim.num_dc_groups, 0);
        }
        self.tree_splits.push(num_streams);
        p.options.max_chan_size = self.frame_dim.group_dim;
        p.options.group_dim = self.frame_dim.group_dim;
        self.stream_options.resize(num_streams, p.options.clone());
        self.stream_options[0] = p.options.clone();
        if p.speed_tier == SpeedTier::Falcon {
            self.stream_options[0].tree_kind = TreeKind::WPFixedDC;
        } else if p.speed_tier == SpeedTier::Thunder {
            self.stream_options[0].tree_kind = TreeKind::GradientFixedDC;
        }
        self.stream_options[0].histogram_params =
            HistogramParams::for_modular(p, &[], streaming_mode);
        Ok(())
    }

    /// ComputeEncodingData's reached branches for the sealed configuration.
    /// The owning frame alone can call this method; its private parameters and
    /// metadata fix do_color=true, groupwise=false, integer samples, no effects,
    /// optional same-depth alpha, no XYB, no quantization, and no responsive squeeze.
    #[allow(clippy::needless_range_loop, reason = "Keep the source index loops.")]
    pub(super) fn compute_encoding_data_lossless_thunder(
        &mut self,
        config: &LosslessThunderConfig,
        frame_header: &FrameHeader<'_>,
        splitter: &ProgressiveSplitter,
        color: &Image3<f32>,
        extra_channels: &[Plane<f32>],
    ) -> Status {
        let metadata = &config.metadata().m;
        let patch_dim = frame_header.to_frame_dimensions();
        let xsize = patch_dim.xsize;
        let ysize = patch_dim.ysize;
        let group_rect = Rect::new(0, 0, color.xsize(), color.ysize());
        let frame_area_rect = Rect::new(0, 0, xsize, ysize);
        assert!(color.xsize() >= xsize && color.ysize() >= ysize);
        let color_channels = if metadata.color_encoding.is_gray() {
            1
        } else {
            3
        };
        let nb_chans = color_channels + extra_channels.len();
        let mut max_bitdepth = metadata.bit_depth.bits_per_sample as i32 + 1;
        self.stream_images[0] = Image::create_in(
            self.memory_manager,
            xsize,
            ysize,
            metadata.bit_depth.bits_per_sample as i32,
            nb_chans as i32,
        )?;
        let mut maxval = (1u32 << self.stream_images[0].bitdepth) as i32 - 1;
        for c in 0..3 {
            if metadata.color_encoding.is_gray() && c != 0 {
                continue;
            }
            let ch = &mut self.stream_images[0].channel[c];
            let factor = f64::from(maxval);
            let bits = metadata.bit_depth.bits_per_sample;
            let exp_bits = metadata.bit_depth.exponent_bits_per_sample;
            ch.hshift = frame_header.chroma_subsampling.h_shift(c) as i32;
            ch.vshift = frame_header.chroma_subsampling.v_shift(c) as i32;
            let xsize_shifted = xsize.div_ceil(1 << ch.hshift);
            let ysize_shifted = ysize.div_ceil(1 << ch.vshift);
            ch.shrink_to(xsize_shifted as i32, ysize_shifted as i32)?;
            for y in 0..ysize_shifted {
                let row_in = &color.plane_row(c, y + group_rect.y0())[group_rect.x0()..];
                float_to_int(
                    row_in,
                    ch.row_mut(y),
                    xsize_shifted,
                    bits,
                    exp_bits,
                    false,
                    factor,
                )?;
            }
        }
        let mut c = color_channels;
        for (ec, extra) in extra_channels.iter().enumerate() {
            let eci = &metadata.extra_channel_info[ec];
            let ecups = frame_header.extra_channel_upsampling[ec] as usize;
            let ch = &mut self.stream_images[0].channel[c];
            ch.shrink_to(
                patch_dim.xsize_upsampled.div_ceil(ecups) as i32,
                patch_dim.ysize_upsampled.div_ceil(ecups) as i32,
            )?;
            ch.hshift =
                ceil_log2_nonzero(ecups) as i32 - ceil_log2_nonzero(frame_header.upsampling) as i32;
            ch.vshift = ch.hshift;
            let bits = eci.bit_depth.bits_per_sample;
            let exp_bits = eci.bit_depth.exponent_bits_per_sample;
            let fp = eci.bit_depth.floating_point_sample;
            let factor = if fp {
                1.0
            } else {
                f64::from((1u32 << bits) - 1)
            };
            max_bitdepth = max_bitdepth.max(bits as i32 + i32::from(!fp));
            for y in 0..ch.plane.ysize() {
                let row_in = &extra.row(y + group_rect.y0())[group_rect.x0()..];
                let width = ch.plane.xsize();
                float_to_int(row_in, ch.row_mut(y), width, bits, exp_bits, fp, factor)?;
            }
            c += 1;
        }
        if c != nb_chans {
            return Err(StatusCode::GenericError);
        }
        let level_max_bitdepth = if self.cparams.level == 5 { 16 } else { 32 };
        if max_bitdepth > level_max_bitdepth {
            return Err(StatusCode::GenericError);
        }
        // Both source palette guards are true for this fixed configuration.
        // Preserve default palette/compaction policy and all transform attempts.
        try_palettes(
            &mut self.stream_images[0],
            &mut max_bitdepth,
            &mut maxval,
            &self.cparams,
            self.cparams.channel_colors_pre_transform_percent,
        )?;
        let gi = &mut self.stream_images[0];
        #[expect(
            clippy::collapsible_if,
            reason = "Preserve the source's separate RCT eligibility and selection checks."
        )]
        if gi.channel.len() - gi.nb_meta_channels >= 3 && max_bitdepth + 1 < level_max_bitdepth {
            if self.cparams.colorspace < 0 {
                let mut ycocg = Transform::new(TransformId::RCT);
                ycocg.rct_type = 6;
                ycocg.begin_c = gi.nb_meta_channels as u32;
                do_transform(gi, &ycocg, &weighted::Header::default(), false);
                max_bitdepth += 1;
            }
        }
        if max_bitdepth + 1 > level_max_bitdepth {
            self.cparams.colorspace = 0;
        }
        if max_bitdepth > level_max_bitdepth {
            return Err(StatusCode::GenericError);
        }

        for group_id in 0..patch_dim.num_dc_groups {
            let rgx = group_id % patch_dim.xsize_dc_groups;
            let rgy = group_id / patch_dim.xsize_dc_groups;
            let rect = Rect::new(
                rgx * patch_dim.dc_group_dim,
                rgy * patch_dim.dc_group_dim,
                patch_dim.dc_group_dim,
                patch_dim.dc_group_dim,
            );
            let gx = rgx + frame_area_rect.x0() / 2048;
            let gy = rgy + frame_area_rect.y0() / 2048;
            let real_group_id = gy * self.frame_dim.xsize_dc_groups + gx;
            self.stream_params.push(GroupParams {
                rect,
                min_shift: 3,
                max_shift: 1000,
                id: ModularStreamId::modular_dc(real_group_id),
            });
        }
        for group_id in 0..patch_dim.num_groups {
            let rgx = group_id % patch_dim.xsize_groups;
            let rgy = group_id / patch_dim.xsize_groups;
            let rect = Rect::new(
                rgx * patch_dim.group_dim,
                rgy * patch_dim.group_dim,
                patch_dim.group_dim,
                patch_dim.group_dim,
            );
            let gx = rgx + frame_area_rect.x0() / self.frame_dim.group_dim;
            let gy = rgy + frame_area_rect.y0() / self.frame_dim.group_dim;
            let real_group_id = gy * self.frame_dim.xsize_groups + gx;
            for pass in 0..splitter.get_num_passes() {
                let (min_shift, max_shift) = frame_header.passes.get_downsampling_bracket(pass);
                self.stream_params.push(GroupParams {
                    rect,
                    min_shift,
                    max_shift,
                    id: ModularStreamId::modular_ac(real_group_id, pass),
                });
            }
        }
        if self.stream_params.len() == 2 {
            self.stream_params.push(GroupParams {
                rect: Rect::new(0, 0, xsize, ysize),
                min_shift: 0,
                max_shift: 1000,
                id: ModularStreamId::global(),
            });
        }
        self.gi_channel
            .resize_with(self.stream_images.len(), Vec::new);
        for i in 0..self.stream_params.len() {
            let group = self.stream_params[i];
            let stream = group.id.id(&self.frame_dim);
            if stream != 0 {
                self.stream_options[stream] = self.stream_options[0].clone();
            }
            self.prepare_stream_params(
                &group.rect,
                group.min_shift,
                group.max_shift,
                &group.id,
                true,
                false,
            )?;
        }
        let gi = &mut self.stream_images[0];
        let mut ch = gi.nb_meta_channels;
        while ch < gi.channel.len() {
            let fc = &gi.channel[ch];
            if fc.w > self.frame_dim.group_dim || fc.h > self.frame_dim.group_dim {
                break;
            }
            ch += 1;
        }
        for channel in &mut gi.channel[ch..] {
            // Source releases the plane while retaining logical channel sizes.
            channel.plane = Plane::default();
        }
        validate_channel_dimensions(gi, &self.stream_options[0])
    }

    /// ComputeEncodingData with `do_color = false`: the extra channels of a
    /// VarDCT frame (enc_frame.cc calls it when the frame has extra channels
    /// and `modular_mode` is off). The color branches (Gaborish, patches,
    /// XYB and RCT selection) need `do_color` and are not reached; custom
    /// splines are outside the admitted profile. `groupwise` is the streaming
    /// mode. The rows and the stream parameters run through RunOnPool.
    #[expect(
        clippy::too_many_arguments,
        reason = "Preserve the source's ComputeEncodingData parameters"
    )]
    pub fn compute_encoding_data_extra_channels(
        &mut self,
        frame_header: &FrameHeader<'_>,
        metadata: &super::image_metadata::ImageMetadata,
        extra_channels: &[Plane<f32>],
        group_rect: Rect,
        patch_dim: &FrameDimensions,
        frame_area_rect: Rect,
        num_passes: usize,
        groupwise: bool,
        pool: Option<&ThreadPool>,
    ) -> Status {
        // Convert ImageBundle to modular Image object
        let xsize = patch_dim.xsize;
        let ysize = patch_dim.ysize;
        // do_color is false: no color channels.
        let nb_chans = extra_channels.len();
        // in the non-float case, there is an implicit 0 sign bit
        let mut max_bitdepth: i32 = 0;
        self.stream_images[0] = Image::create_in(
            self.memory_manager,
            xsize,
            ysize,
            metadata.bit_depth.bits_per_sample as i32,
            nb_chans as i32,
        )?;
        let mut c = 0usize;
        let bitdepth = self.stream_images[0].bitdepth;
        let mut maxval: i32 = if bitdepth < 32 {
            ((1u32 << bitdepth) - 1) as i32
        } else {
            0
        };
        for (ec, extra) in extra_channels.iter().enumerate() {
            let eci = &metadata.extra_channel_info[ec];
            let ecups = frame_header.extra_channel_upsampling[ec] as usize;
            let ch = &mut self.stream_images[0].channel[c];
            ch.shrink_to(
                patch_dim.xsize_upsampled.div_ceil(ecups) as i32,
                patch_dim.ysize_upsampled.div_ceil(ecups) as i32,
            )?;
            ch.hshift =
                ceil_log2_nonzero(ecups) as i32 - ceil_log2_nonzero(frame_header.upsampling) as i32;
            ch.vshift = ch.hshift;
            let bits = eci.bit_depth.bits_per_sample;
            let exp_bits = eci.bit_depth.exponent_bits_per_sample;
            let ec_fp = eci.bit_depth.floating_point_sample;
            let factor = if ec_fp {
                1.0
            } else {
                f64::from((1u32 << bits) - 1)
            };
            if bits as i32 + i32::from(!ec_fp) > max_bitdepth {
                max_bitdepth = bits as i32 + i32::from(!ec_fp);
            }
            let width = ch.plane.xsize();
            let process_row = |row_out: &mut [i32], task: u32, _thread: usize| -> Status {
                let y = task as usize;
                let row_in = &extra.row(y + group_rect.y0())[group_rect.x0()..];
                float_to_int(row_in, row_out, width, bits, exp_bits, ec_fp, factor)
            };
            let rows = ch.plane.split_rows_mut(0, ch.plane.ysize());
            run_on_pool_parts_no_init(pool, rows, &process_row)?;
            c += 1;
        }
        if c != nb_chans {
            return Err(StatusCode::GenericError);
        }

        let level_max_bitdepth = if self.cparams.level == 5 { 16 } else { 32 };
        if max_bitdepth > level_max_bitdepth {
            return Err(StatusCode::GenericError);
        }

        // Set options and apply transformations
        if !self.cparams.modular_part_is_lossless() {
            if self.cparams.color_transform == ColorTransform::XYB {
                self.cparams.channel_colors_pre_transform_percent = 0.0;
            }
            self.cparams.channel_colors_percent = 0.0;
            self.cparams.palette_colors = 0;
            self.cparams.lossy_palette = false;
        }

        // Global palette transforms
        let mut channel_colors_percent = 0.0f32;
        // do_color is false: only the speed tier selects the percentage.
        if !self.cparams.lossy_palette && self.cparams.speed_tier <= SpeedTier::Thunder {
            channel_colors_percent = self.cparams.channel_colors_pre_transform_percent;
        }
        // Global palette causes bad progressive loading due to interpolation
        // but lossy palette is still required for JXL art.
        if !groupwise
            && (self.cparams.lossy_palette
                || !(self.cparams.responsive != 0 && self.cparams.modular_part_is_lossless()))
        {
            try_palettes(
                &mut self.stream_images[0],
                &mut max_bitdepth,
                &mut maxval,
                &self.cparams,
                channel_colors_percent,
            )?;
        }

        // The RCT needs do_color.

        if self.cparams.move_to_front_from_channel > 0 {
            let gi = &mut self.stream_images[0];
            let mut tgt = 0usize;
            while tgt + (self.cparams.move_to_front_from_channel as usize) < gi.channel.len() {
                let mut pos = self.cparams.move_to_front_from_channel as usize;
                while pos > 0 {
                    let mut mv = Transform::new(TransformId::RCT);
                    if pos == 1 {
                        mv.begin_c = tgt as u32;
                        mv.rct_type = 28; // RGB -> GRB
                        pos -= 1;
                    } else {
                        mv.begin_c = (tgt + pos - 2) as u32;
                        mv.rct_type = 14; // RGB -> BRG
                        pos -= 2;
                    }
                    do_transform(gi, &mv, &weighted::Header::default(), false);
                }
                tgt += 1;
            }
        }

        // don't do squeeze if we don't have some spare bits
        if !groupwise
            && self.cparams.responsive != 0
            && !self.stream_images[0].channel.is_empty()
            && max_bitdepth + 2 < level_max_bitdepth
        {
            let gi = &mut self.stream_images[0];
            let mut t = Transform::new(TransformId::SQUEEZE);
            // Check if default squeeze parameters are ok.
            let mut params = Vec::new();
            super::modular::transform::squeeze::default_squeeze_parameters(&mut params, gi);
            // If image is smaller than group_dim, then default squeeze
            // parameters are not going too far. Else, channel size don't turn
            // zero. Thus we only check if tile does not go to zero-dim.
            let shift_cap = 7 + frame_header.group_size_shift as usize;
            let mut hshift = 0usize;
            let mut vshift = 0usize;
            for i in 0..params.len() {
                if params[i].horizontal {
                    hshift += 1;
                } else {
                    vshift += 1;
                }
                let dc_boost = if hshift.min(vshift) >= 3 { 3 } else { 0 };
                // In case we squeeze too much, truncate squeeze script.
                if hshift.max(vshift) > shift_cap + dc_boost {
                    params.truncate(i.wrapping_sub(1));
                    t.squeezes = params.clone();
                    break;
                }
            }
            do_transform(gi, &t, &weighted::Header::default(), false);
            max_bitdepth += 2;
        }

        if max_bitdepth + 1 > level_max_bitdepth {
            // force no group RCTs if we don't have a spare bit
            self.cparams.colorspace = 0;
        }
        if max_bitdepth > level_max_bitdepth {
            return Err(StatusCode::GenericError);
        }

        if !self.cparams.modular_part_is_lossless() {
            let gi = &mut self.stream_images[0];
            self.quants.resize(gi.channel.len(), 1);
            let mut quantizer = 0.25f32;
            if self.cparams.responsive == 0 {
                quantizer *= 0.1f32;
            }
            let mut bitdepth_correction = 1.0f32;
            if self.cparams.color_transform != ColorTransform::XYB {
                bitdepth_correction = maxval as f32 / 255.0;
            }
            let mut quantizers: Vec<f32> = Vec::new();
            for _ in 0..3 {
                let dist = self.cparams.butteraugli_distance;
                quantizers.push(quantizer * dist.powf(1.2) * bitdepth_correction);
            }
            for i in 0..extra_channels.len() {
                let ec_bitdepth = metadata.extra_channel_info[i].bit_depth.bits_per_sample;
                let ec_maxval: u32 = if ec_bitdepth < 32 {
                    (1u32 << ec_bitdepth) - 1
                } else {
                    0
                };
                bitdepth_correction = ec_maxval as f32 / 255.0;
                let mut dist = 0.0f32;
                if i < self.cparams.ec_distance.len() {
                    dist = self.cparams.ec_distance[i];
                }
                if dist < 0.0 {
                    dist = self.cparams.butteraugli_distance;
                }
                quantizers.push(quantizer * dist * bitdepth_correction);
            }
            if self.cparams.options.nb_repeats == 0.0 {
                return Err(StatusCode::GenericError);
            }
            for i in gi.nb_meta_channels..gi.channel.len() {
                let ch = &mut gi.channel[i];
                let mut shift = ch.hshift + ch.vshift; // number of pixel halvings
                if shift > 16 {
                    shift = 16;
                }
                if shift > 0 {
                    shift -= 1;
                }
                // do_color is false: components start after the color ones.
                let component = (3 + ch.component) as usize;
                // Extra channels take the luma table (component >= 3).
                let q = source_i32(
                    (quantizers[component]
                        * SQUEEZE_QUALITY_FACTOR
                        * SQUEEZE_LUMA_FACTOR
                        * SQUEEZE_LUMA_QTABLE[shift as usize]) as f64,
                );
                let q = q.max(1);
                quantize_channel(ch, q);
                self.quants[i] = q as u32;
            }
        }

        // Fill other groups.
        // DC
        for group_id in 0..patch_dim.num_dc_groups {
            let rgx = group_id % patch_dim.xsize_dc_groups;
            let rgy = group_id / patch_dim.xsize_dc_groups;
            let rect = Rect::new(
                rgx * patch_dim.dc_group_dim,
                rgy * patch_dim.dc_group_dim,
                patch_dim.dc_group_dim,
                patch_dim.dc_group_dim,
            );
            let gx = rgx + frame_area_rect.x0() / 2048;
            let gy = rgy + frame_area_rect.y0() / 2048;
            let real_group_id = gy * self.frame_dim.xsize_dc_groups + gx;
            // minShift==3 because (frame_dim.dc_group_dim >> 3) == frame_dim.group_dim
            // maxShift==1000 is infinity
            self.stream_params.push(GroupParams {
                rect,
                min_shift: 3,
                max_shift: 1000,
                id: ModularStreamId::modular_dc(real_group_id),
            });
        }
        // AC global -> nothing.
        // AC
        for group_id in 0..patch_dim.num_groups {
            let rgx = group_id % patch_dim.xsize_groups;
            let rgy = group_id / patch_dim.xsize_groups;
            let mrect = Rect::new(
                rgx * patch_dim.group_dim,
                rgy * patch_dim.group_dim,
                patch_dim.group_dim,
                patch_dim.group_dim,
            );
            let gx = rgx + frame_area_rect.x0() / self.frame_dim.group_dim;
            let gy = rgy + frame_area_rect.y0() / self.frame_dim.group_dim;
            let real_group_id = gy * self.frame_dim.xsize_groups + gx;
            for i in 0..num_passes {
                let (min_shift, max_shift) = frame_header.passes.get_downsampling_bracket(i);
                self.stream_params.push(GroupParams {
                    rect: mrect,
                    min_shift,
                    max_shift,
                    id: ModularStreamId::modular_ac(real_group_id, i),
                });
            }
        }
        // if there's only one group, everything ends up in GlobalModular
        // in that case, also try RCTs/WP params for the one group
        if self.stream_params.len() == 2 {
            self.stream_params.push(GroupParams {
                rect: Rect::new(0, 0, xsize, ysize),
                min_shift: 0,
                max_shift: 1000,
                id: ModularStreamId::global(),
            });
        }
        self.gi_channel
            .resize_with(self.stream_images.len(), Vec::new);

        self.prepare_streams(pool, false, groupwise)?;
        {
            // Clear out channels that have been copied to groups.
            let full_image = &mut self.stream_images[0];
            let mut ch = full_image.nb_meta_channels;
            while ch < full_image.channel.len() {
                let fc = &full_image.channel[ch];
                if fc.w > self.frame_dim.group_dim || fc.h > self.frame_dim.group_dim {
                    break;
                }
                ch += 1;
            }
            for channel in &mut full_image.channel[ch..] {
                channel.plane = Plane::default();
            }
        }
        validate_channel_dimensions(&self.stream_images[0], &self.stream_options[0])
    }

    /// The source's private caller always passes its own cparams member.
    /// Borrow that field directly so the same owner need not be aliased or copied.
    pub fn prepare_stream_params(
        &mut self,
        rect: &Rect,
        min_shift: i32,
        max_shift: i32,
        stream: &ModularStreamId,
        do_color: bool,
        groupwise: bool,
    ) -> Status {
        let s = stream.id(&self.frame_dim);
        if s == 0 && self.frame_dim.num_groups != 1 {
            return Ok(());
        }
        // The group owner is disjoint from the global image owner.
        let (full_image, group_images) = self
            .stream_images
            .split_first_mut()
            .ok_or(StatusCode::GenericError)?;
        let inputs = StreamInputs::new(
            self.memory_manager,
            self.frame_dim,
            &self.cparams,
            do_color,
            groupwise,
        );
        let options = &mut self.stream_options[s];
        if s == 0 {
            return inputs.choose_transforms(full_image, options);
        }
        let params = GroupParams {
            rect: *rect,
            min_shift,
            max_shift,
            id: *stream,
        };
        inputs.prepare_group(
            full_image,
            &params,
            StreamSlot {
                image: &mut group_images[s - 1],
                options,
                gi_channel: &mut self.gi_channel[s],
            },
        )
    }

    /// The RunOnPool over `stream_params` that ends both ComputeEncodingData
    /// variants: every group stream copies its channels out of the global
    /// image and chooses its transforms. The streams write only their own
    /// image, options and channel list, so they run concurrently; the global
    /// stream, present only for a single group and then last, transforms the
    /// image the others read and therefore follows them.
    fn prepare_streams(
        &mut self,
        pool: Option<&ThreadPool>,
        do_color: bool,
        groupwise: bool,
    ) -> Status {
        let (full_image, group_images) = self
            .stream_images
            .split_first_mut()
            .ok_or(StatusCode::GenericError)?;
        let (global_options, group_options) = self
            .stream_options
            .split_first_mut()
            .ok_or(StatusCode::GenericError)?;
        let mut slots: Vec<Option<StreamSlot<'_>>> = group_images
            .iter_mut()
            .zip(group_options)
            .zip(self.gi_channel.iter_mut().skip(1))
            .map(|((image, options), gi_channel)| {
                Some(StreamSlot {
                    image,
                    options,
                    gi_channel,
                })
            })
            .collect();
        let mut global = None;
        let mut parts = Vec::with_capacity(self.stream_params.len());
        for params in &self.stream_params {
            match params.id.id(&self.frame_dim) {
                0 => global = Some(*params),
                // Stream ids are unique, so each slot is taken once.
                stream => parts.push((
                    params,
                    slots
                        .get_mut(stream - 1)
                        .and_then(Option::take)
                        .ok_or(StatusCode::GenericError)?,
                )),
            }
        }
        let inputs = StreamInputs::new(
            self.memory_manager,
            self.frame_dim,
            &self.cparams,
            do_color,
            groupwise,
        );
        let global_options = &*global_options;
        let full_image = &*full_image;
        let process_row = |(params, slot): (&GroupParams, StreamSlot<'_>),
                           _task: u32,
                           _thread: usize|
         -> Status {
            *slot.options = global_options.clone();
            inputs.prepare_group(full_image, params, slot)
        };
        run_on_pool_parts_no_init(pool, parts, &process_row)?;
        if let Some(params) = global {
            self.prepare_stream_params(
                &params.rect,
                params.min_shift,
                params.max_shift,
                &params.id,
                do_color,
                groupwise,
            )?;
        }
        Ok(())
    }

    pub fn compute_tree(&mut self, pool: Option<&ThreadPool>) -> Status {
        let mut multiplier_info: Vec<ModularMultiplierInfo> = Vec::new();
        if !self.quants.is_empty() {
            for stream_id in 0..self.stream_images.len() as u32 {
                let s = stream_id as usize;
                if stream_id > 0 && self.gi_channel[s].is_empty() {
                    continue;
                }
                let image = &self.stream_images[s];
                let options = &self.stream_options[s];
                for i in image.nb_meta_channels as u32..image.channel.len() as u32 {
                    let c = i as usize;
                    if image.channel[c].w > options.max_chan_size
                        || image.channel[c].h > options.max_chan_size
                    {
                        continue;
                    }
                    if stream_id > 0 && self.gi_channel[s].is_empty() {
                        continue;
                    }
                    let ch_id = if stream_id == 0 {
                        c
                    } else {
                        self.gi_channel[s][c - image.nb_meta_channels] as usize
                    };
                    let q = self.quants[ch_id];
                    if multiplier_info
                        .last()
                        .is_none_or(|last| last.range[1][0] != stream_id || last.multiplier != q)
                    {
                        multiplier_info.push(ModularMultiplierInfo {
                            range: [
                                [i, i.wrapping_add(1)],
                                [stream_id, stream_id.wrapping_add(1)],
                            ],
                            multiplier: q,
                        });
                    } else {
                        multiplier_info.last_mut().unwrap().range[0][1] = i.wrapping_add(1);
                    }
                }
            }
            super::base::libcpp_sort::sort_by(&mut multiplier_info, |a, b| {
                (a.range, a.multiplier) < (b.range, b.multiplier)
            });
            let mut new_num = 1;
            for i in 1..multiplier_info.len() {
                let cur = multiplier_info[i];
                let prev = &mut multiplier_info[new_num - 1];
                if prev.range[0] == cur.range[0]
                    && prev.multiplier == cur.multiplier
                    && prev.range[1][1] == cur.range[1][0]
                {
                    prev.range[1][1] = cur.range[1][1];
                } else {
                    multiplier_info[new_num] = cur;
                    new_num += 1;
                }
            }
            multiplier_info.resize(new_num, ModularMultiplierInfo::default());
        }
        if !self.cparams.custom_fixed_tree.is_empty() {
            self.tree = self.cparams.custom_fixed_tree.clone();
        } else if self.cparams.speed_tier < SpeedTier::Falcon || !self.cparams.modular_mode {
            let mut useful_splits = Vec::with_capacity(self.tree_splits.len());
            for chunk in 0..self.tree_splits.len() - 1 {
                let mut has_pixels = false;
                let streams = self.tree_splits[chunk]..self.tree_splits[chunk + 1];
                for image in &self.stream_images[streams] {
                    if !image.empty() {
                        has_pixels = true;
                    }
                }
                if has_pixels {
                    useful_splits.push(self.tree_splits[chunk]);
                }
            }
            if useful_splits.is_empty() {
                return Ok(());
            }
            useful_splits.push(*self.tree_splits.last().unwrap());
            let mut trees = vec![Tree::new(); useful_splits.len() - 1];
            let stream_images = &self.stream_images;
            let stream_options = &self.stream_options;
            let process_chunk = |tree: &mut Tree, chunk: u32, _thread: usize| -> Status {
                let chunk = chunk as usize;
                let mut start = useful_splits[chunk] as u32;
                let mut stop = useful_splits[chunk + 1] as u32;
                while start < stop && stream_images[start as usize].empty() {
                    start += 1;
                }
                while start < stop && stream_images[(stop - 1) as usize].empty() {
                    stop -= 1;
                }
                if stream_options[start as usize].tree_kind == TreeKind::Learn {
                    *tree =
                        learn_tree(stream_images, stream_options, start, stop, &multiplier_info)?;
                } else {
                    let mut total_pixels = 0usize;
                    for i in start..stop {
                        for ch in &stream_images[i as usize].channel {
                            total_pixels = total_pixels.wrapping_add(ch.w.wrapping_mul(ch.h));
                        }
                    }
                    total_pixels = total_pixels.max(1);
                    *tree = predefined_tree(
                        stream_options[start as usize].tree_kind,
                        total_pixels,
                        8,
                        0,
                    );
                }
                Ok(())
            };
            run_on_pool_parts_no_init(pool, trees.iter_mut().collect(), &process_chunk)?;
            self.tree.clear();
            merge_trees(
                &trees,
                &useful_splits,
                0,
                useful_splits.len() - 1,
                &mut self.tree,
            )?;
        } else {
            let mut total_pixels = 0usize;
            let mut max_bitdepth = 0;
            for img in &self.stream_images {
                max_bitdepth = max_bitdepth.max(img.bitdepth);
                for ch in &img.channel {
                    total_pixels = total_pixels.wrapping_add(ch.w.wrapping_mul(ch.h));
                }
            }
            self.tree = if self.cparams.speed_tier <= SpeedTier::Falcon {
                predefined_tree(
                    TreeKind::WPFixedDC,
                    total_pixels,
                    max_bitdepth,
                    self.stream_options[0].max_properties,
                )
            } else if self.cparams.speed_tier <= SpeedTier::Thunder {
                predefined_tree(
                    TreeKind::GradientFixedDC,
                    total_pixels,
                    max_bitdepth,
                    self.stream_options[0].max_properties,
                )
            } else {
                vec![PropertyDecisionNode::leaf(Predictor::GRADIENT, 0, 1)]
            };
        }
        self.tree_tokens.resize_with(1, Vec::new);
        self.tree_tokens[0].clear();
        let mut decoded_tree = Tree::new();
        tokenize_tree(&self.tree, &mut self.tree_tokens[0], &mut decoded_tree)?;
        if self.tree.len() != decoded_tree.len() {
            return Err(StatusCode::GenericError);
        }
        self.tree = decoded_tree;
        Ok(())
    }

    pub fn compute_tokens(&mut self, pool: Option<&ThreadPool>) -> Status {
        let num_streams = self.stream_images.len();
        self.stream_headers
            .resize_with(num_streams, GroupHeader::default);
        self.tokens.resize_with(num_streams, Vec::new);
        self.image_widths.resize(num_streams, 0);
        let tree = &self.tree;
        let parts = self
            .stream_images
            .iter()
            .zip(&self.stream_options)
            .zip(&mut self.stream_headers)
            .zip(&mut self.tokens)
            .zip(&mut self.image_widths)
            .collect();
        type Part<'p> = (
            (
                ((&'p Image, &'p ModularOptions), &'p mut GroupHeader),
                &'p mut Vec<Token>,
            ),
            &'p mut usize,
        );
        let process_stream = |((((image, options), header), tokens), width): Part<'_>,
                              stream_id: u32,
                              _thread: usize|
         -> Status {
            tokens.clear();
            modular_compress(
                image,
                options,
                stream_id as usize,
                tree,
                header,
                tokens,
                width,
            )
        };
        run_on_pool_parts_no_init(pool, parts, &process_stream)?;
        Ok(())
    }

    pub fn encode_global_info(
        &mut self,
        streaming_mode: bool,
        writer: &mut BitWriter,
        mut aux: Option<&mut AuxOut>,
    ) -> Status {
        let mut skip_rest = false;
        writer.with_max_bits(
            1,
            LayerType::ModularTree,
            aux.as_deref_mut(),
            |w, _| {
                if self.tree_tokens.is_empty() || self.tree_tokens[0].is_empty() {
                    w.write(1, 0);
                    skip_rest = true;
                } else {
                    w.write(1, 1);
                }
                Ok(())
            },
            false,
        )?;
        if skip_rest {
            return Ok(());
        }
        let mut params =
            HistogramParams::for_modular(&self.cparams, &self.extra_dc_precision, streaming_mode);
        {
            let mut tree_code = EntropyEncodingData::default();
            build_and_encode_histograms_in(
                self.memory_manager,
                &params,
                NUM_TREE_CONTEXTS,
                &mut self.tree_tokens,
                &mut tree_code,
                Some(writer),
                LayerType::ModularTree,
                aux.as_deref_mut(),
            )?;
            write_tokens_with_allotment(
                &self.tree_tokens[0],
                &tree_code,
                0,
                writer,
                LayerType::ModularTree,
                aux.as_deref_mut(),
            )?;
        }
        params.streaming_mode = streaming_mode;
        params.add_missing_symbols = streaming_mode;
        params.image_widths = self.image_widths.clone();
        build_and_encode_histograms_in(
            self.memory_manager,
            &params,
            self.tree.len().wrapping_add(1) / 2,
            &mut self.tokens,
            &mut self.code,
            Some(writer),
            LayerType::ModularGlobal,
            aux,
        )?;
        Ok(())
    }

    pub fn encode_stream(
        &mut self,
        writer: &mut BitWriter,
        aux: Option<&mut AuxOut>,
        layer: LayerType,
        stream: &ModularStreamId,
    ) -> Status {
        let s = stream.id(&self.frame_dim);
        let streams = PreparedStreams {
            images: &self.stream_images,
            options: &self.stream_options,
            tokens: &self.tokens,
            code: &self.code,
        };
        streams.encode(s, self.stream_headers.get_mut(s), writer, aux, layer)
    }

    /// The view of the prepared streams that concurrent section tasks share.
    pub(crate) fn stream_writer(&mut self) -> StreamWriter<'_> {
        StreamWriter {
            frame_dim: self.frame_dim,
            extra_dc_precision: &self.extra_dc_precision,
            ac_metadata_size: &self.ac_metadata_size,
            streams: PreparedStreams {
                images: &self.stream_images,
                options: &self.stream_options,
                tokens: &self.tokens,
                code: &self.code,
            },
            headers: self.stream_headers.iter_mut().map(Mutex::new).collect(),
        }
    }

    pub fn clear_stream_data(&mut self, stream: &ModularStreamId) {
        let mut empty_image = Image::empty_in(self.memory_manager);
        std::mem::swap(
            &mut self.stream_images[stream.id(&self.frame_dim)],
            &mut empty_image,
        );
    }
    pub fn clear_modular_stream_data(&mut self) {
        for i in 0..self.stream_params.len() {
            let stream = self.stream_params[i].id;
            self.clear_stream_data(&stream);
        }
        self.stream_params.clear();
    }
    pub fn compute_streaming_absolute_ac_group_id(
        &self,
        dc_group_id: usize,
        ac_group_id: usize,
        patch_dim: &FrameDimensions,
    ) -> usize {
        let dc_group_x = dc_group_id % self.frame_dim.xsize_dc_groups;
        let dc_group_y = dc_group_id / self.frame_dim.xsize_dc_groups;
        let ac_group_x = ac_group_id % patch_dim.xsize_groups;
        let ac_group_y = ac_group_id / patch_dim.xsize_groups;
        dc_group_x
            .wrapping_mul(8)
            .wrapping_add(ac_group_x)
            .wrapping_add(
                dc_group_y
                    .wrapping_mul(8)
                    .wrapping_add(ac_group_y)
                    .wrapping_mul(self.frame_dim.xsize_groups),
            )
    }
}

/// What the stream tasks of `prepare_streams` read, besides the global image:
/// the frame encoder's plain settings (`CompressParams` itself holds CMS and
/// callback pointers and is not `Sync`).
struct StreamInputs {
    memory_manager: MemoryManagerPtr,
    frame_dim: FrameDimensions,
    palette: PaletteParams,
    channel_colors_percent: f32,
    responsive: i32,
    colorspace: i32,
    color_transform: ColorTransform,
    speed_tier: SpeedTier,
    modular_part_is_lossless: bool,
    is_lossless: bool,
    no_fixed_tree: bool,
    do_color: bool,
    groupwise: bool,
}

/// What one group stream's task writes.
struct StreamSlot<'s> {
    image: &'s mut Image,
    options: &'s mut ModularOptions,
    gi_channel: &'s mut Vec<u32>,
}

impl StreamInputs {
    fn new(
        memory_manager: MemoryManagerPtr,
        frame_dim: FrameDimensions,
        cparams: &CompressParams<'_>,
        do_color: bool,
        groupwise: bool,
    ) -> Self {
        Self {
            memory_manager,
            frame_dim,
            palette: PaletteParams::new(cparams),
            channel_colors_percent: cparams.channel_colors_percent,
            responsive: cparams.responsive,
            colorspace: cparams.colorspace,
            color_transform: cparams.color_transform,
            speed_tier: cparams.speed_tier,
            modular_part_is_lossless: cparams.modular_part_is_lossless(),
            is_lossless: cparams.is_lossless(),
            no_fixed_tree: cparams.custom_fixed_tree.is_empty(),
            do_color,
            groupwise,
        }
    }

    /// PrepareStreamParams for a group stream.
    #[allow(clippy::needless_range_loop, reason = "Keep the source index loops.")]
    fn prepare_group(
        &self,
        full_image: &Image,
        params: &GroupParams,
        slot: StreamSlot<'_>,
    ) -> Status {
        let GroupParams {
            rect,
            min_shift,
            max_shift,
            ..
        } = *params;
        let groupwise = self.groupwise;
        let gi = slot.image;
        *gi = Image::create_in(
            self.memory_manager,
            rect.xsize(),
            rect.ysize(),
            full_image.bitdepth,
            0,
        )?;
        let mut c = full_image.nb_meta_channels;
        if !groupwise {
            while c < full_image.channel.len() {
                let fc = &full_image.channel[c];
                if fc.w > self.frame_dim.group_dim || fc.h > self.frame_dim.group_dim {
                    break;
                }
                c += 1;
            }
        }
        for c in c..full_image.channel.len() {
            let fc = &full_image.channel[c];
            let shift = fc.hshift.min(fc.vshift);
            if shift > max_shift {
                continue;
            }
            if shift < min_shift {
                continue;
            }
            let r = Rect::new_clamped(
                rect.x0() >> fc.hshift,
                rect.y0() >> fc.vshift,
                rect.xsize() >> fc.hshift,
                rect.ysize() >> fc.vshift,
                fc.w,
                fc.h,
            );
            if r.xsize() == 0 || r.ysize() == 0 {
                continue;
            }
            slot.gi_channel.push(c as u32);
            let mut gc = Channel::create_in(self.memory_manager, r.xsize(), r.ysize(), 0, 0)?;
            gc.hshift = fc.hshift;
            gc.vshift = fc.vshift;
            for y in 0..r.ysize() {
                gc.row_mut(y)[..r.xsize()]
                    .copy_from_slice(&fc.row(y + r.y0())[r.x0()..r.x0() + r.xsize()]);
            }
            gi.channel.push(gc);
        }
        if gi.channel.is_empty() {
            return Ok(());
        }
        if self.modular_part_is_lossless
            && self.responsive == 0
            && !self.palette.lossy_palette
            && self.speed_tier < SpeedTier::Cheetah
        {
            let (mut max_bitdepth, mut maxval) = (0, 0);
            try_palettes_with(
                gi,
                &mut max_bitdepth,
                &mut maxval,
                &self.palette,
                self.channel_colors_percent,
            )?;
        }
        self.choose_transforms(gi, slot.options)
    }

    /// PrepareStreamParams from the RCT search on.
    #[allow(clippy::needless_range_loop, reason = "Keep the source index loops.")]
    fn choose_transforms(&self, gi: &mut Image, options: &mut ModularOptions) -> Status {
        let do_color = self.do_color;
        if self.color_transform == ColorTransform::NONE
            && self.is_lossless
            && self.colorspace < 0
            && gi.channel.len().wrapping_sub(gi.nb_meta_channels) >= 3
            && self.responsive == 0
            && do_color
            && self.speed_tier <= SpeedTier::Hare
        {
            let mut nb_rcts_to_try = match self.speed_tier {
                SpeedTier::Lightning
                | SpeedTier::Thunder
                | SpeedTier::Falcon
                | SpeedTier::Cheetah => 0,
                SpeedTier::Hare => 4,
                SpeedTier::Wombat => 5,
                SpeedTier::Squirrel => 7,
                SpeedTier::Kitten => 9,
                SpeedTier::TectonicPlate | SpeedTier::Glacier | SpeedTier::Tortoise => 19,
            };
            let mut best_cost = f32::MAX;
            let mut best_rct = 0usize;
            let need_to_restore = nb_rcts_to_try > 1;
            let mut orig = Vec::with_capacity(3);
            for rct_type in [
                0usize, 6, 5, 10, 26, 40, 12, 19, 8, 4, 9, 15, 16, 17, 32, 33, 2, 1, 3,
            ] {
                if nb_rcts_to_try == 0 {
                    break;
                }
                nb_rcts_to_try -= 1;
                if rct_type == 0 {
                    best_cost = estimate_cost(gi)?;
                    for c in 0..3 {
                        let genuine = &mut gi.channel[gi.nb_meta_channels + c];
                        orig.push(Channel::create_in(
                            self.memory_manager,
                            genuine.w,
                            genuine.h,
                            genuine.hshift,
                            genuine.vshift,
                        )?);
                        std::mem::swap(&mut genuine.plane, &mut orig[c].plane);
                    }
                } else {
                    let begin = gi.nb_meta_channels;
                    let [r, g, b] = &mut gi.channel[begin..begin + 3] else {
                        unreachable!("source RCT search has three channels")
                    };
                    fwd_rct_channels([&orig[0], &orig[1], &orig[2]], [r, g, b], rct_type)?;
                    let cost = estimate_cost(gi)?;
                    if cost < best_cost {
                        best_rct = rct_type;
                        best_cost = cost;
                    }
                }
            }
            if need_to_restore {
                #[allow(
                    clippy::needless_range_loop,
                    reason = "Preserve source triplet indices and plane-swap order."
                )]
                for c in 0..3 {
                    std::mem::swap(
                        &mut gi.channel[gi.nb_meta_channels + c].plane,
                        &mut orig[c].plane,
                    );
                }
            }
            if best_rct != 0 {
                let mut sg = Transform::new(TransformId::RCT);
                sg.begin_c = gi.nb_meta_channels as u32;
                sg.rct_type = best_rct as u32;
                do_transform(gi, &sg, &weighted::Header::default(), false);
            }
        }
        let nb_wp_modes = if self.speed_tier <= SpeedTier::Tortoise {
            5
        } else if self.speed_tier <= SpeedTier::Kitten {
            2
        } else {
            1
        };
        if nb_wp_modes > 1 && self.no_fixed_tree && predictor_has_weighted(options.predictor) {
            let mut best_cost = f32::MAX;
            options.wp_mode = 0;
            for i in 0..nb_wp_modes {
                let cost = estimate_wp_cost(gi, i);
                if cost < best_cost {
                    best_cost = cost;
                    options.wp_mode = i as i32;
                }
            }
        }
        Ok(())
    }
}

/// What EncodeStream reads of the prepared streams.
struct PreparedStreams<'s> {
    images: &'s [Image],
    options: &'s [ModularOptions],
    tokens: &'s [Vec<Token>],
    code: &'s EntropyEncodingData,
}

/// The prepared streams as the section tasks of EncodeGroups share them.
/// Writing a header updates its `all_default` in place, as in the source. One
/// section writes each stream, so the header locks are never contended.
pub(crate) struct StreamWriter<'s> {
    frame_dim: FrameDimensions,
    pub(crate) extra_dc_precision: &'s [u8],
    pub(crate) ac_metadata_size: &'s [usize],
    streams: PreparedStreams<'s>,
    headers: Vec<Mutex<&'s mut GroupHeader>>,
}

impl StreamWriter<'_> {
    pub(crate) fn encode_stream(
        &self,
        writer: &mut BitWriter,
        aux: Option<&mut AuxOut>,
        layer: LayerType,
        stream: &ModularStreamId,
    ) -> Status {
        let s = stream.id(&self.frame_dim);
        let mut header = self
            .headers
            .get(s)
            .map(|header| header.lock().unwrap_or_else(PoisonError::into_inner));
        self.streams.encode(
            s,
            header.as_deref_mut().map(|h| &mut **h),
            writer,
            aux,
            layer,
        )
    }
}

impl PreparedStreams<'_> {
    /// `header` is the stream's, which exists once its tokens do.
    fn encode(
        &self,
        s: usize,
        header: Option<&mut GroupHeader>,
        writer: &mut BitWriter,
        mut aux: Option<&mut AuxOut>,
        layer: LayerType,
    ) -> Status {
        if self.images[s].channel.is_empty() {
            return Ok(());
        }
        if self.tokens.is_empty() {
            modular_generic_compress(&self.images[s], &self.options[s], writer, aux, layer, s)?;
        } else {
            let header = header.ok_or(StatusCode::GenericError)?;
            bundle::write(header, writer, layer, aux.as_deref_mut())?;
            write_tokens_with_allotment(&self.tokens[s], self.code, 0, writer, layer, aux)?;
        }
        Ok(())
    }
}

// The VarDCT DC and AC-metadata streams: AddVarDCTDC with QuantizeWP and
// QuantizeGradient, and AddACMetadata.
//
// Contraction map: the color-correlated DC residual `row[x] - quant_row_y[x]
// * (y_factor * cfl_factor)` is one front-end fmuladd site in each of the
// three 4:4:4 branches, fused on AArch64 and separate on x86-64. QuantizeWP's
// and QuantizeGradient's `value * inv_factor` and the later subtraction are
// separate statements.
const Q_DEADZONE: f32 = 0.62;

#[allow(clippy::too_many_arguments)] // Preserve the original function boundary.
fn quantize_wp(
    samples: &[i32],
    position: usize,
    onerow: usize,
    x: usize,
    y: usize,
    w: usize,
    wp_state: &mut weighted::State<'_>,
    value: f32,
    inv_factor: f32,
    has_outliers: &mut bool,
) -> i32 {
    let mut svalue = value * inv_factor;
    let pred = predict_no_tree_wp(
        w,
        PixelPosition::new(samples, position, onerow as isize),
        x as i32,
        y as i32,
        Predictor::WEIGHTED,
        wp_state,
    );
    svalue -= pred.guess as f32;
    if svalue > -Q_DEADZONE && svalue < Q_DEADZONE {
        svalue = 0.0;
    }
    let mut residual = 0i32;
    if svalue.is_nan() || svalue > i32::MAX as f32 || svalue < i32::MIN as f32 {
        *has_outliers = true;
    } else {
        residual = svalue.round() as i32;
    }
    if !(-2..=2).contains(&residual) {
        residual = ((svalue * 0.5).round() as i32).wrapping_mul(2);
    }
    residual.wrapping_add(pred.guess as i32)
}

#[allow(clippy::too_many_arguments)] // Preserve the original function boundary.
fn quantize_gradient(
    samples: &[i32],
    position: usize,
    onerow: usize,
    x: usize,
    y: usize,
    w: usize,
    value: f32,
    inv_factor: f32,
) -> i32 {
    let mut svalue = value * inv_factor;
    let pred = predict_no_tree_no_wp(
        w,
        PixelPosition::new(samples, position, onerow as isize),
        x as i32,
        y as i32,
        Predictor::GRADIENT,
    );
    svalue -= pred.guess as f32;
    if svalue > -Q_DEADZONE && svalue < Q_DEADZONE {
        svalue = 0.0;
    }
    let mut residual = svalue.round() as i32;
    if !(-2..=2).contains(&residual) {
        residual = ((svalue * 0.5).round() as i32).wrapping_mul(2);
    }
    residual.wrapping_add(pred.guess as i32)
}

/// `row - quant_y * factor`, one contracted expression in the source.
fn dc_residual(row: f32, quant_y: i32, factor: f32) -> f32 {
    mul_add_f32(-(quant_y as f32), factor, row)
}

impl ModularFrameEncoder<'_> {
    /// ModularFrameEncoder::AddVarDCTDC. `dc` holds the frame's DC values;
    /// the shared DC storage and quant_dc of `enc_state` receive the
    /// dequantized DC as in the source.
    #[allow(clippy::too_many_arguments)] // Preserve the original function boundary.
    #[expect(
        clippy::needless_range_loop,
        reason = "Keep the source sample index loops."
    )]
    pub fn add_var_dct_dc(
        &mut self,
        frame_header: &FrameHeader<'_>,
        dc: &Image3<f32>,
        r: Rect,
        group_index: usize,
        nl_dc: bool,
        enc_state: &mut PassesEncoderState<'_>,
        _jpeg_transcode: bool,
    ) -> Status {
        let memory_manager = dc.plane(0).memory_manager();
        self.extra_dc_precision[group_index] = u8::from(nl_dc);
        let mul = (1u32 << self.extra_dc_precision[group_index]) as f32;
        let mut has_outliers = false;

        let stream_id = ModularStreamId::var_dct_dc(group_index).id(&self.frame_dim);
        {
            let speed_tier = self.cparams.speed_tier;
            let decoding_speed_tier = self.cparams.decoding_speed_tier;
            let histogram_params = self.stream_options[0].histogram_params.clone();
            let options = &mut self.stream_options[stream_id];
            options.max_chan_size = 0xFFFFFF;
            options.predictor = Predictor::WEIGHTED;
            options.wp_tree_mode = TreeMode::WPOnly;
            if speed_tier >= SpeedTier::Squirrel {
                options.tree_kind = TreeKind::WPFixedDC;
            }
            if speed_tier < SpeedTier::Squirrel && !nl_dc {
                options.predictor = if speed_tier < SpeedTier::Kitten {
                    Predictor::VARIABLE
                } else {
                    Predictor::BEST
                };
                options.wp_tree_mode = TreeMode::Default;
                options.tree_kind = TreeKind::Learn;
            }
            if decoding_speed_tier >= 1 {
                options.tree_kind = TreeKind::GradientFixedDC;
            }
            options.histogram_params = histogram_params;
        }

        let mut image = Image::create_in(memory_manager, r.xsize(), r.ysize(), 8, 3)?;
        let (dc_factors, y_dc_step, inv_dc_steps) = {
            let quantizer = &enc_state.shared.quantizer;
            let matrices = &enc_state.shared.matrices;
            (
                *enc_state.shared.cmap.base().dc_factors(),
                quantizer.dc_step(matrices, 1),
                [
                    quantizer.inv_dc_step(matrices, 0),
                    quantizer.inv_dc_step(matrices, 1),
                    quantizer.inv_dc_step(matrices, 2),
                ],
            )
        };
        let tree_kind = self.stream_options[stream_id].tree_kind;
        let read_dc = |c: usize, y: usize| -> &[f32] { &dc.plane_row(c, r.y0() + y)[r.x0()..] };
        if nl_dc && tree_kind == TreeKind::GradientFixedDC {
            if !frame_header.chroma_subsampling.is_444() {
                return Err(StatusCode::GenericError);
            }
            for c in [1usize, 0, 2] {
                let inv_factor = inv_dc_steps[c] * mul;
                let y_factor = y_dc_step / mul;
                let cfl_factor = dc_factors[c];
                let ch = if c < 2 { c ^ 1 } else { c };
                let stride = image.channel[ch].plane.pixels_per_row() as usize;
                for y in 0..r.ysize() {
                    let row = read_dc(c, y);
                    for x in 0..r.xsize() {
                        let value = if c == 1 {
                            row[x]
                        } else {
                            let quant_y = image.channel[0].plane.row(y)[x];
                            dc_residual(row[x], quant_y, y_factor * cfl_factor)
                        };
                        let samples = image.channel[ch]
                            .plane
                            .pixels()
                            .ok_or(StatusCode::GenericError)?;
                        let v = quantize_gradient(
                            samples,
                            y * stride + x,
                            stride,
                            x,
                            y,
                            r.xsize(),
                            value,
                            inv_factor,
                        );
                        image.channel[ch].plane.row_mut(y)[x] = v;
                    }
                }
            }
        } else if nl_dc {
            if !frame_header.chroma_subsampling.is_444() {
                return Err(StatusCode::GenericError);
            }
            for c in [1usize, 0, 2] {
                let inv_factor = inv_dc_steps[c] * mul;
                let y_factor = y_dc_step / mul;
                let cfl_factor = dc_factors[c];
                let header = weighted::Header::default();
                let mut wp_state = weighted::State::new(&header, r.xsize(), r.ysize());
                let ch = if c < 2 { c ^ 1 } else { c };
                let stride = image.channel[ch].plane.pixels_per_row() as usize;
                for y in 0..r.ysize() {
                    let row = read_dc(c, y);
                    for x in 0..r.xsize() {
                        let value = if c == 1 {
                            row[x]
                        } else {
                            let quant_y = image.channel[0].plane.row(y)[x];
                            dc_residual(row[x], quant_y, y_factor * cfl_factor)
                        };
                        let samples = image.channel[ch]
                            .plane
                            .pixels()
                            .ok_or(StatusCode::GenericError)?;
                        let v = quantize_wp(
                            samples,
                            y * stride + x,
                            stride,
                            x,
                            y,
                            r.xsize(),
                            &mut wp_state,
                            value,
                            inv_factor,
                            &mut has_outliers,
                        );
                        image.channel[ch].plane.row_mut(y)[x] = v;
                        wp_state.update_errors(i64::from(v), x, y, r.xsize());
                    }
                }
            }
        } else if frame_header.chroma_subsampling.is_444() {
            for c in [1usize, 0, 2] {
                let inv_factor = inv_dc_steps[c] * mul;
                let y_factor = y_dc_step / mul;
                let cfl_factor = dc_factors[c];
                let ch = if c < 2 { c ^ 1 } else { c };
                for y in 0..r.ysize() {
                    let row = read_dc(c, y);
                    for x in 0..r.xsize() {
                        let v = if c == 1 {
                            (row[x] * inv_factor).round() as i32
                        } else {
                            let quant_y = image.channel[0].plane.row(y)[x];
                            (dc_residual(row[x], quant_y, y_factor * cfl_factor) * inv_factor)
                                .round() as i32
                        };
                        image.channel[ch].plane.row_mut(y)[x] = v;
                    }
                }
            }
        } else {
            for c in [1usize, 0, 2] {
                let hs = frame_header.chroma_subsampling.h_shift(c);
                let vs = frame_header.chroma_subsampling.v_shift(c);
                let rect = Rect::new(r.x0() >> hs, r.y0() >> vs, r.xsize() >> hs, r.ysize() >> vs);
                let inv_factor = inv_dc_steps[c] * mul;
                let ys = rect.ysize();
                let xs = rect.xsize();
                let ch = &mut image.channel[if c < 2 { c ^ 1 } else { c }];
                ch.w = xs;
                ch.h = ys;
                ch.shrink()?;
                for y in 0..ys {
                    let row = &dc.plane_row(c, rect.y0() + y)[rect.x0()..];
                    let quant_row = ch.plane.row_mut(y);
                    for x in 0..xs {
                        quant_row[x] = (row[x] * inv_factor).round() as i32;
                    }
                }
            }
        }

        if has_outliers {
            return Err(StatusCode::GenericError);
        }

        let mul_dc = *enc_state.shared.quantizer.mul_dc();
        let shared = &mut enc_state.shared;
        dequant_dc(
            r,
            &mut shared.dc_storage,
            &mut shared.quant_dc,
            &image,
            &mul_dc,
            (1.0f64 / f64::from(mul)) as f32,
            &dc_factors,
            &frame_header.chroma_subsampling,
            &shared.block_ctx_map,
        );
        self.stream_images[stream_id] = image;
        Ok(())
    }

    /// ModularFrameEncoder::AddACMetadata.
    pub fn add_ac_metadata(
        &mut self,
        r: Rect,
        group_index: usize,
        jpeg_transcode: bool,
        enc_state: &mut PassesEncoderState<'_>,
    ) -> Status {
        let memory_manager = enc_state.shared.memory_manager();
        let stream_id = ModularStreamId::ac_metadata(group_index).id(&self.frame_dim);
        {
            let speed_tier = self.cparams.speed_tier;
            let force_cfl = self.cparams.force_cfl_jpeg_recompression;
            let histogram_params = self.stream_options[0].histogram_params.clone();
            let options = &mut self.stream_options[stream_id];
            options.max_chan_size = 0xFFFFFF;
            if options.predictor != Predictor::WEIGHTED {
                options.wp_tree_mode = TreeMode::NoWP;
            }
            if jpeg_transcode {
                options.tree_kind = TreeKind::JpegTranscodeACMeta;
            } else if speed_tier >= SpeedTier::Falcon {
                options.tree_kind = TreeKind::FalconACMeta;
            } else if speed_tier > SpeedTier::Kitten {
                options.tree_kind = TreeKind::ACMeta;
            }
            // If we are using a non-constant CfL field, and are in a slow enough mode,
            // re-enable tree computation for it.
            if speed_tier < SpeedTier::Squirrel && force_cfl {
                options.tree_kind = TreeKind::Learn;
            }
            options.histogram_params = histogram_params;
        }
        // YToX, YToB, ACS + QF, EPF
        let mut image = Image::create_in(memory_manager, r.xsize(), r.ysize(), 8, 4)?;
        let cr = Rect::new(
            r.x0() >> 3,
            r.y0() >> 3,
            (r.xsize() + 7) >> 3,
            (r.ysize() + 7) >> 3,
        );
        image.channel[0] = Channel::create_in(memory_manager, cr.xsize(), cr.ysize(), 3, 3)?;
        image.channel[1] = Channel::create_in(memory_manager, cr.xsize(), cr.ysize(), 3, 3)?;
        image.channel[2] = Channel::create_in(memory_manager, r.xsize() * r.ysize(), 2, 0, 0)?;
        let shared = &enc_state.shared;
        for (ch, map) in [(0usize, &shared.cmap.ytox_map), (1, &shared.cmap.ytob_map)] {
            let plane = &mut image.channel[ch].plane;
            if (cr.xsize(), cr.ysize()) != (plane.xsize(), plane.ysize()) {
                return Err(StatusCode::GenericError);
            }
            for y in 0..cr.ysize() {
                let from = &map.row(cr.y0() + y)[cr.x0()..];
                let to = plane.row_mut(y);
                for x in 0..cr.xsize() {
                    // ConvertPlaneAndClamp<int8_t, int32_t>: every source
                    // value is in range.
                    to[x] = i32::from(from[x]);
                }
            }
        }
        let mut num = 0usize;
        for y in 0..r.ysize() {
            let row_acs = shared.ac_strategy.const_rect_row(r, y);
            let row_qf = &shared.raw_quant_field.row(r.y0() + y)[r.x0()..];
            let row_epf = &shared.epf_sharpness.row(r.y0() + y)[r.x0()..];
            for x in 0..r.xsize() {
                image.channel[3].plane.row_mut(y)[x] = i32::from(row_epf[x]);
                let acs = row_acs.get(x);
                if !acs.is_first_block() {
                    continue;
                }
                image.channel[2].plane.row_mut(0)[num] = i32::from(acs.raw_strategy());
                image.channel[2].plane.row_mut(1)[num] = row_qf[x].wrapping_sub(1);
                num += 1;
            }
        }
        image.channel[2].w = num;
        self.ac_metadata_size[group_index] = num;
        self.stream_images[stream_id] = image;
        Ok(())
    }
}

fn source_i32(value: f64) -> i32 {
    assert!(
        value.trunc() >= i32::MIN as f64 && value.trunc() <= i32::MAX as f64,
        "source palette float-to-int conversion must be defined"
    );
    value as i32
}

pub fn merge_trees(
    trees: &[Tree],
    tree_splits: &[usize],
    begin: usize,
    end: usize,
    tree: &mut Tree,
) -> Status {
    if trees.len().wrapping_add(1) != tree_splits.len() || end <= begin || end > trees.len() {
        return Err(StatusCode::GenericError);
    }
    if end == begin.wrapping_add(1) {
        let sz = tree.len();
        tree.extend_from_slice(&trees[begin]);
        for node in &mut tree[sz..] {
            node.lchild = (node.lchild as usize).wrapping_add(sz) as u32;
            node.rchild = (node.rchild as usize).wrapping_add(sz) as u32;
        }
        return Ok(());
    }
    let mid = begin.wrapping_add(end) / 2;
    let splitval = tree_splits[mid].wrapping_sub(1);
    let cur = tree.len();
    tree.push(PropertyDecisionNode::new(
        1,
        splitval as i32,
        0,
        0,
        Predictor::ZERO,
        0,
        1,
    ));
    tree[cur].lchild = tree.len() as u32;
    merge_trees(trees, tree_splits, mid, end, tree)?;
    tree[cur].rchild = tree.len() as u32;
    merge_trees(trees, tree_splits, begin, mid, tree)?;
    Ok(())
}

/// Quantize the complete plane, preserving source division and valid signed
/// arithmetic preconditions, even when the channel's logical dimensions differ.
pub fn quantize_channel(ch: &mut Channel, q: i32) {
    if q == 1 {
        return;
    }
    for y in 0..ch.plane.ysize() {
        for x in 0..ch.plane.xsize() {
            let value = &mut ch.plane.row_mut(y)[x];
            *value = if *value < 0 {
                -((-*value + q / 2) / q) * q
            } else {
                ((*value + q / 2) / q) * q
            };
        }
    }
}

pub fn estimate_wp_cost(img: &Image, i: usize) -> f32 {
    let mut extra_bits = 0usize;
    let mut histo_cost = 0.0f32;
    let config = HybridUintConfig::default();
    const CUTOFFS: [i32; 33] = [
        -500, -392, -255, -191, -127, -95, -63, -47, -31, -23, -15, -11, -7, -4, -3, -1, 0, 1, 3,
        5, 7, 11, 15, 23, 31, 47, 63, 95, 127, 191, 255, 392, 500,
    ];
    let mut histo: [Histogram; 34] = std::array::from_fn(|_| Histogram::default());
    let mut wp_header = weighted::Header::default();
    weighted::predictor_mode(i as i32, &mut wp_header);
    for ch in &img.channel {
        let mut wp_state = weighted::State::new(&wp_header, ch.w, ch.h);
        let mut properties = vec![0];
        let mut unhealthy = false;
        for y in 0..ch.h {
            let row = ch.row(y);
            for x in 0..ch.w {
                let left = if x != 0 {
                    row[x - 1]
                } else if y != 0 {
                    ch.row(y - 1)[x]
                } else {
                    0
                } as i64;
                let top = if y != 0 {
                    ch.row(y - 1)[x] as i64
                } else {
                    left
                };
                let topleft = if x != 0 && y != 0 {
                    ch.row(y - 1)[x - 1] as i64
                } else {
                    left
                };
                let topright = if x + 1 < ch.w && y != 0 {
                    ch.row(y - 1)[x + 1] as i64
                } else {
                    top
                };
                let toptop = if y > 1 { ch.row(y - 2)[x] as i64 } else { top };
                let guess = wp_state.predict::<true>(
                    x,
                    y,
                    ch.w,
                    top,
                    left,
                    topright,
                    topleft,
                    toptop,
                    Some(&mut properties),
                    0,
                ) as i32;
                let mut ctx = 0;
                for c in CUTOFFS {
                    ctx += usize::from(c >= properties[0]);
                }
                let (res, overflow) = row[x].overflowing_sub(guess);
                unhealthy |= overflow;
                let (token, nbits, _) = config.encode(pack_signed(res));
                histo[ctx].add(token as usize);
                extra_bits = extra_bits.wrapping_add(nbits as usize);
                wp_state.update_errors(row[x] as i64, x, y, ch.w);
            }
        }
        if unhealthy {
            return f32::MAX;
        }
        for h in &mut histo {
            histo_cost += h.shannon_entropy();
            h.clear();
        }
    }
    histo_cost + extra_bits as f32
}

#[allow(
    clippy::needless_bool,
    reason = "Keep the source's early-return shape."
)]
pub fn do_transform(
    image: &mut Image,
    tr: &Transform,
    wp_header: &weighted::Header,
    force_jxlart: bool,
) -> bool {
    let mut t = tr.clone();
    let did_it = if force_jxlart {
        if t.meta_apply(image).is_err() {
            return false;
        }
        true
    } else {
        transform_forward(&mut t, image, wp_header).is_ok()
    };
    if did_it {
        image.transform.push(t);
    }
    did_it
}

pub fn maybe_do_transform(
    image: &mut Image,
    tr: &Transform,
    cparams: &CompressParams<'_>,
    wp_header: &weighted::Header,
    cost_before: f32,
    force_jxlart: bool,
) -> StatusOr<bool> {
    maybe_do_transform_at(
        image,
        tr,
        cparams.speed_tier,
        wp_header,
        cost_before,
        force_jxlart,
    )
}

fn maybe_do_transform_at(
    image: &mut Image,
    tr: &Transform,
    speed_tier: SpeedTier,
    wp_header: &weighted::Header,
    cost_before: f32,
    force_jxlart: bool,
) -> StatusOr<bool> {
    if force_jxlart || speed_tier >= SpeedTier::Squirrel {
        return Ok(do_transform(image, tr, wp_header, force_jxlart));
    }
    let mut did_it = do_transform(image, tr, wp_header, false);
    if did_it {
        let cost_after = estimate_cost(image)?;
        if cost_after > cost_before {
            let t = image
                .transform
                .last()
                .expect("successful source transform pushed an entry")
                .clone();
            if t.inverse(image, wp_header, None).is_err() {
                return Ok(false);
            }
            image.transform.pop();
            did_it = false;
        }
    }
    Ok(did_it)
}

pub fn try_palettes(
    gi: &mut Image,
    max_bitdepth: &mut i32,
    maxval: &mut i32,
    cparams: &CompressParams<'_>,
    channel_colors_percent: f32,
) -> Status {
    try_palettes_with(
        gi,
        max_bitdepth,
        maxval,
        &PaletteParams::new(cparams),
        channel_colors_percent,
    )
}

/// The CompressParams fields `try_palettes` reads: `CompressParams` holds CMS
/// and callback pointers, so concurrent stream tasks cannot share it.
struct PaletteParams {
    palette_colors: i32,
    lossy_palette: bool,
    speed_tier: SpeedTier,
    zero_tokens: bool,
}
impl PaletteParams {
    fn new(cparams: &CompressParams<'_>) -> Self {
        Self {
            palette_colors: cparams.palette_colors,
            lossy_palette: cparams.lossy_palette,
            speed_tier: cparams.speed_tier,
            zero_tokens: cparams.options.zero_tokens,
        }
    }
}

fn try_palettes_with(
    gi: &mut Image,
    max_bitdepth: &mut i32,
    maxval: &mut i32,
    cparams: &PaletteParams,
    channel_colors_percent: f32,
) -> Status {
    let mut cost_before = 0.0f32;
    let mut did_palette = 0usize;
    let nb_pixels = gi.channel[0].w.wrapping_mul(gi.channel[0].h) as f32;
    let nb_chans = gi.channel.len().wrapping_sub(gi.nb_meta_channels) as i32;
    let arbitrary_bpp_estimate = 0.2f32 * gi.bitdepth as f32 * nb_chans as f32;
    if cparams.palette_colors != 0 || cparams.lossy_palette {
        cost_before = if cparams.speed_tier <= SpeedTier::Squirrel {
            estimate_cost(gi)?
        } else {
            nb_pixels * arbitrary_bpp_estimate
        };
        if nb_chans > 1 {
            let mut t = Transform::new(TransformId::PALETTE);
            t.begin_c = gi.nb_meta_channels as u32;
            t.num_c = nb_chans as u32;
            assert_ne!(
                cparams.palette_colors,
                i32::MIN,
                "source palette abs must be defined"
            );
            t.nb_colors =
                source_i32((mul_add_f32(cost_before, 0.0005, nb_pixels / 128.0) + 128.0) as f64)
                    .min(cparams.palette_colors.abs()) as u32;
            t.ordered_palette = cparams.palette_colors >= 0;
            t.lossy_palette = cparams.lossy_palette && t.num_c == 3;
            if t.lossy_palette {
                t.predictor = Predictor::AVERAGE4;
            }
            did_palette = usize::from(maybe_do_transform_at(
                gi,
                &t,
                cparams.speed_tier,
                &weighted::Header::default(),
                cost_before,
                cparams.zero_tokens,
            )?);
        }
        if did_palette == 0 && nb_chans > 3 {
            let mut t = Transform::new(TransformId::PALETTE);
            t.begin_c = gi.nb_meta_channels as u32;
            t.num_c = (nb_chans - 1) as u32;
            assert_ne!(
                cparams.palette_colors,
                i32::MIN,
                "source palette abs must be defined"
            );
            t.nb_colors =
                source_i32((mul_add_f32(cost_before, 0.0005, nb_pixels / 128.0) + 128.0) as f64)
                    .min(cparams.palette_colors.abs()) as u32;
            t.ordered_palette = cparams.palette_colors >= 0;
            t.lossy_palette = cparams.lossy_palette;
            if t.lossy_palette {
                t.predictor = Predictor::AVERAGE4;
            }
            did_palette = usize::from(maybe_do_transform_at(
                gi,
                &t,
                cparams.speed_tier,
                &weighted::Header::default(),
                cost_before,
                cparams.zero_tokens,
            )?);
        }
    }
    if channel_colors_percent > 0.0 {
        let nb_channels = gi
            .channel
            .len()
            .wrapping_sub(gi.nb_meta_channels)
            .wrapping_sub(did_palette);
        let orig_bitdepth = *max_bitdepth;
        *max_bitdepth = 0;
        if nb_channels > 0 && (did_palette != 0 || cost_before == 0.0) {
            cost_before = if cparams.speed_tier < SpeedTier::Squirrel {
                estimate_cost(gi)?
            } else {
                0.0
            };
        }
        for i in did_palette..nb_channels.wrapping_add(did_palette) {
            let (mut min, mut max) = (0, 0);
            compute_minmax(
                &gi.channel[gi.nb_meta_channels + i],
                Some(&mut min),
                Some(&mut max),
            );
            let colors = max as i64 - min as i64 + 1;
            let mut t = Transform::new(TransformId::PALETTE);
            t.begin_c = i.wrapping_add(gi.nb_meta_channels) as u32;
            t.num_c = 1;
            t.nb_colors = source_i32((nb_pixels / 16.0) as f64).min(source_i32(
                channel_colors_percent as f64 / 100.0 * colors as f64,
            )) as u32;
            let did_ch_palette = maybe_do_transform_at(
                gi,
                &t,
                cparams.speed_tier,
                &weighted::Header::default(),
                cost_before,
                false,
            )?;
            if did_ch_palette {
                compute_minmax(
                    &gi.channel[gi.nb_meta_channels + i],
                    Some(&mut min),
                    Some(&mut max),
                );
                if max < *maxval {
                    *maxval = max;
                }
                let ch_bitdepth = if max > 0 {
                    ceil_log2_nonzero(max as u32) as i32
                } else {
                    0
                };
                if ch_bitdepth > *max_bitdepth {
                    *max_bitdepth = ch_bitdepth;
                }
            } else {
                *max_bitdepth = orig_bitdepth;
            }
        }
    }
    Ok(())
}

/// Convert normalized integer samples or exactly representable custom floats.
///
/// Both rows must contain `xsize` samples. Integer conversion requires finite
/// products whose rounded, truncated result fits i32. Custom floats other than
/// binary32 require 1..=8 exponent bits and 0..=23 mantissa bits.
pub fn float_to_int(
    row_in: &[f32],
    row_out: &mut [i32],
    xsize: usize,
    bits: u32,
    exp_bits: u32,
    fp: bool,
    dfactor: f64,
) -> Status {
    if bits > 32 {
        return Err(StatusCode::GenericError);
    }
    if !fp {
        assert!(row_in.len() >= xsize && row_out.len() >= xsize);
        if bits > 22 {
            for x in 0..xsize {
                let value = mul_add_f64(
                    row_in[x] as f64,
                    dfactor,
                    if row_in[x] < 0.0 { -0.5 } else { 0.5 },
                );
                assert!(value.trunc() >= i32::MIN as f64 && value.trunc() <= i32::MAX as f64);
                row_out[x] = value as i32;
            }
        } else {
            let factor = dfactor as f32;
            // The range check covers the row at once, so that the loop has no
            // exit and vectorizes. 2^31 is the first f32 above i32::MAX, and
            // the comparisons reject NaN.
            let mut in_range = true;
            for (out, &sample) in row_out[..xsize].iter_mut().zip(&row_in[..xsize]) {
                let value = mul_add_f32(sample, factor, if sample < 0.0 { -0.5 } else { 0.5 });
                in_range &= (-2_147_483_648.0..2_147_483_648.0).contains(&value);
                *out = value as i32;
            }
            assert!(in_range);
        }
        return Ok(());
    }
    if bits == 32 {
        if exp_bits != 8 {
            return Err(StatusCode::GenericError);
        }
        assert!(row_in.len() >= xsize && row_out.len() >= xsize);
        for x in 0..xsize {
            row_out[x] = row_in[x].to_bits() as i32;
        }
        return Ok(());
    }
    if bits == 0 {
        return Err(StatusCode::GenericError);
    }
    assert!((1..=8).contains(&exp_bits) && bits > exp_bits && bits - exp_bits - 1 <= 23);
    let exp_bias = (1i32 << (exp_bits - 1)) - 1;
    let max_exp = (1i32 << exp_bits) - 1;
    let sign = 1u32 << (bits - 1);
    let mant_bits = (bits - exp_bits - 1) as i32;
    let mant_shift = 23 - mant_bits;
    assert!(row_in.len() >= xsize && row_out.len() >= xsize);
    for x in 0..xsize {
        let mut f = row_in[x].to_bits();
        let signbit = f >> 31;
        f &= 0x7fff_ffff;
        if f == 0 {
            row_out[x] = if signbit != 0 { sign as i32 } else { 0 };
            continue;
        }
        let mut exp = (f >> 23) as i32 - 127;
        let mut mantissa = (f & 0x007f_ffff) as i32;
        if exp == 128 {
            f = if signbit != 0 { sign } else { 0 };
            f |= (((1i32 << exp_bits) - 1) << mant_bits) as u32;
            f |= (mantissa >> mant_shift) as u32;
            row_out[x] = f as i32;
            continue;
        }
        exp += exp_bias;
        if exp <= 0 {
            mantissa |= 0x0080_0000;
            if exp < -mant_bits {
                return Err(StatusCode::GenericError);
            }
            mantissa >>= 1 - exp;
            exp = 0;
        }
        if exp >= max_exp {
            return Err(StatusCode::GenericError);
        }
        if mantissa & ((1 << mant_shift) - 1) != 0 {
            return Err(StatusCode::GenericError);
        }
        mantissa >>= mant_shift;
        f = if signbit != 0 { sign } else { 0 };
        f |= (exp << mant_bits) as u32;
        f |= mantissa as u32;
        row_out[x] = f as i32;
    }
    Ok(())
}

impl<'a> ModularFrameEncoder<'a> {
    /// Complete `ModularFrameEncoder::ComputeEncodingData` from
    /// `lib/jxl/enc_modular.cc`, supporting both `do_color = true` (Modular
    /// frames, lossless and lossy, integer, float, XYB, Squeeze, palettes,
    /// RCT, patches, Gaborish) and `do_color = false` (extra channels of
    /// VarDCT frames), one-shot and streaming (`groupwise`).
    ///
    /// # Safety
    /// `cms` callbacks and opaque pointers must satisfy `cms_interface.h` for
    /// the duration of this call.
    #[expect(
        clippy::too_many_arguments,
        reason = "Preserve the source's ComputeEncodingData parameters"
    )]
    pub unsafe fn compute_encoding_data(
        &mut self,
        frame_header: &FrameHeader<'_>,
        metadata: &super::image_metadata::ImageMetadata,
        color: &mut Image3<f32>,
        extra_channels: &[Plane<f32>],
        group_rect: Rect,
        patch_dim: &FrameDimensions,
        frame_area_rect: Rect,
        enc_state: &mut PassesEncoderState<'a>,
        cms: &JxlCmsInterface,
        pool: Option<&ThreadPool>,
        aux_out: Option<&mut AuxOut>,
        do_color: bool,
    ) -> FrameResult {
        let groupwise = enc_state.streaming_mode;

        if do_color && frame_header.loop_filter.gab && !groupwise {
            // C++ literal `0.9908511000000001f` rounds to `0.9908511_f32`.
            let w = 0.9908511_f32;
            let weights = [w, w, w];
            gaborish_inverse(
                color,
                Rect::new(0, 0, color.xsize(), color.ysize()),
                &weights,
                pool,
            )?;
        }

        if do_color
            && metadata.bit_depth.bits_per_sample <= 16
            && self.cparams.speed_tier < SpeedTier::Cheetah
            && self.cparams.decoding_speed_tier < 2
            && !groupwise
        {
            let is_xyb = self.cparams.color_transform == ColorTransform::XYB;
            // SAFETY: Caller guarantees `cms` upholds `cms_interface.h`.
            unsafe { find_best_patch_dictionary(color, enc_state, cms, None, aux_out, is_xyb) }?;
            let patches = enc_state.shared.image_features.patches.borrow();
            let references = enc_state.shared.reference_frames.borrow();
            PatchDictionaryEncoder::subtract_from(&patches, &references, color)?;
        }

        if self.cparams.custom_splines.has_any() {
            enc_state
                .shared
                .image_features
                .splines
                .borrow_mut()
                .set_data(self.cparams.custom_splines);
        }

        // Convert ImageBundle to modular Image object
        let xsize = patch_dim.xsize;
        let ysize = patch_dim.ysize;

        let gray_none = metadata.color_encoding.is_gray()
            && self.cparams.color_transform == ColorTransform::NONE;
        let mut nb_chans = if !do_color {
            0usize
        } else if gray_none {
            1usize
        } else {
            3usize
        };
        nb_chans += extra_channels.len();

        let fp = metadata.bit_depth.floating_point_sample
            && self.cparams.color_transform != ColorTransform::XYB;

        // bits_per_sample is just metadata for XYB images.
        if metadata.bit_depth.bits_per_sample >= 32
            && do_color
            && self.cparams.color_transform != ColorTransform::XYB
            && ((metadata.bit_depth.bits_per_sample == 32 && !fp)
                || metadata.bit_depth.bits_per_sample > 32)
        {
            return Err(StatusCode::GenericError);
        }

        // in the non-float case, there is an implicit 0 sign bit
        let mut max_bitdepth = if do_color {
            metadata.bit_depth.bits_per_sample as i32 + i32::from(!fp)
        } else {
            0
        };
        self.stream_images[0] = Image::create_in(
            self.memory_manager,
            xsize,
            ysize,
            metadata.bit_depth.bits_per_sample as i32,
            nb_chans as i32,
        )?;
        if self.cparams.color_transform == ColorTransform::XYB && self.cparams.modular_mode {
            let mut enc_factors = [65536.0f32, 4096.0f32, 4096.0f32];
            if self.cparams.butteraugli_distance > 0.0 && self.cparams.responsive == 0 {
                // quantize XYB here and then treat it as a lossless image
                enc_factors[0] *=
                    1.0f32 / mul_add_f32(23.0, self.cparams.butteraugli_distance, 1.0);
                enc_factors[1] *=
                    1.0f32 / mul_add_f32(14.0, self.cparams.butteraugli_distance, 1.0);
                enc_factors[2] *=
                    1.0f32 / mul_add_f32(14.0, self.cparams.butteraugli_distance, 1.0);
                self.cparams.butteraugli_distance = 0.0;
            }
            if self.cparams.manual_xyb_factors.len() == 3 {
                let manual = [
                    self.cparams.manual_xyb_factors[0],
                    self.cparams.manual_xyb_factors[1],
                    self.cparams.manual_xyb_factors[2],
                ];
                dequant_matrices_set_custom_dc_in(
                    self.memory_manager,
                    &mut enc_state.shared.matrices,
                    &manual,
                )?;
            } else {
                dequant_matrices_set_custom_dc_in(
                    self.memory_manager,
                    &mut enc_state.shared.matrices,
                    &enc_factors,
                )?;
                max_bitdepth = 12;
            }
        }
        let bitdepth = self.stream_images[0].bitdepth;
        let mut maxval: i32 = if bitdepth < 32 {
            ((1u32 << bitdepth) - 1) as i32
        } else {
            0
        };
        let mut c = 0usize;
        if do_color {
            while c < 3 {
                if gray_none && c != 0 {
                    c += 1;
                    continue;
                }
                let mut c_out = c;
                // XYB is encoded as YX(B-Y)
                if self.cparams.color_transform == ColorTransform::XYB && c < 2 {
                    c_out = 1 - c_out;
                }
                let factor = if self.cparams.color_transform == ColorTransform::XYB {
                    f64::from(enc_state.shared.matrices.inv_dc_quant(c))
                } else {
                    f64::from(maxval)
                };
                if c == 2 && self.cparams.color_transform == ColorTransform::XYB {
                    if fp {
                        return Err(StatusCode::GenericError);
                    }
                    let (before, after) = self.stream_images[0].channel.split_at_mut(c_out);
                    let ch_y = &before[0];
                    let ch_out = &mut after[0];
                    for y in 0..ysize {
                        let row_in = color.plane_row(c, y);
                        let row_y = ch_y.row(y);
                        let row_out = ch_out.row_mut(y);
                        for x in 0..xsize {
                            let val = mul_add_f64(f64::from(row_in[x]), factor, 0.5) as i32;
                            row_out[x] = val.wrapping_sub(row_y[x]);
                        }
                    }
                } else {
                    let bits = metadata.bit_depth.bits_per_sample;
                    let exp_bits = metadata.bit_depth.exponent_bits_per_sample;
                    let ch = &mut self.stream_images[0].channel[c_out];
                    ch.hshift = frame_header.chroma_subsampling.h_shift(c) as i32;
                    ch.vshift = frame_header.chroma_subsampling.v_shift(c) as i32;
                    let xsize_shifted = xsize.div_ceil(1 << ch.hshift);
                    let ysize_shifted = ysize.div_ceil(1 << ch.vshift);
                    ch.shrink_to(xsize_shifted as i32, ysize_shifted as i32)?;
                    let process_row = |row_out: &mut [i32], task: u32, _thread: usize| -> Status {
                        let y = task as usize;
                        let row_in = &color.plane_row(c, y + group_rect.y0())[group_rect.x0()..];
                        float_to_int(row_in, row_out, xsize_shifted, bits, exp_bits, fp, factor)
                    };
                    let rows = ch.plane.split_rows_mut(0, ysize_shifted);
                    run_on_pool_parts_no_init(pool, rows, &process_row)?;
                }
                c += 1;
            }
            if gray_none {
                c = 1;
            }
        }

        for (ec, extra) in extra_channels.iter().enumerate() {
            let eci = &metadata.extra_channel_info[ec];
            let ecups = frame_header.extra_channel_upsampling[ec] as usize;
            let ch = &mut self.stream_images[0].channel[c];
            ch.shrink_to(
                patch_dim.xsize_upsampled.div_ceil(ecups) as i32,
                patch_dim.ysize_upsampled.div_ceil(ecups) as i32,
            )?;
            ch.hshift =
                ceil_log2_nonzero(ecups) as i32 - ceil_log2_nonzero(frame_header.upsampling) as i32;
            ch.vshift = ch.hshift;
            let bits = eci.bit_depth.bits_per_sample;
            let exp_bits = eci.bit_depth.exponent_bits_per_sample;
            let ec_fp = eci.bit_depth.floating_point_sample;
            let factor = if ec_fp {
                1.0
            } else if bits < 32 {
                f64::from((1u32 << bits) - 1)
            } else {
                0.0
            };
            if bits as i32 + i32::from(!ec_fp) > max_bitdepth {
                max_bitdepth = bits as i32 + i32::from(!ec_fp);
            }
            let width = ch.plane.xsize();
            let process_row = |row_out: &mut [i32], task: u32, _thread: usize| -> Status {
                let y = task as usize;
                let row_in = &extra.row(y + group_rect.y0())[group_rect.x0()..];
                float_to_int(row_in, row_out, width, bits, exp_bits, ec_fp, factor)
            };
            let rows = ch.plane.split_rows_mut(0, ch.plane.ysize());
            run_on_pool_parts_no_init(pool, rows, &process_row)?;
            c += 1;
        }
        if c != nb_chans {
            return Err(StatusCode::GenericError);
        }

        let level_max_bitdepth = if self.cparams.level == 5 { 16 } else { 32 };
        if max_bitdepth > level_max_bitdepth {
            return Err(StatusCode::GenericError);
        }

        // Set options and apply transformations
        if !self.cparams.modular_part_is_lossless() {
            if self.cparams.color_transform == ColorTransform::XYB {
                self.cparams.channel_colors_pre_transform_percent = 0.0;
            }
            self.cparams.channel_colors_percent = 0.0;
            self.cparams.palette_colors = 0;
            self.cparams.lossy_palette = false;
        }

        // Global palette transforms
        let mut channel_colors_percent = 0.0f32;
        if !self.cparams.lossy_palette
            && (self.cparams.speed_tier <= SpeedTier::Thunder
                || (do_color && metadata.bit_depth.bits_per_sample > 8))
        {
            channel_colors_percent = self.cparams.channel_colors_pre_transform_percent;
        }
        // Global palette causes bad progressive loading due to interpolation
        // but lossy palette is still required for JXL art.
        if !groupwise
            && (self.cparams.lossy_palette
                || !(self.cparams.responsive != 0 && self.cparams.modular_part_is_lossless()))
        {
            try_palettes(
                &mut self.stream_images[0],
                &mut max_bitdepth,
                &mut maxval,
                &self.cparams,
                channel_colors_percent,
            )?;
        }

        // don't do an RCT if we're short on bits
        {
            let gi = &mut self.stream_images[0];
            if self.cparams.color_transform == ColorTransform::NONE
                && do_color
                && gi.channel.len().wrapping_sub(gi.nb_meta_channels) >= 3
                && max_bitdepth + 1 < level_max_bitdepth
            {
                if self.cparams.colorspace < 0
                    && (!self.cparams.modular_part_is_lossless()
                        || self.cparams.speed_tier > SpeedTier::Hare)
                {
                    let mut ycocg = Transform::new(TransformId::RCT);
                    ycocg.rct_type = 6;
                    ycocg.begin_c = gi.nb_meta_channels as u32;
                    do_transform(gi, &ycocg, &weighted::Header::default(), false);
                    max_bitdepth += 1;
                } else if self.cparams.colorspace > 0 {
                    let mut sg = Transform::new(TransformId::RCT);
                    sg.begin_c = gi.nb_meta_channels as u32;
                    sg.rct_type = self.cparams.colorspace as u32;
                    do_transform(gi, &sg, &weighted::Header::default(), false);
                    max_bitdepth += 1;
                }
            }
        }

        if self.cparams.move_to_front_from_channel > 0 {
            let gi = &mut self.stream_images[0];
            let mut tgt = 0usize;
            while tgt + (self.cparams.move_to_front_from_channel as usize) < gi.channel.len() {
                let mut pos = self.cparams.move_to_front_from_channel as usize;
                while pos > 0 {
                    let mut mv = Transform::new(TransformId::RCT);
                    if pos == 1 {
                        mv.begin_c = tgt as u32;
                        mv.rct_type = 28; // RGB -> GRB
                        pos -= 1;
                    } else {
                        mv.begin_c = (tgt + pos - 2) as u32;
                        mv.rct_type = 14; // RGB -> BRG
                        pos -= 2;
                    }
                    do_transform(gi, &mv, &weighted::Header::default(), false);
                }
                tgt += 1;
            }
        }

        // don't do squeeze if we don't have some spare bits
        if !groupwise
            && self.cparams.responsive != 0
            && !self.stream_images[0].channel.is_empty()
            && max_bitdepth + 2 < level_max_bitdepth
        {
            let mut t = Transform::new(TransformId::SQUEEZE);
            let mut params = Vec::new();
            default_squeeze_parameters(&mut params, &self.stream_images[0]);
            let shift_cap = 7 + frame_header.group_size_shift as usize;
            let mut hshift = 0usize;
            let mut vshift = 0usize;
            for i in 0..params.len() {
                if params[i].horizontal {
                    hshift += 1;
                } else {
                    vshift += 1;
                }
                let dc_boost = if hshift.min(vshift) >= 3 { 3 } else { 0 };
                // In case we squeeze too much, truncate squeeze script.
                if hshift.max(vshift) > shift_cap + dc_boost {
                    params.truncate(i - 1);
                    t.squeezes = params;
                    break;
                }
            }
            do_transform(
                &mut self.stream_images[0],
                &t,
                &weighted::Header::default(),
                false,
            );
            max_bitdepth += 2;
        }

        if max_bitdepth + 1 > level_max_bitdepth {
            // force no group RCTs if we don't have a spare bit
            self.cparams.colorspace = 0;
        }
        if max_bitdepth > level_max_bitdepth {
            return Err(StatusCode::GenericError);
        }

        if !self.cparams.modular_part_is_lossless() {
            let gi = &mut self.stream_images[0];
            self.quants.resize(gi.channel.len(), 1);
            let mut quantizer = 0.25f32;
            if self.cparams.responsive == 0 {
                quantizer *= 0.1f32;
            }
            let mut bitdepth_correction = 1.0f32;
            if self.cparams.color_transform != ColorTransform::XYB {
                bitdepth_correction = maxval as f32 / 255.0;
            }
            let mut quantizers: Vec<f32> = Vec::new();
            for _ in 0..3 {
                let dist = self.cparams.butteraugli_distance;
                quantizers.push(quantizer * dist.powf(1.2) * bitdepth_correction);
            }
            for i in 0..extra_channels.len() {
                let ec_bitdepth = metadata.extra_channel_info[i].bit_depth.bits_per_sample;
                let ec_maxval: i32 = if ec_bitdepth < 32 {
                    ((1u32 << ec_bitdepth) - 1) as i32
                } else {
                    0
                };
                bitdepth_correction = ec_maxval as f32 / 255.0;
                let mut dist = 0.0f32;
                if i < self.cparams.ec_distance.len() {
                    dist = self.cparams.ec_distance[i];
                }
                if dist < 0.0 {
                    dist = self.cparams.butteraugli_distance;
                }
                quantizers.push(quantizer * dist * bitdepth_correction);
            }
            if self.cparams.options.nb_repeats == 0.0 {
                return Err(StatusCode::GenericError);
            }
            for i in gi.nb_meta_channels..gi.channel.len() {
                let ch = &mut gi.channel[i];
                let mut shift = ch.hshift + ch.vshift; // number of pixel halvings
                if shift > 16 {
                    shift = 16;
                }
                if shift > 0 {
                    shift -= 1;
                }
                let component = (if do_color { 0 } else { 3 } + ch.component) as usize;
                let mut q: i32;
                if self.cparams.color_transform == ColorTransform::XYB && component < 3 {
                    q = source_i32(
                        (quantizers[component]
                            * SQUEEZE_QUALITY_FACTOR_XYB
                            * SQUEEZE_XYB_QTABLE[component][shift as usize])
                            as f64,
                    );
                    if component == 0 {
                        q = source_i32((q as f32 * SQUEEZE_QUALITY_FACTOR_Y) as f64);
                    }
                } else if self.cparams.colorspace != 0 && component > 0 && component < 3 {
                    q = source_i32(
                        (quantizers[component]
                            * SQUEEZE_QUALITY_FACTOR
                            * SQUEEZE_CHROMA_QTABLE[shift as usize]) as f64,
                    );
                } else {
                    q = source_i32(
                        (quantizers[component]
                            * SQUEEZE_QUALITY_FACTOR
                            * SQUEEZE_LUMA_FACTOR
                            * SQUEEZE_LUMA_QTABLE[shift as usize]) as f64,
                    );
                }
                if q < 1 {
                    q = 1;
                }
                quantize_channel(ch, q);
                self.quants[i] = q as u32;
            }
        }

        // Fill other groups.
        // DC
        for group_id in 0..patch_dim.num_dc_groups {
            let rgx = group_id % patch_dim.xsize_dc_groups;
            let rgy = group_id / patch_dim.xsize_dc_groups;
            let rect = Rect::new(
                rgx * patch_dim.dc_group_dim,
                rgy * patch_dim.dc_group_dim,
                patch_dim.dc_group_dim,
                patch_dim.dc_group_dim,
            );
            let gx = rgx + frame_area_rect.x0() / 2048;
            let gy = rgy + frame_area_rect.y0() / 2048;
            let real_group_id = gy * self.frame_dim.xsize_dc_groups + gx;
            // minShift==3 because (frame_dim.dc_group_dim >> 3) == frame_dim.group_dim
            // maxShift==1000 is infinity
            self.stream_params.push(GroupParams {
                rect,
                min_shift: 3,
                max_shift: 1000,
                id: ModularStreamId::modular_dc(real_group_id),
            });
        }
        // AC global -> nothing.
        // AC
        let num_passes = enc_state.progressive_splitter.get_num_passes();
        for group_id in 0..patch_dim.num_groups {
            let rgx = group_id % patch_dim.xsize_groups;
            let rgy = group_id / patch_dim.xsize_groups;
            let mrect = Rect::new(
                rgx * patch_dim.group_dim,
                rgy * patch_dim.group_dim,
                patch_dim.group_dim,
                patch_dim.group_dim,
            );
            let gx = rgx + frame_area_rect.x0() / self.frame_dim.group_dim;
            let gy = rgy + frame_area_rect.y0() / self.frame_dim.group_dim;
            let real_group_id = gy * self.frame_dim.xsize_groups + gx;
            for i in 0..num_passes {
                let (min_shift, max_shift) = frame_header.passes.get_downsampling_bracket(i);
                self.stream_params.push(GroupParams {
                    rect: mrect,
                    min_shift,
                    max_shift,
                    id: ModularStreamId::modular_ac(real_group_id, i),
                });
            }
        }
        // if there's only one group, everything ends up in GlobalModular
        // in that case, also try RCTs/WP params for the one group
        if self.stream_params.len() == 2 {
            self.stream_params.push(GroupParams {
                rect: Rect::new(0, 0, xsize, ysize),
                min_shift: 0,
                max_shift: 1000,
                id: ModularStreamId::global(),
            });
        }
        self.gi_channel
            .resize_with(self.stream_images.len(), Vec::new);

        self.prepare_streams(pool, do_color, groupwise)?;
        {
            // Clear out channels that have been copied to groups.
            let full_image = &mut self.stream_images[0];
            let mut ch = full_image.nb_meta_channels;
            while ch < full_image.channel.len() {
                let fc = &full_image.channel[ch];
                if fc.w > self.frame_dim.group_dim || fc.h > self.frame_dim.group_dim {
                    break;
                }
                ch += 1;
            }
            for channel in &mut full_image.channel[ch..] {
                channel.plane = Plane::default();
            }
        }
        validate_channel_dimensions(&self.stream_images[0], &self.stream_options[0])?;
        Ok(())
    }

    pub fn encode_quant_table(
        size_x: usize,
        size_y: usize,
        writer: &mut BitWriter,
        encoding: &super::quant_weights::QuantEncoding,
        idx: usize,
        modular_frame_encoder: Option<&mut ModularFrameEncoder<'_>>,
    ) -> Status {
        let super::quant_weights::QuantEncodingData::Raw {
            qtable: Some(qtable),
            qtable_den,
        } = encoding.data()
        else {
            return Err(StatusCode::GenericError);
        };
        if size_x * size_y * 3 != qtable.len()
            || idx >= super::quant_weights::NUM_QUANT_TABLES as usize
        {
            return Err(StatusCode::GenericError);
        }
        super::enc_fields::f16_coder::write(*qtable_den, writer)?;
        if let Some(mfe) = modular_frame_encoder {
            let qt = ModularStreamId::quant_table(idx)?;
            return mfe.encode_stream(writer, None, LayerType::Header, &qt);
        }
        let mut image = Image::create_in(writer.memory_manager(), size_x, size_y, 8, 3)?;
        for c in 0..3 {
            for y in 0..size_y {
                let row = image.channel[c].row_mut(y);
                for x in 0..size_x {
                    row[x] = qtable[c * size_x * size_y + y * size_x + x];
                }
            }
        }
        let cfopts = ModularOptions::default();
        modular_generic_compress(&image, &cfopts, writer, None, LayerType::Header, 0)
    }

    pub fn add_quant_table(
        &mut self,
        size_x: usize,
        size_y: usize,
        encoding: &super::quant_weights::QuantEncoding,
        idx: usize,
    ) -> Status {
        if idx >= super::quant_weights::NUM_QUANT_TABLES as usize {
            return Err(StatusCode::GenericError);
        }
        let qt = ModularStreamId::quant_table(idx)?;
        let stream_id = qt.id(&self.frame_dim);
        let super::quant_weights::QuantEncodingData::Raw {
            qtable: Some(qtable),
            ..
        } = encoding.data()
        else {
            return Err(StatusCode::GenericError);
        };
        if size_x * size_y * 3 != qtable.len() {
            return Err(StatusCode::GenericError);
        }
        let mut image = Image::create_in(self.memory_manager, size_x, size_y, 8, 3)?;
        for c in 0..3 {
            for y in 0..size_y {
                let row = image.channel[c].row_mut(y);
                for x in 0..size_x {
                    row[x] = qtable[c * size_x * size_y + y * size_x + x];
                }
            }
        }
        self.stream_images[stream_id] = image;
        Ok(())
    }
}

#[cfg(test)]
mod stream_writer_tests {
    use super::*;

    /// Bundle::Write updates `all_default` in the retained header, which the
    /// shared writer must not lose to a copy.
    #[test]
    fn a_shared_stream_writer_updates_the_retained_header() {
        let mut header = GroupHeader::default();
        header.wp_header.p1_c = 8;
        header.wp_header.all_default = true;
        let mut writer = BitWriter::new();
        StreamWriter {
            frame_dim: FrameDimensions::default(),
            extra_dc_precision: &[],
            ac_metadata_size: &[],
            streams: PreparedStreams {
                images: &[Image::create(1, 1, 8, 1).unwrap()],
                options: &[ModularOptions::default()],
                tokens: &[Vec::new()],
                code: &EntropyEncodingData::default(),
            },
            headers: vec![Mutex::new(&mut header)],
        }
        .encode_stream(
            &mut writer,
            None,
            LayerType::ModularGlobal,
            &ModularStreamId::global(),
        )
        .unwrap();
        assert!(!header.wp_header.all_default);
        assert_eq!(header.wp_header.p1_c, 8);
    }
}
