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

use crate::aom::aom_codec::{aom_internal_error_copy, aom_internal_error_static, write_c_string};
use crate::aom::aom_encoder::{aom_codec_pkt_list_add, aom_codec_pkt_list_get};
use crate::aom::aom_image::{aom_img_plane_height, aom_img_plane_width};
use crate::aom::aom_integer::aom_uleb_size_in_bytes;
use crate::aom_dsp::aom_dsp_common::clamp;
use crate::aom_mem::aom_mem::{aom_calloc, aom_free, aom_malloc};
use crate::av1::av1_iface_common::{image2yuvconfig, yuvconfig2image};
use crate::av1::common::alloccommon::av1_free_ref_frame_buffers;
use crate::av1::common::av1_common_int::{frame_is_intra_only, get_ref_frame};
use crate::av1::common::scale::valid_ref_frame_size;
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
    is_stat_consumption_stage, is_stat_generation_stage, ticks_to_timebase_units,
};
use crate::av1::encoder::encoder_alloc::free_thread_data;
use crate::av1::encoder::encoder_utils::{
    av1_get_enc_border_size, av1_is_resize_needed, av1_save_all_coding_context, av1_select_sb_size,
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
use crate::av1::encoder::lookahead::av1_lookahead_init;
use crate::av1::encoder::rc_utils::{check_reset_rc_flag, set_primary_rc_buffer_sizes};
use crate::av1::encoder::svc_layercontext::{
    av1_alloc_layer_context, av1_free_svc_cyclic_refresh, av1_init_layer_context,
    av1_set_svc_fixed_mode, av1_update_layer_context_change_config,
};
use crate::av1::encoder::types::*;
use crate::platform::c_assert;
use crate::platform::pthread_mutexattr_t;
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
    use ::core::ffi::{c_char, CStr};

    use super::{
        av1_extracfg, DEFAULT_PARTITION_INFO_PATH, DEFAULT_RATE_DISTRIBUTION_INFO,
        DEFAULT_VMAF_MODEL_PATH,
    };
    use crate::aom::aom_codec::write_c_string;
    use crate::aom_dsp::aom_dsp_common::clamp;
    use crate::av1::arg_defs::g_av1_codec_arg_defs;
    use crate::av1::common::av1_common_int::is_valid_seq_level_idx;
    use crate::av1::common::common_data::mi_size_wide_log2;
    use crate::av1::encoder::av1_quantize::av1_quantizer_to_qindex;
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
            if new_cfg.g_lag_in_frames > 1 || new_cfg.g_pass != AOM_RC_ONE_PASS {
                return Err(c"Cannot change width or height after initialization");
            }
            let allow_ref_scaled_upscale = new_cfg.g_forced_max_frame_width != 0
                && new_cfg.g_forced_max_frame_height != 0
                && new_cfg.g_pass == AOM_RC_ONE_PASS
                && new_cfg.g_lag_in_frames == 0;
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

    pub(super) fn copy_gop_info(gop_info: &mut aom_gop_info_t, gf_group: &GF_GROUP) {
        gop_info.gop_size = gf_group.size;
        for i in 0..(gf_group.size.max(0) as usize) {
            gop_info.coding_index[i] = i as i32;
            gop_info.display_index[i] = gf_group.display_idx[i];
            gop_info.layer_depth[i] = gf_group.layer_depth[i];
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
}

// SAFETY: caller guarantees `ctx` and `error` point to valid initialized
// structs and `error.detail` is NUL-terminated when `error.has_detail != 0`.
unsafe extern "C-unwind" fn update_error_state(
    ctx: *mut aom_codec_alg_priv,
    error: *const aom_internal_error_info,
) -> aom_codec_err_t {
    let res = (*error).error_code;
    if res != AOM_CODEC_OK {
        (*ctx).base.err_detail = if (*error).has_detail != 0 {
            (&raw const (*error).detail).cast::<c_char>()
        } else {
            ::core::ptr::null()
        };
    }
    res
}

/// Allocates a replacement C string (or reuses `default_src` / unchanged `old_ptr`)
/// without freeing `old_ptr` prematurely, so OOM or subsequent config validation
/// failures never leave `ctx.extra_cfg` holding a dangling pointer.
// SAFETY: caller guarantees `old_ptr` and `default_src` are null or valid
// NUL-terminated C strings, `src` is null or a valid NUL-terminated C string,
// and `err_detail` points to a writable `ARG_ERR_MSG_MAX_LEN`-byte buffer.
unsafe fn prepare_string_update(
    src: *const c_char,
    default_src: *const c_char,
    old_ptr: *const c_char,
    err_detail: *mut [c_char; 200],
) -> Result<Option<*const c_char>, aom_codec_err_t> {
    if src.is_null() {
        let mut buf = [0 as c_char; 200];
        write_c_string(&mut buf, b"Null pointer given to a string parameter.");
        ::core::ptr::copy_nonoverlapping(buf.as_ptr(), err_detail.cast::<c_char>(), buf.len());
        return Err(AOM_CODEC_INVALID_PARAM);
    }
    let src_bytes = CStr::from_ptr(src).to_bytes();
    if !old_ptr.is_null() && CStr::from_ptr(old_ptr).to_bytes() == src_bytes {
        return Ok(None);
    }
    if !default_src.is_null() && CStr::from_ptr(default_src).to_bytes() == src_bytes {
        return Ok(Some(default_src));
    }
    let Some(len) = src_bytes.len().checked_add(1) else {
        let mut buf = [0 as c_char; 200];
        write_c_string(
            &mut buf,
            b"Failed to allocate memory for copying parameters.",
        );
        ::core::ptr::copy_nonoverlapping(buf.as_ptr(), err_detail.cast::<c_char>(), buf.len());
        return Err(AOM_CODEC_MEM_ERROR);
    };
    let tmp = aom_malloc(len).cast::<c_char>();
    if tmp.is_null() {
        let mut buf = [0 as c_char; 200];
        write_c_string(
            &mut buf,
            b"Failed to allocate memory for copying parameters.",
        );
        ::core::ptr::copy_nonoverlapping(buf.as_ptr(), err_detail.cast::<c_char>(), buf.len());
        return Err(AOM_CODEC_MEM_ERROR);
    }
    ::core::ptr::copy_nonoverlapping(src, tmp, len);
    Ok(Some(tmp))
}

/// Applies a prepared string field update through `update_fn`, retiring the
/// old heap string whenever `update_fn` committed `new_ptr` into
/// `(*ctx).extra_cfg` (even if `update_encoder_cfg` subsequently failed), or
/// rolling back `new_ptr` if validation rejected the update before commit.
// SAFETY: caller guarantees `ctx` is an initialized `aom_codec_alg_priv`,
// `default_src` is the static default for the selected field, `src` is null
// or a valid NUL-terminated C string, and `update_fn` upholds the
// `update_extra_cfg` contract.
unsafe fn set_string_extra_cfg(
    ctx: *mut aom_codec_alg_priv,
    src: *const c_char,
    default_src: *const c_char,
    allow_null: bool,
    get_field: fn(&av1_extracfg) -> *const c_char,
    set_field: fn(&mut av1_extracfg, *const c_char),
    update_fn: unsafe extern "C-unwind" fn(
        *mut aom_codec_alg_priv,
        *const av1_extracfg,
    ) -> aom_codec_err_t,
) -> aom_codec_err_t {
    let old_ptr = get_field(&(*ctx).extra_cfg);
    let new_ptr_opt = if allow_null && src.is_null() {
        if old_ptr.is_null() {
            None
        } else {
            Some(::core::ptr::null())
        }
    } else {
        match prepare_string_update(
            src,
            default_src,
            old_ptr,
            &raw mut (*(*ctx).ppi).error.detail,
        ) {
            Ok(opt) => opt,
            Err(err) => return err,
        }
    };
    let mut extra_cfg = (*ctx).extra_cfg;
    if let Some(new_ptr) = new_ptr_opt {
        set_field(&mut extra_cfg, new_ptr);
    }
    let res = update_fn(ctx, &raw const extra_cfg);
    if let Some(new_ptr) = new_ptr_opt {
        let committed_ptr = get_field(&(*ctx).extra_cfg);
        if let Some(ptr) = core::string_ptr_to_free(default_src, old_ptr, new_ptr, committed_ptr) {
            aom_free(ptr as *mut c_void);
        }
    }
    res
}

// SAFETY: caller guarantees `ctx`, `cfg`, and `extra_cfg` are valid readable
// pointers, `ctx.base.err_detail` is writable, and when `cfg.g_pass >=
// AOM_RC_SECOND_PASS` and `rc_twopass_stats_in` passes size checks, `buf`
// points to at least `n_packets` readable `FIRSTPASS_STATS` entries.
unsafe extern "C-unwind" fn validate_config(
    ctx: *mut aom_codec_alg_priv,
    cfg: *const aom_codec_enc_cfg_t,
    extra_cfg: *const av1_extracfg,
) -> aom_codec_err_t {
    let cfg_ref = &*cfg;
    let extra_ref = &*extra_cfg;
    let n_packets = match core::validate_config_pre_twopass(cfg_ref, extra_ref) {
        Ok(n) => n,
        Err(msg) => {
            (*ctx).base.err_detail = msg.as_ptr();
            return AOM_CODEC_INVALID_PARAM;
        }
    };
    let twopass_eos_check = n_packets.map(|n| {
        let stats = cfg_ref
            .rc_twopass_stats_in
            .buf
            .cast::<FIRSTPASS_STATS>()
            .add((n - 1) as usize);
        ((*stats).count, n)
    });
    if let Err(msg) = core::validate_config_post_twopass(cfg_ref, extra_ref, twopass_eos_check) {
        (*ctx).base.err_detail = msg.as_ptr();
        return AOM_CODEC_INVALID_PARAM;
    }
    AOM_CODEC_OK
}

// SAFETY: caller guarantees `ctx` and `img` point to valid initialized structs,
// and when `img` is high-bit-depth with `validate_hbd_input != 0`, each non-null
// active plane pointer covers `plane_height` rows of `plane_width * 2` readable
// bytes at byte stride `img.stride[plane]`.
unsafe extern "C-unwind" fn validate_img(
    ctx: *mut aom_codec_alg_priv,
    img: *const aom_image_t,
) -> aom_codec_err_t {
    if let Err(msg) = core::validate_img_metadata(&(*ctx).cfg, &(*ctx).extra_cfg, &*img) {
        (*ctx).base.err_detail = msg.as_ptr();
        return AOM_CODEC_INVALID_PARAM;
    }
    if (*ctx).extra_cfg.validate_hbd_input != 0
        && ((*img).fmt & AOM_IMG_FMT_HIGHBITDEPTH as u32) != 0
    {
        let max_val = 1i32 << (*ctx).cfg.g_bit_depth;
        let num_planes = if (*ctx).cfg.monochrome != 0 { 1 } else { 3 };
        for plane in 0..num_planes {
            let base = (*img).planes[plane as usize];
            if base.is_null() {
                return AOM_CODEC_INVALID_PARAM;
            }
            let row_step_bytes = ((*img).stride[plane as usize] / 2) as isize * 2;
            let ph = aom_img_plane_height(img, plane) as u32;
            let pw = aom_img_plane_width(img, plane) as u32;
            let row_len_bytes = (pw as usize) * 2;
            for i in 0..ph {
                let row_ptr = base.offset(i as isize * row_step_bytes);
                let row_bytes = if row_len_bytes == 0 {
                    &[]
                } else {
                    ::core::slice::from_raw_parts(row_ptr, row_len_bytes)
                };
                if !core::validate_hbd_row(row_bytes, max_val) {
                    (*ctx).base.err_detail =
                        c"Input pixel value out of range for encoder bit depth".as_ptr();
                    return AOM_CODEC_INVALID_PARAM;
                }
            }
        }
    }
    AOM_CODEC_OK
}

// SAFETY: caller guarantees `oxcf`, `cfg`, and `extra_cfg` are valid non-aliasing
// pointers.
unsafe extern "C-unwind" fn set_encoder_config(
    oxcf: *mut AV1EncoderConfig,
    cfg: *const aom_codec_enc_cfg_t,
    extra_cfg: *mut av1_extracfg,
) {
    core::set_encoder_config_fields(&mut *oxcf, &*cfg, &mut *extra_cfg);
    (*oxcf).border_in_pixels = av1_get_enc_border_size(
        av1_is_resize_needed(oxcf),
        (*oxcf).kf_cfg.key_freq_max == 0,
        BLOCK_128X128,
    );
}

// SAFETY: caller guarantees `cfg` points to a readable `aom_codec_enc_cfg_t`.
pub unsafe extern "C-unwind" fn av1_get_encoder_config(
    cfg: *const aom_codec_enc_cfg_t,
) -> AV1EncoderConfig {
    let mut oxcf = core::zeroed_encoder_config();
    let mut extra_cfg = core::DEFAULT_EXTRA_CFG;
    set_encoder_config(&raw mut oxcf, cfg, &raw mut extra_cfg);
    oxcf
}

/// Applies `av1_change_config` inside a `jump::scope` error trap for one
/// compressor instance, copying any error detail to `ctx->base.err_detail`.
// SAFETY: caller guarantees `ctx` and `cpi` are live initialized encoder
// structures and `(*cpi).common.error` is valid and non-null.
unsafe fn change_config_with_trap(
    ctx: *mut aom_codec_alg_priv,
    cpi: *mut AV1_COMP,
    is_sb_size_changed: bool,
) -> aom_codec_err_t {
    let err_info = (*cpi).common.error;
    match crate::jump::scope((&raw mut (*err_info).jmp).cast(), || {
        (*err_info).setjmp = 1;
        av1_change_config(cpi, &raw mut (*ctx).oxcf, is_sb_size_changed);
        (*(*cpi).common.error).setjmp = 0;
    }) {
        Some(()) => AOM_CODEC_OK,
        None => {
            (*err_info).setjmp = 0;
            (*ctx).base.err_detail = if (*err_info).has_detail != 0 {
                (&raw const (*err_info).detail).cast::<c_char>()
            } else {
                ::core::ptr::null()
            };
            (*err_info).error_code
        }
    }
}

/// Applies `av1_change_config_seq` and `av1_change_config` across all parallel
/// compressors and the optional LAP compressor.
// SAFETY: caller guarantees `ctx` and `(*ctx).ppi` are initialized with
// `num_fp_contexts` live `parallel_cpi` entries and an optional `cpi_lap`.
unsafe fn apply_config_to_compressors(ctx: *mut aom_codec_alg_priv) -> aom_codec_err_t {
    let mut is_sb_size_changed = false;
    av1_change_config_seq(
        (*ctx).ppi,
        &raw mut (*ctx).oxcf,
        &raw mut is_sb_size_changed,
    );
    let num_fp = (*(*ctx).ppi).num_fp_contexts;
    for i in 0..num_fp {
        let cpi = (*(*ctx).ppi).parallel_cpi[i as usize];
        let err = change_config_with_trap(ctx, cpi, is_sb_size_changed);
        if err != AOM_CODEC_OK {
            return err;
        }
    }
    let cpi_lap = (*(*ctx).ppi).cpi_lap;
    if !cpi_lap.is_null() {
        let err = change_config_with_trap(ctx, cpi_lap, is_sb_size_changed);
        if err != AOM_CODEC_OK {
            return err;
        }
    }
    AOM_CODEC_OK
}

// SAFETY: caller guarantees `ctx` is an initialized `aom_codec_alg_priv`
// pointer and `cfg` points to a readable `aom_codec_enc_cfg_t`.
unsafe extern "C-unwind" fn encoder_set_config(
    ctx: *mut aom_codec_alg_priv_t,
    cfg: *const aom_codec_enc_cfg_t,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let cpi = (*(*ctx).ppi).cpi;
    let last_w = (*cpi).last_coded_width;
    let last_h = (*cpi).last_coded_height;
    let valid_ref = if last_w != 0 && last_h != 0 {
        valid_ref_frame_size(last_w, last_h, (*cfg).g_w as i32, (*cfg).g_h as i32) != 0
    } else {
        true
    };
    let mut force_key = match core::validate_encoder_set_config_change(
        &(*ctx).cfg,
        &*cfg,
        (*ctx).monochrome_on_init,
        (*ctx).num_lap_buffers,
        (*cpi).svc.number_spatial_layers,
        last_w,
        last_h,
        valid_ref,
    ) {
        Ok(fk) => fk,
        Err(msg) => {
            (*ctx).base.err_detail = msg.as_ptr();
            return AOM_CODEC_INVALID_PARAM;
        }
    };
    let res = validate_config(ctx, cfg, &raw const (*ctx).extra_cfg);
    if res == AOM_CODEC_OK {
        (*ctx).cfg = *cfg;
        set_encoder_config(
            &raw mut (*ctx).oxcf,
            &raw const (*ctx).cfg,
            &raw mut (*ctx).extra_cfg,
        );
        force_key |= (*(*ctx).ppi).seq_params.profile as i32 != (*ctx).oxcf.profile as i32;
        let apply_res = apply_config_to_compressors(ctx);
        if apply_res != AOM_CODEC_OK {
            return apply_res;
        }
    }
    if force_key {
        (*ctx).next_frame_flags |= AOM_EFLAG_FORCE_KF as aom_enc_frame_flags_t;
    }
    res
}

// SAFETY: caller guarantees `ctx` is an initialized `aom_codec_alg_priv`.
unsafe extern "C-unwind" fn encoder_get_global_headers(
    ctx: *mut aom_codec_alg_priv_t,
) -> *mut aom_fixed_buf_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    av1_get_global_headers((*ctx).ppi)
}

// SAFETY: caller guarantees `ctx` is an initialized `aom_codec_alg_priv` and
// `args` contains a `*mut i32` (null or writable).
unsafe extern "C-unwind" fn ctrl_get_quantizer(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: ::core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let arg = args.next_arg::<*mut i32>();
    if arg.is_null() {
        return AOM_CODEC_INVALID_PARAM;
    }
    arg.write(av1_get_quantizer((*(*ctx).ppi).cpi));
    AOM_CODEC_OK
}

// SAFETY: caller guarantees `ctx` is an initialized `aom_codec_alg_priv` and
// `args` contains a `*mut i32` (null or writable).
unsafe extern "C-unwind" fn ctrl_get_quantizer64(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: ::core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let arg = args.next_arg::<*mut i32>();
    if arg.is_null() {
        return AOM_CODEC_INVALID_PARAM;
    }
    arg.write(av1_qindex_to_quantizer(av1_get_quantizer(
        (*(*ctx).ppi).cpi,
    )));
    AOM_CODEC_OK
}

// SAFETY: caller guarantees `ctx` is an initialized `aom_codec_alg_priv` and
// `args` contains a `*mut i32` (null or writable).
unsafe extern "C-unwind" fn ctrl_get_loopfilter_level(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: ::core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let arg = args.next_arg::<*mut i32>();
    if arg.is_null() {
        return AOM_CODEC_INVALID_PARAM;
    }
    arg.write((*(*(*ctx).ppi).cpi).common.lf.filter_level[0]);
    AOM_CODEC_OK
}

// SAFETY: caller guarantees `ctx` is an initialized `aom_codec_alg_priv` and
// `args` contains a `*mut i32` (null or writable).
unsafe extern "C-unwind" fn ctrl_get_baseline_gf_interval(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: ::core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let arg = args.next_arg::<*mut i32>();
    if arg.is_null() {
        return AOM_CODEC_INVALID_PARAM;
    }
    arg.write((*(*ctx).ppi).p_rc.baseline_gf_interval);
    AOM_CODEC_OK
}

// SAFETY: caller guarantees `ctx` is an initialized `aom_codec_alg_priv`.
unsafe extern "C-unwind" fn update_encoder_cfg(ctx: *mut aom_codec_alg_priv) -> aom_codec_err_t {
    if (*(*(*ctx).ppi).cpi).svc.number_spatial_layers > 1 {
        (*ctx).extra_cfg.noise_sensitivity = 0;
    }
    set_encoder_config(
        &raw mut (*ctx).oxcf,
        &raw const (*ctx).cfg,
        &raw mut (*ctx).extra_cfg,
    );
    av1_check_fpmt_config((*ctx).ppi, &raw mut (*ctx).oxcf);
    apply_config_to_compressors(ctx)
}

// SAFETY: caller guarantees `ctx` is an initialized `aom_codec_alg_priv` and
// `extra_cfg` points to a readable `av1_extracfg`.
unsafe extern "C-unwind" fn update_extra_cfg(
    ctx: *mut aom_codec_alg_priv,
    extra_cfg: *const av1_extracfg,
) -> aom_codec_err_t {
    let res = validate_config(ctx, &raw const (*ctx).cfg, extra_cfg);
    if res == AOM_CODEC_OK {
        (*ctx).extra_cfg = *extra_cfg;
        return update_encoder_cfg(ctx);
    }
    res
}

// SAFETY: caller guarantees `ctx` is an initialized `aom_codec_alg_priv` and
// `args` contains a `*mut aom_gop_info_t` (null or valid for writes).
unsafe extern "C-unwind" fn ctrl_get_gop_info(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: ::core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let gop_info = args.next_arg::<*mut aom_gop_info_t>();
    if gop_info.is_null() {
        return AOM_CODEC_INVALID_PARAM;
    }
    core::copy_gop_info(&mut *gop_info, &(*(*ctx).ppi).gf_group);
    AOM_CODEC_OK
}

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

// SAFETY: `ctx` is an initialized `aom_codec_alg_priv` and `args` supplies a `u32`.
unsafe extern "C-unwind" fn ctrl_set_row_mt(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: ::core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let row_mt = args.next_arg::<u32>();
    if row_mt == (*ctx).extra_cfg.row_mt {
        return AOM_CODEC_OK;
    }
    let mut extra_cfg = (*ctx).extra_cfg;
    extra_cfg.row_mt = row_mt;
    update_extra_cfg(ctx, &raw const extra_cfg)
}

// SAFETY: `ctx` is an initialized `aom_codec_alg_priv` and `args` supplies a `u32`.
unsafe extern "C-unwind" fn ctrl_set_tile_columns(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: ::core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    if (*ctx).extra_cfg.auto_tiles != 0 {
        (*ctx).base.err_detail =
            c"AUTO_TILES is set so AV1E_SET_TILE_COLUMNS should not be called.".as_ptr();
        return AOM_CODEC_INVALID_PARAM;
    }
    let mut extra_cfg = (*ctx).extra_cfg;
    let tile_columns = args.next_arg::<u32>();
    if tile_columns == extra_cfg.tile_columns {
        return AOM_CODEC_OK;
    }
    extra_cfg.tile_columns = tile_columns;
    update_extra_cfg(ctx, &raw const extra_cfg)
}

// SAFETY: `ctx` is an initialized `aom_codec_alg_priv` and `args` supplies a `u32`.
unsafe extern "C-unwind" fn ctrl_set_tile_rows(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: ::core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    if (*ctx).extra_cfg.auto_tiles != 0 {
        (*ctx).base.err_detail =
            c"AUTO_TILES is set so AV1E_SET_TILE_ROWS should not be called.".as_ptr();
        return AOM_CODEC_INVALID_PARAM;
    }
    let mut extra_cfg = (*ctx).extra_cfg;
    let tile_rows = args.next_arg::<u32>();
    if tile_rows == extra_cfg.tile_rows {
        return AOM_CODEC_OK;
    }
    extra_cfg.tile_rows = tile_rows;
    update_extra_cfg(ctx, &raw const extra_cfg)
}

// SAFETY: `ctx` is an initialized `aom_codec_alg_priv` and `args` supplies an `i32`.
unsafe extern "C-unwind" fn ctrl_set_tuning(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: ::core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg = (*ctx).extra_cfg;
    extra_cfg.tuning = args.next_arg::<i32>() as aom_tune_metric;
    core::handle_tuning(&mut extra_cfg);
    update_extra_cfg(ctx, &raw const extra_cfg)
}

// SAFETY: `ctx` is an initialized `aom_codec_alg_priv` and `args` supplies a `u32`.
unsafe extern "C-unwind" fn ctrl_set_aq_mode(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: ::core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg = (*ctx).extra_cfg;
    extra_cfg.aq_mode = args.next_arg::<u32>() as AQ_MODE;
    if (*(*(*ctx).ppi).cpi).rc.use_external_qp_one_pass != 0 {
        extra_cfg.aq_mode = 0 as AQ_MODE;
    }
    update_extra_cfg(ctx, &raw const extra_cfg)
}

// SAFETY: `ctx` is an initialized `aom_codec_alg_priv` and `args` supplies a
// `*const c_char` (null or valid NUL-terminated string).
unsafe extern "C-unwind" fn ctrl_set_vmaf_model_path(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: ::core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let str_ptr = args.next_arg::<*const c_char>();
    set_string_extra_cfg(
        ctx,
        str_ptr,
        core::DEFAULT_EXTRA_CFG.vmaf_model_path,
        false,
        |c| c.vmaf_model_path,
        |c, p| c.vmaf_model_path = p,
        update_extra_cfg,
    )
}

// SAFETY: `ctx` is an initialized `aom_codec_alg_priv` and `args` supplies a
// `*const c_char` (null or valid NUL-terminated string).
unsafe extern "C-unwind" fn ctrl_set_partition_info_path(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: ::core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let str_ptr = args.next_arg::<*const c_char>();
    set_string_extra_cfg(
        ctx,
        str_ptr,
        core::DEFAULT_EXTRA_CFG.partition_info_path,
        false,
        |c| c.partition_info_path,
        |c, p| c.partition_info_path = p,
        update_extra_cfg,
    )
}

// SAFETY: `ctx` is an initialized `aom_codec_alg_priv` and `args` supplies a
// `*const c_char` (null or valid NUL-terminated string).
unsafe extern "C-unwind" fn ctrl_set_rate_distribution_info(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: ::core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let str_ptr = args.next_arg::<*const c_char>();
    set_string_extra_cfg(
        ctx,
        str_ptr,
        core::DEFAULT_EXTRA_CFG.rate_distribution_info,
        false,
        |c| c.rate_distribution_info,
        |c, p| c.rate_distribution_info = p,
        update_extra_cfg,
    )
}

// SAFETY: `ctx` is an initialized `aom_codec_alg_priv` and `args` supplies a
// `*const c_char` (null to clear, or valid NUL-terminated string).
unsafe extern "C-unwind" fn ctrl_set_film_grain_table(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: ::core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let str_ptr = args.next_arg::<*const c_char>();
    set_string_extra_cfg(
        ctx,
        str_ptr,
        core::DEFAULT_EXTRA_CFG.film_grain_table_filename,
        true,
        |c| c.film_grain_table_filename,
        |c, p| c.film_grain_table_filename = p,
        update_extra_cfg,
    )
}

// SAFETY: `ctx` is an initialized `aom_codec_alg_priv` and `args` supplies an `i32`.
unsafe extern "C-unwind" fn ctrl_set_denoise_noise_level(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: ::core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg = (*ctx).extra_cfg;
    extra_cfg.noise_level = args.next_arg::<i32>() as f32 / 10.0f32;
    update_extra_cfg(ctx, &raw const extra_cfg)
}

extern "C-unwind" fn ctrl_enable_fpmt_unit_test(
    _ctx: *mut aom_codec_alg_priv_t,
    _args: ::core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    AOM_CODEC_INCAPABLE
}

// SAFETY: `ctx` is an initialized `aom_codec_alg_priv` and `args` supplies an `i32`.
unsafe extern "C-unwind" fn ctrl_set_target_seq_level_idx(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: ::core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg = (*ctx).extra_cfg;
    let val = args.next_arg::<i32>();
    match core::parse_target_seq_level_idx(val) {
        Ok((op_idx, level)) => {
            extra_cfg.target_seq_level_idx[op_idx] = level;
            update_extra_cfg(ctx, &raw const extra_cfg)
        }
        Err(op_idx) => {
            core::format_invalid_op_idx(&mut (*(*ctx).ppi).error.detail, op_idx);
            (*ctx).base.err_detail = (&raw const (*(*ctx).ppi).error.detail).cast::<c_char>();
            AOM_CODEC_INVALID_PARAM
        }
    }
}

// SAFETY: `ctx` is an initialized `aom_codec_alg_priv` and `args` supplies a `u32`.
unsafe extern "C-unwind" fn ctrl_set_skip_postproc_filtering(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: ::core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    if (*ctx).cfg.g_usage != AOM_USAGE_ALL_INTRA {
        return AOM_CODEC_INCAPABLE;
    }
    let mut extra_cfg = (*ctx).extra_cfg;
    extra_cfg.skip_postproc_filtering = args.next_arg::<u32>();
    update_extra_cfg(ctx, &raw const extra_cfg)
}

// SAFETY: `ctx` is an initialized `aom_codec_alg_priv` and `args` supplies an `i32`.
unsafe extern "C-unwind" fn ctrl_set_rtc_external_rc(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: ::core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    (*(*(*ctx).ppi).cpi).rc.rtc_external_ratectrl = args.next_arg::<i32>();
    AOM_CODEC_OK
}

// SAFETY: `ctx` is an initialized `aom_codec_alg_priv` and `args` supplies an `i32`.
unsafe extern "C-unwind" fn ctrl_set_quantizer_one_pass(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: ::core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let qp = args.next_arg::<i32>();
    if !(0..=63).contains(&qp) {
        return AOM_CODEC_INVALID_PARAM;
    }
    let mut extra_cfg = (*ctx).extra_cfg;
    (*ctx).cfg.rc_max_quantizer = qp as u32;
    (*ctx).cfg.rc_min_quantizer = qp as u32;
    extra_cfg.aq_mode = 0 as AQ_MODE;
    (*(*(*ctx).ppi).cpi).rc.use_external_qp_one_pass = 1;
    update_extra_cfg(ctx, &raw const extra_cfg)
}

// SAFETY: `ctx` is an initialized `aom_codec_alg_priv` and `args` supplies a `u32`.
unsafe extern "C-unwind" fn ctrl_set_bitrate_one_pass_cbr(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: ::core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let ppi = (*ctx).ppi;
    let cpi = (*ppi).cpi;
    let oxcf = &raw mut (*cpi).oxcf;
    if is_one_pass_rt_params(cpi) == 0
        || (*oxcf).rc_cfg.mode != AOM_CBR
        || (*(*cpi).ppi).use_svc != 0
        || (*ppi).num_fp_contexts != 1
        || !(*ppi).cpi_lap.is_null()
    {
        return AOM_CODEC_INVALID_PARAM;
    }
    let new_bitrate = args.next_arg::<u32>() as i32;
    (*ctx).cfg.rc_target_bitrate = new_bitrate as u32;
    (*oxcf).rc_cfg.target_bandwidth = i64::from(new_bitrate * 1000);
    set_primary_rc_buffer_sizes(oxcf, ppi);
    av1_new_framerate(cpi, (*cpi).framerate);
    check_reset_rc_flag(cpi);
    AOM_CODEC_OK
}

// SAFETY: `ctx` is an initialized `aom_codec_alg_priv` and `args` supplies an `i32`.
unsafe extern "C-unwind" fn ctrl_set_max_consec_frame_drop_cbr(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: ::core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let cpi = (*(*ctx).ppi).cpi;
    let max_consec_drop = args.next_arg::<i32>();
    if max_consec_drop < 0 {
        return AOM_CODEC_INVALID_PARAM;
    }
    (*cpi).rc.max_consec_drop = max_consec_drop;
    (*cpi).rc.drop_count_consec = 0;
    AOM_CODEC_OK
}

// SAFETY: `ctx` is an initialized `aom_codec_alg_priv` and `args` supplies an `i32`.
unsafe extern "C-unwind" fn ctrl_set_max_consec_frame_drop_ms_cbr(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: ::core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let cpi = (*(*ctx).ppi).cpi;
    let max_consec_drop_ms = args.next_arg::<i32>();
    if max_consec_drop_ms < 0 {
        return AOM_CODEC_INVALID_PARAM;
    }
    (*ctx).oxcf.rc_cfg.max_consec_drop_ms = max_consec_drop_ms;
    (*cpi).rc.drop_count_consec = 0;
    AOM_CODEC_OK
}

// SAFETY: `ctx` is an initialized `aom_codec_alg_priv` and `args` supplies a `u32`.
unsafe extern "C-unwind" fn ctrl_set_svc_frame_drop_mode(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: ::core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let cpi = (*(*ctx).ppi).cpi;
    let mode = args.next_arg::<u32>() as AOM_SVC_FRAME_DROP_MODE;
    (*cpi).svc.framedrop_mode = mode;
    if mode != AOM_LAYER_DROP && mode != AOM_FULL_SUPERFRAME_DROP {
        AOM_CODEC_INVALID_PARAM
    } else {
        AOM_CODEC_OK
    }
}

// SAFETY: `ctx` is an initialized `aom_codec_alg_priv` and `args` supplies a `u32`.
unsafe extern "C-unwind" fn ctrl_set_auto_tiles(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: ::core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let auto_tiles = args.next_arg::<u32>();
    if auto_tiles == (*ctx).extra_cfg.auto_tiles {
        return AOM_CODEC_OK;
    }
    let mut extra_cfg = (*ctx).extra_cfg;
    extra_cfg.auto_tiles = auto_tiles;
    update_extra_cfg(ctx, &raw const extra_cfg)
}

// SAFETY: `ctx` is an initialized `aom_codec_alg_priv` and `args` supplies an `i32`.
unsafe extern "C-unwind" fn ctrl_set_postencode_drop_rtc(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: ::core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let cpi = (*(*ctx).ppi).cpi;
    let enable_postencode_drop = args.next_arg::<i32>();
    if !(0..=1).contains(&enable_postencode_drop) {
        return AOM_CODEC_INVALID_PARAM;
    }
    (*cpi).rc.postencode_drop = enable_postencode_drop;
    AOM_CODEC_OK
}

// SAFETY: caller guarantees `frame_stats_buffer` and `stats_buf_context` are
// valid writable pointers owned by the encoder context, and `destroy_stats_buffer`
// frees any partial allocations on `AOM_CODEC_MEM_ERROR`.
unsafe extern "C-unwind" fn create_stats_buffer(
    frame_stats_buffer: *mut *mut FIRSTPASS_STATS,
    stats_buf_context: *mut STATS_BUFFER_CTX,
    num_lap_buffers: i32,
) -> aom_codec_err_t {
    let size = core::get_stats_buf_size(num_lap_buffers, MAX_LAG_BUFFERS);
    *frame_stats_buffer = aom_calloc(size as usize, ::core::mem::size_of::<FIRSTPASS_STATS>())
        .cast::<FIRSTPASS_STATS>();
    if (*frame_stats_buffer).is_null() {
        return AOM_CODEC_MEM_ERROR;
    }
    (*stats_buf_context).stats_in_start = *frame_stats_buffer;
    (*stats_buf_context).stats_in_end = (*stats_buf_context).stats_in_start;
    (*stats_buf_context).stats_in_buf_end =
        (*stats_buf_context).stats_in_start.offset(size as isize);
    (*stats_buf_context).total_left_stats =
        aom_calloc(1, ::core::mem::size_of::<FIRSTPASS_STATS>()).cast::<FIRSTPASS_STATS>();
    if (*stats_buf_context).total_left_stats.is_null() {
        return AOM_CODEC_MEM_ERROR;
    }
    av1_twopass_zero_stats((*stats_buf_context).total_left_stats);
    (*stats_buf_context).total_stats =
        aom_calloc(1, ::core::mem::size_of::<FIRSTPASS_STATS>()).cast::<FIRSTPASS_STATS>();
    if (*stats_buf_context).total_stats.is_null() {
        return AOM_CODEC_MEM_ERROR;
    }
    av1_twopass_zero_stats((*stats_buf_context).total_stats);
    AOM_CODEC_OK
}

// SAFETY: caller guarantees `ppi`, `p_cpi`, `p_buffer_pool`, and `oxcf` are
// valid pointers; `*p_buffer_pool` is either null (allocated and initialized
// here with reverse rollback on failure) or an already-initialized pool.
pub unsafe extern "C-unwind" fn av1_create_context_and_bufferpool(
    ppi: *mut AV1_PRIMARY,
    p_cpi: *mut *mut AV1_COMP,
    p_buffer_pool: *mut *mut BufferPool,
    oxcf: *const AV1EncoderConfig,
    stage: COMPRESSOR_STAGE,
    lap_lag_in_frames: i32,
) -> aom_codec_err_t {
    let mut buffer_pool = *p_buffer_pool;
    if buffer_pool.is_null() {
        buffer_pool = aom_calloc(1, ::core::mem::size_of::<BufferPool>()).cast::<BufferPool>();
        if buffer_pool.is_null() {
            return AOM_CODEC_MEM_ERROR;
        }
        let num_frame_bufs = if (*oxcf).mode as i32 == ALLINTRA as i32 {
            FRAME_BUFFERS_ALLINTRA
        } else {
            REF_FRAMES + 1 + INTER_REFS_PER_FRAME
        } as u8;
        (*buffer_pool).num_frame_bufs = num_frame_bufs;
        (*buffer_pool).frame_bufs = aom_calloc(
            usize::from(num_frame_bufs),
            ::core::mem::size_of::<RefCntBuffer>(),
        )
        .cast::<RefCntBuffer>();
        if (*buffer_pool).frame_bufs.is_null() {
            (*buffer_pool).num_frame_bufs = 0;
            aom_free(buffer_pool.cast());
            return AOM_CODEC_MEM_ERROR;
        }
        if crate::platform::sync_op(crate::platform::SyncOp::MutexInit(
            &raw mut (*buffer_pool).pool_mutex,
            ::core::ptr::null::<pthread_mutexattr_t>(),
        )) != 0
        {
            aom_free((*buffer_pool).frame_bufs.cast());
            (*buffer_pool).frame_bufs = ::core::ptr::null_mut();
            (*buffer_pool).num_frame_bufs = 0;
            aom_free(buffer_pool.cast());
            return AOM_CODEC_MEM_ERROR;
        }
        *p_buffer_pool = buffer_pool;
    }
    *p_cpi = av1_create_compressor(ppi, oxcf, buffer_pool, stage, lap_lag_in_frames);
    if (*p_cpi).is_null() {
        AOM_CODEC_MEM_ERROR
    } else {
        AOM_CODEC_OK
    }
}

// SAFETY: `ctx` is an initialized `aom_codec_alg_priv` and `args` supplies a `u32`.
unsafe extern "C-unwind" fn ctrl_set_fp_mt(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: ::core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg = (*ctx).extra_cfg;
    extra_cfg.fp_mt = args.next_arg::<u32>();
    let result = update_extra_cfg(ctx, &raw const extra_cfg);
    let mut num_fp_contexts = 1;
    if (*(*ctx).ppi).num_fp_contexts == 1 {
        let ppi = (*ctx).ppi;
        num_fp_contexts = av1_compute_num_fp_contexts(ppi, &raw mut (*(*ppi).parallel_cpi[0]).oxcf);
        if num_fp_contexts > 1 {
            for i in 1..num_fp_contexts {
                let res = av1_create_context_and_bufferpool(
                    ppi,
                    &raw mut (*ppi).parallel_cpi[i as usize],
                    &raw mut (*ctx).buffer_pool,
                    &raw const (*ctx).oxcf,
                    ENCODE_STAGE as COMPRESSOR_STAGE,
                    -1,
                );
                if res != AOM_CODEC_OK {
                    return res;
                }
                (*(*ppi).parallel_cpi[i as usize]).twopass_frame.stats_in =
                    (*(*ppi).twopass.stats_buf_ctx).stats_in_start;
            }
        }
    }
    (*(*ctx).ppi).num_fp_contexts = num_fp_contexts;
    result
}

// SAFETY: caller guarantees `ctx` points to a valid `aom_codec_ctx_t` with a
// non-null `config.enc`; on failure, `aom_codec_destroy` cleans up `ctx->priv_0`.
unsafe extern "C-unwind" fn encoder_init(ctx: *mut aom_codec_ctx_t) -> aom_codec_err_t {
    if !(*ctx).priv_0.is_null() {
        return AOM_CODEC_OK;
    }
    let priv_0 =
        aom_calloc(1, ::core::mem::size_of::<aom_codec_alg_priv>()).cast::<aom_codec_alg_priv>();
    if priv_0.is_null() {
        return AOM_CODEC_MEM_ERROR;
    }
    (*ctx).priv_0 = priv_0.cast::<aom_codec_priv_t>();
    (*(*ctx).priv_0).init_flags = (*ctx).init_flags;
    c_assert!(
        !(*ctx).config.enc.is_null(),
        c"ctx->config.enc",
        c"upstream/aom/av1/av1_cx_iface.c",
        3085,
        c"encoder_init"
    );
    (*priv_0).cfg = *(*ctx).config.enc;
    (*ctx).config.enc = &raw const (*priv_0).cfg;
    (*priv_0).extra_cfg = core::DEFAULT_EXTRA_CFG;
    if (*priv_0).cfg.g_usage == AOM_USAGE_ALL_INTRA {
        core::apply_all_intra_defaults(&mut (*priv_0).extra_cfg);
    }
    av1_initialize_enc((*priv_0).cfg.g_usage, (*priv_0).cfg.rc_end_usage);
    let res = validate_config(
        priv_0,
        &raw const (*priv_0).cfg,
        &raw const (*priv_0).extra_cfg,
    );
    if res != AOM_CODEC_OK {
        return res;
    }
    (*priv_0).timestamp_ratio.den = (*priv_0).cfg.g_timebase.den;
    (*priv_0).timestamp_ratio.num =
        i64::from((*priv_0).cfg.g_timebase.num) * i64::from(TICKS_PER_SEC);
    core::reduce_ratio(&mut (*priv_0).timestamp_ratio);
    set_encoder_config(
        &raw mut (*priv_0).oxcf,
        &raw const (*priv_0).cfg,
        &raw mut (*priv_0).extra_cfg,
    );
    let (num_lap_buffers, lap_lag_in_frames) = core::compute_num_lap_buffers(
        (*priv_0).oxcf.pass,
        (*priv_0).cfg.g_lag_in_frames,
        (*priv_0).oxcf.kf_cfg.key_freq_max,
    );
    (*priv_0).num_lap_buffers = num_lap_buffers;
    (*priv_0).oxcf.use_highbitdepth =
        ((*ctx).init_flags & AOM_CODEC_USE_HIGHBITDEPTH as aom_codec_flags_t) != 0;
    (*priv_0).monochrome_on_init = (*priv_0).cfg.monochrome != 0;
    (*priv_0).ppi = av1_create_primary_compressor(
        (&raw mut (*priv_0).pkt_list).cast::<aom_codec_pkt_list>(),
        num_lap_buffers,
        &raw mut (*priv_0).oxcf,
    );
    if (*priv_0).ppi.is_null() {
        return AOM_CODEC_MEM_ERROR;
    }
    let res = create_stats_buffer(
        &raw mut (*priv_0).frame_stats_buffer,
        &raw mut (*priv_0).stats_buf_context,
        num_lap_buffers,
    );
    if res != AOM_CODEC_OK {
        return res;
    }
    c_assert!(
        48 >= 48,
        c"MAX_LAP_BUFFERS >= MAX_LAG_BUFFERS",
        c"upstream/aom/av1/av1_cx_iface.c",
        3160,
        c"encoder_init"
    );
    let size = core::get_stats_buf_size(num_lap_buffers, MAX_LAG_BUFFERS);
    for i in 0..size {
        (*(*priv_0).ppi).twopass.frame_stats_arr[i as usize] =
            (*priv_0).frame_stats_buffer.offset(i as isize);
    }
    (*(*priv_0).ppi).twopass.stats_buf_ctx = &raw mut (*priv_0).stats_buf_context;
    c_assert!(
        (*(*priv_0).ppi).num_fp_contexts >= 1,
        c"priv->ppi->num_fp_contexts >= 1",
        c"upstream/aom/av1/av1_cx_iface.c",
        3168,
        c"encoder_init"
    );
    let res = av1_create_context_and_bufferpool(
        (*priv_0).ppi,
        &raw mut (*(*priv_0).ppi).parallel_cpi[0],
        &raw mut (*priv_0).buffer_pool,
        &raw const (*priv_0).oxcf,
        ENCODE_STAGE as COMPRESSOR_STAGE,
        -1,
    );
    if res != AOM_CODEC_OK {
        (*priv_0).base.err_detail = c"av1_create_context_and_bufferpool() failed".as_ptr();
        return res;
    }
    (*(*(*priv_0).ppi).parallel_cpi[0]).twopass_frame.stats_in =
        (*(*(*priv_0).ppi).twopass.stats_buf_ctx).stats_in_start;
    (*(*priv_0).ppi).cpi = (*(*priv_0).ppi).parallel_cpi[0];
    if num_lap_buffers != 0 {
        return av1_create_context_and_bufferpool(
            (*priv_0).ppi,
            &raw mut (*(*priv_0).ppi).cpi_lap,
            &raw mut (*priv_0).buffer_pool_lap,
            &raw const (*priv_0).oxcf,
            LAP_STAGE as COMPRESSOR_STAGE,
            clamp(lap_lag_in_frames, 0, MAX_LAG_BUFFERS),
        );
    }
    AOM_CODEC_OK
}

// SAFETY: caller guarantees `cpi` is null or exclusively owned and
// `*p_buffer_pool` is null or an initialized `BufferPool` exclusively owned for
// teardown.
pub unsafe extern "C-unwind" fn av1_destroy_context_and_bufferpool(
    cpi: *mut AV1_COMP,
    p_buffer_pool: *mut *mut BufferPool,
) {
    av1_remove_compressor(cpi);
    if !(*p_buffer_pool).is_null() {
        av1_free_ref_frame_buffers(*p_buffer_pool);
        crate::platform::sync_op(crate::platform::SyncOp::MutexDestroy(
            &raw mut (**p_buffer_pool).pool_mutex,
        ));
        aom_free((*p_buffer_pool).cast());
        *p_buffer_pool = ::core::ptr::null_mut();
    }
}

// SAFETY: caller guarantees `stats_buf_context` is valid and its owned stats
// pointers plus `frame_stats_buffer` are null or allocated by `aom_calloc`.
unsafe extern "C-unwind" fn destroy_stats_buffer(
    stats_buf_context: *mut STATS_BUFFER_CTX,
    frame_stats_buffer: *mut FIRSTPASS_STATS,
) {
    aom_free((*stats_buf_context).total_left_stats.cast());
    aom_free((*stats_buf_context).total_stats.cast());
    aom_free(frame_stats_buffer.cast());
}

// SAFETY: caller guarantees `*ptr` is null, equal to `default_str`, or a
// buffer allocated by `aom_malloc` and exclusively owned by `extra_cfg`.
unsafe extern "C-unwind" fn check_and_free_string(
    default_str: *const c_char,
    ptr: *mut *const c_char,
) {
    if *ptr == default_str {
        return;
    }
    aom_free((*ptr) as *mut c_void);
    *ptr = ::core::ptr::null();
}

// SAFETY: caller guarantees `extra_cfg` points to an exclusively owned
// `av1_extracfg` being torn down.
unsafe extern "C-unwind" fn destroy_extra_config(extra_cfg: *mut av1_extracfg) {
    check_and_free_string(
        core::DEFAULT_EXTRA_CFG.vmaf_model_path,
        &raw mut (*extra_cfg).vmaf_model_path,
    );
    check_and_free_string(
        core::DEFAULT_EXTRA_CFG.two_pass_output,
        &raw mut (*extra_cfg).two_pass_output,
    );
    check_and_free_string(
        core::DEFAULT_EXTRA_CFG.second_pass_log,
        &raw mut (*extra_cfg).second_pass_log,
    );
    check_and_free_string(
        core::DEFAULT_EXTRA_CFG.partition_info_path,
        &raw mut (*extra_cfg).partition_info_path,
    );
    check_and_free_string(
        core::DEFAULT_EXTRA_CFG.rate_distribution_info,
        &raw mut (*extra_cfg).rate_distribution_info,
    );
    check_and_free_string(
        core::DEFAULT_EXTRA_CFG.film_grain_table_filename,
        &raw mut (*extra_cfg).film_grain_table_filename,
    );
}

// SAFETY: caller guarantees `ctx` is an exclusively owned `aom_codec_alg_priv`
// allocated by `encoder_init`.
unsafe extern "C-unwind" fn encoder_destroy(ctx: *mut aom_codec_alg_priv_t) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    free((*ctx).cx_data.cast());
    destroy_extra_config(&raw mut (*ctx).extra_cfg);
    if !(*ctx).ppi.is_null() {
        let ppi = (*ctx).ppi;
        for i in 0..(MAX_PARALLEL_FRAMES - 1) as usize {
            if !(*ppi).parallel_frames_data[i].cx_data.is_null() {
                free((*ppi).parallel_frames_data[i].cx_data.cast());
            }
        }
        for i in 0..(MAX_PARALLEL_FRAMES as usize) {
            av1_destroy_context_and_bufferpool((*ppi).parallel_cpi[i], &raw mut (*ctx).buffer_pool);
        }
        (*ppi).cpi = ::core::ptr::null_mut();
        if !(*ppi).cpi_lap.is_null() {
            av1_destroy_context_and_bufferpool((*ppi).cpi_lap, &raw mut (*ctx).buffer_pool_lap);
        }
        av1_remove_primary_compressor(ppi);
    }
    destroy_stats_buffer(&raw mut (*ctx).stats_buf_context, (*ctx).frame_stats_buffer);
    aom_free(ctx.cast());
    AOM_CODEC_OK
}

