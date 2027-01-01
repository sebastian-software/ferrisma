/*
 * Copyright (c) 2016, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

// Ported from upstream/aom/av1/av1_cx_iface.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use ::core::ffi::{c_char, c_ulong, c_void, CStr};

use crate::aom::aom_codec::{aom_internal_error_copy, aom_internal_error_static};
use crate::aom::aom_encoder::{aom_codec_pkt_list_add, aom_codec_pkt_list_get};
use crate::aom::aom_image::{aom_img_plane_height, aom_img_plane_width};
use crate::aom_mem::aom_mem::{aom_calloc, aom_free, aom_malloc};
use crate::av1::av1_iface_common::{image2yuvconfig, yuvconfig2image};
use crate::av1::common::alloccommon::av1_free_ref_frame_buffers;
use crate::av1::common::av1_common_int::get_ref_frame;
use crate::av1::encoder::av1_quantize::av1_qindex_to_quantizer;
use crate::av1::encoder::bitstream::{av1_write_obu_header, av1_write_uleb_obu_size};
use crate::av1::encoder::encoder::{
    av1_apply_encoding_flags, av1_change_config, av1_change_config_seq, av1_check_initial_width,
    av1_convert_sect5obus_to_annexb, av1_copy_new_frame_enc, av1_copy_reference_enc,
    av1_create_compressor, av1_create_primary_compressor, av1_get_active_map,
    av1_get_compressed_data, av1_get_global_headers, av1_get_last_show_frame,
    av1_get_parallel_frame_enc_data, av1_get_preview_raw_frame, av1_get_quantizer,
    av1_init_sc_decisions, av1_initialize_enc, av1_new_framerate, av1_post_encode_updates,
    av1_receive_raw_frame, av1_remove_compressor, av1_remove_primary_compressor,
    av1_set_active_map, av1_set_internal_size, av1_set_reference_enc, av1_set_roi_map,
    av1_set_svc_seq_params, av1_use_as_reference, is_one_pass_rt_lag_params, is_one_pass_rt_params,
    is_stat_consumption_stage, is_stat_generation_stage,
};
use crate::av1::encoder::encoder_alloc::free_thread_data;
use crate::av1::encoder::encoder_utils::{
    av1_get_enc_border_size, av1_save_all_coding_context, av1_select_sb_size,
    restore_all_coding_context,
};
use crate::av1::encoder::ethread::{
    av1_check_fpmt_config, av1_compress_parallel_frames, av1_compute_num_fp_contexts,
    av1_compute_num_workers_for_mt, av1_create_workers, av1_fp_compute_num_enc_workers,
    av1_get_max_num_workers, av1_get_num_mod_workers_for_alloc, av1_init_frame_mt,
    av1_init_mt_sync, av1_init_tile_thread_data, av1_terminate_workers,
};
use crate::av1::encoder::firstpass::av1_twopass_zero_stats;
use crate::av1::encoder::level::{av1_get_seq_level_idx, av1_get_target_seq_level_idx};
use crate::av1::encoder::lookahead::{av1_lookahead_init, av1_lookahead_peek};
use crate::av1::encoder::rc_utils::{check_reset_rc_flag, set_primary_rc_buffer_sizes};
use crate::av1::encoder::svc_layercontext::{
    av1_alloc_layer_context, av1_free_svc_cyclic_refresh, av1_init_layer_context,
    av1_set_svc_fixed_mode, av1_update_layer_context_change_config,
};
use crate::av1::encoder::types::*;
use crate::platform::c_assert;
use crate::types::*;
use libc::{free, malloc};

#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_codec_alg_priv {
    pub base: aom_codec_priv_t,
    pub cfg: aom_codec_enc_cfg_t,
    pub extra_cfg: av1_extracfg,
    pub timestamp_ratio: aom_rational64_t,
    pub pts_offset: aom_codec_pts_t,
    pub pts_offset_initialized: u8,
    pub oxcf: AV1EncoderConfig,
    pub ppi: *mut AV1_PRIMARY,
    pub cx_data: *mut u8,
    pub cx_data_sz: usize,
    pub pending_cx_data_sz: usize,
    pub preview_img: aom_image_t,
    pub next_frame_flags: aom_enc_frame_flags_t,
    pub pkt_list: aom_codec_alg_priv_pkt_list,
    pub fixed_kf_cntr: u32,
    pub buffer_pool: *mut BufferPool,
    pub buffer_pool_lap: *mut BufferPool,
    pub frame_stats_buffer: *mut FIRSTPASS_STATS,
    pub num_lap_buffers: i32,
    pub stats_buf_context: STATS_BUFFER_CTX,
    pub monochrome_on_init: bool,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub union aom_codec_alg_priv_pkt_list {
    pub head: aom_codec_pkt_list,
    pub alloc: aom_codec_alg_priv_pkt_list_alloc,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_codec_alg_priv_pkt_list_alloc {
    pub head: aom_codec_pkt_list,
    pub pkts: [aom_codec_cx_pkt; 256],
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct av1_extracfg {
    pub cpu_used: i32,
    pub enable_auto_alt_ref: u32,
    pub enable_auto_bwd_ref: u32,
    pub noise_sensitivity: u32,
    pub sharpness: u32,
    pub enable_adaptive_sharpness: u32,
    pub static_thresh: u32,
    pub row_mt: u32,
    pub fp_mt: u32,
    pub tile_columns: u32,
    pub tile_rows: u32,
    pub auto_tiles: u32,
    pub enable_tpl_model: u32,
    pub enable_keyframe_filtering: u32,
    pub arnr_max_frames: u32,
    pub arnr_strength: u32,
    pub min_gf_interval: u32,
    pub max_gf_interval: u32,
    pub gf_min_pyr_height: u32,
    pub gf_max_pyr_height: u32,
    pub tuning: aom_tune_metric,
    pub vmaf_model_path: *const c_char,
    pub partition_info_path: *const c_char,
    pub enable_rate_guide_deltaq: u32,
    pub rate_distribution_info: *const c_char,
    pub dist_metric: aom_dist_metric,
    pub cq_level: u32,
    pub rc_max_intra_bitrate_pct: u32,
    pub rc_max_inter_bitrate_pct: u32,
    pub gf_cbr_boost_pct: u32,
    pub lossless: u32,
    pub enable_cdef: u32,
    pub enable_restoration: u32,
    pub force_video_mode: u32,
    pub enable_obmc: u32,
    pub disable_trellis_quant: u32,
    pub enable_qm: u32,
    pub qm_y: u32,
    pub qm_u: u32,
    pub qm_v: u32,
    pub qm_min: u32,
    pub qm_max: u32,
    pub num_tg: u32,
    pub mtu_size: u32,
    pub timing_info_type: aom_timing_info_type_t,
    pub frame_parallel_decoding_mode: u32,
    pub enable_dual_filter: i32,
    pub enable_chroma_deltaq: u32,
    pub aq_mode: AQ_MODE,
    pub deltaq_mode: DELTAQ_MODE,
    pub deltaq_strength: u32,
    pub deltalf_mode: i32,
    pub frame_periodic_boost: u32,
    pub content: aom_tune_content,
    pub color_primaries: aom_color_primaries_t,
    pub transfer_characteristics: aom_transfer_characteristics_t,
    pub matrix_coefficients: aom_matrix_coefficients_t,
    pub chroma_sample_position: aom_chroma_sample_position_t,
    pub color_range: i32,
    pub render_width: i32,
    pub render_height: i32,
    pub superblock_size: aom_superblock_size_t,
    pub single_tile_decoding: u32,
    pub error_resilient_mode: i32,
    pub s_frame_mode: i32,
    pub film_grain_test_vector: i32,
    pub film_grain_table_filename: *const c_char,
    pub motion_vector_unit_test: u32,
    pub cdf_update_mode: u32,
    pub enable_rect_partitions: i32,
    pub enable_ab_partitions: i32,
    pub enable_1to4_partitions: i32,
    pub min_partition_size: i32,
    pub max_partition_size: i32,
    pub enable_intra_edge_filter: i32,
    pub enable_order_hint: i32,
    pub enable_tx64: i32,
    pub enable_flip_idtx: i32,
    pub enable_rect_tx: i32,
    pub enable_dist_wtd_comp: i32,
    pub max_reference_frames: i32,
    pub enable_reduced_reference_set: i32,
    pub enable_ref_frame_mvs: i32,
    pub allow_ref_frame_mvs: i32,
    pub enable_masked_comp: i32,
    pub enable_onesided_comp: i32,
    pub enable_interintra_comp: i32,
    pub enable_smooth_interintra: i32,
    pub enable_diff_wtd_comp: i32,
    pub enable_interinter_wedge: i32,
    pub enable_interintra_wedge: i32,
    pub enable_global_motion: i32,
    pub enable_warped_motion: i32,
    pub allow_warped_motion: i32,
    pub enable_filter_intra: i32,
    pub enable_smooth_intra: i32,
    pub enable_paeth_intra: i32,
    pub enable_cfl_intra: i32,
    pub enable_directional_intra: i32,
    pub enable_diagonal_intra: i32,
    pub enable_superres: i32,
    pub enable_overlay: i32,
    pub enable_palette: i32,
    pub enable_intrabc: i32,
    pub enable_angle_delta: i32,
    pub noise_level: f32,
    pub noise_block_size: i32,
    pub enable_dnl_denoising: i32,
    pub enable_low_complexity_decode: u32,
    pub chroma_subsampling_x: u32,
    pub chroma_subsampling_y: u32,
    pub reduced_tx_type_set: i32,
    pub use_intra_dct_only: i32,
    pub use_inter_dct_only: i32,
    pub use_intra_default_tx_only: i32,
    pub enable_tx_size_search: i32,
    pub quant_b_adapt: i32,
    pub vbr_corpus_complexity_lap: u32,
    pub target_seq_level_idx: [AV1_LEVEL; 32],
    pub tier_mask: u32,
    pub min_cr: u32,
    pub coeff_cost_upd_freq: COST_UPDATE_TYPE,
    pub mode_cost_upd_freq: COST_UPDATE_TYPE,
    pub mv_cost_upd_freq: COST_UPDATE_TYPE,
    pub dv_cost_upd_freq: COST_UPDATE_TYPE,
    pub sb_multipass_unit_test: u32,
    pub passes: i32,
    pub fwd_kf_dist: i32,
    pub loopfilter_control: LOOPFILTER_CONTROL,
    pub skip_postproc_filtering: u32,
    pub mode_ref_delta_enabled: i32,
    pub two_pass_output: *const c_char,
    pub second_pass_log: *const c_char,
    pub auto_intra_tools_off: i32,
    pub strict_level_conformance: i32,
    pub kf_max_pyr_height: i32,
    pub sb_qp_sweep: i32,
    pub screen_detection_mode: aom_screen_detection_mode,
    pub validate_hbd_input: u32,
    pub force_max_q: u32,
}

pub const CONFIG_AV1_HIGHBITDEPTH: i32 = 1;

static DEFAULT_VMAF_MODEL_PATH: [u8; 40] = *b"/usr/local/share/model/vmaf_v0.6.1.json\0";
static DEFAULT_PARTITION_INFO_PATH: [u8; 2] = *b".\0";
static DEFAULT_RATE_DISTRIBUTION_INFO: [u8; 15] = *b"./rate_map.txt\0";

#[forbid(unsafe_code)]
mod core {
    use ::core::ffi::{c_char, c_ulong, CStr};

    use super::{
        av1_extracfg, DEFAULT_PARTITION_INFO_PATH, DEFAULT_RATE_DISTRIBUTION_INFO,
        DEFAULT_VMAF_MODEL_PATH,
    };
    use crate::aom::aom_codec::write_c_string;
    use crate::aom_dsp::aom_dsp_common::clamp;
    use crate::av1::arg_defs::g_av1_codec_arg_defs;
    use crate::av1::common::av1_common_int::is_valid_seq_level_idx;
    use crate::av1::common::common_data::mi_size_wide_log2;
    use crate::av1::common::scale::valid_ref_frame_size;
    use crate::av1::encoder::av1_quantize::av1_quantizer_to_qindex;
    use crate::av1::encoder::encoder_utils::av1_get_enc_border_size;
    use crate::av1::encoder::types::*;
    use crate::common::args_helper::{
        arg_match, arg_parse_enum, arg_parse_int, arg_parse_list, arg_parse_uint,
    };
    use crate::platform::c_assert;
    use crate::types::*;

    pub(super) const DEFAULT_EXTRA_CFG: av1_extracfg = av1_extracfg {
        cpu_used: 0,
        enable_auto_alt_ref: 1,
        enable_auto_bwd_ref: 0,
        noise_sensitivity: 0,
        sharpness: 0,
        enable_adaptive_sharpness: 0,
        static_thresh: 0,
        row_mt: 1,
        fp_mt: 0,
        tile_columns: 0,
        tile_rows: 0,
        auto_tiles: 0,
        enable_tpl_model: 1,
        enable_keyframe_filtering: 1,
        arnr_max_frames: 7,
        arnr_strength: 5,
        min_gf_interval: 0,
        max_gf_interval: 0,
        gf_min_pyr_height: 0,
        gf_max_pyr_height: 5,
        tuning: AOM_TUNE_PSNR,
        vmaf_model_path: DEFAULT_VMAF_MODEL_PATH.as_ptr().cast::<c_char>(),
        partition_info_path: DEFAULT_PARTITION_INFO_PATH.as_ptr().cast::<c_char>(),
        enable_rate_guide_deltaq: 0,
        rate_distribution_info: DEFAULT_RATE_DISTRIBUTION_INFO.as_ptr().cast::<c_char>(),
        dist_metric: AOM_DIST_METRIC_PSNR,
        cq_level: 10,
        rc_max_intra_bitrate_pct: 0,
        rc_max_inter_bitrate_pct: 0,
        gf_cbr_boost_pct: 0,
        lossless: 0,
        enable_cdef: 1,
        enable_restoration: 1,
        force_video_mode: 0,
        enable_obmc: 1,
        disable_trellis_quant: 3,
        enable_qm: 0,
        qm_y: DEFAULT_QM_Y as u32,
        qm_u: DEFAULT_QM_U as u32,
        qm_v: DEFAULT_QM_V as u32,
        qm_min: DEFAULT_QM_FIRST as u32,
        qm_max: DEFAULT_QM_LAST as u32,
        num_tg: 1,
        mtu_size: 0,
        timing_info_type: AOM_TIMING_UNSPECIFIED,
        frame_parallel_decoding_mode: 0,
        enable_dual_filter: 1,
        enable_chroma_deltaq: 0,
        aq_mode: NO_AQ as i32 as AQ_MODE,
        deltaq_mode: DELTA_Q_OBJECTIVE as i32 as DELTAQ_MODE,
        deltaq_strength: 100,
        deltalf_mode: 0,
        frame_periodic_boost: 0,
        content: AOM_CONTENT_DEFAULT,
        color_primaries: AOM_CICP_CP_UNSPECIFIED,
        transfer_characteristics: AOM_CICP_TC_UNSPECIFIED,
        matrix_coefficients: AOM_CICP_MC_UNSPECIFIED,
        chroma_sample_position: AOM_CSP_UNKNOWN,
        color_range: 0,
        render_width: 0,
        render_height: 0,
        superblock_size: AOM_SUPERBLOCK_SIZE_DYNAMIC,
        single_tile_decoding: 1,
        error_resilient_mode: 0,
        s_frame_mode: 0,
        film_grain_test_vector: 0,
        film_grain_table_filename: ::core::ptr::null(),
        motion_vector_unit_test: 0,
        cdf_update_mode: 1,
        enable_rect_partitions: 1,
        enable_ab_partitions: 1,
        enable_1to4_partitions: 1,
        min_partition_size: 4,
        max_partition_size: 128,
        enable_intra_edge_filter: 1,
        enable_order_hint: 1,
        enable_tx64: 1,
        enable_flip_idtx: 1,
        enable_rect_tx: 1,
        enable_dist_wtd_comp: 1,
        max_reference_frames: 7,
        enable_reduced_reference_set: 0,
        enable_ref_frame_mvs: 1,
        allow_ref_frame_mvs: 1,
        enable_masked_comp: 1,
        enable_onesided_comp: 1,
        enable_interintra_comp: 1,
        enable_smooth_interintra: 1,
        enable_diff_wtd_comp: 1,
        enable_interinter_wedge: 1,
        enable_interintra_wedge: 1,
        enable_global_motion: 1,
        enable_warped_motion: 1,
        allow_warped_motion: 1,
        enable_filter_intra: 1,
        enable_smooth_intra: 1,
        enable_paeth_intra: 1,
        enable_cfl_intra: 1,
        enable_directional_intra: 1,
        enable_diagonal_intra: 1,
        enable_superres: 1,
        enable_overlay: 1,
        enable_palette: 1,
        enable_intrabc: 1,
        enable_angle_delta: 1,
        noise_level: 0.0f32,
        noise_block_size: 32,
        enable_dnl_denoising: 1,
        enable_low_complexity_decode: 0,
        chroma_subsampling_x: 0,
        chroma_subsampling_y: 0,
        reduced_tx_type_set: 0,
        use_intra_dct_only: 0,
        use_inter_dct_only: 0,
        use_intra_default_tx_only: 0,
        enable_tx_size_search: 1,
        quant_b_adapt: 0,
        vbr_corpus_complexity_lap: 0,
        target_seq_level_idx: [SEQ_LEVEL_MAX as i32 as AV1_LEVEL; 32],
        tier_mask: 0,
        min_cr: 0,
        coeff_cost_upd_freq: COST_UPD_SB,
        mode_cost_upd_freq: COST_UPD_SB,
        mv_cost_upd_freq: COST_UPD_SB,
        dv_cost_upd_freq: COST_UPD_SB,
        sb_multipass_unit_test: 0,
        passes: -1,
        fwd_kf_dist: -1,
        loopfilter_control: LOOPFILTER_ALL,
        skip_postproc_filtering: 0,
        mode_ref_delta_enabled: 1,
        two_pass_output: ::core::ptr::null(),
        second_pass_log: ::core::ptr::null(),
        auto_intra_tools_off: 0,
        strict_level_conformance: 0,
        kf_max_pyr_height: -1,
        sb_qp_sweep: 0,
        screen_detection_mode: AOM_SCREEN_DETECTION_STANDARD,
        validate_hbd_input: 1,
        force_max_q: 0,
    };

    const fn default_usage_cfg_options() -> cfg_options {
        cfg_options {
            init_by_cfg_file: 0,
            super_block_size: 128,
            max_partition_size: 128,
            min_partition_size: 4,
            disable_ab_partition_type: 0,
            disable_rect_partition_type: 0,
            disable_1to4_partition_type: 0,
            disable_flip_idtx: 0,
            disable_cdef: 0,
            disable_lr: 0,
            disable_obmc: 0,
            disable_warp_motion: 0,
            disable_global_motion: 0,
            disable_dist_wtd_comp: 0,
            disable_diff_wtd_comp: 0,
            disable_inter_intra_comp: 0,
            disable_masked_comp: 0,
            disable_one_sided_comp: 0,
            disable_palette: 0,
            disable_intrabc: 0,
            disable_cfl: 0,
            disable_smooth_intra: 0,
            disable_filter_intra: 0,
            disable_dual_filter: 0,
            disable_intra_angle_delta: 0,
            disable_intra_edge_filter: 0,
            disable_tx_64x64: 0,
            disable_smooth_inter_intra: 0,
            disable_inter_inter_wedge: 0,
            disable_inter_intra_wedge: 0,
            disable_paeth_intra: 0,
            disable_trellis_quant: 0,
            disable_ref_frame_mv: 0,
            reduced_reference_set: 0,
            reduced_tx_type_set: 0,
        }
    }

    pub(super) const ENCODER_USAGE_CFG: [aom_codec_enc_cfg_t; 3] = [
        aom_codec_enc_cfg {
            g_usage: AOM_USAGE_GOOD_QUALITY,
            g_threads: 0,
            g_profile: 0,
            g_w: 320,
            g_h: 240,
            g_limit: 0,
            g_forced_max_frame_width: 0,
            g_forced_max_frame_height: 0,
            g_bit_depth: AOM_BITS_8,
            g_input_bit_depth: 8,
            g_timebase: aom_rational { num: 1, den: 30 },
            g_error_resilient: 0,
            g_pass: AOM_RC_ONE_PASS,
            g_lag_in_frames: 35,
            rc_dropframe_thresh: 0,
            rc_resize_mode: RESIZE_NONE as i32 as u32,
            rc_resize_denominator: SCALE_NUMERATOR as u32,
            rc_resize_kf_denominator: SCALE_NUMERATOR as u32,
            rc_superres_mode: AOM_SUPERRES_NONE,
            rc_superres_denominator: SCALE_NUMERATOR as u32,
            rc_superres_kf_denominator: SCALE_NUMERATOR as u32,
            rc_superres_qthresh: 63,
            rc_superres_kf_qthresh: 32,
            rc_end_usage: AOM_VBR,
            rc_twopass_stats_in: aom_fixed_buf {
                buf: ::core::ptr::null_mut(),
                sz: 0,
            },
            rc_firstpass_mb_stats_in: aom_fixed_buf {
                buf: ::core::ptr::null_mut(),
                sz: 0,
            },
            rc_target_bitrate: 256,
            rc_min_quantizer: 0,
            rc_max_quantizer: 63,
            rc_undershoot_pct: 25,
            rc_overshoot_pct: 25,
            rc_buf_sz: 6000,
            rc_buf_initial_sz: 4000,
            rc_buf_optimal_sz: 5000,
            rc_2pass_vbr_bias_pct: 50,
            rc_2pass_vbr_minsection_pct: 0,
            rc_2pass_vbr_maxsection_pct: 2000,
            fwd_kf_enabled: 0,
            kf_mode: AOM_KF_AUTO,
            kf_min_dist: 0,
            kf_max_dist: 9999,
            sframe_dist: 0,
            sframe_mode: 1,
            large_scale_tile: 0,
            monochrome: 0,
            full_still_picture_hdr: 0,
            save_as_annexb: 0,
            tile_width_count: 0,
            tile_height_count: 0,
            tile_widths: [0; 64],
            tile_heights: [0; 64],
            use_fixed_qp_offsets: 0,
            fixed_qp_offsets: [-1, -1, -1, -1, -1],
            encoder_cfg: default_usage_cfg_options(),
        },
        aom_codec_enc_cfg {
            g_usage: AOM_USAGE_REALTIME,
            g_threads: 0,
            g_profile: 0,
            g_w: 320,
            g_h: 240,
            g_limit: 0,
            g_forced_max_frame_width: 0,
            g_forced_max_frame_height: 0,
            g_bit_depth: AOM_BITS_8,
            g_input_bit_depth: 8,
            g_timebase: aom_rational { num: 1, den: 30 },
            g_error_resilient: 0,
            g_pass: AOM_RC_ONE_PASS,
            g_lag_in_frames: 0,
            rc_dropframe_thresh: 0,
            rc_resize_mode: RESIZE_NONE as i32 as u32,
            rc_resize_denominator: SCALE_NUMERATOR as u32,
            rc_resize_kf_denominator: SCALE_NUMERATOR as u32,
            rc_superres_mode: AOM_SUPERRES_NONE,
            rc_superres_denominator: SCALE_NUMERATOR as u32,
            rc_superres_kf_denominator: SCALE_NUMERATOR as u32,
            rc_superres_qthresh: 63,
            rc_superres_kf_qthresh: 32,
            rc_end_usage: AOM_CBR,
            rc_twopass_stats_in: aom_fixed_buf {
                buf: ::core::ptr::null_mut(),
                sz: 0,
            },
            rc_firstpass_mb_stats_in: aom_fixed_buf {
                buf: ::core::ptr::null_mut(),
                sz: 0,
            },
            rc_target_bitrate: 256,
            rc_min_quantizer: 0,
            rc_max_quantizer: 63,
            rc_undershoot_pct: 50,
            rc_overshoot_pct: 50,
            rc_buf_sz: 1000,
            rc_buf_initial_sz: 600,
            rc_buf_optimal_sz: 600,
            rc_2pass_vbr_bias_pct: 50,
            rc_2pass_vbr_minsection_pct: 0,
            rc_2pass_vbr_maxsection_pct: 2000,
            fwd_kf_enabled: 0,
            kf_mode: AOM_KF_AUTO,
            kf_min_dist: 0,
            kf_max_dist: 9999,
            sframe_dist: 0,
            sframe_mode: 1,
            large_scale_tile: 0,
            monochrome: 0,
            full_still_picture_hdr: 0,
            save_as_annexb: 0,
            tile_width_count: 0,
            tile_height_count: 0,
            tile_widths: [0; 64],
            tile_heights: [0; 64],
            use_fixed_qp_offsets: 0,
            fixed_qp_offsets: [-1, -1, -1, -1, -1],
            encoder_cfg: default_usage_cfg_options(),
        },
        aom_codec_enc_cfg {
            g_usage: AOM_USAGE_ALL_INTRA,
            g_threads: 0,
            g_profile: 0,
            g_w: 320,
            g_h: 240,
            g_limit: 0,
            g_forced_max_frame_width: 0,
            g_forced_max_frame_height: 0,
            g_bit_depth: AOM_BITS_8,
            g_input_bit_depth: 8,
            g_timebase: aom_rational { num: 1, den: 30 },
            g_error_resilient: 0,
            g_pass: AOM_RC_ONE_PASS,
            g_lag_in_frames: 0,
            rc_dropframe_thresh: 0,
            rc_resize_mode: RESIZE_NONE as i32 as u32,
            rc_resize_denominator: SCALE_NUMERATOR as u32,
            rc_resize_kf_denominator: SCALE_NUMERATOR as u32,
            rc_superres_mode: AOM_SUPERRES_NONE,
            rc_superres_denominator: SCALE_NUMERATOR as u32,
            rc_superres_kf_denominator: SCALE_NUMERATOR as u32,
            rc_superres_qthresh: 63,
            rc_superres_kf_qthresh: 32,
            rc_end_usage: AOM_Q,
            rc_twopass_stats_in: aom_fixed_buf {
                buf: ::core::ptr::null_mut(),
                sz: 0,
            },
            rc_firstpass_mb_stats_in: aom_fixed_buf {
                buf: ::core::ptr::null_mut(),
                sz: 0,
            },
            rc_target_bitrate: 256,
            rc_min_quantizer: 0,
            rc_max_quantizer: 63,
            rc_undershoot_pct: 25,
            rc_overshoot_pct: 25,
            rc_buf_sz: 6000,
            rc_buf_initial_sz: 4000,
            rc_buf_optimal_sz: 5000,
            rc_2pass_vbr_bias_pct: 50,
            rc_2pass_vbr_minsection_pct: 0,
            rc_2pass_vbr_maxsection_pct: 2000,
            fwd_kf_enabled: 0,
            kf_mode: AOM_KF_DISABLED,
            kf_min_dist: 0,
            kf_max_dist: 0,
            sframe_dist: 0,
            sframe_mode: 1,
            large_scale_tile: 0,
            monochrome: 0,
            full_still_picture_hdr: 0,
            save_as_annexb: 0,
            tile_width_count: 0,
            tile_height_count: 0,
            tile_widths: [0; 64],
            tile_heights: [0; 64],
            use_fixed_qp_offsets: 0,
            fixed_qp_offsets: [-1, -1, -1, -1, -1],
            encoder_cfg: default_usage_cfg_options(),
        },
    ];

    pub(super) const fn zeroed_encoder_config() -> AV1EncoderConfig {
        AV1EncoderConfig {
            input_cfg: InputCfg {
                init_framerate: 0.0,
                input_bit_depth: 0,
                limit: 0,
                chroma_subsampling_x: 0,
                chroma_subsampling_y: 0,
            },
            frm_dim_cfg: FrameDimensionCfg {
                width: 0,
                height: 0,
                forced_max_frame_width: 0,
                forced_max_frame_height: 0,
                render_width: 0,
                render_height: 0,
            },
            algo_cfg: AlgoCfg {
                sharpness: 0,
                enable_adaptive_sharpness: false,
                disable_trellis_quant: 0,
                arnr_max_frames: 0,
                arnr_strength: 0,
                cdf_update_mode: 0,
                enable_tpl_model: false,
                enable_overlay: false,
                loopfilter_control: LOOPFILTER_NONE,
                skip_postproc_filtering: false,
                mode_ref_delta_enabled: 0,
                screen_detection_mode: 0 as aom_screen_detection_mode,
            },
            kf_cfg: KeyFrameCfg {
                key_freq_min: 0,
                key_freq_max: 0,
                enable_keyframe_filtering: 0,
                sframe_dist: 0,
                sframe_mode: 0,
                auto_key: false,
                fwd_kf_dist: 0,
                fwd_kf_enabled: false,
                enable_sframe: false,
                enable_intrabc: false,
            },
            rc_cfg: RateControlCfg {
                starting_buffer_level_ms: 0,
                optimal_buffer_level_ms: 0,
                maximum_buffer_size_ms: 0,
                target_bandwidth: 0,
                vbr_corpus_complexity_lap: 0,
                max_intra_bitrate_pct: 0,
                max_inter_bitrate_pct: 0,
                gf_cbr_boost_pct: 0,
                min_cr: 0,
                drop_frames_water_mark: 0,
                under_shoot_pct: 0,
                over_shoot_pct: 0,
                worst_allowed_q: 0,
                best_allowed_q: 0,
                cq_level: 0,
                mode: AOM_VBR,
                vbrbias: 0,
                vbrmin_section: 0,
                vbrmax_section: 0,
                max_consec_drop_ms: 0,
                force_max_q: 0,
            },
            q_cfg: QuantizationCfg {
                use_fixed_qp_offsets: 0,
                qm_minlevel: 0,
                qm_maxlevel: 0,
                quant_b_adapt: 0,
                aq_mode: 0,
                deltaq_mode: 0,
                deltaq_strength: 0,
                enable_chroma_deltaq: false,
                enable_hdr_deltaq: false,
                using_qm: false,
            },
            resize_cfg: ResizeCfg {
                resize_mode: 0,
                resize_scale_denominator: 0,
                resize_kf_scale_denominator: 0,
            },
            superres_cfg: SuperResCfg {
                superres_qthresh: 0,
                superres_kf_qthresh: 0,
                superres_scale_denominator: 0,
                superres_kf_scale_denominator: 0,
                superres_mode: AOM_SUPERRES_NONE,
                enable_superres: false,
            },
            twopass_stats_in: aom_fixed_buf {
                buf: ::core::ptr::null_mut(),
                sz: 0,
            },
            tool_cfg: ToolCfg {
                bit_depth: 0 as aom_bit_depth_t,
                superblock_size: AOM_SUPERBLOCK_SIZE_64X64,
                enable_deltalf_mode: false,
                cdef_control: CDEF_NONE,
                enable_restoration: false,
                force_video_mode: false,
                error_resilient_mode: false,
                frame_parallel_decoding_mode: false,
                enable_monochrome: false,
                full_still_picture_hdr: false,
                enable_dual_filter: false,
                enable_order_hint: false,
                ref_frame_mvs_present: false,
                enable_ref_frame_mvs: false,
                enable_interintra_comp: false,
                enable_global_motion: false,
                enable_palette: false,
            },
            gf_cfg: GFConfig {
                lag_in_frames: 0,
                min_gf_interval: 0,
                max_gf_interval: 0,
                gf_min_pyr_height: 0,
                gf_max_pyr_height: 0,
                enable_auto_arf: false,
                enable_auto_brf: false,
            },
            tile_cfg: TileConfig {
                num_tile_groups: 0,
                mtu: 0,
                tile_columns: 0,
                tile_rows: 0,
                tile_width_count: 0,
                tile_height_count: 0,
                tile_widths: [0; 64],
                tile_heights: [0; 64],
                enable_large_scale_tile: false,
                enable_single_tile_decoding: false,
            },
            tune_cfg: TuneCfg {
                vmaf_model_path: ::core::ptr::null(),
                film_grain_table_filename: ::core::ptr::null(),
                tuning: AOM_TUNE_PSNR,
                content: AOM_CONTENT_DEFAULT,
                film_grain_test_vector: 0,
                dist_metric: AOM_DIST_METRIC_PSNR,
            },
            color_cfg: ColorCfg {
                color_primaries: AOM_CICP_CP_RESERVED_0,
                transfer_characteristics: AOM_CICP_TC_RESERVED_0,
                matrix_coefficients: AOM_CICP_MC_IDENTITY,
                chroma_sample_position: AOM_CSP_UNKNOWN,
                color_range: AOM_CR_STUDIO_RANGE,
            },
            dec_model_cfg: DecoderModelCfg {
                timing_info: aom_timing {
                    num_units_in_display_tick: 0,
                    time_scale: 0,
                    equal_picture_interval: 0,
                    num_ticks_per_picture: 0,
                },
                num_units_in_decoding_tick: 0,
                decoder_model_info_present_flag: false,
                display_model_info_present_flag: false,
                timing_info_present: false,
            },
            ref_frm_cfg: RefFrameCfg {
                max_reference_frames: 0,
                enable_reduced_reference_set: false,
                enable_onesided_comp: false,
            },
            unit_test_cfg: UnitTestCfg {
                motion_vector_unit_test: 0,
                sb_multipass_unit_test: 0,
            },
            motion_mode_cfg: MotionModeCfg {
                enable_warped_motion: false,
                allow_warped_motion: false,
                enable_obmc: false,
            },
            intra_mode_cfg: IntraModeCfg {
                enable_intra_edge_filter: false,
                enable_filter_intra: false,
                enable_smooth_intra: false,
                enable_paeth_intra: false,
                enable_cfl_intra: false,
                enable_directional_intra: false,
                enable_diagonal_intra: false,
                enable_angle_delta: false,
                auto_intra_tools_off: false,
            },
            txfm_cfg: TxfmSizeTypeCfg {
                enable_tx64: false,
                enable_flip_idtx: false,
                enable_rect_tx: false,
                reduced_tx_type_set: false,
                use_intra_dct_only: false,
                use_inter_dct_only: false,
                use_intra_default_tx_only: false,
                enable_tx_size_search: false,
            },
            comp_type_cfg: CompoundTypeCfg {
                enable_dist_wtd_comp: false,
                enable_masked_comp: false,
                enable_smooth_interintra: false,
                enable_diff_wtd_comp: false,
                enable_interinter_wedge: false,
                enable_interintra_wedge: false,
            },
            part_cfg: PartitionCfg {
                enable_rect_partitions: false,
                enable_ab_partitions: false,
                enable_1to4_partitions: false,
                min_partition_size: BLOCK_4X4,
                max_partition_size: BLOCK_4X4,
            },
            cost_upd_freq: CostUpdateFreq {
                coeff: COST_UPD_SB,
                mode: COST_UPD_SB,
                mv: COST_UPD_SB,
                dv: COST_UPD_SB,
            },
            noise_level: 0.0,
            noise_block_size: 0,
            enable_dnl_denoising: 0,
            tier_mask: 0,
            border_in_pixels: 0,
            max_threads: 0,
            speed: 0,
            enable_low_complexity_decode: 0,
            target_seq_level_idx: [0; 32],
            profile: 0,
            pass: AOM_RC_ONE_PASS,
            passes: 0,
            two_pass_output: ::core::ptr::null(),
            second_pass_log: ::core::ptr::null(),
            mode: 0,
            row_mt: false,
            fp_mt: false,
            use_highbitdepth: false,
            save_as_annexb: false,
            partition_info_path: ::core::ptr::null(),
            enable_rate_guide_deltaq: 0,
            rate_distribution_info: ::core::ptr::null(),
            strict_level_conformance: 0,
            kf_max_pyr_height: 0,
            sb_qp_sweep: 0,
        }
    }

    pub(super) const fn zeroed_yv12_buffer_config() -> YV12_BUFFER_CONFIG {
        yv12_buffer_config {
            c2rust_unnamed: yv12_buffer_config_widths {
                c2rust_unnamed: yv12_buffer_config_plane_widths {
                    y_width: 0,
                    uv_width: 0,
                },
            },
            c2rust_unnamed_0: yv12_buffer_config_heights {
                c2rust_unnamed: yv12_buffer_config_plane_heights {
                    y_height: 0,
                    uv_height: 0,
                },
            },
            c2rust_unnamed_1: yv12_buffer_config_crop_widths {
                c2rust_unnamed: yv12_buffer_config_plane_crop_widths {
                    y_crop_width: 0,
                    uv_crop_width: 0,
                },
            },
            c2rust_unnamed_2: yv12_buffer_config_crop_heights {
                c2rust_unnamed: yv12_buffer_config_plane_crop_heights {
                    y_crop_height: 0,
                    uv_crop_height: 0,
                },
            },
            c2rust_unnamed_3: yv12_buffer_config_strides {
                c2rust_unnamed: yv12_buffer_config_plane_strides {
                    y_stride: 0,
                    uv_stride: 0,
                },
            },
            c2rust_unnamed_4: yv12_buffer_config_buffers {
                c2rust_unnamed: yv12_buffer_config_plane_buffers {
                    y_buffer: ::core::ptr::null_mut(),
                    u_buffer: ::core::ptr::null_mut(),
                    v_buffer: ::core::ptr::null_mut(),
                },
            },
            use_external_reference_buffers: 0,
            store_buf_adr: [::core::ptr::null_mut(); 3],
            y_pyramid: ::core::ptr::null_mut(),
            corners: ::core::ptr::null_mut(),
            buffer_alloc: ::core::ptr::null_mut(),
            buffer_alloc_sz: 0,
            border: 0,
            frame_size: 0,
            subsampling_x: 0,
            subsampling_y: 0,
            bit_depth: 0,
            color_primaries: AOM_CICP_CP_RESERVED_0,
            transfer_characteristics: AOM_CICP_TC_RESERVED_0,
            matrix_coefficients: AOM_CICP_MC_IDENTITY,
            monochrome: 0,
            chroma_sample_position: AOM_CSP_UNKNOWN,
            color_range: AOM_CR_STUDIO_RANGE,
            render_width: 0,
            render_height: 0,
            corrupted: 0,
            flags: 0,
            metadata: ::core::ptr::null_mut(),
        }
    }

    pub(super) const fn zeroed_comp_data(
        timestamp_ratio: *const aom_rational64_t,
        flush: bool,
    ) -> AV1_COMP_DATA {
        AV1_COMP_DATA {
            cx_data: ::core::ptr::null_mut(),
            cx_data_sz: 0,
            frame_size: 0,
            lib_flags: 0,
            ts_frame_start: 0,
            ts_frame_end: 0,
            flush: flush as i32,
            timestamp_ratio,
            pop_lookahead: 0,
        }
    }

    pub(super) const fn zeroed_frame_pkt() -> aom_codec_cx_pkt_t {
        aom_codec_cx_pkt {
            kind: AOM_CODEC_CX_FRAME_PKT,
            data: aom_codec_cx_pkt_data {
                frame: aom_codec_cx_pkt_frame {
                    buf: ::core::ptr::null_mut(),
                    sz: 0,
                    pts: 0,
                    duration: 0,
                    flags: 0,
                    partition_id: 0,
                    vis_frame_size: 0,
                },
            },
        }
    }

    #[inline]
    pub(super) const fn timebase_units_to_ticks(timestamp_ratio: &aom_rational64_t, n: i64) -> i64 {
        n * timestamp_ratio.num / timestamp_ratio.den as i64
    }

    #[inline]
    pub(super) const fn get_stats_buf_size(num_lap_buffer: i32, num_lag_buffer: i32) -> i32 {
        if num_lap_buffer > 0 {
            if num_lap_buffer + 1 > 16 + 1 {
                num_lap_buffer + 1
            } else {
                16 + 1
            }
        } else {
            num_lag_buffer
        }
    }

    #[inline]
    pub(super) const fn gcd(mut a: i64, mut b: i32) -> i32 {
        while b > 0 {
            let remainder = (a % b as i64) as i32;
            a = b as i64;
            b = remainder;
        }
        a as i32
    }

    pub(super) fn reduce_ratio(ratio: &mut aom_rational64_t) {
        let denom = gcd(ratio.num, ratio.den);
        ratio.num /= denom as i64;
        ratio.den /= denom;
    }

    pub(super) fn apply_all_intra_defaults(extra_cfg: &mut av1_extracfg) {
        extra_cfg.enable_cdef = 0;
        extra_cfg.screen_detection_mode = AOM_SCREEN_DETECTION_ANTIALIASING_AWARE;
        extra_cfg.qm_min = DEFAULT_QM_FIRST_ALLINTRA as u32;
        extra_cfg.qm_max = DEFAULT_QM_LAST_ALLINTRA as u32;
    }

    pub(super) fn compute_num_lap_buffers(
        pass: aom_enc_pass,
        lag_in_frames: u32,
        key_freq_max: i32,
    ) -> (i32, i32) {
        if pass != AOM_RC_ONE_PASS {
            return (0, 0);
        }
        let lag = lag_in_frames as i32;
        let cap = 48.min(key_freq_max + 16);
        let num_lap_buffers = lag.min(cap);
        let lap_lag_in_frames = if lag - num_lap_buffers >= LAP_LAG_IN_FRAMES {
            LAP_LAG_IN_FRAMES
        } else {
            0
        };
        (num_lap_buffers, lap_lag_in_frames)
    }

    /// Validates all configuration parameters prior to the 2-pass EOS stats
    /// packet dereference, returning `Ok(Some(n_packets))` when the caller
    /// must inspect packet `n_packets - 1` of `cfg.rc_twopass_stats_in`.
    pub(super) fn validate_config_pre_twopass(
        cfg: &aom_codec_enc_cfg_t,
        extra_cfg: &av1_extracfg,
    ) -> Result<Option<i32>, &'static CStr> {
        if !(1..=65536).contains(&cfg.g_w) {
            return Err(c"g_w out of range [1..65536]");
        }
        if !(1..=65536).contains(&cfg.g_h) {
            return Err(c"g_h out of range [1..65536]");
        }
        if cfg.g_forced_max_frame_width > 65536 {
            return Err(c"g_forced_max_frame_width out of range [..65536]");
        }
        if cfg.g_forced_max_frame_height > 65536 {
            return Err(c"g_forced_max_frame_height out of range [..65536]");
        }
        if cfg.g_forced_max_frame_width != 0 && cfg.g_w > cfg.g_forced_max_frame_width {
            return Err(c"g_w out of range [..cfg->g_forced_max_frame_width]");
        }
        if cfg.g_forced_max_frame_height != 0 && cfg.g_h > cfg.g_forced_max_frame_height {
            return Err(c"g_h out of range [..cfg->g_forced_max_frame_height]");
        }
        let max_frame_width = if cfg.g_forced_max_frame_width != 0 {
            cfg.g_forced_max_frame_width
        } else {
            cfg.g_w
        };
        let max_frame_height = if cfg.g_forced_max_frame_height != 0 {
            cfg.g_forced_max_frame_height
        } else {
            cfg.g_h
        };
        let max_frame_area = i64::from(max_frame_width) * i64::from(max_frame_height);
        if max_frame_area > (1i64 << 30) {
            return Err(c"max_frame_area out of range [..2^30]");
        }
        if !(1..=1_000_000_000).contains(&cfg.g_timebase.den) {
            return Err(c"g_timebase.den out of range [1..1000000000]");
        }
        if !(1..=1_000_000_000).contains(&cfg.g_timebase.num) {
            return Err(c"g_timebase.num out of range [1..1000000000]");
        }
        if cfg.g_profile > (MAX_PROFILES - 1) as u32 {
            return Err(c"g_profile out of range [..MAX_PROFILES - 1]");
        }
        if cfg.rc_target_bitrate > 2_000_000 {
            return Err(c"rc_target_bitrate out of range [..2000000]");
        }
        if cfg.rc_max_quantizer > 63 {
            return Err(c"rc_max_quantizer out of range [..63]");
        }
        if cfg.rc_min_quantizer > cfg.rc_max_quantizer {
            return Err(c"rc_min_quantizer out of range [..cfg->rc_max_quantizer]");
        }
        if extra_cfg.lossless > 1 {
            return Err(c"lossless expected boolean");
        }
        if (extra_cfg.aq_mode as i32) > AQ_MODE_COUNT as i32 - 1 {
            return Err(c"aq_mode out of range [..AQ_MODE_COUNT - 1]");
        }
        if (extra_cfg.deltaq_mode as i32) > DELTA_Q_MODE_COUNT as i32 - 1 {
            return Err(c"deltaq_mode out of range [..DELTA_Q_MODE_COUNT - 1]");
        }
        if extra_cfg.deltalf_mode > 1 {
            return Err(c"deltalf_mode out of range [..1]");
        }
        if extra_cfg.frame_periodic_boost > 1 {
            return Err(c"frame_periodic_boost out of range [..1]");
        }
        if cfg.g_usage > 2 {
            return Err(c"g_usage out of range [..AOM_USAGE_ALL_INTRA]");
        }
        if cfg.g_threads > 64 {
            return Err(c"g_threads out of range [..MAX_NUM_THREADS]");
        }
        if !(AOM_VBR..=AOM_Q).contains(&cfg.rc_end_usage) {
            return Err(c"rc_end_usage out of range [AOM_VBR..AOM_Q]");
        }
        if cfg.rc_undershoot_pct > 100 {
            return Err(c"rc_undershoot_pct out of range [..100]");
        }
        if cfg.rc_overshoot_pct > 100 {
            return Err(c"rc_overshoot_pct out of range [..100]");
        }
        if cfg.rc_2pass_vbr_bias_pct > 100 {
            return Err(c"rc_2pass_vbr_bias_pct out of range [..100]");
        }
        if !(AOM_KF_DISABLED..=AOM_KF_AUTO).contains(&cfg.kf_mode) {
            return Err(c"kf_mode out of range [AOM_KF_DISABLED..AOM_KF_AUTO]");
        }
        if cfg.rc_dropframe_thresh > 100 {
            return Err(c"rc_dropframe_thresh out of range [..100]");
        }
        if !(AOM_RC_ONE_PASS..=AOM_RC_THIRD_PASS).contains(&cfg.g_pass) {
            return Err(c"g_pass out of range [AOM_RC_ONE_PASS..AOM_RC_THIRD_PASS]");
        }
        if cfg.g_lag_in_frames > 48 {
            return Err(c"g_lag_in_frames out of range [..MAX_LAG_BUFFERS]");
        }
        if cfg.g_usage == AOM_USAGE_ALL_INTRA {
            if cfg.g_lag_in_frames > 0 {
                return Err(c"g_lag_in_frames out of range [..0]");
            }
            if cfg.kf_max_dist > 0 {
                return Err(c"kf_max_dist out of range [..0]");
            }
        }
        if extra_cfg.min_gf_interval > 47 {
            return Err(c"min_gf_interval out of range [..MAX_LAG_BUFFERS - 1]");
        }
        if extra_cfg.max_gf_interval > 47 {
            return Err(c"max_gf_interval out of range [..MAX_LAG_BUFFERS - 1]");
        }
        if extra_cfg.max_gf_interval > 0 {
            let min_allowed = extra_cfg.min_gf_interval.max(2);
            if !(min_allowed..=47).contains(&extra_cfg.max_gf_interval) {
                return Err(
                    c"max_gf_interval out of range [AOMMAX(2, extra_cfg->min_gf_interval)..(MAX_LAG_BUFFERS - 1)]",
                );
            }
        }
        if extra_cfg.gf_min_pyr_height > 5 {
            return Err(c"gf_min_pyr_height out of range [..5]");
        }
        if extra_cfg.gf_max_pyr_height > 5 {
            return Err(c"gf_max_pyr_height out of range [..5]");
        }
        if extra_cfg.gf_min_pyr_height > extra_cfg.gf_max_pyr_height {
            return Err(c"gf_min_pyr_height must be less than or equal to gf_max_pyramid_height");
        }
        if cfg.rc_resize_mode > (RESIZE_MODES as i32 - 1) as u32 {
            return Err(c"rc_resize_mode out of range [..RESIZE_MODES - 1]");
        }
        if !(8..=16).contains(&cfg.rc_resize_denominator) {
            return Err(
                c"rc_resize_denominator out of range [SCALE_NUMERATOR..SCALE_NUMERATOR << 1]",
            );
        }
        if !(8..=16).contains(&cfg.rc_resize_kf_denominator) {
            return Err(
                c"rc_resize_kf_denominator out of range [SCALE_NUMERATOR..SCALE_NUMERATOR << 1]",
            );
        }
        if cfg.rc_superres_mode > AOM_SUPERRES_AUTO {
            return Err(c"rc_superres_mode out of range [..AOM_SUPERRES_AUTO]");
        }
        if !(8..=16).contains(&cfg.rc_superres_denominator) {
            return Err(
                c"rc_superres_denominator out of range [SCALE_NUMERATOR..SCALE_NUMERATOR << 1]",
            );
        }
        if !(8..=16).contains(&cfg.rc_superres_kf_denominator) {
            return Err(
                c"rc_superres_kf_denominator out of range [SCALE_NUMERATOR..SCALE_NUMERATOR << 1]",
            );
        }
        if !(1..=63).contains(&cfg.rc_superres_qthresh) {
            return Err(c"rc_superres_qthresh out of range [1..63]");
        }
        if !(1..=63).contains(&cfg.rc_superres_kf_qthresh) {
            return Err(c"rc_superres_kf_qthresh out of range [1..63]");
        }
        if extra_cfg.cdf_update_mode > 2 {
            return Err(c"cdf_update_mode out of range [..2]");
        }
        if extra_cfg.motion_vector_unit_test > 2 {
            return Err(c"motion_vector_unit_test out of range [..2]");
        }
        if extra_cfg.sb_multipass_unit_test > 1 {
            return Err(c"sb_multipass_unit_test out of range [..1]");
        }
        if extra_cfg.enable_auto_alt_ref > 1 {
            return Err(c"enable_auto_alt_ref out of range [..1]");
        }
        if extra_cfg.enable_auto_bwd_ref > 2 {
            return Err(c"enable_auto_bwd_ref out of range [..2]");
        }
        let max_cpu_used = if cfg.g_usage == AOM_USAGE_REALTIME {
            12
        } else {
            9
        };
        if !(0..=max_cpu_used).contains(&extra_cfg.cpu_used) {
            return Err(
                c"cpu_used out of range [0..(cfg->g_usage == AOM_USAGE_REALTIME) ? 12 : 9]",
            );
        }
        if extra_cfg.noise_sensitivity > 6 {
            return Err(c"noise_sensitivity out of range [..6]");
        }
        if !(AOM_SUPERBLOCK_SIZE_64X64..=AOM_SUPERBLOCK_SIZE_DYNAMIC)
            .contains(&extra_cfg.superblock_size)
        {
            return Err(
                c"superblock_size out of range [AOM_SUPERBLOCK_SIZE_64X64..AOM_SUPERBLOCK_SIZE_DYNAMIC]",
            );
        }
        if cfg.large_scale_tile > 1 {
            return Err(c"large_scale_tile out of range [..1]");
        }
        if extra_cfg.single_tile_decoding > 1 {
            return Err(c"single_tile_decoding out of range [..1]");
        }
        if extra_cfg.enable_rate_guide_deltaq > 1 {
            return Err(c"enable_rate_guide_deltaq out of range [..1]");
        }
        if extra_cfg.row_mt > 1 {
            return Err(c"row_mt out of range [..1]");
        }
        if extra_cfg.fp_mt > 1 {
            return Err(c"fp_mt out of range [..1]");
        }
        if extra_cfg.tile_columns > 6 {
            return Err(c"tile_columns out of range [..6]");
        }
        if extra_cfg.tile_rows > 6 {
            return Err(c"tile_rows out of range [..6]");
        }
        if extra_cfg.auto_tiles > 1 {
            return Err(c"auto_tiles out of range [..1]");
        }
        if cfg.monochrome > 1 {
            return Err(c"monochrome out of range [..1]");
        }
        if cfg.large_scale_tile != 0 && extra_cfg.aq_mode as i32 != 0 {
            return Err(c"Adaptive quantization are not supported in large scale tile coding.");
        }
        if extra_cfg.sharpness > 7 {
            return Err(c"sharpness out of range [..7]");
        }
        if extra_cfg.enable_adaptive_sharpness > 1 {
            return Err(c"enable_adaptive_sharpness out of range [..1]");
        }
        if extra_cfg.arnr_max_frames > 15 {
            return Err(c"arnr_max_frames out of range [..15]");
        }
        if extra_cfg.arnr_strength > 6 {
            return Err(c"arnr_strength out of range [..6]");
        }
        if extra_cfg.cq_level > 63 {
            return Err(c"cq_level out of range [..63]");
        }
        if !(AOM_BITS_8..=AOM_BITS_12).contains(&cfg.g_bit_depth) {
            return Err(c"g_bit_depth out of range [AOM_BITS_8..AOM_BITS_12]");
        }
        if !(8..=12).contains(&cfg.g_input_bit_depth) {
            return Err(c"g_input_bit_depth out of range [8..12]");
        }
        if cfg.g_input_bit_depth > cfg.g_bit_depth {
            return Err(c"Input bit-depth must not exceed codec bit-depth");
        }
        if !(AOM_CONTENT_DEFAULT..AOM_CONTENT_INVALID).contains(&extra_cfg.content) {
            return Err(c"content out of range [AOM_CONTENT_DEFAULT..AOM_CONTENT_INVALID - 1]");
        }
        if cfg.g_pass >= AOM_RC_SECOND_PASS {
            let packet_sz = ::core::mem::size_of::<FIRSTPASS_STATS>();
            if cfg.rc_twopass_stats_in.buf.is_null() {
                return Err(c"rc_twopass_stats_in.buf not set.");
            }
            if cfg.rc_twopass_stats_in.sz % packet_sz != 0 {
                return Err(c"rc_twopass_stats_in.sz indicates truncated packet.");
            }
            if cfg.rc_twopass_stats_in.sz < 2 * packet_sz {
                return Err(c"rc_twopass_stats_in requires at least two packets.");
            }
            let n_packets = (cfg.rc_twopass_stats_in.sz / packet_sz) as i32;
            return Ok(Some(n_packets));
        }
        Ok(None)
    }

    pub(super) fn validate_config_post_twopass(
        cfg: &aom_codec_enc_cfg_t,
        extra_cfg: &av1_extracfg,
        twopass_eos_check: Option<(f64, i32)>,
    ) -> Result<(), &'static CStr> {
        if let Some((eos_count, n_packets)) = twopass_eos_check {
            if (eos_count + 0.5f64) as i32 != n_packets - 1 {
                return Err(c"rc_twopass_stats_in missing EOS stats packet");
            }
        }
        if extra_cfg.passes != -1 && cfg.g_pass == AOM_RC_ONE_PASS && extra_cfg.passes != 1 {
            return Err(c"One pass encoding but passes != 1.");
        }
        if extra_cfg.passes != -1 && cfg.g_pass as i32 > extra_cfg.passes {
            return Err(c"Current pass is larger than total number of passes.");
        }
        if cfg.g_profile == PROFILE_1 as u32 && cfg.monochrome != 0 {
            return Err(c"Monochrome is not supported in profile 1");
        }
        if cfg.g_profile <= PROFILE_1 as u32 && cfg.g_bit_depth > AOM_BITS_10 {
            return Err(c"Codec bit-depth 12 not supported in profile < 2");
        }
        if cfg.rc_end_usage == AOM_Q {
            if cfg.use_fixed_qp_offsets > 2 {
                return Err(c"use_fixed_qp_offsets out of range [..2]");
            }
        } else if cfg.use_fixed_qp_offsets > 0 {
            return Err(c"--use_fixed_qp_offsets can only be used with --end-usage=q");
        }
        if !(AOM_CICP_CP_BT_709..=AOM_CICP_CP_EBU_3213).contains(&extra_cfg.color_primaries) {
            return Err(c"color_primaries out of range [AOM_CICP_CP_BT_709..AOM_CICP_CP_EBU_3213]");
        }
        if !(AOM_CICP_TC_BT_709..=AOM_CICP_TC_HLG).contains(&extra_cfg.transfer_characteristics) {
            return Err(
                c"transfer_characteristics out of range [AOM_CICP_TC_BT_709..AOM_CICP_TC_HLG]",
            );
        }
        if !(AOM_CICP_MC_IDENTITY..=AOM_CICP_MC_YCGCO_RO).contains(&extra_cfg.matrix_coefficients) {
            return Err(
                c"matrix_coefficients out of range [AOM_CICP_MC_IDENTITY..AOM_CICP_MC_YCGCO_RO]",
            );
        }
        if !(0..=1).contains(&extra_cfg.color_range) {
            return Err(c"color_range out of range [0..1]");
        }
        if cfg.g_pass == AOM_RC_ONE_PASS && cfg.rc_end_usage == AOM_VBR {
            if extra_cfg.vbr_corpus_complexity_lap > 10000 {
                return Err(
                    c"vbr_corpus_complexity_lap out of range [..MAX_VBR_CORPUS_COMPLEXITY]",
                );
            }
        } else if extra_cfg.vbr_corpus_complexity_lap != 0 {
            return Err(
                c"VBR corpus complexity is supported only in the case of single pass VBR mode.",
            );
        }
        if extra_cfg.tuning == AOM_TUNE_BUTTERAUGLI {
            return Err(
                c"This error may be related to the wrong configuration options: try to set -DCONFIG_TUNE_BUTTERAUGLI=1 at the time CMake is run.",
            );
        }
        if (AOM_TUNE_VMAF_WITH_PREPROCESSING..=AOM_TUNE_VMAF_NEG_MAX_GAIN)
            .contains(&extra_cfg.tuning)
        {
            return Err(
                c"This error may be related to the wrong configuration options: try to set -DCONFIG_TUNE_VMAF=1 at the time CMake is run.",
            );
        }
        if !(AOM_TUNE_PSNR..=AOM_TUNE_SSIMULACRA2).contains(&extra_cfg.tuning) {
            return Err(c"tuning out of range [AOM_TUNE_PSNR..AOM_TUNE_SSIMULACRA2]");
        }
        if !(AOM_DIST_METRIC_PSNR..=AOM_DIST_METRIC_QM_PSNR).contains(&extra_cfg.dist_metric) {
            return Err(
                c"dist_metric out of range [AOM_DIST_METRIC_PSNR..AOM_DIST_METRIC_QM_PSNR]",
            );
        }
        if !(AOM_TIMING_UNSPECIFIED..=AOM_TIMING_DEC_MODEL).contains(&extra_cfg.timing_info_type) {
            return Err(
                c"timing_info_type out of range [AOM_TIMING_UNSPECIFIED..AOM_TIMING_DEC_MODEL]",
            );
        }
        if !(0..=16).contains(&extra_cfg.film_grain_test_vector) {
            return Err(c"film_grain_test_vector out of range [0..16]");
        }
        if extra_cfg.lossless != 0 {
            if extra_cfg.aq_mode as i32 != 0 {
                return Err(c"Only --aq_mode=0 can be used with --lossless=1.");
            }
            if extra_cfg.enable_chroma_deltaq != 0 {
                return Err(c"Only --enable_chroma_deltaq=0 can be used with --lossless=1.");
            }
        }
        if !(3..=7).contains(&extra_cfg.max_reference_frames) {
            return Err(c"max_reference_frames out of range [3..7]");
        }
        if !(0..=1).contains(&extra_cfg.enable_reduced_reference_set) {
            return Err(c"enable_reduced_reference_set out of range [0..1]");
        }
        if extra_cfg.enable_low_complexity_decode > 1 {
            return Err(c"enable_low_complexity_decode out of range [..1]");
        }
        if extra_cfg.chroma_subsampling_x > 1 {
            return Err(c"chroma_subsampling_x out of range [..1]");
        }
        if extra_cfg.chroma_subsampling_y > 1 {
            return Err(c"chroma_subsampling_y out of range [..1]");
        }
        if extra_cfg.matrix_coefficients == AOM_CICP_MC_IDENTITY
            && (extra_cfg.chroma_subsampling_x != 0 || extra_cfg.chroma_subsampling_y != 0)
        {
            return Err(c"Subsampling must be 0 with AOM_CICP_MC_IDENTITY.");
        }
        if extra_cfg.disable_trellis_quant > 3 {
            return Err(c"disable_trellis_quant out of range [..3]");
        }
        if extra_cfg.coeff_cost_upd_freq > 3 {
            return Err(c"coeff_cost_upd_freq out of range [0..3]");
        }
        if extra_cfg.mode_cost_upd_freq > 3 {
            return Err(c"mode_cost_upd_freq out of range [0..3]");
        }
        if extra_cfg.mv_cost_upd_freq > 3 {
            return Err(c"mv_cost_upd_freq out of range [0..3]");
        }
        if extra_cfg.dv_cost_upd_freq > 3 {
            return Err(c"dv_cost_upd_freq out of range [0..3]");
        }
        if !(4..=128).contains(&extra_cfg.min_partition_size) {
            return Err(c"min_partition_size out of range [4..128]");
        }
        if !(4..=128).contains(&extra_cfg.max_partition_size) {
            return Err(c"max_partition_size out of range [4..128]");
        }
        if extra_cfg.min_partition_size > extra_cfg.max_partition_size {
            return Err(c"min_partition_size out of range [..extra_cfg->max_partition_size]");
        }
        for i in 0..(MAX_NUM_OPERATING_POINTS as usize) {
            let level_idx = extra_cfg.target_seq_level_idx[i] as i32;
            if is_valid_seq_level_idx(level_idx as AV1_LEVEL) == 0
                && level_idx != SEQ_LEVEL_KEEP_STATS as i32
            {
                return Err(c"Target sequence level index is invalid");
            }
        }
        if extra_cfg.deltaq_strength > 1000 {
            return Err(c"deltaq_strength out of range [..1000]");
        }
        if extra_cfg.loopfilter_control > 3 {
            return Err(c"loopfilter_control out of range [..3]");
        }
        if extra_cfg.skip_postproc_filtering > 1 {
            return Err(c"skip_postproc_filtering expected boolean");
        }
        if !(0..=1).contains(&extra_cfg.mode_ref_delta_enabled) {
            return Err(c"mode_ref_delta_enabled expected boolean");
        }
        if extra_cfg.enable_cdef > 3 {
            return Err(c"enable_cdef out of range [..3]");
        }
        if !(0..=1).contains(&extra_cfg.auto_intra_tools_off) {
            return Err(c"auto_intra_tools_off expected boolean");
        }
        if !(0..=1).contains(&extra_cfg.strict_level_conformance) {
            return Err(c"strict_level_conformance expected boolean");
        }
        if !(0..=1).contains(&extra_cfg.sb_qp_sweep) {
            return Err(c"sb_qp_sweep expected boolean");
        }
        if !(-1..=5).contains(&extra_cfg.kf_max_pyr_height) {
            return Err(c"kf_max_pyr_height out of range [-1..5]");
        }
        if extra_cfg.kf_max_pyr_height != -1
            && extra_cfg.kf_max_pyr_height < extra_cfg.gf_min_pyr_height as i32
        {
            return Err(
                c"The value of kf-max-pyr-height should not be smaller than gf-min-pyr-height",
            );
        }
        if !(1..=2).contains(&extra_cfg.screen_detection_mode) {
            return Err(c"screen_detection_mode out of range [1..2]");
        }
        Ok(())
    }

    pub(super) fn validate_img_metadata(
        cfg: &aom_codec_enc_cfg_t,
        extra_cfg: &av1_extracfg,
        img: &aom_image_t,
    ) -> Result<(), &'static CStr> {
        if (img.monochrome != 0) != (cfg.monochrome != 0) {
            return Err(if cfg.monochrome != 0 {
                c"Monochrome encoder requires I400 input frame"
            } else {
                c"I400 input frame requires monochrome encoder configuration"
            });
        }
        match img.fmt {
            AOM_IMG_FMT_YV12 | AOM_IMG_FMT_NV12 | AOM_IMG_FMT_I420 | AOM_IMG_FMT_YV1216
            | AOM_IMG_FMT_I42016 => {}
            AOM_IMG_FMT_I444 | AOM_IMG_FMT_I44416 => {
                if cfg.g_profile == PROFILE_0 as u32 && cfg.monochrome == 0 {
                    return Err(c"Invalid image format. I444 images not supported in profile.");
                }
            }
            AOM_IMG_FMT_I422 | AOM_IMG_FMT_I42216 => {
                if cfg.g_profile != PROFILE_2 as u32 {
                    return Err(c"Invalid image format. I422 images not supported in profile.");
                }
            }
            _ => {
                return Err(
                    c"Invalid image format. Only YV12, NV12, I420, I422, I444 images are supported.",
                );
            }
        }
        if img.d_w != cfg.g_w || img.d_h != cfg.g_h {
            return Err(c"Image size must match encoder init configuration size");
        }
        c_assert!(
            img.fmt & 0x100 != 0,
            c"img->fmt & AOM_IMG_FMT_PLANAR",
            c"upstream/aom/av1/av1_cx_iface.c",
            1000,
            c"validate_img"
        );
        if cfg.monochrome == 0
            && img.fmt != AOM_IMG_FMT_NV12
            && img.stride[AOM_PLANE_U as usize] != img.stride[AOM_PLANE_V as usize]
        {
            return Err(c"Image U/V strides must match");
        }
        if extra_cfg.matrix_coefficients == AOM_CICP_MC_IDENTITY
            && (img.x_chroma_shift != 0 || img.y_chroma_shift != 0)
        {
            return Err(c"Subsampling must be 0 with AOM_CICP_MC_IDENTITY.");
        }
        Ok(())
    }

    pub(super) fn validate_hbd_row(row_bytes: &[u8], max_val: i32) -> bool {
        for chunk in row_bytes.chunks_exact(2) {
            let sample = u16::from_ne_bytes([chunk[0], chunk[1]]) as i32;
            if sample >= max_val {
                return false;
            }
        }
        true
    }

    pub(super) fn get_image_bps(fmt: aom_img_fmt_t) -> i32 {
        match fmt {
            AOM_IMG_FMT_YV12 | AOM_IMG_FMT_NV12 | AOM_IMG_FMT_I420 => 12,
            AOM_IMG_FMT_I422 => 16,
            AOM_IMG_FMT_I444 | AOM_IMG_FMT_YV1216 | AOM_IMG_FMT_I42016 => 24,
            AOM_IMG_FMT_I42216 => 32,
            AOM_IMG_FMT_I44416 => 48,
            _ => {
                c_assert!(
                    false,
                    c"0 && \"Invalid image format\"",
                    c"upstream/aom/av1/av1_cx_iface.c",
                    1072,
                    c"get_image_bps"
                );
                0
            }
        }
    }

    pub(super) fn disable_superres(superres_cfg: &mut SuperResCfg) {
        superres_cfg.superres_mode = AOM_SUPERRES_NONE;
        superres_cfg.superres_scale_denominator = SCALE_NUMERATOR as u8;
        superres_cfg.superres_kf_scale_denominator = SCALE_NUMERATOR as u8;
        superres_cfg.superres_qthresh = 255;
        superres_cfg.superres_kf_qthresh = 255;
    }

    pub(super) fn set_auto_tiles(tile_cfg: &mut TileConfig, width: u32, height: u32, threads: u32) {
        if threads < 2 {
            return;
        }
        const MIN_TILE_AREA: u32 = 128 * 128;
        const MAX_TILES: u32 = 32;
        let frame_area = width.wrapping_mul(height);
        let tiles = frame_area
            .wrapping_add(MIN_TILE_AREA)
            .wrapping_sub(1)
            .wrapping_div(MIN_TILE_AREA)
            .min(MAX_TILES)
            .min(threads);
        let tiles_log2 = if tiles == 0 { 0 } else { tiles.ilog2() as i32 };
        let (tile_cols_log2, tile_rows_log2) = if width >= height {
            let cols = (tiles_log2 + 1) / 2;
            (cols, tiles_log2 - cols)
        } else {
            let rows = (tiles_log2 + 1) / 2;
            (tiles_log2 - rows, rows)
        };
        tile_cfg.tile_columns = tile_cols_log2;
        tile_cfg.tile_rows = tile_rows_log2;
    }

    pub(super) fn update_default_encoder_config(cfg: &cfg_options_t, extra_cfg: &mut av1_extracfg) {
        extra_cfg.enable_cdef = u32::from(cfg.disable_cdef == 0);
        extra_cfg.enable_restoration = u32::from(cfg.disable_lr == 0);
        extra_cfg.superblock_size = if cfg.super_block_size == 64 {
            AOM_SUPERBLOCK_SIZE_64X64
        } else if cfg.super_block_size == 128 {
            AOM_SUPERBLOCK_SIZE_128X128
        } else {
            AOM_SUPERBLOCK_SIZE_DYNAMIC
        };
        extra_cfg.enable_warped_motion = i32::from(cfg.disable_warp_motion == 0);
        extra_cfg.enable_dist_wtd_comp = i32::from(cfg.disable_dist_wtd_comp == 0);
        extra_cfg.enable_diff_wtd_comp = i32::from(cfg.disable_diff_wtd_comp == 0);
        extra_cfg.enable_dual_filter = i32::from(cfg.disable_dual_filter == 0);
        extra_cfg.enable_angle_delta = i32::from(cfg.disable_intra_angle_delta == 0);
        extra_cfg.enable_rect_partitions = i32::from(cfg.disable_rect_partition_type == 0);
        extra_cfg.enable_ab_partitions = i32::from(cfg.disable_ab_partition_type == 0);
        extra_cfg.enable_1to4_partitions = i32::from(cfg.disable_1to4_partition_type == 0);
        extra_cfg.max_partition_size = cfg.max_partition_size as i32;
        extra_cfg.min_partition_size = cfg.min_partition_size as i32;
        extra_cfg.enable_intra_edge_filter = i32::from(cfg.disable_intra_edge_filter == 0);
        extra_cfg.enable_tx64 = i32::from(cfg.disable_tx_64x64 == 0);
        extra_cfg.enable_flip_idtx = i32::from(cfg.disable_flip_idtx == 0);
        extra_cfg.enable_masked_comp = i32::from(cfg.disable_masked_comp == 0);
        extra_cfg.enable_interintra_comp = i32::from(cfg.disable_inter_intra_comp == 0);
        extra_cfg.enable_smooth_interintra = i32::from(cfg.disable_smooth_inter_intra == 0);
        extra_cfg.enable_interinter_wedge = i32::from(cfg.disable_inter_inter_wedge == 0);
        extra_cfg.enable_interintra_wedge = i32::from(cfg.disable_inter_intra_wedge == 0);
        extra_cfg.enable_global_motion = i32::from(cfg.disable_global_motion == 0);
        extra_cfg.enable_filter_intra = i32::from(cfg.disable_filter_intra == 0);
        extra_cfg.enable_smooth_intra = i32::from(cfg.disable_smooth_intra == 0);
        extra_cfg.enable_paeth_intra = i32::from(cfg.disable_paeth_intra == 0);
        extra_cfg.enable_cfl_intra = i32::from(cfg.disable_cfl == 0);
        extra_cfg.enable_obmc = u32::from(cfg.disable_obmc == 0);
        extra_cfg.enable_palette = i32::from(cfg.disable_palette == 0);
        extra_cfg.enable_intrabc = i32::from(cfg.disable_intrabc == 0);
        extra_cfg.disable_trellis_quant = cfg.disable_trellis_quant;
        extra_cfg.allow_ref_frame_mvs = i32::from(cfg.disable_ref_frame_mv == 0);
        extra_cfg.enable_ref_frame_mvs = i32::from(cfg.disable_ref_frame_mv == 0);
        extra_cfg.enable_onesided_comp = i32::from(cfg.disable_one_sided_comp == 0);
        extra_cfg.enable_reduced_reference_set = cfg.reduced_reference_set as i32;
        extra_cfg.reduced_tx_type_set = cfg.reduced_tx_type_set as i32;
    }

    pub(super) fn set_encoder_config_fields(
        oxcf: &mut AV1EncoderConfig,
        cfg: &aom_codec_enc_cfg_t,
        extra_cfg: &mut av1_extracfg,
    ) {
        if cfg.encoder_cfg.init_by_cfg_file != 0 {
            update_default_encoder_config(&cfg.encoder_cfg, extra_cfg);
        }

        oxcf.profile = cfg.g_profile as BITSTREAM_PROFILE;
        oxcf.max_threads = cfg.g_threads as i32;
        oxcf.mode = match cfg.g_usage {
            AOM_USAGE_REALTIME => REALTIME as MODE,
            AOM_USAGE_ALL_INTRA => ALLINTRA as MODE,
            _ => GOOD as MODE,
        };

        oxcf.frm_dim_cfg.width = cfg.g_w as i32;
        oxcf.frm_dim_cfg.height = cfg.g_h as i32;
        oxcf.frm_dim_cfg.forced_max_frame_width = cfg.g_forced_max_frame_width as i32;
        oxcf.frm_dim_cfg.forced_max_frame_height = cfg.g_forced_max_frame_height as i32;
        oxcf.frm_dim_cfg.render_width = extra_cfg.render_width;
        oxcf.frm_dim_cfg.render_height = extra_cfg.render_height;

        oxcf.input_cfg.input_bit_depth = cfg.g_input_bit_depth;
        oxcf.input_cfg.init_framerate =
            f64::from(cfg.g_timebase.den) / f64::from(cfg.g_timebase.num);
        if cfg.g_pass >= AOM_RC_SECOND_PASS {
            let packet_sz = ::core::mem::size_of::<FIRSTPASS_STATS>();
            let n_packets = (cfg.rc_twopass_stats_in.sz / packet_sz) as i32;
            oxcf.input_cfg.limit = (n_packets - 1) as u32;
        } else {
            oxcf.input_cfg.limit = cfg.g_limit;
        }
        oxcf.input_cfg.chroma_subsampling_x = extra_cfg.chroma_subsampling_x;
        oxcf.input_cfg.chroma_subsampling_y = extra_cfg.chroma_subsampling_y;

        if oxcf.input_cfg.init_framerate > 180.0 {
            oxcf.input_cfg.init_framerate = 30.0;
            oxcf.dec_model_cfg.timing_info_present = false;
        }

        if extra_cfg.timing_info_type == AOM_TIMING_EQUAL
            || extra_cfg.timing_info_type == AOM_TIMING_DEC_MODEL
        {
            oxcf.dec_model_cfg.timing_info_present = true;
            oxcf.dec_model_cfg.timing_info.num_units_in_display_tick = cfg.g_timebase.num as u32;
            oxcf.dec_model_cfg.timing_info.time_scale = cfg.g_timebase.den as u32;
            oxcf.dec_model_cfg.timing_info.num_ticks_per_picture = 1;
        } else {
            oxcf.dec_model_cfg.timing_info_present = false;
        }

        if extra_cfg.timing_info_type == AOM_TIMING_EQUAL {
            oxcf.dec_model_cfg.timing_info.equal_picture_interval = 1;
            oxcf.dec_model_cfg.decoder_model_info_present_flag = false;
            oxcf.dec_model_cfg.display_model_info_present_flag = true;
        } else if extra_cfg.timing_info_type == AOM_TIMING_DEC_MODEL {
            oxcf.dec_model_cfg.num_units_in_decoding_tick = cfg.g_timebase.num as u32;
            oxcf.dec_model_cfg.timing_info.equal_picture_interval = 0;
            oxcf.dec_model_cfg.decoder_model_info_present_flag = true;
            oxcf.dec_model_cfg.display_model_info_present_flag = true;
        }

        oxcf.pass = cfg.g_pass;
        oxcf.passes = if extra_cfg.passes == -1 {
            if cfg.g_pass == AOM_RC_ONE_PASS {
                1
            } else {
                2
            }
        } else {
            extra_cfg.passes
        };

        oxcf.rc_cfg.max_intra_bitrate_pct = extra_cfg.rc_max_intra_bitrate_pct;
        oxcf.rc_cfg.max_inter_bitrate_pct = extra_cfg.rc_max_inter_bitrate_pct;
        oxcf.rc_cfg.gf_cbr_boost_pct = extra_cfg.gf_cbr_boost_pct;
        oxcf.rc_cfg.mode = cfg.rc_end_usage;
        oxcf.rc_cfg.min_cr = extra_cfg.min_cr;
        oxcf.rc_cfg.best_allowed_q = if extra_cfg.lossless != 0 {
            0
        } else {
            av1_quantizer_to_qindex(cfg.rc_min_quantizer as i32)
        };
        oxcf.rc_cfg.worst_allowed_q = if extra_cfg.lossless != 0 {
            0
        } else {
            av1_quantizer_to_qindex(cfg.rc_max_quantizer as i32)
        };
        oxcf.rc_cfg.cq_level = av1_quantizer_to_qindex(extra_cfg.cq_level as i32);
        oxcf.rc_cfg.under_shoot_pct = cfg.rc_undershoot_pct as i32;
        oxcf.rc_cfg.over_shoot_pct = cfg.rc_overshoot_pct as i32;
        oxcf.rc_cfg.maximum_buffer_size_ms = i64::from(cfg.rc_buf_sz);
        oxcf.rc_cfg.starting_buffer_level_ms = i64::from(cfg.rc_buf_initial_sz);
        oxcf.rc_cfg.optimal_buffer_level_ms = i64::from(cfg.rc_buf_optimal_sz);
        oxcf.rc_cfg.target_bandwidth = i64::from(1000u32.wrapping_mul(cfg.rc_target_bitrate));
        oxcf.rc_cfg.drop_frames_water_mark = cfg.rc_dropframe_thresh as i32;
        oxcf.rc_cfg.vbr_corpus_complexity_lap = extra_cfg.vbr_corpus_complexity_lap;
        oxcf.rc_cfg.vbrbias = cfg.rc_2pass_vbr_bias_pct as i32;
        oxcf.rc_cfg.vbrmin_section = cfg.rc_2pass_vbr_minsection_pct as i32;
        oxcf.rc_cfg.vbrmax_section = cfg.rc_2pass_vbr_maxsection_pct as i32;
        oxcf.rc_cfg.force_max_q = extra_cfg.force_max_q as i32;

        oxcf.tool_cfg.bit_depth = cfg.g_bit_depth;
        oxcf.tool_cfg.cdef_control = extra_cfg.enable_cdef as CDEF_CONTROL;
        oxcf.tool_cfg.enable_restoration =
            cfg.g_usage != AOM_USAGE_REALTIME && extra_cfg.enable_restoration != 0;
        oxcf.tool_cfg.force_video_mode = extra_cfg.force_video_mode != 0;
        oxcf.tool_cfg.enable_palette = extra_cfg.enable_palette != 0;
        oxcf.tool_cfg.enable_ref_frame_mvs =
            extra_cfg.allow_ref_frame_mvs != 0 && cfg.large_scale_tile == 0;
        oxcf.tool_cfg.superblock_size = extra_cfg.superblock_size;
        oxcf.tool_cfg.enable_monochrome = cfg.monochrome != 0;
        oxcf.tool_cfg.full_still_picture_hdr = cfg.full_still_picture_hdr != 0;
        oxcf.tool_cfg.enable_dual_filter = extra_cfg.enable_dual_filter != 0;
        oxcf.tool_cfg.enable_order_hint = extra_cfg.enable_order_hint != 0;
        oxcf.tool_cfg.enable_interintra_comp = extra_cfg.enable_interintra_comp != 0;
        oxcf.tool_cfg.ref_frame_mvs_present =
            (extra_cfg.enable_ref_frame_mvs & extra_cfg.enable_order_hint) != 0;
        oxcf.tool_cfg.enable_global_motion = extra_cfg.enable_global_motion != 0
            && cfg.g_usage != AOM_USAGE_REALTIME
            && cfg.large_scale_tile == 0;
        oxcf.tool_cfg.error_resilient_mode =
            (cfg.g_error_resilient | extra_cfg.error_resilient_mode as aom_codec_er_flags_t) != 0;
        oxcf.tool_cfg.frame_parallel_decoding_mode = extra_cfg.frame_parallel_decoding_mode != 0;

        oxcf.q_cfg.using_qm = extra_cfg.enable_qm != 0;
        oxcf.q_cfg.qm_minlevel = extra_cfg.qm_min as i32;
        oxcf.q_cfg.qm_maxlevel = extra_cfg.qm_max as i32;
        oxcf.q_cfg.quant_b_adapt = extra_cfg.quant_b_adapt;
        oxcf.q_cfg.enable_chroma_deltaq = extra_cfg.enable_chroma_deltaq != 0;
        oxcf.q_cfg.aq_mode = extra_cfg.aq_mode;
        oxcf.q_cfg.deltaq_mode = extra_cfg.deltaq_mode;
        oxcf.q_cfg.deltaq_strength = extra_cfg.deltaq_strength;
        oxcf.q_cfg.use_fixed_qp_offsets = if oxcf.rc_cfg.mode == AOM_Q {
            cfg.use_fixed_qp_offsets as i32
        } else {
            0
        };
        oxcf.q_cfg.enable_hdr_deltaq = oxcf.q_cfg.deltaq_mode as i32 == DELTA_Q_HDR as i32
            && cfg.g_bit_depth == AOM_BITS_10
            && extra_cfg.color_primaries == AOM_CICP_CP_BT_2020;
        oxcf.tool_cfg.enable_deltalf_mode =
            oxcf.q_cfg.deltaq_mode as i32 != NO_DELTA_Q as i32 && extra_cfg.deltalf_mode != 0;

        oxcf.cost_upd_freq.coeff = extra_cfg.coeff_cost_upd_freq;
        oxcf.cost_upd_freq.mode = extra_cfg.mode_cost_upd_freq;
        oxcf.cost_upd_freq.mv = if cfg.kf_max_dist != 0 {
            extra_cfg.mv_cost_upd_freq
        } else {
            COST_UPD_OFF
        };
        oxcf.cost_upd_freq.dv = extra_cfg.dv_cost_upd_freq;

        oxcf.resize_cfg.resize_mode = cfg.rc_resize_mode as RESIZE_MODE;
        oxcf.resize_cfg.resize_scale_denominator = cfg.rc_resize_denominator as u8;
        oxcf.resize_cfg.resize_kf_scale_denominator = cfg.rc_resize_kf_denominator as u8;
        if oxcf.resize_cfg.resize_mode as i32 == RESIZE_FIXED as i32
            && i32::from(oxcf.resize_cfg.resize_scale_denominator) == SCALE_NUMERATOR
            && i32::from(oxcf.resize_cfg.resize_kf_scale_denominator) == SCALE_NUMERATOR
        {
            oxcf.resize_cfg.resize_mode = RESIZE_NONE as RESIZE_MODE;
        }

        oxcf.algo_cfg.enable_overlay = extra_cfg.enable_overlay != 0;
        oxcf.algo_cfg.disable_trellis_quant = extra_cfg.disable_trellis_quant as i32;
        oxcf.algo_cfg.sharpness = extra_cfg.sharpness as i32;
        oxcf.algo_cfg.enable_adaptive_sharpness = extra_cfg.enable_adaptive_sharpness != 0;
        oxcf.algo_cfg.arnr_max_frames = extra_cfg.arnr_max_frames as i32;
        oxcf.algo_cfg.arnr_strength = extra_cfg.arnr_strength as i32;
        oxcf.algo_cfg.cdf_update_mode = extra_cfg.cdf_update_mode as u8;
        oxcf.algo_cfg.enable_tpl_model =
            oxcf.resize_cfg.resize_mode as i32 == 0 && extra_cfg.enable_tpl_model != 0;
        oxcf.algo_cfg.loopfilter_control = extra_cfg.loopfilter_control;
        oxcf.algo_cfg.skip_postproc_filtering = extra_cfg.skip_postproc_filtering != 0;
        oxcf.algo_cfg.mode_ref_delta_enabled = extra_cfg.mode_ref_delta_enabled;
        oxcf.algo_cfg.screen_detection_mode = extra_cfg.screen_detection_mode;

        oxcf.twopass_stats_in = cfg.rc_twopass_stats_in;
        if !extra_cfg.two_pass_output.is_null() {
            oxcf.two_pass_output = extra_cfg.two_pass_output;
        }
        oxcf.second_pass_log = extra_cfg.second_pass_log;

        oxcf.kf_cfg.fwd_kf_enabled = cfg.fwd_kf_enabled != 0;
        oxcf.kf_cfg.auto_key = cfg.kf_mode == AOM_KF_AUTO && cfg.kf_min_dist != cfg.kf_max_dist;
        oxcf.kf_cfg.key_freq_min = cfg.kf_min_dist as i32;
        oxcf.kf_cfg.key_freq_max = cfg.kf_max_dist as i32;
        oxcf.kf_cfg.sframe_dist = cfg.sframe_dist as i32;
        oxcf.kf_cfg.sframe_mode = cfg.sframe_mode as i32;
        oxcf.kf_cfg.enable_sframe = extra_cfg.s_frame_mode != 0;
        oxcf.kf_cfg.enable_keyframe_filtering = if cfg.kf_max_dist == 0 {
            0
        } else {
            extra_cfg.enable_keyframe_filtering as i32
        };
        oxcf.kf_cfg.fwd_kf_dist = extra_cfg.fwd_kf_dist;
        oxcf.kf_cfg.enable_intrabc = extra_cfg.enable_intrabc != 0;

        let min_dim = cfg.g_w.min(cfg.g_h);
        oxcf.speed = extra_cfg.cpu_used;
        if oxcf.mode as i32 == REALTIME as i32 && min_dim >= 1080 && oxcf.speed < 7 {
            oxcf.speed = 7;
        }
        let low_complexity_supported = cfg.g_usage == AOM_USAGE_GOOD_QUALITY
            && (1..=3).contains(&oxcf.speed)
            && (608..=1080).contains(&min_dim)
            && extra_cfg.sharpness != 3;
        oxcf.enable_low_complexity_decode =
            u32::from(extra_cfg.enable_low_complexity_decode != 0 && low_complexity_supported);

        oxcf.color_cfg.color_primaries = extra_cfg.color_primaries;
        oxcf.color_cfg.transfer_characteristics = extra_cfg.transfer_characteristics;
        oxcf.color_cfg.matrix_coefficients = extra_cfg.matrix_coefficients;
        oxcf.color_cfg.color_range = extra_cfg.color_range as aom_color_range_t;
        oxcf.color_cfg.chroma_sample_position = extra_cfg.chroma_sample_position;

        oxcf.gf_cfg.lag_in_frames = clamp(cfg.g_lag_in_frames as i32, 0, MAX_LAG_BUFFERS);
        if oxcf.mode as i32 == GOOD as i32 && (32..39).contains(&oxcf.gf_cfg.lag_in_frames) {
            oxcf.gf_cfg.lag_in_frames = 39;
        }
        oxcf.gf_cfg.enable_auto_arf = extra_cfg.enable_auto_alt_ref != 0;
        oxcf.gf_cfg.enable_auto_brf = extra_cfg.enable_auto_bwd_ref != 0;
        oxcf.gf_cfg.min_gf_interval = extra_cfg.min_gf_interval as i32;
        oxcf.gf_cfg.max_gf_interval = extra_cfg.max_gf_interval as i32;
        oxcf.gf_cfg.gf_min_pyr_height = extra_cfg.gf_min_pyr_height as i32;
        oxcf.gf_cfg.gf_max_pyr_height = extra_cfg.gf_max_pyr_height as i32;

        oxcf.tune_cfg.tuning = extra_cfg.tuning;
        oxcf.tune_cfg.vmaf_model_path = extra_cfg.vmaf_model_path;
        oxcf.tune_cfg.content = extra_cfg.content;
        if cfg.large_scale_tile != 0 {
            oxcf.tune_cfg.film_grain_test_vector = 0;
            oxcf.tune_cfg.film_grain_table_filename = ::core::ptr::null();
        } else {
            oxcf.tune_cfg.film_grain_test_vector = extra_cfg.film_grain_test_vector;
            oxcf.tune_cfg.film_grain_table_filename = extra_cfg.film_grain_table_filename;
        }
        oxcf.tune_cfg.dist_metric = extra_cfg.dist_metric;

        oxcf.noise_level = extra_cfg.noise_level;
        oxcf.noise_block_size = extra_cfg.noise_block_size;
        oxcf.enable_dnl_denoising = extra_cfg.enable_dnl_denoising;

        oxcf.tile_cfg.num_tile_groups = if cfg.large_scale_tile != 0 {
            1
        } else {
            extra_cfg.num_tg
        };
        oxcf.tile_cfg.mtu = extra_cfg.mtu_size;
        oxcf.tile_cfg.enable_large_scale_tile = cfg.large_scale_tile != 0;
        oxcf.tile_cfg.enable_single_tile_decoding =
            oxcf.tile_cfg.enable_large_scale_tile && extra_cfg.single_tile_decoding != 0;
        if extra_cfg.auto_tiles != 0 {
            set_auto_tiles(&mut oxcf.tile_cfg, cfg.g_w, cfg.g_h, cfg.g_threads);
            extra_cfg.tile_columns = oxcf.tile_cfg.tile_columns as u32;
            extra_cfg.tile_rows = oxcf.tile_cfg.tile_rows as u32;
        } else {
            oxcf.tile_cfg.tile_columns = extra_cfg.tile_columns as i32;
            oxcf.tile_cfg.tile_rows = extra_cfg.tile_rows as i32;
        }
        oxcf.tile_cfg.tile_width_count = cfg.tile_width_count.min(64);
        oxcf.tile_cfg.tile_height_count = cfg.tile_height_count.min(64);
        for i in 0..(oxcf.tile_cfg.tile_width_count.max(0) as usize) {
            oxcf.tile_cfg.tile_widths[i] = cfg.tile_widths[i];
        }
        for i in 0..(oxcf.tile_cfg.tile_height_count.max(0) as usize) {
            oxcf.tile_cfg.tile_heights[i] = cfg.tile_heights[i];
        }
        if oxcf.tile_cfg.enable_large_scale_tile
            && extra_cfg.superblock_size != AOM_SUPERBLOCK_SIZE_64X64
            && extra_cfg.superblock_size != AOM_SUPERBLOCK_SIZE_128X128
        {
            oxcf.tool_cfg.superblock_size = AOM_SUPERBLOCK_SIZE_64X64;
        }

        oxcf.ref_frm_cfg.max_reference_frames = extra_cfg.max_reference_frames as u32;
        oxcf.ref_frm_cfg.enable_reduced_reference_set = extra_cfg.enable_reduced_reference_set != 0;
        oxcf.ref_frm_cfg.enable_onesided_comp = extra_cfg.enable_onesided_comp != 0;
        oxcf.row_mt = extra_cfg.row_mt != 0;
        oxcf.fp_mt = extra_cfg.fp_mt != 0;

        oxcf.motion_mode_cfg.enable_obmc = extra_cfg.enable_obmc != 0;
        oxcf.motion_mode_cfg.enable_warped_motion = extra_cfg.enable_warped_motion != 0;
        if cfg.g_usage == AOM_USAGE_REALTIME
            && oxcf.speed >= 7
            && oxcf.tune_cfg.content == AOM_CONTENT_SCREEN
        {
            oxcf.motion_mode_cfg.enable_warped_motion = false;
            oxcf.motion_mode_cfg.allow_warped_motion = false;
        } else {
            oxcf.motion_mode_cfg.allow_warped_motion =
                (extra_cfg.allow_warped_motion & extra_cfg.enable_warped_motion) != 0;
        }

        oxcf.part_cfg.enable_rect_partitions = extra_cfg.enable_rect_partitions != 0;
        oxcf.part_cfg.enable_ab_partitions = extra_cfg.enable_ab_partitions != 0;
        oxcf.part_cfg.enable_1to4_partitions = extra_cfg.enable_1to4_partitions != 0;
        oxcf.part_cfg.min_partition_size = extra_cfg.min_partition_size as BLOCK_SIZE;
        oxcf.part_cfg.max_partition_size = extra_cfg.max_partition_size as BLOCK_SIZE;

        oxcf.intra_mode_cfg.enable_angle_delta = extra_cfg.enable_angle_delta != 0;
        oxcf.intra_mode_cfg.enable_intra_edge_filter = extra_cfg.enable_intra_edge_filter != 0;
        oxcf.intra_mode_cfg.enable_filter_intra = extra_cfg.enable_filter_intra != 0;
        oxcf.intra_mode_cfg.enable_smooth_intra = extra_cfg.enable_smooth_intra != 0;
        oxcf.intra_mode_cfg.enable_paeth_intra = extra_cfg.enable_paeth_intra != 0;
        oxcf.intra_mode_cfg.enable_cfl_intra = extra_cfg.enable_cfl_intra != 0;
        oxcf.intra_mode_cfg.enable_directional_intra = extra_cfg.enable_directional_intra != 0;
        oxcf.intra_mode_cfg.enable_diagonal_intra = extra_cfg.enable_diagonal_intra != 0;
        oxcf.intra_mode_cfg.auto_intra_tools_off = extra_cfg.auto_intra_tools_off != 0;

        oxcf.txfm_cfg.enable_tx64 = extra_cfg.enable_tx64 != 0;
        oxcf.txfm_cfg.enable_flip_idtx = extra_cfg.enable_flip_idtx != 0;
        oxcf.txfm_cfg.enable_rect_tx = extra_cfg.enable_rect_tx != 0;
        oxcf.txfm_cfg.reduced_tx_type_set = extra_cfg.reduced_tx_type_set != 0;
        oxcf.txfm_cfg.use_intra_dct_only = extra_cfg.use_intra_dct_only != 0;
        oxcf.txfm_cfg.use_inter_dct_only = extra_cfg.use_inter_dct_only != 0;
        oxcf.txfm_cfg.use_intra_default_tx_only = extra_cfg.use_intra_default_tx_only != 0;
        oxcf.txfm_cfg.enable_tx_size_search = extra_cfg.enable_tx_size_search != 0;

        oxcf.comp_type_cfg.enable_dist_wtd_comp =
            (extra_cfg.enable_dist_wtd_comp & extra_cfg.enable_order_hint) != 0;
        oxcf.comp_type_cfg.enable_masked_comp = extra_cfg.enable_masked_comp != 0;
        oxcf.comp_type_cfg.enable_diff_wtd_comp =
            (extra_cfg.enable_masked_comp & extra_cfg.enable_diff_wtd_comp) != 0;
        oxcf.comp_type_cfg.enable_interinter_wedge =
            (extra_cfg.enable_masked_comp & extra_cfg.enable_interinter_wedge) != 0;
        oxcf.comp_type_cfg.enable_smooth_interintra =
            extra_cfg.enable_interintra_comp != 0 && extra_cfg.enable_smooth_interintra != 0;
        oxcf.comp_type_cfg.enable_interintra_wedge =
            (extra_cfg.enable_interintra_comp & extra_cfg.enable_interintra_wedge) != 0;

        if extra_cfg.lossless != 0 || cfg.large_scale_tile != 0 {
            disable_superres(&mut oxcf.superres_cfg);
        } else {
            oxcf.superres_cfg.superres_mode = cfg.rc_superres_mode;
            oxcf.superres_cfg.superres_scale_denominator = cfg.rc_superres_denominator as u8;
            oxcf.superres_cfg.superres_kf_scale_denominator = cfg.rc_superres_kf_denominator as u8;
            oxcf.superres_cfg.superres_qthresh =
                av1_quantizer_to_qindex(cfg.rc_superres_qthresh as i32);
            oxcf.superres_cfg.superres_kf_qthresh =
                av1_quantizer_to_qindex(cfg.rc_superres_kf_qthresh as i32);
            if oxcf.superres_cfg.superres_mode == AOM_SUPERRES_FIXED
                && i32::from(oxcf.superres_cfg.superres_scale_denominator) == SCALE_NUMERATOR
                && i32::from(oxcf.superres_cfg.superres_kf_scale_denominator) == SCALE_NUMERATOR
            {
                disable_superres(&mut oxcf.superres_cfg);
            }
            if oxcf.superres_cfg.superres_mode == AOM_SUPERRES_QTHRESH
                && oxcf.superres_cfg.superres_qthresh == 255
                && oxcf.superres_cfg.superres_kf_qthresh == 255
            {
                disable_superres(&mut oxcf.superres_cfg);
            }
        }
        oxcf.superres_cfg.enable_superres =
            oxcf.superres_cfg.superres_mode != AOM_SUPERRES_NONE && extra_cfg.enable_superres != 0;
        if !oxcf.superres_cfg.enable_superres {
            disable_superres(&mut oxcf.superres_cfg);
        }

        if oxcf.input_cfg.limit == 1 {
            oxcf.dec_model_cfg.display_model_info_present_flag = false;
            oxcf.dec_model_cfg.timing_info_present = false;
        }

        oxcf.save_as_annexb = cfg.save_as_annexb != 0;
        oxcf.unit_test_cfg.motion_vector_unit_test = extra_cfg.motion_vector_unit_test;
        oxcf.unit_test_cfg.sb_multipass_unit_test = extra_cfg.sb_multipass_unit_test;
        oxcf.target_seq_level_idx = extra_cfg.target_seq_level_idx;
        oxcf.tier_mask = extra_cfg.tier_mask;
        oxcf.partition_info_path = extra_cfg.partition_info_path;
        oxcf.enable_rate_guide_deltaq = extra_cfg.enable_rate_guide_deltaq;
        oxcf.rate_distribution_info = extra_cfg.rate_distribution_info;
        oxcf.strict_level_conformance = extra_cfg.strict_level_conformance;
        oxcf.kf_max_pyr_height = extra_cfg.kf_max_pyr_height;
        oxcf.sb_qp_sweep = extra_cfg.sb_qp_sweep;
    }

    pub(super) fn handle_tuning(extra_cfg: &mut av1_extracfg) {
        if extra_cfg.tuning == AOM_TUNE_IQ || extra_cfg.tuning == AOM_TUNE_SSIMULACRA2 {
            extra_cfg.enable_qm = 1;
            extra_cfg.qm_min = QM_FIRST_IQ_SSIMULACRA2 as u32;
            extra_cfg.qm_max = QM_LAST_IQ_SSIMULACRA2 as u32;
            extra_cfg.sharpness = 7;
            extra_cfg.dist_metric = AOM_DIST_METRIC_QM_PSNR;
            extra_cfg.enable_cdef = CDEF_ADAPTIVE as u32;
            extra_cfg.enable_chroma_deltaq = 1;
            extra_cfg.deltaq_mode = DELTA_Q_VARIANCE_BOOST as i32 as DELTAQ_MODE;
            extra_cfg.screen_detection_mode = AOM_SCREEN_DETECTION_ANTIALIASING_AWARE;
        }
        if extra_cfg.tuning == AOM_TUNE_IQ {
            extra_cfg.enable_adaptive_sharpness = 1;
        }
    }

    /// Returns whichever string pointer should be freed after `update_extra_cfg`
    /// returns. Because `update_extra_cfg` commits `(*ctx).extra_cfg` before
    /// invoking `update_encoder_cfg`, ownership is determined by whether the
    /// committed slot now holds `new_ptr` rather than by the return status.
    pub(super) fn string_ptr_to_free(
        default_src: *const c_char,
        old_ptr: *const c_char,
        new_ptr: *const c_char,
        committed_ptr: *const c_char,
    ) -> Option<*const c_char> {
        let candidate = if committed_ptr == new_ptr {
            old_ptr
        } else {
            new_ptr
        };
        (candidate != default_src && !candidate.is_null()).then_some(candidate)
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn validate_encoder_set_config_change(
        old_cfg: &aom_codec_enc_cfg_t,
        new_cfg: &aom_codec_enc_cfg_t,
        monochrome_on_init: bool,
        num_lap_buffers: i32,
        number_spatial_layers: i32,
        last_coded_width: i32,
        last_coded_height: i32,
        valid_ref_size: bool,
    ) -> Result<bool, &'static CStr> {
        let mut force_key = false;
        if new_cfg.g_w != old_cfg.g_w || new_cfg.g_h != old_cfg.g_h {
            // Even a lag of one can retain a previous source for first-pass analysis.
            if old_cfg.g_lag_in_frames != 0
                || new_cfg.g_lag_in_frames != 0
                || new_cfg.g_pass != AOM_RC_ONE_PASS
            {
                return Err(c"Cannot change width or height after initialization");
            }
            let allow_ref_scaled_upscale =
                new_cfg.g_forced_max_frame_width != 0 && new_cfg.g_forced_max_frame_height != 0;
            if number_spatial_layers == 1
                && last_coded_width != 0
                && last_coded_height != 0
                && (!valid_ref_size
                    || (!allow_ref_scaled_upscale
                        && (new_cfg.g_w as i32 > last_coded_width
                            || new_cfg.g_h as i32 > last_coded_height)))
            {
                force_key = true;
            }
        }
        if monochrome_on_init && new_cfg.monochrome == 0 {
            return Err(c"Cannot change to monochrome = 0 after init with monochrome");
        }
        if new_cfg.g_lag_in_frames > old_cfg.g_lag_in_frames {
            return Err(c"Cannot increase lag_in_frames");
        }
        if new_cfg.g_lag_in_frames != old_cfg.g_lag_in_frames && num_lap_buffers > 0 {
            return Err(c"Cannot change lag_in_frames if LAP is enabled");
        }
        Ok(force_key)
    }

    pub(super) fn get_frame_pkt_flags(droppable: i32, lib_flags: u32) -> aom_codec_frame_flags_t {
        let mut flags: aom_codec_frame_flags_t = lib_flags << 16;
        if lib_flags & FRAMEFLAGS_KEY as u32 != 0 {
            flags |= AOM_FRAME_IS_KEY;
        }
        if lib_flags & FRAMEFLAGS_INTRAONLY as u32 != 0 {
            flags |= AOM_FRAME_IS_INTRAONLY;
        }
        if lib_flags & FRAMEFLAGS_SWITCH as u32 != 0 {
            flags |= AOM_FRAME_IS_SWITCH;
        }
        if lib_flags & FRAMEFLAGS_ERROR_RESILIENT as u32 != 0 {
            flags |= AOM_FRAME_IS_ERROR_RESILIENT;
        }
        if droppable != 0 {
            flags |= AOM_FRAME_IS_DROPPABLE;
        }
        flags
    }

    pub(super) fn compute_src_border_in_pixels(
        mode: MODE,
        resize_needed: bool,
        default_border: i32,
        width: i32,
        height: i32,
        sb_size: BLOCK_SIZE,
    ) -> i32 {
        if mode as i32 != REALTIME as i32 || resize_needed {
            return default_border;
        }
        let sb_size_in_pixels_log2 = i32::from(mi_size_wide_log2[sb_size as usize]) + MI_SIZE_LOG2;
        let sb_mask = (1 << sb_size_in_pixels_log2) - 1;
        let sb_aligned_width = (width + sb_mask) & !sb_mask;
        let sb_aligned_height = (height + sb_mask) & !sb_mask;
        let border_pixels_width = (sb_aligned_width - width + 31) & !31;
        let border_pixels_height = (sb_aligned_height - height + 31) & !31;
        border_pixels_width.max(border_pixels_height).max(32)
    }

    pub(super) fn compute_cx_data_size(
        g_w: u32,
        g_h: u32,
        bps: i32,
        key_freq_max: i32,
        fwd_kf_enabled: bool,
    ) -> Option<usize> {
        const MIN_COMPRESSED_SIZE: usize = 8192;
        let aligned_w = (g_w.wrapping_add(31) & !31) as u64;
        let aligned_h = (g_h.wrapping_add(31) & !31) as u64;
        let uncompressed_frame_sz =
            (aligned_w.wrapping_mul(aligned_h).wrapping_mul(bps as u64) / 8) as usize;
        let (mult_num, mult_den) = if key_freq_max == 0 && !fwd_kf_enabled {
            (5usize, 2usize)
        } else {
            (8usize, 1usize)
        };
        if uncompressed_frame_sz > usize::MAX / mult_num {
            return None;
        }
        let data_sz = (uncompressed_frame_sz * mult_num) / mult_den;
        Some(data_sz.max(MIN_COMPRESSED_SIZE))
    }

    pub(super) fn compute_frame_timestamps(
        pts: aom_codec_pts_t,
        pts_offset: &mut aom_codec_pts_t,
        pts_offset_initialized: &mut u8,
        duration: u64,
        timestamp_ratio: &aom_rational64_t,
    ) -> Result<(i64, i64), &'static [u8]> {
        if *pts_offset_initialized == 0 {
            *pts_offset = pts;
            *pts_offset_initialized = 1;
        }
        if pts < *pts_offset {
            return Err(b"pts is smaller than initial pts");
        }
        let rel_pts = pts - *pts_offset;
        if rel_pts > i64::MAX / timestamp_ratio.num {
            return Err(b"conversion of relative pts to ticks would overflow");
        }
        let src_time_stamp = timebase_units_to_ticks(timestamp_ratio, rel_pts);
        if duration > i64::MAX as u64 {
            return Err(b"duration is too big");
        }
        let duration_i64 = duration as i64;
        if rel_pts > i64::MAX - duration_i64 {
            return Err(b"relative pts + duration is too big");
        }
        let pts_end = rel_pts + duration_i64;
        if pts_end > i64::MAX / timestamp_ratio.num {
            return Err(b"conversion of relative pts + duration to ticks would overflow");
        }
        let src_end_time_stamp = timebase_units_to_ticks(timestamp_ratio, pts_end);
        Ok((src_time_stamp, src_end_time_stamp))
    }

    pub(super) fn parse_target_seq_level_idx(val: i32) -> Result<(usize, AV1_LEVEL), i32> {
        let level = val % 100;
        let op_idx = val / 100;
        if !(0..MAX_NUM_OPERATING_POINTS).contains(&op_idx) {
            return Err(op_idx);
        }
        Ok((op_idx as usize, level as AV1_LEVEL))
    }

    pub(super) fn format_invalid_op_idx(dst: &mut [c_char], op_idx: i32) {
        let msg = format!("Invalid operating point index: {op_idx}");
        write_c_string(dst, msg.as_bytes());
    }

    pub(super) fn format_unknown_option(dst: &mut [c_char], name: &[u8]) {
        let mut buf = Vec::with_capacity(23 + name.len());
        buf.extend_from_slice(b"Cannot find aom option ");
        buf.extend_from_slice(name);
        write_c_string(dst, &buf);
    }

    pub(super) fn copy_gop_info(
        gop_info: &mut aom_gop_info_t,
        gf_size: i32,
        display_idx: &[i32; 250],
        layer_depth: &[i32; 250],
    ) {
        gop_info.gop_size = gf_size;
        for i in 0..(gf_size.max(0) as usize).min(250) {
            gop_info.coding_index[i] = i as i32;
            gop_info.display_index[i] = display_idx[i];
            gop_info.layer_depth[i] = layer_depth[i];
        }
    }

    pub(super) fn validate_svc_layer_id(
        data: &aom_svc_layer_id_t,
        ppi_sl: u32,
        ppi_tl: u32,
        svc_sl: i32,
        svc_tl: i32,
    ) -> bool {
        data.spatial_layer_id >= 0
            && data.temporal_layer_id >= 0
            && data.spatial_layer_id < ppi_sl as i32
            && data.temporal_layer_id < ppi_tl as i32
            && data.spatial_layer_id < svc_sl
            && data.temporal_layer_id < svc_tl
    }

    pub(super) fn validate_svc_params_counts(params: &aom_svc_params_t) -> bool {
        (1..=MAX_NUM_SPATIAL_LAYERS).contains(&params.number_spatial_layers)
            && (1..=MAX_NUM_TEMPORAL_LAYERS).contains(&params.number_temporal_layers)
    }

    pub(super) fn validate_svc_layer_ranges(
        params: &aom_svc_params_t,
        num_sl: u32,
        num_tl: u32,
    ) -> bool {
        let num_layers = (num_sl * num_tl) as usize;
        for layer in 0..num_layers {
            if params.max_quantizers[layer] > 63
                || params.min_quantizers[layer] < 0
                || params.min_quantizers[layer] > params.max_quantizers[layer]
            {
                return false;
            }
        }
        for sl in 0..(num_sl as usize) {
            if params.scaling_factor_den[sl] < params.scaling_factor_num[sl] {
                return false;
            }
        }
        true
    }

    pub(super) fn populate_svc_layer_contexts(
        params: &aom_svc_params_t,
        num_sl: u32,
        num_tl: u32,
        layer_contexts: &mut [LAYER_CONTEXT],
    ) -> i64 {
        let mut target_bandwidth: i64 = 0;
        for sl in 0..(num_sl as usize) {
            for tl in 0..(num_tl as usize) {
                let layer = sl * (num_tl as usize) + tl;
                let lc = &mut layer_contexts[layer];
                lc.max_q = params.max_quantizers[layer];
                lc.min_q = params.min_quantizers[layer];
                lc.scaling_factor_num = params.scaling_factor_num[sl].max(1);
                lc.scaling_factor_den = params.scaling_factor_den[sl].max(1);
                let layer_target_bitrate = params.layer_target_bitrate[layer];
                lc.layer_target_bitrate = if layer_target_bitrate > i32::MAX / 1000 {
                    i64::from(i32::MAX)
                } else {
                    i64::from(1000 * layer_target_bitrate)
                };
                lc.framerate_factor = params.framerate_factor[tl].max(1);
                if tl == (num_tl as usize) - 1 {
                    target_bandwidth += lc.layer_target_bitrate;
                }
            }
        }
        target_bandwidth
    }

    pub(super) fn validate_and_apply_svc_ref_frame_config(
        data: &aom_svc_ref_frame_config_t,
        rtc_ref: &mut RTC_REF,
    ) -> bool {
        rtc_ref.set_ref_frame_config = 1;
        for i in 0..(INTER_REFS_PER_FRAME as usize) {
            if data.reference[i] != 0 && data.reference[i] != 1 {
                return false;
            }
            if !(0..=7).contains(&data.ref_idx[i]) {
                return false;
            }
            rtc_ref.reference[i] = data.reference[i];
            rtc_ref.ref_idx[i] = data.ref_idx[i];
        }
        for i in 0..(REF_FRAMES as usize) {
            if data.refresh[i] != 0 && data.refresh[i] != 1 {
                return false;
            }
            rtc_ref.refresh[i] = data.refresh[i];
        }
        true
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub(super) enum StringOptionField {
        PartitionInfoPath,
        RateDistributionInfo,
        FilmGrainTable,
        TwoPassOutput,
        SecondPassLog,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub(super) enum OptionAction {
        Matched,
        SetString(StringOptionField),
        InvalidParam,
        NotFound,
    }

    /// Parses a formatted `"--name=value"` option buffer against
    /// `g_av1_codec_arg_defs`, updating `extra_cfg` (or `cfg` for tile lists).
    /// Explicit conflict messages are written directly into `err_detail` and
    /// take priority over parser errors recorded in `err_buf`.
    pub(super) fn apply_option(
        name_bytes: &[u8],
        opt_buf: &[u8],
        extra_cfg: &mut av1_extracfg,
        cfg: &mut aom_codec_enc_cfg_t,
        err_detail: &mut [c_char],
        err_buf: &mut [u8; ARG_ERR_MSG_MAX_LEN as usize],
    ) -> OptionAction {
        if let Some(arg) = arg_match(
            &g_av1_codec_arg_defs.enable_keyframe_filtering,
            opt_buf,
            None,
            Some(err_buf),
        ) {
            extra_cfg.enable_keyframe_filtering = arg_parse_uint(&arg, Some(err_buf));
        } else if let Some(arg) = arg_match(
            &g_av1_codec_arg_defs.min_gf_interval,
            opt_buf,
            None,
            Some(err_buf),
        ) {
            extra_cfg.min_gf_interval = arg_parse_uint(&arg, Some(err_buf));
        } else if let Some(arg) = arg_match(
            &g_av1_codec_arg_defs.max_gf_interval,
            opt_buf,
            None,
            Some(err_buf),
        ) {
            extra_cfg.max_gf_interval = arg_parse_uint(&arg, Some(err_buf));
        } else if let Some(arg) = arg_match(
            &g_av1_codec_arg_defs.gf_min_pyr_height,
            opt_buf,
            None,
            Some(err_buf),
        ) {
            extra_cfg.gf_min_pyr_height = arg_parse_uint(&arg, Some(err_buf));
        } else if let Some(arg) = arg_match(
            &g_av1_codec_arg_defs.gf_max_pyr_height,
            opt_buf,
            None,
            Some(err_buf),
        ) {
            extra_cfg.gf_max_pyr_height = arg_parse_uint(&arg, Some(err_buf));
        } else if let Some(arg) = arg_match(
            &g_av1_codec_arg_defs.cpu_used_av1,
            opt_buf,
            None,
            Some(err_buf),
        ) {
            extra_cfg.cpu_used = arg_parse_uint(&arg, Some(err_buf)) as i32;
        } else if let Some(arg) = arg_match(
            &g_av1_codec_arg_defs.auto_altref,
            opt_buf,
            None,
            Some(err_buf),
        ) {
            extra_cfg.enable_auto_alt_ref = arg_parse_uint(&arg, Some(err_buf));
        } else if let Some(arg) = arg_match(
            &g_av1_codec_arg_defs.noise_sens,
            opt_buf,
            None,
            Some(err_buf),
        ) {
            extra_cfg.noise_sensitivity = arg_parse_uint(&arg, Some(err_buf));
        } else if let Some(arg) = arg_match(
            &g_av1_codec_arg_defs.sharpness,
            opt_buf,
            None,
            Some(err_buf),
        ) {
            extra_cfg.sharpness = arg_parse_uint(&arg, Some(err_buf));
        } else if let Some(arg) = arg_match(
            &g_av1_codec_arg_defs.enable_adaptive_sharpness,
            opt_buf,
            None,
            Some(err_buf),
        ) {
            extra_cfg.enable_adaptive_sharpness = arg_parse_int(&arg, Some(err_buf)) as u32;
        } else if let Some(arg) = arg_match(
            &g_av1_codec_arg_defs.static_thresh,
            opt_buf,
            None,
            Some(err_buf),
        ) {
            extra_cfg.static_thresh = arg_parse_uint(&arg, Some(err_buf));
        } else if let Some(arg) =
            arg_match(&g_av1_codec_arg_defs.rowmtarg, opt_buf, None, Some(err_buf))
        {
            extra_cfg.row_mt = arg_parse_uint(&arg, Some(err_buf));
        } else if let Some(arg) =
            arg_match(&g_av1_codec_arg_defs.fpmtarg, opt_buf, None, Some(err_buf))
        {
            extra_cfg.fp_mt = arg_parse_uint(&arg, Some(err_buf));
        } else if let Some(arg) = arg_match(
            &g_av1_codec_arg_defs.tile_cols,
            opt_buf,
            None,
            Some(err_buf),
        ) {
            extra_cfg.tile_columns = arg_parse_uint(&arg, Some(err_buf));
            if extra_cfg.auto_tiles != 0 {
                write_c_string(
                    err_detail,
                    b"Cannot set tile-cols because auto-tiles is already set.",
                );
                return OptionAction::InvalidParam;
            }
        } else if let Some(arg) = arg_match(
            &g_av1_codec_arg_defs.tile_rows,
            opt_buf,
            None,
            Some(err_buf),
        ) {
            extra_cfg.tile_rows = arg_parse_uint(&arg, Some(err_buf));
            if extra_cfg.auto_tiles != 0 {
                write_c_string(
                    err_detail,
                    b"Cannot set tile-rows because auto-tiles is already set.",
                );
                return OptionAction::InvalidParam;
            }
        } else if let Some(arg) = arg_match(
            &g_av1_codec_arg_defs.auto_tiles,
            opt_buf,
            None,
            Some(err_buf),
        ) {
            extra_cfg.auto_tiles = arg_parse_uint(&arg, Some(err_buf));
        } else if let Some(arg) = arg_match(
            &g_av1_codec_arg_defs.enable_tpl_model,
            opt_buf,
            None,
            Some(err_buf),
        ) {
            extra_cfg.enable_tpl_model = arg_parse_uint(&arg, Some(err_buf));
        } else if let Some(arg) = arg_match(
            &g_av1_codec_arg_defs.arnr_maxframes,
            opt_buf,
            None,
            Some(err_buf),
        ) {
            extra_cfg.arnr_max_frames = arg_parse_uint(&arg, Some(err_buf));
        } else if let Some(arg) = arg_match(
            &g_av1_codec_arg_defs.arnr_strength,
            opt_buf,
            None,
            Some(err_buf),
        ) {
            extra_cfg.arnr_strength = arg_parse_uint(&arg, Some(err_buf));
        } else if let Some(arg) = arg_match(
            &g_av1_codec_arg_defs.tune_metric,
            opt_buf,
            None,
            Some(err_buf),
        ) {
            extra_cfg.tuning = arg_parse_enum(&arg, Some(err_buf)) as aom_tune_metric;
            handle_tuning(extra_cfg);
        } else if arg_match(
            &g_av1_codec_arg_defs.partition_info_path,
            opt_buf,
            None,
            Some(err_buf),
        )
        .is_some()
        {
            return OptionAction::SetString(StringOptionField::PartitionInfoPath);
        } else if let Some(arg) = arg_match(
            &g_av1_codec_arg_defs.enable_rate_guide_deltaq,
            opt_buf,
            None,
            Some(err_buf),
        ) {
            extra_cfg.enable_rate_guide_deltaq = arg_parse_uint(&arg, Some(err_buf));
        } else if arg_match(
            &g_av1_codec_arg_defs.rate_distribution_info,
            opt_buf,
            None,
            Some(err_buf),
        )
        .is_some()
        {
            return OptionAction::SetString(StringOptionField::RateDistributionInfo);
        } else if let Some(arg) = arg_match(
            &g_av1_codec_arg_defs.dist_metric,
            opt_buf,
            None,
            Some(err_buf),
        ) {
            extra_cfg.dist_metric = arg_parse_enum(&arg, Some(err_buf)) as aom_dist_metric;
        } else if let Some(arg) =
            arg_match(&g_av1_codec_arg_defs.cq_level, opt_buf, None, Some(err_buf))
        {
            extra_cfg.cq_level = arg_parse_uint(&arg, Some(err_buf));
        } else if let Some(arg) = arg_match(
            &g_av1_codec_arg_defs.max_intra_rate_pct,
            opt_buf,
            None,
            Some(err_buf),
        ) {
            extra_cfg.rc_max_intra_bitrate_pct = arg_parse_uint(&arg, Some(err_buf));
        } else if let Some(arg) = arg_match(
            &g_av1_codec_arg_defs.max_inter_rate_pct,
            opt_buf,
            None,
            Some(err_buf),
        ) {
            extra_cfg.rc_max_inter_bitrate_pct = arg_parse_uint(&arg, Some(err_buf));
        } else if let Some(arg) = arg_match(
            &g_av1_codec_arg_defs.gf_cbr_boost_pct,
            opt_buf,
            None,
            Some(err_buf),
        ) {
            extra_cfg.gf_cbr_boost_pct = arg_parse_uint(&arg, Some(err_buf));
        } else if let Some(arg) =
            arg_match(&g_av1_codec_arg_defs.lossless, opt_buf, None, Some(err_buf))
        {
            extra_cfg.lossless = arg_parse_uint(&arg, Some(err_buf));
        } else if let Some(arg) = arg_match(
            &g_av1_codec_arg_defs.enable_cdef,
            opt_buf,
            None,
            Some(err_buf),
        ) {
            extra_cfg.enable_cdef = arg_parse_uint(&arg, Some(err_buf));
        } else if let Some(arg) = arg_match(
            &g_av1_codec_arg_defs.enable_restoration,
            opt_buf,
            None,
            Some(err_buf),
        ) {
            extra_cfg.enable_restoration = arg_parse_uint(&arg, Some(err_buf));
        } else if let Some(arg) = arg_match(
            &g_av1_codec_arg_defs.force_video_mode,
            opt_buf,
            None,
            Some(err_buf),
        ) {
            extra_cfg.force_video_mode = arg_parse_uint(&arg, Some(err_buf));
        } else if let Some(arg) = arg_match(
            &g_av1_codec_arg_defs.enable_obmc,
            opt_buf,
            None,
            Some(err_buf),
        ) {
            extra_cfg.enable_obmc = arg_parse_uint(&arg, Some(err_buf));
        } else if let Some(arg) = arg_match(
            &g_av1_codec_arg_defs.disable_trellis_quant,
            opt_buf,
            None,
            Some(err_buf),
        ) {
            extra_cfg.disable_trellis_quant = arg_parse_uint(&arg, Some(err_buf));
        } else if let Some(arg) = arg_match(
            &g_av1_codec_arg_defs.enable_qm,
            opt_buf,
            None,
            Some(err_buf),
        ) {
            extra_cfg.enable_qm = arg_parse_uint(&arg, Some(err_buf));
        } else if let Some(arg) =
            arg_match(&g_av1_codec_arg_defs.qm_max, opt_buf, None, Some(err_buf))
        {
            extra_cfg.qm_max = arg_parse_uint(&arg, Some(err_buf));
        } else if let Some(arg) =
            arg_match(&g_av1_codec_arg_defs.qm_min, opt_buf, None, Some(err_buf))
        {
            extra_cfg.qm_min = arg_parse_uint(&arg, Some(err_buf));
        } else if let Some(arg) =
            arg_match(&g_av1_codec_arg_defs.num_tg, opt_buf, None, Some(err_buf))
        {
            extra_cfg.num_tg = arg_parse_uint(&arg, Some(err_buf));
        } else if let Some(arg) =
            arg_match(&g_av1_codec_arg_defs.mtu_size, opt_buf, None, Some(err_buf))
        {
            extra_cfg.mtu_size = arg_parse_uint(&arg, Some(err_buf));
        } else if let Some(arg) = arg_match(
            &g_av1_codec_arg_defs.timing_info,
            opt_buf,
            None,
            Some(err_buf),
        ) {
            extra_cfg.timing_info_type =
                arg_parse_enum(&arg, Some(err_buf)) as aom_timing_info_type_t;
        } else if let Some(arg) = arg_match(
            &g_av1_codec_arg_defs.frame_parallel_decoding,
            opt_buf,
            None,
            Some(err_buf),
        ) {
            extra_cfg.frame_parallel_decoding_mode = arg_parse_uint(&arg, Some(err_buf));
        } else if let Some(arg) = arg_match(
            &g_av1_codec_arg_defs.enable_dual_filter,
            opt_buf,
            None,
            Some(err_buf),
        ) {
            extra_cfg.enable_dual_filter = arg_parse_uint(&arg, Some(err_buf)) as i32;
        } else if let Some(arg) = arg_match(
            &g_av1_codec_arg_defs.enable_chroma_deltaq,
            opt_buf,
            None,
            Some(err_buf),
        ) {
            extra_cfg.enable_chroma_deltaq = arg_parse_uint(&arg, Some(err_buf));
        } else if let Some(arg) =
            arg_match(&g_av1_codec_arg_defs.aq_mode, opt_buf, None, Some(err_buf))
        {
            extra_cfg.aq_mode = arg_parse_uint(&arg, Some(err_buf)) as AQ_MODE;
        } else if let Some(arg) = arg_match(
            &g_av1_codec_arg_defs.deltaq_mode,
            opt_buf,
            None,
            Some(err_buf),
        ) {
            extra_cfg.deltaq_mode = arg_parse_uint(&arg, Some(err_buf)) as DELTAQ_MODE;
        } else if let Some(arg) = arg_match(
            &g_av1_codec_arg_defs.deltaq_strength,
            opt_buf,
            None,
            Some(err_buf),
        ) {
            extra_cfg.deltaq_strength = arg_parse_uint(&arg, Some(err_buf));
        } else if let Some(arg) = arg_match(
            &g_av1_codec_arg_defs.deltalf_mode,
            opt_buf,
            None,
            Some(err_buf),
        ) {
            extra_cfg.deltalf_mode = arg_parse_uint(&arg, Some(err_buf)) as i32;
        } else if let Some(arg) = arg_match(
            &g_av1_codec_arg_defs.frame_periodic_boost,
            opt_buf,
            None,
            Some(err_buf),
        ) {
            extra_cfg.frame_periodic_boost = arg_parse_uint(&arg, Some(err_buf));
        } else if let Some(arg) = arg_match(
            &g_av1_codec_arg_defs.tune_content,
            opt_buf,
            None,
            Some(err_buf),
        ) {
            extra_cfg.content = arg_parse_enum(&arg, Some(err_buf)) as aom_tune_content;
        } else if let Some(arg) = arg_match(
            &g_av1_codec_arg_defs.input_color_primaries,
            opt_buf,
            None,
            Some(err_buf),
        ) {
            extra_cfg.color_primaries =
                arg_parse_enum(&arg, Some(err_buf)) as aom_color_primaries_t;
        } else if let Some(arg) = arg_match(
            &g_av1_codec_arg_defs.input_transfer_characteristics,
            opt_buf,
            None,
            Some(err_buf),
        ) {
            extra_cfg.transfer_characteristics =
                arg_parse_enum(&arg, Some(err_buf)) as aom_transfer_characteristics_t;
        } else if let Some(arg) = arg_match(
            &g_av1_codec_arg_defs.input_matrix_coefficients,
            opt_buf,
            None,
            Some(err_buf),
        ) {
            extra_cfg.matrix_coefficients =
                arg_parse_enum(&arg, Some(err_buf)) as aom_matrix_coefficients_t;
        } else if let Some(arg) = arg_match(
            &g_av1_codec_arg_defs.input_chroma_sample_position,
            opt_buf,
            None,
            Some(err_buf),
        ) {
            extra_cfg.chroma_sample_position =
                arg_parse_enum(&arg, Some(err_buf)) as aom_chroma_sample_position_t;
        } else if let Some(arg) = arg_match(
            &g_av1_codec_arg_defs.superblock_size,
            opt_buf,
            None,
            Some(err_buf),
        ) {
            extra_cfg.superblock_size =
                arg_parse_enum(&arg, Some(err_buf)) as aom_superblock_size_t;
        } else if let Some(arg) = arg_match(
            &g_av1_codec_arg_defs.error_resilient_mode,
            opt_buf,
            None,
            Some(err_buf),
        ) {
            extra_cfg.error_resilient_mode = arg_parse_int(&arg, Some(err_buf));
        } else if let Some(arg) = arg_match(
            &g_av1_codec_arg_defs.sframe_mode,
            opt_buf,
            None,
            Some(err_buf),
        ) {
            extra_cfg.s_frame_mode = arg_parse_int(&arg, Some(err_buf));
        } else if let Some(arg) = arg_match(
            &g_av1_codec_arg_defs.film_grain_test,
            opt_buf,
            None,
            Some(err_buf),
        ) {
            extra_cfg.film_grain_test_vector = arg_parse_int(&arg, Some(err_buf));
        } else if arg_match(
            &g_av1_codec_arg_defs.film_grain_table,
            opt_buf,
            None,
            Some(err_buf),
        )
        .is_some()
        {
            return OptionAction::SetString(StringOptionField::FilmGrainTable);
        } else if let Some(arg) = arg_match(
            &g_av1_codec_arg_defs.cdf_update_mode,
            opt_buf,
            None,
            Some(err_buf),
        ) {
            extra_cfg.cdf_update_mode = arg_parse_int(&arg, Some(err_buf)) as u32;
        } else if let Some(arg) = arg_match(
            &g_av1_codec_arg_defs.enable_rect_partitions,
            opt_buf,
            None,
            Some(err_buf),
        ) {
            extra_cfg.enable_rect_partitions = arg_parse_int(&arg, Some(err_buf));
        } else if let Some(arg) = arg_match(
            &g_av1_codec_arg_defs.enable_ab_partitions,
            opt_buf,
            None,
            Some(err_buf),
        ) {
            extra_cfg.enable_ab_partitions = arg_parse_int(&arg, Some(err_buf));
        } else if let Some(arg) = arg_match(
            &g_av1_codec_arg_defs.enable_1to4_partitions,
            opt_buf,
            None,
            Some(err_buf),
        ) {
            extra_cfg.enable_1to4_partitions = arg_parse_int(&arg, Some(err_buf));
        } else if let Some(arg) = arg_match(
            &g_av1_codec_arg_defs.min_partition_size,
            opt_buf,
            None,
            Some(err_buf),
        ) {
            extra_cfg.min_partition_size = arg_parse_int(&arg, Some(err_buf));
        } else if let Some(arg) = arg_match(
            &g_av1_codec_arg_defs.max_partition_size,
            opt_buf,
            None,
            Some(err_buf),
        ) {
            extra_cfg.max_partition_size = arg_parse_int(&arg, Some(err_buf));
        } else if let Some(arg) = arg_match(
            &g_av1_codec_arg_defs.enable_intra_edge_filter,
            opt_buf,
            None,
            Some(err_buf),
        ) {
            extra_cfg.enable_intra_edge_filter = arg_parse_uint(&arg, Some(err_buf)) as i32;
        } else if let Some(arg) = arg_match(
            &g_av1_codec_arg_defs.enable_order_hint,
            opt_buf,
            None,
            Some(err_buf),
        ) {
            extra_cfg.enable_order_hint = arg_parse_int(&arg, Some(err_buf));
        } else if let Some(arg) = arg_match(
            &g_av1_codec_arg_defs.enable_tx64,
            opt_buf,
            None,
            Some(err_buf),
        ) {
            extra_cfg.enable_tx64 = arg_parse_int(&arg, Some(err_buf));
        } else if let Some(arg) = arg_match(
            &g_av1_codec_arg_defs.enable_flip_idtx,
            opt_buf,
            None,
            Some(err_buf),
        ) {
            extra_cfg.enable_flip_idtx = arg_parse_int(&arg, Some(err_buf));
        } else if let Some(arg) = arg_match(
            &g_av1_codec_arg_defs.enable_rect_tx,
            opt_buf,
            None,
            Some(err_buf),
        ) {
            extra_cfg.enable_rect_tx = arg_parse_int(&arg, Some(err_buf));
        } else if let Some(arg) = arg_match(
            &g_av1_codec_arg_defs.enable_dist_wtd_comp,
            opt_buf,
            None,
            Some(err_buf),
        ) {
            extra_cfg.enable_dist_wtd_comp = arg_parse_int(&arg, Some(err_buf));
        } else if let Some(arg) = arg_match(
            &g_av1_codec_arg_defs.max_reference_frames,
            opt_buf,
            None,
            Some(err_buf),
        ) {
            extra_cfg.max_reference_frames = arg_parse_int(&arg, Some(err_buf));
        } else if let Some(arg) = arg_match(
            &g_av1_codec_arg_defs.reduced_reference_set,
            opt_buf,
            None,
            Some(err_buf),
        ) {
            extra_cfg.enable_reduced_reference_set = arg_parse_int(&arg, Some(err_buf));
        } else if let Some(arg) = arg_match(
            &g_av1_codec_arg_defs.enable_ref_frame_mvs,
            opt_buf,
            None,
            Some(err_buf),
        ) {
            extra_cfg.enable_ref_frame_mvs = arg_parse_int(&arg, Some(err_buf));
        } else if let Some(arg) = arg_match(
            &g_av1_codec_arg_defs.enable_masked_comp,
            opt_buf,
            None,
            Some(err_buf),
        ) {
            extra_cfg.enable_masked_comp = arg_parse_int(&arg, Some(err_buf));
        } else if let Some(arg) = arg_match(
            &g_av1_codec_arg_defs.enable_onesided_comp,
            opt_buf,
            None,
            Some(err_buf),
        ) {
            extra_cfg.enable_onesided_comp = arg_parse_int(&arg, Some(err_buf));
        } else if let Some(arg) = arg_match(
            &g_av1_codec_arg_defs.enable_interintra_comp,
            opt_buf,
            None,
            Some(err_buf),
        ) {
            extra_cfg.enable_interintra_comp = arg_parse_int(&arg, Some(err_buf));
        } else if let Some(arg) = arg_match(
            &g_av1_codec_arg_defs.enable_smooth_interintra,
            opt_buf,
            None,
            Some(err_buf),
        ) {
            extra_cfg.enable_smooth_interintra = arg_parse_int(&arg, Some(err_buf));
        } else if let Some(arg) = arg_match(
            &g_av1_codec_arg_defs.enable_diff_wtd_comp,
            opt_buf,
            None,
            Some(err_buf),
        ) {
            extra_cfg.enable_diff_wtd_comp = arg_parse_int(&arg, Some(err_buf));
        } else if let Some(arg) = arg_match(
            &g_av1_codec_arg_defs.enable_interinter_wedge,
            opt_buf,
            None,
            Some(err_buf),
        ) {
            extra_cfg.enable_interinter_wedge = arg_parse_int(&arg, Some(err_buf));
        } else if let Some(arg) = arg_match(
            &g_av1_codec_arg_defs.enable_interintra_wedge,
            opt_buf,
            None,
            Some(err_buf),
        ) {
            extra_cfg.enable_interintra_wedge = arg_parse_int(&arg, Some(err_buf));
        } else if let Some(arg) = arg_match(
            &g_av1_codec_arg_defs.enable_global_motion,
            opt_buf,
            None,
            Some(err_buf),
        ) {
            extra_cfg.enable_global_motion = arg_parse_int(&arg, Some(err_buf));
        } else if let Some(arg) = arg_match(
            &g_av1_codec_arg_defs.enable_warped_motion,
            opt_buf,
            None,
            Some(err_buf),
        ) {
            extra_cfg.enable_warped_motion = arg_parse_int(&arg, Some(err_buf));
        } else if let Some(arg) = arg_match(
            &g_av1_codec_arg_defs.enable_filter_intra,
            opt_buf,
            None,
            Some(err_buf),
        ) {
            extra_cfg.enable_filter_intra = arg_parse_int(&arg, Some(err_buf));
        } else if let Some(arg) = arg_match(
            &g_av1_codec_arg_defs.enable_smooth_intra,
            opt_buf,
            None,
            Some(err_buf),
        ) {
            extra_cfg.enable_smooth_intra = arg_parse_int(&arg, Some(err_buf));
        } else if let Some(arg) = arg_match(
            &g_av1_codec_arg_defs.enable_paeth_intra,
            opt_buf,
            None,
            Some(err_buf),
        ) {
            extra_cfg.enable_paeth_intra = arg_parse_int(&arg, Some(err_buf));
        } else if let Some(arg) = arg_match(
            &g_av1_codec_arg_defs.enable_cfl_intra,
            opt_buf,
            None,
            Some(err_buf),
        ) {
            extra_cfg.enable_cfl_intra = arg_parse_int(&arg, Some(err_buf));
        } else if let Some(arg) = arg_match(
            &g_av1_codec_arg_defs.enable_directional_intra,
            opt_buf,
            None,
            Some(err_buf),
        ) {
            extra_cfg.enable_directional_intra = arg_parse_int(&arg, Some(err_buf));
        } else if let Some(arg) = arg_match(
            &g_av1_codec_arg_defs.enable_diagonal_intra,
            opt_buf,
            None,
            Some(err_buf),
        ) {
            extra_cfg.enable_diagonal_intra = arg_parse_int(&arg, Some(err_buf));
        } else if let Some(arg) = arg_match(
            &g_av1_codec_arg_defs.enable_overlay,
            opt_buf,
            None,
            Some(err_buf),
        ) {
            extra_cfg.enable_overlay = arg_parse_int(&arg, Some(err_buf));
        } else if let Some(arg) = arg_match(
            &g_av1_codec_arg_defs.enable_palette,
            opt_buf,
            None,
            Some(err_buf),
        ) {
            extra_cfg.enable_palette = arg_parse_int(&arg, Some(err_buf));
        } else if let Some(arg) = arg_match(
            &g_av1_codec_arg_defs.enable_intrabc,
            opt_buf,
            None,
            Some(err_buf),
        ) {
            extra_cfg.enable_intrabc = arg_parse_int(&arg, Some(err_buf));
        } else if let Some(arg) = arg_match(
            &g_av1_codec_arg_defs.enable_angle_delta,
            opt_buf,
            None,
            Some(err_buf),
        ) {
            extra_cfg.enable_angle_delta = arg_parse_int(&arg, Some(err_buf));
        } else if let Some(arg) = arg_match(
            &g_av1_codec_arg_defs.enable_low_complexity_decode,
            opt_buf,
            None,
            Some(err_buf),
        ) {
            extra_cfg.enable_low_complexity_decode = arg_parse_int(&arg, Some(err_buf)) as u32;
        } else if let Some(arg) = arg_match(
            &g_av1_codec_arg_defs.reduced_tx_type_set,
            opt_buf,
            None,
            Some(err_buf),
        ) {
            extra_cfg.reduced_tx_type_set = arg_parse_int(&arg, Some(err_buf));
        } else if let Some(arg) = arg_match(
            &g_av1_codec_arg_defs.use_intra_dct_only,
            opt_buf,
            None,
            Some(err_buf),
        ) {
            extra_cfg.use_intra_dct_only = arg_parse_int(&arg, Some(err_buf));
        } else if let Some(arg) = arg_match(
            &g_av1_codec_arg_defs.use_inter_dct_only,
            opt_buf,
            None,
            Some(err_buf),
        ) {
            extra_cfg.use_inter_dct_only = arg_parse_int(&arg, Some(err_buf));
        } else if let Some(arg) = arg_match(
            &g_av1_codec_arg_defs.use_intra_default_tx_only,
            opt_buf,
            None,
            Some(err_buf),
        ) {
            extra_cfg.use_intra_default_tx_only = arg_parse_int(&arg, Some(err_buf));
        } else if let Some(arg) = arg_match(
            &g_av1_codec_arg_defs.quant_b_adapt,
            opt_buf,
            None,
            Some(err_buf),
        ) {
            extra_cfg.quant_b_adapt = arg_parse_int(&arg, Some(err_buf));
        } else if let Some(arg) = arg_match(
            &g_av1_codec_arg_defs.vbr_corpus_complexity_lap,
            opt_buf,
            None,
            Some(err_buf),
        ) {
            extra_cfg.vbr_corpus_complexity_lap = arg_parse_uint(&arg, Some(err_buf));
        } else if let Some(arg) = arg_match(
            &g_av1_codec_arg_defs.set_tier_mask,
            opt_buf,
            None,
            Some(err_buf),
        ) {
            extra_cfg.tier_mask = arg_parse_uint(&arg, Some(err_buf));
        } else if let Some(arg) = arg_match(
            &g_av1_codec_arg_defs.set_min_cr,
            opt_buf,
            None,
            Some(err_buf),
        ) {
            extra_cfg.min_cr = arg_parse_uint(&arg, Some(err_buf));
        } else if let Some(arg) = arg_match(
            &g_av1_codec_arg_defs.coeff_cost_upd_freq,
            opt_buf,
            None,
            Some(err_buf),
        ) {
            extra_cfg.coeff_cost_upd_freq = arg_parse_uint(&arg, Some(err_buf)) as COST_UPDATE_TYPE;
        } else if let Some(arg) = arg_match(
            &g_av1_codec_arg_defs.mode_cost_upd_freq,
            opt_buf,
            None,
            Some(err_buf),
        ) {
            extra_cfg.mode_cost_upd_freq = arg_parse_uint(&arg, Some(err_buf)) as COST_UPDATE_TYPE;
        } else if let Some(arg) = arg_match(
            &g_av1_codec_arg_defs.mv_cost_upd_freq,
            opt_buf,
            None,
            Some(err_buf),
        ) {
            extra_cfg.mv_cost_upd_freq = arg_parse_uint(&arg, Some(err_buf)) as COST_UPDATE_TYPE;
        } else if let Some(arg) = arg_match(
            &g_av1_codec_arg_defs.dv_cost_upd_freq,
            opt_buf,
            None,
            Some(err_buf),
        ) {
            extra_cfg.dv_cost_upd_freq = arg_parse_uint(&arg, Some(err_buf)) as COST_UPDATE_TYPE;
        } else if let Some(arg) = arg_match(
            &g_av1_codec_arg_defs.denoise_noise_level,
            opt_buf,
            None,
            Some(err_buf),
        ) {
            extra_cfg.noise_level = arg_parse_int(&arg, Some(err_buf)) as f32 / 10.0f32;
        } else if let Some(arg) = arg_match(
            &g_av1_codec_arg_defs.denoise_block_size,
            opt_buf,
            None,
            Some(err_buf),
        ) {
            extra_cfg.noise_block_size = arg_parse_uint(&arg, Some(err_buf)) as i32;
        } else if let Some(arg) = arg_match(
            &g_av1_codec_arg_defs.enable_dnl_denoising,
            opt_buf,
            None,
            Some(err_buf),
        ) {
            extra_cfg.enable_dnl_denoising = arg_parse_uint(&arg, Some(err_buf)) as i32;
        } else if let Some(arg) = arg_match(
            &g_av1_codec_arg_defs.target_seq_level_idx,
            opt_buf,
            None,
            Some(err_buf),
        ) {
            let val = arg_parse_int(&arg, Some(err_buf));
            match parse_target_seq_level_idx(val) {
                Ok((op_idx, level)) => extra_cfg.target_seq_level_idx[op_idx] = level,
                Err(op_idx) => {
                    format_invalid_op_idx(err_detail, op_idx);
                    return OptionAction::InvalidParam;
                }
            }
        } else if let Some(arg) = arg_match(
            &g_av1_codec_arg_defs.input_chroma_subsampling_x,
            opt_buf,
            None,
            Some(err_buf),
        ) {
            extra_cfg.chroma_subsampling_x = arg_parse_uint(&arg, Some(err_buf));
        } else if let Some(arg) = arg_match(
            &g_av1_codec_arg_defs.input_chroma_subsampling_y,
            opt_buf,
            None,
            Some(err_buf),
        ) {
            extra_cfg.chroma_subsampling_y = arg_parse_uint(&arg, Some(err_buf));
        } else if let Some(arg) =
            arg_match(&g_av1_codec_arg_defs.passes, opt_buf, None, Some(err_buf))
        {
            extra_cfg.passes = arg_parse_int(&arg, Some(err_buf));
        } else if let Some(arg) = arg_match(
            &g_av1_codec_arg_defs.fwd_kf_dist,
            opt_buf,
            None,
            Some(err_buf),
        ) {
            extra_cfg.fwd_kf_dist = arg_parse_int(&arg, Some(err_buf));
        } else if arg_match(
            &g_av1_codec_arg_defs.two_pass_output,
            opt_buf,
            None,
            Some(err_buf),
        )
        .is_some()
        {
            return OptionAction::SetString(StringOptionField::TwoPassOutput);
        } else if arg_match(
            &g_av1_codec_arg_defs.second_pass_log,
            opt_buf,
            None,
            Some(err_buf),
        )
        .is_some()
        {
            return OptionAction::SetString(StringOptionField::SecondPassLog);
        } else if let Some(arg) = arg_match(
            &g_av1_codec_arg_defs.loopfilter_control,
            opt_buf,
            None,
            Some(err_buf),
        ) {
            extra_cfg.loopfilter_control = arg_parse_int(&arg, Some(err_buf)) as LOOPFILTER_CONTROL;
        } else if let Some(arg) = arg_match(
            &g_av1_codec_arg_defs.auto_intra_tools_off,
            opt_buf,
            None,
            Some(err_buf),
        ) {
            extra_cfg.auto_intra_tools_off = arg_parse_uint(&arg, Some(err_buf)) as i32;
        } else if let Some(arg) = arg_match(
            &g_av1_codec_arg_defs.strict_level_conformance,
            opt_buf,
            None,
            Some(err_buf),
        ) {
            extra_cfg.strict_level_conformance = arg_parse_int(&arg, Some(err_buf));
        } else if let Some(arg) = arg_match(
            &g_av1_codec_arg_defs.sb_qp_sweep,
            opt_buf,
            None,
            Some(err_buf),
        ) {
            extra_cfg.sb_qp_sweep = arg_parse_int(&arg, Some(err_buf));
        } else if let Some(arg) = arg_match(
            &g_av1_codec_arg_defs.kf_max_pyr_height,
            opt_buf,
            None,
            Some(err_buf),
        ) {
            extra_cfg.kf_max_pyr_height = arg_parse_int(&arg, Some(err_buf));
        } else if let Some(arg) = arg_match(
            &g_av1_codec_arg_defs.tile_width,
            opt_buf,
            None,
            Some(err_buf),
        ) {
            cfg.tile_width_count = arg_parse_list(
                &arg,
                &mut cfg.tile_widths[..MAX_TILE_WIDTHS as usize],
                Some(err_buf),
            );
        } else if let Some(arg) = arg_match(
            &g_av1_codec_arg_defs.tile_height,
            opt_buf,
            None,
            Some(err_buf),
        ) {
            cfg.tile_height_count = arg_parse_list(
                &arg,
                &mut cfg.tile_heights[..MAX_TILE_HEIGHTS as usize],
                Some(err_buf),
            );
        } else if let Some(arg) = arg_match(
            &g_av1_codec_arg_defs.screen_detection_mode,
            opt_buf,
            None,
            Some(err_buf),
        ) {
            extra_cfg.screen_detection_mode =
                arg_parse_int(&arg, Some(err_buf)) as aom_screen_detection_mode;
        } else if let Some(arg) = arg_match(
            &g_av1_codec_arg_defs.validate_hbd_input,
            opt_buf,
            None,
            Some(err_buf),
        ) {
            extra_cfg.validate_hbd_input = arg_parse_int(&arg, Some(err_buf)) as u32;
        } else if let Some(arg) = arg_match(
            &g_av1_codec_arg_defs.force_max_q,
            opt_buf,
            None,
            Some(err_buf),
        ) {
            extra_cfg.force_max_q = arg_parse_uint(&arg, Some(err_buf));
        } else {
            format_unknown_option(err_detail, name_bytes);
            return OptionAction::NotFound;
        }
        OptionAction::Matched
    }

    #[derive(Copy, Clone, Debug, PartialEq, Eq)]
    pub(super) enum StringUpdatePlan {
        NullInput,
        Unchanged,
        UseDefault,
        AllocCopy(usize),
        Overflow,
    }

    #[inline]
    pub(super) fn classify_string_update(
        src: Option<&[u8]>,
        old: Option<&[u8]>,
        def: Option<&[u8]>,
    ) -> StringUpdatePlan {
        let Some(s) = src else {
            return StringUpdatePlan::NullInput;
        };
        if old == Some(s) {
            return StringUpdatePlan::Unchanged;
        }
        if def == Some(s) {
            return StringUpdatePlan::UseDefault;
        }
        match s.len().checked_add(1) {
            Some(len) => StringUpdatePlan::AllocCopy(len),
            None => StringUpdatePlan::Overflow,
        }
    }

    #[inline]
    pub(super) fn make_err_buf(msg: &[u8]) -> [c_char; 200] {
        let mut buf = [0 as c_char; 200];
        write_c_string(&mut buf, msg);
        buf
    }

    #[inline]
    pub(super) fn option_arg_lens(name_len: usize, value_len: usize) -> Option<(usize, usize)> {
        let opt_len = name_len.checked_add(value_len)?.checked_add(3)?;
        let alloc_len = opt_len.checked_add(1)?;
        Some((opt_len, alloc_len))
    }

    #[inline]
    pub(super) fn write_option_arg(dst: &mut [u8], name: &[u8], value: &[u8]) {
        dst[..2].copy_from_slice(b"--");
        let mid = 2 + name.len();
        dst[2..mid].copy_from_slice(name);
        dst[mid] = b'=';
        let end = mid + 1 + value.len();
        dst[mid + 1..end].copy_from_slice(value);
        dst[end] = 0;
    }

    #[inline]
    pub(super) fn num_frame_bufs_for_mode(mode: MODE) -> u8 {
        if mode as i32 == ALLINTRA as i32 {
            FRAME_BUFFERS_ALLINTRA as u8
        } else {
            (REF_FRAMES + 1 + INTER_REFS_PER_FRAME) as u8
        }
    }

    #[inline]
    pub(super) fn extra_cfg_string_slots(
        extra: &av1_extracfg,
    ) -> [(*const c_char, *const c_char); 6] {
        [
            (DEFAULT_EXTRA_CFG.vmaf_model_path, extra.vmaf_model_path),
            (DEFAULT_EXTRA_CFG.two_pass_output, extra.two_pass_output),
            (DEFAULT_EXTRA_CFG.second_pass_log, extra.second_pass_log),
            (
                DEFAULT_EXTRA_CFG.partition_info_path,
                extra.partition_info_path,
            ),
            (
                DEFAULT_EXTRA_CFG.rate_distribution_info,
                extra.rate_distribution_info,
            ),
            (
                DEFAULT_EXTRA_CFG.film_grain_table_filename,
                extra.film_grain_table_filename,
            ),
        ]
    }

    #[inline]
    pub(super) fn clear_extra_cfg_strings(extra: &mut av1_extracfg) {
        if extra.vmaf_model_path != DEFAULT_EXTRA_CFG.vmaf_model_path {
            extra.vmaf_model_path = ::core::ptr::null();
        }
        if extra.two_pass_output != DEFAULT_EXTRA_CFG.two_pass_output {
            extra.two_pass_output = ::core::ptr::null();
        }
        if extra.second_pass_log != DEFAULT_EXTRA_CFG.second_pass_log {
            extra.second_pass_log = ::core::ptr::null();
        }
        if extra.partition_info_path != DEFAULT_EXTRA_CFG.partition_info_path {
            extra.partition_info_path = ::core::ptr::null();
        }
        if extra.rate_distribution_info != DEFAULT_EXTRA_CFG.rate_distribution_info {
            extra.rate_distribution_info = ::core::ptr::null();
        }
        if extra.film_grain_table_filename != DEFAULT_EXTRA_CFG.film_grain_table_filename {
            extra.film_grain_table_filename = ::core::ptr::null();
        }
    }

    pub(super) fn validate_config(
        env: &mut super::env::CxEnv<'_>,
        cfg: &aom_codec_enc_cfg_t,
        extra: &av1_extracfg,
        use_pending_cfg: bool,
    ) -> aom_codec_err_t {
        let n_packets = match validate_config_pre_twopass(cfg, extra) {
            Ok(n) => n,
            Err(msg) => {
                env.with_ctx(|c| c.base.err_detail = msg.as_ptr());
                return AOM_CODEC_INVALID_PARAM;
            }
        };
        let eos = n_packets.map(|n| {
            let super::env::CxOut::F64(cnt) =
                env.op(super::env::CxOp::ReadTwoPassEosCount(use_pending_cfg, n))
            else {
                unreachable!()
            };
            (cnt, n)
        });
        if let Err(msg) = validate_config_post_twopass(cfg, extra, eos) {
            env.with_ctx(|c| c.base.err_detail = msg.as_ptr());
            return AOM_CODEC_INVALID_PARAM;
        }
        AOM_CODEC_OK
    }

    #[inline]
    pub(super) fn is_resize_needed_oxcf(oxcf: &AV1EncoderConfig) -> bool {
        oxcf.resize_cfg.resize_mode as i32 != 0 || oxcf.superres_cfg.superres_mode as u32 != 0
    }

    #[inline]
    fn ticks_to_timebase_units_safe(timestamp_ratio: &aom_rational64_t, n: i64) -> i64 {
        let mut round = timestamp_ratio.num / 2;
        if round > 0 {
            round -= 1;
        }
        (n * timestamp_ratio.den as i64 + round) / timestamp_ratio.num
    }

    pub(super) fn set_encoder_config_on_ctx(env: &mut super::env::CxEnv<'_>) {
        env.with_ctx(|c| {
            set_encoder_config_fields(&mut c.oxcf, &c.cfg, &mut c.extra_cfg);
            let resize = is_resize_needed_oxcf(&c.oxcf);
            c.oxcf.border_in_pixels =
                av1_get_enc_border_size(resize, c.oxcf.kf_cfg.key_freq_max == 0, BLOCK_128X128);
        });
    }

    pub(super) fn update_encoder_cfg(env: &mut super::env::CxEnv<'_>) -> aom_codec_err_t {
        env.with_cpi(|c, cpi| {
            if cpi.svc.number_spatial_layers > 1 {
                c.extra_cfg.noise_sensitivity = 0;
            }
        });
        set_encoder_config_on_ctx(env);
        env.op(super::env::CxOp::CheckFpmt(false));
        env.apply_config()
    }

    pub(super) fn update_extra_cfg(
        env: &mut super::env::CxEnv<'_>,
        extra_cfg: &av1_extracfg,
    ) -> aom_codec_err_t {
        let cfg = env.with_ctx(|c| c.cfg);
        let res = validate_config(env, &cfg, extra_cfg, false);
        if res == AOM_CODEC_OK {
            env.with_ctx(|c| c.extra_cfg = *extra_cfg);
            return update_encoder_cfg(env);
        }
        res
    }

    pub(super) fn encoder_set_config(
        env: &mut super::env::CxEnv<'_>,
        cfg: &aom_codec_enc_cfg_t,
    ) -> aom_codec_err_t {
        let (old_cfg, old_extra, mono_init, num_lap, last_w, last_h, nsl) =
            env.with_cpi(|c, cpi| {
                (
                    c.cfg,
                    c.extra_cfg,
                    c.monochrome_on_init,
                    c.num_lap_buffers,
                    cpi.last_coded_width,
                    cpi.last_coded_height,
                    cpi.svc.number_spatial_layers,
                )
            });
        let valid_ref = if last_w != 0 && last_h != 0 {
            valid_ref_frame_size(last_w, last_h, cfg.g_w as i32, cfg.g_h as i32) != 0
        } else {
            true
        };
        let mut force_key = match validate_encoder_set_config_change(
            &old_cfg, cfg, mono_init, num_lap, nsl, last_w, last_h, valid_ref,
        ) {
            Ok(fk) => fk,
            Err(msg) => {
                env.with_ctx(|c| c.base.err_detail = msg.as_ptr());
                return AOM_CODEC_INVALID_PARAM;
            }
        };
        // Applying either setting updates the sequence header used by queued frames.
        if (cfg.g_profile != old_cfg.g_profile
            || (cfg.monochrome != 0) != (old_cfg.monochrome != 0))
            && env.queued_chroma_shifts().is_some()
        {
            env.with_ctx(|c| {
                c.base.err_detail =
                    c"Cannot change profile or monochrome while frames are queued".as_ptr();
            });
            return AOM_CODEC_INVALID_PARAM;
        }
        let res = validate_config(env, cfg, &old_extra, true);
        if res == AOM_CODEC_OK {
            env.with_ctx(|c| c.cfg = *cfg);
            set_encoder_config_on_ctx(env);
            let prof_chg =
                env.with_ppi(|c, p| p.seq_params.profile as i32 != c.oxcf.profile as i32);
            force_key |= prof_chg;
            let apply_res = env.apply_config();
            if apply_res != AOM_CODEC_OK {
                return apply_res;
            }
        }
        if force_key {
            env.with_ctx(|c| c.next_frame_flags |= AOM_EFLAG_FORCE_KF as aom_enc_frame_flags_t);
        }
        res
    }

    pub(super) fn encoder_destroy(env: super::env::CxEnv<'_>) -> aom_codec_err_t {
        env.destroy();
        AOM_CODEC_OK
    }

    pub(super) fn ctrl_set_tile_dim(
        env: &mut super::env::CxEnv<'_>,
        val: u32,
        is_cols: bool,
    ) -> aom_codec_err_t {
        let (auto_t, mut extra) = env.with_ctx(|c| (c.extra_cfg.auto_tiles, c.extra_cfg));
        if auto_t != 0 {
            let msg = if is_cols {
                c"AUTO_TILES is set so AV1E_SET_TILE_COLUMNS should not be called."
            } else {
                c"AUTO_TILES is set so AV1E_SET_TILE_ROWS should not be called."
            };
            env.with_ctx(|c| c.base.err_detail = msg.as_ptr());
            return AOM_CODEC_INVALID_PARAM;
        }
        let slot = if is_cols {
            &mut extra.tile_columns
        } else {
            &mut extra.tile_rows
        };
        if val == *slot {
            return AOM_CODEC_OK;
        }
        *slot = val;
        update_extra_cfg(env, &extra)
    }

    pub(super) fn ctrl_set_tile_columns(
        env: &mut super::env::CxEnv<'_>,
        v: u32,
    ) -> aom_codec_err_t {
        ctrl_set_tile_dim(env, v, true)
    }

    pub(super) fn ctrl_set_tile_rows(env: &mut super::env::CxEnv<'_>, v: u32) -> aom_codec_err_t {
        ctrl_set_tile_dim(env, v, false)
    }

    pub(super) fn ctrl_set_row_mt(env: &mut super::env::CxEnv<'_>, v: u32) -> aom_codec_err_t {
        let mut e = env.with_ctx(|c| c.extra_cfg);
        if v == e.row_mt {
            return AOM_CODEC_OK;
        }
        e.row_mt = v;
        update_extra_cfg(env, &e)
    }

    pub(super) fn ctrl_set_auto_tiles(env: &mut super::env::CxEnv<'_>, v: u32) -> aom_codec_err_t {
        let mut e = env.with_ctx(|c| c.extra_cfg);
        if v == e.auto_tiles {
            return AOM_CODEC_OK;
        }
        e.auto_tiles = v;
        update_extra_cfg(env, &e)
    }

    pub(super) fn ctrl_set_tuning(env: &mut super::env::CxEnv<'_>, v: i32) -> aom_codec_err_t {
        let mut e = env.with_ctx(|c| c.extra_cfg);
        e.tuning = v as aom_tune_metric;
        handle_tuning(&mut e);
        update_extra_cfg(env, &e)
    }

    pub(super) fn ctrl_set_aq_mode(env: &mut super::env::CxEnv<'_>, v: u32) -> aom_codec_err_t {
        let mut e = env.with_cpi(|c, cpi| {
            let mut ex = c.extra_cfg;
            ex.aq_mode = if cpi.rc.use_external_qp_one_pass != 0 {
                0
            } else {
                v
            } as AQ_MODE;
            ex
        });
        let _ = &mut e;
        update_extra_cfg(env, &e)
    }

    pub(super) fn ctrl_set_denoise_noise_level(
        env: &mut super::env::CxEnv<'_>,
        v: i32,
    ) -> aom_codec_err_t {
        let mut e = env.with_ctx(|c| c.extra_cfg);
        e.noise_level = v as f32 / 10.0f32;
        update_extra_cfg(env, &e)
    }

    pub(super) fn ctrl_set_skip_postproc_filtering(
        env: &mut super::env::CxEnv<'_>,
        v: u32,
    ) -> aom_codec_err_t {
        let (usage, mut e) = env.with_ctx(|c| (c.cfg.g_usage, c.extra_cfg));
        if usage != AOM_USAGE_ALL_INTRA {
            return AOM_CODEC_INCAPABLE;
        }
        e.skip_postproc_filtering = v;
        update_extra_cfg(env, &e)
    }

    pub(super) fn ctrl_set_rtc_external_rc(
        env: &mut super::env::CxEnv<'_>,
        v: i32,
    ) -> aom_codec_err_t {
        env.with_cpi(|_, cpi| cpi.rc.rtc_external_ratectrl = v);
        AOM_CODEC_OK
    }

    pub(super) fn ctrl_set_quantizer_one_pass(
        env: &mut super::env::CxEnv<'_>,
        qp: i32,
    ) -> aom_codec_err_t {
        if !(0..=63).contains(&qp) {
            return AOM_CODEC_INVALID_PARAM;
        }
        let e = env.with_cpi(|c, cpi| {
            let mut ex = c.extra_cfg;
            c.cfg.rc_max_quantizer = qp as u32;
            c.cfg.rc_min_quantizer = qp as u32;
            ex.aq_mode = 0 as AQ_MODE;
            cpi.rc.use_external_qp_one_pass = 1;
            ex
        });
        update_extra_cfg(env, &e)
    }

    pub(super) fn ctrl_set_max_consec_frame_drop_cbr(
        env: &mut super::env::CxEnv<'_>,
        v: i32,
    ) -> aom_codec_err_t {
        if v < 0 {
            return AOM_CODEC_INVALID_PARAM;
        }
        env.with_cpi(|_, cpi| {
            cpi.rc.max_consec_drop = v;
            cpi.rc.drop_count_consec = 0;
        });
        AOM_CODEC_OK
    }

    pub(super) fn ctrl_set_max_consec_frame_drop_ms_cbr(
        env: &mut super::env::CxEnv<'_>,
        v: i32,
    ) -> aom_codec_err_t {
        if v < 0 {
            return AOM_CODEC_INVALID_PARAM;
        }
        env.with_cpi(|c, cpi| {
            c.oxcf.rc_cfg.max_consec_drop_ms = v;
            cpi.rc.drop_count_consec = 0;
        });
        AOM_CODEC_OK
    }

    pub(super) fn ctrl_set_svc_frame_drop_mode(
        env: &mut super::env::CxEnv<'_>,
        v: u32,
    ) -> aom_codec_err_t {
        let m = v as AOM_SVC_FRAME_DROP_MODE;
        env.with_cpi(|_, cpi| cpi.svc.framedrop_mode = m);
        if m != AOM_LAYER_DROP && m != AOM_FULL_SUPERFRAME_DROP {
            AOM_CODEC_INVALID_PARAM
        } else {
            AOM_CODEC_OK
        }
    }

    pub(super) fn ctrl_set_postencode_drop_rtc(
        env: &mut super::env::CxEnv<'_>,
        v: i32,
    ) -> aom_codec_err_t {
        if !(0..=1).contains(&v) {
            return AOM_CODEC_INVALID_PARAM;
        }
        env.with_cpi(|_, cpi| cpi.rc.postencode_drop = v);
        AOM_CODEC_OK
    }

    pub(super) fn ctrl_set_spatial_layer_id(
        env: &mut super::env::CxEnv<'_>,
        id: i32,
    ) -> aom_codec_err_t {
        let nsl = env.with_ppi(|_, p| *p.number_spatial_layers);
        if id < 0 || id >= nsl as i32 {
            return AOM_CODEC_INVALID_PARAM;
        }
        env.with_cpi(|_, cpi| cpi.common.spatial_layer_id = id);
        AOM_CODEC_OK
    }

    pub(super) fn ctrl_set_number_spatial_layers(
        env: &mut super::env::CxEnv<'_>,
        n: i32,
    ) -> aom_codec_err_t {
        let (use_svc, locked) = env.with_ppi(|_, p| (*p.use_svc, *p.seq_params_locked != 0));
        if n <= 0 || n > MAX_NUM_SPATIAL_LAYERS || use_svc != 0 {
            return AOM_CODEC_INVALID_PARAM;
        }
        env.with_ppi(|_, p| *p.number_spatial_layers = n as u32);
        env.with_cpi(|_, cpi| {
            cpi.common.spatial_layer_id = clamp(cpi.common.spatial_layer_id, 0, n - 1);
        });
        if !locked {
            update_encoder_cfg(env)
        } else {
            AOM_CODEC_OK
        }
    }

    pub(super) fn ctrl_set_layer_id(
        env: &mut super::env::CxEnv<'_>,
        d: &aom_svc_layer_id_t,
    ) -> aom_codec_err_t {
        let (nsl, ntl) = env.with_ppi(|_, p| (*p.number_spatial_layers, *p.number_temporal_layers));
        let ok = env.with_cpi(|_, cpi| {
            if !validate_svc_layer_id(
                d,
                nsl,
                ntl,
                cpi.svc.number_spatial_layers,
                cpi.svc.number_temporal_layers,
            ) {
                return false;
            }
            cpi.common.spatial_layer_id = d.spatial_layer_id;
            cpi.common.temporal_layer_id = d.temporal_layer_id;
            cpi.svc.spatial_layer_id = d.spatial_layer_id;
            cpi.svc.temporal_layer_id = d.temporal_layer_id;
            true
        });
        if ok {
            AOM_CODEC_OK
        } else {
            AOM_CODEC_INVALID_PARAM
        }
    }

    pub(super) fn ctrl_set_scale_mode(
        env: &mut super::env::CxEnv<'_>,
        m: &aom_scaling_mode_t,
    ) -> aom_codec_err_t {
        let locked = env.with_ppi(|_, p| *p.seq_params_locked != 0);
        let super::env::CxOut::Bool(ok) = env.op(super::env::CxOp::SetInternalSize(
            locked,
            m.h_scaling_mode,
            m.v_scaling_mode,
        )) else {
            unreachable!()
        };
        if !ok {
            return AOM_CODEC_INVALID_PARAM;
        }
        if locked {
            env.op(super::env::CxOp::CheckFpmt(true));
            AOM_CODEC_OK
        } else {
            update_encoder_cfg(env)
        }
    }

    pub(super) fn ctrl_set_svc_ref_frame_config(
        env: &mut super::env::CxEnv<'_>,
        cfg: &aom_svc_ref_frame_config_t,
    ) -> aom_codec_err_t {
        if !env.with_ppi(|_, p| validate_and_apply_svc_ref_frame_config(cfg, p.rtc_ref)) {
            return AOM_CODEC_INVALID_PARAM;
        }
        env.with_cpi(|_, cpi| {
            cpi.svc.use_flexible_mode = 1;
            cpi.svc.ksvc_fixed_mode = 0;
        });
        AOM_CODEC_OK
    }

    pub(super) fn ctrl_set_svc_ref_frame_comp_pred(
        env: &mut super::env::CxEnv<'_>,
        d: &aom_svc_ref_frame_comp_pred_t,
    ) -> aom_codec_err_t {
        env.with_ppi(|_, p| p.rtc_ref.ref_frame_comp = d.use_comp_pred);
        AOM_CODEC_OK
    }

    pub(super) fn ctrl_get_gop_info(
        env: &mut super::env::CxEnv<'_>,
        gop: &mut aom_gop_info_t,
    ) -> aom_codec_err_t {
        env.with_ppi(|_, p| copy_gop_info(gop, p.gf_size, p.gf_display_idx, p.gf_layer_depth));
        AOM_CODEC_OK
    }

    pub(super) fn ctrl_set_render_size(
        env: &mut super::env::CxEnv<'_>,
        rs: &[i32; 2],
    ) -> aom_codec_err_t {
        let mut e = env.with_ctx(|c| c.extra_cfg);
        e.render_width = rs[0];
        e.render_height = rs[1];
        update_extra_cfg(env, &e)
    }

    pub(super) fn ctrl_get_luma_cdef_strength(
        env: &mut super::env::CxEnv<'_>,
        out: &mut [i32; CDEF_MAX_STRENGTHS as usize],
    ) -> aom_codec_err_t {
        env.with_cpi(|_, cpi| {
            out.copy_from_slice(&cpi.common.cdef_info.cdef_strengths);
        });
        AOM_CODEC_OK
    }

    pub(super) fn ctrl_set_target_seq_level_idx(
        env: &mut super::env::CxEnv<'_>,
        val: i32,
    ) -> aom_codec_err_t {
        let mut extra = env.with_ctx(|c| c.extra_cfg);
        match parse_target_seq_level_idx(val) {
            Ok((op_idx, level)) => {
                extra.target_seq_level_idx[op_idx] = level;
                update_extra_cfg(env, &extra)
            }
            Err(op_idx) => {
                let mut detail = [0 as c_char; 200];
                format_invalid_op_idx(&mut detail, op_idx);
                env.op(super::env::CxOp::WritePpiDetailAndLink(&detail));
                AOM_CODEC_INVALID_PARAM
            }
        }
    }

    pub(super) fn ctrl_set_bitrate_one_pass_cbr(
        env: &mut super::env::CxEnv<'_>,
        new_bitrate: u32,
    ) -> aom_codec_err_t {
        let super::env::CxOut::Bool(ok) = env.op(super::env::CxOp::CheckCbrUpdateAllowed) else {
            unreachable!()
        };
        if !ok {
            return AOM_CODEC_INVALID_PARAM;
        }
        let br = new_bitrate as i32;
        env.with_cpi(|c, cpi| {
            c.cfg.rc_target_bitrate = br as u32;
            cpi.oxcf.rc_cfg.target_bandwidth = i64::from(br * 1000);
        });
        env.op(super::env::CxOp::FinishCbrBitrateUpdate);
        AOM_CODEC_OK
    }

    pub(super) fn validate_img_via_env(env: &mut super::env::CxEnv<'_>) -> aom_codec_err_t {
        let super::env::CxOut::ImgMeta(img_fmt, hbd_check, bit_depth, mono) =
            env.op(super::env::CxOp::ValidateImgMeta)
        else {
            unreachable!()
        };
        if img_fmt == 0 && !hbd_check && bit_depth == 0 && !mono {
            return AOM_CODEC_INVALID_PARAM;
        }
        if hbd_check && (img_fmt & AOM_IMG_FMT_HIGHBITDEPTH as u32) != 0 {
            let max_val = 1i32 << bit_depth;
            let num_planes = if mono { 1 } else { 3 };
            for plane in 0..num_planes {
                let super::env::CxOut::Err(r) =
                    env.op(super::env::CxOp::ValidateHbdPlane(plane, max_val))
                else {
                    unreachable!()
                };
                if r != AOM_CODEC_OK {
                    return r;
                }
            }
        }
        AOM_CODEC_OK
    }

    pub(super) fn all_intra_deltaq_exceeds_sequence(env: &mut super::env::CxEnv<'_>) -> bool {
        env.with_ppi(|c, p| {
            let seq = p.seq_params;
            let deltaq = c.oxcf.q_cfg.deltaq_mode as i32;
            c.cfg.g_usage == AOM_USAGE_ALL_INTRA
                && (deltaq == DELTA_Q_PERCEPTUAL_AI as i32
                    || deltaq == DELTA_Q_USER_RATING_BASED as i32)
                && c.cfg.rc_resize_mode == RESIZE_NONE as u32
                && *p.number_spatial_layers == 1
                && *p.seq_params_locked != 0
                && seq.reduced_still_picture_hdr == 0
                && (c.cfg.g_w as i32 > seq.max_frame_width
                    || c.cfg.g_h as i32 > seq.max_frame_height)
        })
    }

    pub(super) fn prepare_init(
        env: &mut super::env::CxEnv<'_>,
        init_flags: aom_codec_flags_t,
    ) -> Result<(i32, i32), aom_codec_err_t> {
        let (cfg, extra) = env.with_ctx(|c| {
            c.extra_cfg = DEFAULT_EXTRA_CFG;
            if c.cfg.g_usage == AOM_USAGE_ALL_INTRA {
                apply_all_intra_defaults(&mut c.extra_cfg);
            }
            (c.cfg, c.extra_cfg)
        });
        env.op(super::env::CxOp::InitEnc(cfg.g_usage, cfg.rc_end_usage));
        let res = validate_config(env, &cfg, &extra, false);
        if res != AOM_CODEC_OK {
            return Err(res);
        }
        env.with_ctx(|c| {
            c.timestamp_ratio.den = c.cfg.g_timebase.den;
            c.timestamp_ratio.num = i64::from(c.cfg.g_timebase.num) * i64::from(TICKS_PER_SEC);
            reduce_ratio(&mut c.timestamp_ratio);
        });
        set_encoder_config_on_ctx(env);
        let (num_lap, lap_lag) = env.with_ctx(|c| {
            let (nl, ll) = compute_num_lap_buffers(
                c.oxcf.pass,
                c.cfg.g_lag_in_frames,
                c.oxcf.kf_cfg.key_freq_max,
            );
            c.num_lap_buffers = nl;
            c.oxcf.use_highbitdepth =
                (init_flags & AOM_CODEC_USE_HIGHBITDEPTH as aom_codec_flags_t) != 0;
            c.monochrome_on_init = c.cfg.monochrome != 0;
            (nl, ll)
        });
        Ok((num_lap, lap_lag))
    }

    /// What is left to do after the layer counts are set and the layer contexts are filled.
    pub(super) enum SvcPlan {
        /// One layer; the flag tells whether the sequence header is locked.
        SingleLayer(bool),
        /// Layers changed while the sequence header is locked, with the total bandwidth.
        Locked(i64),
        /// Layers before the first frame, with the last operating point.
        Unlocked(i32),
    }

    pub(super) fn prepare_svc(
        env: &mut super::env::CxEnv<'_>,
        params: &aom_svc_params_t,
    ) -> Result<SvcPlan, aom_codec_err_t> {
        if !validate_svc_params_counts(params) {
            return Err(AOM_CODEC_INVALID_PARAM);
        }
        let num_sl = params.number_spatial_layers as u32;
        let num_tl = params.number_temporal_layers as u32;
        let (changed, lag) = env.with_cpi(|c, cpi| {
            cpi.svc.number_spatial_layers = params.number_spatial_layers;
            cpi.svc.number_temporal_layers = params.number_temporal_layers;
            let chg = cpi.svc.prev_number_temporal_layers != 0
                && cpi.svc.prev_number_spatial_layers != 0
                && (cpi.svc.number_temporal_layers != cpi.svc.prev_number_temporal_layers
                    || cpi.svc.number_spatial_layers != cpi.svc.prev_number_spatial_layers);
            if chg {
                c.next_frame_flags |= AOM_EFLAG_FORCE_KF as aom_enc_frame_flags_t;
            }
            cpi.svc.spatial_layer_id = clamp(
                cpi.svc.spatial_layer_id,
                0,
                cpi.svc.number_spatial_layers - 1,
            );
            cpi.common.spatial_layer_id = cpi.svc.spatial_layer_id;
            cpi.svc.temporal_layer_id = clamp(
                cpi.svc.temporal_layer_id,
                0,
                cpi.svc.number_temporal_layers - 1,
            );
            cpi.common.temporal_layer_id = cpi.svc.temporal_layer_id;
            (chg, cpi.oxcf.gf_cfg.lag_in_frames)
        });
        let super::env::CxOut::Bool(locked) =
            env.op(super::env::CxOp::ApplyPpiSvcCounts(num_sl, num_tl, changed))
        else {
            unreachable!()
        };
        if num_sl > 1 || num_tl > 1 {
            if lag > 0 {
                return Err(AOM_CODEC_INVALID_PARAM);
            }
            if !validate_svc_layer_ranges(params, num_sl, num_tl) {
                env.with_cpi(|_, cpi| {
                    cpi.svc.number_spatial_layers = 1;
                    cpi.svc.number_temporal_layers = 1;
                });
                env.with_ppi(|_, p| {
                    *p.number_spatial_layers = 1;
                    *p.number_temporal_layers = 1;
                    *p.use_svc = 0;
                });
                return Err(AOM_CODEC_INVALID_PARAM);
            }
            let num_layers = (num_sl * num_tl) as i32;
            let super::env::CxOut::OptI64(bw_opt) = env.op(super::env::CxOp::AllocAndPopulateSvc(
                params, num_sl, num_tl, num_layers,
            )) else {
                unreachable!()
            };
            let Some(target_bw) = bw_opt else {
                return Err(AOM_CODEC_MEM_ERROR);
            };
            env.with_cpi(|c, cpi| {
                cpi.oxcf.rc_cfg.target_bandwidth = target_bw;
                c.oxcf.rc_cfg.target_bandwidth = target_bw;
            });
            return Ok(if locked {
                SvcPlan::Locked(target_bw)
            } else {
                SvcPlan::Unlocked((num_sl * num_tl - 1) as i32)
            });
        }
        Ok(SvcPlan::SingleLayer(locked))
    }

    /// Applies the flags of this call. Returns the flags for the frame, or the result when the call
    /// ends here.
    pub(super) fn begin_encode(
        env: &mut super::env::CxEnv<'_>,
        res: aom_codec_err_t,
        enc_flags: aom_enc_frame_flags_t,
    ) -> Result<aom_enc_frame_flags_t, aom_codec_err_t> {
        if res != AOM_CODEC_OK {
            return Err(res);
        }
        let mut flags = enc_flags;
        let super::env::CxOut::Bool(can_fixed_kf) =
            env.op(super::env::CxOp::ApplyFlagsAndCheckKf(flags))
        else {
            unreachable!()
        };
        if can_fixed_kf {
            env.with_ctx(|c| {
                if c.cfg.kf_mode == AOM_KF_AUTO && c.cfg.kf_min_dist == c.cfg.kf_max_dist {
                    c.fixed_kf_cntr = c.fixed_kf_cntr.wrapping_add(1);
                    if c.fixed_kf_cntr > c.cfg.kf_min_dist {
                        flags |= AOM_EFLAG_FORCE_KF as aom_enc_frame_flags_t;
                        c.fixed_kf_cntr = 1;
                    }
                }
            });
        }
        let (lag_nz, calc_psnr, freeze_state) = env.with_ctx(|c| {
            (
                c.cfg.g_lag_in_frames != 0,
                c.base.init_flags & AOM_CODEC_USE_PSNR as aom_codec_flags_t != 0
                    || flags & AOM_EFLAG_CALCULATE_PSNR as aom_enc_frame_flags_t != 0,
                flags & AOM_EFLAG_FREEZE_INTERNAL_STATE as aom_enc_frame_flags_t != 0,
            )
        });
        if flags & AOM_EFLAG_CALCULATE_PSNR as aom_enc_frame_flags_t != 0 && lag_nz {
            env.op(super::env::CxOp::PpiError(
                AOM_CODEC_INCAPABLE,
                Some(b"Cannot calculate per-frame PSNR when g_lag_in_frames is nonzero"),
            ));
        }
        if freeze_state && lag_nz {
            env.op(super::env::CxOp::PpiError(
                AOM_CODEC_INCAPABLE,
                Some(b"Cannot freeze internal state when g_lag_in_frames is nonzero"),
            ));
        }
        env.with_ppi(|_, p| {
            *p.b_calculate_psnr = i32::from(calc_psnr);
            *p.b_freeze_internal_state = i32::from(freeze_state);
        });
        Ok(flags)
    }

    /// Timestamps of the picture in encoder ticks.
    pub(super) fn frame_times(
        env: &mut super::env::CxEnv<'_>,
        pts: aom_codec_pts_t,
        duration: c_ulong,
    ) -> (i64, i64) {
        let ts_res = env.with_ctx(|c| {
            compute_frame_timestamps(
                pts,
                &mut c.pts_offset,
                &mut c.pts_offset_initialized,
                duration as u64,
                &c.timestamp_ratio,
            )
        });
        match ts_res {
            Ok(ts) => ts,
            Err(msg) => {
                env.op(super::env::CxOp::PpiError(
                    AOM_CODEC_INVALID_PARAM,
                    Some(msg),
                ));
                unreachable!()
            }
        }
    }

    /// Lookahead for the settings and the sample format of the first picture.
    pub(super) fn plan_lookahead(
        env: &mut super::env::CxEnv<'_>,
        (hbd, sx, sy): (i32, i32, i32),
        lap_lag: Option<i32>,
        nsl: i32,
    ) -> super::env::CxOpC {
        let (w, h, mode, byte_align, num_lap, kf_zero, alloc_pyr, cpi_lag) =
            env.with_cpi(|c, cpi| {
                (
                    c.cfg.g_w as i32,
                    c.cfg.g_h as i32,
                    cpi.oxcf.mode,
                    cpi.common.features.byte_alignment,
                    c.num_lap_buffers,
                    cpi.oxcf.kf_cfg.key_freq_max == 0,
                    cpi.alloc_pyramid,
                    cpi.oxcf.gf_cfg.lag_in_frames,
                )
            });
        let lag = lap_lag.unwrap_or(cpi_lag);
        let super::env::CxOut::SbAndRsz(sb, rsz) =
            env.op(super::env::CxOp::SelectSbAndResize(w, h, nsl))
        else {
            unreachable!()
        };
        let bdr = av1_get_enc_border_size(rsz, kf_zero, sb);
        let sbdr = compute_src_border_in_pixels(mode, rsz, bdr, w, h, sb);
        super::env::CxOpC::InitLookahead {
            bdr,
            w,
            h,
            sx,
            sy,
            hbd,
            lag,
            sbdr,
            byte_align,
            num_lap,
            kf_zero,
            alloc_pyr,
        }
    }

    /// Adds the packet of a finished temporal unit.
    pub(super) fn add_frame_packet(
        env: &mut super::env::CxEnv<'_>,
        pts_off: i64,
        has_no_show_kf: bool,
    ) {
        let (drop_f, vis_sz, ts_start, ts_end, tr, lib_f) = env.with_ppi(|c, p| {
            *p.frames_left = (*p.frames_left - 1).max(0);
            (
                p.cur_cpi_droppable,
                p.frame_size,
                p.ts_frame_start,
                p.ts_frame_end,
                c.timestamp_ratio,
                p.lib_flags,
            )
        });
        let pkt_pts = ticks_to_timebase_units_safe(&tr, ts_start);
        let dur64 = ticks_to_timebase_units_safe(&tr, ts_end - ts_start);
        if dur64 > i64::from(u32::MAX) {
            env.op(super::env::CxOp::PpiError(AOM_CODEC_ERROR, None));
        }
        let mut pkt = zeroed_frame_pkt();
        pkt.kind = AOM_CODEC_CX_FRAME_PKT;
        pkt.data.frame.sz = env.with_ctx(|c| c.pending_cx_data_sz);
        pkt.data.frame.partition_id = -1;
        pkt.data.frame.vis_frame_size = vis_sz;
        pkt.data.frame.pts = pkt_pts + pts_off;
        pkt.data.frame.flags = get_frame_pkt_flags(drop_f, lib_f)
            | if has_no_show_kf {
                AOM_FRAME_IS_DELAYED_RANDOM_ACCESS_POINT
            } else {
                0
            };
        pkt.data.frame.duration = dur64 as u32 as c_ulong;
        env.op(super::env::CxOp::AddFramePacket(&mut pkt));
        env.with_ctx(|c| c.pending_cx_data_sz = 0);
    }
}

mod env {
    use ::core::marker::PhantomData;

    use super::core;
    use super::*;

    #[derive(Copy, Clone)]
    pub(super) enum CpiTarget {
        Main,
        Parallel(usize),
        Lap,
        Cur,
    }

    pub(super) enum CxOp<'b> {
        ReadTwoPassEosCount(bool, i32),
        CheckFpmt(bool),
        InitEnc(u32, aom_rc_mode),
        ComputeNumFp(bool),
        WritePpiDetailAndLink(&'b [c_char; 200]),
        CheckCbrUpdateAllowed,
        FinishCbrBitrateUpdate,
        SetInternalSize(bool, AOM_SCALING_MODE, AOM_SCALING_MODE),
        ApplyPpiSvcCounts(u32, u32, bool),
        AllocAndPopulateSvc(&'b aom_svc_params_t, u32, u32, i32),
        ValidateImgMeta,
        ValidateHbdPlane(i32, i32),
        EnsureOneCxBuf(usize, usize),
        ApplyFlagsAndCheckKf(aom_enc_frame_flags_t),
        PpiError(aom_codec_err_t, Option<&'static [u8]>),
        ImageToYuv,
        SelectSbAndResize(i32, i32, i32),
        WorkerPrepQuery(usize),
        CheckEncWorkers,
        MaybeRecomputeNumFpEndGop,
        AdvanceCxPtr(usize),
        AddFramePacket(&'b mut aom_codec_cx_pkt_t),
    }

    /// Steps that are only sound at the right point of the encoder's life; see `CxEnv::op_c`.
    pub(super) enum CxOpC {
        InitPrimaryAndStats(i32, i32),
        CreateComp(usize, bool, i32),
        UpdateSvcLocked(i64),
        InitSvcUnlocked(i32),
        InitLookahead {
            bdr: i32,
            w: i32,
            h: i32,
            sx: i32,
            sy: i32,
            hbd: i32,
            lag: i32,
            sbdr: i32,
            byte_align: i32,
            num_lap: i32,
            kf_zero: bool,
            alloc_pyr: bool,
        },
        CheckInitWidth(CpiTarget, i32, i32, i32),
        ReceiveRaw(aom_enc_frame_flags_t, i64, i64),
        TeardownWorkers(i32),
        CreateAndInitWorkers(i32, i32),
        ReinitTileThreadData(i32, i32),
        InitFrameMt(CpiTarget, bool),
        RunLapFrame,
        EncodeOneStep,
        WriteTemporalDelimiter(usize, usize),
        ConvertToAnnexb,
        PrependAnnexbSize(usize, usize, bool),
    }

    pub(super) enum CxOut {
        Unit,
        Bool(bool),
        I32(i32),
        F64(f64),
        Usize(usize),
        OptI64(Option<i64>),
        Err(aom_codec_err_t),
        ErrAndI32(aom_codec_err_t, i32),
        ImgMeta(aom_img_fmt_t, bool, u32, bool),
        SbAndRsz(BLOCK_SIZE, bool),
        WorkerPrep(i32, i32, i32, i32, bool, bool, bool),
        EncWorkerCheck(i32, i32),
        StepOut(u8, usize, i32, i32, bool, usize),
        ImgYuv(aom_codec_err_t, i32, i32, i32),
    }

    pub(super) struct PpiFields<'a> {
        pub seq_params: &'a SequenceHeader,
        pub gf_size: i32,
        pub gf_display_idx: &'a [i32; 250],
        pub gf_layer_depth: &'a [i32; 250],
        pub rtc_ref: &'a mut RTC_REF,
        pub num_fp_contexts: &'a mut i32,
        pub number_spatial_layers: &'a mut u32,
        pub number_temporal_layers: &'a mut u32,
        pub use_svc: &'a mut i32,
        pub seq_params_locked: &'a mut i32,
        pub b_calculate_psnr: &'a mut i32,
        pub b_freeze_internal_state: &'a mut i32,
        pub frames_left: &'a mut i32,
        pub frame_size: usize,
        pub ts_frame_start: i64,
        pub ts_frame_end: i64,
        pub lib_flags: u32,
        pub lap_enabled: i32,
        pub has_lap: bool,
        pub lap_lag: i32,
        pub lookahead_null: bool,
        pub has_cpi: bool,
        pub cur_cpi_droppable: i32,
    }

    #[cold]
    #[inline(never)]
    pub(super) fn fail_cx(msg: &str) -> ! {
        panic!("av1_cx_iface: {msg}")
    }

    pub(super) enum B<'b> {
        InitCur(bool),
        Ctx,
        Cpi,
        Cur,
        Lap,
        Par(usize),
        Img,
        Ppi,
        Pr0,
        Pr0b,
        Pr1,
        Pr1b,
        Pr2,
        Pr3,
        QueuedFrame,
        Pw0(i32, i32),
        Pw1(u32),
        Pw2(u32),
        Pw3(i32, i32),
        Pw4(i32, i32),
        HasPar(usize),
        BindMain,
        Mt,
        SOpCnt(i32),
        SGf,
        HasP,
        HasC,
        PpiErrP,
        MainErrP,
        LapErrP,
        CurErrP,
        ParErrP(usize),
        LinkCpiErr,
        Err0,
        ClrErr0,
        WrErr(&'b [c_char; 200], bool),
        LinkPpiErr(bool),
        Eos(bool, usize),
        HbdRow(usize, i32, usize),
        PrepCxData(usize),
        AdvCxPtr(usize),
        Lc(usize),
        OldStr(u8),
        DefStr(u8),
        BindStr(&'b mut av1_extracfg, u8, u8),
    }

    pub(super) enum BO<'a> {
        S(()),
        B(bool),
        B2(bool, bool),
        I1(i32),
        I2(i32, i32),
        U2(u32, u32),
        QueuedFrame(Option<&'a lookahead_entry>),
        ErrC(aom_codec_err_t),
        ErrP(*mut aom_internal_error_info),
        Ctx(&'a mut aom_codec_alg_priv),
        Cpi(&'a mut aom_codec_alg_priv, &'a mut AV1_COMP),
        Comp(&'a mut AV1_COMP),
        Img(&'a aom_image_t),
        Ppi(
            (
                &'a mut aom_codec_alg_priv,
                &'a SequenceHeader,
                &'a GF_GROUP,
                &'a mut RTC_REF,
            ),
        ),
        Gf(&'a GF_GROUP),
        F64(f64),
        Sl(&'a [u8]),
        OptSl(Option<&'a [u8]>),
        Lc(&'a mut [LAYER_CONTEXT]),
    }

    pub(super) enum F<'b> {
        ChkFpmt(bool),
        InitEnc(u32, aom_rc_mode),
        Cnfp0,
        CnfpM,
        Oprp,
        Sprbs,
        Nfps(f64),
        Crrf,
        SisC(AOM_SCALING_MODE, AOM_SCALING_MODE),
        SisO(AOM_SCALING_MODE, AOM_SCALING_MODE),
        Sssp,
        Fscr,
        Alc(i32),
        Ph(i32),
        Pw(i32),
        EnsureCxBuf(usize, usize),
        AllocStrCopy(&'b [u8], usize),
        RetireStr(u8),
        OptCopy(&'b [u8], &'b [u8], &'b mut [u8]),
        LayersOk(CpiTarget),
        Ssfm,
        Aef(CpiTarget, aom_enc_frame_flags_t),
        Sgs,
        Scs,
        Oprlp,
        PpiErr(aom_codec_err_t, Option<&'static [u8]>),
        Ierrc(CpiTarget),
        Img2Yuv,
        SelSb(i32, i32, i32),
        Fpcnw,
        Cnwm,
        Gmnw,
        Gnma,
        AddPkt(&'b mut aom_codec_cx_pkt_t),
        GetRefImg(i32, &'b mut aom_image_t),
        GetNewFrame(&'b mut aom_image_t),
        PrevRawToCtx,
        UseRef(i32),
        RoiExt,
    }

    /// Requests behind `cx_c`; see its contract.
    pub(super) enum C<'b> {
        ChgSeq(&'b mut bool),
        ChgCfg(CpiTarget, bool),
        InitStats(i32, usize),
        CrLap(i32),
        CrPar(usize, i32),
        Ulcc(i64),
        Ilc,
        La((i32, i32, i32, i32, i32, i32, i32, i32, i32, bool, bool)),
        Ciw(CpiTarget, i32, i32, i32),
        Rrf(aom_enc_frame_flags_t, i64, i64),
        FreeWorkers(i32),
        Rttd(i32, i32),
        Cw(i32, i32),
        Ifmt(CpiTarget),
        Imts(CpiTarget, i32),
        Sacc(CpiTarget),
        Racc(CpiTarget),
        RunLap,
        Gcd(CpiTarget),
        Cpf,
        Gpfed,
        Iscd,
        Peu(CpiTarget),
        WriteTd(usize, usize),
        Anxb,
        PrependAnnexb(usize, usize, bool),
        CopyNewFrameExt,
        RefEncExt(bool),
        ZeroSj,
    }

    pub(super) struct CO {
        pub(super) i: i32,
        pub(super) b: bool,
        pub(super) r: aom_codec_err_t,
    }

    pub(super) struct FO {
        pub(super) i: i32,
        pub(super) b: bool,
        pub(super) r: aom_codec_err_t,
        pub(super) bs: BLOCK_SIZE,
        pub(super) q: *mut u8,
    }

    #[derive(Copy, Clone)]
    pub(super) enum ExtPtr {
        None,
        RefFrame(*const av1_ref_frame_t),
        NewFrameImg(*mut aom_image_t),
        RoiMap(*mut aom_roi_map_t),
    }

    #[derive(Copy, Clone)]
    pub(super) struct CxPtrs<'a> {
        ctx: *mut aom_codec_alg_priv,
        img: *const aom_image_t,
        pending_cfg: *const aom_codec_enc_cfg_t,
        ext: ExtPtr,
        _m: PhantomData<&'a ()>,
    }

    impl<'a> CxPtrs<'a> {
        #[inline(always)]
        fn new(
            ctx: *mut aom_codec_alg_priv,
            img: *const aom_image_t,
            pending_cfg: *const aom_codec_enc_cfg_t,
            ext: ExtPtr,
        ) -> Self {
            Self {
                ctx,
                img,
                pending_cfg,
                ext,
                _m: PhantomData,
            }
        }
    }

    pub(super) struct CxScratch {
        cur_cpi: *mut AV1_COMP,
        cpi_data: AV1_COMP_DATA,
        sd: YV12_BUFFER_CONFIG,
        sd_ready: bool,
        tmp_str: *mut u8,
        old_str: *const c_char,
        new_str: *const c_char,
        /// Slot whose `old_str`/`new_str` still have to be retired.
        bound: Option<u8>,
        /// Compressor with an encoded frame that `F::Peu` has not consumed yet.
        encoded: *mut AV1_COMP,
        /// Error scopes that are open on this context.
        traps: u32,
    }

    impl CxScratch {
        #[inline(always)]
        pub(super) fn zero(flush: bool) -> Self {
            Self {
                cur_cpi: np::<AV1_COMP>().cast_mut(),
                cpi_data: core::zeroed_comp_data(np(), flush),
                sd: core::zeroed_yv12_buffer_config(),
                sd_ready: false,
                tmp_str: ::core::ptr::null_mut(),
                old_str: ::core::ptr::null(),
                new_str: ::core::ptr::null(),
                bound: None,
                encoded: ::core::ptr::null_mut(),
                traps: 0,
            }
        }
    }

    /// Access to one encoder context. All fields are private, so only the interpreters change the
    /// state their checks rely on.
    pub(super) struct CxEnv<'a> {
        p: CxPtrs<'a>,
        s: CxScratch,
    }

    impl<'a> CxEnv<'a> {
        // SAFETY: `c` must point to a valid, exclusively owned `aom_codec_alg_priv` for `'a`,
        // `i` must be null or a valid readable `aom_image_t`, and `g` must be null
        // or a valid readable `aom_codec_enc_cfg_t` for `'a`.
        // Every non-null pointer stored in `c`, its `ppi` and their compressors must be valid for
        // what libaom stores there: `cx_data`/`parallel_frames_data` cover their `*_sz` bytes, the
        // `extra_cfg` strings are NUL-terminated and, when they differ from the defaults, owned by
        // `aom_malloc`; `svc.layer_context` has `num_allocated_layers` entries; worker arrays cover
        // `num_workers`; both `rc_twopass_stats_in` buffers are aligned for `FIRSTPASS_STATS` and
        // cover `sz` bytes; and the planes of `i` cover every row of its display size. `cfg`,
        // `extra_cfg` and `oxcf` of an initialized encoder were accepted by `validate_config`. A
        // closure passed to `with_ctx`/`with_cpi`/`with_ppi` must keep this true. The safe
        // interpreters (`cx_brw`, `cx_ffi`) check everything that depends on arguments or on the
        // call order; what they can't check is behind `cx_c`.
        #[inline]
        pub(super) unsafe fn new(
            c: *mut aom_codec_alg_priv,
            i: *const aom_image_t,
            g: *const aom_codec_enc_cfg_t,
        ) -> Self {
            let (p, s) = (
                CxPtrs::new(c, i, g, ExtPtr::None),
                CxScratch::zero(i.is_null()),
            );
            let mut e = Self { p, s };
            e.init_cur();
            e
        }

        // SAFETY: `c` must point to a valid, exclusively owned `aom_codec_alg_priv` for `'a`,
        // and any non-null pointer inside `ext` must point to a valid initialized argument
        // (including valid inner plane/map buffers) for `'a`. The state requirements of `new` apply.
        #[inline]
        pub(super) unsafe fn new_ext(c: *mut aom_codec_alg_priv, ext: ExtPtr) -> Self {
            let (p, s) = (CxPtrs::new(c, np(), np(), ext), CxScratch::zero(true));
            let mut e = Self { p, s };
            e.init_cur();
            e
        }

        #[inline(always)]
        fn init_cur(&mut self) {
            if !self.p.ctx.is_null() {
                cx_brw(self, B::InitCur(self.p.img.is_null()));
            }
        }

        pub(super) fn ppi_info(&mut self) -> (bool, bool, bool) {
            let BO::B(hp) = cx_brw(self, B::HasP) else {
                unreachable!()
            };
            if !hp {
                return (false, false, false);
            }
            let BO::B2(hc, hl) = cx_brw(self, B::HasC) else {
                unreachable!()
            };
            (true, hc, hl)
        }

        #[cfg(test)]
        pub(super) fn comp_data(&mut self) -> &mut AV1_COMP_DATA {
            &mut self.s.cpi_data
        }

        #[inline(always)]
        pub(super) fn has_img(&self) -> bool {
            !self.p.img.is_null()
        }

        #[inline]
        pub(super) fn destroy(self) {
            use ::core::ptr::null_mut as nm;
            use aom_free as af;
            use av1_destroy_context_and_bufferpool as dcb;
            use av1_remove_primary_compressor as rpc;
            let c = self.p.ctx;
            if c.is_null() {
                return;
            }
            // `cx_trap` still writes to the error record of the context it was started on.
            cx_chk(self.s.traps == 0, "destroy inside an error scope");
            // SAFETY: `new` guarantees exclusive access to `ctx`, and `self` is consumed, so nothing
            // can use the context after this. Every pointer is null or owned by the context.
            unsafe {
                let p = (*c).ppi;
                let (bl, bp) = (&raw mut (*c).buffer_pool_lap, &raw mut (*c).buffer_pool);
                free(::core::mem::replace(&mut (*c).cx_data, nm()).cast());
                (*c).cx_data_sz = 0;
                let slots = core::extra_cfg_string_slots(&(*c).extra_cfg);
                core::clear_extra_cfg_strings(&mut (*c).extra_cfg);
                for (def, q) in slots {
                    if q != def {
                        af(q as *mut c_void);
                    }
                }
                if !p.is_null() {
                    for j in 0..(MAX_PARALLEL_FRAMES - 1) as usize {
                        let d = &raw mut (*p).parallel_frames_data[j];
                        let q = ::core::mem::replace(&mut (*d).cx_data, nm());
                        (*d).cx_data_sz = 0;
                        if !q.is_null() {
                            free(q.cast());
                        }
                    }
                    for j in 0..MAX_PARALLEL_FRAMES as usize {
                        dcb(::core::mem::replace(&mut (*p).parallel_cpi[j], nm()), bp);
                    }
                    (*p).cpi = nm();
                    let lap = ::core::mem::replace(&mut (*p).cpi_lap, nm());
                    // The pool can exist without a compressor, if creating that one failed.
                    dcb(lap, bl);
                    ((*c).ppi = nm(), rpc(p));
                }
                let (tl, ts, fsb) = (
                    ::core::mem::replace(&mut (*c).stats_buf_context.total_left_stats, nm()),
                    ::core::mem::replace(&mut (*c).stats_buf_context.total_stats, nm()),
                    ::core::mem::replace(&mut (*c).frame_stats_buffer, nm()),
                );
                (af(tl.cast()), af(ts.cast()), af(fsb.cast()), af(c.cast()));
            }
        }

        #[inline(always)]
        pub(super) fn img_fmt(&mut self) -> aom_img_fmt_t {
            if self.p.img.is_null() {
                0 as aom_img_fmt_t
            } else {
                let BO::Img(im) = cx_brw(self, B::Img) else {
                    unreachable!()
                };
                im.fmt
            }
        }

        pub(super) fn queued_chroma_shifts(&mut self) -> Option<(u32, u32)> {
            let BO::QueuedFrame(frame) = cx_brw(self, B::QueuedFrame) else {
                unreachable!()
            };
            frame.map(|entry| {
                (
                    entry.img.subsampling_x as u32,
                    entry.img.subsampling_y as u32,
                )
            })
        }

        #[inline(always)]
        pub(super) fn with_ctx<R>(&mut self, f: impl FnOnce(&mut aom_codec_alg_priv) -> R) -> R {
            if self.p.ctx.is_null() {
                fail_cx("with_ctx: null ctx");
            }
            let BO::Ctx(c) = cx_brw(self, B::Ctx) else {
                unreachable!()
            };
            f(c)
        }

        #[inline(always)]
        pub(super) fn with_cpi<R>(
            &mut self,
            f: impl FnOnce(&mut aom_codec_alg_priv, &mut AV1_COMP) -> R,
        ) -> R {
            if self.p.ctx.is_null() {
                fail_cx("with_cpi: null ctx");
            }
            let (hp, hc, _) = self.ppi_info();
            if !hp || !hc {
                fail_cx("with_cpi: null ppi/cpi");
            }
            let BO::Cpi(ctx, cpi) = cx_brw(self, B::Cpi) else {
                unreachable!()
            };
            f(ctx, cpi)
        }

        #[inline(always)]
        pub(super) fn with_ppi<R>(
            &mut self,
            f: impl FnOnce(&mut aom_codec_alg_priv, PpiFields<'_>) -> R,
        ) -> R {
            if self.p.ctx.is_null() {
                fail_cx("with_ppi: null ctx");
            }
            let (hp, _, has_lap) = self.ppi_info();
            if !hp {
                fail_cx("with_ppi: null ppi");
            }
            let (fs, ts, te, lf) = (
                self.s.cpi_data.frame_size,
                self.s.cpi_data.ts_frame_start,
                self.s.cpi_data.ts_frame_end,
                self.s.cpi_data.lib_flags,
            );
            let lap_lag = if has_lap {
                let BO::Comp(l) = cx_brw(self, B::Lap) else {
                    unreachable!()
                };
                l.oxcf.gf_cfg.lag_in_frames
            } else {
                0
            };
            let cur_cpi_droppable = if !self.s.cur_cpi.is_null() {
                let BO::Comp(cc) = cx_brw(self, B::Cur) else {
                    unreachable!()
                };
                cc.droppable
            } else {
                0
            };
            let BO::I2(mut nfp, mut usvc) = cx_brw(self, B::Pr0) else {
                unreachable!()
            };
            let BO::I2(lap_enabled, mut fl) = cx_brw(self, B::Pr0b) else {
                unreachable!()
            };
            let BO::I2(mut spl, mut psnr) = cx_brw(self, B::Pr1) else {
                unreachable!()
            };
            let BO::I1(mut frz) = cx_brw(self, B::Pr1b) else {
                unreachable!()
            };
            let BO::U2(mut nsl, mut ntl) = cx_brw(self, B::Pr2) else {
                unreachable!()
            };
            let BO::B2(lookahead_null, has_cpi) = cx_brw(self, B::Pr3) else {
                unreachable!()
            };
            let r = {
                let BO::Ppi((ctx, seq_params, gf, rtc_ref)) = cx_brw(self, B::Ppi) else {
                    unreachable!()
                };
                f(
                    ctx,
                    PpiFields {
                        seq_params,
                        gf_size: gf.size,
                        gf_display_idx: &gf.display_idx,
                        gf_layer_depth: &gf.layer_depth,
                        rtc_ref,
                        num_fp_contexts: &mut nfp,
                        number_spatial_layers: &mut nsl,
                        number_temporal_layers: &mut ntl,
                        use_svc: &mut usvc,
                        seq_params_locked: &mut spl,
                        b_calculate_psnr: &mut psnr,
                        b_freeze_internal_state: &mut frz,
                        frames_left: &mut fl,
                        frame_size: fs,
                        ts_frame_start: ts,
                        ts_frame_end: te,
                        lib_flags: lf,
                        lap_enabled,
                        has_lap,
                        lap_lag,
                        lookahead_null,
                        has_cpi,
                        cur_cpi_droppable,
                    },
                )
            };
            cx_brw(self, B::Pw0(nfp, usvc));
            cx_brw(self, B::Pw1(nsl));
            cx_brw(self, B::Pw2(ntl));
            cx_brw(self, B::Pw3(spl, psnr));
            cx_brw(self, B::Pw4(frz, fl));
            r
        }

        #[inline]
        pub(super) fn trap_ppi(
            &mut self,
            f: impl FnOnce(&mut CxEnv<'_>) -> aom_codec_err_t,
        ) -> aom_codec_err_t {
            cx_trap(self, None, f)
        }

        #[inline]
        pub(super) fn trap_cpi(
            &mut self,
            t: CpiTarget,
            f: impl FnOnce(&mut CxEnv<'_>) -> aom_codec_err_t,
        ) -> aom_codec_err_t {
            cx_trap(self, Some(t), f)
        }

        fn ensure_ppi(&mut self) -> (bool, bool, i32) {
            let (hp, hc, hl) = self.ppi_info();
            if !hp {
                fail_cx("null ppi");
            }
            let BO::I2(nfp, _) = cx_brw(self, B::Pr0) else {
                unreachable!()
            };
            (hc, hl, nfp)
        }

        pub(super) fn ensure_target(&mut self, t: CpiTarget) {
            let (hc, hl, _) = self.ensure_ppi();
            let ok = match t {
                CpiTarget::Main => hc,
                CpiTarget::Lap => hl,
                CpiTarget::Cur => !self.s.cur_cpi.is_null(),
                CpiTarget::Parallel(i) => {
                    if i >= MAX_PARALLEL_FRAMES as usize {
                        fail_cx("parallel target OOB");
                    }
                    let BO::B(ok) = cx_brw(self, B::HasPar(i)) else {
                        unreachable!()
                    };
                    ok
                }
            };
            if !ok {
                fail_cx("null target cpi");
            }
        }

        fn write_err_detail(&mut self, b: &[c_char; 200]) {
            cx_brw(self, B::WrErr(b, true));
        }

        fn prep_str_slot(
            &mut self,
            id: u8,
            src: Option<&[u8]>,
        ) -> Result<Option<u8>, aom_codec_err_t> {
            let old_b = {
                let BO::OptSl(s) = cx_brw(self, B::OldStr(id)) else {
                    unreachable!()
                };
                s.map(|b| b.to_vec())
            };
            let def_b = {
                let BO::OptSl(s) = cx_brw(self, B::DefStr(id)) else {
                    unreachable!()
                };
                s.map(|b| b.to_vec())
            };
            match core::classify_string_update(src, old_b.as_deref(), def_b.as_deref()) {
                core::StringUpdatePlan::NullInput => {
                    let b = core::make_err_buf(b"Null pointer given to a string parameter.");
                    cx_brw(self, B::WrErr(&b, false));
                    Err(AOM_CODEC_INVALID_PARAM)
                }
                core::StringUpdatePlan::Unchanged => Ok(None),
                core::StringUpdatePlan::UseDefault => Ok(Some(1)),
                core::StringUpdatePlan::AllocCopy(len) => {
                    let sb = src.unwrap_or(&[]);
                    if !cx_ffi(self, F::AllocStrCopy(sb, len)).b {
                        let b = core::make_err_buf(
                            b"Failed to allocate memory for copying parameters.",
                        );
                        cx_brw(self, B::WrErr(&b, false));
                        return Err(AOM_CODEC_MEM_ERROR);
                    }
                    Ok(Some(2))
                }
                core::StringUpdatePlan::Overflow => {
                    let b =
                        core::make_err_buf(b"Failed to allocate memory for copying parameters.");
                    cx_brw(self, B::WrErr(&b, false));
                    Err(AOM_CODEC_MEM_ERROR)
                }
            }
        }

        pub(super) fn set_string_extra_cfg(
            &mut self,
            id: u8,
            src: Option<&[u8]>,
            mut upd: impl FnMut(&av1_extracfg) -> aom_codec_err_t,
        ) -> aom_codec_err_t {
            self.ensure_ppi();
            let k = str_ctrl_slot(id);
            let mut ex = self.with_ctx(|c| c.extra_cfg);
            let has_old = {
                let BO::OptSl(s) = cx_brw(self, B::OldStr(id)) else {
                    unreachable!()
                };
                s.is_some()
            };
            let mode = if k.an && src.is_none() {
                has_old.then_some(0u8)
            } else {
                match self.prep_str_slot(id, src) {
                    Ok(m) => m,
                    Err(e) => return e,
                }
            };
            if let Some(m) = mode {
                cx_brw(self, B::BindStr(&mut ex, id, m));
            }
            let res = upd(&ex);
            if mode.is_some() {
                cx_ffi(self, F::RetireStr(id));
            }
            res
        }

        pub(super) fn set_option_bytes(
            &mut self,
            nb: &[u8],
            vb: &[u8],
            mut upd: impl FnMut(&av1_extracfg) -> aom_codec_err_t,
        ) -> aom_codec_err_t {
            self.ensure_ppi();
            let Some((ol, al)) = core::option_arg_lens(nb.len(), vb.len()) else {
                return AOM_CODEC_MEM_ERROR;
            };
            let mut opt_copy = vec![0u8; al];
            if !cx_ffi(self, F::OptCopy(nb, vb, &mut opt_copy)).b {
                return AOM_CODEC_MEM_ERROR;
            }
            opt_copy.truncate(ol);
            let (mut ex, mut cfg) = self.with_ctx(|c| (c.extra_cfg, c.cfg));
            cx_brw(self, B::ClrErr0);
            let (mut detail, mut err_buf) =
                ([0 as c_char; 200], [0u8; ARG_ERR_MSG_MAX_LEN as usize]);
            let action =
                core::apply_option(nb, &opt_copy, &mut ex, &mut cfg, &mut detail, &mut err_buf);
            self.with_ctx(|c| c.cfg = cfg);
            cx_brw(self, B::WrErr(&detail, false));
            let (mut err, mut pend) = (AOM_CODEC_OK, None::<u8>);
            match action {
                core::OptionAction::InvalidParam => err = AOM_CODEC_INVALID_PARAM,
                core::OptionAction::SetString(f) => {
                    let id = str_option_id(f);
                    match self.prep_str_slot(id, Some(vb)) {
                        Ok(Some(m)) => {
                            cx_brw(self, B::BindStr(&mut ex, id, m));
                            pend = Some(id);
                        }
                        Ok(None) => {}
                        Err(c) => err = c,
                    }
                }
                core::OptionAction::Matched | core::OptionAction::NotFound => {}
            }
            let is_empty = |e: &mut Self| {
                let BO::B(v) = cx_brw(e, B::Err0) else {
                    unreachable!()
                };
                v
            };
            if is_empty(self) && err_buf[0] != 0 {
                let b = core::make_err_buf(&err_buf);
                cx_brw(self, B::WrErr(&b, false));
            }
            if err != AOM_CODEC_OK || !is_empty(self) {
                if let Some(id) = pend {
                    cx_ffi(self, F::RetireStr(id));
                }
                cx_brw(self, B::LinkPpiErr(true));
                if err != AOM_CODEC_OK {
                    err
                } else {
                    AOM_CODEC_INVALID_PARAM
                }
            } else {
                cx_brw(self, B::LinkPpiErr(false));
                if matches!(action, core::OptionAction::NotFound) {
                    AOM_CODEC_INVALID_PARAM
                } else {
                    let res = upd(&ex);
                    if let Some(id) = pend {
                        cx_ffi(self, F::RetireStr(id));
                    }
                    res
                }
            }
        }

        pub(super) fn ctrl_get_reference(
            &mut self,
            f: Option<&mut av1_ref_frame_t>,
        ) -> aom_codec_err_t {
            if self.with_cpi(|_, cpi| cpi.oxcf.algo_cfg.skip_postproc_filtering) {
                return AOM_CODEC_INCAPABLE;
            }
            let Some(f) = f else {
                return AOM_CODEC_INVALID_PARAM;
            };
            cx_ffi(self, F::GetRefImg(f.idx, &mut f.img)).r
        }

        pub(super) fn ctrl_get_new_frame(&mut self, img: &mut aom_image_t) -> aom_codec_err_t {
            self.ensure_ppi();
            cx_ffi(self, F::GetNewFrame(img)).r
        }

        // SAFETY: see `cx_c` for `CopyNewFrameExt`.
        pub(super) unsafe fn ctrl_copy_new_frame(&mut self) -> aom_codec_err_t {
            self.ensure_ppi();
            cx_c(self, C::CopyNewFrameExt).r
        }

        pub(super) fn get_preview(&mut self) -> *mut aom_image_t {
            self.ensure_ppi();
            cx_ffi(self, F::PrevRawToCtx).q.cast()
        }

        // SAFETY: see `cx_c` for `RefEncExt`.
        pub(super) unsafe fn ctrl_ref_frame(&mut self, check_skip: bool) -> aom_codec_err_t {
            if check_skip && self.with_cpi(|_, cpi| cpi.oxcf.algo_cfg.skip_postproc_filtering) {
                return AOM_CODEC_INCAPABLE;
            }
            cx_c(self, C::RefEncExt(check_skip)).r
        }

        pub(super) fn ctrl_use_reference(&mut self, v: i32) -> aom_codec_err_t {
            if !self.ensure_ppi().0 {
                fail_cx("ctrl_use_reference: null cpi");
            }
            cx_ffi(self, F::UseRef(v));
            AOM_CODEC_OK
        }

        pub(super) fn ctrl_set_roi_map(&mut self) -> aom_codec_err_t {
            if !self.ensure_ppi().0 {
                fail_cx("ctrl_set_roi_map: null cpi");
            }
            cx_ffi(self, F::RoiExt).r
        }

        pub(super) fn op(&mut self, op: CxOp<'_>) -> CxOut {
            if self.p.ctx.is_null() {
                fail_cx("op: null ctx");
            }
            match op {
                CxOp::ReadTwoPassEosCount(up, n) => {
                    let nu = usize::try_from(n).unwrap_or(0);
                    let BO::F64(v) = cx_brw(self, B::Eos(up, nu)) else {
                        unreachable!()
                    };
                    CxOut::F64(v)
                }
                CxOp::CheckFpmt(uc) => {
                    let (hc, ..) = self.ensure_ppi();
                    if uc && !hc {
                        fail_cx("CheckFpmt: null cpi");
                    }
                    cx_ffi(self, F::ChkFpmt(uc));
                    CxOut::Unit
                }
                CxOp::InitEnc(u, rc) => {
                    cx_ffi(self, F::InitEnc(u, rc));
                    CxOut::Unit
                }
                CxOp::ComputeNumFp(p0) => {
                    let ok = if p0 {
                        self.ensure_ppi();
                        let BO::B(ok) = cx_brw(self, B::HasPar(0)) else {
                            unreachable!()
                        };
                        ok
                    } else {
                        self.ensure_ppi().0
                    };
                    if !ok {
                        fail_cx("ComputeNumFp: null cpi");
                    }
                    CxOut::I32(if p0 {
                        cx_ffi(self, F::Cnfp0).i
                    } else {
                        cx_ffi(self, F::CnfpM).i
                    })
                }
                CxOp::WritePpiDetailAndLink(b) => {
                    self.ensure_ppi();
                    self.write_err_detail(b);
                    CxOut::Unit
                }
                CxOp::CheckCbrUpdateAllowed => {
                    let (hc, hl, nfp) = self.ensure_ppi();
                    if !hc {
                        fail_cx("CheckCbrUpdateAllowed: null cpi");
                    }
                    let rt = cx_ffi(self, F::Oprp).b;
                    let cbr = self.with_cpi(|_, c| c.oxcf.rc_cfg.mode == AOM_CBR);
                    let BO::I2(_, usvc) = cx_brw(self, B::Pr0) else {
                        unreachable!()
                    };
                    CxOut::Bool(rt && cbr && usvc == 0 && nfp == 1 && !hl)
                }
                CxOp::FinishCbrBitrateUpdate => {
                    if !self.ensure_ppi().0 {
                        fail_cx("FinishCbrBitrateUpdate: null cpi");
                    }
                    let fps = self.with_cpi(|_, c| c.framerate);
                    cx_ffi(self, F::Sprbs);
                    cx_ffi(self, F::Nfps(fps));
                    cx_ffi(self, F::Crrf);
                    CxOut::Unit
                }
                CxOp::SetInternalSize(locked, h, v) => {
                    if !self.ensure_ppi().0 {
                        fail_cx("SetInternalSize: null cpi");
                    }
                    CxOut::Bool(if locked {
                        cx_ffi(self, F::SisC(h, v)).b
                    } else {
                        cx_ffi(self, F::SisO(h, v)).b
                    })
                }
                CxOp::ApplyPpiSvcCounts(nsl, ntl, chg) => {
                    let (hc, ..) = self.ensure_ppi();
                    if chg && !hc {
                        fail_cx("ApplyPpiSvcCounts: null cpi");
                    }
                    let locked = self.with_ppi(|_, p| {
                        *p.number_spatial_layers = nsl;
                        *p.number_temporal_layers = ntl;
                        *p.seq_params_locked != 0
                    });
                    if chg {
                        cx_brw(self, B::SOpCnt((nsl * ntl - 1) as i32));
                        cx_ffi(self, F::Sssp);
                        cx_ffi(self, F::Fscr);
                    }
                    CxOut::Bool(locked)
                }
                CxOp::AllocAndPopulateSvc(params, nsl, ntl, nl) => {
                    if !self.ensure_ppi().0 || nl < 0 {
                        fail_cx("AllocAndPopulateSvc: invalid");
                    }
                    if !cx_ffi(self, F::Alc(nl)).b {
                        return CxOut::OptI64(None);
                    }
                    let BO::I2(nfp, _) = cx_brw(self, B::Pr0) else {
                        unreachable!()
                    };
                    cx_brw(self, B::Pw0(nfp, 1));
                    let BO::Lc(sl) = cx_brw(self, B::Lc(nl as usize)) else {
                        unreachable!()
                    };
                    CxOut::OptI64(Some(core::populate_svc_layer_contexts(
                        params, nsl, ntl, sl,
                    )))
                }
                CxOp::ValidateImgMeta => {
                    if self.p.img.is_null() {
                        fail_cx("ValidateImgMeta: null img");
                    }
                    let (cfg, extra) = self.with_ctx(|c| (c.cfg, c.extra_cfg));
                    // Chroma stays uniform across the queue, so the oldest pending frame suffices.
                    let queued_shifts = self.queued_chroma_shifts();
                    let res = {
                        let BO::Img(img) = cx_brw(self, B::Img) else {
                            unreachable!()
                        };
                        core::validate_img_metadata(&cfg, &extra, img).and_then(|()| {
                            let shifts = (img.x_chroma_shift, img.y_chroma_shift);
                            if queued_shifts.is_some_and(|queued| shifts != queued) {
                                return Err(
                                    c"Cannot change chroma subsampling while frames are queued",
                                );
                            }
                            Ok((
                                img.fmt,
                                extra.validate_hbd_input != 0,
                                cfg.g_bit_depth,
                                cfg.monochrome != 0,
                            ))
                        })
                    };
                    match res {
                        Err(msg) => {
                            self.with_ctx(|c| c.base.err_detail = msg.as_ptr());
                            CxOut::ImgMeta(0 as aom_img_fmt_t, false, 0, false)
                        }
                        Ok((fmt, vh, bd, mono)) => CxOut::ImgMeta(fmt, vh, bd, mono),
                    }
                }
                CxOp::ValidateHbdPlane(pl, mv) => {
                    if self.p.img.is_null() || !(0..3).contains(&pl) {
                        fail_cx("ValidateHbdPlane: invalid");
                    }
                    let ok = {
                        let BO::Img(im) = cx_brw(self, B::Img) else {
                            unreachable!()
                        };
                        !im.planes[pl as usize].is_null()
                    };
                    if !ok {
                        return CxOut::Err(AOM_CODEC_INVALID_PARAM);
                    }
                    let (h, w) = (cx_ffi(self, F::Ph(pl)).i, cx_ffi(self, F::Pw(pl)).i);
                    let len = usize::try_from(w)
                        .ok()
                        .and_then(|v| v.checked_mul(2))
                        .unwrap_or_else(|| fail_cx("HbdPlane: width overflow"));
                    for i in 0..h.max(0) {
                        if len > 0 {
                            let BO::Sl(row) = cx_brw(self, B::HbdRow(pl as usize, i, len)) else {
                                unreachable!()
                            };
                            if !core::validate_hbd_row(row, mv) {
                                self.with_ctx(|c| {
                                    c.base.err_detail =
                                        c"Input pixel value out of range for encoder bit depth"
                                            .as_ptr();
                                });
                                return CxOut::Err(AOM_CODEC_INVALID_PARAM);
                            }
                        }
                    }
                    CxOut::Err(AOM_CODEC_OK)
                }
                CxOp::EnsureOneCxBuf(slot, sz) => {
                    CxOut::Bool(cx_ffi(self, F::EnsureCxBuf(slot, sz)).b)
                }
                CxOp::ApplyFlagsAndCheckKf(fl) => {
                    let (hc, hl, _) = self.ensure_ppi();
                    if !hc {
                        fail_cx("ApplyFlags: null cpi");
                    }
                    let BO::I2(_, usvc) = cx_brw(self, B::Pr0) else {
                        unreachable!()
                    };
                    let do_sfm =
                        usvc != 0 && self.with_cpi(|_, c| c.svc.use_flexible_mode == 0) && fl == 0;
                    if do_sfm {
                        cx_ffi(self, F::Ssfm);
                    }
                    cx_ffi(self, F::Aef(CpiTarget::Main, fl));
                    if hl {
                        cx_ffi(self, F::Aef(CpiTarget::Lap, fl));
                    }
                    let slid = self.with_cpi(|_, c| c.common.spatial_layer_id);
                    CxOut::Bool((cx_ffi(self, F::Sgs).b || cx_ffi(self, F::Oprp).b) && slid == 0)
                }
                CxOp::PpiError(code, msg) => {
                    self.ensure_ppi();
                    cx_ffi(self, F::PpiErr(code, msg));
                    CxOut::Unit
                }
                CxOp::ImageToYuv => {
                    let r = cx_ffi(self, F::Img2Yuv).r;
                    let hbd = i32::from(self.s.sd.flags & YV12_FLAG_HIGHBITDEPTH != 0);
                    CxOut::ImgYuv(r, hbd, self.s.sd.subsampling_x, self.s.sd.subsampling_y)
                }
                CxOp::SelectSbAndResize(w, h, nsl) => {
                    if !self.ensure_ppi().0 {
                        fail_cx("SelectSb: null cpi");
                    }
                    let sb = cx_ffi(self, F::SelSb(w, h, nsl)).bs;
                    let rsz = self.with_cpi(|_, c| core::is_resize_needed_oxcf(&c.oxcf));
                    CxOut::SbAndRsz(sb, rsz)
                }
                CxOp::WorkerPrepQuery(pend) => {
                    let (hc, hl, nfp) = self.ensure_ppi();
                    if !hc {
                        fail_cx("WorkerPrepQuery: null cpi");
                    }
                    cx_brw(self, B::PrepCxData(pend));
                    let BO::I2(cur_w, _) = cx_brw(self, B::Mt) else {
                        unreachable!()
                    };
                    let fp_f = i32::from(self.with_cpi(|_, c| c.oxcf.pass == AOM_RC_FIRST_PASS));
                    let nw = if fp_f != 0 {
                        cx_ffi(self, F::Fpcnw).i
                    } else {
                        cx_ffi(self, F::Cnwm);
                        cx_ffi(self, F::Gmnw).i
                    };
                    CxOut::WorkerPrep(
                        fp_f,
                        nw,
                        cur_w,
                        nfp,
                        cx_ffi(self, F::Scs).b,
                        hl,
                        cx_ffi(self, F::Oprlp).b,
                    )
                }
                CxOp::CheckEncWorkers => {
                    self.ensure_ppi();
                    let BO::I2(_, prev) = cx_brw(self, B::Mt) else {
                        unreachable!()
                    };
                    CxOut::EncWorkerCheck(prev, cx_ffi(self, F::Gnma).i)
                }
                CxOp::MaybeRecomputeNumFpEndGop => {
                    if !self.ensure_ppi().0 {
                        fail_cx("MaybeRecomputeNumFpEndGop: null cpi");
                    }
                    let gfi = self.with_cpi(|_, c| c.gf_frame_index as i32);
                    let at_end = {
                        let BO::Gf(gg) = cx_brw(self, B::SGf) else {
                            unreachable!()
                        };
                        gg.size > 0 && gfi == gg.size
                    };
                    if at_end && cx_ffi(self, F::Scs).b {
                        let v = cx_ffi(self, F::CnfpM).i;
                        let BO::I2(_, usvc) = cx_brw(self, B::Pr0) else {
                            unreachable!()
                        };
                        cx_brw(self, B::Pw0(v, usvc));
                    }
                    CxOut::Unit
                }
                CxOp::AdvanceCxPtr(fsz) => {
                    cx_brw(self, B::AdvCxPtr(fsz));
                    CxOut::Unit
                }
                CxOp::AddFramePacket(pkt) => {
                    pkt.data.frame.buf = self.with_ctx(|c| c.cx_data.cast());
                    cx_ffi(self, F::AddPkt(pkt));
                    CxOut::Unit
                }
            }
        }

        /// Runs a step that is only sound at the right point of the encoder's life.
        ///
        /// # Safety
        ///
        /// The contract of `cx_c` for the requests that the step sends, which means per step:
        ///
        /// - `InitPrimaryAndStats`, then `CreateComp` for the first compressor and the look-ahead
        ///   one: once, in this order, after the settings in `ctx` were validated. Both take the
        ///   lag and the statistics size that belong to `ctx.num_lap_buffers`. Further compressors
        ///   can follow later.
        /// - `UpdateSvcLocked`, `InitSvcUnlocked`: in an error scope of the main compressor, after
        ///   `CxOp::AllocAndPopulateSvc` for its layer counts.
        /// - `InitLookahead`, `CheckInitWidth`, `ReceiveRaw`: in this order, with the format that
        ///   `CxOp::ImageToYuv` reported for this picture and the borders that belong to the
        ///   settings. The look-ahead may come from an earlier picture with another chroma layout:
        ///   `ReceiveRaw` allocates its entry again when the layout changes.
        /// - `TeardownWorkers`, `CreateAndInitWorkers`, `ReinitTileThreadData`, `InitFrameMt`: in
        ///   the order of `prep_workers_and_lap`, with the counts that the encoder computed.
        /// - `RunLapFrame`, `EncodeOneStep`: after the workers are set up, in the error scope of the
        ///   primary compressor, with the output buffer of `CxOp::EnsureOneCxBuf` or what
        ///   `CxOp::WorkerPrepQuery` and `CxOp::AdvanceCxPtr` leave of it, at least half.
        /// - `WriteTemporalDelimiter`, `ConvertToAnnexb`, `PrependAnnexbSize`: after `EncodeOneStep`
        ///   returned a frame, with sizes that belong to it.
        pub(super) unsafe fn op_c(&mut self, op: CxOpC) -> CxOut {
            if self.p.ctx.is_null() {
                fail_cx("op: null ctx");
            }
            // SAFETY: the caller guarantees the state that each step needs; within a step the
            // requests run in the order of libaom.
            unsafe {
                match op {
                    CxOpC::InitPrimaryAndStats(nl, sz) => {
                        let szu = usize::try_from(sz).unwrap_or(usize::MAX);
                        let o = cx_c(self, C::InitStats(nl, szu));
                        CxOut::ErrAndI32(o.r, o.i)
                    }
                    CxOpC::CreateComp(idx, lap, lag) => {
                        self.ensure_ppi();
                        if idx >= MAX_PARALLEL_FRAMES as usize {
                            fail_cx("CreateComp: idx OOB");
                        }
                        let r = if lap {
                            cx_c(self, C::CrLap(lag)).r
                        } else {
                            cx_c(self, C::CrPar(idx, lag)).r
                        };
                        if r == AOM_CODEC_OK && !lap {
                            let start = self.with_ctx(|c| c.stats_buf_context.stats_in_start);
                            let BO::Comp(pc) = cx_brw(self, B::Par(idx)) else {
                                unreachable!()
                            };
                            pc.twopass_frame.stats_in = start;
                            if idx == 0 {
                                cx_brw(self, B::BindMain);
                            }
                        }
                        CxOut::Err(r)
                    }
                    CxOpC::UpdateSvcLocked(bw) => {
                        if !self.ensure_ppi().0 {
                            fail_cx("UpdateSvcLocked: null cpi");
                        }
                        cx_ffi(self, F::Sprbs);
                        cx_c(self, C::Ulcc(bw));
                        cx_ffi(self, F::Crrf);
                        cx_c(self, C::ZeroSj);
                        CxOut::Unit
                    }
                    CxOpC::InitSvcUnlocked(cnt) => {
                        if !self.ensure_ppi().0 {
                            fail_cx("InitSvcUnlocked: null cpi");
                        }
                        cx_brw(self, B::SOpCnt(cnt));
                        cx_c(self, C::Ilc);
                        cx_c(self, C::ZeroSj);
                        CxOut::Unit
                    }
                    CxOpC::InitLookahead {
                        bdr,
                        w,
                        h,
                        sx,
                        sy,
                        hbd,
                        lag,
                        sbdr,
                        byte_align,
                        num_lap,
                        kf_zero,
                        alloc_pyr,
                    } => {
                        let (hc, _, nfp) = self.ensure_ppi();
                        if !hc || !(0..=MAX_PARALLEL_FRAMES).contains(&nfp) {
                            fail_cx("InitLookahead: invalid");
                        }
                        self.with_cpi(|_, c| c.oxcf.border_in_pixels = bdr);
                        for i in 0..nfp as usize {
                            self.ensure_target(CpiTarget::Parallel(i));
                            let BO::Comp(pc) = cx_brw(self, B::Par(i)) else {
                                unreachable!()
                            };
                            pc.oxcf.border_in_pixels = bdr;
                        }
                        cx_c(
                            self,
                            C::La((
                                w, h, sx, sy, hbd, lag, sbdr, byte_align, num_lap, kf_zero,
                                alloc_pyr,
                            )),
                        );
                        let ok = self.with_ppi(|_, p| !p.lookahead_null);
                        CxOut::Bool(ok)
                    }
                    CxOpC::CheckInitWidth(t, hbd, sx, sy) => {
                        self.ensure_target(t);
                        CxOut::Err(cx_c(self, C::Ciw(t, hbd, sx, sy)).r)
                    }
                    CxOpC::ReceiveRaw(fl, ts, te) => {
                        if !self.ensure_ppi().0 {
                            fail_cx("ReceiveRaw: null cpi");
                        }
                        let res = if cx_c(self, C::Rrf(fl, ts, te)).i != 0 {
                            let BO::ErrC(code) = cx_brw(self, B::LinkCpiErr) else {
                                unreachable!()
                            };
                            code
                        } else {
                            AOM_CODEC_OK
                        };
                        CxOut::Err(res)
                    }
                    CxOpC::TeardownWorkers(nfp) => {
                        cx_c(self, C::FreeWorkers(nfp));
                        CxOut::Unit
                    }
                    CxOpC::CreateAndInitWorkers(nw, fp_f) => {
                        self.ensure_ppi();
                        cx_c(self, C::Cw(nw, fp_f));
                        CxOut::Unit
                    }
                    CxOpC::ReinitTileThreadData(nfp, fp_f) => {
                        cx_c(self, C::Rttd(nfp, fp_f));
                        CxOut::Unit
                    }
                    CxOpC::InitFrameMt(t, sync) => {
                        self.ensure_target(t);
                        cx_c(self, C::Ifmt(t));
                        if sync {
                            let fp = if matches!(t, CpiTarget::Lap) {
                                1
                            } else {
                                let BO::Comp(cp) = cx_brw(
                                    self,
                                    match t {
                                        CpiTarget::Parallel(j) => B::Par(j),
                                        CpiTarget::Cur => B::Cur,
                                        _ => {
                                            let BO::Cpi(_, c) = cx_brw(self, B::Cpi) else {
                                                unreachable!()
                                            };
                                            let v = i32::from(c.oxcf.pass == AOM_RC_FIRST_PASS);
                                            cx_c(self, C::Imts(t, v));
                                            return CxOut::Unit;
                                        }
                                    },
                                ) else {
                                    unreachable!()
                                };
                                i32::from(cp.oxcf.pass == AOM_RC_FIRST_PASS)
                            };
                            cx_c(self, C::Imts(t, fp));
                        }
                        CxOut::Unit
                    }
                    CxOpC::RunLapFrame => {
                        if !self.ensure_ppi().1 {
                            fail_cx("RunLapFrame: null lap");
                        }
                        let BO::I1(frz_i) = cx_brw(self, B::Pr1b) else {
                            unreachable!()
                        };
                        let frz = frz_i != 0;
                        if frz {
                            cx_c(self, C::Sacc(CpiTarget::Lap));
                        }
                        cx_c(self, C::RunLap);
                        if frz {
                            cx_c(self, C::Racc(CpiTarget::Lap));
                        }
                        CxOut::Unit
                    }
                    CxOpC::EncodeOneStep => {
                        self.ensure_ppi();
                        if self.s.cur_cpi.is_null() {
                            fail_cx("EncodeOneStep: null cur_cpi");
                        }
                        let gi = {
                            let BO::Comp(c) = cx_brw(self, B::Cur) else {
                                unreachable!()
                            };
                            (
                                c.do_frame_data_update,
                                c.ref_idx_to_skip,
                                c.ref_refresh_index,
                                c.refresh_idx_available,
                            ) = (true, INVALID_IDX, INVALID_IDX, false);
                            c.gf_frame_index as i32
                        };
                        let BO::I1(frz_i) = cx_brw(self, B::Pr1b) else {
                            unreachable!()
                        };
                        let frz = frz_i != 0;
                        let fpl = {
                            let BO::Gf(gg) = cx_brw(self, B::SGf) else {
                                unreachable!()
                            };
                            if (0..MAX_STATIC_GF_GROUP_LENGTH).contains(&gi) {
                                gg.frame_parallel_level[gi as usize]
                            } else {
                                -1
                            }
                        };
                        if !(0..MAX_STATIC_GF_GROUP_LENGTH).contains(&gi) {
                            cx_ffi(
                                self,
                                F::PpiErr(
                                    AOM_CODEC_ERROR,
                                    Some(b"cpi->gf_frame_index is out of range"),
                                ),
                            );
                        }
                        if frz {
                            cx_c(self, C::Sacc(CpiTarget::Cur));
                        }
                        let st = match fpl {
                            0 => cx_c(self, C::Gcd(CpiTarget::Cur)).i,
                            1 => {
                                cx_c(self, C::Cpf);
                                AOM_CODEC_OK as i32
                            }
                            _ => {
                                cx_c(self, C::Gpfed);
                                AOM_CODEC_OK as i32
                            }
                        };
                        if st != -1 && st != AOM_CODEC_OK as i32 {
                            cx_ffi(self, F::Ierrc(CpiTarget::Cur));
                        }
                        if st == -1 {
                            return CxOut::StepOut(0, 0, 0, 0, false, 0);
                        }
                        let (nfp, frz2) = self.with_ppi(|_, p| {
                            *p.seq_params_locked = 1;
                            (*p.num_fp_contexts, *p.b_freeze_internal_state != 0)
                        });
                        let (ft, slid, show) = {
                            let BO::Comp(c) = cx_brw(self, B::Cur) else {
                                unreachable!()
                            };
                            (
                                c.common.current_frame.frame_type,
                                c.common.spatial_layer_id,
                                c.common.show_frame,
                            )
                        };
                        let sc = nfp > 0 && matches!(u32::from(ft), KEY_FRAME | INTRA_ONLY_FRAME);
                        if sc {
                            cx_c(self, C::Iscd);
                        }
                        cx_c(self, C::Peu(CpiTarget::Cur));
                        if frz2 {
                            cx_c(self, C::Racc(CpiTarget::Cur));
                        }
                        if self.s.cpi_data.frame_size == 0 {
                            return CxOut::StepOut(2, 0, 0, 0, false, 0);
                        }
                        CxOut::StepOut(
                            1,
                            self.s.cpi_data.frame_size,
                            slid,
                            show,
                            ft as i32 == KEY_FRAME as i32,
                            if self.s.cpi_data.cx_data.is_null() {
                                0
                            } else {
                                self.s.cpi_data.cx_data_sz
                            },
                        )
                    }
                    CxOpC::WriteTemporalDelimiter(mv_off, len_sz) => {
                        if !cx_c(self, C::WriteTd(mv_off, len_sz)).b {
                            cx_ffi(self, F::PpiErr(AOM_CODEC_ERROR, None));
                        }
                        self.s.cpi_data.frame_size =
                            self.s.cpi_data.frame_size.wrapping_add(mv_off);
                        CxOut::Unit
                    }
                    CxOpC::ConvertToAnnexb => {
                        self.ensure_ppi();
                        if !cx_c(self, C::Anxb).b {
                            cx_ffi(self, F::PpiErr(AOM_CODEC_ERROR, None));
                        }
                        CxOut::Usize(self.s.cpi_data.frame_size)
                    }
                    CxOpC::PrependAnnexbSize(sz, len_sz, is_tu) => {
                        self.ensure_ppi();
                        if !cx_c(self, C::PrependAnnexb(sz, len_sz, is_tu)).b {
                            cx_ffi(self, F::PpiErr(AOM_CODEC_ERROR, None));
                        }
                        if !is_tu {
                            self.s.cpi_data.frame_size = sz.wrapping_add(len_sz);
                        }
                        CxOut::Unit
                    }
                }
            }
        }

        /// Hands the settings in `ctx.oxcf` to the sequence and every compressor.
        pub(super) fn apply_config(&mut self) -> aom_codec_err_t {
            self.ensure_ppi();
            let usvc = self.with_ppi(|_, p| *p.use_svc != 0);
            let mut chg = false;
            // SAFETY: `ctx.oxcf` comes from `set_encoder_config_fields` over settings that are
            // part of the contract of `new`. The sequence is changed first, each compressor exists
            // and runs in its own error scope, and with scalable coding its layers are allocated.
            unsafe {
                cx_c(self, C::ChgSeq(&mut chg));
                let (_, hl, nfp) = self.ensure_ppi();
                let parallel = (0..nfp as usize).map(CpiTarget::Parallel);
                for t in parallel.chain(hl.then_some(CpiTarget::Lap)) {
                    self.ensure_target(t);
                    let err = self.trap_cpi(t, |e| {
                        if usvc {
                            cx_ffi(e, F::LayersOk(t));
                        }
                        cx_c(e, C::ChgCfg(t, chg));
                        AOM_CODEC_OK
                    });
                    if err != AOM_CODEC_OK {
                        return err;
                    }
                }
            }
            AOM_CODEC_OK
        }
    }

    #[inline(always)]
    fn cx_chk(ok: bool, msg: &str) {
        if !ok {
            fail_cx(msg);
        }
    }

    #[inline(always)]
    fn cx_nn<T>(p: *mut T) -> *mut T {
        if p.is_null() {
            fail_cx("null");
        }
        p
    }

    #[inline(always)]
    fn cx_nnc<T>(p: *const T) -> *const T {
        if p.is_null() {
            fail_cx("null");
        }
        p
    }

    #[inline(always)]
    fn cx_idx(i: usize, cap: usize) -> usize {
        if i >= cap {
            fail_cx("oob");
        }
        i
    }

    #[inline(always)]
    fn cx_hbd_off(h: i32, w: i32, stride: i32, row: i32, len: usize) -> isize {
        // A bottom-up image has a negative stride, so a negative offset is valid input.
        let st = (stride / 2) as isize * 2;
        let max_l = usize::try_from(w)
            .ok()
            .and_then(|v| v.checked_mul(2))
            .unwrap_or(0);
        let off = (row as isize).checked_mul(st);
        cx_chk((0..h).contains(&row) && len <= max_l, "HbdRow OOB");
        off.unwrap_or_else(|| fail_cx("HbdRow OOB"))
    }

    #[inline(always)]
    fn cx_eos_idx(sz: usize, n: usize) -> usize {
        let cap = sz / ::core::mem::size_of::<FIRSTPASS_STATS>();
        cx_chk(n >= 1 && n <= cap, "Eos OOB");
        n - 1
    }

    #[inline(always)]
    fn cx_add_ok(a: usize, b: usize, cap: usize) {
        cx_chk(a.checked_add(b).is_some_and(|n| n <= cap), "OOB");
    }

    #[cfg_attr(not(debug_assertions), inline(always))]
    pub(super) fn cx_brw<'a, 'b>(e: &'a mut CxEnv<'_>, req: B<'b>) -> BO<'a> {
        use ::core::ptr::{copy_nonoverlapping as cpy, null_mut as nm};
        use ::core::slice::{from_raw_parts as sl, from_raw_parts_mut as slm};
        use BO as O;
        let c = e.p.ctx;
        match &req {
            B::DefStr(_) => {}
            B::Img => cx_chk(!e.p.img.is_null(), "null img"),
            B::HbdRow(l, row, _) => cx_chk(!e.p.img.is_null() && *l < 3 && *row >= 0, "HbdRow"),
            B::Cur | B::CurErrP => cx_chk(!e.s.cur_cpi.is_null(), "null cur_cpi"),
            B::Par(i) | B::ParErrP(i) => {
                cx_chk(!c.is_null() && *i < MAX_PARALLEL_FRAMES as usize, "par OOB")
            }
            B::Pw0(nfp, _) => cx_chk(
                !c.is_null() && (0..=MAX_PARALLEL_FRAMES).contains(nfp),
                "nfp OOB",
            ),
            B::SOpCnt(n) => cx_chk(!c.is_null() && (0..32).contains(n), "op cnt OOB"),
            B::WrErr(b, _) => cx_chk(!c.is_null() && b.contains(&0), "err detail"),
            B::HasPar(i) => cx_chk(!c.is_null() && *i < MAX_PARALLEL_FRAMES as usize, "par OOB"),
            B::BindStr(_, _, mode) => cx_chk(
                !c.is_null() && e.s.bound.is_none() && *mode <= 2,
                "string bound",
            ),
            B::Lc(n) => cx_chk(
                !c.is_null() && *n <= MAX_NUM_OPERATING_POINTS as usize,
                "lc OOB",
            ),
            B::AdvCxPtr(fsz) => cx_chk(
                *fsz <= e.s.cpi_data.cx_data_sz && (*fsz == 0 || !e.s.cpi_data.cx_data.is_null()),
                "AdvCxPtr OOB",
            ),
            _ => cx_chk(!c.is_null(), "null ctx"),
        }
        // SAFETY: `CxEnv::new` guarantees exclusive valid `ctx` for `'a` (and valid `img`/`pending_cfg`
        // when non-null); `(*p).error` is NEVER Rust-borrowed so `err_detail` provenance stays valid;
        // every index, length, and nullable sub-pointer is validated via `cx_nn`/`cx_hbd_off`/`cx_eos_idx`.
        unsafe {
            let p = if c.is_null() { nm() } else { (*c).ppi };
            let mc = || cx_nn((*cx_nn(p)).cpi);
            match req {
                B::InitCur(fl) => {
                    e.s.cpi_data = core::zeroed_comp_data(&raw const (*c).timestamp_ratio, fl);
                    if !p.is_null() {
                        e.s.cur_cpi = (*p).cpi;
                    }
                    O::S(())
                }
                B::Ctx => O::Ctx(&mut *c),
                B::Cpi => O::Cpi(&mut *c, &mut *mc()),
                B::Cur => O::Comp(&mut *e.s.cur_cpi),
                B::Lap => O::Comp(&mut *cx_nn((*cx_nn(p)).cpi_lap)),
                B::Par(i) => O::Comp(&mut *cx_nn((*cx_nn(p)).parallel_cpi[i])),
                B::Img => O::Img(&*e.p.img),
                B::Ppi => O::Ppi((
                    &mut *c,
                    &(*cx_nn(p)).seq_params,
                    &(*p).gf_group,
                    &mut (*p).rtc_ref,
                )),
                B::Pr0 => O::I2((*cx_nn(p)).num_fp_contexts, (*p).use_svc),
                B::Pr0b => O::I2((*cx_nn(p)).lap_enabled, (*p).frames_left),
                B::Pr1 => O::I2((*cx_nn(p)).seq_params_locked, (*p).b_calculate_psnr),
                B::Pr1b => O::I1((*cx_nn(p)).b_freeze_internal_state),
                B::Pr2 => O::U2(
                    (*cx_nn(p)).number_spatial_layers,
                    (*p).number_temporal_layers,
                ),
                B::Pr3 => O::B2((*cx_nn(p)).lookahead.is_null(), !(*p).cpi.is_null()),
                // The encode stage is initialized with the queue. With no pending frames, the
                // peek returns null. A returned entry borrows the queue through `e`.
                B::QueuedFrame => O::QueuedFrame(
                    av1_lookahead_peek((*cx_nn(p)).lookahead, 0, ENCODE_STAGE as _).as_ref(),
                ),
                B::Pw0(a, b) => O::S(((*cx_nn(p)).num_fp_contexts, (*p).use_svc) = (a, b)),
                B::Pw1(a) => O::S((*cx_nn(p)).number_spatial_layers = a),
                B::Pw2(a) => O::S((*cx_nn(p)).number_temporal_layers = a),
                B::Pw3(a, b) => {
                    O::S(((*cx_nn(p)).seq_params_locked, (*p).b_calculate_psnr) = (a, b))
                }
                B::Pw4(a, b) => {
                    O::S(((*cx_nn(p)).b_freeze_internal_state, (*p).frames_left) = (a, b))
                }
                B::HasPar(i) => O::B(!(*cx_nn(p)).parallel_cpi[i].is_null()),
                B::BindMain => {
                    // `a.f = b` evaluates `b` first, so the check can't stand on the left side.
                    let p = cx_nn(p);
                    (*p).cpi = (*p).parallel_cpi[0];
                    e.s.cur_cpi = (*p).cpi;
                    O::S(())
                }
                B::Mt => O::I2(
                    (*cx_nn(p)).p_mt_info.num_workers,
                    (*p).p_mt_info.prev_num_enc_workers,
                ),
                B::SOpCnt(n) => O::S((*cx_nn(p)).seq_params.operating_points_cnt_minus_1 = n),
                B::SGf => O::Gf(&(*cx_nn(p)).gf_group),
                B::HasP => O::B(!p.is_null()),
                B::HasC => O::B2(!(*cx_nn(p)).cpi.is_null(), !(*p).cpi_lap.is_null()),
                B::PpiErrP => O::ErrP(&raw mut (*cx_nn(p)).error),
                B::MainErrP => O::ErrP((*mc()).common.error),
                B::LapErrP => O::ErrP((*cx_nn((*cx_nn(p)).cpi_lap)).common.error),
                B::CurErrP => O::ErrP((*e.s.cur_cpi).common.error),
                B::ParErrP(i) => O::ErrP((*cx_nn((*cx_nn(p)).parallel_cpi[i])).common.error),
                B::LinkCpiErr => {
                    let ce = cx_nn((*mc()).common.error);
                    let code = (*ce).error_code;
                    if code != AOM_CODEC_OK {
                        (*c).base.err_detail = if (*ce).has_detail != 0 {
                            (&raw const (*ce).detail).cast()
                        } else {
                            ::core::ptr::null()
                        };
                    }
                    O::ErrC(code)
                }
                B::Err0 => O::B((*(&raw const (*cx_nn(p)).error.detail))[0] == 0),
                B::ClrErr0 => O::S((*(&raw mut (*cx_nn(p)).error.detail))[0] = 0),
                B::WrErr(b, link) => {
                    let d = (&raw mut (*cx_nn(p)).error.detail).cast::<u8>();
                    cpy(b.as_ptr().cast(), d, b.len());
                    if link {
                        (*c).base.err_detail = d.cast();
                    }
                    O::S(())
                }
                B::LinkPpiErr(link) => O::S(
                    (*c).base.err_detail = if link {
                        (&raw const (*cx_nn(p)).error.detail).cast()
                    } else {
                        ::core::ptr::null()
                    },
                ),
                B::Eos(up, n) => {
                    let s = if up && !e.p.pending_cfg.is_null() {
                        (*e.p.pending_cfg).rc_twopass_stats_in
                    } else {
                        (*c).cfg.rc_twopass_stats_in
                    };
                    O::F64(
                        (*cx_nnc(s.buf)
                            .cast::<FIRSTPASS_STATS>()
                            .add(cx_eos_idx(s.sz, n)))
                        .count,
                    )
                }
                B::HbdRow(l, row, len) => {
                    let im = e.p.img;
                    cx_chk(
                        (*im).fmt & AOM_IMG_FMT_HIGHBITDEPTH as u32 != 0,
                        "HbdRow fmt",
                    );
                    let off = cx_hbd_off(
                        aom_img_plane_height(im, l as i32),
                        aom_img_plane_width(im, l as i32),
                        (*im).stride[l],
                        row,
                        len,
                    );
                    O::Sl(sl(cx_nnc((*im).planes[l]).offset(off), len))
                }
                B::PrepCxData(pend) => {
                    let (m, ptr) = (
                        mc(),
                        if pend == 0 {
                            (*c).cx_data
                        } else {
                            cx_nn((*c).cx_data)
                        },
                    );
                    cx_chk(pend <= (*c).cx_data_sz, "pend OOB");
                    O::S(
                        (e.s.cur_cpi, e.s.cpi_data.cx_data, e.s.cpi_data.cx_data_sz) =
                            (m, ptr.add(pend), (*c).cx_data_sz - pend),
                    )
                }
                B::AdvCxPtr(fsz) => {
                    if fsz > 0 {
                        e.s.cpi_data.cx_data = e.s.cpi_data.cx_data.add(fsz);
                    }
                    e.s.cpi_data.cx_data_sz -= fsz;
                    O::S(())
                }
                B::Lc(n) => {
                    let m = mc();
                    let cap = usize::try_from((*m).svc.num_allocated_layers).unwrap_or(0);
                    cx_chk(n <= cap, "lc OOB");
                    O::Lc(slm(cx_nn((*m).svc.layer_context), n))
                }
                B::OldStr(id) => {
                    let s = (str_ctrl_slot(id).get)(&(*c).extra_cfg);
                    O::OptSl((!s.is_null()).then(|| CStr::from_ptr(s).to_bytes()))
                }
                B::DefStr(id) => {
                    let s = str_ctrl_slot(id).def;
                    O::OptSl((!s.is_null()).then(|| CStr::from_ptr(s).to_bytes()))
                }
                B::BindStr(ex, id, mode) => {
                    let sl_ = str_ctrl_slot(id);
                    let np_ = match mode {
                        0 => {
                            cx_chk(sl_.an, "string not nullable");
                            ::core::ptr::null()
                        }
                        1 => sl_.def,
                        _ => {
                            let t = cx_nn(e.s.tmp_str);
                            e.s.tmp_str = ::core::ptr::null_mut();
                            t.cast()
                        }
                    };
                    (
                        (e.s.old_str, e.s.new_str) = ((sl_.get)(&(*c).extra_cfg), np_),
                        e.s.bound = Some(id),
                        (sl_.set)(ex, np_),
                    );
                    O::S(())
                }
            }
        }
    }

    #[cfg_attr(not(debug_assertions), inline(always))]
    pub(super) fn cx_ffi<'b>(e: &mut CxEnv<'_>, call: F<'b>) -> FO {
        use ::core::ptr::{copy_nonoverlapping as cpy, null_mut as nm};
        use aom_calloc as cal;
        use aom_codec_pkt_list_add as pka;
        use aom_free as af;
        use aom_img_plane_height as ph;
        use aom_img_plane_width as pw;
        use aom_internal_error_copy as iec;
        use aom_internal_error_static as ies;
        use aom_malloc as am;
        use av1_alloc_layer_context as alc;
        use av1_apply_encoding_flags as aef;
        use av1_check_fpmt_config as cfp;
        use av1_compute_num_fp_contexts as cnf;
        use av1_compute_num_workers_for_mt as cnw;
        use av1_fp_compute_num_enc_workers as fpw;
        use av1_free_svc_cyclic_refresh as fsc;
        use av1_get_last_show_frame as gls;
        use av1_get_max_num_workers as gmw;
        use av1_get_num_mod_workers_for_alloc as gnw;
        use av1_get_preview_raw_frame as gpr;
        use av1_initialize_enc as ine;
        use av1_new_framerate as nfr;
        use av1_select_sb_size as ssb;
        use av1_set_internal_size as sis;
        use av1_set_roi_map as srm;
        use av1_set_svc_fixed_mode as sfm;
        use av1_set_svc_seq_params as ssp;
        use av1_use_as_reference as uar;
        use check_reset_rc_flag as crr;
        use get_ref_frame as grf;
        use image2yuvconfig as i2y;
        use is_one_pass_rt_lag_params as orl;
        use is_one_pass_rt_params as orp;
        use is_stat_consumption_stage as scs;
        use is_stat_generation_stage as sgs;
        use set_primary_rc_buffer_sizes as spr;
        use yuvconfig2image as y2i;
        use CpiTarget as T;
        let (c, cur) = (e.p.ctx, e.s.cur_cpi);
        match &call {
            F::InitEnc(..) => {}
            F::Ph(k) | F::Pw(k) => cx_chk(!e.p.img.is_null() && (0..3).contains(k), "img"),
            F::Img2Yuv => cx_chk(!c.is_null() && !e.p.img.is_null(), "img"),
            F::EnsureCxBuf(sl_, _) => {
                cx_chk(!c.is_null() && *sl_ < MAX_PARALLEL_FRAMES as usize, "slot")
            }
            F::Alc(n) => cx_chk(!c.is_null() && (1..=32).contains(n), "layers OOB"),
            F::AllocStrCopy(src, len) => cx_chk(!c.is_null() && *len > src.len(), "string len"),
            F::OptCopy(nb, vb, out) => cx_chk(
                !c.is_null()
                    && core::option_arg_lens(nb.len(), vb.len()).is_some_and(|n| n.1 == out.len()),
                "option len",
            ),
            F::RetireStr(id) => cx_chk(!c.is_null() && e.s.bound == Some(*id), "string not bound"),
            _ => cx_chk(!c.is_null(), "null ctx"),
        }
        let (mut i, mut b, mut r, mut bs, mut q) = (0i32, false, AOM_CODEC_OK, BLOCK_128X128, nm());
        // SAFETY: `CxEnv::new` guarantees valid exclusive `ctx` (and `img` when non-null); every
        // target, buffer capacity, index, and nullable pointer is validated via `cx_nn`/`cx_idx`/`cx_add_ok`.
        unsafe {
            let (p, ox) = if c.is_null() {
                (nm(), nm())
            } else {
                ((*c).ppi, &raw mut (*c).oxcf)
            };
            let (pl, cd) = if c.is_null() {
                (nm(), nm())
            } else {
                ((&raw mut (*c).pkt_list).cast(), &raw mut e.s.cpi_data)
            };
            let (bl, bp) = if c.is_null() {
                (nm(), nm())
            } else {
                (&raw mut (*c).buffer_pool_lap, &raw mut (*c).buffer_pool)
            };
            let mc = || cx_nn((*cx_nn(p)).cpi);
            let cp = |t| {
                cx_nn(match t {
                    T::Main => (*cx_nn(p)).cpi,
                    T::Parallel(j) => {
                        (*cx_nn(p)).parallel_cpi[cx_idx(j, MAX_PARALLEL_FRAMES as usize)]
                    }
                    T::Lap => (*cx_nn(p)).cpi_lap,
                    T::Cur => cur,
                })
            };
            // The callees walk `layer_context` up to the layer counts.
            let layers_ok = |x: *mut AV1_COMP| {
                let s = &(*x).svc;
                let n = s
                    .number_spatial_layers
                    .checked_mul(s.number_temporal_layers);
                cx_chk(
                    s.number_spatial_layers > 0
                        && n.is_some_and(|n| (1..=s.num_allocated_layers).contains(&n))
                        && !s.layer_context.is_null(),
                    "layers not allocated",
                );
            };
            match call {
                F::ChkFpmt(u) => _ = cfp(cx_nn(p), if u { &raw mut (*mc()).oxcf } else { ox }),
                F::InitEnc(u, rc) => ine(u, rc),
                F::Cnfp0 => i = cnf(cx_nn(p), &raw mut (*cx_nn((*p).parallel_cpi[0])).oxcf),
                F::CnfpM => i = cnf(cx_nn(p), &raw mut (*mc()).oxcf),
                F::Oprp => b = orp(mc()) != 0,
                F::Sprbs => spr(&raw mut (*mc()).oxcf, p),
                F::Nfps(f) => nfr(mc(), f),
                F::Crrf => {
                    let m = mc();
                    if (*p).use_svc != 0 {
                        layers_ok(m);
                    }
                    crr(m);
                }
                F::LayersOk(t) => layers_ok(cp(t)),
                F::SisC(h, v) => {
                    let m = mc();
                    b = sis(
                        &raw mut (*m).oxcf,
                        &raw mut (*m).resize_pending_params,
                        h,
                        v,
                    ) == 0;
                }
                F::SisO(h, v) => b = sis(ox, &raw mut (*mc()).resize_pending_params, h, v) == 0,
                F::Sssp => ssp(cx_nn(p)),
                F::Fscr => fsc(mc()),
                F::Alc(nl) => b = alc(mc(), nl),
                F::Ph(k) => i = ph(e.p.img, k),
                F::Pw(k) => i = pw(e.p.img, k),
                F::EnsureCxBuf(slot, sz) => {
                    let (dp, ds, df) = if slot == 0 {
                        (&raw mut (*c).cx_data, &raw mut (*c).cx_data_sz, nm())
                    } else {
                        let d = &raw mut (*cx_nn(p)).parallel_frames_data[slot - 1];
                        (
                            &raw mut (*d).cx_data,
                            &raw mut (*d).cx_data_sz,
                            &raw mut (*d).frame_size,
                        )
                    };
                    if !(*dp).is_null() && *ds >= sz {
                        b = true;
                    } else {
                        // `cpi_data` may still point into the buffer that is released here.
                        ((*cd).cx_data, (*cd).cx_data_sz) = (nm(), 0);
                        (free((*dp).cast()), (*dp, *ds) = (nm(), 0));
                        if !df.is_null() {
                            *df = 0;
                        }
                        let np_ = malloc(sz).cast::<u8>();
                        if !np_.is_null() {
                            (*dp, *ds, b) = (np_, sz, true);
                        }
                    }
                }
                F::AllocStrCopy(src, len) => {
                    let t = am(len).cast::<u8>();
                    if !t.is_null() {
                        (cpy(src.as_ptr(), t, src.len()), *t.add(src.len()) = 0);
                        (e.s.tmp_str, b) = (t, true);
                    }
                }
                F::RetireStr(id) => {
                    let sl_ = str_ctrl_slot(id);
                    if let Some(fp) = core::string_ptr_to_free(
                        sl_.def,
                        e.s.old_str,
                        e.s.new_str,
                        (sl_.get)(&(*c).extra_cfg),
                    ) {
                        af(fp as *mut c_void);
                    }
                    (e.s.bound, e.s.old_str, e.s.new_str) =
                        (None, ::core::ptr::null(), ::core::ptr::null());
                }
                F::OptCopy(nb, vb, out) => {
                    // libaom formats the argument in its own buffer and reports a failed allocation.
                    let op = cal(out.len(), 1).cast::<u8>();
                    if !op.is_null() {
                        let buf = ::core::slice::from_raw_parts_mut(op, out.len());
                        core::write_option_arg(buf, nb, vb);
                        out.copy_from_slice(buf);
                        (af(op.cast()), b = true);
                    }
                }
                F::Ssfm => sfm(mc()),
                F::Aef(t, fl) => aef(cp(t), fl),
                F::Sgs => b = sgs(mc()) != 0,
                F::Scs => b = scs(mc()) != 0,
                F::Oprlp => b = orl(mc()) != 0,
                F::PpiErr(co, m) => ies(&raw mut (*cx_nn(p)).error, co, m),
                F::Ierrc(t) => iec(&raw mut (*cx_nn(p)).error, cx_nn((*cp(t)).common.error)),
                F::Img2Yuv => {
                    let sd = &raw mut e.s.sd;
                    *sd = core::zeroed_yv12_buffer_config();
                    r = i2y(e.p.img, sd);
                    if (*c).cfg.monochrome != 0 {
                        (*sd).c2rust_unnamed_4.buffers[1] = nm();
                        (*sd).c2rust_unnamed_4.buffers[2] = nm();
                        (*sd).c2rust_unnamed_3.strides[1] = 0;
                        (*sd).monochrome = 1;
                    }
                    e.s.sd_ready = true;
                }
                F::SelSb(w, h, n) => bs = ssb(&raw mut (*mc()).oxcf, w, h, n),
                F::Fpcnw => {
                    i = fpw(mc());
                    (*p).p_mt_info.num_mod_workers[MOD_FP as usize] = i;
                }
                F::Cnwm => cnw(mc()),
                F::Gmnw => i = gmw(mc()),
                F::Gnma => i = gnw(&raw mut (*cx_nn(p)).p_mt_info, MOD_ENC),
                F::AddPkt(pk) => {
                    cx_chk((*c).pkt_list.alloc.head.max <= 256, "pkt list");
                    _ = pka(pl, pk);
                }
                F::GetRefImg(idx, dst) => match grf(&raw mut (*mc()).common, idx) {
                    fb if fb.is_null() => r = AOM_CODEC_ERROR,
                    fb => y2i(dst, fb, nm()),
                },
                F::GetNewFrame(im) => {
                    let (m, mut nf) = (mc(), core::zeroed_yv12_buffer_config());
                    if gls(m, &raw mut nf) != 0 {
                        r = AOM_CODEC_ERROR;
                    } else {
                        y2i(im, &raw const nf, nm());
                    }
                }
                F::PrevRawToCtx => {
                    let mut sd = core::zeroed_yv12_buffer_config();
                    if gpr(mc(), &raw mut sd) == 0 {
                        let dst = &raw mut (*c).preview_img;
                        (y2i(dst, &raw const sd, nm()), q = dst.cast());
                    }
                }
                F::UseRef(v) => _ = uar(&raw mut (*mc()).ext_flags.ref_frame_flags, v),
                F::RoiExt => {
                    let env::ExtPtr::RoiMap(mp) = e.p.ext else {
                        env::fail_cx("RoiExt: missing roi");
                    };
                    if mp.is_null() {
                        r = AOM_CODEC_INVALID_PARAM;
                    } else {
                        let m = &mut *mp;
                        r = srm(
                            mc(),
                            m.roi_map,
                            m.rows,
                            m.cols,
                            m.delta_q.as_mut_ptr(),
                            m.delta_lf.as_mut_ptr(),
                            m.skip.as_mut_ptr(),
                            m.ref_frame.as_mut_ptr(),
                        ) as _;
                    }
                }
            }
        }
        FO { i, b, r, bs, q }
    }

    /// Requests that are only sound at the right point of the encoder's life.
    ///
    /// # Safety
    ///
    /// On top of the contract of `CxEnv::new`, per request:
    ///
    /// - `ChgSeq`, `ChgCfg`: `ctx.oxcf` was derived from settings that `validate_config` accepted.
    ///   `ChgCfg` comes after `ChgSeq` and runs inside an error scope for its target.
    /// - `InitStats(num_lap, n)`: `ctx.ppi` is null, `num_lap` is `ctx.num_lap_buffers`, and `n` is
    ///   `get_stats_buf_size(num_lap, MAX_LAG_BUFFERS)`: the first pass writes that many entries.
    /// - `CrLap(lag)`, `CrPar(j, lag)`: `InitStats` succeeded. `CrLap` and slot 0 are only filled once; a
    ///   compressor in another slot is replaced and leaked, like in libaom. `lag` is `-1`, or in
    ///   `0..=MAX_LAG_BUFFERS` for the look-ahead compressor.
    /// - `Ulcc`, `Ilc`: the layer contexts are allocated for the layer counts of the compressor.
    /// - `ZeroSj`: nothing raises an error afterwards in the current error scope.
    /// - `La`: border, depth, subsampling and lag come from the sequence and the speed features of this
    ///   encoder, as the picture extension and the encoder read the borders without checking them.
    /// - `Ciw`: after `La`, with the sample size and the chroma layout of the picture that `Rrf`
    ///   receives next. The chroma layout may differ from that of `La`.
    /// - `Rrf`: `La` and `Ciw` succeeded, and the image has the frame size of the settings.
    /// - `Cw`, `Rttd`, `Ifmt`, `Imts`, `FreeWorkers`: no worker runs. `Cw` needs empty worker arrays
    ///   and `Rttd` existing ones, both inside an error scope. `Ifmt` and `Imts` come after them.
    /// - `Sacc`, `Racc`: a frame was received (`Sacc`), or `Sacc` ran for the same compressor (`Racc`).
    /// - `RunLap`, `Gcd`, `Cpf`, `Gpfed`: the encoder is initialized, the workers are set up for the
    ///   current worker counts, and inside an error scope. The output buffer has the size that
    ///   `compute_cx_data_size` gives for this encoder, less at most half of it: the packer writes
    ///   without a bound.
    /// - `Iscd`, `Peu`: after `Gcd`, `Cpf` or `Gpfed` returned a frame, `Peu` once for each.
    /// - `WriteTd`, `Anxb`, `PrependAnnexb`: the output buffer holds the frame sizes that were reported
    ///   for it. `PrependAnnexb` gets the size of the data it moves.
    /// - `CopyNewFrameExt`, `RefEncExt`: the image in `ext` has the size, sample size and chroma planes
    ///   of the encoder's reference frames.
    #[cfg_attr(not(debug_assertions), inline(always))]
    pub(super) unsafe fn cx_c<'b>(e: &mut CxEnv<'_>, call: C<'b>) -> CO {
        use ::core::ptr::{copy, null_mut as nm};
        use aom_calloc as cal;
        use aom_free as af;
        use aom_internal_error_copy as iec;
        use aom_internal_error_static as ies;
        use av1_change_config as ccg;
        use av1_change_config_seq as ccs;
        use av1_check_initial_width as ciw;
        use av1_compress_parallel_frames as cpf;
        use av1_convert_sect5obus_to_annexb as anxb;
        use av1_copy_new_frame_enc as cnf2;
        use av1_copy_reference_enc as cre;
        use av1_create_context_and_bufferpool as ccb;
        use av1_create_primary_compressor as cpc;
        use av1_create_workers as cw;
        use av1_get_compressed_data as gcd;
        use av1_get_last_show_frame as gls;
        use av1_get_parallel_frame_enc_data as gpf;
        use av1_init_frame_mt as ifm;
        use av1_init_layer_context as ilc;
        use av1_init_mt_sync as ims;
        use av1_init_sc_decisions as isd;
        use av1_init_tile_thread_data as itd;
        use av1_lookahead_init as li;
        use av1_post_encode_updates as peu;
        use av1_receive_raw_frame as rrf;
        use av1_save_all_coding_context as sac;
        use av1_set_reference_enc as sre;
        use av1_terminate_workers as tw;
        use av1_twopass_zero_stats as tzs;
        use av1_update_layer_context_change_config as ulc;
        use av1_write_obu_header as woh;
        use av1_write_uleb_obu_size as wuo;
        use free_thread_data as ftd;
        use image2yuvconfig as i2y;
        use restore_all_coding_context as rac;
        use CpiTarget as T;
        const LS: COMPRESSOR_STAGE = LAP_STAGE as _;
        const ES: COMPRESSOR_STAGE = ENCODE_STAGE as _;
        const TD: OBU_TYPE = OBU_TEMPORAL_DELIMITER;
        const F0: bool = false;
        const FSZ: usize = ::core::mem::size_of::<FIRSTPASS_STATS>();
        let (c, cur) = (e.p.ctx, e.s.cur_cpi);
        match &call {
            C::Rrf(..) => cx_chk(!c.is_null() && e.s.sd_ready, "sd not ready"),
            C::InitStats(_, sz) => cx_chk(!c.is_null() && *sz <= 49, "stats sz"),
            C::CrPar(j, _) => cx_chk(!c.is_null() && *j < MAX_PARALLEL_FRAMES as usize, "par OOB"),
            C::FreeWorkers(n) | C::Rttd(n, _) => cx_chk(
                !c.is_null() && (0..=MAX_PARALLEL_FRAMES).contains(n),
                "nfp OOB",
            ),
            C::Cw(nw, _) => cx_chk(
                !c.is_null() && (1..=MAX_NUM_THREADS as i32).contains(nw),
                "workers OOB",
            ),
            C::La(a) => cx_chk(
                !c.is_null()
                    && a.0 > 0
                    && a.1 > 0
                    && [a.2, a.3, a.4].iter().all(|v| (0..=1).contains(v))
                    && a.6 >= 0
                    && (a.7 == 0 || (a.7 > 0 && a.7 & (a.7 - 1) == 0)),
                "lookahead args",
            ),
            C::Ciw(_, h, x, y) => cx_chk(
                !c.is_null() && [h, x, y].iter().all(|v| (0..=1).contains(*v)),
                "initial width args",
            ),
            _ => cx_chk(!c.is_null(), "null ctx"),
        }
        let (mut i, mut b, mut r) = (0i32, false, AOM_CODEC_OK);
        // SAFETY: `CxEnv::new` and the caller guarantee the state named above.
        unsafe {
            let (p, ox) = if c.is_null() {
                (nm(), nm())
            } else {
                ((*c).ppi, &raw mut (*c).oxcf)
            };
            let (pl, cd) = if c.is_null() {
                (nm(), nm())
            } else {
                ((&raw mut (*c).pkt_list).cast(), &raw mut e.s.cpi_data)
            };
            let (bl, bp) = if c.is_null() {
                (nm(), nm())
            } else {
                (&raw mut (*c).buffer_pool_lap, &raw mut (*c).buffer_pool)
            };
            let mc = || cx_nn((*cx_nn(p)).cpi);
            let cp = |t| {
                cx_nn(match t {
                    T::Main => (*cx_nn(p)).cpi,
                    T::Parallel(j) => {
                        (*cx_nn(p)).parallel_cpi[cx_idx(j, MAX_PARALLEL_FRAMES as usize)]
                    }
                    T::Lap => (*cx_nn(p)).cpi_lap,
                    T::Cur => cur,
                })
            };
            // Worker arrays are only reachable through `mt_info`; `FreeWorkers` nulls every copy.
            let enc_ok = |x: *mut AV1_COMP| {
                // A single-threaded encode runs without worker arrays.
                let mt = &(*x).mt_info;
                let single = mt.num_workers <= 1 && mt.num_mod_workers.iter().all(|n| *n <= 1);
                cx_chk(
                    single || (!mt.workers.is_null() && !mt.tile_thr_data.is_null()),
                    "no workers",
                );
                cx_chk(
                    ((*x).gf_frame_index as usize) < MAX_STATIC_GF_GROUP_LENGTH as usize,
                    "gf index OOB",
                );
                x
            };
            let layers_ok = |x: *mut AV1_COMP| {
                let (sl, tl) = (
                    (*x).svc.number_spatial_layers,
                    (*x).svc.number_temporal_layers,
                );
                cx_chk(
                    sl > 0
                        && tl > 0
                        && sl
                            .checked_mul(tl)
                            .is_some_and(|n| n <= (*x).svc.num_allocated_layers)
                        && !(*x).svc.layer_context.is_null(),
                    "layers not allocated",
                );
                cx_chk((*cx_nn((*x).common.error)).setjmp != 0, "no error scope");
                x
            };
            let free_tctx = |p: *mut AV1_PRIMARY, n: i32| {
                for j in 0..n as usize {
                    let pc = (*p).parallel_cpi[j];
                    if !pc.is_null() {
                        let tc = ::core::mem::replace(&mut (*pc).td.tctx, nm());
                        af(tc.cast());
                    }
                }
            };
            match call {
                C::ChgSeq(ch) => ccs(cx_nn(p), ox, ch),
                C::ChgCfg(t, ch) => ccg(cp(t), ox, ch),
                C::InitStats(nl, szu) => {
                    let np_ = cpc(pl, nl, ox);
                    (*c).ppi = np_;
                    let fsb = if np_.is_null() {
                        nm()
                    } else {
                        cal(szu, FSZ).cast::<FIRSTPASS_STATS>()
                    };
                    let tl = if fsb.is_null() {
                        nm()
                    } else {
                        cal(1, FSZ).cast::<FIRSTPASS_STATS>()
                    };
                    let ts = if tl.is_null() {
                        nm()
                    } else {
                        cal(1, FSZ).cast::<FIRSTPASS_STATS>()
                    };
                    if !fsb.is_null() {
                        (
                            (*c).frame_stats_buffer,
                            (*c).stats_buf_context.total_left_stats,
                            (*c).stats_buf_context.total_stats,
                        ) = (fsb, tl, ts);
                    }
                    if ts.is_null() {
                        r = AOM_CODEC_MEM_ERROR;
                    } else {
                        (tzs(tl), tzs(ts));
                        (
                            (*c).stats_buf_context.stats_in_start,
                            (*c).stats_buf_context.stats_in_end,
                            (*c).stats_buf_context.stats_in_buf_end,
                        ) = (fsb, fsb, fsb.add(szu));
                        for k in 0..szu {
                            (*np_).twopass.frame_stats_arr[k] = fsb.add(k);
                        }
                        (
                            (*np_).twopass.stats_buf_ctx = &raw mut (*c).stats_buf_context,
                            i = (*np_).num_fp_contexts,
                        );
                    }
                }
                C::CrLap(g) => r = ccb(cx_nn(p), &raw mut (*p).cpi_lap, bl, ox, LS, g),
                C::CrPar(j, g) => r = ccb(cx_nn(p), &raw mut (*p).parallel_cpi[j], bp, ox, ES, g),
                C::Ulcc(bw) => ulc(layers_ok(mc()), bw),
                C::Ilc => ilc(layers_ok(mc())),
                C::La(a) => {
                    (*cx_nn(p)).lookahead =
                        li(a.0, a.1, a.2, a.3, a.4, a.5, a.6, a.7, a.8, a.9, a.10)
                }
                C::Ciw(t, h, x, y) => r = ciw(cp(t), h, x, y),
                C::Rrf(fl, ts, te) => {
                    let (m, la) = (mc(), cx_nn((*p).lookahead));
                    cx_chk(
                        (0..(*la).max_sz).contains(&(*la).write_idx),
                        "lookahead idx",
                    );
                    let slot = &raw const (*cx_nn((*la).buf).add((*la).write_idx as usize)).img;
                    // The copy into the slot uses the sample size of the source.
                    if ((*slot).flags ^ e.s.sd.flags) & YV12_FLAG_HIGHBITDEPTH != 0 {
                        ies(
                            &raw mut (*p).error,
                            AOM_CODEC_INVALID_PARAM,
                            Some(b"Input sample size must not change between frames"),
                        );
                        fail_cx("sample size");
                    }
                    i = rrf(m, fl, &raw mut e.s.sd, ts, te);
                }
                C::FreeWorkers(nfp) => {
                    let mt = (tw(cx_nn(p)), ftd(p), &raw mut (*p).p_mt_info).2;
                    let (ttd, wrk) = ((*mt).tile_thr_data, (*mt).workers);
                    (
                        ((*mt).tile_thr_data, (*mt).workers, (*mt).num_workers) = (nm(), nm(), 0),
                        af(ttd.cast()),
                        af(wrk.cast()),
                    );
                    free_tctx(p, nfp);
                    for x in (*p)
                        .parallel_cpi
                        .into_iter()
                        .chain([(*p).cpi, (*p).cpi_lap])
                    {
                        if !x.is_null() {
                            ((*x).mt_info.workers, (*x).mt_info.tile_thr_data) = (nm(), nm());
                        }
                    }
                }
                C::Rttd(nfp, fp) => {
                    cx_chk((*cx_nn(p)).error.setjmp != 0, "no error scope");
                    cx_nn((*p).p_mt_info.tile_thr_data);
                    (ftd(p), free_tctx(p, nfp), itd(p, fp));
                }
                C::Cw(nw, fp) => {
                    cx_chk((*cx_nn(p)).error.setjmp != 0, "no error scope");
                    cx_chk((*p).p_mt_info.num_workers == 0, "workers exist");
                    (cw(p, nw), itd(p, fp));
                }
                C::Ifmt(t) => ifm(cx_nn(p), cp(t)),
                C::Imts(t, fp) => ims(cp(t), fp),
                C::Sacc(t) => sac(cp(t)),
                C::Racc(t) => rac(cp(t)),
                C::RunLap => {
                    let (lp, mut ld) = (
                        enc_ok(cp(T::Lap)),
                        core::zeroed_comp_data(&raw const (*c).timestamp_ratio, e.p.img.is_null()),
                    );
                    if gcd(lp, &raw mut ld) > AOM_CODEC_OK as i32 {
                        iec(&raw mut (*p).error, cx_nn((*lp).common.error));
                    }
                    peu(lp, &raw mut ld);
                }
                C::Gcd(t) => {
                    let x = enc_ok(cp(t));
                    // Without a lookahead no frame was received, so nothing is written.
                    cx_chk(
                        !(*cd).cx_data.is_null() || (*cx_nn(p)).lookahead.is_null(),
                        "no cx_data",
                    );
                    i = gcd(x, cd);
                    e.s.encoded = if i == AOM_CODEC_OK as i32 { x } else { nm() };
                }
                C::Cpf => {
                    let x = enc_ok(mc());
                    (cx_nn((*cd).cx_data), e.s.encoded = nm());
                    for j in 1..(*p).num_fp_contexts as usize {
                        (
                            enc_ok(cx_nn((*p).parallel_cpi[j])),
                            cx_nn((*p).parallel_frames_data[j - 1].cx_data),
                        );
                    }
                    (cpf(p, cd), e.s.encoded = x);
                }
                C::Gpfed => {
                    (enc_ok(mc()), cx_nn((*cd).cx_data));
                    // The size check of the callee reports through `error`.
                    cx_chk((*p).error.setjmp != 0, "no error scope");
                    e.s.cur_cpi = gpf(p, cd);
                    e.s.encoded = e.s.cur_cpi;
                }
                C::Iscd => isd(cx_nn(p)),
                C::Peu(t) => {
                    let x = cp(t);
                    cx_chk(x == e.s.encoded, "no encoded frame");
                    (peu(x, cd), e.s.encoded = nm());
                }
                C::WriteTd(mv_off, len_sz) => {
                    let (cx_p, cap, fsz, cur_) = (
                        cx_nn((*c).cx_data),
                        (*c).cx_data_sz,
                        (*cd).frame_size,
                        cp(T::Cur),
                    );
                    (
                        cx_add_ok(fsz, mv_off, cap),
                        cx_add_ok(1, len_sz.max(1), cap),
                        copy(cx_p, cx_p.add(mv_off), fsz),
                    );
                    let h = woh(
                        &raw mut (*cx_nn(p)).level_params,
                        &raw mut (*cur_).frame_header_count,
                        TD,
                        (*p).seq_params.has_nonzero_operating_point_idc,
                        F0,
                        0,
                        cx_p,
                    );
                    b = h == 1 && wuo(0, cx_p.add(1), len_sz) == 0;
                }
                C::Anxb => {
                    cx_chk((*cd).frame_size <= (*cd).cx_data_sz, "Anxb OOB");
                    b = anxb(
                        cx_nn((*cd).cx_data),
                        (*cd).cx_data_sz,
                        &raw mut (*cd).frame_size,
                    ) == 0
                }
                C::PrependAnnexb(sz, len_sz, is_tu) => {
                    let (d, cap) = if is_tu {
                        (cx_nn((*c).cx_data), (*c).cx_data_sz)
                    } else {
                        (cx_nn((*cd).cx_data), (*cd).cx_data_sz)
                    };
                    (
                        cx_add_ok(sz, len_sz, cap),
                        copy(d, d.add(len_sz), sz),
                        b = wuo(sz, d, len_sz) == 0,
                    );
                }
                C::CopyNewFrameExt => {
                    let env::ExtPtr::NewFrameImg(im) = e.p.ext else {
                        env::fail_cx("CopyNewFrameExt: missing img");
                    };
                    if im.is_null() {
                        r = AOM_CODEC_INVALID_PARAM;
                    } else {
                        let (m, mut nf, mut sd) = (
                            mc(),
                            core::zeroed_yv12_buffer_config(),
                            core::zeroed_yv12_buffer_config(),
                        );
                        if gls(m, &raw mut nf) != 0 {
                            r = AOM_CODEC_ERROR;
                        } else {
                            _ = i2y(im, &raw mut sd);
                            r = cnf2(&raw mut (*m).common, &raw mut nf, &raw mut sd);
                        }
                    }
                }
                C::RefEncExt(cs) => {
                    let env::ExtPtr::RefFrame(fp) = e.p.ext else {
                        env::fail_cx("RefEncExt: missing ref");
                    };
                    if fp.is_null() {
                        r = AOM_CODEC_INVALID_PARAM;
                    } else {
                        let (m, mut sd) = (mc(), core::zeroed_yv12_buffer_config());
                        _ = i2y(&raw const (*fp).img, &raw mut sd);
                        _ = if cs {
                            cre(m, (*fp).idx, &raw mut sd)
                        } else {
                            sre(m, (*fp).idx, &raw mut sd)
                        };
                    }
                }
                C::ZeroSj => (*cx_nn((*mc()).common.error)).setjmp = 0,
            }
        }
        CO { i, b, r }
    }

    #[inline]
    pub(super) fn cx_trap(
        e: &mut CxEnv<'_>,
        tgt: Option<CpiTarget>,
        f: impl FnOnce(&mut CxEnv<'_>) -> aom_codec_err_t,
    ) -> aom_codec_err_t {
        use CpiTarget as T;
        if e.p.ctx.is_null() {
            fail_cx("trap: null ctx");
        }
        if let Some(T::Parallel(i)) = tgt {
            if i >= MAX_PARALLEL_FRAMES as usize {
                fail_cx("trap: parallel idx OOB");
            }
        }
        let err = match tgt {
            None => {
                if !e.ppi_info().0 {
                    fail_cx("trap: null ppi");
                }
                let BO::ErrP(ep) = cx_brw(e, B::PpiErrP) else {
                    unreachable!()
                };
                ep
            }
            Some(t) => {
                e.ensure_target(t);
                let req = match t {
                    T::Main => B::MainErrP,
                    T::Lap => B::LapErrP,
                    T::Cur => B::CurErrP,
                    T::Parallel(i) => B::ParErrP(i),
                };
                let BO::ErrP(ep) = cx_brw(e, req) else {
                    unreachable!()
                };
                if ep.is_null() {
                    fail_cx("trap: null err");
                }
                ep
            }
        };
        let (mut co, mut hd, mut dp) = (AOM_CODEC_OK, false, np::<c_char>());
        e.s.traps += 1;
        // SAFETY: `err` is verified non-null above; `f` holds only `Copy` locals across longjmp;
        // `(*err)` is never Rust-borrowed so `err_detail` provenance stays valid.
        let r = unsafe {
            let r = crate::jump::scope((&raw mut (*err).jmp).cast(), || {
                (*err).setjmp = 1;
                f(e)
            });
            // `f` may have swapped `e` for another environment; that one keeps its own count.
            e.s.traps = e.s.traps.saturating_sub(1);
            (*err).setjmp = 0;
            (co, hd, dp) = (
                (*err).error_code,
                (*err).has_detail != 0,
                (&raw const (*err).detail).cast(),
            );
            r
        };
        match r {
            Some(v) => v,
            None => {
                if co != AOM_CODEC_OK {
                    e.with_ctx(|c| c.base.err_detail = if hd { dp } else { np() });
                }
                co
            }
        }
    }
}

/// The steps of the encoder's life that the safe interpreters can't check: they start with a
/// contract on the whole context and keep the order that `CxEnv::op_c` asks for.
mod life {
    use super::core::update_extra_cfg;
    use super::core::*;
    use super::env::{CpiTarget, CxEnv, CxOp, CxOpC, CxOut};
    use super::*;
    use crate::aom::aom_integer::aom_uleb_size_in_bytes;
    use crate::aom_dsp::aom_dsp_common::clamp;
    use crate::av1::encoder::encoder_utils;

    /// Creates the compressors for the settings in the context.
    ///
    /// # Safety
    ///
    /// On top of the contract of `CxEnv::new`, the context has no compressor yet.
    pub(super) unsafe fn encoder_init(
        env: &mut CxEnv<'_>,
        init_flags: aom_codec_flags_t,
    ) -> aom_codec_err_t {
        let (num_lap, lap_lag) = match prepare_init(env, init_flags) {
            Ok(v) => v,
            Err(res) => return res,
        };
        // SAFETY: `prepare_init` validated the settings and computed `num_lap` from them, the statistics
        // size belongs to it, and the context has no compressor, so the steps run once and in order.
        unsafe {
            let stats_size = get_stats_buf_size(num_lap, MAX_LAG_BUFFERS);
            c_assert!(
                48 >= 48,
                c"MAX_LAP_BUFFERS >= MAX_LAG_BUFFERS",
                c"upstream/aom/av1/av1_cx_iface.c",
                3160,
                c"encoder_init"
            );
            let CxOut::ErrAndI32(res, num_fp) =
                env.op_c(CxOpC::InitPrimaryAndStats(num_lap, stats_size))
            else {
                unreachable!()
            };
            if res != AOM_CODEC_OK {
                return res;
            }
            c_assert!(
                num_fp >= 1,
                c"priv->ppi->num_fp_contexts >= 1",
                c"upstream/aom/av1/av1_cx_iface.c",
                3168,
                c"encoder_init"
            );
            let CxOut::Err(res) = env.op_c(CxOpC::CreateComp(0, false, -1)) else {
                unreachable!()
            };
            if res != AOM_CODEC_OK {
                env.with_ctx(|c| {
                    c.base.err_detail = c"av1_create_context_and_bufferpool() failed".as_ptr();
                });
                return res;
            }
            if num_lap != 0 {
                let CxOut::Err(r) = env.op_c(CxOpC::CreateComp(
                    0,
                    true,
                    clamp(lap_lag, 0, MAX_LAG_BUFFERS),
                )) else {
                    unreachable!()
                };
                return r;
            }
            AOM_CODEC_OK
        }
    }

    /// Turns frame parallel encoding on or off and creates the compressors it needs.
    ///
    /// # Safety
    ///
    /// On top of the contract of `CxEnv::new`, `encoder_init` succeeded for the context and no frame is
    /// being encoded.
    pub(super) unsafe fn ctrl_set_fp_mt(env: &mut CxEnv<'_>, fp_mt: u32) -> aom_codec_err_t {
        let mut extra = env.with_ctx(|c| c.extra_cfg);
        extra.fp_mt = fp_mt;
        let result = update_extra_cfg(env, &extra);
        let cur_nfp = env.with_ppi(|_, p| *p.num_fp_contexts);
        let mut nfp = 1;
        if cur_nfp == 1 {
            let CxOut::I32(comp) = env.op(CxOp::ComputeNumFp(true)) else {
                unreachable!()
            };
            nfp = comp;
            for i in 1..nfp as usize {
                // SAFETY: the encoder is initialized, and only its first compressor is in use.
                let CxOut::Err(r) = (unsafe { env.op_c(CxOpC::CreateComp(i, false, -1)) }) else {
                    unreachable!()
                };
                if r != AOM_CODEC_OK {
                    return r;
                }
            }
        }
        env.with_ppi(|_, p| *p.num_fp_contexts = nfp);
        result
    }

    /// Sets the layers of a scalable stream.
    ///
    /// # Safety
    ///
    /// On top of the contract of `CxEnv::new`, `encoder_init` succeeded for the context and no frame is
    /// being encoded.
    pub(super) unsafe fn ctrl_set_svc_params(
        env: &mut CxEnv<'_>,
        params: &aom_svc_params_t,
    ) -> aom_codec_err_t {
        let plan = match prepare_svc(env, params) {
            Ok(plan) => plan,
            Err(err) => return err,
        };
        match plan {
            SvcPlan::Locked(target_bw) => {
                let err = env.trap_cpi(CpiTarget::Main, |e| {
                    // SAFETY: `prepare_svc` allocated the layer contexts for the new counts, and this
                    // runs in the error scope of the main compressor.
                    unsafe { e.op_c(CxOpC::UpdateSvcLocked(target_bw)) };
                    AOM_CODEC_OK
                });
                if err != AOM_CODEC_OK {
                    return err;
                }
            }
            SvcPlan::Unlocked(last_op) => {
                return env.trap_cpi(CpiTarget::Main, |e| {
                    // SAFETY: as above.
                    unsafe { e.op_c(CxOpC::InitSvcUnlocked(last_op)) };
                    update_encoder_cfg(e)
                });
            }
            SvcPlan::SingleLayer(false) => return update_encoder_cfg(env),
            SvcPlan::SingleLayer(true) => {}
        }
        env.op(CxOp::CheckFpmt(true));
        AOM_CODEC_OK
    }

    /// Encodes one picture, or flushes the encoder when the environment has none.
    ///
    /// # Safety
    ///
    /// On top of the contract of `CxEnv::new`, `encoder_init` succeeded for the context, and since then
    /// only the functions of this module and its control functions changed it.
    pub(super) unsafe fn encoder_encode(
        env: &mut CxEnv<'_>,
        pts: aom_codec_pts_t,
        duration: c_ulong,
        enc_flags: aom_enc_frame_flags_t,
    ) -> aom_codec_err_t {
        let (has_cpi, lap_enabled, has_lap, nfp) =
            env.with_ppi(|_, p| (p.has_cpi, p.lap_enabled, p.has_lap, *p.num_fp_contexts));
        if !has_cpi {
            return AOM_CODEC_INVALID_PARAM;
        }
        let (pass, kf_max, fwd_kf) = env.with_cpi(|_, cpi| {
            cpi.last_coded_width = cpi.oxcf.frm_dim_cfg.width;
            cpi.last_coded_height = cpi.oxcf.frm_dim_cfg.height;
            (
                cpi.oxcf.pass,
                cpi.oxcf.kf_cfg.key_freq_max,
                cpi.oxcf.kf_cfg.fwd_kf_enabled,
            )
        });
        if lap_enabled != 0 && !has_lap && pass == AOM_RC_ONE_PASS {
            return AOM_CODEC_INVALID_PARAM;
        }
        let has_img = env.has_img();
        let mut res = AOM_CODEC_OK;
        if has_img {
            res = validate_img_via_env(env);
            if res == AOM_CODEC_OK && all_intra_deltaq_exceeds_sequence(env) {
                env.with_ctx(|c| {
                    c.base.err_detail =
                        c"Frame dimensions are larger than the maximum values".as_ptr();
                });
                return AOM_CODEC_UNSUP_BITSTREAM;
            }
            // Refused before the picture is queued: a frame that fails while it is encoded would
            // stay in the look-ahead, and rate control would still have the previous size.
            if res == AOM_CODEC_OK
                && env.with_cpi(|ctx, cpi| {
                    let refused = encoder_utils::av1_roi_map_refused(cpi);
                    if refused {
                        ctx.base.err_detail = encoder_utils::ROI_MAP_SIZE.as_ptr();
                    }
                    refused
                })
            {
                res = AOM_CODEC_INVALID_PARAM;
            }
            if res == AOM_CODEC_OK {
                let (gw, gh) = env.with_ctx(|c| (c.cfg.g_w, c.cfg.g_h));
                let bps = get_image_bps(env.img_fmt());
                let Some(data_sz) = compute_cx_data_size(gw, gh, bps, kf_max, fwd_kf) else {
                    return AOM_CODEC_MEM_ERROR;
                };
                for slot in 0..nfp.max(1) as usize {
                    let CxOut::Bool(ok_buf) = env.op(CxOp::EnsureOneCxBuf(slot, data_sz)) else {
                        unreachable!()
                    };
                    if !ok_buf {
                        return AOM_CODEC_MEM_ERROR;
                    }
                }
            }
        }
        env.with_ctx(|c| {
            c.pkt_list.alloc.head.cnt = 0;
            c.pkt_list.alloc.head.max = 256;
        });
        env.trap_ppi(|e| {
            // SAFETY: the caller guarantees an initialized encoder, the output buffers were sized for it
            // above, and this is the error scope of the primary compressor.
            unsafe { encoder_encode_body(e, res, has_img, pts, duration, enc_flags) }
        })
    }

    /// The part of `encoder_encode` that runs in the error scope of the primary compressor.
    ///
    /// # Safety
    ///
    /// As for `encoder_encode`. The output buffers have the size that `compute_cx_data_size` gives.
    unsafe fn encoder_encode_body(
        env: &mut CxEnv<'_>,
        mut res: aom_codec_err_t,
        has_img: bool,
        pts: aom_codec_pts_t,
        duration: c_ulong,
        enc_flags: aom_enc_frame_flags_t,
    ) -> aom_codec_err_t {
        let flags = match begin_encode(env, res, enc_flags) {
            Ok(flags) => flags,
            Err(res) => return res,
        };
        if has_img {
            let (ts_start, ts_end) = frame_times(env, pts, duration);
            let CxOut::ImgYuv(img_res, hbd, sx, sy) = env.op(CxOp::ImageToYuv) else {
                unreachable!()
            };
            res = img_res;
            let (la_null, num_fp, has_lap, lap_lag, nsl) = env.with_ppi(|_, p| {
                (
                    p.lookahead_null,
                    *p.num_fp_contexts,
                    p.has_lap,
                    p.lap_lag,
                    *p.number_spatial_layers as i32,
                )
            });
            if la_null {
                let step = plan_lookahead(env, (hbd, sx, sy), has_lap.then_some(lap_lag), nsl);
                // SAFETY: the step was computed from the settings of this encoder and the format
                // of the picture.
                let CxOut::Bool(la_ok) = (unsafe { env.op_c(step) }) else {
                    unreachable!()
                };
                if !la_ok {
                    env.op(CxOp::PpiError(
                        AOM_CODEC_MEM_ERROR,
                        Some(b"Failed to allocate lag buffers"),
                    ));
                }
            }
            let parallel = (0..num_fp as usize).map(CpiTarget::Parallel);
            for target in parallel.chain(has_lap.then_some(CpiTarget::Lap)) {
                // SAFETY: the format is that of this picture and matches any queued pictures.
                let step = unsafe { env.op_c(CxOpC::CheckInitWidth(target, hbd, sx, sy)) };
                let CxOut::Err(e) = step else { unreachable!() };
                if e != AOM_CODEC_OK {
                    env.op(CxOp::PpiError(e, Some(b"av1_check_initial_width() failed")));
                }
            }
            let next_flags = env.with_ctx(|c| c.next_frame_flags);
            // SAFETY: lookahead and compressors are set up. `validate_img_via_env` refused a picture of
            // another size, `Rrf` refuses another sample size, and the lookahead follows the chroma
            // layout of the picture.
            let CxOut::Err(rres) =
                (unsafe { env.op_c(CxOpC::ReceiveRaw(flags | next_flags, ts_start, ts_end)) })
            else {
                unreachable!()
            };
            if rres != AOM_CODEC_OK {
                res = rres;
            }
            env.with_ctx(|c| c.next_frame_flags = 0);
        }

        let (ctx_cx_sz, pending_sz, save_annexb, pts_off) = env.with_ctx(|c| {
            (
                c.cx_data_sz,
                c.pending_cx_data_sz,
                c.oxcf.save_as_annexb,
                c.pts_offset,
            )
        });
        let mut rem_sz = ctx_cx_sz.wrapping_sub(pending_sz);
        if pending_sz != 0 && rem_sz < ctx_cx_sz / 2 {
            env.op(CxOp::PpiError(
                AOM_CODEC_ERROR,
                Some(b"Compressed data buffer too small"),
            ));
        }
        // SAFETY: same contract, and the pending data leaves at least half of the buffer.
        unsafe { prep_workers_and_lap(env, pending_sz) };

        let mut is_vis = 0_i32;
        let mut has_no_show_kf = 0_i32;
        while rem_sz >= ctx_cx_sz / 2 && is_vis == 0 {
            // SAFETY: the workers are set up and at least half of the output buffer is left.
            let CxOut::StepOut(cont, frame_sz, sp_id, show, is_kf, cpi_sz) =
                (unsafe { env.op_c(CxOpC::EncodeOneStep) })
            else {
                unreachable!()
            };
            if cont == 0 {
                break;
            }
            if cont == 2 {
                continue;
            }
            c_assert!(
                cpi_sz != 0,
                c"cpi_data.cx_data != NULL && cpi_data.cx_data_sz != 0",
                c"upstream/aom/av1/av1_cx_iface.c",
                3764,
                c"encoder_encode"
            );
            if frame_sz > cpi_sz {
                env.op(CxOp::PpiError(
                    AOM_CODEC_ERROR,
                    Some(b"cpi_data.cx_data buffer overflow"),
                ));
            }
            let cur_pending = env.with_ctx(|c| c.pending_cx_data_sz);
            let mut cur_frame_sz = frame_sz;
            if sp_id == 0 && cur_pending == 0 {
                let len_sz = aom_uleb_size_in_bytes(0);
                let mv_off = 1usize.wrapping_add(len_sz);
                c_assert!(
                    ctx_cx_sz == cpi_sz,
                    c"ctx->cx_data_sz == cpi_data.cx_data_sz",
                    c"upstream/aom/av1/av1_cx_iface.c",
                    3779,
                    c"encoder_encode"
                );
                if mv_off > ctx_cx_sz.wrapping_sub(cur_frame_sz) {
                    env.op(CxOp::PpiError(
                        AOM_CODEC_ERROR,
                        Some(b"ctx->cx_data buffer full"),
                    ));
                }
                // SAFETY: the frame is the first data in the buffer and leaves room for the delimiter.
                unsafe { env.op_c(CxOpC::WriteTemporalDelimiter(mv_off, len_sz)) };
                cur_frame_sz = cur_frame_sz.wrapping_add(mv_off);
            }
            if save_annexb {
                // SAFETY: the output buffer starts with the frame that was just encoded.
                let CxOut::Usize(fsz) = (unsafe { env.op_c(CxOpC::ConvertToAnnexb) }) else {
                    unreachable!()
                };
                let len_sz = aom_uleb_size_in_bytes(fsz as u64);
                if len_sz > cpi_sz.wrapping_sub(fsz) {
                    env.op(CxOp::PpiError(
                        AOM_CODEC_ERROR,
                        Some(b"cpi_data.cx_data buffer full"),
                    ));
                }
                // SAFETY: the frame has `fsz` bytes and leaves room for the size field.
                unsafe { env.op_c(CxOpC::PrependAnnexbSize(fsz, len_sz, false)) };
                cur_frame_sz = fsz.wrapping_add(len_sz);
            }
            env.with_ctx(|c| {
                c.pending_cx_data_sz = c.pending_cx_data_sz.wrapping_add(cur_frame_sz);
            });
            env.op(CxOp::AdvanceCxPtr(cur_frame_sz));
            rem_sz = rem_sz.wrapping_sub(cur_frame_sz);
            is_vis = show;
            has_no_show_kf |= i32::from(is_vis == 0 && is_kf);
        }

        if is_vis != 0 {
            if save_annexb {
                let tu_sz = env.with_ctx(|c| c.pending_cx_data_sz);
                let len_sz = aom_uleb_size_in_bytes(tu_sz as u64);
                if tu_sz > ctx_cx_sz {
                    env.op(CxOp::PpiError(
                        AOM_CODEC_ERROR,
                        Some(b"ctx->cx_data buffer overflow"),
                    ));
                }
                if len_sz > ctx_cx_sz.wrapping_sub(tu_sz) {
                    env.op(CxOp::PpiError(
                        AOM_CODEC_ERROR,
                        Some(b"ctx->cx_data buffer full"),
                    ));
                }
                // SAFETY: the temporal unit has `tu_sz` bytes and leaves room for the size field.
                unsafe { env.op_c(CxOpC::PrependAnnexbSize(tu_sz, len_sz, true)) };
                env.with_ctx(|c| c.pending_cx_data_sz = c.pending_cx_data_sz.wrapping_add(len_sz));
            }
            add_frame_packet(env, pts_off, has_no_show_kf != 0);
        }
        res
    }

    /// Sets up the workers for this call and runs the look-ahead compressor.
    ///
    /// # Safety
    ///
    /// As for `encoder_encode`, inside the error scope of the primary compressor.
    unsafe fn prep_workers_and_lap(env: &mut CxEnv<'_>, pending_sz: usize) {
        let CxOut::WorkerPrep(fp_f, nw, mut cur_w, mut nfp, stat_c, has_lap, lap_rt) =
            env.op(CxOp::WorkerPrepQuery(pending_sz))
        else {
            unreachable!()
        };
        if nw > 1 && cur_w < nw {
            if stat_c {
                let CxOut::I32(n) = env.op(CxOp::ComputeNumFp(false)) else {
                    unreachable!()
                };
                nfp = n;
                env.with_ppi(|_, p| *p.num_fp_contexts = nfp);
            }
            if cur_w > 0 {
                // SAFETY: no worker runs between two encode calls, and the arrays are rebuilt below.
                unsafe { env.op_c(CxOpC::TeardownWorkers(nfp)) };
            }
            // SAFETY: the worker arrays are empty: none existed or they were just freed.
            unsafe { env.op_c(CxOpC::CreateAndInitWorkers(nw, fp_f)) };
            cur_w = nw;
        }
        let CxOut::EncWorkerCheck(prev_enc, new_w) = env.op(CxOp::CheckEncWorkers) else {
            unreachable!()
        };
        if prev_enc < new_w && new_w <= cur_w {
            // SAFETY: the encoder needs more tile data than before, and no worker runs between two encode calls.
            unsafe { env.op_c(CxOpC::ReinitTileThreadData(nfp, fp_f)) };
        }
        for i in 0..nfp as usize {
            // SAFETY: the worker arrays match the counts computed above.
            unsafe { env.op_c(CxOpC::InitFrameMt(CpiTarget::Parallel(i), cur_w > 1)) };
        }
        if has_lap {
            // SAFETY: as above.
            unsafe { env.op_c(CxOpC::InitFrameMt(CpiTarget::Lap, cur_w > 1)) };
            if !lap_rt {
                // SAFETY: the workers of the look-ahead compressor are set up and the error scope is open.
                unsafe { env.op_c(CxOpC::RunLapFrame) };
            }
        }
        env.op(CxOp::MaybeRecomputeNumFpEndGop);
    }
}

use ::core::ptr::null as np;
use env::CxEnv as E;

fn h_get_gop(e: &mut E<'_>, g: Option<&mut aom_gop_info_t>) -> aom_codec_err_t {
    g.map_or(AOM_CODEC_INVALID_PARAM, |g| core::ctrl_get_gop_info(e, g))
}
fn h_get_cdef(
    e: &mut E<'_>,
    o: Option<&mut [i32; CDEF_MAX_STRENGTHS as usize]>,
) -> aom_codec_err_t {
    o.map_or(AOM_CODEC_INVALID_PARAM, |o| {
        core::ctrl_get_luma_cdef_strength(e, o)
    })
}
fn h_get_ref(e: &mut E<'_>, f: Option<&mut av1_ref_frame_t>) -> aom_codec_err_t {
    e.ctrl_get_reference(f)
}
fn h_get_nf(e: &mut E<'_>, im: Option<&mut aom_image_t>) -> aom_codec_err_t {
    im.map_or(AOM_CODEC_INVALID_PARAM, |im| e.ctrl_get_new_frame(im))
}
fn h_use_ref(e: &mut E<'_>, v: i32) -> aom_codec_err_t {
    e.ctrl_use_reference(v)
}
fn h_set_roi(e: &mut E<'_>) -> aom_codec_err_t {
    e.ctrl_set_roi_map()
}

#[derive(Copy, Clone)]
struct StrCtrl {
    def: *const c_char,
    an: bool,
    get: fn(&av1_extracfg) -> *const c_char,
    set: fn(&mut av1_extracfg, *const c_char),
}

fn str_option_id(field: core::StringOptionField) -> u8 {
    match field {
        core::StringOptionField::PartitionInfoPath => 1,
        core::StringOptionField::RateDistributionInfo => 2,
        core::StringOptionField::FilmGrainTable => 3,
        core::StringOptionField::TwoPassOutput => 4,
        core::StringOptionField::SecondPassLog => 5,
    }
}

fn str_ctrl_slot(id: u8) -> StrCtrl {
    let d = &core::DEFAULT_EXTRA_CFG;
    match id {
        0 => StrCtrl {
            def: d.vmaf_model_path,
            an: false,
            get: |x| x.vmaf_model_path,
            set: |x, p| x.vmaf_model_path = p,
        },
        1 => StrCtrl {
            def: d.partition_info_path,
            an: false,
            get: |x| x.partition_info_path,
            set: |x, p| x.partition_info_path = p,
        },
        2 => StrCtrl {
            def: d.rate_distribution_info,
            an: false,
            get: |x| x.rate_distribution_info,
            set: |x, p| x.rate_distribution_info = p,
        },
        3 => StrCtrl {
            def: d.film_grain_table_filename,
            an: true,
            get: |x| x.film_grain_table_filename,
            set: |x, p| x.film_grain_table_filename = p,
        },
        4 => StrCtrl {
            def: d.two_pass_output,
            an: true,
            get: |x| x.two_pass_output,
            set: |x, p| x.two_pass_output = p,
        },
        _ => StrCtrl {
            def: d.second_pass_log,
            an: true,
            get: |x| x.second_pass_log,
            set: |x, p| x.second_pass_log = p,
        },
    }
}

// SAFETY: caller guarantees `ctx` is an initialized `aom_codec_alg_priv`,
// `s` is null or a valid NUL-terminated C string, and `u` upholds the
// `update_extra_cfg` contract.
unsafe fn set_string_extra_cfg(
    c: *mut aom_codec_alg_priv,
    s: *const c_char,
    id: u8,
    u: unsafe extern "C-unwind" fn(*mut aom_codec_alg_priv, *const av1_extracfg) -> aom_codec_err_t,
) -> aom_codec_err_t {
    let b = (!s.is_null()).then(|| CStr::from_ptr(s).to_bytes());
    E::new(c, np(), np()).set_string_extra_cfg(id, b, |e| u(c, e))
}

fn build_enc_cfg(
    c: &aom_codec_enc_cfg_t,
    mut bdr: impl FnMut(bool, bool) -> i32,
) -> AV1EncoderConfig {
    let (mut o, mut e) = (core::zeroed_encoder_config(), core::DEFAULT_EXTRA_CFG);
    core::set_encoder_config_fields(&mut o, c, &mut e);
    o.border_in_pixels = bdr(core::is_resize_needed_oxcf(&o), o.kf_cfg.key_freq_max == 0);
    o
}

// SAFETY: caller guarantees `cfg` points to a readable `aom_codec_enc_cfg_t`.
pub unsafe extern "C-unwind" fn av1_get_encoder_config(
    c: *const aom_codec_enc_cfg_t,
) -> AV1EncoderConfig {
    build_enc_cfg(&*c, |r, k| av1_get_enc_border_size(r, k, BLOCK_128X128))
}

// SAFETY: caller guarantees `ctx` is an initialized `aom_codec_alg_priv`
// pointer and `cfg` points to a readable `aom_codec_enc_cfg_t`.
unsafe extern "C-unwind" fn encoder_set_config(
    c: *mut aom_codec_alg_priv_t,
    g: *const aom_codec_enc_cfg_t,
) -> aom_codec_err_t {
    core::encoder_set_config(&mut E::new(c.cast(), np(), g), &*g)
}

// SAFETY: caller guarantees `ctx` is an initialized `aom_codec_alg_priv`.
unsafe extern "C-unwind" fn encoder_get_global_headers(
    c: *mut aom_codec_alg_priv_t,
) -> *mut aom_fixed_buf_t {
    av1_get_global_headers((*c.cast::<aom_codec_alg_priv>()).ppi)
}

macro_rules! ctrl_get_i32 {
    ($fn_name:ident, |$ctx:ident| $val:expr) => {
        // SAFETY: `ctx` is an initialized `aom_codec_alg_priv` and `args` supplies a `*mut i32` (null or writable).
        unsafe extern "C-unwind" fn $fn_name(
            c: *mut aom_codec_alg_priv_t,
            mut a: ::core::ffi::VaList<'_>,
        ) -> aom_codec_err_t {
            let Some(o) = a.next_arg::<*mut i32>().as_mut() else {
                return AOM_CODEC_INVALID_PARAM;
            };
            let $ctx: *mut aom_codec_alg_priv = c.cast();
            *o = $val;
            AOM_CODEC_OK
        }
    };
}

ctrl_get_i32!(ctrl_get_quantizer, |c| av1_get_quantizer((*(*c).ppi).cpi));
ctrl_get_i32!(ctrl_get_quantizer64, |c| av1_qindex_to_quantizer(
    av1_get_quantizer((*(*c).ppi).cpi)
));
ctrl_get_i32!(ctrl_get_loopfilter_level, |c| (*(*(*c).ppi).cpi)
    .common
    .lf
    .filter_level[0]);
ctrl_get_i32!(ctrl_get_baseline_gf_interval, |c| (*(*c).ppi)
    .p_rc
    .baseline_gf_interval);
ctrl_get_i32!(ctrl_get_num_operating_points, |c| (*(*c).ppi)
    .seq_params
    .operating_points_cnt_minus_1
    + 1);
ctrl_get_i32!(ctrl_get_high_motion_content_screen_rtc, |c| (*(*(*c).ppi)
    .cpi)
    .rc
    .high_motion_content_screen_rtc);

macro_rules! ctrl_set_str {
    ($fn_name:ident, $id:expr) => {
        // SAFETY: `ctx` is an initialized `aom_codec_alg_priv` and `args` supplies a `*const c_char` (null or valid C string).
        unsafe extern "C-unwind" fn $fn_name(
            c: *mut aom_codec_alg_priv_t,
            mut a: ::core::ffi::VaList<'_>,
        ) -> aom_codec_err_t {
            set_string_extra_cfg(c.cast(), a.next_arg(), $id, update_extra_cfg)
        }
    };
}

ctrl_set_str!(ctrl_set_vmaf_model_path, 0);
ctrl_set_str!(ctrl_set_partition_info_path, 1);
ctrl_set_str!(ctrl_set_rate_distribution_info, 2);
ctrl_set_str!(ctrl_set_film_grain_table, 3);

macro_rules! ctrl_va {
    ($fn_name:ident, $ty:ty, $handler:path) => {
        // SAFETY: `ctx` is an initialized `aom_codec_alg_priv` and `args` supplies a `$ty`.
        unsafe extern "C-unwind" fn $fn_name(
            c: *mut aom_codec_alg_priv_t,
            mut a: ::core::ffi::VaList<'_>,
        ) -> aom_codec_err_t {
            $handler(&mut E::new(c.cast(), np(), np()), a.next_arg::<$ty>())
        }
    };
}

macro_rules! ctrl_va_ref {
    ($fn_name:ident, $ty:ty, $check_null:expr, $handler:path) => {
        // SAFETY: `ctx` is an initialized `aom_codec_alg_priv` and `args` supplies a `*mut $ty` (null or readable).
        unsafe extern "C-unwind" fn $fn_name(
            c: *mut aom_codec_alg_priv_t,
            mut a: ::core::ffi::VaList<'_>,
        ) -> aom_codec_err_t {
            let p = a.next_arg::<*mut $ty>();
            if $check_null && p.is_null() {
                return AOM_CODEC_INVALID_PARAM;
            }
            $handler(&mut E::new(c.cast(), np(), np()), &*p)
        }
    };
}

macro_rules! ctrl_active_map {
    ($fn_name:ident, $callee:ident) => {
        // SAFETY: `ctx` is an initialized `aom_codec_alg_priv` and `args` supplies a `*mut aom_active_map_t` (null or valid).
        unsafe extern "C-unwind" fn $fn_name(
            c: *mut aom_codec_alg_priv_t,
            mut a: ::core::ffi::VaList<'_>,
        ) -> aom_codec_err_t {
            let Some(m) = a.next_arg::<*mut aom_active_map_t>().as_ref() else {
                return AOM_CODEC_INVALID_PARAM;
            };
            let cp = (*(*c.cast::<aom_codec_alg_priv>()).ppi).cpi;
            err_from_zero($callee(cp, m.active_map, m.rows as i32, m.cols as i32))
        }
    };
}

macro_rules! ctrl_seq_level_idx {
    ($fn_name:ident, $callee:ident) => {
        // SAFETY: `ctx` is an initialized `aom_codec_alg_priv` and `args` supplies a `*mut i32` (null or writable buffer of `MAX_NUM_OPERATING_POINTS`).
        unsafe extern "C-unwind" fn $fn_name(
            c: *mut aom_codec_alg_priv_t,
            mut a: ::core::ffi::VaList<'_>,
        ) -> aom_codec_err_t {
            let Some(o) = a.next_arg::<*mut i32>().as_mut() else {
                return AOM_CODEC_INVALID_PARAM;
            };
            let p = (*c.cast::<aom_codec_alg_priv>()).ppi;
            $callee(&raw mut (*p).seq_params, &raw mut (*p).level_params, o)
        }
    };
}

macro_rules! ctrl_va_mut_ref {
    ($fn_name:ident, $arg_ty:ty, $cast_ty:ty, $handler:path) => {
        // SAFETY: `ctx` is an initialized `aom_codec_alg_priv` and `args` supplies a `*mut $arg_ty` (null or valid writable `$cast_ty`).
        unsafe extern "C-unwind" fn $fn_name(
            c: *mut aom_codec_alg_priv_t,
            mut a: ::core::ffi::VaList<'_>,
        ) -> aom_codec_err_t {
            let p = a.next_arg::<*mut $arg_ty>().cast::<$cast_ty>().as_mut();
            $handler(&mut E::new(c.cast(), np(), np()), p)
        }
    };
}

macro_rules! ctrl_va_ext {
    ($fn_name:ident, $arg_ty:ty, $ext:path, $handler:expr) => {
        // SAFETY: `ctx` is an initialized `aom_codec_alg_priv` and `args` supplies a `*mut $arg_ty`
        // (null or valid with initialized inner buffers for the duration of the call; an image has
        // the size, sample size and planes of the encoder's reference frames).
        unsafe extern "C-unwind" fn $fn_name(
            c: *mut aom_codec_alg_priv_t,
            mut a: ::core::ffi::VaList<'_>,
        ) -> aom_codec_err_t {
            let p = a.next_arg::<*mut $arg_ty>();
            ($handler)(&mut E::new_ext(c.cast(), $ext(p)))
        }
    };
}

#[inline(always)]
fn err_from_zero(r: i32) -> aom_codec_err_t {
    if r == 0 {
        AOM_CODEC_OK
    } else {
        AOM_CODEC_INVALID_PARAM
    }
}

#[inline(always)]
fn err_from_ok(ok: bool) -> aom_codec_err_t {
    if ok {
        AOM_CODEC_OK
    } else {
        AOM_CODEC_MEM_ERROR
    }
}

// SAFETY: caller guarantees `ctx` is an initialized `aom_codec_alg_priv` and
// `extra_cfg` points to a readable `av1_extracfg`.
unsafe extern "C-unwind" fn update_extra_cfg(
    c: *mut aom_codec_alg_priv,
    e: *const av1_extracfg,
) -> aom_codec_err_t {
    core::update_extra_cfg(&mut E::new(c, np(), np()), &*e)
}

ctrl_va_mut_ref!(ctrl_get_gop_info, aom_gop_info_t, aom_gop_info_t, h_get_gop);
ctrl_va_mut_ref!(
    ctrl_get_luma_cdef_strength,
    i32,
    [i32; CDEF_MAX_STRENGTHS as usize],
    h_get_cdef
);
ctrl_va_ext!(
    ctrl_set_reference,
    av1_ref_frame_t,
    env::ExtPtr::RefFrame,
    |e: &mut E<'_>| e.ctrl_ref_frame(false)
);
ctrl_va_ext!(
    ctrl_copy_reference,
    av1_ref_frame_t,
    env::ExtPtr::RefFrame,
    |e: &mut E<'_>| e.ctrl_ref_frame(true)
);

macro_rules! extra_cfg_ctrl {
    ($fn_name:ident, $arg_ty:ty, $field:ident $(as $cast_ty:ty)?) => {
        // SAFETY: `ctx` is an initialized `aom_codec_alg_priv` passed by
        // `aom_codec_control` and `args` supplies a `$arg_ty` parameter for
        // this control ID.
        unsafe extern "C-unwind" fn $fn_name(
            ctx: *mut aom_codec_alg_priv_t,
            mut args: ::core::ffi::VaList<'_>,
        ) -> aom_codec_err_t {
            let ctx: *mut aom_codec_alg_priv = ctx.cast();
            let mut extra_cfg = (*ctx).extra_cfg;
            extra_cfg.$field = args.next_arg::<$arg_ty>() $(as $cast_ty)?;
            update_extra_cfg(ctx, &raw const extra_cfg)
        }
    };
}

extra_cfg_ctrl!(ctrl_set_cpuused, i32, cpu_used);
extra_cfg_ctrl!(ctrl_set_enable_auto_alt_ref, u32, enable_auto_alt_ref);
extra_cfg_ctrl!(ctrl_set_enable_auto_bwd_ref, u32, enable_auto_bwd_ref);
extra_cfg_ctrl!(ctrl_set_noise_sensitivity, u32, noise_sensitivity);
extra_cfg_ctrl!(ctrl_set_sharpness, u32, sharpness);
extra_cfg_ctrl!(
    ctrl_set_enable_adaptive_sharpness,
    u32,
    enable_adaptive_sharpness
);
extra_cfg_ctrl!(ctrl_set_static_thresh, u32, static_thresh);
extra_cfg_ctrl!(ctrl_set_enable_tpl_model, u32, enable_tpl_model);
extra_cfg_ctrl!(
    ctrl_set_enable_keyframe_filtering,
    u32,
    enable_keyframe_filtering
);
extra_cfg_ctrl!(ctrl_set_validate_hbd_input, i32, validate_hbd_input as u32);
extra_cfg_ctrl!(ctrl_set_arnr_max_frames, u32, arnr_max_frames);
extra_cfg_ctrl!(ctrl_set_arnr_strength, u32, arnr_strength);
extra_cfg_ctrl!(ctrl_set_cq_level, u32, cq_level);
extra_cfg_ctrl!(
    ctrl_set_rc_max_intra_bitrate_pct,
    u32,
    rc_max_intra_bitrate_pct
);
extra_cfg_ctrl!(
    ctrl_set_rc_max_inter_bitrate_pct,
    u32,
    rc_max_inter_bitrate_pct
);
extra_cfg_ctrl!(ctrl_set_rc_gf_cbr_boost_pct, u32, gf_cbr_boost_pct);
extra_cfg_ctrl!(ctrl_set_lossless, u32, lossless);
extra_cfg_ctrl!(ctrl_set_enable_cdef, u32, enable_cdef);
extra_cfg_ctrl!(ctrl_set_enable_restoration, u32, enable_restoration);
extra_cfg_ctrl!(ctrl_set_force_video_mode, u32, force_video_mode);
extra_cfg_ctrl!(ctrl_set_enable_obmc, u32, enable_obmc);
extra_cfg_ctrl!(ctrl_set_disable_trellis_quant, u32, disable_trellis_quant);
extra_cfg_ctrl!(ctrl_set_enable_qm, u32, enable_qm);
extra_cfg_ctrl!(ctrl_set_qm_y, u32, qm_y);
extra_cfg_ctrl!(ctrl_set_qm_u, u32, qm_u);
extra_cfg_ctrl!(ctrl_set_qm_v, u32, qm_v);
extra_cfg_ctrl!(ctrl_set_qm_min, u32, qm_min);
extra_cfg_ctrl!(ctrl_set_qm_max, u32, qm_max);
extra_cfg_ctrl!(ctrl_set_num_tg, u32, num_tg);
extra_cfg_ctrl!(ctrl_set_mtu, u32, mtu_size);
extra_cfg_ctrl!(
    ctrl_set_timing_info_type,
    i32,
    timing_info_type as aom_timing_info_type_t
);
extra_cfg_ctrl!(
    ctrl_set_enable_low_complexity_decode,
    u32,
    enable_low_complexity_decode
);
extra_cfg_ctrl!(ctrl_set_enable_dual_filter, i32, enable_dual_filter);
extra_cfg_ctrl!(
    ctrl_set_enable_chroma_deltaq,
    i32,
    enable_chroma_deltaq as u32
);
extra_cfg_ctrl!(ctrl_set_enable_rect_partitions, i32, enable_rect_partitions);
extra_cfg_ctrl!(ctrl_set_enable_ab_partitions, i32, enable_ab_partitions);
extra_cfg_ctrl!(ctrl_set_enable_1to4_partitions, i32, enable_1to4_partitions);
extra_cfg_ctrl!(ctrl_set_min_partition_size, i32, min_partition_size);
extra_cfg_ctrl!(ctrl_set_max_partition_size, i32, max_partition_size);
extra_cfg_ctrl!(
    ctrl_set_enable_intra_edge_filter,
    i32,
    enable_intra_edge_filter
);
extra_cfg_ctrl!(ctrl_set_enable_order_hint, i32, enable_order_hint);
extra_cfg_ctrl!(ctrl_set_enable_tx64, i32, enable_tx64);
extra_cfg_ctrl!(ctrl_set_enable_flip_idtx, i32, enable_flip_idtx);
extra_cfg_ctrl!(ctrl_set_enable_rect_tx, i32, enable_rect_tx);
extra_cfg_ctrl!(ctrl_set_enable_dist_wtd_comp, i32, enable_dist_wtd_comp);
extra_cfg_ctrl!(ctrl_set_max_reference_frames, i32, max_reference_frames);
extra_cfg_ctrl!(
    ctrl_set_enable_reduced_reference_set,
    i32,
    enable_reduced_reference_set
);
extra_cfg_ctrl!(ctrl_set_enable_ref_frame_mvs, i32, enable_ref_frame_mvs);
extra_cfg_ctrl!(ctrl_set_allow_ref_frame_mvs, i32, allow_ref_frame_mvs);
extra_cfg_ctrl!(ctrl_set_enable_masked_comp, i32, enable_masked_comp);
extra_cfg_ctrl!(ctrl_set_enable_onesided_comp, i32, enable_onesided_comp);
extra_cfg_ctrl!(ctrl_set_enable_interintra_comp, i32, enable_interintra_comp);
extra_cfg_ctrl!(
    ctrl_set_enable_smooth_interintra,
    i32,
    enable_smooth_interintra
);
extra_cfg_ctrl!(ctrl_set_enable_diff_wtd_comp, i32, enable_diff_wtd_comp);
extra_cfg_ctrl!(
    ctrl_set_enable_interinter_wedge,
    i32,
    enable_interinter_wedge
);
extra_cfg_ctrl!(
    ctrl_set_enable_interintra_wedge,
    i32,
    enable_interintra_wedge
);
extra_cfg_ctrl!(ctrl_set_enable_global_motion, i32, enable_global_motion);
extra_cfg_ctrl!(ctrl_set_enable_warped_motion, i32, enable_warped_motion);
extra_cfg_ctrl!(ctrl_set_allow_warped_motion, i32, allow_warped_motion);
extra_cfg_ctrl!(ctrl_set_enable_filter_intra, i32, enable_filter_intra);
extra_cfg_ctrl!(ctrl_set_enable_smooth_intra, i32, enable_smooth_intra);
extra_cfg_ctrl!(
    ctrl_set_enable_directional_intra,
    i32,
    enable_directional_intra
);
extra_cfg_ctrl!(ctrl_set_enable_diagonal_intra, i32, enable_diagonal_intra);
extra_cfg_ctrl!(ctrl_set_enable_paeth_intra, i32, enable_paeth_intra);
extra_cfg_ctrl!(ctrl_set_enable_cfl_intra, i32, enable_cfl_intra);
extra_cfg_ctrl!(ctrl_set_enable_superres, i32, enable_superres);
extra_cfg_ctrl!(ctrl_set_enable_overlay, i32, enable_overlay);
extra_cfg_ctrl!(ctrl_set_enable_palette, i32, enable_palette);
extra_cfg_ctrl!(ctrl_set_enable_intrabc, i32, enable_intrabc);
extra_cfg_ctrl!(ctrl_set_enable_angle_delta, i32, enable_angle_delta);
extra_cfg_ctrl!(ctrl_set_error_resilient_mode, i32, error_resilient_mode);
extra_cfg_ctrl!(ctrl_set_s_frame_mode, i32, s_frame_mode);
extra_cfg_ctrl!(
    ctrl_set_frame_parallel_decoding_mode,
    u32,
    frame_parallel_decoding_mode
);
extra_cfg_ctrl!(ctrl_set_single_tile_decoding, u32, single_tile_decoding);
extra_cfg_ctrl!(ctrl_set_reduced_tx_type_set, i32, reduced_tx_type_set);
extra_cfg_ctrl!(ctrl_set_intra_dct_only, i32, use_intra_dct_only);
extra_cfg_ctrl!(ctrl_set_inter_dct_only, i32, use_inter_dct_only);
extra_cfg_ctrl!(
    ctrl_set_intra_default_tx_only,
    i32,
    use_intra_default_tx_only
);
extra_cfg_ctrl!(ctrl_set_enable_tx_size_search, i32, enable_tx_size_search);
extra_cfg_ctrl!(ctrl_set_quant_b_adapt, i32, quant_b_adapt);
extra_cfg_ctrl!(
    ctrl_set_vbr_corpus_complexity_lap,
    u32,
    vbr_corpus_complexity_lap
);
extra_cfg_ctrl!(
    ctrl_set_coeff_cost_upd_freq,
    u32,
    coeff_cost_upd_freq as COST_UPDATE_TYPE
);
extra_cfg_ctrl!(
    ctrl_set_mode_cost_upd_freq,
    u32,
    mode_cost_upd_freq as COST_UPDATE_TYPE
);
extra_cfg_ctrl!(
    ctrl_set_mv_cost_upd_freq,
    u32,
    mv_cost_upd_freq as COST_UPDATE_TYPE
);
extra_cfg_ctrl!(
    ctrl_set_dv_cost_upd_freq,
    u32,
    dv_cost_upd_freq as COST_UPDATE_TYPE
);
extra_cfg_ctrl!(ctrl_enable_rate_guide_deltaq, u32, enable_rate_guide_deltaq);
extra_cfg_ctrl!(ctrl_set_film_grain_test_vector, i32, film_grain_test_vector);
extra_cfg_ctrl!(ctrl_set_denoise_block_size, u32, noise_block_size as i32);
extra_cfg_ctrl!(ctrl_set_enable_dnl_denoising, i32, enable_dnl_denoising);
extra_cfg_ctrl!(ctrl_set_deltaq_mode, u32, deltaq_mode as DELTAQ_MODE);
extra_cfg_ctrl!(ctrl_set_deltaq_strength, u32, deltaq_strength);
extra_cfg_ctrl!(ctrl_set_deltalf_mode, u32, deltalf_mode as i32);
extra_cfg_ctrl!(ctrl_set_min_gf_interval, u32, min_gf_interval);
extra_cfg_ctrl!(ctrl_set_max_gf_interval, u32, max_gf_interval);
extra_cfg_ctrl!(ctrl_set_gf_min_pyr_height, u32, gf_min_pyr_height);
extra_cfg_ctrl!(ctrl_set_gf_max_pyr_height, u32, gf_max_pyr_height);
extra_cfg_ctrl!(ctrl_set_frame_periodic_boost, u32, frame_periodic_boost);
extra_cfg_ctrl!(
    ctrl_enable_motion_vector_unit_test,
    u32,
    motion_vector_unit_test
);
extra_cfg_ctrl!(ctrl_set_tier_mask, u32, tier_mask);
extra_cfg_ctrl!(ctrl_set_min_cr, u32, min_cr);
extra_cfg_ctrl!(
    ctrl_enable_sb_multipass_unit_test,
    u32,
    sb_multipass_unit_test
);
extra_cfg_ctrl!(ctrl_enable_sb_qp_sweep, u32, sb_qp_sweep as i32);
extra_cfg_ctrl!(
    ctrl_set_loopfilter_control,
    i32,
    loopfilter_control as LOOPFILTER_CONTROL
);
extra_cfg_ctrl!(ctrl_set_mode_ref_delta_enabled, i32, mode_ref_delta_enabled);
extra_cfg_ctrl!(
    ctrl_set_screen_content_detection_mode,
    i32,
    screen_detection_mode as aom_screen_detection_mode
);
extra_cfg_ctrl!(
    ctrl_set_auto_intra_tools_off,
    u32,
    auto_intra_tools_off as i32
);
extra_cfg_ctrl!(ctrl_set_tune_content, i32, content as aom_tune_content);
extra_cfg_ctrl!(ctrl_set_cdf_update_mode, u32, cdf_update_mode);
extra_cfg_ctrl!(
    ctrl_set_color_primaries,
    i32,
    color_primaries as aom_color_primaries_t
);
extra_cfg_ctrl!(
    ctrl_set_transfer_characteristics,
    i32,
    transfer_characteristics as aom_transfer_characteristics_t
);
extra_cfg_ctrl!(
    ctrl_set_matrix_coefficients,
    i32,
    matrix_coefficients as aom_matrix_coefficients_t
);
extra_cfg_ctrl!(
    ctrl_set_chroma_sample_position,
    i32,
    chroma_sample_position as aom_chroma_sample_position_t
);
extra_cfg_ctrl!(ctrl_set_color_range, i32, color_range);
extra_cfg_ctrl!(
    ctrl_set_superblock_size,
    u32,
    superblock_size as aom_superblock_size_t
);
extra_cfg_ctrl!(ctrl_set_chroma_subsampling_x, u32, chroma_subsampling_x);
extra_cfg_ctrl!(ctrl_set_chroma_subsampling_y, u32, chroma_subsampling_y);

ctrl_va!(ctrl_set_row_mt, u32, core::ctrl_set_row_mt);
ctrl_va!(ctrl_set_tile_columns, u32, core::ctrl_set_tile_columns);
ctrl_va!(ctrl_set_tile_rows, u32, core::ctrl_set_tile_rows);
ctrl_va!(ctrl_set_tuning, i32, core::ctrl_set_tuning);
ctrl_va!(ctrl_set_aq_mode, u32, core::ctrl_set_aq_mode);
ctrl_va!(
    ctrl_set_denoise_noise_level,
    i32,
    core::ctrl_set_denoise_noise_level
);
ctrl_va!(
    ctrl_set_target_seq_level_idx,
    i32,
    core::ctrl_set_target_seq_level_idx
);
ctrl_va!(
    ctrl_set_skip_postproc_filtering,
    u32,
    core::ctrl_set_skip_postproc_filtering
);
ctrl_va!(
    ctrl_set_rtc_external_rc,
    i32,
    core::ctrl_set_rtc_external_rc
);
ctrl_va!(
    ctrl_set_quantizer_one_pass,
    i32,
    core::ctrl_set_quantizer_one_pass
);
ctrl_va!(
    ctrl_set_bitrate_one_pass_cbr,
    u32,
    core::ctrl_set_bitrate_one_pass_cbr
);
ctrl_va!(
    ctrl_set_max_consec_frame_drop_cbr,
    i32,
    core::ctrl_set_max_consec_frame_drop_cbr
);
ctrl_va!(
    ctrl_set_max_consec_frame_drop_ms_cbr,
    i32,
    core::ctrl_set_max_consec_frame_drop_ms_cbr
);
ctrl_va!(
    ctrl_set_svc_frame_drop_mode,
    u32,
    core::ctrl_set_svc_frame_drop_mode
);
ctrl_va!(ctrl_set_auto_tiles, u32, core::ctrl_set_auto_tiles);
ctrl_va!(
    ctrl_set_postencode_drop_rtc,
    i32,
    core::ctrl_set_postencode_drop_rtc
);
ctrl_va!(ctrl_set_fp_mt, u32, life::ctrl_set_fp_mt);
ctrl_va!(
    ctrl_set_spatial_layer_id,
    i32,
    core::ctrl_set_spatial_layer_id
);
ctrl_va!(
    ctrl_set_number_spatial_layers,
    i32,
    core::ctrl_set_number_spatial_layers
);

ctrl_va_ref!(
    ctrl_set_scale_mode,
    aom_scaling_mode_t,
    true,
    core::ctrl_set_scale_mode
);
ctrl_va_ref!(
    ctrl_set_layer_id,
    aom_svc_layer_id_t,
    false,
    core::ctrl_set_layer_id
);
ctrl_va_ref!(
    ctrl_set_svc_params,
    aom_svc_params_t,
    false,
    life::ctrl_set_svc_params
);
ctrl_va_ref!(
    ctrl_set_svc_ref_frame_config,
    aom_svc_ref_frame_config_t,
    false,
    core::ctrl_set_svc_ref_frame_config
);
ctrl_va_ref!(
    ctrl_set_svc_ref_frame_comp_pred,
    aom_svc_ref_frame_comp_pred_t,
    false,
    core::ctrl_set_svc_ref_frame_comp_pred
);

ctrl_active_map!(ctrl_set_active_map, av1_set_active_map);
ctrl_active_map!(ctrl_get_active_map, av1_get_active_map);
ctrl_seq_level_idx!(ctrl_get_seq_level_idx, av1_get_seq_level_idx);
ctrl_seq_level_idx!(ctrl_get_target_seq_level_idx, av1_get_target_seq_level_idx);

extern "C-unwind" fn ctrl_enable_fpmt_unit_test(
    _ctx: *mut aom_codec_alg_priv_t,
    _args: ::core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    AOM_CODEC_INCAPABLE
}

// SAFETY: caller guarantees `ppi`, `p_cpi`, `p_buffer_pool`, and `oxcf` are
// valid pointers; `*p_buffer_pool` is either null (allocated and initialized
// here with reverse rollback on failure) or an already-initialized pool.
pub unsafe extern "C-unwind" fn av1_create_context_and_bufferpool(
    p: *mut AV1_PRIMARY,
    pc: *mut *mut AV1_COMP,
    pb: *mut *mut BufferPool,
    ox: *const AV1EncoderConfig,
    st: COMPRESSOR_STAGE,
    ll: i32,
) -> aom_codec_err_t {
    use crate::platform::{sync_op as sop, SyncOp::MutexInit as MI};
    let mut bp = *pb;
    if bp.is_null() {
        bp = aom_calloc(1, size_of::<BufferPool>()).cast();
        if bp.is_null() {
            return AOM_CODEC_MEM_ERROR;
        }
        let n = core::num_frame_bufs_for_mode((*ox).mode);
        let fb = aom_calloc(usize::from(n), size_of::<RefCntBuffer>()).cast();
        ((*bp).num_frame_bufs, (*bp).frame_bufs) = (n, fb);
        if fb.is_null() || sop(MI(&raw mut (*bp).pool_mutex, np())) != 0 {
            (aom_free(fb.cast()), aom_free(bp.cast()));
            return AOM_CODEC_MEM_ERROR;
        }
        *pb = bp;
    }
    *pc = av1_create_compressor(p, ox, bp, st, ll);
    err_from_ok(!(*pc).is_null())
}

fn assert_enc_cfg(non_null: bool) {
    c_assert!(
        non_null,
        c"ctx->config.enc",
        c"upstream/aom/av1/av1_cx_iface.c",
        3085,
        c"encoder_init"
    );
}

// SAFETY: caller guarantees `ctx` points to a valid `aom_codec_ctx_t` with a
// non-null `config.enc`; on failure, `aom_codec_destroy` cleans up `ctx->priv_0`.
unsafe extern "C-unwind" fn encoder_init(c: *mut aom_codec_ctx_t) -> aom_codec_err_t {
    if !(*c).priv_0.is_null() {
        return AOM_CODEC_OK;
    }
    let p: *mut aom_codec_alg_priv = aom_calloc(1, size_of::<aom_codec_alg_priv>()).cast();
    if p.is_null() {
        return AOM_CODEC_MEM_ERROR;
    }
    ((*c).priv_0, (*p).base.init_flags) = (p.cast(), (*c).init_flags);
    assert_enc_cfg(!(*c).config.enc.is_null());
    ((*p).cfg, (*c).config.enc) = (*(*c).config.enc, &raw const (*p).cfg);
    life::encoder_init(&mut E::new(p, np(), np()), (*c).init_flags)
}

// SAFETY: caller guarantees `cpi` is null or exclusively owned and
// `*p_buffer_pool` is null or an initialized `BufferPool` exclusively owned for
// teardown.
pub unsafe extern "C-unwind" fn av1_destroy_context_and_bufferpool(
    c: *mut AV1_COMP,
    pb: *mut *mut BufferPool,
) {
    use crate::platform::{sync_op as sop, SyncOp::MutexDestroy as MD};
    av1_remove_compressor(c);
    if !(*pb).is_null() {
        av1_free_ref_frame_buffers(*pb);
        sop(MD(&raw mut (**pb).pool_mutex));
        (aom_free((*pb).cast()), *pb = ::core::ptr::null_mut());
    }
}

// SAFETY: caller guarantees `ctx` is an exclusively owned `aom_codec_alg_priv`
// allocated by `encoder_init`.
unsafe extern "C-unwind" fn encoder_destroy(c: *mut aom_codec_alg_priv_t) -> aom_codec_err_t {
    core::encoder_destroy(E::new(c.cast(), np(), np()))
}

// SAFETY: caller guarantees `ctx` is an initialized `aom_codec_alg_priv` and
// `img` is either null (flush) or a valid readable `aom_image_t` whose active
// plane rows are initialized for the duration of the call.
unsafe extern "C-unwind" fn encoder_encode(
    c: *mut aom_codec_alg_priv_t,
    im: *const aom_image_t,
    pt: aom_codec_pts_t,
    du: c_ulong,
    fl: aom_enc_frame_flags_t,
) -> aom_codec_err_t {
    life::encoder_encode(&mut E::new(c.cast(), im, np()), pt, du, fl)
}

// SAFETY: caller guarantees `ctx` is an initialized `aom_codec_alg_priv` and
// `iter` is a valid packet-list cursor.
unsafe extern "C-unwind" fn encoder_get_cxdata(
    c: *mut aom_codec_alg_priv_t,
    it: *mut aom_codec_iter_t,
) -> *const aom_codec_cx_pkt_t {
    let pl = &raw mut (*c.cast::<aom_codec_alg_priv>()).pkt_list;
    aom_codec_pkt_list_get(pl.cast(), it)
}

ctrl_va_mut_ref!(
    ctrl_get_reference,
    av1_ref_frame_t,
    av1_ref_frame_t,
    h_get_ref
);
ctrl_va_mut_ref!(ctrl_get_new_frame_image, aom_image_t, aom_image_t, h_get_nf);
ctrl_va_ext!(
    ctrl_copy_new_frame_image,
    aom_image_t,
    env::ExtPtr::NewFrameImg,
    |e: &mut E<'_>| e.ctrl_copy_new_frame()
);
ctrl_va!(ctrl_use_reference, i32, h_use_ref);
ctrl_va_ext!(
    ctrl_set_roi_map,
    aom_roi_map_t,
    env::ExtPtr::RoiMap,
    h_set_roi
);

// SAFETY: caller guarantees `ctx` is an initialized `aom_codec_alg_priv`.
unsafe extern "C-unwind" fn encoder_get_preview(c: *mut aom_codec_alg_priv_t) -> *mut aom_image_t {
    E::new(c.cast(), np(), np()).get_preview()
}

// SAFETY: `ctx` is an initialized `aom_codec_alg_priv` and `args` supplies a
// `*mut i32` pointing to 2 readable `i32` values (`[width, height]`).
unsafe extern "C-unwind" fn ctrl_set_render_size(
    c: *mut aom_codec_alg_priv_t,
    mut a: ::core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let p = a.next_arg::<*mut i32>() as *const [i32; 2];
    core::ctrl_set_render_size(&mut E::new(c.cast(), np(), np()), &*p)
}

// SAFETY: caller guarantees `ctx` is null or an initialized `aom_codec_alg_priv`,
// `name`/`value` are null or valid NUL-terminated C strings, and `upd`
// upholds the `update_extra_cfg` contract.
unsafe fn encoder_set_option_with_update(
    ctx: *mut aom_codec_alg_priv_t,
    nm: *const c_char,
    vl: *const c_char,
    u: unsafe extern "C-unwind" fn(*mut aom_codec_alg_priv, *const av1_extracfg) -> aom_codec_err_t,
) -> aom_codec_err_t {
    let c = ctx.cast::<aom_codec_alg_priv>();
    if c.is_null() || nm.is_null() || vl.is_null() {
        return AOM_CODEC_INVALID_PARAM;
    }
    let (nb, vb) = (CStr::from_ptr(nm).to_bytes(), CStr::from_ptr(vl).to_bytes());
    E::new(c, np(), np()).set_option_bytes(nb, vb, |e| u(c, e))
}

// SAFETY: caller guarantees `ctx` is null or an initialized `aom_codec_alg_priv`
// and `name`/`value` are null or valid NUL-terminated C strings.
unsafe extern "C-unwind" fn encoder_set_option(
    ctx: *mut aom_codec_alg_priv_t,
    name: *const c_char,
    value: *const c_char,
) -> aom_codec_err_t {
    encoder_set_option_with_update(ctx, name, value, update_extra_cfg)
}

static ENCODER_CTRL_MAPS: [aom_codec_ctrl_fn_map_t; 166] = [
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1_COPY_REFERENCE as i32,
        fn_0: Some(ctrl_copy_reference),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AOME_USE_REFERENCE as i32,
        fn_0: Some(ctrl_use_reference),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1_SET_REFERENCE as i32,
        fn_0: Some(ctrl_set_reference),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AOME_SET_ROI_MAP as i32,
        fn_0: Some(ctrl_set_roi_map),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AOME_SET_ACTIVEMAP as i32,
        fn_0: Some(ctrl_set_active_map),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AOME_SET_SCALEMODE as i32,
        fn_0: Some(ctrl_set_scale_mode),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AOME_SET_SPATIAL_LAYER_ID as i32,
        fn_0: Some(ctrl_set_spatial_layer_id),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AOME_SET_CPUUSED as i32,
        fn_0: Some(ctrl_set_cpuused),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AOME_SET_ENABLEAUTOALTREF as i32,
        fn_0: Some(ctrl_set_enable_auto_alt_ref),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AOME_SET_ENABLEAUTOBWDREF as i32,
        fn_0: Some(ctrl_set_enable_auto_bwd_ref),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AOME_SET_SHARPNESS as i32,
        fn_0: Some(ctrl_set_sharpness),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AOME_SET_STATIC_THRESHOLD as i32,
        fn_0: Some(ctrl_set_static_thresh),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_ROW_MT as i32,
        fn_0: Some(ctrl_set_row_mt),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_FP_MT as i32,
        fn_0: Some(ctrl_set_fp_mt),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_TILE_COLUMNS as i32,
        fn_0: Some(ctrl_set_tile_columns),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_TILE_ROWS as i32,
        fn_0: Some(ctrl_set_tile_rows),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_ENABLE_TPL_MODEL as i32,
        fn_0: Some(ctrl_set_enable_tpl_model),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_ENABLE_KEYFRAME_FILTERING as i32,
        fn_0: Some(ctrl_set_enable_keyframe_filtering),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AOME_SET_ARNR_MAXFRAMES as i32,
        fn_0: Some(ctrl_set_arnr_max_frames),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AOME_SET_ARNR_STRENGTH as i32,
        fn_0: Some(ctrl_set_arnr_strength),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AOME_SET_TUNING as i32,
        fn_0: Some(ctrl_set_tuning),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AOME_SET_CQ_LEVEL as i32,
        fn_0: Some(ctrl_set_cq_level),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AOME_SET_MAX_INTRA_BITRATE_PCT as i32,
        fn_0: Some(ctrl_set_rc_max_intra_bitrate_pct),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AOME_SET_NUMBER_SPATIAL_LAYERS as i32,
        fn_0: Some(ctrl_set_number_spatial_layers),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_MAX_INTER_BITRATE_PCT as i32,
        fn_0: Some(ctrl_set_rc_max_inter_bitrate_pct),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_GF_CBR_BOOST_PCT as i32,
        fn_0: Some(ctrl_set_rc_gf_cbr_boost_pct),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_LOSSLESS as i32,
        fn_0: Some(ctrl_set_lossless),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_ENABLE_CDEF as i32,
        fn_0: Some(ctrl_set_enable_cdef),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_ENABLE_RESTORATION as i32,
        fn_0: Some(ctrl_set_enable_restoration),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_FORCE_VIDEO_MODE as i32,
        fn_0: Some(ctrl_set_force_video_mode),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_ENABLE_OBMC as i32,
        fn_0: Some(ctrl_set_enable_obmc),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_DISABLE_TRELLIS_QUANT as i32,
        fn_0: Some(ctrl_set_disable_trellis_quant),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_ENABLE_QM as i32,
        fn_0: Some(ctrl_set_enable_qm),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_QM_Y as i32,
        fn_0: Some(ctrl_set_qm_y),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_QM_U as i32,
        fn_0: Some(ctrl_set_qm_u),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_QM_V as i32,
        fn_0: Some(ctrl_set_qm_v),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_QM_MIN as i32,
        fn_0: Some(ctrl_set_qm_min),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_QM_MAX as i32,
        fn_0: Some(ctrl_set_qm_max),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_NUM_TG as i32,
        fn_0: Some(ctrl_set_num_tg),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_MTU as i32,
        fn_0: Some(ctrl_set_mtu),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_TIMING_INFO_TYPE as i32,
        fn_0: Some(ctrl_set_timing_info_type),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_FRAME_PARALLEL_DECODING as i32,
        fn_0: Some(ctrl_set_frame_parallel_decoding_mode),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_ERROR_RESILIENT_MODE as i32,
        fn_0: Some(ctrl_set_error_resilient_mode),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_S_FRAME_MODE as i32,
        fn_0: Some(ctrl_set_s_frame_mode),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_ENABLE_RECT_PARTITIONS as i32,
        fn_0: Some(ctrl_set_enable_rect_partitions),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_ENABLE_AB_PARTITIONS as i32,
        fn_0: Some(ctrl_set_enable_ab_partitions),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_ENABLE_1TO4_PARTITIONS as i32,
        fn_0: Some(ctrl_set_enable_1to4_partitions),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_MIN_PARTITION_SIZE as i32,
        fn_0: Some(ctrl_set_min_partition_size),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_MAX_PARTITION_SIZE as i32,
        fn_0: Some(ctrl_set_max_partition_size),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_ENABLE_DUAL_FILTER as i32,
        fn_0: Some(ctrl_set_enable_dual_filter),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_ENABLE_CHROMA_DELTAQ as i32,
        fn_0: Some(ctrl_set_enable_chroma_deltaq),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_ENABLE_INTRA_EDGE_FILTER as i32,
        fn_0: Some(ctrl_set_enable_intra_edge_filter),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_ENABLE_ORDER_HINT as i32,
        fn_0: Some(ctrl_set_enable_order_hint),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_ENABLE_TX64 as i32,
        fn_0: Some(ctrl_set_enable_tx64),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_ENABLE_FLIP_IDTX as i32,
        fn_0: Some(ctrl_set_enable_flip_idtx),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_ENABLE_RECT_TX as i32,
        fn_0: Some(ctrl_set_enable_rect_tx),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_ENABLE_DIST_WTD_COMP as i32,
        fn_0: Some(ctrl_set_enable_dist_wtd_comp),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_MAX_REFERENCE_FRAMES as i32,
        fn_0: Some(ctrl_set_max_reference_frames),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_REDUCED_REFERENCE_SET as i32,
        fn_0: Some(ctrl_set_enable_reduced_reference_set),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_ENABLE_REF_FRAME_MVS as i32,
        fn_0: Some(ctrl_set_enable_ref_frame_mvs),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_ALLOW_REF_FRAME_MVS as i32,
        fn_0: Some(ctrl_set_allow_ref_frame_mvs),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_ENABLE_MASKED_COMP as i32,
        fn_0: Some(ctrl_set_enable_masked_comp),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_ENABLE_ONESIDED_COMP as i32,
        fn_0: Some(ctrl_set_enable_onesided_comp),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_ENABLE_INTERINTRA_COMP as i32,
        fn_0: Some(ctrl_set_enable_interintra_comp),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_ENABLE_SMOOTH_INTERINTRA as i32,
        fn_0: Some(ctrl_set_enable_smooth_interintra),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_ENABLE_DIFF_WTD_COMP as i32,
        fn_0: Some(ctrl_set_enable_diff_wtd_comp),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_ENABLE_INTERINTER_WEDGE as i32,
        fn_0: Some(ctrl_set_enable_interinter_wedge),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_ENABLE_INTERINTRA_WEDGE as i32,
        fn_0: Some(ctrl_set_enable_interintra_wedge),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_ENABLE_GLOBAL_MOTION as i32,
        fn_0: Some(ctrl_set_enable_global_motion),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_ENABLE_WARPED_MOTION as i32,
        fn_0: Some(ctrl_set_enable_warped_motion),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_ALLOW_WARPED_MOTION as i32,
        fn_0: Some(ctrl_set_allow_warped_motion),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_ENABLE_FILTER_INTRA as i32,
        fn_0: Some(ctrl_set_enable_filter_intra),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_ENABLE_SMOOTH_INTRA as i32,
        fn_0: Some(ctrl_set_enable_smooth_intra),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_ENABLE_PAETH_INTRA as i32,
        fn_0: Some(ctrl_set_enable_paeth_intra),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_ENABLE_CFL_INTRA as i32,
        fn_0: Some(ctrl_set_enable_cfl_intra),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_ENABLE_DIRECTIONAL_INTRA as i32,
        fn_0: Some(ctrl_set_enable_directional_intra),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_ENABLE_DIAGONAL_INTRA as i32,
        fn_0: Some(ctrl_set_enable_diagonal_intra),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_ENABLE_SUPERRES as i32,
        fn_0: Some(ctrl_set_enable_superres),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_ENABLE_OVERLAY as i32,
        fn_0: Some(ctrl_set_enable_overlay),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_ENABLE_PALETTE as i32,
        fn_0: Some(ctrl_set_enable_palette),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_ENABLE_INTRABC as i32,
        fn_0: Some(ctrl_set_enable_intrabc),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_ENABLE_ANGLE_DELTA as i32,
        fn_0: Some(ctrl_set_enable_angle_delta),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_AQ_MODE as i32,
        fn_0: Some(ctrl_set_aq_mode),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_REDUCED_TX_TYPE_SET as i32,
        fn_0: Some(ctrl_set_reduced_tx_type_set),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_INTRA_DCT_ONLY as i32,
        fn_0: Some(ctrl_set_intra_dct_only),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_INTER_DCT_ONLY as i32,
        fn_0: Some(ctrl_set_inter_dct_only),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_INTRA_DEFAULT_TX_ONLY as i32,
        fn_0: Some(ctrl_set_intra_default_tx_only),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_QUANT_B_ADAPT as i32,
        fn_0: Some(ctrl_set_quant_b_adapt),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_COEFF_COST_UPD_FREQ as i32,
        fn_0: Some(ctrl_set_coeff_cost_upd_freq),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_MODE_COST_UPD_FREQ as i32,
        fn_0: Some(ctrl_set_mode_cost_upd_freq),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_MV_COST_UPD_FREQ as i32,
        fn_0: Some(ctrl_set_mv_cost_upd_freq),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_DELTAQ_MODE as i32,
        fn_0: Some(ctrl_set_deltaq_mode),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_DELTAQ_STRENGTH as i32,
        fn_0: Some(ctrl_set_deltaq_strength),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_DELTALF_MODE as i32,
        fn_0: Some(ctrl_set_deltalf_mode),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_FRAME_PERIODIC_BOOST as i32,
        fn_0: Some(ctrl_set_frame_periodic_boost),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_TUNE_CONTENT as i32,
        fn_0: Some(ctrl_set_tune_content),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_CDF_UPDATE_MODE as i32,
        fn_0: Some(ctrl_set_cdf_update_mode),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_COLOR_PRIMARIES as i32,
        fn_0: Some(ctrl_set_color_primaries),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_TRANSFER_CHARACTERISTICS as i32,
        fn_0: Some(ctrl_set_transfer_characteristics),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_MATRIX_COEFFICIENTS as i32,
        fn_0: Some(ctrl_set_matrix_coefficients),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_CHROMA_SAMPLE_POSITION as i32,
        fn_0: Some(ctrl_set_chroma_sample_position),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_COLOR_RANGE as i32,
        fn_0: Some(ctrl_set_color_range),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_NOISE_SENSITIVITY as i32,
        fn_0: Some(ctrl_set_noise_sensitivity),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_MIN_GF_INTERVAL as i32,
        fn_0: Some(ctrl_set_min_gf_interval),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_MAX_GF_INTERVAL as i32,
        fn_0: Some(ctrl_set_max_gf_interval),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_GF_MIN_PYRAMID_HEIGHT as i32,
        fn_0: Some(ctrl_set_gf_min_pyr_height),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_GF_MAX_PYRAMID_HEIGHT as i32,
        fn_0: Some(ctrl_set_gf_max_pyr_height),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_RENDER_SIZE as i32,
        fn_0: Some(ctrl_set_render_size),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_SUPERBLOCK_SIZE as i32,
        fn_0: Some(ctrl_set_superblock_size),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_SINGLE_TILE_DECODING as i32,
        fn_0: Some(ctrl_set_single_tile_decoding),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_VMAF_MODEL_PATH as i32,
        fn_0: Some(ctrl_set_vmaf_model_path),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_PARTITION_INFO_PATH as i32,
        fn_0: Some(ctrl_set_partition_info_path),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_ENABLE_RATE_GUIDE_DELTAQ as i32,
        fn_0: Some(ctrl_enable_rate_guide_deltaq),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_RATE_DISTRIBUTION_INFO as i32,
        fn_0: Some(ctrl_set_rate_distribution_info),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_FILM_GRAIN_TEST_VECTOR as i32,
        fn_0: Some(ctrl_set_film_grain_test_vector),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_FILM_GRAIN_TABLE as i32,
        fn_0: Some(ctrl_set_film_grain_table),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_DENOISE_NOISE_LEVEL as i32,
        fn_0: Some(ctrl_set_denoise_noise_level),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_DENOISE_BLOCK_SIZE as i32,
        fn_0: Some(ctrl_set_denoise_block_size),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_ENABLE_DNL_DENOISING as i32,
        fn_0: Some(ctrl_set_enable_dnl_denoising),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_ENABLE_MOTION_VECTOR_UNIT_TEST as i32,
        fn_0: Some(ctrl_enable_motion_vector_unit_test),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_FP_MT_UNIT_TEST as i32,
        fn_0: Some(ctrl_enable_fpmt_unit_test),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_TARGET_SEQ_LEVEL_IDX as i32,
        fn_0: Some(ctrl_set_target_seq_level_idx),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_TIER_MASK as i32,
        fn_0: Some(ctrl_set_tier_mask),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_MIN_CR as i32,
        fn_0: Some(ctrl_set_min_cr),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_SVC_LAYER_ID as i32,
        fn_0: Some(ctrl_set_layer_id),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_SVC_PARAMS as i32,
        fn_0: Some(ctrl_set_svc_params),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_SVC_REF_FRAME_CONFIG as i32,
        fn_0: Some(ctrl_set_svc_ref_frame_config),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_SVC_REF_FRAME_COMP_PRED as i32,
        fn_0: Some(ctrl_set_svc_ref_frame_comp_pred),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_VBR_CORPUS_COMPLEXITY_LAP as i32,
        fn_0: Some(ctrl_set_vbr_corpus_complexity_lap),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_ENABLE_SB_MULTIPASS_UNIT_TEST as i32,
        fn_0: Some(ctrl_enable_sb_multipass_unit_test),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_ENABLE_SB_QP_SWEEP as i32,
        fn_0: Some(ctrl_enable_sb_qp_sweep),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_DV_COST_UPD_FREQ as i32,
        fn_0: Some(ctrl_set_dv_cost_upd_freq),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_ENABLE_TX_SIZE_SEARCH as i32,
        fn_0: Some(ctrl_set_enable_tx_size_search),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_LOOPFILTER_CONTROL as i32,
        fn_0: Some(ctrl_set_loopfilter_control),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_SKIP_POSTPROC_FILTERING as i32,
        fn_0: Some(ctrl_set_skip_postproc_filtering),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_MODE_REF_DELTA_ENABLED as i32,
        fn_0: Some(ctrl_set_mode_ref_delta_enabled),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_AUTO_INTRA_TOOLS_OFF as i32,
        fn_0: Some(ctrl_set_auto_intra_tools_off),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_RTC_EXTERNAL_RC as i32,
        fn_0: Some(ctrl_set_rtc_external_rc),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_QUANTIZER_ONE_PASS as i32,
        fn_0: Some(ctrl_set_quantizer_one_pass),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_BITRATE_ONE_PASS_CBR as i32,
        fn_0: Some(ctrl_set_bitrate_one_pass_cbr),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_MAX_CONSEC_FRAME_DROP_CBR as i32,
        fn_0: Some(ctrl_set_max_consec_frame_drop_cbr),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_SVC_FRAME_DROP_MODE as i32,
        fn_0: Some(ctrl_set_svc_frame_drop_mode),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_AUTO_TILES as i32,
        fn_0: Some(ctrl_set_auto_tiles),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_POSTENCODE_DROP_RTC as i32,
        fn_0: Some(ctrl_set_postencode_drop_rtc),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_MAX_CONSEC_FRAME_DROP_MS_CBR as i32,
        fn_0: Some(ctrl_set_max_consec_frame_drop_ms_cbr),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_ENABLE_LOW_COMPLEXITY_DECODE as i32,
        fn_0: Some(ctrl_set_enable_low_complexity_decode),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_SCREEN_CONTENT_DETECTION_MODE as i32,
        fn_0: Some(ctrl_set_screen_content_detection_mode),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_ENABLE_ADAPTIVE_SHARPNESS as i32,
        fn_0: Some(ctrl_set_enable_adaptive_sharpness),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AOME_SET_VALIDATE_HBD_INPUT as i32,
        fn_0: Some(ctrl_set_validate_hbd_input),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AOME_GET_LAST_QUANTIZER as i32,
        fn_0: Some(ctrl_get_quantizer),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AOME_GET_LAST_QUANTIZER_64 as i32,
        fn_0: Some(ctrl_get_quantizer64),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AOME_GET_LOOPFILTER_LEVEL as i32,
        fn_0: Some(ctrl_get_loopfilter_level),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1_GET_REFERENCE as i32,
        fn_0: Some(ctrl_get_reference),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_GET_ACTIVEMAP as i32,
        fn_0: Some(ctrl_get_active_map),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1_GET_NEW_FRAME_IMAGE as i32,
        fn_0: Some(ctrl_get_new_frame_image),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1_COPY_NEW_FRAME_IMAGE as i32,
        fn_0: Some(ctrl_copy_new_frame_image),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_CHROMA_SUBSAMPLING_X as i32,
        fn_0: Some(ctrl_set_chroma_subsampling_x),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_SET_CHROMA_SUBSAMPLING_Y as i32,
        fn_0: Some(ctrl_set_chroma_subsampling_y),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_GET_SEQ_LEVEL_IDX as i32,
        fn_0: Some(ctrl_get_seq_level_idx),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_GET_BASELINE_GF_INTERVAL as i32,
        fn_0: Some(ctrl_get_baseline_gf_interval),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_GET_TARGET_SEQ_LEVEL_IDX as i32,
        fn_0: Some(ctrl_get_target_seq_level_idx),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_GET_NUM_OPERATING_POINTS as i32,
        fn_0: Some(ctrl_get_num_operating_points),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_GET_LUMA_CDEF_STRENGTH as i32,
        fn_0: Some(ctrl_get_luma_cdef_strength),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_GET_HIGH_MOTION_CONTENT_SCREEN_RTC as i32,
        fn_0: Some(ctrl_get_high_motion_content_screen_rtc),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1E_GET_GOP_INFO as i32,
        fn_0: Some(ctrl_get_gop_info),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: 0,
        fn_0: None,
    },
];

struct SyncEncCfgs([aom_codec_enc_cfg_t; 3]);

// SAFETY: `ENCODER_USAGE_CFGS` is immutable static data whose pointer fields
// (`rc_twopass_stats_in.buf` and `rc_firstpass_mb_stats_in.buf`) are null.
unsafe impl Sync for SyncEncCfgs {}

static ENCODER_USAGE_CFGS: SyncEncCfgs = SyncEncCfgs(core::ENCODER_USAGE_CFG);

struct SyncCodecIface(aom_codec_iface_t);

// SAFETY: `AOM_CODEC_AV1_CX_ALGO` is an immutable static dispatch table
// containing only static string/table pointers and function pointers.
unsafe impl Sync for SyncCodecIface {}

static AOM_CODEC_AV1_CX_ALGO: SyncCodecIface = SyncCodecIface(aom_codec_iface {
    name: c"AOMedia Project AV1 Encoder v3.15.2".as_ptr(),
    abi_version: AOM_CODEC_INTERNAL_ABI_VERSION,
    caps: ((if CONFIG_AV1_HIGHBITDEPTH != 0 {
        AOM_CODEC_CAP_HIGHBITDEPTH
    } else {
        0
    }) | AOM_CODEC_CAP_ENCODER
        | AOM_CODEC_CAP_PSNR) as aom_codec_caps_t,
    init: Some(encoder_init),
    destroy: Some(encoder_destroy),
    ctrl_maps: ENCODER_CTRL_MAPS.as_ptr(),
    dec: aom_codec_dec_iface {
        peek_si: None,
        get_si: None,
        decode: None,
        get_frame: None,
        set_fb_fn: None,
    },
    enc: aom_codec_enc_iface {
        cfg_count: core::ENCODER_USAGE_CFG.len() as i32,
        cfgs: ENCODER_USAGE_CFGS.0.as_ptr(),
        encode: Some(encoder_encode),
        get_cx_data: Some(encoder_get_cxdata),
        cfg_set: Some(encoder_set_config),
        get_glob_hdrs: Some(encoder_get_global_headers),
        get_preview: Some(encoder_get_preview),
    },
    set_option: Some(encoder_set_option),
});

pub extern "C-unwind" fn aom_codec_av1_cx() -> *const aom_codec_iface_t {
    &raw const AOM_CODEC_AV1_CX_ALGO.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::av1::encoder::encodeframe_utils::Arena;

    /// Zeroed context with a primary and a main compressor.
    fn ctx(a: &Arena) -> *mut aom_codec_alg_priv {
        let (c, p) = (
            a.zeroed::<aom_codec_alg_priv>(1),
            a.zeroed::<AV1_PRIMARY>(1),
        );
        let m = a.zeroed::<AV1_COMP>(1);
        // SAFETY: arena allocations, valid when zeroed.
        unsafe {
            ((*c).ppi, (*p).cpi, (*m).ppi) = (p, m, p);
            (*m).common.seq_params = &raw mut (*p).seq_params;
            (*m).common.error = a.zeroed(1);
        }
        c
    }

    fn finish_string_update(
        plan: core::StringUpdatePlan,
        default_src: *const c_char,
        mut write_err: impl FnMut(&[u8]),
        mut alloc_copy: impl FnMut(usize) -> *const c_char,
    ) -> Result<Option<*const c_char>, aom_codec_err_t> {
        match plan {
            core::StringUpdatePlan::NullInput => {
                write_err(b"Null pointer given to a string parameter.");
                Err(AOM_CODEC_INVALID_PARAM)
            }
            core::StringUpdatePlan::Unchanged => Ok(None),
            core::StringUpdatePlan::UseDefault => Ok(Some(default_src)),
            core::StringUpdatePlan::AllocCopy(len) => {
                let p = alloc_copy(len);
                if p.is_null() {
                    write_err(b"Failed to allocate memory for copying parameters.");
                    Err(AOM_CODEC_MEM_ERROR)
                } else {
                    Ok(Some(p))
                }
            }
            core::StringUpdatePlan::Overflow => {
                write_err(b"Failed to allocate memory for copying parameters.");
                Err(AOM_CODEC_MEM_ERROR)
            }
        }
    }

    // SAFETY: caller guarantees `old_ptr` and `default_src` are null or valid
    // NUL-terminated C strings, `src` is null or a valid NUL-terminated C string,
    // and `err_detail` points to a writable `ARG_ERR_MSG_MAX_LEN`-byte buffer.
    unsafe fn prepare_string_update(
        src: *const c_char,
        default_src: *const c_char,
        old_ptr: *const c_char,
        err_detail: *mut [c_char; 200],
    ) -> Result<Option<*const c_char>, aom_codec_err_t> {
        let sb = |p: *const c_char| (!p.is_null()).then(|| CStr::from_ptr(p).to_bytes());
        finish_string_update(
            core::classify_string_update(sb(src), sb(old_ptr), sb(default_src)),
            default_src,
            |m| {
                ::core::ptr::copy_nonoverlapping(
                    core::make_err_buf(m).as_ptr(),
                    err_detail.cast(),
                    200,
                )
            },
            |n| {
                let t = aom_malloc(n).cast::<c_char>();
                if !t.is_null() {
                    ::core::ptr::copy_nonoverlapping(src, t, n);
                }
                t
            },
        )
    }

    // SAFETY: caller guarantees `*ptr` is null, equal to `default_str`, or a
    // buffer allocated by `aom_malloc` and exclusively owned by `extra_cfg`.
    unsafe extern "C-unwind" fn check_and_free_string(def: *const c_char, ptr: *mut *const c_char) {
        if *ptr != def {
            (aom_free((*ptr) as *mut c_void), *ptr = np());
        }
    }

    fn default_cfg(usage: u32) -> aom_codec_enc_cfg_t {
        core::ENCODER_USAGE_CFG
            .iter()
            .copied()
            .find(|c| c.g_usage == usage)
            .unwrap()
    }

    #[test]
    fn config_validation_accepts_defaults_and_rejects_invalid_ranges() {
        for usage in [
            AOM_USAGE_GOOD_QUALITY,
            AOM_USAGE_REALTIME,
            AOM_USAGE_ALL_INTRA,
        ] {
            let cfg = default_cfg(usage);
            let mut extra = core::DEFAULT_EXTRA_CFG;
            if usage == AOM_USAGE_ALL_INTRA {
                core::apply_all_intra_defaults(&mut extra);
            }
            assert_eq!(core::validate_config_pre_twopass(&cfg, &extra), Ok(None));
            assert_eq!(
                core::validate_config_post_twopass(&cfg, &extra, None),
                Ok(())
            );
        }

        // Dimensions & area limits.
        let mut cfg = default_cfg(AOM_USAGE_ALL_INTRA);
        let extra = core::DEFAULT_EXTRA_CFG;
        cfg.g_w = 0;
        assert_eq!(
            core::validate_config_pre_twopass(&cfg, &extra),
            Err(c"g_w out of range [1..65536]")
        );
        cfg.g_w = 65536;
        cfg.g_h = 65536;
        assert_eq!(
            core::validate_config_pre_twopass(&cfg, &extra),
            Err(c"max_frame_area out of range [..2^30]")
        );

        // Lossless + AQ conflict.
        let cfg = default_cfg(AOM_USAGE_ALL_INTRA);
        let mut bad_extra = core::DEFAULT_EXTRA_CFG;
        bad_extra.lossless = 1;
        bad_extra.aq_mode = VARIANCE_AQ as AQ_MODE;
        assert_eq!(
            core::validate_config_post_twopass(&cfg, &bad_extra, None),
            Err(c"Only --aq_mode=0 can be used with --lossless=1.")
        );

        // VMAF & Butteraugli tuning rejected with explicit CMake message.
        let mut vmaf_extra = core::DEFAULT_EXTRA_CFG;
        vmaf_extra.tuning = AOM_TUNE_VMAF_WITH_PREPROCESSING;
        assert!(core::validate_config_post_twopass(&cfg, &vmaf_extra, None).is_err());

        // CICP identity matrix rejects subsampling.
        let mut id_extra = core::DEFAULT_EXTRA_CFG;
        id_extra.matrix_coefficients = AOM_CICP_MC_IDENTITY;
        id_extra.chroma_subsampling_x = 1;
        assert_eq!(
            core::validate_config_post_twopass(&cfg, &id_extra, None),
            Err(c"Subsampling must be 0 with AOM_CICP_MC_IDENTITY.")
        );
    }

    #[test]
    fn option_parsing_updates_extra_cfg_and_reports_conflicts() {
        let mut cfg = default_cfg(AOM_USAGE_ALL_INTRA);
        let mut extra = core::DEFAULT_EXTRA_CFG;
        let mut detail = [0 as c_char; ARG_ERR_MSG_MAX_LEN as usize];
        let mut err_buf = [0u8; ARG_ERR_MSG_MAX_LEN as usize];

        let act = core::apply_option(
            b"cpu-used",
            b"--cpu-used=6",
            &mut extra,
            &mut cfg,
            &mut detail,
            &mut err_buf,
        );
        assert_eq!(act, core::OptionAction::Matched);
        assert_eq!(extra.cpu_used, 6);
        assert_eq!(err_buf[0], 0);

        // Tuning IQ triggers handle_tuning side effects.
        let act = core::apply_option(
            b"tune",
            b"--tune=iq",
            &mut extra,
            &mut cfg,
            &mut detail,
            &mut err_buf,
        );
        assert_eq!(act, core::OptionAction::Matched);
        assert_eq!(extra.tuning, AOM_TUNE_IQ);
        assert_eq!(extra.enable_qm, 1);
        assert_eq!(extra.enable_adaptive_sharpness, 1);

        // auto-tiles conflict preserves explicit error detail even when value is malformed.
        extra.auto_tiles = 1;
        detail[0] = 0;
        let act = core::apply_option(
            b"tile-columns",
            b"--tile-columns=abc",
            &mut extra,
            &mut cfg,
            &mut detail,
            &mut err_buf,
        );
        assert_eq!(act, core::OptionAction::InvalidParam);
        // SAFETY: `detail` is NUL-terminated by `write_c_string`.
        let detail_str = unsafe { CStr::from_ptr(detail.as_ptr()) }.to_str().unwrap();
        assert_eq!(
            detail_str,
            "Cannot set tile-cols because auto-tiles is already set."
        );

        // Unknown option writes formatted message.
        detail[0] = 0;
        err_buf[0] = 0;
        let act = core::apply_option(
            b"nonexistent-opt",
            b"--nonexistent-opt=1",
            &mut extra,
            &mut cfg,
            &mut detail,
            &mut err_buf,
        );
        assert_eq!(act, core::OptionAction::NotFound);
        // SAFETY: `detail` is NUL-terminated by `write_c_string`.
        let detail_str = unsafe { CStr::from_ptr(detail.as_ptr()) }.to_str().unwrap();
        assert_eq!(detail_str, "Cannot find aom option nonexistent-opt");
    }

    #[test]
    fn ratio_timestamps_and_cx_data_size_edge_cases() {
        let mut ratio = aom_rational64_t {
            num: 10_000_000,
            den: 30,
        };
        core::reduce_ratio(&mut ratio);
        assert_eq!((ratio.num, ratio.den), (1_000_000, 3));

        let mut offset = 0;
        let mut init = 0;
        let (ts0, end0) =
            core::compute_frame_timestamps(100, &mut offset, &mut init, 1, &ratio).unwrap();
        assert_eq!((ts0, end0, offset, init), (0, 333_333, 100, 1));
        assert!(core::compute_frame_timestamps(99, &mut offset, &mut init, 1, &ratio).is_err());

        // Minimum compressed buffer floor is 8192 bytes.
        assert_eq!(core::compute_cx_data_size(16, 16, 12, 0, false), Some(8192));
        // Auto-tiles respects thread cap and orientation.
        let mut tile_cfg = core::zeroed_encoder_config().tile_cfg;
        core::set_auto_tiles(&mut tile_cfg, 1024, 512, 8);
        assert!(tile_cfg.tile_columns >= tile_cfg.tile_rows);
        assert_eq!(tile_cfg.tile_columns + tile_cfg.tile_rows, 3);
    }

    #[test]
    fn hbd_row_validation_and_svc_helpers() {
        let good: Vec<u8> = [0u16, 512, 1023]
            .into_iter()
            .flat_map(u16::to_ne_bytes)
            .collect();
        assert!(core::validate_hbd_row(&good, 1024));
        let bad: Vec<u8> = [0u16, 1024, 512]
            .into_iter()
            .flat_map(u16::to_ne_bytes)
            .collect();
        assert!(!core::validate_hbd_row(&bad, 1024));

        assert_eq!(
            core::parse_target_seq_level_idx(120),
            Ok((1, 20 as AV1_LEVEL))
        );
        assert_eq!(core::parse_target_seq_level_idx(-100), Err(-1));
        assert_eq!(
            core::parse_target_seq_level_idx(MAX_NUM_OPERATING_POINTS * 100),
            Err(MAX_NUM_OPERATING_POINTS)
        );
    }

    #[test]
    fn encoder_config_mapping_and_set_config_change_rules() {
        let mut cfg = default_cfg(AOM_USAGE_GOOD_QUALITY);
        cfg.g_w = 1920;
        cfg.g_h = 1080;
        cfg.g_lag_in_frames = 35;
        cfg.rc_superres_mode = AOM_SUPERRES_FIXED;
        cfg.rc_superres_denominator = SCALE_NUMERATOR as u32;
        cfg.rc_superres_kf_denominator = SCALE_NUMERATOR as u32;
        cfg.encoder_cfg.init_by_cfg_file = 1;
        cfg.encoder_cfg.super_block_size = 64;
        cfg.encoder_cfg.disable_cdef = 1;
        cfg.encoder_cfg.max_partition_size = 64;
        cfg.encoder_cfg.min_partition_size = 8;

        let mut extra = core::DEFAULT_EXTRA_CFG;
        extra.timing_info_type = AOM_TIMING_DEC_MODEL;
        let mut oxcf = core::zeroed_encoder_config();
        core::set_encoder_config_fields(&mut oxcf, &cfg, &mut extra);
        assert_eq!(oxcf.tool_cfg.superblock_size, AOM_SUPERBLOCK_SIZE_64X64);
        assert_eq!(oxcf.tool_cfg.cdef_control, CDEF_NONE);
        assert_eq!(oxcf.gf_cfg.lag_in_frames, 39);
        assert!(!oxcf.superres_cfg.enable_superres);
        assert!(oxcf.dec_model_cfg.decoder_model_info_present_flag);

        // Changing dimensions with lag is rejected; upscaling without lag forces a keyframe.
        let mut new_cfg = cfg;
        new_cfg.g_w = 1280;
        assert!(core::validate_encoder_set_config_change(
            &cfg, &new_cfg, false, 0, 1, 1920, 1080, true
        )
        .is_err());
        cfg.g_lag_in_frames = 0;
        new_cfg.g_lag_in_frames = 0;
        new_cfg.g_w = 2000;
        assert_eq!(
            core::validate_encoder_set_config_change(&cfg, &new_cfg, false, 0, 1, 1920, 1080, true),
            Ok(true)
        );
        assert!(
            core::validate_encoder_set_config_change(&cfg, &cfg, true, 0, 1, 0, 0, true).is_err()
        );
    }

    #[test]
    fn img_metadata_and_svc_validation_and_string_update_miri_clean() {
        let mut cfg = default_cfg(AOM_USAGE_ALL_INTRA);
        cfg.g_w = 64;
        cfg.g_h = 64;
        cfg.g_profile = PROFILE_0 as u32;
        let extra = core::DEFAULT_EXTRA_CFG;

        // SAFETY: `aom_image_t` is plain C data valid when zeroed.
        let mut img: aom_image_t = unsafe { ::core::mem::zeroed() };
        img.fmt = AOM_IMG_FMT_I444;
        img.d_w = 64;
        img.d_h = 64;
        assert!(core::validate_img_metadata(&cfg, &extra, &img).is_err());

        img.fmt = AOM_IMG_FMT_I420;
        img.stride = [64, 32, 16];
        assert_eq!(
            core::validate_img_metadata(&cfg, &extra, &img),
            Err(c"Image U/V strides must match")
        );
        img.stride[2] = 32;
        assert_eq!(core::validate_img_metadata(&cfg, &extra, &img), Ok(()));

        // SVC validation.
        let mut svc_params: aom_svc_params_t = unsafe { ::core::mem::zeroed() };
        svc_params.number_spatial_layers = 2;
        svc_params.number_temporal_layers = 2;
        assert!(core::validate_svc_params_counts(&svc_params));
        for l in 0..4 {
            svc_params.min_quantizers[l] = 10;
            svc_params.max_quantizers[l] = 50;
            svc_params.layer_target_bitrate[l] = 100;
        }
        svc_params.scaling_factor_num[0] = 1;
        svc_params.scaling_factor_den[0] = 2;
        svc_params.scaling_factor_num[1] = 1;
        svc_params.scaling_factor_den[1] = 1;
        assert!(core::validate_svc_layer_ranges(&svc_params, 2, 2));
        let mut lcs: [LAYER_CONTEXT; 4] = unsafe { ::core::mem::zeroed() };
        assert_eq!(
            core::populate_svc_layer_contexts(&svc_params, 2, 2, &mut lcs),
            200_000
        );

        // String update lifecycle + cleanup without leaks.
        let mut err_buf = [0 as c_char; 200];
        let default_ptr = core::DEFAULT_EXTRA_CFG.partition_info_path;
        // SAFETY: `err_buf` and static C strings are valid for the call.
        unsafe {
            assert_eq!(
                prepare_string_update(
                    ::core::ptr::null(),
                    default_ptr,
                    default_ptr,
                    &raw mut err_buf
                ),
                Err(AOM_CODEC_INVALID_PARAM)
            );
            assert_eq!(
                prepare_string_update(c".".as_ptr(), default_ptr, default_ptr, &raw mut err_buf),
                Ok(None)
            );
            let allocated = prepare_string_update(
                c"/tmp/part.txt".as_ptr(),
                default_ptr,
                default_ptr,
                &raw mut err_buf,
            )
            .unwrap()
            .unwrap();
            assert_eq!(CStr::from_ptr(allocated).to_str().unwrap(), "/tmp/part.txt");
            let mut slot = allocated;
            check_and_free_string(default_ptr, &raw mut slot);
            assert!(slot.is_null());
        }

        // Static interface table is ready without INIT_ARRAY.
        let iface = aom_codec_av1_cx();
        assert!(!iface.is_null());
        // SAFETY: `aom_codec_av1_cx()` returns a valid static `aom_codec_iface_t`.
        unsafe {
            assert_eq!((*iface).abi_version, AOM_CODEC_INTERNAL_ABI_VERSION);
            assert_eq!((*iface).enc.cfg_count, 3);
            let last = (*iface).ctrl_maps.add(ENCODER_CTRL_MAPS.len() - 1);
            assert_eq!((*last).ctrl_id, 0);
            assert!((*last).fn_0.is_none());
        }
    }

    #[test]
    fn encoder_set_option_bad_value_preserves_valid_err_detail_provenance() {
        // Regression test for B2: `err_detail` must be derived after
        // `write_c_string` populates `ppi->error.detail` so reading it does
        // not trigger Stacked/Tree Borrows UB.
        // SAFETY: zero-initialized `AV1_PRIMARY` and `aom_codec_alg_priv` are
        // sufficient for early parse-error paths in `encoder_set_option`.
        unsafe {
            let ppi = aom_calloc(1, ::core::mem::size_of::<AV1_PRIMARY>()).cast::<AV1_PRIMARY>();
            assert!(!ppi.is_null());
            let priv_ctx = aom_calloc(1, ::core::mem::size_of::<aom_codec_alg_priv>())
                .cast::<aom_codec_alg_priv>();
            assert!(!priv_ctx.is_null());
            (*priv_ctx).cfg = default_cfg(AOM_USAGE_ALL_INTRA);
            (*priv_ctx).extra_cfg = core::DEFAULT_EXTRA_CFG;
            (*priv_ctx).ppi = ppi;

            let err = encoder_set_option(
                priv_ctx.cast::<aom_codec_alg_priv_t>(),
                c"cpu-used".as_ptr(),
                c"abc".as_ptr(),
            );
            assert_eq!(err, AOM_CODEC_INVALID_PARAM);
            assert!(!(*priv_ctx).base.err_detail.is_null());
            let detail = CStr::from_ptr((*priv_ctx).base.err_detail)
                .to_str()
                .unwrap();
            assert!(
                detail.contains("Invalid character"),
                "unexpected detail: {detail}"
            );

            // Also check unknown option error detail provenance.
            let err2 = encoder_set_option(
                priv_ctx.cast::<aom_codec_alg_priv_t>(),
                c"definitely-unknown".as_ptr(),
                c"1".as_ptr(),
            );
            assert_eq!(err2, AOM_CODEC_INVALID_PARAM);
            assert!(!(*priv_ctx).base.err_detail.is_null());
            let detail2 = CStr::from_ptr((*priv_ctx).base.err_detail)
                .to_str()
                .unwrap();
            assert_eq!(detail2, "Cannot find aom option definitely-unknown");

            // Also check auto-tiles explicit conflict detail provenance.
            (*priv_ctx).extra_cfg.auto_tiles = 1;
            let err3 = encoder_set_option(
                priv_ctx.cast::<aom_codec_alg_priv_t>(),
                c"tile-columns".as_ptr(),
                c"abc".as_ptr(),
            );
            assert_eq!(err3, AOM_CODEC_INVALID_PARAM);
            assert!(!(*priv_ctx).base.err_detail.is_null());
            let detail3 = CStr::from_ptr((*priv_ctx).base.err_detail)
                .to_str()
                .unwrap();
            assert_eq!(
                detail3,
                "Cannot set tile-cols because auto-tiles is already set."
            );

            // Round 2 regression (R2): after `err_detail` is stored via raw
            // pointer, a subsequent raw write to `ppi->error.detail` on an
            // error path that does NOT reassign `err_detail` (e.g. an early
            // `MEM_ERROR` after `error.detail[0] = 0`, or a NULL-string early
            // return from `set_string_extra_cfg`) must not invalidate the
            // stored `err_detail` pointer under Stacked or Tree Borrows.
            (*(*priv_ctx).ppi).error.detail[0] = 0;
            let cleared = CStr::from_ptr((*priv_ctx).base.err_detail)
                .to_str()
                .unwrap();
            assert_eq!(cleared, "");

            // Re-establish `err_detail` via a bad option, then trigger a
            // NULL-pointer early return in `set_string_extra_cfg` (which writes
            // `ppi->error.detail` without reassigning `base.err_detail`).
            let err4 = encoder_set_option(
                priv_ctx.cast::<aom_codec_alg_priv_t>(),
                c"cpu-used".as_ptr(),
                c"abc".as_ptr(),
            );
            assert_eq!(err4, AOM_CODEC_INVALID_PARAM);
            let err5 = set_string_extra_cfg(priv_ctx, ::core::ptr::null(), 0, update_extra_cfg);
            assert_eq!(err5, AOM_CODEC_INVALID_PARAM);
            let detail5 = CStr::from_ptr((*priv_ctx).base.err_detail)
                .to_str()
                .unwrap();
            assert_eq!(detail5, "Null pointer given to a string parameter.");

            aom_free(priv_ctx.cast());
            aom_free(ppi.cast());
        }
    }

    #[test]
    fn string_option_retirement_follows_committed_extra_cfg_pointer() {
        // Regression test for B1: exercises BOTH `set_string_extra_cfg` and
        // `encoder_set_option_with_update` when `update_extra_cfg` commits
        // `(*ctx).extra_cfg` and `update_encoder_cfg` then fails (e.g. OOM in
        // `av1_change_config`), as well as pre-commit validation rejection.
        // Verifies under Miri (Stacked Borrows, Tree Borrows, recursive
        // validation, and leak check) that `extra_cfg` stays live and readable
        // with zero UAF and zero leaks.
        unsafe extern "C-unwind" fn commit_and_fail(
            ctx: *mut aom_codec_alg_priv,
            extra_cfg: *const av1_extracfg,
        ) -> aom_codec_err_t {
            (*ctx).extra_cfg = *extra_cfg;
            AOM_CODEC_MEM_ERROR
        }

        unsafe extern "C-unwind" fn reject_before_commit(
            _ctx: *mut aom_codec_alg_priv,
            _extra_cfg: *const av1_extracfg,
        ) -> aom_codec_err_t {
            AOM_CODEC_INVALID_PARAM
        }

        // SAFETY: `ppi` and `priv_ctx` are zero-initialized via `aom_calloc`
        // and freed before returning; string allocations are cleaned up via
        // `check_and_free_string`.
        unsafe {
            let ppi = aom_calloc(1, ::core::mem::size_of::<AV1_PRIMARY>()) as *mut AV1_PRIMARY;
            assert!(!ppi.is_null());
            let priv_ctx = aom_calloc(1, ::core::mem::size_of::<aom_codec_alg_priv>())
                as *mut aom_codec_alg_priv;
            assert!(!priv_ctx.is_null());
            (*priv_ctx).ppi = ppi;
            (*priv_ctx).extra_cfg = core::DEFAULT_EXTRA_CFG;

            // 1) `set_string_extra_cfg` path: two consecutive post-commit failures
            //    must keep the committed pointer live and free the previous one.
            let fg_ctrl = 3;
            let err1 = set_string_extra_cfg(
                priv_ctx,
                c"/tmp/b1-ctrl-first.tbl".as_ptr(),
                fg_ctrl,
                commit_and_fail,
            );
            assert_eq!(err1, AOM_CODEC_MEM_ERROR);
            assert_eq!(
                CStr::from_ptr((*priv_ctx).extra_cfg.film_grain_table_filename)
                    .to_str()
                    .unwrap(),
                "/tmp/b1-ctrl-first.tbl"
            );

            let err2 = set_string_extra_cfg(
                priv_ctx,
                c"/tmp/b1-ctrl-second.tbl".as_ptr(),
                fg_ctrl,
                commit_and_fail,
            );
            assert_eq!(err2, AOM_CODEC_MEM_ERROR);
            assert_eq!(
                CStr::from_ptr((*priv_ctx).extra_cfg.film_grain_table_filename)
                    .to_str()
                    .unwrap(),
                "/tmp/b1-ctrl-second.tbl"
            );

            // Pre-commit rejection must free the new string and keep the old one.
            let err3 = set_string_extra_cfg(
                priv_ctx,
                c"/tmp/b1-ctrl-rejected.tbl".as_ptr(),
                fg_ctrl,
                reject_before_commit,
            );
            assert_eq!(err3, AOM_CODEC_INVALID_PARAM);
            assert_eq!(
                CStr::from_ptr((*priv_ctx).extra_cfg.film_grain_table_filename)
                    .to_str()
                    .unwrap(),
                "/tmp/b1-ctrl-second.tbl"
            );

            // 2) `encoder_set_option` path: post-commit failure frees the old
            //    committed string and keeps the new string live; pre-commit
            //    rejection frees the candidate and keeps the committed string.
            let err4 = encoder_set_option_with_update(
                priv_ctx.cast::<aom_codec_alg_priv_t>(),
                c"film-grain-table".as_ptr(),
                c"/tmp/b1-opt-third.tbl".as_ptr(),
                commit_and_fail,
            );
            assert_eq!(err4, AOM_CODEC_MEM_ERROR);
            assert_eq!(
                CStr::from_ptr((*priv_ctx).extra_cfg.film_grain_table_filename)
                    .to_str()
                    .unwrap(),
                "/tmp/b1-opt-third.tbl"
            );

            let err5 = encoder_set_option_with_update(
                priv_ctx.cast::<aom_codec_alg_priv_t>(),
                c"film-grain-table".as_ptr(),
                c"/tmp/b1-opt-rejected.tbl".as_ptr(),
                reject_before_commit,
            );
            assert_eq!(err5, AOM_CODEC_INVALID_PARAM);
            assert_eq!(
                CStr::from_ptr((*priv_ctx).extra_cfg.film_grain_table_filename)
                    .to_str()
                    .unwrap(),
                "/tmp/b1-opt-third.tbl"
            );

            // Teardown frees the final committed string cleanly.
            check_and_free_string(
                core::DEFAULT_EXTRA_CFG.film_grain_table_filename,
                &raw mut (*priv_ctx).extra_cfg.film_grain_table_filename,
            );
            assert!((*priv_ctx).extra_cfg.film_grain_table_filename.is_null());

            aom_free(priv_ctx.cast());
            aom_free(ppi.cast());
        }
    }

    #[test]
    fn cx_env_destroy_handles_null_ppi_without_ub() {
        // B5 Rule A Miri regression: teardown consumes `CxEnv` by value so no
        // post-destroy call can observe freed/dangling `ctx`/`ppi`/`cur_cpi`.
        // SAFETY: `priv_ctx` is allocated via `aom_calloc` with default extra_cfg
        // string pointers and consumed by `CxEnv::destroy`.
        unsafe {
            let priv_ctx = aom_calloc(1, ::core::mem::size_of::<aom_codec_alg_priv>())
                as *mut aom_codec_alg_priv;
            assert!(!priv_ctx.is_null());
            (*priv_ctx).extra_cfg = core::DEFAULT_EXTRA_CFG;
            let env = super::env::CxEnv::new(priv_ctx, ::core::ptr::null(), ::core::ptr::null());
            assert_eq!(core::encoder_destroy(env), AOM_CODEC_OK);
        }
    }

    #[test]
    #[should_panic(expected = "av1_cx_iface: with_cpi: null ppi/cpi")]
    fn cx_env_with_cpi_panics_on_null_cpi() {
        // B5 Rule A Miri regression: `with_cpi` must never form a null `&mut AV1_COMP`.
        // SAFETY: Stack/Box structs are zero-initialized and dropped on unwind.
        unsafe {
            let mut ppi: Box<AV1_PRIMARY> = Box::new(::core::mem::zeroed());
            let mut priv_ctx: Box<aom_codec_alg_priv> = Box::new(::core::mem::zeroed());
            priv_ctx.ppi = &raw mut *ppi;
            let mut env = super::env::CxEnv::new(
                &raw mut *priv_ctx,
                ::core::ptr::null(),
                ::core::ptr::null(),
            );
            env.with_cpi(|_, _| {});
        }
    }

    #[test]
    #[should_panic(expected = "av1_cx_iface: with_ppi: null ppi")]
    fn cx_env_with_ppi_panics_on_null_ppi() {
        // B5 Rule A Miri regression: `with_ppi` must never dereference a null `ppi`.
        // SAFETY: Box struct is zero-initialized and dropped on unwind.
        unsafe {
            let mut priv_ctx: Box<aom_codec_alg_priv> = Box::new(::core::mem::zeroed());
            let mut env = super::env::CxEnv::new(
                &raw mut *priv_ctx,
                ::core::ptr::null(),
                ::core::ptr::null(),
            );
            env.with_ppi(|_, _| {});
        }
    }

    #[test]
    #[should_panic(expected = "av1_cx_iface: ValidateImgMeta: null img")]
    fn cx_op_validate_img_meta_panics_on_null_img() {
        // B5 Rule A Miri regression: `ValidateImgMeta` must panic cleanly when
        // `CxEnv::new` was given a null `img`.
        // SAFETY: Box struct is zero-initialized and dropped on unwind.
        unsafe {
            let mut priv_ctx: Box<aom_codec_alg_priv> = Box::new(::core::mem::zeroed());
            let mut env = super::env::CxEnv::new(
                &raw mut *priv_ctx,
                ::core::ptr::null(),
                ::core::ptr::null(),
            );
            env.op(super::env::CxOp::ValidateImgMeta);
        }
    }

    #[test]
    #[should_panic(expected = "av1_cx_iface: null ppi")]
    fn cx_op_check_cbr_update_allowed_panics_on_null_ppi() {
        // B5 Rule A Miri regression: `CheckCbrUpdateAllowed` must panic cleanly
        // when `ctx.ppi` is null instead of dereferencing a null pointer.
        // SAFETY: Box struct is zero-initialized and dropped on unwind.
        unsafe {
            let mut priv_ctx: Box<aom_codec_alg_priv> = Box::new(::core::mem::zeroed());
            let mut env = super::env::CxEnv::new(
                &raw mut *priv_ctx,
                ::core::ptr::null(),
                ::core::ptr::null(),
            );
            env.op(super::env::CxOp::CheckCbrUpdateAllowed);
        }
    }

    #[test]
    #[should_panic(expected = "av1_cx_iface: AdvCxPtr OOB")]
    fn cx_op_advance_cx_ptr_rejects_oob() {
        // SAFETY: Box struct is zero-initialized and dropped on unwind.
        unsafe {
            let mut priv_ctx: Box<aom_codec_alg_priv> = Box::new(::core::mem::zeroed());
            let mut env = super::env::CxEnv::new(
                &raw mut *priv_ctx,
                ::core::ptr::null(),
                ::core::ptr::null(),
            );
            env.op(super::env::CxOp::AdvanceCxPtr(1));
        }
    }

    #[test]
    #[should_panic(expected = "av1_cx_iface: OOB")]
    fn cx_op_prepend_annexb_rejects_overflow() {
        // SAFETY: Box structs are zero-initialized and dropped on unwind.
        unsafe {
            let mut ppi: Box<AV1_PRIMARY> = Box::new(::core::mem::zeroed());
            let mut byte = 0u8;
            let mut priv_ctx: Box<aom_codec_alg_priv> = Box::new(::core::mem::zeroed());
            priv_ctx.ppi = &raw mut *ppi;
            priv_ctx.cx_data = &raw mut byte;
            priv_ctx.cx_data_sz = 1;
            let mut env = super::env::CxEnv::new(
                &raw mut *priv_ctx,
                ::core::ptr::null(),
                ::core::ptr::null(),
            );
            env.op_c(super::env::CxOpC::PrependAnnexbSize(usize::MAX, 1, true));
        }
    }

    #[test]
    #[should_panic(expected = "av1_cx_iface: stats sz")]
    fn cx_op_init_primary_rejects_oob_stats_sz() {
        // SAFETY: Box struct is zero-initialized and dropped on unwind.
        unsafe {
            let mut priv_ctx: Box<aom_codec_alg_priv> = Box::new(::core::mem::zeroed());
            let mut env = super::env::CxEnv::new(
                &raw mut *priv_ctx,
                ::core::ptr::null(),
                ::core::ptr::null(),
            );
            env.op_c(super::env::CxOpC::InitPrimaryAndStats(0, 50));
        }
    }

    fn box_zeroed<T>() -> Box<T> {
        let layout = std::alloc::Layout::new::<T>();
        // SAFETY: `T` is plain C data valid when zeroed; layout matches `Box<T>`.
        unsafe {
            let p = std::alloc::alloc_zeroed(layout).cast::<T>();
            assert!(!p.is_null());
            Box::from_raw(p)
        }
    }

    #[test]
    fn ref_frame_ctrl_checks_skip_postproc_before_null_arg() {
        // Finding #7 C-parity regression: `AV1_GET_REFERENCE` and
        // `AV1_COPY_REFERENCE` must check `skip_postproc_filtering`
        // (`AOM_CODEC_INCAPABLE`) before checking for a null argument
        // (`AOM_CODEC_INVALID_PARAM`).
        // SAFETY: Zeroed structs live for the duration of the test.
        unsafe {
            let mut cpi = box_zeroed::<AV1_COMP>();
            let mut ppi = box_zeroed::<AV1_PRIMARY>();
            ppi.cpi = &raw mut *cpi;
            let mut priv_ctx = box_zeroed::<aom_codec_alg_priv>();
            priv_ctx.ppi = &raw mut *ppi;

            cpi.oxcf.algo_cfg.skip_postproc_filtering = true;
            {
                let mut env = super::env::CxEnv::new_ext(
                    &raw mut *priv_ctx,
                    super::env::ExtPtr::RefFrame(::core::ptr::null()),
                );
                assert_eq!(env.ctrl_get_reference(None), AOM_CODEC_INCAPABLE);
                assert_eq!(env.ctrl_ref_frame(true), AOM_CODEC_INCAPABLE);
            }

            cpi.oxcf.algo_cfg.skip_postproc_filtering = false;
            {
                let mut env = super::env::CxEnv::new_ext(
                    &raw mut *priv_ctx,
                    super::env::ExtPtr::RefFrame(::core::ptr::null()),
                );
                assert_eq!(env.ctrl_get_reference(None), AOM_CODEC_INVALID_PARAM);
                assert_eq!(env.ctrl_ref_frame(true), AOM_CODEC_INVALID_PARAM);
            }
        }
    }

    #[test]
    fn cpi_data_pointers_survive_ctx_borrows_and_annexb_rewrites_miri() {
        // `timestamp_ratio` and `cx_data` in `cpi_data` are derived from raw `ctx`, so they must
        // stay usable after `with_ctx` has handed out `&mut` borrows in between. The bitstream
        // requests `WriteTd`, `Anxb` and `PrependAnnexb` then really write through them.
        // `Gcd`, `Peu` and the `stats_buf_ctx` store need a complete encoder: the natively run
        // encode tests below cover them.
        use super::env::{B, C};
        let a = Arena::default();
        // SAFETY: arena allocations, valid when zeroed.
        unsafe {
            let c = ctx(&a);
            (*c).timestamp_ratio = aom_rational64_t { num: 1000, den: 30 };
            (*c).cx_data = a.zeroed::<u8>(32);
            (*c).cx_data_sz = 32;
            let mut env = super::env::CxEnv::new(c, np(), np());
            env.with_ctx(|c| c.pending_cx_data_sz = 4);
            let tr = *env.comp_data().timestamp_ratio;
            assert_eq!((tr.num, tr.den), (1000, 30));

            super::env::cx_brw(&mut env, B::PrepCxData(4));
            assert_eq!(env.comp_data().cx_data_sz, 28);
            super::env::cx_brw(&mut env, B::AdvCxPtr(4));
            assert_eq!(env.comp_data().cx_data_sz, 24);
            env.with_ctx(|c| c.pending_cx_data_sz = 0);
            let tr = *env.comp_data().timestamp_ratio;
            assert_eq!((tr.num, tr.den), (1000, 30));

            super::env::cx_brw(&mut env, B::PrepCxData(0));
            assert!(super::env::cx_c(&mut env, C::WriteTd(2, 1)).b);
            env.comp_data().frame_size = 2;
            env.with_ctx(|c| c.pending_cx_data_sz = 2);
            assert!(super::env::cx_c(&mut env, C::Anxb).b);
            let n = env.comp_data().frame_size;
            assert!(super::env::cx_c(&mut env, C::PrependAnnexb(n, 1, false)).b);
            let out = ::core::slice::from_raw_parts((*c).cx_data, 3);
            // frame_unit_size, obu_length, temporal delimiter header without a size field
            assert_eq!(out, [2, 1, 0x10]);
        }
    }

    /// Encodes one 64x64 10-bit 4:2:0 frame; `bottom_up` stores the same picture with the planes
    /// pointing at the last row and negative strides.
    #[cfg(not(miri))]
    fn encode_i42016(bottom_up: bool) -> Vec<u8> {
        use crate::aom::aom_encoder::{enc_config_default, enc_encode, enc_next_packet, enc_open};
        use crate::aom::aom_image::{aom_img_alloc_with_cb, aom_img_free};
        let mut cfg = enc_config_default(AOM_USAGE_REALTIME).expect("default rt cfg");
        (cfg.0.g_w, cfg.0.g_h, cfg.0.g_threads, cfg.0.g_lag_in_frames) = (64, 64, 1, 0);
        (cfg.0.g_bit_depth, cfg.0.g_input_bit_depth) = (AOM_BITS_10, 10);
        let mut ctx = enc_open(&cfg.0, AOM_CODEC_USE_HIGHBITDEPTH as _).expect("open");
        // SAFETY: the image is allocated here and every row is written inside its plane.
        unsafe {
            let img = aom_img_alloc_with_cb(
                ::core::ptr::null_mut(),
                AOM_IMG_FMT_I42016,
                64,
                64,
                1,
                None,
                ::core::ptr::null_mut(),
            );
            assert!(!img.is_null());
            for p in 0..3 {
                let n = if p == 0 { 64_i32 } else { 32 };
                let st = (*img).stride[p];
                for y in 0..n {
                    let at = if bottom_up { n - 1 - y } else { y };
                    let row = (*img).planes[p].offset((st * at) as isize).cast::<u16>();
                    for x in 0..n {
                        *row.add(x as usize) = ((x * 7 + y * 13 + p as i32 * 50) & 1023) as u16;
                    }
                }
                if bottom_up {
                    (*img).planes[p] = (*img).planes[p].offset((st * (n - 1)) as isize);
                    (*img).stride[p] = -st;
                }
            }
            let res = enc_encode(&mut ctx, Some(&*img), 0, 1, 0);
            aom_img_free(img);
            res.expect("encode");
        }
        let mut out = Vec::new();
        while let Some(pkt) = enc_next_packet(&mut ctx) {
            if let crate::api::Packet::Frame(f) = pkt {
                out.extend_from_slice(f.data);
            }
        }
        out
    }

    #[cfg(not(miri))]
    #[test]
    fn bottom_up_high_bitdepth_image_encodes_like_top_down() {
        let top_down = encode_i42016(false);
        assert!(!top_down.is_empty());
        assert_eq!(encode_i42016(true), top_down);
    }

    #[test]
    fn hbd_rows_are_read_through_a_negative_stride() {
        use super::env::{B, BO};
        let a = Arena::default();
        // SAFETY: arena allocations; the plane covers 4 rows of 8 bytes.
        unsafe {
            let (c, im, px) = (ctx(&a), a.zeroed::<aom_image_t>(1), a.zeroed::<u8>(32));
            for i in 0..32 {
                *px.add(i) = i as u8;
            }
            (*im).fmt = AOM_IMG_FMT_I42016;
            ((*im).d_w, (*im).d_h, (*im).w, (*im).h) = (4, 4, 4, 4);
            ((*im).x_chroma_shift, (*im).y_chroma_shift) = (1, 1);
            ((*im).planes[0], (*im).stride[0]) = (px.add(24), -8);
            let mut env = super::env::CxEnv::new(c, im, np());
            for row in 0..4 {
                let BO::Sl(s) = super::env::cx_brw(&mut env, B::HbdRow(0, row, 8)) else {
                    unreachable!()
                };
                assert_eq!(s[0], 24 - 8 * row as u8);
            }
        }
    }

    #[cfg(not(miri))]
    #[test]
    fn svc_two_spatial_layers_with_aq_mode_3_debug_clean() {
        // Blocker #3 C-parity regression: `InitSvcUnlocked` must keep `setjmp != 0`
        // across `av1_init_layer_context` so 2 spatial layers + `aq_mode = 3`
        // does not hit `Assertion failed: (((cm)->error)->setjmp)` in debug mode.
        use crate::aom::aom_codec::aom_codec_control;
        use crate::aom::aom_encoder::{enc_config_default, enc_encode, enc_open};
        use crate::aom::aom_image::{aom_img_alloc_with_cb, aom_img_free};

        let mut raw_cfg = enc_config_default(AOM_USAGE_REALTIME).expect("default rt cfg");
        raw_cfg.0.g_w = 128;
        raw_cfg.0.g_h = 128;
        raw_cfg.0.g_threads = 1;
        raw_cfg.0.g_lag_in_frames = 0;
        raw_cfg.0.rc_end_usage = AOM_CBR;
        raw_cfg.0.rc_target_bitrate = 200;

        let mut ctx = enc_open(&raw_cfg.0, 0).expect("open rt encoder");
        // SAFETY: Standard libaom SVC control and 128x128 I420 encode sequence.
        unsafe {
            assert_eq!(
                aom_codec_control(&raw mut ctx.ctx, AOME_SET_CPUUSED as i32, 8_i32),
                AOM_CODEC_OK
            );
            assert_eq!(
                aom_codec_control(&raw mut ctx.ctx, AV1E_SET_AQ_MODE as i32, 3_i32),
                AOM_CODEC_OK
            );
            let mut svc: aom_svc_params_t = ::core::mem::zeroed();
            svc.number_spatial_layers = 2;
            svc.number_temporal_layers = 1;
            svc.max_quantizers[0] = 56;
            svc.max_quantizers[1] = 56;
            svc.min_quantizers[0] = 4;
            svc.min_quantizers[1] = 4;
            svc.scaling_factor_num[0] = 1;
            svc.scaling_factor_den[0] = 2;
            svc.scaling_factor_num[1] = 1;
            svc.scaling_factor_den[1] = 1;
            svc.layer_target_bitrate[0] = 80;
            svc.layer_target_bitrate[1] = 200;
            assert_eq!(
                aom_codec_control(
                    &raw mut ctx.ctx,
                    AV1E_SET_SVC_PARAMS as i32,
                    &raw mut svc as *mut c_void,
                ),
                AOM_CODEC_OK
            );

            let img = aom_img_alloc_with_cb(
                ::core::ptr::null_mut(),
                AOM_IMG_FMT_I420,
                128,
                128,
                1,
                None,
                ::core::ptr::null_mut(),
            );
            assert!(!img.is_null());
            enc_encode(&mut ctx, Some(&*img), 0, 1, 0).expect("encode svc frame");
            aom_img_free(img);
        }
    }

    #[test]
    #[should_panic(expected = "av1_cx_iface: null")]
    fn cx_c_zero_sj_rejects_null_common_error() {
        // Finding #8 Rule A probe: `C::ZeroSj` must panic cleanly if `common.error` is null.
        // SAFETY: Zeroed structs dropped on unwind.
        unsafe {
            let mut cpi = box_zeroed::<AV1_COMP>();
            let mut ppi = box_zeroed::<AV1_PRIMARY>();
            ppi.cpi = &raw mut *cpi;
            let mut priv_ctx = box_zeroed::<aom_codec_alg_priv>();
            priv_ctx.ppi = &raw mut *ppi;
            let mut env = super::env::CxEnv::new(
                &raw mut *priv_ctx,
                ::core::ptr::null(),
                ::core::ptr::null(),
            );
            let _ = super::env::cx_c(&mut env, super::env::C::ZeroSj);
        }
    }

    #[test]
    #[should_panic(expected = "av1_cx_iface: Eos OOB")]
    fn cx_brw_eos_rejects_oob() {
        // Blocker #5 Rule A direct interpreter probe under `overflow-checks = false`.
        // SAFETY: Zeroed struct dropped on unwind.
        unsafe {
            let mut stat: FIRSTPASS_STATS = ::core::mem::zeroed();
            let mut priv_ctx: Box<aom_codec_alg_priv> = Box::new(::core::mem::zeroed());
            priv_ctx.cfg.rc_twopass_stats_in = aom_fixed_buf_t {
                buf: (&raw mut stat).cast(),
                sz: ::core::mem::size_of::<FIRSTPASS_STATS>(),
            };
            let mut env = super::env::CxEnv::new(
                &raw mut *priv_ctx,
                ::core::ptr::null(),
                ::core::ptr::null(),
            );
            let _ = super::env::cx_brw(&mut env, super::env::B::Eos(false, usize::MAX));
        }
    }

    #[test]
    #[should_panic(expected = "av1_cx_iface: AdvCxPtr OOB")]
    fn cx_brw_adv_cx_ptr_oob_panics() {
        // Blocker #5 Rule A probe: advancing `cpi_data.cx_data` past `cx_data_sz` must panic
        // even under `overflow-checks = false`.
        // SAFETY: Zeroed struct dropped on unwind.
        unsafe {
            let mut priv_ctx = box_zeroed::<aom_codec_alg_priv>();
            let mut buf = [0u8; 8];
            let mut env = super::env::CxEnv::new(
                &raw mut *priv_ctx,
                ::core::ptr::null(),
                ::core::ptr::null(),
            );
            env.comp_data().cx_data = buf.as_mut_ptr();
            env.comp_data().cx_data_sz = buf.len();
            let _ = super::env::cx_brw(&mut env, super::env::B::AdvCxPtr(9));
        }
    }

    #[test]
    #[should_panic(expected = "av1_cx_iface: sd not ready")]
    fn cx_c_rrf_before_img2yuv_panics() {
        // Blocker #5 Rule A probe: calling `C::Rrf` before `F::Img2Yuv` initializes `sd` panics.
        // SAFETY: Zeroed structs dropped on unwind.
        unsafe {
            let mut cpi = box_zeroed::<AV1_COMP>();
            let mut ppi = box_zeroed::<AV1_PRIMARY>();
            ppi.cpi = &raw mut *cpi;
            let mut priv_ctx = box_zeroed::<aom_codec_alg_priv>();
            priv_ctx.ppi = &raw mut *ppi;
            let mut env = super::env::CxEnv::new(
                &raw mut *priv_ctx,
                ::core::ptr::null(),
                ::core::ptr::null(),
            );
            let _ = super::env::cx_c(&mut env, super::env::C::Rrf(0, 0, 1));
        }
    }

    #[test]
    #[should_panic(expected = "av1_cx_iface: lc OOB")]
    fn cx_brw_lc_oob_panics() {
        // Blocker #5 Rule A probe: requesting more `layer_context` entries than allocated panics.
        // SAFETY: Zeroed structs dropped on unwind.
        unsafe {
            let mut lc = box_zeroed::<LAYER_CONTEXT>();
            let mut cpi = box_zeroed::<AV1_COMP>();
            cpi.svc.layer_context = &raw mut *lc;
            cpi.svc.num_allocated_layers = 1;
            let mut ppi = box_zeroed::<AV1_PRIMARY>();
            ppi.cpi = &raw mut *cpi;
            let mut priv_ctx = box_zeroed::<aom_codec_alg_priv>();
            priv_ctx.ppi = &raw mut *ppi;
            let mut env = super::env::CxEnv::new(
                &raw mut *priv_ctx,
                ::core::ptr::null(),
                ::core::ptr::null(),
            );
            let _ = super::env::cx_brw(&mut env, super::env::B::Lc(2));
        }
    }

    fn env_of(a: &Arena) -> super::env::CxEnv<'_> {
        // SAFETY: `ctx` builds a valid context in the arena.
        unsafe { super::env::CxEnv::new(ctx(a), np(), np()) }
    }

    /// Each request is sent straight to the interpreter: the check must be there, not in the
    /// caller.
    macro_rules! rejects {
        ($($name:ident, $msg:literal, $body:expr;)*) => {$(
            #[test]
            #[should_panic(expected = $msg)]
            #[allow(unused_unsafe)] // Only some bodies dereference raw pointers.
            fn $name() {
                use super::env::{cx_brw, cx_c, cx_ffi, CpiTarget, B, C, F};
                let _ = (CpiTarget::Main, B::Ctx, F::Cnwm, C::Cpf);
                let _ = (cx_brw, cx_ffi, cx_c);
                let a = Arena::default();
                // SAFETY: the arena outlives the environment built over it.
                unsafe { ($body)(&a) };
            }
        )*};
    }

    rejects! {
        destroy_inside_error_scope, "destroy inside an error scope", |a| {
            env_of(a).trap_ppi(|e| {
                let other = E::new(::core::ptr::null_mut(), np(), np());
                ::core::mem::replace(e, other).destroy();
                AOM_CODEC_OK
            });
        };
        bind_main_without_primary, "null", |a: &Arena| {
            let c = ctx(a);
            (*c).ppi = ::core::ptr::null_mut();
            cx_brw(&mut E::new(c, np(), np()), B::BindMain);
        };
        output_position_past_end, "AdvCxPtr OOB", |a: &Arena| {
            let c = ctx(a);
            ((*c).cx_data, (*c).cx_data_sz) = (a.zeroed(4), 4);
            let mut e = E::new(c, np(), np());
            cx_brw(&mut e, B::PrepCxData(0));
            cx_brw(&mut e, B::AdvCxPtr(4));
            assert_eq!(e.comp_data().cx_data_sz, 0);
            cx_brw(&mut e, B::AdvCxPtr(1));
        };
        reset_check_without_layers, "layers not allocated", |a| {
            let mut e = env_of(a);
            e.with_ppi(|_, p| *p.use_svc = 1);
            cx_ffi(&mut e, F::Crrf);
        };
        settings_without_layers, "layers not allocated", |a| {
            let mut e = env_of(a);
            e.with_cpi(|_, c| (c.svc.number_spatial_layers, c.svc.number_temporal_layers) = (2, 1));
            cx_ffi(&mut e, F::LayersOk(CpiTarget::Main));
        };
        prepend_after_buffer_was_regrown, "null", |a| {
            let mut e = env_of(a);
            cx_ffi(&mut e, F::EnsureCxBuf(0, 32));
            cx_brw(&mut e, B::PrepCxData(0));
            cx_ffi(&mut e, F::EnsureCxBuf(0, 64));
            let (p, sz) = (e.comp_data().cx_data, e.comp_data().cx_data_sz);
            e.with_ctx(|c| {
                // SAFETY: allocated by `EnsureCxBuf`, freed before the expected panic.
                free(::core::mem::replace(&mut c.cx_data, ::core::ptr::null_mut()).cast());
            });
            assert!(p.is_null() && sz == 0);
            cx_c(&mut e, C::PrependAnnexb(4, 1, false));
        };
        hbd_row_below_image, "HbdRow OOB", |a: &Arena| {
            let im = a.zeroed::<aom_image_t>(1);
            ((*im).fmt, (*im).d_h, (*im).d_w) = (AOM_IMG_FMT_I42016, 4, 4);
            ((*im).planes[0], (*im).stride[0]) = (a.zeroed(32), 8);
            cx_brw(&mut E::new(ctx(a), im, np()), B::HbdRow(0, 4, 8));
        };
        hbd_row_too_long, "HbdRow OOB", |a: &Arena| {
            let im = a.zeroed::<aom_image_t>(1);
            ((*im).fmt, (*im).d_h, (*im).d_w) = (AOM_IMG_FMT_I42016, 4, 4);
            ((*im).planes[0], (*im).stride[0]) = (a.zeroed(32), 8);
            cx_brw(&mut E::new(ctx(a), im, np()), B::HbdRow(0, 0, 10));
        };
        hbd_row_of_low_bitdepth_image, "HbdRow fmt", |a: &Arena| {
            let im = a.zeroed::<aom_image_t>(1);
            ((*im).fmt, (*im).d_h, (*im).d_w) = (AOM_IMG_FMT_I420, 4, 4);
            ((*im).planes[0], (*im).stride[0]) = (a.zeroed(16), 4);
            cx_brw(&mut E::new(ctx(a), im, np()), B::HbdRow(0, 0, 8));
        };
        string_copy_without_room_for_nul, "string len", |a| {
            cx_ffi(&mut env_of(a), F::AllocStrCopy(b"abc", 3));
        };
        option_buffer_too_short, "option len", |a| {
            cx_ffi(&mut env_of(a), F::OptCopy(b"ab", b"cd", &mut [0; 7]));
        };
        retire_unbound_string, "string not bound", |a| {
            cx_ffi(&mut env_of(a), F::RetireStr(1));
        };
        bind_second_string, "string bound", |a| {
            let mut e = env_of(a);
            let mut ex = e.with_ctx(|c| c.extra_cfg);
            cx_brw(&mut e, B::BindStr(&mut ex, 1, 1));
            cx_brw(&mut e, B::BindStr(&mut ex, 2, 1));
        };
        no_worker_threads, "workers OOB", |a| {
            cx_c(&mut env_of(a), C::Cw(0, 0));
        };
        too_many_worker_threads, "workers OOB", |a| {
            cx_c(&mut env_of(a), C::Cw(65, 0));
        };
        worker_creation_outside_error_scope, "no error scope", |a| {
            cx_c(&mut env_of(a), C::Cw(2, 0));
        };
        frame_contexts_past_end, "nfp OOB", |a| {
            cx_c(&mut env_of(a), C::FreeWorkers(5));
        };
        frame_context_count_past_end, "nfp OOB", |a| {
            cx_brw(&mut env_of(a), B::Pw0(5, 0));
        };
        encode_after_workers_were_freed, "no workers", |a| {
            let mut e = env_of(a);
            e.with_cpi(|_, c| c.mt_info.num_mod_workers = [2; 12]);
            cx_c(&mut e, C::Gcd(CpiTarget::Main));
        };
        encode_past_gf_group, "gf index OOB", |a| {
            let mut e = env_of(a);
            e.with_cpi(|_, c| c.gf_frame_index = 250);
            cx_c(&mut e, C::Gcd(CpiTarget::Main));
        };
        update_without_encoded_frame, "no encoded frame", |a| {
            cx_c(&mut env_of(a), C::Peu(CpiTarget::Main));
        };
        parallel_frame_without_buffer, "null", |a| {
            cx_c(&mut env_of(a), C::Gpfed);
        };
        raw_frame_without_lookahead, "null", |a: &Arena| {
            let im = a.zeroed::<aom_image_t>(1);
            let mut e = E::new(ctx(a), im, np());
            cx_ffi(&mut e, F::Img2Yuv);
            cx_c(&mut e, C::Rrf(0, 0, 1));
        };
        lookahead_without_size, "lookahead args", |a| {
            let args = (0, 64, 1, 1, 0, 1, 64, 0, 0, false, false);
            cx_c(&mut env_of(a), C::La(args));
        };
        initial_width_subsampling, "initial width args", |a| {
            cx_c(&mut env_of(a), C::Ciw(CpiTarget::Main, 0, 2, 1));
        };
        layers_not_allocated, "layers not allocated", |a| {
            cx_c(&mut env_of(a), C::Ulcc(1000));
        };
        temporal_delimiter_past_buffer, "av1_cx_iface: OOB", |a: &Arena| {
            let c = ctx(a);
            ((*c).cx_data, (*c).cx_data_sz) = (a.zeroed(4), 4);
            let mut e = E::new(c, np(), np());
            cx_brw(&mut e, B::PrepCxData(0));
            e.comp_data().frame_size = 3;
            cx_c(&mut e, C::WriteTd(2, 1));
        };
        annexb_frame_past_buffer, "Anxb OOB", |a: &Arena| {
            let c = ctx(a);
            ((*c).cx_data, (*c).cx_data_sz) = (a.zeroed(4), 4);
            let mut e = E::new(c, np(), np());
            cx_brw(&mut e, B::PrepCxData(0));
            e.comp_data().frame_size = 5;
            cx_c(&mut e, C::Anxb);
        };
        packet_list_capacity, "pkt list", |a: &Arena| {
            let mut e = env_of(a);
            e.with_ctx(|c| c.pkt_list.alloc.head.max = 257);
            cx_ffi(&mut e, F::AddPkt(&mut *a.zeroed(1)));
        };
        parallel_compressor_past_end, "par OOB", |a| {
            cx_brw(&mut env_of(a), B::Par(4));
        };
    }
}