// SAFETY: caller guarantees `cpi` is a valid initialized `AV1_COMP`.
#[inline]
unsafe extern "C-unwind" fn get_src_border_in_pixels(
    cpi: *mut AV1_COMP,
    sb_size: BLOCK_SIZE,
) -> i32 {
    let resize_needed = av1_is_resize_needed(&raw mut (*cpi).oxcf);
    core::compute_src_border_in_pixels(
        (*cpi).oxcf.mode,
        resize_needed,
        (*cpi).oxcf.border_in_pixels,
        (*cpi).oxcf.frm_dim_cfg.width,
        (*cpi).oxcf.frm_dim_cfg.height,
        sb_size,
    )
}

/// Ensures `ctx.cx_data` and all parallel frame compressed-data buffers are at
/// least `data_sz` bytes, preserving clean failure (`AOM_CODEC_MEM_ERROR`) if
/// allocation fails.
// SAFETY: caller guarantees `ctx` and `ppi` are initialized encoder contexts.
unsafe fn ensure_cx_data_buffers(
    ctx: *mut aom_codec_alg_priv,
    ppi: *mut AV1_PRIMARY,
    data_sz: usize,
) -> aom_codec_err_t {
    if (*ctx).cx_data.is_null() || (*ctx).cx_data_sz < data_sz {
        (*ctx).cx_data_sz = data_sz;
        free((*ctx).cx_data.cast());
        (*ctx).cx_data = malloc((*ctx).cx_data_sz).cast::<u8>();
        if (*ctx).cx_data.is_null() {
            (*ctx).cx_data_sz = 0;
            return AOM_CODEC_MEM_ERROR;
        }
    }
    for i in 0..((*ppi).num_fp_contexts - 1).max(0) as usize {
        let slot = &raw mut (*ppi).parallel_frames_data[i];
        if (*slot).cx_data.is_null() || (*slot).cx_data_sz < data_sz {
            (*slot).cx_data_sz = data_sz;
            free((*slot).cx_data.cast());
            (*slot).frame_size = 0;
            (*slot).cx_data = malloc((*slot).cx_data_sz).cast::<u8>();
            if (*slot).cx_data.is_null() {
                (*slot).cx_data_sz = 0;
                return AOM_CODEC_MEM_ERROR;
            }
        }
    }
    AOM_CODEC_OK
}

// SAFETY: caller guarantees `ctx` is an initialized `aom_codec_alg_priv` and
// `img` is either null (flush) or a valid readable `aom_image_t` whose active
// plane rows are initialized for the duration of the call.
unsafe extern "C-unwind" fn encoder_encode(
    ctx: *mut aom_codec_alg_priv_t,
    img: *const aom_image_t,
    pts: aom_codec_pts_t,
    duration: c_ulong,
    enc_flags: aom_enc_frame_flags_t,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let ppi = (*ctx).ppi;
    let mut cpi_data = core::zeroed_comp_data(&raw const (*ctx).timestamp_ratio, img.is_null());
    let cpi_lap = (*ppi).cpi_lap;
    if (*ppi).cpi.is_null() {
        return AOM_CODEC_INVALID_PARAM;
    }
    (*(*ppi).cpi).last_coded_width = (*(*ppi).cpi).oxcf.frm_dim_cfg.width;
    (*(*ppi).cpi).last_coded_height = (*(*ppi).cpi).oxcf.frm_dim_cfg.height;
    if (*ppi).lap_enabled != 0 && cpi_lap.is_null() && (*(*ppi).cpi).oxcf.pass == AOM_RC_ONE_PASS {
        return AOM_CODEC_INVALID_PARAM;
    }

    let mut res = AOM_CODEC_OK;
    if !img.is_null() {
        res = validate_img(ctx, img);
        if res == AOM_CODEC_OK {
            let bps = core::get_image_bps((*img).fmt);
            let Some(data_sz) = core::compute_cx_data_size(
                (*ctx).cfg.g_w,
                (*ctx).cfg.g_h,
                bps,
                (*(*ppi).cpi).oxcf.kf_cfg.key_freq_max,
                (*(*ppi).cpi).oxcf.kf_cfg.fwd_kf_enabled,
            ) else {
                return AOM_CODEC_MEM_ERROR;
            };
            let alloc_res = ensure_cx_data_buffers(ctx, ppi, data_sz);
            if alloc_res != AOM_CODEC_OK {
                return alloc_res;
            }
        }
    }

    (*ctx).pkt_list.alloc.head.cnt = 0;
    (*ctx).pkt_list.alloc.head.max = 256;
    let mut flags = enc_flags;

    match crate::jump::scope((&raw mut (*ppi).error.jmp).cast(), || {
        (*ppi).error.setjmp = 1;
        if (*ppi).use_svc != 0 && (*(*ppi).cpi).svc.use_flexible_mode == 0 && flags == 0 {
            av1_set_svc_fixed_mode((*ppi).cpi);
        }
        av1_apply_encoding_flags((*ppi).cpi, flags);
        if !cpi_lap.is_null() {
            av1_apply_encoding_flags(cpi_lap, flags);
        }
        if (is_stat_generation_stage((*ppi).cpi) != 0 || is_one_pass_rt_params((*ppi).cpi) != 0)
            && (*ctx).cfg.kf_mode == AOM_KF_AUTO
            && (*ctx).cfg.kf_min_dist == (*ctx).cfg.kf_max_dist
            && (*(*ppi).cpi).common.spatial_layer_id == 0
        {
            (*ctx).fixed_kf_cntr = (*ctx).fixed_kf_cntr.wrapping_add(1);
            if (*ctx).fixed_kf_cntr > (*ctx).cfg.kf_min_dist {
                flags |= AOM_EFLAG_FORCE_KF as aom_enc_frame_flags_t;
                (*ctx).fixed_kf_cntr = 1;
            }
        }

        if res == AOM_CODEC_OK {
            let mut cpi = (*ppi).cpi;
            if flags & AOM_EFLAG_CALCULATE_PSNR as aom_enc_frame_flags_t != 0
                && (*ctx).cfg.g_lag_in_frames != 0
            {
                aom_internal_error_static(
                    &raw mut (*ppi).error,
                    AOM_CODEC_INCAPABLE,
                    Some(b"Cannot calculate per-frame PSNR when g_lag_in_frames is nonzero"),
                );
            }
            if flags & AOM_EFLAG_FREEZE_INTERNAL_STATE as aom_enc_frame_flags_t != 0
                && (*ctx).cfg.g_lag_in_frames != 0
            {
                aom_internal_error_static(
                    &raw mut (*ppi).error,
                    AOM_CODEC_INCAPABLE,
                    Some(b"Cannot freeze internal state when g_lag_in_frames is nonzero"),
                );
            }
            (*ppi).b_calculate_psnr = i32::from(
                (*ctx).base.init_flags & AOM_CODEC_USE_PSNR as aom_codec_flags_t != 0
                    || flags & AOM_EFLAG_CALCULATE_PSNR as aom_enc_frame_flags_t != 0,
            );
            (*ppi).b_freeze_internal_state =
                i32::from(flags & AOM_EFLAG_FREEZE_INTERNAL_STATE as aom_enc_frame_flags_t != 0);

            if !img.is_null() {
                let (src_time_stamp, src_end_time_stamp) = match core::compute_frame_timestamps(
                    pts,
                    &mut (*ctx).pts_offset,
                    &mut (*ctx).pts_offset_initialized,
                    duration as u64,
                    &(*ctx).timestamp_ratio,
                ) {
                    Ok(ts) => ts,
                    Err(msg) => {
                        aom_internal_error_static(
                            &raw mut (*ppi).error,
                            AOM_CODEC_INVALID_PARAM,
                            Some(msg),
                        );
                        unreachable!()
                    }
                };

                let mut sd = core::zeroed_yv12_buffer_config();
                res = image2yuvconfig(img, &raw mut sd);
                if (*ctx).cfg.monochrome != 0 {
                    sd.c2rust_unnamed_4.c2rust_unnamed.v_buffer = ::core::ptr::null_mut();
                    sd.c2rust_unnamed_4.c2rust_unnamed.u_buffer = ::core::ptr::null_mut();
                    sd.c2rust_unnamed_3.c2rust_unnamed.uv_stride = 0;
                    sd.monochrome = 1;
                }
                let use_highbitdepth = i32::from(sd.flags & YV12_FLAG_HIGHBITDEPTH != 0);
                let subsampling_x = sd.subsampling_x;
                let subsampling_y = sd.subsampling_y;

                if (*ppi).lookahead.is_null() {
                    let lag_in_frames = if !cpi_lap.is_null() {
                        (*cpi_lap).oxcf.gf_cfg.lag_in_frames
                    } else {
                        (*cpi).oxcf.gf_cfg.lag_in_frames
                    };
                    let oxcf = &raw mut (*cpi).oxcf;
                    let sb_size = av1_select_sb_size(
                        oxcf,
                        (*oxcf).frm_dim_cfg.width,
                        (*oxcf).frm_dim_cfg.height,
                        (*ppi).number_spatial_layers as i32,
                    );
                    (*oxcf).border_in_pixels = av1_get_enc_border_size(
                        av1_is_resize_needed(oxcf),
                        (*oxcf).kf_cfg.key_freq_max == 0,
                        sb_size,
                    );
                    for i in 0..(*ppi).num_fp_contexts as usize {
                        (*(*ppi).parallel_cpi[i]).oxcf.border_in_pixels = (*oxcf).border_in_pixels;
                    }
                    let src_border_in_pixels = get_src_border_in_pixels(cpi, sb_size);
                    (*ppi).lookahead = av1_lookahead_init(
                        (*cpi).oxcf.frm_dim_cfg.width,
                        (*cpi).oxcf.frm_dim_cfg.height,
                        subsampling_x,
                        subsampling_y,
                        use_highbitdepth,
                        lag_in_frames,
                        src_border_in_pixels,
                        (*cpi).common.features.byte_alignment,
                        (*ctx).num_lap_buffers,
                        (*cpi).oxcf.kf_cfg.key_freq_max == 0,
                        (*cpi).alloc_pyramid,
                    );
                }
                if (*ppi).lookahead.is_null() {
                    aom_internal_error_static(
                        &raw mut (*ppi).error,
                        AOM_CODEC_MEM_ERROR,
                        Some(b"Failed to allocate lag buffers"),
                    );
                }
                for i in 0..(*ppi).num_fp_contexts as usize {
                    let err = av1_check_initial_width(
                        (*ppi).parallel_cpi[i],
                        use_highbitdepth,
                        subsampling_x,
                        subsampling_y,
                    );
                    if err != AOM_CODEC_OK {
                        aom_internal_error_static(
                            &raw mut (*ppi).error,
                            err,
                            Some(b"av1_check_initial_width() failed"),
                        );
                    }
                }
                if !cpi_lap.is_null() {
                    let err = av1_check_initial_width(
                        cpi_lap,
                        use_highbitdepth,
                        subsampling_x,
                        subsampling_y,
                    );
                    if err != AOM_CODEC_OK {
                        aom_internal_error_static(
                            &raw mut (*ppi).error,
                            err,
                            Some(b"av1_check_initial_width() failed"),
                        );
                    }
                }
                if av1_receive_raw_frame(
                    cpi,
                    flags | (*ctx).next_frame_flags,
                    &raw mut sd,
                    src_time_stamp,
                    src_end_time_stamp,
                ) != 0
                {
                    res = update_error_state(ctx, (*cpi).common.error);
                }
                (*ctx).next_frame_flags = 0;
            }

            cpi_data.cx_data = (*ctx).cx_data;
            cpi_data.cx_data_sz = (*ctx).cx_data_sz;
            if (*ctx).pending_cx_data_sz != 0 {
                cpi_data.cx_data = cpi_data.cx_data.add((*ctx).pending_cx_data_sz);
                cpi_data.cx_data_sz = cpi_data.cx_data_sz.wrapping_sub((*ctx).pending_cx_data_sz);
                if cpi_data.cx_data_sz < (*ctx).cx_data_sz / 2 {
                    aom_internal_error_static(
                        &raw mut (*ppi).error,
                        AOM_CODEC_ERROR,
                        Some(b"Compressed data buffer too small"),
                    );
                }
            }

            let mut is_frame_visible = 0;
            let mut has_no_show_keyframe = 0;
            let num_workers = if (*cpi).oxcf.pass == AOM_RC_FIRST_PASS {
                (*ppi).p_mt_info.num_mod_workers[MOD_FP as usize] =
                    av1_fp_compute_num_enc_workers(cpi);
                (*ppi).p_mt_info.num_mod_workers[MOD_FP as usize]
            } else {
                av1_compute_num_workers_for_mt(cpi);
                av1_get_max_num_workers(cpi)
            };

            if num_workers > 1 && (*ppi).p_mt_info.num_workers < num_workers {
                if is_stat_consumption_stage(cpi) != 0 {
                    (*ppi).num_fp_contexts = av1_compute_num_fp_contexts(ppi, &raw mut (*cpi).oxcf);
                }
                if (*ppi).p_mt_info.num_workers > 0 {
                    av1_terminate_workers(ppi);
                    free_thread_data(ppi);
                    aom_free((*ppi).p_mt_info.tile_thr_data.cast());
                    (*ppi).p_mt_info.tile_thr_data = ::core::ptr::null_mut();
                    aom_free((*ppi).p_mt_info.workers.cast());
                    (*ppi).p_mt_info.workers = ::core::ptr::null_mut();
                    (*ppi).p_mt_info.num_workers = 0;
                    for j in 0..(*ppi).num_fp_contexts as usize {
                        aom_free((*(*ppi).parallel_cpi[j]).td.tctx.cast());
                        (*(*ppi).parallel_cpi[j]).td.tctx = ::core::ptr::null_mut();
                    }
                }
                av1_create_workers(ppi, num_workers);
                av1_init_tile_thread_data(ppi, i32::from((*cpi).oxcf.pass == AOM_RC_FIRST_PASS));
            }

            let num_enc_workers =
                av1_get_num_mod_workers_for_alloc(&raw mut (*ppi).p_mt_info, MOD_ENC);
            if (*ppi).p_mt_info.prev_num_enc_workers < num_enc_workers
                && num_enc_workers <= (*ppi).p_mt_info.num_workers
            {
                free_thread_data(ppi);
                for j in 0..(*ppi).num_fp_contexts as usize {
                    aom_free((*(*ppi).parallel_cpi[j]).td.tctx.cast());
                    (*(*ppi).parallel_cpi[j]).td.tctx = ::core::ptr::null_mut();
                }
                av1_init_tile_thread_data(ppi, i32::from((*cpi).oxcf.pass == AOM_RC_FIRST_PASS));
            }

            for i in 0..(*ppi).num_fp_contexts as usize {
                av1_init_frame_mt(ppi, (*ppi).parallel_cpi[i]);
            }
            if !cpi_lap.is_null() {
                av1_init_frame_mt(ppi, cpi_lap);
            }
            if (*ppi).p_mt_info.num_workers > 1 {
                for i in 0..(*ppi).num_fp_contexts as usize {
                    let pcpi = (*ppi).parallel_cpi[i];
                    av1_init_mt_sync(pcpi, i32::from((*pcpi).oxcf.pass == AOM_RC_FIRST_PASS));
                }
                if !cpi_lap.is_null() {
                    av1_init_mt_sync(cpi_lap, 1);
                }
            }

            if !cpi_lap.is_null() && is_one_pass_rt_lag_params(cpi) == 0 {
                if (*(*cpi_lap).ppi).b_freeze_internal_state != 0 {
                    av1_save_all_coding_context(cpi_lap);
                }
                let mut cpi_lap_data =
                    core::zeroed_comp_data(&raw const (*ctx).timestamp_ratio, img.is_null());
                let status = av1_get_compressed_data(cpi_lap, &raw mut cpi_lap_data);
                if status > AOM_CODEC_OK as i32 {
                    aom_internal_error_copy(&raw mut (*ppi).error, (*cpi_lap).common.error);
                }
                av1_post_encode_updates(cpi_lap, &raw mut cpi_lap_data);
                if (*(*cpi_lap).ppi).b_freeze_internal_state != 0 {
                    restore_all_coding_context(cpi_lap);
                }
            }

            if is_stat_consumption_stage(cpi) != 0
                && (*ppi).gf_group.size > 0
                && (*cpi).gf_frame_index as i32 == (*ppi).gf_group.size
            {
                (*ppi).num_fp_contexts = av1_compute_num_fp_contexts(ppi, &raw mut (*cpi).oxcf);
            }

            while cpi_data.cx_data_sz >= (*ctx).cx_data_sz / 2 && is_frame_visible == 0 {
                (*cpi).do_frame_data_update = true;
                (*cpi).ref_idx_to_skip = INVALID_IDX;
                (*cpi).ref_refresh_index = INVALID_IDX;
                (*cpi).refresh_idx_available = false;
                if (*(*cpi).ppi).b_freeze_internal_state != 0 {
                    av1_save_all_coding_context(cpi);
                }
                if (*cpi).gf_frame_index as i32 >= MAX_STATIC_GF_GROUP_LENGTH {
                    aom_internal_error_static(
                        &raw mut (*ppi).error,
                        AOM_CODEC_ERROR,
                        Some(b"cpi->gf_frame_index is out of range"),
                    );
                }
                let status =
                    match (*ppi).gf_group.frame_parallel_level[(*cpi).gf_frame_index as usize] {
                        0 => av1_get_compressed_data(cpi, &raw mut cpi_data),
                        1 => {
                            av1_compress_parallel_frames(ppi, &raw mut cpi_data);
                            AOM_CODEC_OK as i32
                        }
                        _ => {
                            cpi = av1_get_parallel_frame_enc_data(ppi, &raw mut cpi_data);
                            AOM_CODEC_OK as i32
                        }
                    };
                if status == -1 {
                    break;
                }
                if status != AOM_CODEC_OK as i32 {
                    aom_internal_error_copy(&raw mut (*ppi).error, (*cpi).common.error);
                }
                if (*ppi).num_fp_contexts > 0 && frame_is_intra_only(&raw mut (*cpi).common) != 0 {
                    av1_init_sc_decisions(ppi);
                }
                (*ppi).seq_params_locked = 1;
                av1_post_encode_updates(cpi, &raw mut cpi_data);
                if (*(*cpi).ppi).b_freeze_internal_state != 0 {
                    restore_all_coding_context(cpi);
                }
                if cpi_data.frame_size == 0 {
                    continue;
                }
                c_assert!(
                    !cpi_data.cx_data.is_null() && cpi_data.cx_data_sz != 0,
                    c"cpi_data.cx_data != NULL && cpi_data.cx_data_sz != 0",
                    c"upstream/aom/av1/av1_cx_iface.c",
                    3764,
                    c"encoder_encode"
                );
                if cpi_data.frame_size > cpi_data.cx_data_sz {
                    aom_internal_error_static(
                        &raw mut (*ppi).error,
                        AOM_CODEC_ERROR,
                        Some(b"cpi_data.cx_data buffer overflow"),
                    );
                }

                let write_temporal_delimiter =
                    (*cpi).common.spatial_layer_id == 0 && (*ctx).pending_cx_data_sz == 0;
                if write_temporal_delimiter {
                    let obu_payload_size: u32 = 0;
                    let length_field_size = aom_uleb_size_in_bytes(u64::from(obu_payload_size));
                    let move_offset = 1usize.wrapping_add(length_field_size);
                    c_assert!(
                        (*ctx).cx_data_sz == cpi_data.cx_data_sz,
                        c"ctx->cx_data_sz == cpi_data.cx_data_sz",
                        c"upstream/aom/av1/av1_cx_iface.c",
                        3779,
                        c"encoder_encode"
                    );
                    if move_offset > (*ctx).cx_data_sz.wrapping_sub(cpi_data.frame_size) {
                        aom_internal_error_static(
                            &raw mut (*ppi).error,
                            AOM_CODEC_ERROR,
                            Some(b"ctx->cx_data buffer full"),
                        );
                    }
                    ::core::ptr::copy(
                        (*ctx).cx_data,
                        (*ctx).cx_data.add(move_offset),
                        cpi_data.frame_size,
                    );
                    let obu_header_size = av1_write_obu_header(
                        &raw mut (*ppi).level_params,
                        &raw mut (*cpi).frame_header_count,
                        OBU_TEMPORAL_DELIMITER,
                        (*ppi).seq_params.has_nonzero_operating_point_idc,
                        false,
                        0,
                        (*ctx).cx_data,
                    );
                    if obu_header_size != 1 {
                        aom_internal_error_static(&raw mut (*ppi).error, AOM_CODEC_ERROR, None);
                    }
                    if av1_write_uleb_obu_size(
                        obu_payload_size as usize,
                        (*ctx).cx_data.add(obu_header_size as usize),
                        length_field_size,
                    ) != AOM_CODEC_OK as i32
                    {
                        aom_internal_error_static(&raw mut (*ppi).error, AOM_CODEC_ERROR, None);
                    }
                    cpi_data.frame_size = cpi_data.frame_size.wrapping_add(move_offset);
                }

                if (*ctx).oxcf.save_as_annexb {
                    if av1_convert_sect5obus_to_annexb(
                        cpi_data.cx_data,
                        cpi_data.cx_data_sz,
                        &raw mut cpi_data.frame_size,
                    ) != AOM_CODEC_OK as i32
                    {
                        aom_internal_error_static(&raw mut (*ppi).error, AOM_CODEC_ERROR, None);
                    }
                    let length_field_size = aom_uleb_size_in_bytes(cpi_data.frame_size as u64);
                    if length_field_size > cpi_data.cx_data_sz.wrapping_sub(cpi_data.frame_size) {
                        aom_internal_error_static(
                            &raw mut (*ppi).error,
                            AOM_CODEC_ERROR,
                            Some(b"cpi_data.cx_data buffer full"),
                        );
                    }
                    ::core::ptr::copy(
                        cpi_data.cx_data,
                        cpi_data.cx_data.add(length_field_size),
                        cpi_data.frame_size,
                    );
                    if av1_write_uleb_obu_size(
                        cpi_data.frame_size,
                        cpi_data.cx_data,
                        length_field_size,
                    ) != AOM_CODEC_OK as i32
                    {
                        aom_internal_error_static(&raw mut (*ppi).error, AOM_CODEC_ERROR, None);
                    }
                    cpi_data.frame_size = cpi_data.frame_size.wrapping_add(length_field_size);
                }

                (*ctx).pending_cx_data_sz =
                    (*ctx).pending_cx_data_sz.wrapping_add(cpi_data.frame_size);
                cpi_data.cx_data = cpi_data.cx_data.add(cpi_data.frame_size);
                cpi_data.cx_data_sz = cpi_data.cx_data_sz.wrapping_sub(cpi_data.frame_size);
                is_frame_visible = (*cpi).common.show_frame;
                has_no_show_keyframe |= i32::from(
                    is_frame_visible == 0
                        && (*cpi).common.current_frame.frame_type as i32 == KEY_FRAME as i32,
                );
            }

            if is_frame_visible != 0 {
                let mut pkt = core::zeroed_frame_pkt();
                (*ppi).frames_left = ((*ppi).frames_left - 1).max(0);
                if (*ctx).oxcf.save_as_annexb {
                    let tu_size = (*ctx).pending_cx_data_sz;
                    let length_field_size = aom_uleb_size_in_bytes(tu_size as u64);
                    if tu_size > (*ctx).cx_data_sz {
                        aom_internal_error_static(
                            &raw mut (*ppi).error,
                            AOM_CODEC_ERROR,
                            Some(b"ctx->cx_data buffer overflow"),
                        );
                    }
                    if length_field_size > (*ctx).cx_data_sz.wrapping_sub(tu_size) {
                        aom_internal_error_static(
                            &raw mut (*ppi).error,
                            AOM_CODEC_ERROR,
                            Some(b"ctx->cx_data buffer full"),
                        );
                    }
                    ::core::ptr::copy(
                        (*ctx).cx_data,
                        (*ctx).cx_data.add(length_field_size),
                        tu_size,
                    );
                    if av1_write_uleb_obu_size(tu_size, (*ctx).cx_data, length_field_size)
                        != AOM_CODEC_OK as i32
                    {
                        aom_internal_error_static(&raw mut (*ppi).error, AOM_CODEC_ERROR, None);
                    }
                    (*ctx).pending_cx_data_sz =
                        (*ctx).pending_cx_data_sz.wrapping_add(length_field_size);
                }
                pkt.kind = AOM_CODEC_CX_FRAME_PKT;
                pkt.data.frame.buf = (*ctx).cx_data.cast();
                pkt.data.frame.sz = (*ctx).pending_cx_data_sz;
                pkt.data.frame.partition_id = -1;
                pkt.data.frame.vis_frame_size = cpi_data.frame_size;
                pkt.data.frame.pts =
                    ticks_to_timebase_units(cpi_data.timestamp_ratio, cpi_data.ts_frame_start)
                        + (*ctx).pts_offset;
                pkt.data.frame.flags =
                    core::get_frame_pkt_flags((*cpi).droppable, cpi_data.lib_flags);
                if has_no_show_keyframe != 0 {
                    pkt.data.frame.flags |= AOM_FRAME_IS_DELAYED_RANDOM_ACCESS_POINT;
                }
                let duration64 = ticks_to_timebase_units(
                    cpi_data.timestamp_ratio,
                    cpi_data.ts_frame_end - cpi_data.ts_frame_start,
                );
                if duration64 > i64::from(u32::MAX) {
                    aom_internal_error_static(&raw mut (*ppi).error, AOM_CODEC_ERROR, None);
                }
                pkt.data.frame.duration = duration64 as u32 as c_ulong;
                aom_codec_pkt_list_add(
                    (&raw mut (*ctx).pkt_list).cast::<aom_codec_pkt_list>(),
                    &raw const pkt,
                );
                (*ctx).pending_cx_data_sz = 0;
            }
        }
        (*ppi).error.setjmp = 0;
        res
    }) {
        Some(value) => value,
        None => {
            (*ppi).error.setjmp = 0;
            update_error_state(ctx, &raw const (*ppi).error)
        }
    }
}

// SAFETY: caller guarantees `ctx` is an initialized `aom_codec_alg_priv` and
// `iter` is a valid packet-list cursor.
unsafe extern "C-unwind" fn encoder_get_cxdata(
    ctx: *mut aom_codec_alg_priv_t,
    iter: *mut aom_codec_iter_t,
) -> *const aom_codec_cx_pkt_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    aom_codec_pkt_list_get(
        (&raw mut (*ctx).pkt_list).cast::<aom_codec_pkt_list>(),
        iter,
    )
}

// SAFETY: `ctx` is an initialized `aom_codec_alg_priv` and `args` supplies a
// `*mut av1_ref_frame_t` (null or readable).
unsafe extern "C-unwind" fn ctrl_set_reference(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: ::core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let frame = args.next_arg::<*mut av1_ref_frame_t>();
    if frame.is_null() {
        return AOM_CODEC_INVALID_PARAM;
    }
    let mut sd = core::zeroed_yv12_buffer_config();
    image2yuvconfig(&raw const (*frame).img, &raw mut sd);
    av1_set_reference_enc((*(*ctx).ppi).cpi, (*frame).idx, &raw mut sd);
    AOM_CODEC_OK
}

// SAFETY: `ctx` is an initialized `aom_codec_alg_priv` and `args` supplies a
// `*mut av1_ref_frame_t` (null or writable).
unsafe extern "C-unwind" fn ctrl_copy_reference(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: ::core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    if (*(*(*ctx).ppi).cpi).oxcf.algo_cfg.skip_postproc_filtering {
        return AOM_CODEC_INCAPABLE;
    }
    let frame = args.next_arg::<*mut av1_ref_frame_t>();
    if frame.is_null() {
        return AOM_CODEC_INVALID_PARAM;
    }
    let mut sd = core::zeroed_yv12_buffer_config();
    image2yuvconfig(&raw const (*frame).img, &raw mut sd);
    av1_copy_reference_enc((*(*ctx).ppi).cpi, (*frame).idx, &raw mut sd);
    AOM_CODEC_OK
}

// SAFETY: `ctx` is an initialized `aom_codec_alg_priv` and `args` supplies a
// `*mut av1_ref_frame_t` (null or writable).
unsafe extern "C-unwind" fn ctrl_get_reference(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: ::core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    if (*(*(*ctx).ppi).cpi).oxcf.algo_cfg.skip_postproc_filtering {
        return AOM_CODEC_INCAPABLE;
    }
    let frame = args.next_arg::<*mut av1_ref_frame_t>();
    if frame.is_null() {
        return AOM_CODEC_INVALID_PARAM;
    }
    let fb = get_ref_frame(&raw mut (*(*(*ctx).ppi).cpi).common, (*frame).idx);
    if fb.is_null() {
        return AOM_CODEC_ERROR;
    }
    yuvconfig2image(&raw mut (*frame).img, fb, ::core::ptr::null_mut());
    AOM_CODEC_OK
}

// SAFETY: `ctx` is an initialized `aom_codec_alg_priv` and `args` supplies a
// `*mut aom_image_t` (null or initialized writable).
unsafe extern "C-unwind" fn ctrl_get_new_frame_image(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: ::core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let new_img = args.next_arg::<*mut aom_image_t>();
    if new_img.is_null() {
        return AOM_CODEC_INVALID_PARAM;
    }
    let mut new_frame = core::zeroed_yv12_buffer_config();
    if av1_get_last_show_frame((*(*ctx).ppi).cpi, &raw mut new_frame) == 0 {
        yuvconfig2image(new_img, &raw const new_frame, ::core::ptr::null_mut());
        AOM_CODEC_OK
    } else {
        AOM_CODEC_ERROR
    }
}

// SAFETY: `ctx` is an initialized `aom_codec_alg_priv` and `args` supplies a
// `*mut aom_image_t` (null or writable).
unsafe extern "C-unwind" fn ctrl_copy_new_frame_image(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: ::core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let new_img = args.next_arg::<*mut aom_image_t>();
    if new_img.is_null() {
        return AOM_CODEC_INVALID_PARAM;
    }
    let mut new_frame = core::zeroed_yv12_buffer_config();
    if av1_get_last_show_frame((*(*ctx).ppi).cpi, &raw mut new_frame) == 0 {
        let mut sd = core::zeroed_yv12_buffer_config();
        image2yuvconfig(new_img, &raw mut sd);
        av1_copy_new_frame_enc(
            &raw mut (*(*(*ctx).ppi).cpi).common,
            &raw mut new_frame,
            &raw mut sd,
        )
    } else {
        AOM_CODEC_ERROR
    }
}

// SAFETY: caller guarantees `ctx` is an initialized `aom_codec_alg_priv`.
unsafe extern "C-unwind" fn encoder_get_preview(
    ctx: *mut aom_codec_alg_priv_t,
) -> *mut aom_image_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut sd = core::zeroed_yv12_buffer_config();
    if av1_get_preview_raw_frame((*(*ctx).ppi).cpi, &raw mut sd) == 0 {
        yuvconfig2image(
            &raw mut (*ctx).preview_img,
            &raw const sd,
            ::core::ptr::null_mut(),
        );
        &raw mut (*ctx).preview_img
    } else {
        ::core::ptr::null_mut()
    }
}

// SAFETY: `ctx` is an initialized `aom_codec_alg_priv` and `args` supplies an `i32`.
unsafe extern "C-unwind" fn ctrl_use_reference(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: ::core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let reference_flag = args.next_arg::<i32>();
    av1_use_as_reference(
        &raw mut (*(*(*ctx).ppi).cpi).ext_flags.ref_frame_flags,
        reference_flag,
    );
    AOM_CODEC_OK
}

// SAFETY: `ctx` is an initialized `aom_codec_alg_priv` and `args` supplies a
// `*mut aom_roi_map_t` (null or readable).
unsafe extern "C-unwind" fn ctrl_set_roi_map(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: ::core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let roi = args.next_arg::<*mut aom_roi_map_t>();
    if roi.is_null() {
        return AOM_CODEC_INVALID_PARAM;
    }
    av1_set_roi_map(
        (*(*ctx).ppi).cpi,
        (*roi).roi_map,
        (*roi).rows,
        (*roi).cols,
        (*roi).delta_q.as_mut_ptr(),
        (*roi).delta_lf.as_mut_ptr(),
        (*roi).skip.as_mut_ptr(),
        (*roi).ref_frame.as_mut_ptr(),
    ) as aom_codec_err_t
}

// SAFETY: `ctx` is an initialized `aom_codec_alg_priv` and `args` supplies a
// `*mut aom_active_map_t` (null or readable).
unsafe extern "C-unwind" fn ctrl_set_active_map(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: ::core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let map = args.next_arg::<*mut aom_active_map_t>();
    if map.is_null() {
        return AOM_CODEC_INVALID_PARAM;
    }
    if av1_set_active_map(
        (*(*ctx).ppi).cpi,
        (*map).active_map,
        (*map).rows as i32,
        (*map).cols as i32,
    ) == 0
    {
        AOM_CODEC_OK
    } else {
        AOM_CODEC_INVALID_PARAM
    }
}

// SAFETY: `ctx` is an initialized `aom_codec_alg_priv` and `args` supplies a
// `*mut aom_active_map_t` (null or writable).
unsafe extern "C-unwind" fn ctrl_get_active_map(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: ::core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let map = args.next_arg::<*mut aom_active_map_t>();
    if map.is_null() {
        return AOM_CODEC_INVALID_PARAM;
    }
    if av1_get_active_map(
        (*(*ctx).ppi).cpi,
        (*map).active_map,
        (*map).rows as i32,
        (*map).cols as i32,
    ) == 0
    {
        AOM_CODEC_OK
    } else {
        AOM_CODEC_INVALID_PARAM
    }
}

// SAFETY: `ctx` is an initialized `aom_codec_alg_priv` and `args` supplies a
// `*mut aom_scaling_mode_t` (null or readable).
unsafe extern "C-unwind" fn ctrl_set_scale_mode(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: ::core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mode = args.next_arg::<*mut aom_scaling_mode_t>();
    if mode.is_null() {
        return AOM_CODEC_INVALID_PARAM;
    }
    let oxcf = if (*(*ctx).ppi).seq_params_locked != 0 {
        &raw mut (*(*(*ctx).ppi).cpi).oxcf
    } else {
        &raw mut (*ctx).oxcf
    };
    let res = av1_set_internal_size(
        oxcf,
        &raw mut (*(*(*ctx).ppi).cpi).resize_pending_params,
        (*mode).h_scaling_mode,
        (*mode).v_scaling_mode,
    );
    if res != 0 {
        return AOM_CODEC_INVALID_PARAM;
    }
    if (*(*ctx).ppi).seq_params_locked != 0 {
        av1_check_fpmt_config((*ctx).ppi, &raw mut (*(*(*ctx).ppi).cpi).oxcf);
        AOM_CODEC_OK
    } else {
        update_encoder_cfg(ctx)
    }
}

// SAFETY: `ctx` is an initialized `aom_codec_alg_priv` and `args` supplies an `i32`.
unsafe extern "C-unwind" fn ctrl_set_spatial_layer_id(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: ::core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let spatial_layer_id = args.next_arg::<i32>();
    if spatial_layer_id < 0 || spatial_layer_id >= (*(*ctx).ppi).number_spatial_layers as i32 {
        return AOM_CODEC_INVALID_PARAM;
    }
    (*(*(*ctx).ppi).cpi).common.spatial_layer_id = spatial_layer_id;
    AOM_CODEC_OK
}

// SAFETY: `ctx` is an initialized `aom_codec_alg_priv` and `args` supplies an `i32`.
unsafe extern "C-unwind" fn ctrl_set_number_spatial_layers(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: ::core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let number_spatial_layers = args.next_arg::<i32>();
    if number_spatial_layers <= 0
        || number_spatial_layers > MAX_NUM_SPATIAL_LAYERS
        || (*(*ctx).ppi).use_svc != 0
    {
        return AOM_CODEC_INVALID_PARAM;
    }
    (*(*ctx).ppi).number_spatial_layers = number_spatial_layers as u32;
    (*(*(*ctx).ppi).cpi).common.spatial_layer_id = clamp(
        (*(*(*ctx).ppi).cpi).common.spatial_layer_id,
        0,
        number_spatial_layers - 1,
    );
    if (*(*ctx).ppi).seq_params_locked == 0 {
        return update_encoder_cfg(ctx);
    }
    AOM_CODEC_OK
}

// SAFETY: `ctx` is an initialized `aom_codec_alg_priv` and `args` supplies a
// valid `*mut aom_svc_layer_id_t`.
unsafe extern "C-unwind" fn ctrl_set_layer_id(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: ::core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let data = args.next_arg::<*mut aom_svc_layer_id_t>();
    let ppi = (*ctx).ppi;
    let cpi = (*ppi).cpi;
    if !core::validate_svc_layer_id(
        &*data,
        (*ppi).number_spatial_layers,
        (*ppi).number_temporal_layers,
        (*cpi).svc.number_spatial_layers,
        (*cpi).svc.number_temporal_layers,
    ) {
        return AOM_CODEC_INVALID_PARAM;
    }
    (*cpi).common.spatial_layer_id = (*data).spatial_layer_id;
    (*cpi).common.temporal_layer_id = (*data).temporal_layer_id;
    (*cpi).svc.spatial_layer_id = (*data).spatial_layer_id;
    (*cpi).svc.temporal_layer_id = (*data).temporal_layer_id;
    AOM_CODEC_OK
}

// SAFETY: caller guarantees `ppi` and `cpi` point to live initialized structs.
unsafe extern "C-unwind" fn disable_svc(ppi: *mut AV1_PRIMARY, cpi: *mut AV1_COMP) {
    (*cpi).svc.number_spatial_layers = 1;
    (*cpi).svc.number_temporal_layers = 1;
    (*ppi).number_spatial_layers = 1;
    (*ppi).number_temporal_layers = 1;
    (*ppi).use_svc = 0;
}

// SAFETY: `ctx` is an initialized `aom_codec_alg_priv` and `args` supplies a
// valid readable `*mut aom_svc_params_t`.
unsafe extern "C-unwind" fn ctrl_set_svc_params(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: ::core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let ppi = (*ctx).ppi;
    let cpi = (*ppi).cpi;
    let params = args.next_arg::<*mut aom_svc_params_t>();
    if !core::validate_svc_params_counts(&*params) {
        return AOM_CODEC_INVALID_PARAM;
    }
    let num_sl = (*params).number_spatial_layers as u32;
    let num_tl = (*params).number_temporal_layers as u32;
    (*ppi).number_spatial_layers = num_sl;
    (*ppi).number_temporal_layers = num_tl;
    (*cpi).svc.number_spatial_layers = (*params).number_spatial_layers;
    (*cpi).svc.number_temporal_layers = (*params).number_temporal_layers;
    if (*cpi).svc.prev_number_temporal_layers != 0
        && (*cpi).svc.prev_number_spatial_layers != 0
        && ((*cpi).svc.number_temporal_layers != (*cpi).svc.prev_number_temporal_layers
            || (*cpi).svc.number_spatial_layers != (*cpi).svc.prev_number_spatial_layers)
    {
        (*ppi).seq_params.operating_points_cnt_minus_1 = (num_sl * num_tl - 1) as i32;
        (*ctx).next_frame_flags |= AOM_EFLAG_FORCE_KF as aom_enc_frame_flags_t;
        av1_set_svc_seq_params(ppi);
        av1_free_svc_cyclic_refresh(cpi);
    }
    (*cpi).svc.spatial_layer_id = clamp(
        (*cpi).svc.spatial_layer_id,
        0,
        (*cpi).svc.number_spatial_layers - 1,
    );
    (*cpi).common.spatial_layer_id = (*cpi).svc.spatial_layer_id;
    (*cpi).svc.temporal_layer_id = clamp(
        (*cpi).svc.temporal_layer_id,
        0,
        (*cpi).svc.number_temporal_layers - 1,
    );
    (*cpi).common.temporal_layer_id = (*cpi).svc.temporal_layer_id;

    if num_sl > 1 || num_tl > 1 {
        if (*cpi).oxcf.gf_cfg.lag_in_frames > 0 {
            return AOM_CODEC_INVALID_PARAM;
        }
        if !core::validate_svc_layer_ranges(&*params, num_sl, num_tl) {
            disable_svc(ppi, cpi);
            return AOM_CODEC_INVALID_PARAM;
        }
        let num_layers = (num_sl * num_tl) as i32;
        if !av1_alloc_layer_context(cpi, num_layers) {
            return AOM_CODEC_MEM_ERROR;
        }
        (*ppi).use_svc = 1;
        let layer_contexts =
            ::core::slice::from_raw_parts_mut((*cpi).svc.layer_context, num_layers as usize);
        let target_bandwidth =
            core::populate_svc_layer_contexts(&*params, num_sl, num_tl, layer_contexts);
        let err_info = (*cpi).common.error;
        if (*ppi).seq_params_locked != 0 {
            let oxcf = &raw mut (*cpi).oxcf;
            (*oxcf).rc_cfg.target_bandwidth = target_bandwidth;
            (*ctx).oxcf.rc_cfg.target_bandwidth = target_bandwidth;
            set_primary_rc_buffer_sizes(oxcf, ppi);
            match crate::jump::scope((&raw mut (*err_info).jmp).cast(), || {
                (*err_info).setjmp = 1;
                av1_update_layer_context_change_config(cpi, target_bandwidth);
                (*(*cpi).common.error).setjmp = 0;
                check_reset_rc_flag(cpi);
            }) {
                Some(()) => {}
                None => {
                    (*err_info).setjmp = 0;
                    (*ctx).base.err_detail = if (*err_info).has_detail != 0 {
                        (&raw const (*err_info).detail).cast::<c_char>()
                    } else {
                        ::core::ptr::null()
                    };
                    return (*err_info).error_code;
                }
            }
        } else {
            (*cpi).oxcf.rc_cfg.target_bandwidth = target_bandwidth;
            (*ctx).oxcf.rc_cfg.target_bandwidth = target_bandwidth;
            (*ppi).seq_params.operating_points_cnt_minus_1 = (num_sl * num_tl - 1) as i32;
            return match crate::jump::scope((&raw mut (*err_info).jmp).cast(), || {
                (*err_info).setjmp = 1;
                av1_init_layer_context(cpi);
                (*(*cpi).common.error).setjmp = 0;
                update_encoder_cfg(ctx)
            }) {
                Some(value) => value,
                None => {
                    (*err_info).setjmp = 0;
                    (*ctx).base.err_detail = if (*err_info).has_detail != 0 {
                        (&raw const (*err_info).detail).cast::<c_char>()
                    } else {
                        ::core::ptr::null()
                    };
                    (*err_info).error_code
                }
            };
        }
    } else if (*ppi).seq_params_locked == 0 {
        return update_encoder_cfg(ctx);
    }
    av1_check_fpmt_config((*ctx).ppi, &raw mut (*(*(*ctx).ppi).cpi).oxcf);
    AOM_CODEC_OK
}

// SAFETY: `ctx` is an initialized `aom_codec_alg_priv` and `args` supplies a
// valid readable `*mut aom_svc_ref_frame_config_t`.
unsafe extern "C-unwind" fn ctrl_set_svc_ref_frame_config(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: ::core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let cpi = (*(*ctx).ppi).cpi;
    let data = args.next_arg::<*mut aom_svc_ref_frame_config_t>();
    if !core::validate_and_apply_svc_ref_frame_config(&*data, &mut (*(*cpi).ppi).rtc_ref) {
        return AOM_CODEC_INVALID_PARAM;
    }
    (*cpi).svc.use_flexible_mode = 1;
    (*cpi).svc.ksvc_fixed_mode = 0;
    AOM_CODEC_OK
}

// SAFETY: `ctx` is an initialized `aom_codec_alg_priv` and `args` supplies a
// valid readable `*mut aom_svc_ref_frame_comp_pred_t`.
unsafe extern "C-unwind" fn ctrl_set_svc_ref_frame_comp_pred(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: ::core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let cpi = (*(*ctx).ppi).cpi;
    let data = args.next_arg::<*mut aom_svc_ref_frame_comp_pred_t>();
    (*(*cpi).ppi).rtc_ref.ref_frame_comp[0] = (*data).use_comp_pred[0];
    (*(*cpi).ppi).rtc_ref.ref_frame_comp[1] = (*data).use_comp_pred[1];
    (*(*cpi).ppi).rtc_ref.ref_frame_comp[2] = (*data).use_comp_pred[2];
    AOM_CODEC_OK
}

// SAFETY: `ctx` is an initialized `aom_codec_alg_priv` and `args` supplies a
// `*mut i32` pointing to 2 readable `i32` values (`[width, height]`).
unsafe extern "C-unwind" fn ctrl_set_render_size(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: ::core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg = (*ctx).extra_cfg;
    let render_size = args.next_arg::<*mut i32>();
    extra_cfg.render_width = *render_size.add(0);
    extra_cfg.render_height = *render_size.add(1);
    update_extra_cfg(ctx, &raw const extra_cfg)
}

// SAFETY: caller guarantees `ctx` is null or an initialized `aom_codec_alg_priv`,
// `name`/`value` are null or valid NUL-terminated C strings, and `update_fn`
// upholds the `update_extra_cfg` contract.
unsafe fn encoder_set_option_with_update(
    ctx: *mut aom_codec_alg_priv_t,
    name: *const c_char,
    value: *const c_char,
    update_fn: unsafe extern "C-unwind" fn(
        *mut aom_codec_alg_priv,
        *const av1_extracfg,
    ) -> aom_codec_err_t,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    if ctx.is_null() || name.is_null() || value.is_null() {
        return AOM_CODEC_INVALID_PARAM;
    }
    let mut extra_cfg = (*ctx).extra_cfg;
    (*(*ctx).ppi).error.detail[0] = 0;

    let name_bytes = CStr::from_ptr(name).to_bytes();
    let value_bytes = CStr::from_ptr(value).to_bytes();
    let Some(opt_len) = name_bytes
        .len()
        .checked_add(value_bytes.len())
        .and_then(|n| n.checked_add(3))
    else {
        return AOM_CODEC_MEM_ERROR;
    };
    let Some(alloc_len) = opt_len.checked_add(1) else {
        return AOM_CODEC_MEM_ERROR;
    };
    let opt_ptr = aom_malloc(alloc_len).cast::<u8>();
    if opt_ptr.is_null() {
        return AOM_CODEC_MEM_ERROR;
    }
    ::core::ptr::copy_nonoverlapping(b"--".as_ptr(), opt_ptr, 2);
    ::core::ptr::copy_nonoverlapping(name_bytes.as_ptr(), opt_ptr.add(2), name_bytes.len());
    *opt_ptr.add(2 + name_bytes.len()) = b'=';
    ::core::ptr::copy_nonoverlapping(
        value_bytes.as_ptr(),
        opt_ptr.add(3 + name_bytes.len()),
        value_bytes.len(),
    );
    *opt_ptr.add(opt_len) = 0;

    let mut err_buf = [0u8; ARG_ERR_MSG_MAX_LEN as usize];
    let action = {
        let opt_buf = ::core::slice::from_raw_parts(opt_ptr, opt_len);
        core::apply_option(
            name_bytes,
            opt_buf,
            &mut extra_cfg,
            &mut (*ctx).cfg,
            &mut (*(*ctx).ppi).error.detail,
            &mut err_buf,
        )
    };
    aom_free(opt_ptr.cast());

    let mut err = AOM_CODEC_OK;
    let mut pending_string: Option<(
        *const c_char,
        *const c_char,
        *const c_char,
        fn(&av1_extracfg) -> *const c_char,
    )> = None;

    match action {
        core::OptionAction::Matched => {}
        core::OptionAction::InvalidParam => {
            err = AOM_CODEC_INVALID_PARAM;
        }
        core::OptionAction::NotFound => {}
        core::OptionAction::SetString(field) => {
            let (default_src, old_ptr, get_slot, set_slot): (
                *const c_char,
                *const c_char,
                fn(&av1_extracfg) -> *const c_char,
                fn(&mut av1_extracfg, *const c_char),
            ) = match field {
                core::StringOptionField::PartitionInfoPath => (
                    core::DEFAULT_EXTRA_CFG.partition_info_path,
                    extra_cfg.partition_info_path,
                    |c| c.partition_info_path,
                    |c, p| c.partition_info_path = p,
                ),
                core::StringOptionField::RateDistributionInfo => (
                    core::DEFAULT_EXTRA_CFG.rate_distribution_info,
                    extra_cfg.rate_distribution_info,
                    |c| c.rate_distribution_info,
                    |c, p| c.rate_distribution_info = p,
                ),
                core::StringOptionField::FilmGrainTable => (
                    core::DEFAULT_EXTRA_CFG.film_grain_table_filename,
                    extra_cfg.film_grain_table_filename,
                    |c| c.film_grain_table_filename,
                    |c, p| c.film_grain_table_filename = p,
                ),
                core::StringOptionField::TwoPassOutput => (
                    core::DEFAULT_EXTRA_CFG.two_pass_output,
                    extra_cfg.two_pass_output,
                    |c| c.two_pass_output,
                    |c, p| c.two_pass_output = p,
                ),
                core::StringOptionField::SecondPassLog => (
                    core::DEFAULT_EXTRA_CFG.second_pass_log,
                    extra_cfg.second_pass_log,
                    |c| c.second_pass_log,
                    |c, p| c.second_pass_log = p,
                ),
            };
            match prepare_string_update(
                value,
                default_src,
                old_ptr,
                &raw mut (*(*ctx).ppi).error.detail,
            ) {
                Ok(Some(new_ptr)) => {
                    set_slot(&mut extra_cfg, new_ptr);
                    pending_string = Some((default_src, old_ptr, new_ptr, get_slot));
                }
                Ok(None) => {}
                Err(code) => err = code,
            }
        }
    }

    if (*(*ctx).ppi).error.detail[0] == 0 && err_buf[0] != 0 {
        write_c_string(&mut (*(*ctx).ppi).error.detail, &err_buf);
    }
    if err != AOM_CODEC_OK {
        if let Some((default_src, _, new_ptr, _)) = pending_string {
            if new_ptr != default_src && !new_ptr.is_null() {
                aom_free(new_ptr as *mut c_void);
            }
        }
        (*ctx).base.err_detail = (&raw const (*(*ctx).ppi).error.detail).cast::<c_char>();
        return err;
    }
    if (*(*ctx).ppi).error.detail[0] != 0 {
        if let Some((default_src, _, new_ptr, _)) = pending_string {
            if new_ptr != default_src && !new_ptr.is_null() {
                aom_free(new_ptr as *mut c_void);
            }
        }
        (*ctx).base.err_detail = (&raw const (*(*ctx).ppi).error.detail).cast::<c_char>();
        return AOM_CODEC_INVALID_PARAM;
    }
    (*ctx).base.err_detail = ::core::ptr::null();
    if matches!(action, core::OptionAction::NotFound) {
        return AOM_CODEC_INVALID_PARAM;
    }
    let res = update_fn(ctx, &raw const extra_cfg);
    if let Some((default_src, old_ptr, new_ptr, get_slot)) = pending_string {
        let committed_ptr = get_slot(&(*ctx).extra_cfg);
        if let Some(ptr) = core::string_ptr_to_free(default_src, old_ptr, new_ptr, committed_ptr) {
            aom_free(ptr as *mut c_void);
        }
    }
    res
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

// SAFETY: `ctx` is an initialized `aom_codec_alg_priv` and `args` supplies a
// `*mut i32` (null or writable buffer of `MAX_NUM_OPERATING_POINTS` entries).
unsafe extern "C-unwind" fn ctrl_get_seq_level_idx(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: ::core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let arg = args.next_arg::<*mut i32>();
    if arg.is_null() {
        return AOM_CODEC_INVALID_PARAM;
    }
    av1_get_seq_level_idx(
        &raw mut (*(*ctx).ppi).seq_params,
        &raw mut (*(*ctx).ppi).level_params,
        arg,
    )
}

// SAFETY: `ctx` is an initialized `aom_codec_alg_priv` and `args` supplies a
// `*mut i32` (null or writable buffer of `MAX_NUM_OPERATING_POINTS` entries).
unsafe extern "C-unwind" fn ctrl_get_target_seq_level_idx(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: ::core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let arg = args.next_arg::<*mut i32>();
    if arg.is_null() {
        return AOM_CODEC_INVALID_PARAM;
    }
    av1_get_target_seq_level_idx(
        &raw mut (*(*ctx).ppi).seq_params,
        &raw mut (*(*ctx).ppi).level_params,
        arg,
    )
}

// SAFETY: `ctx` is an initialized `aom_codec_alg_priv` and `args` supplies a
// `*mut i32` (null or writable).
unsafe extern "C-unwind" fn ctrl_get_num_operating_points(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: ::core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let arg = args.next_arg::<*mut i32>();
    if arg.is_null() {
        return AOM_CODEC_INVALID_PARAM;
    }
    arg.write((*(*ctx).ppi).seq_params.operating_points_cnt_minus_1 + 1);
    AOM_CODEC_OK
}

// SAFETY: `ctx` is an initialized `aom_codec_alg_priv` and `args` supplies a
// `*mut i32` (null or writable buffer of `CDEF_MAX_STRENGTHS` entries).
unsafe extern "C-unwind" fn ctrl_get_luma_cdef_strength(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: ::core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let arg = args.next_arg::<*mut i32>();
    if arg.is_null() {
        return AOM_CODEC_INVALID_PARAM;
    }
    let cm = &raw const (*(*(*ctx).ppi).cpi).common;
    ::core::ptr::copy_nonoverlapping(
        (*cm).cdef_info.cdef_strengths.as_ptr(),
        arg,
        CDEF_MAX_STRENGTHS as usize,
    );
    AOM_CODEC_OK
}

// SAFETY: `ctx` is an initialized `aom_codec_alg_priv` and `args` supplies a
// `*mut i32` (null or writable).
unsafe extern "C-unwind" fn ctrl_get_high_motion_content_screen_rtc(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: ::core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let arg = args.next_arg::<*mut i32>();
    if arg.is_null() {
        return AOM_CODEC_INVALID_PARAM;
    }
    arg.write((*(*(*ctx).ppi).cpi).rc.high_motion_content_screen_rtc);
    AOM_CODEC_OK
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

        // Changing dimensions with lag > 1 is rejected; upscaling forces keyframe.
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
            let err5 = set_string_extra_cfg(
                priv_ctx,
                ::core::ptr::null(),
                core::DEFAULT_EXTRA_CFG.vmaf_model_path,
                false,
                |c| c.vmaf_model_path,
                |c, p| c.vmaf_model_path = p,
                update_extra_cfg,
            );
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
            let err1 = set_string_extra_cfg(
                priv_ctx,
                c"/tmp/b1-ctrl-first.tbl".as_ptr(),
                core::DEFAULT_EXTRA_CFG.film_grain_table_filename,
                true,
                |c| c.film_grain_table_filename,
                |c, p| c.film_grain_table_filename = p,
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
                core::DEFAULT_EXTRA_CFG.film_grain_table_filename,
                true,
                |c| c.film_grain_table_filename,
                |c, p| c.film_grain_table_filename = p,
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
                core::DEFAULT_EXTRA_CFG.film_grain_table_filename,
                true,
                |c| c.film_grain_table_filename,
                |c, p| c.film_grain_table_filename = p,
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
}
