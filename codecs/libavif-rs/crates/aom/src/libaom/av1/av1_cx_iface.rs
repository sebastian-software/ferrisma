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

use crate::aom::aom_codec::{aom_internal_error, aom_internal_error_copy};
use crate::aom::aom_encoder::{aom_codec_pkt_list_add, aom_codec_pkt_list_get};
use crate::aom::aom_image::{aom_img_plane_height, aom_img_plane_width};
use crate::aom::aom_integer::aom_uleb_size_in_bytes;
use crate::aom_mem::aom_mem::{aom_calloc, aom_free, aom_malloc};
use crate::av1::arg_defs::g_av1_codec_arg_defs;
use crate::av1::common::alloccommon::av1_free_ref_frame_buffers;
use crate::av1::encoder::allintra_vis::av1_dealloc_mb_wiener_var_pred_buf;
use crate::av1::encoder::av1_ext_ratectrl::{av1_extrc_create, av1_extrc_delete};
use crate::av1::encoder::av1_quantize::{av1_qindex_to_quantizer, av1_quantizer_to_qindex};
use crate::av1::encoder::bitstream::{av1_write_obu_header, av1_write_uleb_obu_size};
use crate::av1::encoder::context_tree::{
    av1_free_pc_tree_recursive, av1_free_pmc, av1_free_shared_coeff_buffer, av1_free_sms_tree,
};
use crate::av1::encoder::encodeframe_utils::av1_dealloc_src_diff_buf;
use crate::av1::encoder::encoder::{
    av1_apply_encoding_flags, av1_change_config, av1_change_config_seq, av1_check_initial_width,
    av1_convert_sect5obus_to_annexb, av1_copy_new_frame_enc, av1_copy_reference_enc,
    av1_create_compressor, av1_create_primary_compressor, av1_get_active_map,
    av1_get_compressed_data, av1_get_global_headers, av1_get_last_show_frame,
    av1_get_parallel_frame_enc_data, av1_get_preview_raw_frame, av1_get_quantizer,
    av1_init_sc_decisions, av1_initialize_enc, av1_new_framerate, av1_post_encode_updates,
    av1_receive_raw_frame, av1_remove_compressor, av1_remove_primary_compressor,
    av1_set_active_map, av1_set_internal_size, av1_set_reference_enc, av1_set_roi_map,
    av1_set_svc_seq_params, av1_use_as_reference,
};
use crate::av1::encoder::encoder_utils::{av1_save_all_coding_context, av1_select_sb_size};
use crate::av1::encoder::ethread::{
    av1_check_fpmt_config, av1_compress_parallel_frames, av1_compute_num_fp_contexts,
    av1_compute_num_workers_for_mt, av1_create_workers, av1_fp_compute_num_enc_workers,
    av1_get_max_num_workers, av1_get_num_mod_workers_for_alloc, av1_init_frame_mt,
    av1_init_mt_sync, av1_init_tile_thread_data, av1_terminate_workers,
};
use crate::av1::encoder::external_partition::av1_ext_part_create;
use crate::av1::encoder::firstpass::av1_twopass_zero_stats;
use crate::av1::encoder::level::{av1_get_seq_level_idx, av1_get_target_seq_level_idx};
use crate::av1::encoder::lookahead::av1_lookahead_init;
use crate::av1::encoder::svc_layercontext::{
    av1_alloc_layer_context, av1_free_svc_cyclic_refresh, av1_init_layer_context,
    av1_set_svc_fixed_mode, av1_svc_check_reset_layer_rc_flag,
    av1_update_layer_context_change_config,
};
use crate::av1::encoder::types::*;
use crate::common::args_helper::{
    arg_match_helper, arg_parse_enum_helper, arg_parse_int_helper, arg_parse_list_helper,
    arg_parse_uint_helper,
};
use crate::platform::libm::log2;
use crate::platform::pthread_mutexattr_t;
use crate::types::*;
use libc::{free, malloc, memcpy, memmove, memset, snprintf, strcmp, strlen};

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
    pub vmaf_model_path: *const core::ffi::c_char,
    pub partition_info_path: *const core::ffi::c_char,
    pub enable_rate_guide_deltaq: u32,
    pub rate_distribution_info: *const core::ffi::c_char,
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
    pub film_grain_table_filename: *const core::ffi::c_char,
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
    pub ext_tile_debug: u32,
    pub sb_multipass_unit_test: u32,
    pub passes: i32,
    pub fwd_kf_dist: i32,
    pub loopfilter_control: LOOPFILTER_CONTROL,
    pub skip_postproc_filtering: u32,
    pub mode_ref_delta_enabled: i32,
    pub two_pass_output: *const core::ffi::c_char,
    pub second_pass_log: *const core::ffi::c_char,
    pub auto_intra_tools_off: i32,
    pub strict_level_conformance: i32,
    pub kf_max_pyr_height: i32,
    pub sb_qp_sweep: i32,
    pub screen_detection_mode: aom_screen_detection_mode,
    pub validate_hbd_input: u32,
    pub force_max_q: u32,
}
pub const CONFIG_AV1_HIGHBITDEPTH: i32 = 1;
#[inline]
extern "C-unwind" fn clamp(value: i32, low: i32, high: i32) -> i32 {
    return if value < low {
        low
    } else if value > high {
        high
    } else {
        value
    };
}
static mi_size_wide_log2: [u8; 22] = [
    0, 0, 1, 1, 1, 2, 2, 2, 3, 3, 3, 4, 4, 4, 5, 5, 0, 2, 1, 3, 2, 4,
];
static block_size_wide: [u8; 22] = [
    4, 4, 8, 8, 8, 16, 16, 16, 32, 32, 32, 64, 64, 64, 128, 128, 4, 16, 8, 32, 16, 64,
];
#[inline]
extern "C-unwind" fn valid_ref_frame_size(
    ref_width: i32,
    ref_height: i32,
    this_width: i32,
    this_height: i32,
) -> i32 {
    return (2 * this_width >= ref_width
        && 2 * this_height >= ref_height
        && this_width <= 16 * ref_width
        && this_height <= 16 * ref_height) as i32;
}
#[inline]
unsafe extern "C-unwind" fn get_ref_frame(
    cm: *mut AV1_COMMON,
    index: i32,
) -> *mut YV12_BUFFER_CONFIG {
    if index < 0 || index >= REF_FRAMES as i32 {
        return 0 as *mut YV12_BUFFER_CONFIG;
    }
    if ((*cm).ref_frame_map[index as usize]).is_null() {
        return 0 as *mut YV12_BUFFER_CONFIG;
    }
    return &raw mut (**((*cm).ref_frame_map).as_mut_ptr().offset(index as isize)).buf;
}
#[inline]
unsafe extern "C-unwind" fn frame_is_intra_only(cm: *const AV1_COMMON) -> i32 {
    return ((*cm).current_frame.frame_type as i32 == KEY_FRAME as i32
        || (*cm).current_frame.frame_type as i32 == INTRA_ONLY_FRAME as i32) as i32;
}
#[inline]
unsafe extern "C-unwind" fn get_ref_frame_map_idx(
    cm: *const AV1_COMMON,
    ref_frame: MV_REFERENCE_FRAME,
) -> i32 {
    return if ref_frame as i32 >= LAST_FRAME as i32 && ref_frame as i32 <= EXTREF_FRAME as i32 {
        (*cm).remapped_ref_idx[(ref_frame as i32 - LAST_FRAME as i32) as usize]
    } else {
        INVALID_IDX
    };
}
#[inline]
unsafe extern "C-unwind" fn get_ref_frame_buf(
    cm: *const AV1_COMMON,
    ref_frame: MV_REFERENCE_FRAME,
) -> *mut RefCntBuffer {
    let map_idx: i32 = get_ref_frame_map_idx(cm, ref_frame) as i32;
    return if map_idx != INVALID_IDX {
        (*cm).ref_frame_map[map_idx as usize]
    } else {
        0 as *mut RefCntBuffer
    };
}
#[inline]
extern "C-unwind" fn is_valid_seq_level_idx(seq_level_idx: AV1_LEVEL) -> i32 {
    return (seq_level_idx as i32 == SEQ_LEVEL_MAX as i32
        || (seq_level_idx as i32) < SEQ_LEVELS as i32
            && seq_level_idx as i32 != SEQ_LEVEL_2_2 as i32
            && seq_level_idx as i32 != SEQ_LEVEL_2_3 as i32
            && seq_level_idx as i32 != SEQ_LEVEL_3_2 as i32
            && seq_level_idx as i32 != SEQ_LEVEL_3_3 as i32
            && seq_level_idx as i32 != SEQ_LEVEL_4_2 as i32
            && seq_level_idx as i32 != SEQ_LEVEL_4_3 as i32
            && seq_level_idx as i32 != SEQ_LEVEL_7_0 as i32
            && seq_level_idx as i32 != SEQ_LEVEL_7_1 as i32
            && seq_level_idx as i32 != SEQ_LEVEL_7_2 as i32
            && seq_level_idx as i32 != SEQ_LEVEL_7_3 as i32
            && seq_level_idx as i32 != SEQ_LEVEL_8_0 as i32
            && seq_level_idx as i32 != SEQ_LEVEL_8_1 as i32
            && seq_level_idx as i32 != SEQ_LEVEL_8_2 as i32
            && seq_level_idx as i32 != SEQ_LEVEL_8_3 as i32) as i32;
}
#[inline]
unsafe extern "C-unwind" fn tf_dealloc_data(
    tf_data: *mut TemporalFilterData,
    is_high_bitdepth: i32,
) {
    if is_high_bitdepth != 0 {
        (*tf_data).pred = (((*tf_data).pred as usize) << 1) as *mut u16 as *mut u8;
    }
    aom_free((*tf_data).tmp_mbmi as *mut core::ffi::c_void);
    (*tf_data).tmp_mbmi = 0 as *mut MB_MODE_INFO;
    aom_free((*tf_data).accum as *mut core::ffi::c_void);
    (*tf_data).accum = 0 as *mut u32;
    aom_free((*tf_data).count as *mut core::ffi::c_void);
    (*tf_data).count = 0 as *mut u16;
    aom_free((*tf_data).pred as *mut core::ffi::c_void);
    (*tf_data).pred = 0 as *mut u8;
}
#[inline]
unsafe extern "C-unwind" fn tpl_dealloc_temp_buffers(tpl_tmp_buffers: *mut TplBuffers) {
    aom_free((*tpl_tmp_buffers).predictor8 as *mut core::ffi::c_void);
    (*tpl_tmp_buffers).predictor8 = 0 as *mut u8;
    aom_free((*tpl_tmp_buffers).src_diff as *mut core::ffi::c_void);
    (*tpl_tmp_buffers).src_diff = 0 as *mut i16;
    aom_free((*tpl_tmp_buffers).coeff as *mut core::ffi::c_void);
    (*tpl_tmp_buffers).coeff = 0 as *mut tran_low_t;
    aom_free((*tpl_tmp_buffers).qcoeff as *mut core::ffi::c_void);
    (*tpl_tmp_buffers).qcoeff = 0 as *mut tran_low_t;
    aom_free((*tpl_tmp_buffers).dqcoeff as *mut core::ffi::c_void);
    (*tpl_tmp_buffers).dqcoeff = 0 as *mut tran_low_t;
}
#[inline]
unsafe extern "C-unwind" fn timebase_units_to_ticks(
    timestamp_ratio: *const aom_rational64_t,
    n: i64,
) -> i64 {
    return n * (*timestamp_ratio).num / (*timestamp_ratio).den as i64;
}
#[inline]
unsafe extern "C-unwind" fn ticks_to_timebase_units(
    timestamp_ratio: *const aom_rational64_t,
    n: i64,
) -> i64 {
    let mut round: i64 = (*timestamp_ratio).num / 2 as i64;
    if round > 0 as i64 {
        round -= 1;
    }
    return (n * (*timestamp_ratio).den as i64 + round) / (*timestamp_ratio).num;
}
#[inline]
unsafe extern "C-unwind" fn is_stat_generation_stage(cpi: *const AV1_COMP) -> i32 {
    if cfg!(debug_assertions) as i32 != 0
        && !(!((*cpi).compressor_stage as i32 == LAP_STAGE as i32)
            || (*cpi).oxcf.pass as u32 == AOM_RC_ONE_PASS as i32 as u32
                && (*(*cpi).ppi).lap_enabled != 0)
    {
        crate::platform::ferrisma_assert_fail(
            b"IMPLIES(cpi->compressor_stage == LAP_STAGE, cpi->oxcf.pass == AOM_RC_ONE_PASS && cpi->ppi->lap_enabled)\0"
                as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encoder.h\0" as *const u8
                as *const core::ffi::c_char,
            4142 as u32,
            (::core::mem::transmute::<
                [u8; 25],
                [core::ffi::c_char; 25],
            >(*b"is_stat_generation_stage\0"))
                .as_ptr(),
        );
    } else {
    };
    return ((*cpi).oxcf.pass as u32 == AOM_RC_FIRST_PASS as i32 as u32
        || (*cpi).compressor_stage as i32 == LAP_STAGE as i32) as i32;
}
#[inline]
unsafe extern "C-unwind" fn is_stat_consumption_stage_twopass(cpi: *const AV1_COMP) -> i32 {
    return ((*cpi).oxcf.pass as u32 >= AOM_RC_SECOND_PASS as i32 as u32) as i32;
}
#[inline]
unsafe extern "C-unwind" fn is_stat_consumption_stage(cpi: *const AV1_COMP) -> i32 {
    return (is_stat_consumption_stage_twopass(cpi) != 0
        || (*cpi).oxcf.pass as u32 == AOM_RC_ONE_PASS as i32 as u32
            && (*cpi).compressor_stage as i32 == ENCODE_STAGE as i32
            && (*(*cpi).ppi).lap_enabled != 0
            && (*cpi).oxcf.mode as i32 != REALTIME as i32) as i32;
}
#[inline]
unsafe extern "C-unwind" fn has_no_stats_stage(cpi: *const AV1_COMP) -> i32 {
    if cfg!(debug_assertions) as i32 != 0
        && !((*(*cpi).ppi).lap_enabled != 0
            || (*cpi).compressor_stage as i32 == ENCODE_STAGE as i32)
    {
        crate::platform::ferrisma_assert_fail(
            b"IMPLIES(!cpi->ppi->lap_enabled, cpi->compressor_stage == ENCODE_STAGE)\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encoder.h\0" as *const u8 as *const core::ffi::c_char,
            4176 as u32,
            (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(*b"has_no_stats_stage\0"))
                .as_ptr(),
        );
    } else {
    };
    return ((*cpi).oxcf.pass as u32 == AOM_RC_ONE_PASS as i32 as u32
        && ((*(*cpi).ppi).lap_enabled == 0 || (*cpi).oxcf.mode as i32 == REALTIME as i32))
        as i32;
}
#[inline]
unsafe extern "C-unwind" fn is_one_pass_rt_lag_params(cpi: *const AV1_COMP) -> i32 {
    return ((*cpi).oxcf.pass as u32 == AOM_RC_ONE_PASS as i32 as u32
        && (*cpi).oxcf.gf_cfg.lag_in_frames > 0
        && (*cpi).oxcf.mode as i32 == REALTIME as i32) as i32;
}
#[inline]
unsafe extern "C-unwind" fn is_one_pass_rt_params(cpi: *const AV1_COMP) -> i32 {
    return (has_no_stats_stage(cpi) != 0
        && (*cpi).oxcf.gf_cfg.lag_in_frames == 0
        && ((*cpi).oxcf.mode as i32 == REALTIME as i32 || (*cpi).svc.number_spatial_layers > 1))
        as i32;
}
#[inline]
extern "C-unwind" fn get_stats_buf_size(num_lap_buffer: i32, num_lag_buffer: i32) -> i32 {
    if num_lap_buffer > 0 {
        return if num_lap_buffer + 1 > 16 + 1 {
            num_lap_buffer + 1
        } else {
            16 + 1
        };
    }
    return num_lag_buffer;
}
#[inline]
unsafe extern "C-unwind" fn yuvconfig2image(
    img: *mut aom_image_t,
    yv12: *const YV12_BUFFER_CONFIG,
    user_priv: *mut core::ffi::c_void,
) {
    let mut bps: i32 = 0;
    if (*yv12).subsampling_y == 0 {
        if (*yv12).subsampling_x == 0 {
            (*img).fmt = AOM_IMG_FMT_I444;
            bps = 24;
        } else {
            (*img).fmt = AOM_IMG_FMT_I422;
            bps = 16;
        }
    } else {
        (*img).fmt = AOM_IMG_FMT_I420;
        bps = 12;
    }
    (*img).cp = (*yv12).color_primaries;
    (*img).tc = (*yv12).transfer_characteristics;
    (*img).mc = (*yv12).matrix_coefficients;
    (*img).monochrome = (*yv12).monochrome as i32;
    (*img).csp = (*yv12).chroma_sample_position;
    (*img).range = (*yv12).color_range;
    (*img).bit_depth = 8 as u32;
    (*img).w = (*yv12).c2rust_unnamed.c2rust_unnamed.y_width as u32;
    (*img).h = (*yv12).c2rust_unnamed_0.c2rust_unnamed.y_height as u32;
    (*img).d_w = (*yv12).c2rust_unnamed_1.c2rust_unnamed.y_crop_width as u32;
    (*img).d_h = (*yv12).c2rust_unnamed_2.c2rust_unnamed.y_crop_height as u32;
    (*img).r_w = (*yv12).render_width as u32;
    (*img).r_h = (*yv12).render_height as u32;
    (*img).x_chroma_shift = (*yv12).subsampling_x as u32;
    (*img).y_chroma_shift = (*yv12).subsampling_y as u32;
    (*img).planes[AOM_PLANE_Y as usize] =
        (*yv12).c2rust_unnamed_4.c2rust_unnamed.y_buffer as *mut u8;
    (*img).planes[AOM_PLANE_U as usize] =
        (*yv12).c2rust_unnamed_4.c2rust_unnamed.u_buffer as *mut u8;
    (*img).planes[AOM_PLANE_V as usize] =
        (*yv12).c2rust_unnamed_4.c2rust_unnamed.v_buffer as *mut u8;
    (*img).stride[AOM_PLANE_Y as usize] = (*yv12).c2rust_unnamed_3.c2rust_unnamed.y_stride;
    (*img).stride[AOM_PLANE_U as usize] = (*yv12).c2rust_unnamed_3.c2rust_unnamed.uv_stride;
    (*img).stride[AOM_PLANE_V as usize] = (*yv12).c2rust_unnamed_3.c2rust_unnamed.uv_stride;
    if (*yv12).flags & YV12_FLAG_HIGHBITDEPTH != 0 {
        bps *= 2;
        (*img).fmt = ((*img).fmt as u32 | AOM_IMG_FMT_HIGHBITDEPTH as u32) as aom_img_fmt_t;
        (*img).bit_depth = (*yv12).bit_depth;
        (*img).planes[AOM_PLANE_Y as usize] = (((*yv12).c2rust_unnamed_4.c2rust_unnamed.y_buffer
            as usize)
            << 1) as *mut u16 as *mut u8 as *mut u8;
        (*img).planes[AOM_PLANE_U as usize] = (((*yv12).c2rust_unnamed_4.c2rust_unnamed.u_buffer
            as usize)
            << 1) as *mut u16 as *mut u8 as *mut u8;
        (*img).planes[AOM_PLANE_V as usize] = (((*yv12).c2rust_unnamed_4.c2rust_unnamed.v_buffer
            as usize)
            << 1) as *mut u16 as *mut u8 as *mut u8;
        (*img).stride[AOM_PLANE_Y as usize] = 2 * (*yv12).c2rust_unnamed_3.c2rust_unnamed.y_stride;
        (*img).stride[AOM_PLANE_U as usize] = 2 * (*yv12).c2rust_unnamed_3.c2rust_unnamed.uv_stride;
        (*img).stride[AOM_PLANE_V as usize] = 2 * (*yv12).c2rust_unnamed_3.c2rust_unnamed.uv_stride;
    }
    (*img).bps = bps;
    (*img).user_priv = user_priv;
    (*img).img_data = (*yv12).buffer_alloc as *mut u8;
    (*img).img_data_owner = 0;
    (*img).self_allocd = 0;
    (*img).sz = (*yv12).frame_size;
    if cfg!(debug_assertions) as i32 != 0 && !((*yv12).metadata).is_null() {
        crate::platform::ferrisma_assert_fail(
            b"!yv12->metadata\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/av1_iface_common.h\0" as *const u8 as *const core::ffi::c_char,
            82 as u32,
            (::core::mem::transmute::<[u8; 16], [core::ffi::c_char; 16]>(*b"yuvconfig2image\0"))
                .as_ptr(),
        );
    } else {
    };
    (*img).metadata = 0 as *mut aom_metadata_array_t;
}
#[inline]
unsafe extern "C-unwind" fn image2yuvconfig(
    img: *const aom_image_t,
    yv12: *mut YV12_BUFFER_CONFIG,
) -> aom_codec_err_t {
    (*yv12).c2rust_unnamed_4.c2rust_unnamed.y_buffer =
        (*img).planes[AOM_PLANE_Y as usize] as *mut u8;
    (*yv12).c2rust_unnamed_4.c2rust_unnamed.u_buffer =
        (*img).planes[AOM_PLANE_U as usize] as *mut u8;
    (*yv12).c2rust_unnamed_4.c2rust_unnamed.v_buffer =
        (*img).planes[AOM_PLANE_V as usize] as *mut u8;
    (*yv12).c2rust_unnamed_1.c2rust_unnamed.y_crop_width = (*img).d_w as i32;
    (*yv12).c2rust_unnamed_2.c2rust_unnamed.y_crop_height = (*img).d_h as i32;
    (*yv12).render_width = (*img).r_w as i32;
    (*yv12).render_height = (*img).r_h as i32;
    (*yv12).c2rust_unnamed.c2rust_unnamed.y_width = (*img).w as i32;
    (*yv12).c2rust_unnamed_0.c2rust_unnamed.y_height = (*img).h as i32;
    (*yv12).c2rust_unnamed.c2rust_unnamed.uv_width =
        (((*yv12).c2rust_unnamed.c2rust_unnamed.y_width as u32).wrapping_add((*img).x_chroma_shift)
            >> (*img).x_chroma_shift) as i32;
    (*yv12).c2rust_unnamed_0.c2rust_unnamed.uv_height =
        (((*yv12).c2rust_unnamed_0.c2rust_unnamed.y_height as u32)
            .wrapping_add((*img).y_chroma_shift)
            >> (*img).y_chroma_shift) as i32;
    (*yv12).c2rust_unnamed_1.c2rust_unnamed.uv_crop_width =
        (((*yv12).c2rust_unnamed_1.c2rust_unnamed.y_crop_width as u32)
            .wrapping_add((*img).x_chroma_shift)
            >> (*img).x_chroma_shift) as i32;
    (*yv12).c2rust_unnamed_2.c2rust_unnamed.uv_crop_height =
        (((*yv12).c2rust_unnamed_2.c2rust_unnamed.y_crop_height as u32)
            .wrapping_add((*img).y_chroma_shift)
            >> (*img).y_chroma_shift) as i32;
    (*yv12).c2rust_unnamed_3.c2rust_unnamed.y_stride = (*img).stride[AOM_PLANE_Y as usize];
    (*yv12).c2rust_unnamed_3.c2rust_unnamed.uv_stride = (*img).stride[AOM_PLANE_U as usize];
    (*yv12).color_primaries = (*img).cp;
    (*yv12).transfer_characteristics = (*img).tc;
    (*yv12).matrix_coefficients = (*img).mc;
    (*yv12).monochrome = (*img).monochrome as u8;
    (*yv12).chroma_sample_position = (*img).csp;
    (*yv12).color_range = (*img).range;
    if (*img).fmt as u32 & AOM_IMG_FMT_HIGHBITDEPTH as u32 != 0 {
        (*yv12).c2rust_unnamed_4.c2rust_unnamed.y_buffer =
            ((*yv12).c2rust_unnamed_4.c2rust_unnamed.y_buffer as usize >> 1) as *mut u8;
        (*yv12).c2rust_unnamed_4.c2rust_unnamed.u_buffer =
            ((*yv12).c2rust_unnamed_4.c2rust_unnamed.u_buffer as usize >> 1) as *mut u8;
        (*yv12).c2rust_unnamed_4.c2rust_unnamed.v_buffer =
            ((*yv12).c2rust_unnamed_4.c2rust_unnamed.v_buffer as usize >> 1) as *mut u8;
        (*yv12).c2rust_unnamed_3.c2rust_unnamed.y_stride >>= 1;
        (*yv12).c2rust_unnamed_3.c2rust_unnamed.uv_stride >>= 1;
        (*yv12).flags = YV12_FLAG_HIGHBITDEPTH;
    } else {
        (*yv12).flags = 0;
    }
    let border: i32 = ((*yv12).c2rust_unnamed_3.c2rust_unnamed.y_stride
        - (((*img).w).wrapping_add(31 as u32) & !(31 as u32)) as i32)
        / 2;
    (*yv12).border = if border < 0 { 0 } else { border };
    (*yv12).subsampling_x = (*img).x_chroma_shift as i32;
    (*yv12).subsampling_y = (*img).y_chroma_shift as i32;
    (*yv12).metadata = (*img).metadata;
    return AOM_CODEC_OK;
}
#[inline]
unsafe extern "C-unwind" fn av1_dealloc_mb_data(mb: *mut macroblock, num_planes: i32) {
    aom_free((*mb).txfm_search_info.mb_rd_record as *mut core::ffi::c_void);
    (*mb).txfm_search_info.mb_rd_record = 0 as *mut MB_RD_RECORD;
    aom_free((*mb).inter_modes_info as *mut core::ffi::c_void);
    (*mb).inter_modes_info = 0 as *mut inter_modes_info;
    av1_dealloc_src_diff_buf(mb, num_planes);
    aom_free((*mb).e_mbd.seg_mask as *mut core::ffi::c_void);
    (*mb).e_mbd.seg_mask = 0 as *mut u8;
    aom_free((*mb).winner_mode_stats as *mut core::ffi::c_void);
    (*mb).winner_mode_stats = 0 as *mut WinnerModeStats;
    aom_free((*mb).dqcoeff_buf as *mut core::ffi::c_void);
    (*mb).dqcoeff_buf = 0 as *mut tran_low_t;
}
#[inline]
unsafe extern "C-unwind" fn restore_cdef_coding_context(dst: *mut CdefInfo, src: *const CdefInfo) {
    (*dst).cdef_bits = (*src).cdef_bits;
    (*dst).cdef_damping = (*src).cdef_damping;
    memcpy(
        ((*dst).cdef_strengths).as_mut_ptr() as *mut core::ffi::c_void,
        ((*src).cdef_strengths).as_ptr() as *const core::ffi::c_void,
        ::core::mem::size_of::<[i32; 16]>() as usize,
    );
    memcpy(
        ((*dst).cdef_uv_strengths).as_mut_ptr() as *mut core::ffi::c_void,
        ((*src).cdef_uv_strengths).as_ptr() as *const core::ffi::c_void,
        ::core::mem::size_of::<[i32; 16]>() as usize,
    );
    (*dst).nb_cdef_strengths = (*src).nb_cdef_strengths;
}
#[inline]
unsafe extern "C-unwind" fn restore_extra_coding_context(cpi: *mut AV1_COMP) {
    let cc: *mut CODING_CONTEXT = &raw mut (*cpi).coding_context;
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    (*cm).lf = (*cc).lf;
    restore_cdef_coding_context(&raw mut (*cm).cdef_info, &raw mut (*cc).cdef_info);
    (*cpi).rc = (*cc).rc;
    (*(*cpi).ppi).mv_stats = (*cc).mv_stats;
    (*cpi).common.current_frame.frame_number = (*cc).frame_number;
    (*cpi).frame_index_set = (*cc).frame_index_set;
}
#[inline]
unsafe extern "C-unwind" fn release_scaled_references(cpi: *mut AV1_COMP) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let refresh_golden: bool = if (*cpi).refresh_frame.golden_frame as i32 != 0 {
        1
    } else {
        0
    } != 0;
    let mut release_golden: bool = 1 != 0;
    let mut i: i32 = 0;
    while i < INTER_REFS_PER_FRAME as i32 {
        let buf: *mut RefCntBuffer = (*cpi).scaled_ref_buf[i as usize];
        let golden_ref: i32 = (i == GOLDEN_FRAME as i32 - 1) as i32;
        if golden_ref != 0
            && is_one_pass_rt_params(cpi) != 0
            && (*(*cpi).ppi).use_svc == 0
            && !buf.is_null()
        {
            let ref_0: *const RefCntBuffer =
                get_ref_frame_buf(cm, GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME);
            let same_resoln: bool = (*buf).buf.c2rust_unnamed_1.c2rust_unnamed.y_crop_width
                == (*ref_0).buf.c2rust_unnamed_1.c2rust_unnamed.y_crop_width
                && (*buf).buf.c2rust_unnamed_2.c2rust_unnamed.y_crop_height
                    == (*ref_0).buf.c2rust_unnamed_2.c2rust_unnamed.y_crop_height;
            release_golden = refresh_golden as i32 != 0 || same_resoln as i32 != 0;
        }
        if !buf.is_null() && (golden_ref == 0 || golden_ref != 0 && release_golden as i32 != 0) {
            (*buf).ref_count -= 1;
            (*cpi).scaled_ref_buf[i as usize] = 0 as *mut RefCntBuffer;
        }
        i += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn restore_all_coding_context(cpi: *mut AV1_COMP) {
    restore_extra_coding_context(cpi);
    if frame_is_intra_only(&raw mut (*cpi).common) == 0 {
        release_scaled_references(cpi);
    }
}
#[inline]
extern "C-unwind" fn av1_get_enc_border_size(
    resize: bool,
    all_intra: bool,
    sb_size: BLOCK_SIZE,
) -> i32 {
    if resize {
        return AOM_BORDER_IN_PIXELS;
    }
    if all_intra {
        return AOM_ENC_ALLINTRA_BORDER;
    }
    return block_size_wide[sb_size as usize] as i32 + 32;
}
#[inline]
unsafe extern "C-unwind" fn av1_is_resize_needed(oxcf: *const AV1EncoderConfig) -> bool {
    let resize_cfg: *const ResizeCfg = &(*oxcf).resize_cfg;
    let superres_cfg: *const SuperResCfg = &(*oxcf).superres_cfg;
    return (*resize_cfg).resize_mode as i32 != 0 || (*superres_cfg).superres_mode as u32 != 0;
}
#[inline]
unsafe extern "C-unwind" fn gm_dealloc_data(gm_data: *mut GlobalMotionData) {
    aom_free((*gm_data).segment_map as *mut core::ffi::c_void);
    (*gm_data).segment_map = 0 as *mut u8;
    let mut m: i32 = 0;
    while m < RANSAC_NUM_MOTIONS {
        aom_free((*gm_data).motion_models[m as usize].inliers as *mut core::ffi::c_void);
        (*gm_data).motion_models[m as usize].inliers = 0 as *mut i32;
        m += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn release_obmc_buffers(obmc_buffer: *mut OBMCBuffer) {
    aom_free((*obmc_buffer).mask as *mut core::ffi::c_void);
    aom_free((*obmc_buffer).above_pred as *mut core::ffi::c_void);
    aom_free((*obmc_buffer).left_pred as *mut core::ffi::c_void);
    aom_free((*obmc_buffer).wsrc as *mut core::ffi::c_void);
    (*obmc_buffer).mask = 0 as *mut i32;
    (*obmc_buffer).above_pred = 0 as *mut u8;
    (*obmc_buffer).left_pred = 0 as *mut u8;
    (*obmc_buffer).wsrc = 0 as *mut i32;
}
#[inline]
unsafe extern "C-unwind" fn release_compound_type_rd_buffers(bufs: *mut CompoundTypeRdBuffers) {
    aom_free((*bufs).pred0 as *mut core::ffi::c_void);
    aom_free((*bufs).pred1 as *mut core::ffi::c_void);
    aom_free((*bufs).residual1 as *mut core::ffi::c_void);
    aom_free((*bufs).diff10 as *mut core::ffi::c_void);
    aom_free((*bufs).tmp_best_mask_buf as *mut core::ffi::c_void);
    memset(
        bufs as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<CompoundTypeRdBuffers>() as usize,
    );
}
#[inline]
unsafe extern "C-unwind" fn free_thread_data(ppi: *mut AV1_PRIMARY) {
    let p_mt_info: *mut PrimaryMultiThreadInfo = &raw mut (*ppi).p_mt_info;
    let num_tf_workers: i32 =
        if (*p_mt_info).num_mod_workers[MOD_TF as i32 as usize] < (*p_mt_info).num_workers {
            (*p_mt_info).num_mod_workers[MOD_TF as i32 as usize]
        } else {
            (*p_mt_info).num_workers
        };
    let num_tpl_workers: i32 =
        if (*p_mt_info).num_mod_workers[MOD_TPL as i32 as usize] < (*p_mt_info).num_workers {
            (*p_mt_info).num_mod_workers[MOD_TPL as i32 as usize]
        } else {
            (*p_mt_info).num_workers
        };
    let is_highbitdepth: i32 = (*ppi).seq_params.use_highbitdepth as i32;
    let num_planes: i32 = if (*ppi).seq_params.monochrome as i32 != 0 {
        1
    } else {
        MAX_MB_PLANE
    };
    let mut t: i32 = 1;
    while t < (*p_mt_info).num_workers {
        let thread_data: *mut EncWorkerData =
            &raw mut *((*p_mt_info).tile_thr_data).offset(t as isize) as *mut EncWorkerData;
        (*thread_data).td = (*thread_data).original_td;
        let td: *mut ThreadData = (*thread_data).td as *mut ThreadData;
        if !td.is_null() {
            aom_free((*td).tctx as *mut core::ffi::c_void);
            aom_free((*td).palette_buffer as *mut core::ffi::c_void);
            aom_free((*td).tmp_conv_dst as *mut core::ffi::c_void);
            aom_free((*td).upsample_pred as *mut core::ffi::c_void);
            release_compound_type_rd_buffers(&raw mut (*td).comp_rd_buffer);
            let mut j: i32 = 0;
            while j < 2 {
                aom_free((*td).tmp_pred_bufs[j as usize] as *mut core::ffi::c_void);
                j += 1;
            }
            aom_free((*td).pixel_gradient_info as *mut core::ffi::c_void);
            aom_free((*td).src_var_info_of_4x4_sub_blocks as *mut core::ffi::c_void);
            release_obmc_buffers(&raw mut (*td).obmc_buffer);
            aom_free((*td).vt64x64 as *mut core::ffi::c_void);
            let mut x: i32 = 0;
            while x < 2 {
                aom_free((*td).hash_value_buffer[x as usize] as *mut core::ffi::c_void);
                (*td).hash_value_buffer[x as usize] = 0 as *mut u32;
                x += 1;
            }
            aom_free((*td).mv_costs_alloc as *mut core::ffi::c_void);
            (*td).mv_costs_alloc = 0 as *mut MvCosts;
            aom_free((*td).dv_costs_alloc as *mut core::ffi::c_void);
            (*td).dv_costs_alloc = 0 as *mut IntraBCMVCosts;
            aom_free((*td).counts as *mut core::ffi::c_void);
            av1_free_pmc((*td).firstpass_ctx, num_planes);
            (*td).firstpass_ctx = 0 as *mut PICK_MODE_CONTEXT;
            av1_free_shared_coeff_buffer(&raw mut (*td).shared_coeff_buf);
            av1_free_sms_tree(td as *mut ThreadData);
            if t < num_tf_workers {
                tf_dealloc_data(&raw mut (*td).tf_data, is_highbitdepth);
            }
            if t < num_tpl_workers {
                tpl_dealloc_temp_buffers(&raw mut (*td).tpl_tmp_buffers);
            }
            gm_dealloc_data(&raw mut (*td).gm_data);
            av1_dealloc_mb_data(&raw mut (*td).mb, num_planes);
            aom_free((*td).mb.sb_stats_cache as *mut core::ffi::c_void);
            (*td).mb.sb_stats_cache = 0 as *mut SB_FIRST_PASS_STATS;
            aom_free((*td).mb.sb_fp_stats as *mut core::ffi::c_void);
            (*td).mb.sb_fp_stats = 0 as *mut SB_FIRST_PASS_STATS;
            av1_free_pc_tree_recursive(
                (*td).pc_root,
                num_planes,
                0,
                0,
                SEARCH_PARTITION as i32 as PARTITION_SEARCH_TYPE,
            );
            (*td).pc_root = 0 as *mut PC_TREE;
            av1_dealloc_mb_wiener_var_pred_buf(td);
            aom_free(td as *mut core::ffi::c_void);
            (*thread_data).td = 0 as *mut ThreadData;
            (*thread_data).original_td = 0 as *mut ThreadData;
        }
        t += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn check_reset_rc_flag(cpi: *mut AV1_COMP) {
    let rc: *mut RATE_CONTROL = &raw mut (*cpi).rc;
    let p_rc: *mut PRIMARY_RATE_CONTROL = &raw mut (*(*cpi).ppi).p_rc;
    if (*cpi).common.current_frame.frame_number > (*cpi).svc.number_spatial_layers as u32 {
        if (*(*cpi).ppi).use_svc != 0 {
            av1_svc_check_reset_layer_rc_flag(cpi as *mut AV1_COMP);
        } else if (*rc).avg_frame_bandwidth / 3 > (*rc).prev_avg_frame_bandwidth >> 1
            || (*rc).avg_frame_bandwidth < (*rc).prev_avg_frame_bandwidth >> 1
        {
            (*rc).rc_1_frame = 0;
            (*rc).rc_2_frame = 0;
            (*p_rc).bits_off_target = (*p_rc).optimal_buffer_level;
            (*p_rc).buffer_level = (*p_rc).optimal_buffer_level;
        }
    }
}
#[inline]
unsafe extern "C-unwind" fn set_primary_rc_buffer_sizes(
    oxcf: *const AV1EncoderConfig,
    ppi: *mut AV1_PRIMARY,
) {
    let p_rc: *mut PRIMARY_RATE_CONTROL = &raw mut (*ppi).p_rc;
    let rc_cfg: *const RateControlCfg = &(*oxcf).rc_cfg;
    let bandwidth: i64 = (*rc_cfg).target_bandwidth;
    let starting: i64 = (*rc_cfg).starting_buffer_level_ms;
    let optimal: i64 = (*rc_cfg).optimal_buffer_level_ms;
    let maximum: i64 = (*rc_cfg).maximum_buffer_size_ms;
    (*p_rc).starting_buffer_level = starting * bandwidth / 1000 as i64;
    (*p_rc).optimal_buffer_level = if optimal == 0 as i64 {
        bandwidth / 8 as i64
    } else {
        optimal * bandwidth / 1000 as i64
    };
    (*p_rc).maximum_buffer_size = if maximum == 0 as i64 {
        bandwidth / 8 as i64
    } else {
        maximum * bandwidth / 1000 as i64
    };
    (*p_rc).bits_off_target = if (*p_rc).bits_off_target < (*p_rc).maximum_buffer_size {
        (*p_rc).bits_off_target
    } else {
        (*p_rc).maximum_buffer_size
    };
    (*p_rc).buffer_level = if (*p_rc).buffer_level < (*p_rc).maximum_buffer_size {
        (*p_rc).buffer_level
    } else {
        (*p_rc).maximum_buffer_size
    };
}
static mut default_extra_cfg: av1_extracfg = {
    let init = av1_extracfg {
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
        vmaf_model_path: b"/usr/local/share/model/vmaf_v0.6.1.json\0" as *const u8
            as *const core::ffi::c_char,
        partition_info_path: b".\0" as *const u8 as *const core::ffi::c_char,
        enable_rate_guide_deltaq: 0,
        rate_distribution_info: b"./rate_map.txt\0" as *const u8 as *const core::ffi::c_char,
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
        film_grain_table_filename: 0 as *const core::ffi::c_char,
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
        noise_level: 0 as f32,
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
        target_seq_level_idx: [
            SEQ_LEVEL_MAX as i32 as AV1_LEVEL,
            SEQ_LEVEL_MAX as i32 as AV1_LEVEL,
            SEQ_LEVEL_MAX as i32 as AV1_LEVEL,
            SEQ_LEVEL_MAX as i32 as AV1_LEVEL,
            SEQ_LEVEL_MAX as i32 as AV1_LEVEL,
            SEQ_LEVEL_MAX as i32 as AV1_LEVEL,
            SEQ_LEVEL_MAX as i32 as AV1_LEVEL,
            SEQ_LEVEL_MAX as i32 as AV1_LEVEL,
            SEQ_LEVEL_MAX as i32 as AV1_LEVEL,
            SEQ_LEVEL_MAX as i32 as AV1_LEVEL,
            SEQ_LEVEL_MAX as i32 as AV1_LEVEL,
            SEQ_LEVEL_MAX as i32 as AV1_LEVEL,
            SEQ_LEVEL_MAX as i32 as AV1_LEVEL,
            SEQ_LEVEL_MAX as i32 as AV1_LEVEL,
            SEQ_LEVEL_MAX as i32 as AV1_LEVEL,
            SEQ_LEVEL_MAX as i32 as AV1_LEVEL,
            SEQ_LEVEL_MAX as i32 as AV1_LEVEL,
            SEQ_LEVEL_MAX as i32 as AV1_LEVEL,
            SEQ_LEVEL_MAX as i32 as AV1_LEVEL,
            SEQ_LEVEL_MAX as i32 as AV1_LEVEL,
            SEQ_LEVEL_MAX as i32 as AV1_LEVEL,
            SEQ_LEVEL_MAX as i32 as AV1_LEVEL,
            SEQ_LEVEL_MAX as i32 as AV1_LEVEL,
            SEQ_LEVEL_MAX as i32 as AV1_LEVEL,
            SEQ_LEVEL_MAX as i32 as AV1_LEVEL,
            SEQ_LEVEL_MAX as i32 as AV1_LEVEL,
            SEQ_LEVEL_MAX as i32 as AV1_LEVEL,
            SEQ_LEVEL_MAX as i32 as AV1_LEVEL,
            SEQ_LEVEL_MAX as i32 as AV1_LEVEL,
            SEQ_LEVEL_MAX as i32 as AV1_LEVEL,
            SEQ_LEVEL_MAX as i32 as AV1_LEVEL,
            SEQ_LEVEL_MAX as i32 as AV1_LEVEL,
        ],
        tier_mask: 0,
        min_cr: 0,
        coeff_cost_upd_freq: COST_UPD_SB,
        mode_cost_upd_freq: COST_UPD_SB,
        mv_cost_upd_freq: COST_UPD_SB,
        dv_cost_upd_freq: COST_UPD_SB,
        ext_tile_debug: 0,
        sb_multipass_unit_test: 0,
        passes: -1,
        fwd_kf_dist: -1,
        loopfilter_control: LOOPFILTER_ALL,
        skip_postproc_filtering: 0,
        mode_ref_delta_enabled: 1,
        two_pass_output: 0 as *const core::ffi::c_char,
        second_pass_log: 0 as *const core::ffi::c_char,
        auto_intra_tools_off: 0,
        strict_level_conformance: 0,
        kf_max_pyr_height: -1,
        sb_qp_sweep: 0,
        screen_detection_mode: AOM_SCREEN_DETECTION_STANDARD,
        validate_hbd_input: 1,
        force_max_q: 0,
    };
    init
};
#[inline]
extern "C-unwind" fn gcd(mut a: i64, mut b: i32) -> i32 {
    let mut remainder: i32 = 0;
    while b > 0 {
        remainder = (a % b as i64) as i32;
        a = b as i64;
        b = remainder;
    }
    return a as i32;
}
unsafe extern "C-unwind" fn reduce_ratio(ratio: *mut aom_rational64_t) {
    let denom: i32 = gcd((*ratio).num, (*ratio).den) as i32;
    (*ratio).num /= denom as i64;
    (*ratio).den /= denom;
}
unsafe extern "C-unwind" fn update_error_state(
    ctx: *mut aom_codec_alg_priv,
    error: *const aom_internal_error_info,
) -> aom_codec_err_t {
    let res: aom_codec_err_t = (*error).error_code;
    if res as u32 != AOM_CODEC_OK as i32 as u32 {
        (*ctx).base.err_detail = if (*error).has_detail != 0 {
            ((*error).detail).as_ptr()
        } else {
            0 as *const core::ffi::c_char
        };
    }
    return res;
}
unsafe extern "C-unwind" fn allocate_and_set_string(
    src: *const core::ffi::c_char,
    default_src: *const core::ffi::c_char,
    dst: *mut *const core::ffi::c_char,
    err_detail: *mut core::ffi::c_char,
) -> aom_codec_err_t {
    if src.is_null() {
        snprintf(
            err_detail,
            ARG_ERR_MSG_MAX_LEN as usize,
            b"Null pointer given to a string parameter.\0" as *const u8 as *const core::ffi::c_char,
        );
        return AOM_CODEC_INVALID_PARAM;
    }
    if !(*dst).is_null() && strcmp(src, *dst) == 0 {
        return AOM_CODEC_OK;
    }
    if *dst != default_src {
        aom_free(*dst as *mut core::ffi::c_void);
    }
    if !default_src.is_null() && strcmp(src, default_src) == 0 {
        *dst = default_src;
    } else {
        let len: usize = (strlen(src)).wrapping_add(1 as usize);
        let tmp: *mut core::ffi::c_char =
            aom_malloc(len.wrapping_mul(::core::mem::size_of::<core::ffi::c_char>() as usize))
                as *mut core::ffi::c_char;
        if tmp.is_null() {
            snprintf(
                err_detail,
                ARG_ERR_MSG_MAX_LEN as usize,
                b"Failed to allocate memory for copying parameters.\0" as *const u8
                    as *const core::ffi::c_char,
            );
            return AOM_CODEC_MEM_ERROR;
        }
        memcpy(
            tmp as *mut core::ffi::c_void,
            src as *const core::ffi::c_void,
            len,
        );
        *dst = tmp;
    }
    return AOM_CODEC_OK;
}
unsafe extern "C-unwind" fn validate_config(
    ctx: *mut aom_codec_alg_priv,
    cfg: *const aom_codec_enc_cfg_t,
    extra_cfg: *const av1_extracfg,
) -> aom_codec_err_t {
    if !((*cfg).g_w >= 1 as u32 && (*cfg).g_w <= 65536 as u32) {
        (*ctx).base.err_detail =
            b"g_w out of range [1..65536]\0" as *const u8 as *const core::ffi::c_char;
        return AOM_CODEC_INVALID_PARAM;
    }
    if !((*cfg).g_h >= 1 as u32 && (*cfg).g_h <= 65536 as u32) {
        (*ctx).base.err_detail =
            b"g_h out of range [1..65536]\0" as *const u8 as *const core::ffi::c_char;
        return AOM_CODEC_INVALID_PARAM;
    }
    if !((*cfg).g_forced_max_frame_width <= 65536 as u32) {
        (*ctx).base.err_detail = b"g_forced_max_frame_width out of range [..65536]\0" as *const u8
            as *const core::ffi::c_char;
        return AOM_CODEC_INVALID_PARAM;
    }
    if !((*cfg).g_forced_max_frame_height <= 65536 as u32) {
        (*ctx).base.err_detail = b"g_forced_max_frame_height out of range [..65536]\0" as *const u8
            as *const core::ffi::c_char;
        return AOM_CODEC_INVALID_PARAM;
    }
    if (*cfg).g_forced_max_frame_width != 0 {
        if !((*cfg).g_w <= (*cfg).g_forced_max_frame_width) {
            (*ctx).base.err_detail = b"g_w out of range [..cfg->g_forced_max_frame_width]\0"
                as *const u8 as *const core::ffi::c_char;
            return AOM_CODEC_INVALID_PARAM;
        }
    }
    if (*cfg).g_forced_max_frame_height != 0 {
        if !((*cfg).g_h <= (*cfg).g_forced_max_frame_height) {
            (*ctx).base.err_detail = b"g_h out of range [..cfg->g_forced_max_frame_height]\0"
                as *const u8 as *const core::ffi::c_char;
            return AOM_CODEC_INVALID_PARAM;
        }
    }
    let max_frame_width: u32 = if (*cfg).g_forced_max_frame_width != 0 {
        (*cfg).g_forced_max_frame_width
    } else {
        (*cfg).g_w
    };
    let max_frame_height: u32 = if (*cfg).g_forced_max_frame_height != 0 {
        (*cfg).g_forced_max_frame_height
    } else {
        (*cfg).g_h
    };
    let max_frame_area: i64 = max_frame_width as i64 * max_frame_height as i64;
    if max_frame_area > (1 << 30) as i64 {
        (*ctx).base.err_detail =
            b"max_frame_area out of range [..2^30]\0" as *const u8 as *const core::ffi::c_char;
        return AOM_CODEC_INVALID_PARAM;
    }
    if !((*cfg).g_timebase.den >= 1 && (*cfg).g_timebase.den <= 1000000000) {
        (*ctx).base.err_detail = b"g_timebase.den out of range [1..1000000000]\0" as *const u8
            as *const core::ffi::c_char;
        return AOM_CODEC_INVALID_PARAM;
    }
    if !((*cfg).g_timebase.num >= 1 && (*cfg).g_timebase.num <= 1000000000) {
        (*ctx).base.err_detail = b"g_timebase.num out of range [1..1000000000]\0" as *const u8
            as *const core::ffi::c_char;
        return AOM_CODEC_INVALID_PARAM;
    }
    if !((*cfg).g_profile <= (MAX_PROFILES as i32 - 1) as u32) {
        (*ctx).base.err_detail = b"g_profile out of range [..MAX_PROFILES - 1]\0" as *const u8
            as *const core::ffi::c_char;
        return AOM_CODEC_INVALID_PARAM;
    }
    if !((*cfg).rc_target_bitrate <= 2000000 as u32) {
        (*ctx).base.err_detail = b"rc_target_bitrate out of range [..2000000]\0" as *const u8
            as *const core::ffi::c_char;
        return AOM_CODEC_INVALID_PARAM;
    }
    if !((*cfg).rc_max_quantizer <= 63 as u32) {
        (*ctx).base.err_detail =
            b"rc_max_quantizer out of range [..63]\0" as *const u8 as *const core::ffi::c_char;
        return AOM_CODEC_INVALID_PARAM;
    }
    if !((*cfg).rc_min_quantizer <= (*cfg).rc_max_quantizer) {
        (*ctx).base.err_detail = b"rc_min_quantizer out of range [..cfg->rc_max_quantizer]\0"
            as *const u8 as *const core::ffi::c_char;
        return AOM_CODEC_INVALID_PARAM;
    }
    if ((*extra_cfg).lossless != 0) as i32 as u32 != (*extra_cfg).lossless {
        (*ctx).base.err_detail =
            b"lossless expected boolean\0" as *const u8 as *const core::ffi::c_char;
        return AOM_CODEC_INVALID_PARAM;
    }
    if !((*extra_cfg).aq_mode as i32 <= AQ_MODE_COUNT as i32 - 1) {
        (*ctx).base.err_detail = b"aq_mode out of range [..AQ_MODE_COUNT - 1]\0" as *const u8
            as *const core::ffi::c_char;
        return AOM_CODEC_INVALID_PARAM;
    }
    if !((*extra_cfg).deltaq_mode as i32 <= DELTA_Q_MODE_COUNT as i32 - 1) {
        (*ctx).base.err_detail = b"deltaq_mode out of range [..DELTA_Q_MODE_COUNT - 1]\0"
            as *const u8 as *const core::ffi::c_char;
        return AOM_CODEC_INVALID_PARAM;
    }
    if !((*extra_cfg).deltalf_mode <= 1) {
        (*ctx).base.err_detail =
            b"deltalf_mode out of range [..1]\0" as *const u8 as *const core::ffi::c_char;
        return AOM_CODEC_INVALID_PARAM;
    }
    if !((*extra_cfg).frame_periodic_boost <= 1 as u32) {
        (*ctx).base.err_detail =
            b"frame_periodic_boost out of range [..1]\0" as *const u8 as *const core::ffi::c_char;
        return AOM_CODEC_INVALID_PARAM;
    }
    if !((*cfg).g_usage <= 2 as u32) {
        (*ctx).base.err_detail = b"g_usage out of range [..AOM_USAGE_ALL_INTRA]\0" as *const u8
            as *const core::ffi::c_char;
        return AOM_CODEC_INVALID_PARAM;
    }
    if !((*cfg).g_threads <= 64 as u32) {
        (*ctx).base.err_detail = b"g_threads out of range [..MAX_NUM_THREADS]\0" as *const u8
            as *const core::ffi::c_char;
        return AOM_CODEC_INVALID_PARAM;
    }
    if !((*cfg).rc_end_usage as u32 >= AOM_VBR as i32 as u32
        && (*cfg).rc_end_usage as u32 <= AOM_Q as i32 as u32)
    {
        (*ctx).base.err_detail = b"rc_end_usage out of range [AOM_VBR..AOM_Q]\0" as *const u8
            as *const core::ffi::c_char;
        return AOM_CODEC_INVALID_PARAM;
    }
    if !((*cfg).rc_undershoot_pct <= 100 as u32) {
        (*ctx).base.err_detail =
            b"rc_undershoot_pct out of range [..100]\0" as *const u8 as *const core::ffi::c_char;
        return AOM_CODEC_INVALID_PARAM;
    }
    if !((*cfg).rc_overshoot_pct <= 100 as u32) {
        (*ctx).base.err_detail =
            b"rc_overshoot_pct out of range [..100]\0" as *const u8 as *const core::ffi::c_char;
        return AOM_CODEC_INVALID_PARAM;
    }
    if !((*cfg).rc_2pass_vbr_bias_pct <= 100 as u32) {
        (*ctx).base.err_detail = b"rc_2pass_vbr_bias_pct out of range [..100]\0" as *const u8
            as *const core::ffi::c_char;
        return AOM_CODEC_INVALID_PARAM;
    }
    if !((*cfg).kf_mode as u32 >= AOM_KF_DISABLED as i32 as u32
        && (*cfg).kf_mode as u32 <= AOM_KF_AUTO as i32 as u32)
    {
        (*ctx).base.err_detail = b"kf_mode out of range [AOM_KF_DISABLED..AOM_KF_AUTO]\0"
            as *const u8 as *const core::ffi::c_char;
        return AOM_CODEC_INVALID_PARAM;
    }
    if !((*cfg).rc_dropframe_thresh <= 100 as u32) {
        (*ctx).base.err_detail =
            b"rc_dropframe_thresh out of range [..100]\0" as *const u8 as *const core::ffi::c_char;
        return AOM_CODEC_INVALID_PARAM;
    }
    if !((*cfg).g_pass as u32 >= AOM_RC_ONE_PASS as i32 as u32
        && (*cfg).g_pass as u32 <= AOM_RC_THIRD_PASS as i32 as u32)
    {
        (*ctx).base.err_detail = b"g_pass out of range [AOM_RC_ONE_PASS..AOM_RC_THIRD_PASS]\0"
            as *const u8 as *const core::ffi::c_char;
        return AOM_CODEC_INVALID_PARAM;
    }
    if !((*cfg).g_lag_in_frames <= 48 as u32) {
        (*ctx).base.err_detail = b"g_lag_in_frames out of range [..MAX_LAG_BUFFERS]\0" as *const u8
            as *const core::ffi::c_char;
        return AOM_CODEC_INVALID_PARAM;
    }
    if (*cfg).g_usage == AOM_USAGE_ALL_INTRA {
        if !((*cfg).g_lag_in_frames <= 0 as u32) {
            (*ctx).base.err_detail =
                b"g_lag_in_frames out of range [..0]\0" as *const u8 as *const core::ffi::c_char;
            return AOM_CODEC_INVALID_PARAM;
        }
        if !((*cfg).kf_max_dist <= 0 as u32) {
            (*ctx).base.err_detail =
                b"kf_max_dist out of range [..0]\0" as *const u8 as *const core::ffi::c_char;
            return AOM_CODEC_INVALID_PARAM;
        }
    }
    if !((*extra_cfg).min_gf_interval <= (48 - 1) as u32) {
        (*ctx).base.err_detail = b"min_gf_interval out of range [..MAX_LAG_BUFFERS - 1]\0"
            as *const u8 as *const core::ffi::c_char;
        return AOM_CODEC_INVALID_PARAM;
    }
    if !((*extra_cfg).max_gf_interval <= (48 - 1) as u32) {
        (*ctx).base.err_detail = b"max_gf_interval out of range [..MAX_LAG_BUFFERS - 1]\0"
            as *const u8 as *const core::ffi::c_char;
        return AOM_CODEC_INVALID_PARAM;
    }
    if (*extra_cfg).max_gf_interval > 0 as u32 {
        if !((*extra_cfg).max_gf_interval
            >= (if 2 as u32 > (*extra_cfg).min_gf_interval {
                2 as u32
            } else {
                (*extra_cfg).min_gf_interval
            })
            && (*extra_cfg).max_gf_interval <= (48 - 1) as u32)
        {
            (*ctx).base.err_detail = b"max_gf_interval out of range [AOMMAX(2, extra_cfg->min_gf_interval)..(MAX_LAG_BUFFERS - 1)]\0"
                as *const u8 as *const core::ffi::c_char;
            return AOM_CODEC_INVALID_PARAM;
        }
    }
    if !((*extra_cfg).gf_min_pyr_height <= 5 as u32) {
        (*ctx).base.err_detail =
            b"gf_min_pyr_height out of range [..5]\0" as *const u8 as *const core::ffi::c_char;
        return AOM_CODEC_INVALID_PARAM;
    }
    if !((*extra_cfg).gf_max_pyr_height <= 5 as u32) {
        (*ctx).base.err_detail =
            b"gf_max_pyr_height out of range [..5]\0" as *const u8 as *const core::ffi::c_char;
        return AOM_CODEC_INVALID_PARAM;
    }
    if (*extra_cfg).gf_min_pyr_height > (*extra_cfg).gf_max_pyr_height {
        (*ctx).base.err_detail =
            b"gf_min_pyr_height must be less than or equal to gf_max_pyramid_height\0" as *const u8
                as *const core::ffi::c_char;
        return AOM_CODEC_INVALID_PARAM;
    }
    if !((*cfg).rc_resize_mode <= (RESIZE_MODES as i32 - 1) as u32) {
        (*ctx).base.err_detail = b"rc_resize_mode out of range [..RESIZE_MODES - 1]\0" as *const u8
            as *const core::ffi::c_char;
        return AOM_CODEC_INVALID_PARAM;
    }
    if !((*cfg).rc_resize_denominator >= 8 as u32
        && (*cfg).rc_resize_denominator <= (8 << 1) as u32)
    {
        (*ctx).base.err_detail =
            b"rc_resize_denominator out of range [SCALE_NUMERATOR..SCALE_NUMERATOR << 1]\0"
                as *const u8 as *const core::ffi::c_char;
        return AOM_CODEC_INVALID_PARAM;
    }
    if !((*cfg).rc_resize_kf_denominator >= 8 as u32
        && (*cfg).rc_resize_kf_denominator <= (8 << 1) as u32)
    {
        (*ctx).base.err_detail =
            b"rc_resize_kf_denominator out of range [SCALE_NUMERATOR..SCALE_NUMERATOR << 1]\0"
                as *const u8 as *const core::ffi::c_char;
        return AOM_CODEC_INVALID_PARAM;
    }
    if !((*cfg).rc_superres_mode as u32 <= AOM_SUPERRES_AUTO as i32 as u32) {
        (*ctx).base.err_detail = b"rc_superres_mode out of range [..AOM_SUPERRES_AUTO]\0"
            as *const u8 as *const core::ffi::c_char;
        return AOM_CODEC_INVALID_PARAM;
    }
    if !((*cfg).rc_superres_denominator >= 8 as u32
        && (*cfg).rc_superres_denominator <= (8 << 1) as u32)
    {
        (*ctx).base.err_detail =
            b"rc_superres_denominator out of range [SCALE_NUMERATOR..SCALE_NUMERATOR << 1]\0"
                as *const u8 as *const core::ffi::c_char;
        return AOM_CODEC_INVALID_PARAM;
    }
    if !((*cfg).rc_superres_kf_denominator >= 8 as u32
        && (*cfg).rc_superres_kf_denominator <= (8 << 1) as u32)
    {
        (*ctx).base.err_detail =
            b"rc_superres_kf_denominator out of range [SCALE_NUMERATOR..SCALE_NUMERATOR << 1]\0"
                as *const u8 as *const core::ffi::c_char;
        return AOM_CODEC_INVALID_PARAM;
    }
    if !((*cfg).rc_superres_qthresh >= 1 as u32 && (*cfg).rc_superres_qthresh <= 63 as u32) {
        (*ctx).base.err_detail =
            b"rc_superres_qthresh out of range [1..63]\0" as *const u8 as *const core::ffi::c_char;
        return AOM_CODEC_INVALID_PARAM;
    }
    if !((*cfg).rc_superres_kf_qthresh >= 1 as u32 && (*cfg).rc_superres_kf_qthresh <= 63 as u32) {
        (*ctx).base.err_detail = b"rc_superres_kf_qthresh out of range [1..63]\0" as *const u8
            as *const core::ffi::c_char;
        return AOM_CODEC_INVALID_PARAM;
    }
    if !((*extra_cfg).cdf_update_mode <= 2 as u32) {
        (*ctx).base.err_detail =
            b"cdf_update_mode out of range [..2]\0" as *const u8 as *const core::ffi::c_char;
        return AOM_CODEC_INVALID_PARAM;
    }
    if !((*extra_cfg).motion_vector_unit_test <= 2 as u32) {
        (*ctx).base.err_detail = b"motion_vector_unit_test out of range [..2]\0" as *const u8
            as *const core::ffi::c_char;
        return AOM_CODEC_INVALID_PARAM;
    }
    if !((*extra_cfg).sb_multipass_unit_test <= 1 as u32) {
        (*ctx).base.err_detail =
            b"sb_multipass_unit_test out of range [..1]\0" as *const u8 as *const core::ffi::c_char;
        return AOM_CODEC_INVALID_PARAM;
    }
    if !((*extra_cfg).ext_tile_debug <= 1 as u32) {
        (*ctx).base.err_detail =
            b"ext_tile_debug out of range [..1]\0" as *const u8 as *const core::ffi::c_char;
        return AOM_CODEC_INVALID_PARAM;
    }
    if !((*extra_cfg).enable_auto_alt_ref <= 1 as u32) {
        (*ctx).base.err_detail =
            b"enable_auto_alt_ref out of range [..1]\0" as *const u8 as *const core::ffi::c_char;
        return AOM_CODEC_INVALID_PARAM;
    }
    if !((*extra_cfg).enable_auto_bwd_ref <= 2 as u32) {
        (*ctx).base.err_detail =
            b"enable_auto_bwd_ref out of range [..2]\0" as *const u8 as *const core::ffi::c_char;
        return AOM_CODEC_INVALID_PARAM;
    }
    if !((*extra_cfg).cpu_used >= 0
        && (*extra_cfg).cpu_used <= (if (*cfg).g_usage == 1 as u32 { 12 } else { 9 }))
    {
        (*ctx).base.err_detail =
            b"cpu_used out of range [0..(cfg->g_usage == AOM_USAGE_REALTIME) ? 12 : 9]\0"
                as *const u8 as *const core::ffi::c_char;
        return AOM_CODEC_INVALID_PARAM;
    }
    if !((*extra_cfg).noise_sensitivity <= 6 as u32) {
        (*ctx).base.err_detail =
            b"noise_sensitivity out of range [..6]\0" as *const u8 as *const core::ffi::c_char;
        return AOM_CODEC_INVALID_PARAM;
    }
    if !((*extra_cfg).superblock_size as u32 >= AOM_SUPERBLOCK_SIZE_64X64 as i32 as u32
        && (*extra_cfg).superblock_size as u32 <= AOM_SUPERBLOCK_SIZE_DYNAMIC as i32 as u32)
    {
        (*ctx).base.err_detail = b"superblock_size out of range [AOM_SUPERBLOCK_SIZE_64X64..AOM_SUPERBLOCK_SIZE_DYNAMIC]\0"
            as *const u8 as *const core::ffi::c_char;
        return AOM_CODEC_INVALID_PARAM;
    }
    if !((*cfg).large_scale_tile <= 1 as u32) {
        (*ctx).base.err_detail =
            b"large_scale_tile out of range [..1]\0" as *const u8 as *const core::ffi::c_char;
        return AOM_CODEC_INVALID_PARAM;
    }
    if !((*extra_cfg).single_tile_decoding <= 1 as u32) {
        (*ctx).base.err_detail =
            b"single_tile_decoding out of range [..1]\0" as *const u8 as *const core::ffi::c_char;
        return AOM_CODEC_INVALID_PARAM;
    }
    if !((*extra_cfg).enable_rate_guide_deltaq <= 1 as u32) {
        (*ctx).base.err_detail = b"enable_rate_guide_deltaq out of range [..1]\0" as *const u8
            as *const core::ffi::c_char;
        return AOM_CODEC_INVALID_PARAM;
    }
    if !((*extra_cfg).row_mt <= 1 as u32) {
        (*ctx).base.err_detail =
            b"row_mt out of range [..1]\0" as *const u8 as *const core::ffi::c_char;
        return AOM_CODEC_INVALID_PARAM;
    }
    if !((*extra_cfg).fp_mt <= 1 as u32) {
        (*ctx).base.err_detail =
            b"fp_mt out of range [..1]\0" as *const u8 as *const core::ffi::c_char;
        return AOM_CODEC_INVALID_PARAM;
    }
    if !((*extra_cfg).tile_columns <= 6 as u32) {
        (*ctx).base.err_detail =
            b"tile_columns out of range [..6]\0" as *const u8 as *const core::ffi::c_char;
        return AOM_CODEC_INVALID_PARAM;
    }
    if !((*extra_cfg).tile_rows <= 6 as u32) {
        (*ctx).base.err_detail =
            b"tile_rows out of range [..6]\0" as *const u8 as *const core::ffi::c_char;
        return AOM_CODEC_INVALID_PARAM;
    }
    if !((*extra_cfg).auto_tiles <= 1 as u32) {
        (*ctx).base.err_detail =
            b"auto_tiles out of range [..1]\0" as *const u8 as *const core::ffi::c_char;
        return AOM_CODEC_INVALID_PARAM;
    }
    if !((*cfg).monochrome <= 1 as u32) {
        (*ctx).base.err_detail =
            b"monochrome out of range [..1]\0" as *const u8 as *const core::ffi::c_char;
        return AOM_CODEC_INVALID_PARAM;
    }
    if (*cfg).large_scale_tile != 0 && (*extra_cfg).aq_mode as i32 != 0 {
        (*ctx).base.err_detail =
            b"Adaptive quantization are not supported in large scale tile coding.\0" as *const u8
                as *const core::ffi::c_char;
        return AOM_CODEC_INVALID_PARAM;
    }
    if !((*extra_cfg).sharpness <= 7 as u32) {
        (*ctx).base.err_detail =
            b"sharpness out of range [..7]\0" as *const u8 as *const core::ffi::c_char;
        return AOM_CODEC_INVALID_PARAM;
    }
    if !((*extra_cfg).enable_adaptive_sharpness <= 1 as u32) {
        (*ctx).base.err_detail = b"enable_adaptive_sharpness out of range [..1]\0" as *const u8
            as *const core::ffi::c_char;
        return AOM_CODEC_INVALID_PARAM;
    }
    if !((*extra_cfg).arnr_max_frames <= 15 as u32) {
        (*ctx).base.err_detail =
            b"arnr_max_frames out of range [..15]\0" as *const u8 as *const core::ffi::c_char;
        return AOM_CODEC_INVALID_PARAM;
    }
    if !((*extra_cfg).arnr_strength <= 6 as u32) {
        (*ctx).base.err_detail =
            b"arnr_strength out of range [..6]\0" as *const u8 as *const core::ffi::c_char;
        return AOM_CODEC_INVALID_PARAM;
    }
    if !((*extra_cfg).cq_level <= 63 as u32) {
        (*ctx).base.err_detail =
            b"cq_level out of range [..63]\0" as *const u8 as *const core::ffi::c_char;
        return AOM_CODEC_INVALID_PARAM;
    }
    if !((*cfg).g_bit_depth as u32 >= AOM_BITS_8 as i32 as u32
        && (*cfg).g_bit_depth as u32 <= AOM_BITS_12 as i32 as u32)
    {
        (*ctx).base.err_detail = b"g_bit_depth out of range [AOM_BITS_8..AOM_BITS_12]\0"
            as *const u8 as *const core::ffi::c_char;
        return AOM_CODEC_INVALID_PARAM;
    }
    if !((*cfg).g_input_bit_depth >= 8 as u32 && (*cfg).g_input_bit_depth <= 12 as u32) {
        (*ctx).base.err_detail =
            b"g_input_bit_depth out of range [8..12]\0" as *const u8 as *const core::ffi::c_char;
        return AOM_CODEC_INVALID_PARAM;
    }
    if (*cfg).g_input_bit_depth > (*cfg).g_bit_depth as u32 {
        (*ctx).base.err_detail = b"Input bit-depth must not exceed codec bit-depth\0" as *const u8
            as *const core::ffi::c_char;
        return AOM_CODEC_INVALID_PARAM;
    }
    if !((*extra_cfg).content as u32 >= AOM_CONTENT_DEFAULT as i32 as u32
        && (*extra_cfg).content as u32 <= (AOM_CONTENT_INVALID as i32 - 1) as u32)
    {
        (*ctx).base.err_detail =
            b"content out of range [AOM_CONTENT_DEFAULT..AOM_CONTENT_INVALID - 1]\0" as *const u8
                as *const core::ffi::c_char;
        return AOM_CODEC_INVALID_PARAM;
    }
    if (*cfg).g_pass as u32 >= AOM_RC_SECOND_PASS as i32 as u32 {
        let packet_sz: usize = ::core::mem::size_of::<FIRSTPASS_STATS>() as usize;
        let n_packets: i32 = ((*cfg).rc_twopass_stats_in.sz).wrapping_div(packet_sz) as i32;
        let mut stats: *const FIRSTPASS_STATS = 0 as *const FIRSTPASS_STATS;
        if ((*cfg).rc_twopass_stats_in.buf).is_null() {
            (*ctx).base.err_detail =
                b"rc_twopass_stats_in.buf not set.\0" as *const u8 as *const core::ffi::c_char;
            return AOM_CODEC_INVALID_PARAM;
        }
        if ((*cfg).rc_twopass_stats_in.sz).wrapping_rem(packet_sz) != 0 {
            (*ctx).base.err_detail = b"rc_twopass_stats_in.sz indicates truncated packet.\0"
                as *const u8 as *const core::ffi::c_char;
            return AOM_CODEC_INVALID_PARAM;
        }
        if (*cfg).rc_twopass_stats_in.sz < (2 as usize).wrapping_mul(packet_sz) {
            (*ctx).base.err_detail = b"rc_twopass_stats_in requires at least two packets.\0"
                as *const u8 as *const core::ffi::c_char;
            return AOM_CODEC_INVALID_PARAM;
        }
        stats = ((*cfg).rc_twopass_stats_in.buf as *const FIRSTPASS_STATS)
            .offset(n_packets as isize)
            .offset(-(1 as isize));
        if ((*stats).count + 0.5f64) as i32 != n_packets - 1 {
            (*ctx).base.err_detail = b"rc_twopass_stats_in missing EOS stats packet\0" as *const u8
                as *const core::ffi::c_char;
            return AOM_CODEC_INVALID_PARAM;
        }
    }
    if (*extra_cfg).passes != -1
        && (*cfg).g_pass as u32 == AOM_RC_ONE_PASS as i32 as u32
        && (*extra_cfg).passes != 1
    {
        (*ctx).base.err_detail =
            b"One pass encoding but passes != 1.\0" as *const u8 as *const core::ffi::c_char;
        return AOM_CODEC_INVALID_PARAM;
    }
    if (*extra_cfg).passes != -1 && (*cfg).g_pass as i32 > (*extra_cfg).passes {
        (*ctx).base.err_detail = b"Current pass is larger than total number of passes.\0"
            as *const u8 as *const core::ffi::c_char;
        return AOM_CODEC_INVALID_PARAM;
    }
    if (*cfg).g_profile == PROFILE_1 as i32 as u32 && (*cfg).monochrome != 0 {
        (*ctx).base.err_detail =
            b"Monochrome is not supported in profile 1\0" as *const u8 as *const core::ffi::c_char;
        return AOM_CODEC_INVALID_PARAM;
    }
    if (*cfg).g_profile <= PROFILE_1 as i32 as u32
        && (*cfg).g_bit_depth as u32 > AOM_BITS_10 as i32 as u32
    {
        (*ctx).base.err_detail = b"Codec bit-depth 12 not supported in profile < 2\0" as *const u8
            as *const core::ffi::c_char;
        return AOM_CODEC_INVALID_PARAM;
    }
    if (*cfg).rc_end_usage as u32 == AOM_Q as i32 as u32 {
        if !((*cfg).use_fixed_qp_offsets <= 2 as u32) {
            (*ctx).base.err_detail = b"use_fixed_qp_offsets out of range [..2]\0" as *const u8
                as *const core::ffi::c_char;
            return AOM_CODEC_INVALID_PARAM;
        }
    } else if (*cfg).use_fixed_qp_offsets > 0 as u32 {
        (*ctx).base.err_detail = b"--use_fixed_qp_offsets can only be used with --end-usage=q\0"
            as *const u8 as *const core::ffi::c_char;
        return AOM_CODEC_INVALID_PARAM;
    }
    if !((*extra_cfg).color_primaries as u32 >= AOM_CICP_CP_BT_709 as i32 as u32
        && (*extra_cfg).color_primaries as u32 <= AOM_CICP_CP_EBU_3213 as i32 as u32)
    {
        (*ctx).base.err_detail =
            b"color_primaries out of range [AOM_CICP_CP_BT_709..AOM_CICP_CP_EBU_3213]\0"
                as *const u8 as *const core::ffi::c_char;
        return AOM_CODEC_INVALID_PARAM;
    }
    if !((*extra_cfg).transfer_characteristics as u32 >= AOM_CICP_TC_BT_709 as i32 as u32
        && (*extra_cfg).transfer_characteristics as u32 <= AOM_CICP_TC_HLG as i32 as u32)
    {
        (*ctx).base.err_detail =
            b"transfer_characteristics out of range [AOM_CICP_TC_BT_709..AOM_CICP_TC_HLG]\0"
                as *const u8 as *const core::ffi::c_char;
        return AOM_CODEC_INVALID_PARAM;
    }
    if !((*extra_cfg).matrix_coefficients as u32 >= AOM_CICP_MC_IDENTITY as i32 as u32
        && (*extra_cfg).matrix_coefficients as u32 <= AOM_CICP_MC_YCGCO_RO as i32 as u32)
    {
        (*ctx).base.err_detail =
            b"matrix_coefficients out of range [AOM_CICP_MC_IDENTITY..AOM_CICP_MC_YCGCO_RO]\0"
                as *const u8 as *const core::ffi::c_char;
        return AOM_CODEC_INVALID_PARAM;
    }
    if !((*extra_cfg).color_range >= 0 && (*extra_cfg).color_range <= 1) {
        (*ctx).base.err_detail =
            b"color_range out of range [0..1]\0" as *const u8 as *const core::ffi::c_char;
        return AOM_CODEC_INVALID_PARAM;
    }
    if (*cfg).g_pass as u32 == AOM_RC_ONE_PASS as i32 as u32
        && (*cfg).rc_end_usage as u32 == AOM_VBR as i32 as u32
    {
        if !((*extra_cfg).vbr_corpus_complexity_lap <= 10000 as u32) {
            (*ctx).base.err_detail =
                b"vbr_corpus_complexity_lap out of range [..MAX_VBR_CORPUS_COMPLEXITY]\0"
                    as *const u8 as *const core::ffi::c_char;
            return AOM_CODEC_INVALID_PARAM;
        }
    } else if (*extra_cfg).vbr_corpus_complexity_lap != 0 as u32 {
        (*ctx).base.err_detail =
            b"VBR corpus complexity is supported only in the case of single pass VBR mode.\0"
                as *const u8 as *const core::ffi::c_char;
        return AOM_CODEC_INVALID_PARAM;
    }
    if (*extra_cfg).tuning as u32 == AOM_TUNE_BUTTERAUGLI as i32 as u32 {
        (*ctx).base.err_detail = b"This error may be related to the wrong configuration options: try to set -DCONFIG_TUNE_BUTTERAUGLI=1 at the time CMake is run.\0"
            as *const u8 as *const core::ffi::c_char;
        return AOM_CODEC_INVALID_PARAM;
    }
    if (*extra_cfg).tuning as u32 >= AOM_TUNE_VMAF_WITH_PREPROCESSING as i32 as u32
        && (*extra_cfg).tuning as u32 <= AOM_TUNE_VMAF_NEG_MAX_GAIN as i32 as u32
    {
        (*ctx).base.err_detail = b"This error may be related to the wrong configuration options: try to set -DCONFIG_TUNE_VMAF=1 at the time CMake is run.\0"
            as *const u8 as *const core::ffi::c_char;
        return AOM_CODEC_INVALID_PARAM;
    }
    if !((*extra_cfg).tuning as u32 >= AOM_TUNE_PSNR as i32 as u32
        && (*extra_cfg).tuning as u32 <= AOM_TUNE_SSIMULACRA2 as i32 as u32)
    {
        (*ctx).base.err_detail = b"tuning out of range [AOM_TUNE_PSNR..AOM_TUNE_SSIMULACRA2]\0"
            as *const u8 as *const core::ffi::c_char;
        return AOM_CODEC_INVALID_PARAM;
    }
    if !((*extra_cfg).dist_metric as u32 >= AOM_DIST_METRIC_PSNR as i32 as u32
        && (*extra_cfg).dist_metric as u32 <= AOM_DIST_METRIC_QM_PSNR as i32 as u32)
    {
        (*ctx).base.err_detail =
            b"dist_metric out of range [AOM_DIST_METRIC_PSNR..AOM_DIST_METRIC_QM_PSNR]\0"
                as *const u8 as *const core::ffi::c_char;
        return AOM_CODEC_INVALID_PARAM;
    }
    if !((*extra_cfg).timing_info_type as u32 >= AOM_TIMING_UNSPECIFIED as i32 as u32
        && (*extra_cfg).timing_info_type as u32 <= AOM_TIMING_DEC_MODEL as i32 as u32)
    {
        (*ctx).base.err_detail =
            b"timing_info_type out of range [AOM_TIMING_UNSPECIFIED..AOM_TIMING_DEC_MODEL]\0"
                as *const u8 as *const core::ffi::c_char;
        return AOM_CODEC_INVALID_PARAM;
    }
    if !((*extra_cfg).film_grain_test_vector >= 0 && (*extra_cfg).film_grain_test_vector <= 16) {
        (*ctx).base.err_detail = b"film_grain_test_vector out of range [0..16]\0" as *const u8
            as *const core::ffi::c_char;
        return AOM_CODEC_INVALID_PARAM;
    }
    if (*extra_cfg).lossless != 0 {
        if (*extra_cfg).aq_mode as i32 != 0 {
            (*ctx).base.err_detail = b"Only --aq_mode=0 can be used with --lossless=1.\0"
                as *const u8 as *const core::ffi::c_char;
            return AOM_CODEC_INVALID_PARAM;
        }
        if (*extra_cfg).enable_chroma_deltaq != 0 {
            (*ctx).base.err_detail =
                b"Only --enable_chroma_deltaq=0 can be used with --lossless=1.\0" as *const u8
                    as *const core::ffi::c_char;
            return AOM_CODEC_INVALID_PARAM;
        }
    }
    if !((*extra_cfg).max_reference_frames >= 3 && (*extra_cfg).max_reference_frames <= 7) {
        (*ctx).base.err_detail =
            b"max_reference_frames out of range [3..7]\0" as *const u8 as *const core::ffi::c_char;
        return AOM_CODEC_INVALID_PARAM;
    }
    if !((*extra_cfg).enable_reduced_reference_set >= 0
        && (*extra_cfg).enable_reduced_reference_set <= 1)
    {
        (*ctx).base.err_detail = b"enable_reduced_reference_set out of range [0..1]\0" as *const u8
            as *const core::ffi::c_char;
        return AOM_CODEC_INVALID_PARAM;
    }
    if !((*extra_cfg).enable_low_complexity_decode <= 1 as u32) {
        (*ctx).base.err_detail = b"enable_low_complexity_decode out of range [..1]\0" as *const u8
            as *const core::ffi::c_char;
        return AOM_CODEC_INVALID_PARAM;
    }
    if !((*extra_cfg).chroma_subsampling_x <= 1 as u32) {
        (*ctx).base.err_detail =
            b"chroma_subsampling_x out of range [..1]\0" as *const u8 as *const core::ffi::c_char;
        return AOM_CODEC_INVALID_PARAM;
    }
    if !((*extra_cfg).chroma_subsampling_y <= 1 as u32) {
        (*ctx).base.err_detail =
            b"chroma_subsampling_y out of range [..1]\0" as *const u8 as *const core::ffi::c_char;
        return AOM_CODEC_INVALID_PARAM;
    }
    if (*extra_cfg).matrix_coefficients as u32 == AOM_CICP_MC_IDENTITY as i32 as u32
        && ((*extra_cfg).chroma_subsampling_x != 0 as u32
            || (*extra_cfg).chroma_subsampling_y != 0 as u32)
    {
        (*ctx).base.err_detail = b"Subsampling must be 0 with AOM_CICP_MC_IDENTITY.\0" as *const u8
            as *const core::ffi::c_char;
        return AOM_CODEC_INVALID_PARAM;
    }
    if !((*extra_cfg).disable_trellis_quant <= 3 as u32) {
        (*ctx).base.err_detail =
            b"disable_trellis_quant out of range [..3]\0" as *const u8 as *const core::ffi::c_char;
        return AOM_CODEC_INVALID_PARAM;
    }
    if !((*extra_cfg).coeff_cost_upd_freq as u32 >= 0 as u32
        && (*extra_cfg).coeff_cost_upd_freq as u32 <= 3 as u32)
    {
        (*ctx).base.err_detail =
            b"coeff_cost_upd_freq out of range [0..3]\0" as *const u8 as *const core::ffi::c_char;
        return AOM_CODEC_INVALID_PARAM;
    }
    if !((*extra_cfg).mode_cost_upd_freq as u32 >= 0 as u32
        && (*extra_cfg).mode_cost_upd_freq as u32 <= 3 as u32)
    {
        (*ctx).base.err_detail =
            b"mode_cost_upd_freq out of range [0..3]\0" as *const u8 as *const core::ffi::c_char;
        return AOM_CODEC_INVALID_PARAM;
    }
    if !((*extra_cfg).mv_cost_upd_freq as u32 >= 0 as u32
        && (*extra_cfg).mv_cost_upd_freq as u32 <= 3 as u32)
    {
        (*ctx).base.err_detail =
            b"mv_cost_upd_freq out of range [0..3]\0" as *const u8 as *const core::ffi::c_char;
        return AOM_CODEC_INVALID_PARAM;
    }
    if !((*extra_cfg).dv_cost_upd_freq as u32 >= 0 as u32
        && (*extra_cfg).dv_cost_upd_freq as u32 <= 3 as u32)
    {
        (*ctx).base.err_detail =
            b"dv_cost_upd_freq out of range [0..3]\0" as *const u8 as *const core::ffi::c_char;
        return AOM_CODEC_INVALID_PARAM;
    }
    if !((*extra_cfg).min_partition_size >= 4 && (*extra_cfg).min_partition_size <= 128) {
        (*ctx).base.err_detail =
            b"min_partition_size out of range [4..128]\0" as *const u8 as *const core::ffi::c_char;
        return AOM_CODEC_INVALID_PARAM;
    }
    if !((*extra_cfg).max_partition_size >= 4 && (*extra_cfg).max_partition_size <= 128) {
        (*ctx).base.err_detail =
            b"max_partition_size out of range [4..128]\0" as *const u8 as *const core::ffi::c_char;
        return AOM_CODEC_INVALID_PARAM;
    }
    if !((*extra_cfg).min_partition_size <= (*extra_cfg).max_partition_size) {
        (*ctx).base.err_detail =
            b"min_partition_size out of range [..extra_cfg->max_partition_size]\0" as *const u8
                as *const core::ffi::c_char;
        return AOM_CODEC_INVALID_PARAM;
    }
    let mut i: i32 = 0;
    while i < MAX_NUM_OPERATING_POINTS {
        let level_idx: i32 = (*extra_cfg).target_seq_level_idx[i as usize] as i32;
        if is_valid_seq_level_idx(level_idx as AV1_LEVEL) == 0
            && level_idx != SEQ_LEVEL_KEEP_STATS as i32
        {
            (*ctx).base.err_detail = b"Target sequence level index is invalid\0" as *const u8
                as *const core::ffi::c_char;
            return AOM_CODEC_INVALID_PARAM;
        }
        i += 1;
    }
    if !((*extra_cfg).deltaq_strength <= 1000 as u32) {
        (*ctx).base.err_detail =
            b"deltaq_strength out of range [..1000]\0" as *const u8 as *const core::ffi::c_char;
        return AOM_CODEC_INVALID_PARAM;
    }
    if !((*extra_cfg).loopfilter_control as u32 <= 3 as u32) {
        (*ctx).base.err_detail =
            b"loopfilter_control out of range [..3]\0" as *const u8 as *const core::ffi::c_char;
        return AOM_CODEC_INVALID_PARAM;
    }
    if ((*extra_cfg).skip_postproc_filtering != 0) as i32 as u32
        != (*extra_cfg).skip_postproc_filtering
    {
        (*ctx).base.err_detail =
            b"skip_postproc_filtering expected boolean\0" as *const u8 as *const core::ffi::c_char;
        return AOM_CODEC_INVALID_PARAM;
    }
    if ((*extra_cfg).mode_ref_delta_enabled != 0) as i32 != (*extra_cfg).mode_ref_delta_enabled {
        (*ctx).base.err_detail =
            b"mode_ref_delta_enabled expected boolean\0" as *const u8 as *const core::ffi::c_char;
        return AOM_CODEC_INVALID_PARAM;
    }
    if !((*extra_cfg).enable_cdef <= 3 as u32) {
        (*ctx).base.err_detail =
            b"enable_cdef out of range [..3]\0" as *const u8 as *const core::ffi::c_char;
        return AOM_CODEC_INVALID_PARAM;
    }
    if ((*extra_cfg).auto_intra_tools_off != 0) as i32 != (*extra_cfg).auto_intra_tools_off {
        (*ctx).base.err_detail =
            b"auto_intra_tools_off expected boolean\0" as *const u8 as *const core::ffi::c_char;
        return AOM_CODEC_INVALID_PARAM;
    }
    if ((*extra_cfg).strict_level_conformance != 0) as i32 != (*extra_cfg).strict_level_conformance
    {
        (*ctx).base.err_detail =
            b"strict_level_conformance expected boolean\0" as *const u8 as *const core::ffi::c_char;
        return AOM_CODEC_INVALID_PARAM;
    }
    if ((*extra_cfg).sb_qp_sweep != 0) as i32 != (*extra_cfg).sb_qp_sweep {
        (*ctx).base.err_detail =
            b"sb_qp_sweep expected boolean\0" as *const u8 as *const core::ffi::c_char;
        return AOM_CODEC_INVALID_PARAM;
    }
    if !((*extra_cfg).kf_max_pyr_height >= -1 && (*extra_cfg).kf_max_pyr_height <= 5) {
        (*ctx).base.err_detail =
            b"kf_max_pyr_height out of range [-1..5]\0" as *const u8 as *const core::ffi::c_char;
        return AOM_CODEC_INVALID_PARAM;
    }
    if (*extra_cfg).kf_max_pyr_height != -1
        && (*extra_cfg).kf_max_pyr_height < (*extra_cfg).gf_min_pyr_height as i32
    {
        (*ctx).base.err_detail =
            b"The value of kf-max-pyr-height should not be smaller than gf-min-pyr-height\0"
                as *const u8 as *const core::ffi::c_char;
        return AOM_CODEC_INVALID_PARAM;
    }
    if !((*extra_cfg).screen_detection_mode as u32 >= 1 as u32
        && (*extra_cfg).screen_detection_mode as u32 <= 2 as u32)
    {
        (*ctx).base.err_detail =
            b"screen_detection_mode out of range [1..2]\0" as *const u8 as *const core::ffi::c_char;
        return AOM_CODEC_INVALID_PARAM;
    }
    return AOM_CODEC_OK;
}
unsafe extern "C-unwind" fn validate_img(
    ctx: *mut aom_codec_alg_priv,
    img: *const aom_image_t,
) -> aom_codec_err_t {
    match (*img).fmt as u32 {
        769 | 263 | 258 | 2817 | 2306 => {}
        262 | 2310 => {
            if (*ctx).cfg.g_profile == PROFILE_0 as i32 as u32 && (*ctx).cfg.monochrome == 0 {
                (*ctx).base.err_detail =
                    b"Invalid image format. I444 images not supported in profile.\0" as *const u8
                        as *const core::ffi::c_char;
                return AOM_CODEC_INVALID_PARAM;
            }
        }
        261 | 2309 => {
            if (*ctx).cfg.g_profile != PROFILE_2 as i32 as u32 {
                (*ctx).base.err_detail =
                    b"Invalid image format. I422 images not supported in profile.\0" as *const u8
                        as *const core::ffi::c_char;
                return AOM_CODEC_INVALID_PARAM;
            }
        }
        _ => {
            (*ctx).base.err_detail =
                b"Invalid image format. Only YV12, NV12, I420, I422, I444 images are supported.\0"
                    as *const u8 as *const core::ffi::c_char;
            return AOM_CODEC_INVALID_PARAM;
        }
    }
    if (*img).d_w != (*ctx).cfg.g_w || (*img).d_h != (*ctx).cfg.g_h {
        (*ctx).base.err_detail = b"Image size must match encoder init configuration size\0"
            as *const u8 as *const core::ffi::c_char;
        return AOM_CODEC_INVALID_PARAM;
    }
    if cfg!(debug_assertions) as i32 != 0 && (*img).fmt as u32 & 0x100 as u32 == 0 {
        crate::platform::ferrisma_assert_fail(
            b"img->fmt & AOM_IMG_FMT_PLANAR\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/av1_cx_iface.c\0" as *const u8 as *const core::ffi::c_char,
            1000 as u32,
            (::core::mem::transmute::<[u8; 13], [core::ffi::c_char; 13]>(*b"validate_img\0"))
                .as_ptr(),
        );
    } else {
    };
    if (*ctx).cfg.monochrome == 0
        && (*img).fmt as u32 != AOM_IMG_FMT_NV12 as i32 as u32
        && (*img).stride[AOM_PLANE_U as usize] != (*img).stride[AOM_PLANE_V as usize]
    {
        (*ctx).base.err_detail =
            b"Image U/V strides must match\0" as *const u8 as *const core::ffi::c_char;
        return AOM_CODEC_INVALID_PARAM;
    }
    let matrix_coefficients: aom_matrix_coefficients_t = (*ctx).extra_cfg.matrix_coefficients;
    if matrix_coefficients as u32 == AOM_CICP_MC_IDENTITY as i32 as u32
        && ((*img).x_chroma_shift != 0 as u32 || (*img).y_chroma_shift != 0 as u32)
    {
        (*ctx).base.err_detail = b"Subsampling must be 0 with AOM_CICP_MC_IDENTITY.\0" as *const u8
            as *const core::ffi::c_char;
        return AOM_CODEC_INVALID_PARAM;
    }
    if (*ctx).extra_cfg.validate_hbd_input != 0
        && (*img).fmt as u32 & AOM_IMG_FMT_HIGHBITDEPTH as u32 != 0
    {
        let bit_depth: u32 = (*ctx).cfg.g_bit_depth as u32;
        let max_val: i32 = 1 << bit_depth;
        let num_planes: i32 = if (*ctx).cfg.monochrome != 0 { 1 } else { 3 };
        let mut plane: i32 = 0;
        while plane < num_planes {
            let mut src: *const u16 = (*img).planes[plane as usize] as *const u16;
            if src.is_null() {
                return AOM_CODEC_INVALID_PARAM;
            }
            let stride: u32 = ((*img).stride[plane as usize] / 2) as u32;
            let ph: u32 = aom_img_plane_height(img, plane) as u32;
            let pw: u32 = aom_img_plane_width(img, plane) as u32;
            let mut i: u32 = 0 as u32;
            while i < ph {
                let mut j: u32 = 0 as u32;
                while j < pw {
                    if core::ptr::read_unaligned(src.offset(j as isize)) as i32 >= max_val {
                        (*ctx).base.err_detail =
                            b"Input pixel value out of range for encoder bit depth\0" as *const u8
                                as *const core::ffi::c_char;
                        return AOM_CODEC_INVALID_PARAM;
                    }
                    j = j.wrapping_add(1);
                }
                src = src.offset(stride as isize);
                i = i.wrapping_add(1);
            }
            plane += 1;
        }
    }
    return AOM_CODEC_OK;
}
unsafe extern "C-unwind" fn get_image_bps(img: *const aom_image_t) -> i32 {
    match (*img).fmt as u32 {
        769 | 263 | 258 => return 12,
        261 => return 16,
        262 => return 24,
        2817 | 2306 => return 24,
        2309 => return 32,
        2310 => return 48,
        _ => {
            if cfg!(debug_assertions) as i32 != 0 && !(0 != 0) {
                crate::platform::ferrisma_assert_fail(
                    b"0 && \"Invalid image format\"\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/av1_cx_iface.c\0" as *const u8 as *const core::ffi::c_char,
                    1072 as u32,
                    (::core::mem::transmute::<[u8; 14], [core::ffi::c_char; 14]>(
                        *b"get_image_bps\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
        }
    }
    return 0;
}
unsafe extern "C-unwind" fn disable_superres(superres_cfg: *mut SuperResCfg) {
    (*superres_cfg).superres_mode = AOM_SUPERRES_NONE;
    (*superres_cfg).superres_scale_denominator = SCALE_NUMERATOR as u8;
    (*superres_cfg).superres_kf_scale_denominator = SCALE_NUMERATOR as u8;
    (*superres_cfg).superres_qthresh = 255;
    (*superres_cfg).superres_kf_qthresh = 255;
}
unsafe extern "C-unwind" fn set_auto_tiles(
    tile_cfg: *mut TileConfig,
    width: u32,
    height: u32,
    threads: u32,
) {
    let mut tile_cols_log2: i32 = 0;
    let mut tile_rows_log2: i32 = 0;
    if threads < 2 as u32 {
        return;
    }
    let kMinTileArea: u32 = (128 * 128) as u32;
    let kMaxTiles: u32 = 32 as u32;
    let frame_area: u32 = (width as u32).wrapping_mul(height as u32);
    let mut tiles: u32 = frame_area
        .wrapping_add(kMinTileArea)
        .wrapping_sub(1 as u32)
        .wrapping_div(kMinTileArea);
    if tiles > kMaxTiles {
        tiles = kMaxTiles;
    }
    if tiles > threads as u32 {
        tiles = threads as u32;
    }
    let tiles_log2: i32 = log2(tiles as f64) as i32;
    if width >= height {
        tile_cols_log2 = (tiles_log2 + 1) / 2;
        tile_rows_log2 = tiles_log2 - tile_cols_log2;
    } else {
        tile_rows_log2 = (tiles_log2 + 1) / 2;
        tile_cols_log2 = tiles_log2 - tile_rows_log2;
    }
    (*tile_cfg).tile_columns = tile_cols_log2;
    (*tile_cfg).tile_rows = tile_rows_log2;
}
unsafe extern "C-unwind" fn update_default_encoder_config(
    cfg: *const cfg_options_t,
    extra_cfg: *mut av1_extracfg,
) {
    (*extra_cfg).enable_cdef = (if (*cfg).disable_cdef == 0 as u32 {
        1
    } else {
        0
    }) as u32;
    (*extra_cfg).enable_restoration = ((*cfg).disable_lr == 0 as u32) as i32 as u32;
    (*extra_cfg).superblock_size = (if (*cfg).super_block_size == 64 as u32 {
        AOM_SUPERBLOCK_SIZE_64X64 as i32
    } else if (*cfg).super_block_size == 128 as u32 {
        AOM_SUPERBLOCK_SIZE_128X128 as i32
    } else {
        AOM_SUPERBLOCK_SIZE_DYNAMIC as i32
    }) as aom_superblock_size_t;
    (*extra_cfg).enable_warped_motion = ((*cfg).disable_warp_motion == 0 as u32) as i32;
    (*extra_cfg).enable_dist_wtd_comp = ((*cfg).disable_dist_wtd_comp == 0 as u32) as i32;
    (*extra_cfg).enable_diff_wtd_comp = ((*cfg).disable_diff_wtd_comp == 0 as u32) as i32;
    (*extra_cfg).enable_dual_filter = ((*cfg).disable_dual_filter == 0 as u32) as i32;
    (*extra_cfg).enable_angle_delta = ((*cfg).disable_intra_angle_delta == 0 as u32) as i32;
    (*extra_cfg).enable_rect_partitions = ((*cfg).disable_rect_partition_type == 0 as u32) as i32;
    (*extra_cfg).enable_ab_partitions = ((*cfg).disable_ab_partition_type == 0 as u32) as i32;
    (*extra_cfg).enable_1to4_partitions = ((*cfg).disable_1to4_partition_type == 0 as u32) as i32;
    (*extra_cfg).max_partition_size = (*cfg).max_partition_size as i32;
    (*extra_cfg).min_partition_size = (*cfg).min_partition_size as i32;
    (*extra_cfg).enable_intra_edge_filter = ((*cfg).disable_intra_edge_filter == 0 as u32) as i32;
    (*extra_cfg).enable_tx64 = ((*cfg).disable_tx_64x64 == 0 as u32) as i32;
    (*extra_cfg).enable_flip_idtx = ((*cfg).disable_flip_idtx == 0 as u32) as i32;
    (*extra_cfg).enable_masked_comp = ((*cfg).disable_masked_comp == 0 as u32) as i32;
    (*extra_cfg).enable_interintra_comp = ((*cfg).disable_inter_intra_comp == 0 as u32) as i32;
    (*extra_cfg).enable_smooth_interintra = ((*cfg).disable_smooth_inter_intra == 0 as u32) as i32;
    (*extra_cfg).enable_interinter_wedge = ((*cfg).disable_inter_inter_wedge == 0 as u32) as i32;
    (*extra_cfg).enable_interintra_wedge = ((*cfg).disable_inter_intra_wedge == 0 as u32) as i32;
    (*extra_cfg).enable_global_motion = ((*cfg).disable_global_motion == 0 as u32) as i32;
    (*extra_cfg).enable_filter_intra = ((*cfg).disable_filter_intra == 0 as u32) as i32;
    (*extra_cfg).enable_smooth_intra = ((*cfg).disable_smooth_intra == 0 as u32) as i32;
    (*extra_cfg).enable_paeth_intra = ((*cfg).disable_paeth_intra == 0 as u32) as i32;
    (*extra_cfg).enable_cfl_intra = ((*cfg).disable_cfl == 0 as u32) as i32;
    (*extra_cfg).enable_obmc = ((*cfg).disable_obmc == 0 as u32) as i32 as u32;
    (*extra_cfg).enable_palette = ((*cfg).disable_palette == 0 as u32) as i32;
    (*extra_cfg).enable_intrabc = ((*cfg).disable_intrabc == 0 as u32) as i32;
    (*extra_cfg).disable_trellis_quant = (*cfg).disable_trellis_quant;
    (*extra_cfg).allow_ref_frame_mvs = ((*cfg).disable_ref_frame_mv == 0 as u32) as i32;
    (*extra_cfg).enable_ref_frame_mvs = ((*cfg).disable_ref_frame_mv == 0 as u32) as i32;
    (*extra_cfg).enable_onesided_comp = ((*cfg).disable_one_sided_comp == 0 as u32) as i32;
    (*extra_cfg).enable_reduced_reference_set = (*cfg).reduced_reference_set as i32;
    (*extra_cfg).reduced_tx_type_set = (*cfg).reduced_tx_type_set as i32;
}
unsafe extern "C-unwind" fn set_encoder_config(
    oxcf: *mut AV1EncoderConfig,
    cfg: *const aom_codec_enc_cfg_t,
    extra_cfg: *mut av1_extracfg,
) {
    if (*cfg).encoder_cfg.init_by_cfg_file != 0 {
        update_default_encoder_config(&(*cfg).encoder_cfg, extra_cfg);
    }
    let tune_cfg: *mut TuneCfg = &raw mut (*oxcf).tune_cfg;
    let frm_dim_cfg: *mut FrameDimensionCfg = &raw mut (*oxcf).frm_dim_cfg;
    let tile_cfg: *mut TileConfig = &raw mut (*oxcf).tile_cfg;
    let resize_cfg: *mut ResizeCfg = &raw mut (*oxcf).resize_cfg;
    let gf_cfg: *mut GFConfig = &raw mut (*oxcf).gf_cfg;
    let part_cfg: *mut PartitionCfg = &raw mut (*oxcf).part_cfg;
    let intra_mode_cfg: *mut IntraModeCfg = &raw mut (*oxcf).intra_mode_cfg;
    let txfm_cfg: *mut TxfmSizeTypeCfg = &raw mut (*oxcf).txfm_cfg;
    let comp_type_cfg: *mut CompoundTypeCfg = &raw mut (*oxcf).comp_type_cfg;
    let superres_cfg: *mut SuperResCfg = &raw mut (*oxcf).superres_cfg;
    let kf_cfg: *mut KeyFrameCfg = &raw mut (*oxcf).kf_cfg;
    let dec_model_cfg: *mut DecoderModelCfg = &raw mut (*oxcf).dec_model_cfg;
    let rc_cfg: *mut RateControlCfg = &raw mut (*oxcf).rc_cfg;
    let q_cfg: *mut QuantizationCfg = &raw mut (*oxcf).q_cfg;
    let color_cfg: *mut ColorCfg = &raw mut (*oxcf).color_cfg;
    let input_cfg: *mut InputCfg = &raw mut (*oxcf).input_cfg;
    let algo_cfg: *mut AlgoCfg = &raw mut (*oxcf).algo_cfg;
    let tool_cfg: *mut ToolCfg = &raw mut (*oxcf).tool_cfg;
    (*oxcf).profile = (*cfg).g_profile as BITSTREAM_PROFILE;
    (*oxcf).max_threads = (*cfg).g_threads as i32;
    match (*cfg).g_usage {
        AOM_USAGE_REALTIME => {
            (*oxcf).mode = REALTIME as i32 as MODE;
        }
        AOM_USAGE_ALL_INTRA => {
            (*oxcf).mode = ALLINTRA as i32 as MODE;
        }
        _ => {
            (*oxcf).mode = GOOD as i32 as MODE;
        }
    }
    (*frm_dim_cfg).width = (*cfg).g_w as i32;
    (*frm_dim_cfg).height = (*cfg).g_h as i32;
    (*frm_dim_cfg).forced_max_frame_width = (*cfg).g_forced_max_frame_width as i32;
    (*frm_dim_cfg).forced_max_frame_height = (*cfg).g_forced_max_frame_height as i32;
    (*frm_dim_cfg).render_width = (*extra_cfg).render_width;
    (*frm_dim_cfg).render_height = (*extra_cfg).render_height;
    (*input_cfg).input_bit_depth = (*cfg).g_input_bit_depth;
    (*input_cfg).init_framerate = (*cfg).g_timebase.den as f64 / (*cfg).g_timebase.num as f64;
    if (*cfg).g_pass as u32 >= AOM_RC_SECOND_PASS as i32 as u32 {
        let packet_sz: usize = ::core::mem::size_of::<FIRSTPASS_STATS>() as usize;
        let n_packets: i32 = ((*cfg).rc_twopass_stats_in.sz).wrapping_div(packet_sz) as i32;
        (*input_cfg).limit = (n_packets - 1) as u32;
    } else {
        (*input_cfg).limit = (*cfg).g_limit;
    }
    (*input_cfg).chroma_subsampling_x = (*extra_cfg).chroma_subsampling_x;
    (*input_cfg).chroma_subsampling_y = (*extra_cfg).chroma_subsampling_y;
    if (*input_cfg).init_framerate > 180 as f64 {
        (*input_cfg).init_framerate = 30 as f64;
        (*dec_model_cfg).timing_info_present = 0 != 0;
    }
    if (*extra_cfg).timing_info_type as u32 == AOM_TIMING_EQUAL as i32 as u32
        || (*extra_cfg).timing_info_type as u32 == AOM_TIMING_DEC_MODEL as i32 as u32
    {
        (*dec_model_cfg).timing_info_present = 1 != 0;
        (*dec_model_cfg).timing_info.num_units_in_display_tick = (*cfg).g_timebase.num as u32;
        (*dec_model_cfg).timing_info.time_scale = (*cfg).g_timebase.den as u32;
        (*dec_model_cfg).timing_info.num_ticks_per_picture = 1 as u32;
    } else {
        (*dec_model_cfg).timing_info_present = 0 != 0;
    }
    if (*extra_cfg).timing_info_type as u32 == AOM_TIMING_EQUAL as i32 as u32 {
        (*dec_model_cfg).timing_info.equal_picture_interval = 1;
        (*dec_model_cfg).decoder_model_info_present_flag = 0 != 0;
        (*dec_model_cfg).display_model_info_present_flag = 1 != 0;
    } else if (*extra_cfg).timing_info_type as u32 == AOM_TIMING_DEC_MODEL as i32 as u32 {
        (*dec_model_cfg).num_units_in_decoding_tick = (*cfg).g_timebase.num as u32;
        (*dec_model_cfg).timing_info.equal_picture_interval = 0;
        (*dec_model_cfg).decoder_model_info_present_flag = 1 != 0;
        (*dec_model_cfg).display_model_info_present_flag = 1 != 0;
    }
    (*oxcf).pass = (*cfg).g_pass;
    if (*extra_cfg).passes == -1 {
        if (*cfg).g_pass as u32 == AOM_RC_ONE_PASS as i32 as u32 {
            (*oxcf).passes = 1;
        } else {
            (*oxcf).passes = 2;
        }
    } else {
        (*oxcf).passes = (*extra_cfg).passes;
    }
    (*rc_cfg).max_intra_bitrate_pct = (*extra_cfg).rc_max_intra_bitrate_pct;
    (*rc_cfg).max_inter_bitrate_pct = (*extra_cfg).rc_max_inter_bitrate_pct;
    (*rc_cfg).gf_cbr_boost_pct = (*extra_cfg).gf_cbr_boost_pct;
    (*rc_cfg).mode = (*cfg).rc_end_usage;
    (*rc_cfg).min_cr = (*extra_cfg).min_cr;
    (*rc_cfg).best_allowed_q = if (*extra_cfg).lossless != 0 {
        0
    } else {
        av1_quantizer_to_qindex((*cfg).rc_min_quantizer as i32)
    };
    (*rc_cfg).worst_allowed_q = if (*extra_cfg).lossless != 0 {
        0
    } else {
        av1_quantizer_to_qindex((*cfg).rc_max_quantizer as i32)
    };
    (*rc_cfg).cq_level = av1_quantizer_to_qindex((*extra_cfg).cq_level as i32);
    (*rc_cfg).under_shoot_pct = (*cfg).rc_undershoot_pct as i32;
    (*rc_cfg).over_shoot_pct = (*cfg).rc_overshoot_pct as i32;
    (*rc_cfg).maximum_buffer_size_ms = (*cfg).rc_buf_sz as i64;
    (*rc_cfg).starting_buffer_level_ms = (*cfg).rc_buf_initial_sz as i64;
    (*rc_cfg).optimal_buffer_level_ms = (*cfg).rc_buf_optimal_sz as i64;
    (*rc_cfg).target_bandwidth = (1000 as u32).wrapping_mul((*cfg).rc_target_bitrate) as i64;
    (*rc_cfg).drop_frames_water_mark = (*cfg).rc_dropframe_thresh as i32;
    (*rc_cfg).vbr_corpus_complexity_lap = (*extra_cfg).vbr_corpus_complexity_lap;
    (*rc_cfg).vbrbias = (*cfg).rc_2pass_vbr_bias_pct as i32;
    (*rc_cfg).vbrmin_section = (*cfg).rc_2pass_vbr_minsection_pct as i32;
    (*rc_cfg).vbrmax_section = (*cfg).rc_2pass_vbr_maxsection_pct as i32;
    (*rc_cfg).force_max_q = (*extra_cfg).force_max_q as i32;
    (*tool_cfg).bit_depth = (*cfg).g_bit_depth;
    (*tool_cfg).cdef_control = (*extra_cfg).enable_cdef as CDEF_CONTROL;
    (*tool_cfg).enable_restoration = if (*cfg).g_usage == AOM_USAGE_REALTIME {
        0 as u32
    } else {
        (*extra_cfg).enable_restoration
    } != 0;
    (*tool_cfg).force_video_mode = (*extra_cfg).force_video_mode != 0;
    (*tool_cfg).enable_palette = (*extra_cfg).enable_palette != 0;
    (*tool_cfg).enable_ref_frame_mvs =
        (*extra_cfg).allow_ref_frame_mvs != 0 && (*cfg).large_scale_tile == 0;
    (*tool_cfg).superblock_size = (*extra_cfg).superblock_size;
    (*tool_cfg).enable_monochrome = (*cfg).monochrome != 0;
    (*tool_cfg).full_still_picture_hdr = (*cfg).full_still_picture_hdr != 0 as u32;
    (*tool_cfg).enable_dual_filter = (*extra_cfg).enable_dual_filter != 0;
    (*tool_cfg).enable_order_hint = (*extra_cfg).enable_order_hint != 0;
    (*tool_cfg).enable_interintra_comp = (*extra_cfg).enable_interintra_comp != 0;
    (*tool_cfg).ref_frame_mvs_present =
        (*extra_cfg).enable_ref_frame_mvs & (*extra_cfg).enable_order_hint != 0;
    (*tool_cfg).enable_global_motion = (*extra_cfg).enable_global_motion != 0
        && (*cfg).g_usage != AOM_USAGE_REALTIME
        && (*cfg).large_scale_tile == 0;
    (*tool_cfg).error_resilient_mode =
        (*cfg).g_error_resilient | (*extra_cfg).error_resilient_mode as aom_codec_er_flags_t != 0;
    (*tool_cfg).frame_parallel_decoding_mode = (*extra_cfg).frame_parallel_decoding_mode != 0;
    (*q_cfg).using_qm = (*extra_cfg).enable_qm != 0;
    (*q_cfg).qm_minlevel = (*extra_cfg).qm_min as i32;
    (*q_cfg).qm_maxlevel = (*extra_cfg).qm_max as i32;
    (*q_cfg).quant_b_adapt = (*extra_cfg).quant_b_adapt;
    (*q_cfg).enable_chroma_deltaq = (*extra_cfg).enable_chroma_deltaq != 0;
    (*q_cfg).aq_mode = (*extra_cfg).aq_mode;
    (*q_cfg).deltaq_mode = (*extra_cfg).deltaq_mode;
    (*q_cfg).deltaq_strength = (*extra_cfg).deltaq_strength;
    (*q_cfg).use_fixed_qp_offsets = (if (*rc_cfg).mode as u32 == AOM_Q as i32 as u32 {
        (*cfg).use_fixed_qp_offsets
    } else {
        0 as u32
    }) as i32;
    (*q_cfg).enable_hdr_deltaq = (*q_cfg).deltaq_mode as i32 == DELTA_Q_HDR as i32
        && (*cfg).g_bit_depth as u32 == AOM_BITS_10 as i32 as u32
        && (*extra_cfg).color_primaries as u32 == AOM_CICP_CP_BT_2020 as i32 as u32;
    (*tool_cfg).enable_deltalf_mode =
        (*q_cfg).deltaq_mode as i32 != NO_DELTA_Q as i32 && (*extra_cfg).deltalf_mode != 0;
    (*oxcf).cost_upd_freq.coeff = (*extra_cfg).coeff_cost_upd_freq;
    (*oxcf).cost_upd_freq.mode = (*extra_cfg).mode_cost_upd_freq;
    (*oxcf).cost_upd_freq.mv = (if (*cfg).kf_max_dist != 0 as u32 {
        (*extra_cfg).mv_cost_upd_freq as u32
    } else {
        COST_UPD_OFF as i32 as u32
    }) as COST_UPDATE_TYPE;
    (*oxcf).cost_upd_freq.dv = (*extra_cfg).dv_cost_upd_freq;
    (*resize_cfg).resize_mode = (*cfg).rc_resize_mode as RESIZE_MODE;
    (*resize_cfg).resize_scale_denominator = (*cfg).rc_resize_denominator as u8;
    (*resize_cfg).resize_kf_scale_denominator = (*cfg).rc_resize_kf_denominator as u8;
    if (*resize_cfg).resize_mode as i32 == RESIZE_FIXED as i32
        && (*resize_cfg).resize_scale_denominator as i32 == SCALE_NUMERATOR
        && (*resize_cfg).resize_kf_scale_denominator as i32 == SCALE_NUMERATOR
    {
        (*resize_cfg).resize_mode = RESIZE_NONE as i32 as RESIZE_MODE;
    }
    (*algo_cfg).enable_overlay = (*extra_cfg).enable_overlay != 0;
    (*algo_cfg).disable_trellis_quant = (*extra_cfg).disable_trellis_quant as i32;
    (*algo_cfg).sharpness = (*extra_cfg).sharpness as i32;
    (*algo_cfg).enable_adaptive_sharpness = (*extra_cfg).enable_adaptive_sharpness != 0;
    (*algo_cfg).arnr_max_frames = (*extra_cfg).arnr_max_frames as i32;
    (*algo_cfg).arnr_strength = (*extra_cfg).arnr_strength as i32;
    (*algo_cfg).cdf_update_mode = (*extra_cfg).cdf_update_mode as u8;
    (*algo_cfg).enable_tpl_model = if (*resize_cfg).resize_mode as i32 != 0 {
        0 as u32
    } else {
        (*extra_cfg).enable_tpl_model
    } != 0;
    (*algo_cfg).loopfilter_control = (*extra_cfg).loopfilter_control;
    (*algo_cfg).skip_postproc_filtering = (*extra_cfg).skip_postproc_filtering != 0;
    (*algo_cfg).mode_ref_delta_enabled = (*extra_cfg).mode_ref_delta_enabled;
    (*algo_cfg).screen_detection_mode = (*extra_cfg).screen_detection_mode;
    (*oxcf).twopass_stats_in = (*cfg).rc_twopass_stats_in;
    if !((*extra_cfg).two_pass_output).is_null() {
        (*oxcf).two_pass_output = (*extra_cfg).two_pass_output;
    }
    (*oxcf).second_pass_log = (*extra_cfg).second_pass_log;
    (*kf_cfg).fwd_kf_enabled = (*cfg).fwd_kf_enabled != 0;
    (*kf_cfg).auto_key = (*cfg).kf_mode as u32 == AOM_KF_AUTO as i32 as u32
        && (*cfg).kf_min_dist != (*cfg).kf_max_dist;
    (*kf_cfg).key_freq_min = (*cfg).kf_min_dist as i32;
    (*kf_cfg).key_freq_max = (*cfg).kf_max_dist as i32;
    (*kf_cfg).sframe_dist = (*cfg).sframe_dist as i32;
    (*kf_cfg).sframe_mode = (*cfg).sframe_mode as i32;
    (*kf_cfg).enable_sframe = (*extra_cfg).s_frame_mode != 0;
    (*kf_cfg).enable_keyframe_filtering = (*extra_cfg).enable_keyframe_filtering as i32;
    (*kf_cfg).fwd_kf_dist = (*extra_cfg).fwd_kf_dist;
    if (*cfg).kf_max_dist == 0 as u32 {
        (*kf_cfg).enable_keyframe_filtering = 0;
    }
    (*kf_cfg).enable_intrabc = (*extra_cfg).enable_intrabc != 0;
    (*oxcf).speed = (*extra_cfg).cpu_used;
    if (*oxcf).mode as i32 == REALTIME as i32 {
        if (if (*cfg).g_w < (*cfg).g_h {
            (*cfg).g_w
        } else {
            (*cfg).g_h
        }) >= 1080 as u32
            && (*oxcf).speed < 7
        {
            (*oxcf).speed = 7;
        }
    }
    let is_low_complexity_decode_mode_supported: i32 = ((*cfg).g_usage == AOM_USAGE_GOOD_QUALITY
        && ((*oxcf).speed >= 1 && (*oxcf).speed <= 3)
        && ((if (*cfg).g_w < (*cfg).g_h {
            (*cfg).g_w
        } else {
            (*cfg).g_h
        }) >= 608 as u32
            && (if (*cfg).g_w < (*cfg).g_h {
                (*cfg).g_w
            } else {
                (*cfg).g_h
            }) <= 1080 as u32)
        && (*extra_cfg).sharpness != 3 as u32)
        as i32;
    (*oxcf).enable_low_complexity_decode = ((*extra_cfg).enable_low_complexity_decode != 0
        && is_low_complexity_decode_mode_supported != 0)
        as i32 as u32;
    (*color_cfg).color_primaries = (*extra_cfg).color_primaries;
    (*color_cfg).transfer_characteristics = (*extra_cfg).transfer_characteristics;
    (*color_cfg).matrix_coefficients = (*extra_cfg).matrix_coefficients;
    (*color_cfg).color_range = (*extra_cfg).color_range as aom_color_range_t;
    (*color_cfg).chroma_sample_position = (*extra_cfg).chroma_sample_position;
    (*gf_cfg).lag_in_frames = clamp((*cfg).g_lag_in_frames as i32, 0, MAX_LAG_BUFFERS);
    if (*oxcf).mode as i32 == GOOD as i32
        && (*gf_cfg).lag_in_frames >= 32
        && (*gf_cfg).lag_in_frames < 39
    {
        (*gf_cfg).lag_in_frames = if 39 < 48 { 39 } else { 48 };
    }
    (*gf_cfg).enable_auto_arf = (*extra_cfg).enable_auto_alt_ref != 0;
    (*gf_cfg).enable_auto_brf = (*extra_cfg).enable_auto_bwd_ref != 0;
    (*gf_cfg).min_gf_interval = (*extra_cfg).min_gf_interval as i32;
    (*gf_cfg).max_gf_interval = (*extra_cfg).max_gf_interval as i32;
    (*gf_cfg).gf_min_pyr_height = (*extra_cfg).gf_min_pyr_height as i32;
    (*gf_cfg).gf_max_pyr_height = (*extra_cfg).gf_max_pyr_height as i32;
    (*tune_cfg).tuning = (*extra_cfg).tuning;
    (*tune_cfg).vmaf_model_path = (*extra_cfg).vmaf_model_path;
    (*tune_cfg).content = (*extra_cfg).content;
    if (*cfg).large_scale_tile != 0 {
        (*tune_cfg).film_grain_test_vector = 0;
        (*tune_cfg).film_grain_table_filename = 0 as *const core::ffi::c_char;
    } else {
        (*tune_cfg).film_grain_test_vector = (*extra_cfg).film_grain_test_vector;
        (*tune_cfg).film_grain_table_filename = (*extra_cfg).film_grain_table_filename;
    }
    (*tune_cfg).dist_metric = (*extra_cfg).dist_metric;
    (*oxcf).noise_level = (*extra_cfg).noise_level;
    (*oxcf).noise_block_size = (*extra_cfg).noise_block_size;
    (*oxcf).enable_dnl_denoising = (*extra_cfg).enable_dnl_denoising;
    (*tile_cfg).num_tile_groups = (*extra_cfg).num_tg;
    if (*cfg).large_scale_tile != 0 {
        (*tile_cfg).num_tile_groups = 1 as u32;
    }
    (*tile_cfg).mtu = (*extra_cfg).mtu_size;
    (*tile_cfg).enable_large_scale_tile = (*cfg).large_scale_tile != 0;
    (*tile_cfg).enable_single_tile_decoding = if (*tile_cfg).enable_large_scale_tile as i32 != 0 {
        (*extra_cfg).single_tile_decoding
    } else {
        0 as u32
    } != 0;
    if (*extra_cfg).auto_tiles != 0 {
        set_auto_tiles(tile_cfg, (*cfg).g_w, (*cfg).g_h, (*cfg).g_threads);
        (*extra_cfg).tile_columns = (*tile_cfg).tile_columns as u32;
        (*extra_cfg).tile_rows = (*tile_cfg).tile_rows as u32;
    } else {
        (*tile_cfg).tile_columns = (*extra_cfg).tile_columns as i32;
        (*tile_cfg).tile_rows = (*extra_cfg).tile_rows as i32;
    }
    (*tile_cfg).tile_width_count = if (*cfg).tile_width_count < 64 {
        (*cfg).tile_width_count
    } else {
        64
    };
    (*tile_cfg).tile_height_count = if (*cfg).tile_height_count < 64 {
        (*cfg).tile_height_count
    } else {
        64
    };
    let mut i: i32 = 0;
    while i < (*tile_cfg).tile_width_count {
        (*tile_cfg).tile_widths[i as usize] = (*cfg).tile_widths[i as usize];
        i += 1;
    }
    let mut i_0: i32 = 0;
    while i_0 < (*tile_cfg).tile_height_count {
        (*tile_cfg).tile_heights[i_0 as usize] = (*cfg).tile_heights[i_0 as usize];
        i_0 += 1;
    }
    (*tile_cfg).enable_ext_tile_debug = (*extra_cfg).ext_tile_debug != 0;
    if (*tile_cfg).enable_large_scale_tile {
        if (*extra_cfg).superblock_size as u32 != AOM_SUPERBLOCK_SIZE_64X64 as i32 as u32
            && (*extra_cfg).superblock_size as u32 != AOM_SUPERBLOCK_SIZE_128X128 as i32 as u32
        {
            (*tool_cfg).superblock_size = AOM_SUPERBLOCK_SIZE_64X64;
        }
    }
    (*oxcf).ref_frm_cfg.max_reference_frames = (*extra_cfg).max_reference_frames as u32;
    (*oxcf).ref_frm_cfg.enable_reduced_reference_set =
        (*extra_cfg).enable_reduced_reference_set != 0;
    (*oxcf).ref_frm_cfg.enable_onesided_comp = (*extra_cfg).enable_onesided_comp != 0;
    (*oxcf).row_mt = (*extra_cfg).row_mt != 0;
    (*oxcf).fp_mt = (*extra_cfg).fp_mt != 0;
    (*oxcf).motion_mode_cfg.enable_obmc = (*extra_cfg).enable_obmc != 0;
    (*oxcf).motion_mode_cfg.enable_warped_motion = (*extra_cfg).enable_warped_motion != 0;
    if (*cfg).g_usage == AOM_USAGE_REALTIME
        && (*oxcf).speed >= 7
        && (*oxcf).tune_cfg.content as u32 == AOM_CONTENT_SCREEN as i32 as u32
    {
        (*oxcf).motion_mode_cfg.enable_warped_motion = 0 != 0;
        (*oxcf).motion_mode_cfg.allow_warped_motion = 0 != 0;
    } else {
        (*oxcf).motion_mode_cfg.allow_warped_motion =
            (*extra_cfg).allow_warped_motion & (*extra_cfg).enable_warped_motion != 0;
    }
    (*part_cfg).enable_rect_partitions = (*extra_cfg).enable_rect_partitions != 0;
    (*part_cfg).enable_ab_partitions = (*extra_cfg).enable_ab_partitions != 0;
    (*part_cfg).enable_1to4_partitions = (*extra_cfg).enable_1to4_partitions != 0;
    (*part_cfg).min_partition_size = (*extra_cfg).min_partition_size as BLOCK_SIZE;
    (*part_cfg).max_partition_size = (*extra_cfg).max_partition_size as BLOCK_SIZE;
    (*intra_mode_cfg).enable_angle_delta = (*extra_cfg).enable_angle_delta != 0;
    (*intra_mode_cfg).enable_intra_edge_filter = (*extra_cfg).enable_intra_edge_filter != 0;
    (*intra_mode_cfg).enable_filter_intra = (*extra_cfg).enable_filter_intra != 0;
    (*intra_mode_cfg).enable_smooth_intra = (*extra_cfg).enable_smooth_intra != 0;
    (*intra_mode_cfg).enable_paeth_intra = (*extra_cfg).enable_paeth_intra != 0;
    (*intra_mode_cfg).enable_cfl_intra = (*extra_cfg).enable_cfl_intra != 0;
    (*intra_mode_cfg).enable_directional_intra = (*extra_cfg).enable_directional_intra != 0;
    (*intra_mode_cfg).enable_diagonal_intra = (*extra_cfg).enable_diagonal_intra != 0;
    (*intra_mode_cfg).auto_intra_tools_off = (*extra_cfg).auto_intra_tools_off != 0;
    (*txfm_cfg).enable_tx64 = (*extra_cfg).enable_tx64 != 0;
    (*txfm_cfg).enable_flip_idtx = (*extra_cfg).enable_flip_idtx != 0;
    (*txfm_cfg).enable_rect_tx = (*extra_cfg).enable_rect_tx != 0;
    (*txfm_cfg).reduced_tx_type_set = (*extra_cfg).reduced_tx_type_set != 0;
    (*txfm_cfg).use_intra_dct_only = (*extra_cfg).use_intra_dct_only != 0;
    (*txfm_cfg).use_inter_dct_only = (*extra_cfg).use_inter_dct_only != 0;
    (*txfm_cfg).use_intra_default_tx_only = (*extra_cfg).use_intra_default_tx_only != 0;
    (*txfm_cfg).enable_tx_size_search = (*extra_cfg).enable_tx_size_search != 0;
    (*comp_type_cfg).enable_dist_wtd_comp =
        (*extra_cfg).enable_dist_wtd_comp & (*extra_cfg).enable_order_hint != 0;
    (*comp_type_cfg).enable_masked_comp = (*extra_cfg).enable_masked_comp != 0;
    (*comp_type_cfg).enable_diff_wtd_comp =
        (*extra_cfg).enable_masked_comp & (*extra_cfg).enable_diff_wtd_comp != 0;
    (*comp_type_cfg).enable_interinter_wedge =
        (*extra_cfg).enable_masked_comp & (*extra_cfg).enable_interinter_wedge != 0;
    (*comp_type_cfg).enable_smooth_interintra =
        (*extra_cfg).enable_interintra_comp != 0 && (*extra_cfg).enable_smooth_interintra != 0;
    (*comp_type_cfg).enable_interintra_wedge =
        (*extra_cfg).enable_interintra_comp & (*extra_cfg).enable_interintra_wedge != 0;
    if (*extra_cfg).lossless != 0 || (*cfg).large_scale_tile != 0 {
        disable_superres(superres_cfg);
    } else {
        (*superres_cfg).superres_mode = (*cfg).rc_superres_mode;
        (*superres_cfg).superres_scale_denominator = (*cfg).rc_superres_denominator as u8;
        (*superres_cfg).superres_kf_scale_denominator = (*cfg).rc_superres_kf_denominator as u8;
        (*superres_cfg).superres_qthresh =
            av1_quantizer_to_qindex((*cfg).rc_superres_qthresh as i32);
        (*superres_cfg).superres_kf_qthresh =
            av1_quantizer_to_qindex((*cfg).rc_superres_kf_qthresh as i32);
        if (*superres_cfg).superres_mode as u32 == AOM_SUPERRES_FIXED as i32 as u32
            && (*superres_cfg).superres_scale_denominator as i32 == SCALE_NUMERATOR
            && (*superres_cfg).superres_kf_scale_denominator as i32 == SCALE_NUMERATOR
        {
            disable_superres(superres_cfg);
        }
        if (*superres_cfg).superres_mode as u32 == AOM_SUPERRES_QTHRESH as i32 as u32
            && (*superres_cfg).superres_qthresh == 255
            && (*superres_cfg).superres_kf_qthresh == 255
        {
            disable_superres(superres_cfg);
        }
    }
    (*superres_cfg).enable_superres = (*superres_cfg).superres_mode as u32
        != AOM_SUPERRES_NONE as i32 as u32
        && (*extra_cfg).enable_superres != 0;
    if !(*superres_cfg).enable_superres {
        disable_superres(superres_cfg);
    }
    if (*input_cfg).limit == 1 as u32 {
        (*dec_model_cfg).display_model_info_present_flag = 0 != 0;
        (*dec_model_cfg).timing_info_present = 0 != 0;
    }
    (*oxcf).save_as_annexb = (*cfg).save_as_annexb != 0;
    (*oxcf).unit_test_cfg.motion_vector_unit_test = (*extra_cfg).motion_vector_unit_test;
    (*oxcf).unit_test_cfg.sb_multipass_unit_test = (*extra_cfg).sb_multipass_unit_test;
    (*oxcf).border_in_pixels = av1_get_enc_border_size(
        av1_is_resize_needed(oxcf),
        (*oxcf).kf_cfg.key_freq_max == 0,
        BLOCK_128X128,
    );
    memcpy(
        ((*oxcf).target_seq_level_idx).as_mut_ptr() as *mut core::ffi::c_void,
        ((*extra_cfg).target_seq_level_idx).as_mut_ptr() as *const core::ffi::c_void,
        ::core::mem::size_of::<[AV1_LEVEL; 32]>() as usize,
    );
    (*oxcf).tier_mask = (*extra_cfg).tier_mask;
    (*oxcf).partition_info_path = (*extra_cfg).partition_info_path;
    (*oxcf).enable_rate_guide_deltaq = (*extra_cfg).enable_rate_guide_deltaq;
    (*oxcf).rate_distribution_info = (*extra_cfg).rate_distribution_info;
    (*oxcf).strict_level_conformance = (*extra_cfg).strict_level_conformance;
    (*oxcf).kf_max_pyr_height = (*extra_cfg).kf_max_pyr_height;
    (*oxcf).sb_qp_sweep = (*extra_cfg).sb_qp_sweep;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_get_encoder_config"
)]
pub unsafe extern "C-unwind" fn av1_get_encoder_config(
    cfg: *const aom_codec_enc_cfg_t,
) -> AV1EncoderConfig {
    let mut oxcf: AV1EncoderConfig = AV1EncoderConfig {
        input_cfg: InputCfg {
            init_framerate: 0.,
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
            buf: 0 as *const core::ffi::c_void as *mut core::ffi::c_void,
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
            enable_ext_tile_debug: false,
        },
        tune_cfg: TuneCfg {
            vmaf_model_path: 0 as *const core::ffi::c_char,
            film_grain_table_filename: 0 as *const core::ffi::c_char,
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
        noise_level: 0.,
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
        two_pass_output: 0 as *const core::ffi::c_char,
        second_pass_log: 0 as *const core::ffi::c_char,
        mode: 0,
        row_mt: false,
        fp_mt: false,
        use_highbitdepth: false,
        save_as_annexb: false,
        partition_info_path: 0 as *const core::ffi::c_char,
        enable_rate_guide_deltaq: 0,
        rate_distribution_info: 0 as *const core::ffi::c_char,
        strict_level_conformance: 0,
        kf_max_pyr_height: 0,
        sb_qp_sweep: 0,
    };
    let mut extra_cfg: av1_extracfg = default_extra_cfg;
    set_encoder_config(&raw mut oxcf, cfg, &raw mut extra_cfg);
    return oxcf;
}
unsafe extern "C-unwind" fn encoder_set_config(
    ctx: *mut aom_codec_alg_priv_t,
    cfg: *const aom_codec_enc_cfg_t,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut res: aom_codec_err_t = AOM_CODEC_OK;
    let mut force_key: i32 = 0;
    if (*cfg).g_w != (*ctx).cfg.g_w || (*cfg).g_h != (*ctx).cfg.g_h {
        if (*cfg).g_lag_in_frames > 1 as u32
            || (*cfg).g_pass as u32 != AOM_RC_ONE_PASS as i32 as u32
        {
            (*ctx).base.err_detail = b"Cannot change width or height after initialization\0"
                as *const u8 as *const core::ffi::c_char;
            return AOM_CODEC_INVALID_PARAM;
        }
        let allow_ref_scaled_upscale: bool = (*cfg).g_forced_max_frame_width != 0
            && (*cfg).g_forced_max_frame_height != 0
            && (*cfg).g_pass as u32 == AOM_RC_ONE_PASS as i32 as u32
            && (*cfg).g_lag_in_frames == 0 as u32;
        if (*(*(*ctx).ppi).cpi).svc.number_spatial_layers == 1
            && (*(*(*ctx).ppi).cpi).last_coded_width != 0
            && (*(*(*ctx).ppi).cpi).last_coded_height != 0
            && (valid_ref_frame_size(
                (*(*(*ctx).ppi).cpi).last_coded_width,
                (*(*(*ctx).ppi).cpi).last_coded_height,
                (*cfg).g_w as i32,
                (*cfg).g_h as i32,
            ) == 0
                || !allow_ref_scaled_upscale
                    && ((*cfg).g_w as i32 > (*(*(*ctx).ppi).cpi).last_coded_width
                        || (*cfg).g_h as i32 > (*(*(*ctx).ppi).cpi).last_coded_height))
        {
            ::core::ptr::write_volatile(&raw mut force_key as *mut i32, 1);
        }
    }
    if (*ctx).monochrome_on_init as i32 != 0 && (*cfg).monochrome == 0 as u32 {
        (*ctx).base.err_detail = b"Cannot change to monochrome = 0 after init with monochrome\0"
            as *const u8 as *const core::ffi::c_char;
        return AOM_CODEC_INVALID_PARAM;
    }
    if (*cfg).g_lag_in_frames > (*ctx).cfg.g_lag_in_frames {
        (*ctx).base.err_detail =
            b"Cannot increase lag_in_frames\0" as *const u8 as *const core::ffi::c_char;
        return AOM_CODEC_INVALID_PARAM;
    }
    if (*cfg).g_lag_in_frames != (*ctx).cfg.g_lag_in_frames && (*ctx).num_lap_buffers > 0 {
        (*ctx).base.err_detail = b"Cannot change lag_in_frames if LAP is enabled\0" as *const u8
            as *const core::ffi::c_char;
        return AOM_CODEC_INVALID_PARAM;
    }
    res = validate_config(ctx, cfg, &raw mut (*ctx).extra_cfg);
    if res as u32 == AOM_CODEC_OK as i32 as u32 {
        (*ctx).cfg = *cfg;
        set_encoder_config(
            &raw mut (*ctx).oxcf,
            &raw mut (*ctx).cfg,
            &raw mut (*ctx).extra_cfg,
        );
        ::core::ptr::write_volatile(
            &raw mut force_key as *mut i32,
            ::core::ptr::read_volatile::<i32>(&force_key as *const i32)
                | ((*(*ctx).ppi).seq_params.profile as i32 != (*ctx).oxcf.profile as i32) as i32,
        );
        let mut is_sb_size_changed: bool = 0 != 0;
        av1_change_config_seq(
            (*ctx).ppi,
            &raw mut (*ctx).oxcf,
            &raw mut is_sb_size_changed,
        );
        let mut i: i32 = 0;
        while i < (*(*ctx).ppi).num_fp_contexts {
            let cpi: *mut AV1_COMP = (*(*ctx).ppi).parallel_cpi[i as usize];
            let enable_setjmp_error: *mut aom_internal_error_info = (*cpi).common.error;
            loop {
                match crate::jump::scope((((*enable_setjmp_error).jmp).as_mut_ptr()).cast(), || {
                    (*enable_setjmp_error).setjmp = 1;
                    av1_change_config(cpi, &raw mut (*ctx).oxcf, is_sb_size_changed);
                    let enable_setjmp_error_0: *mut aom_internal_error_info = (*cpi).common.error;
                    (*enable_setjmp_error_0).setjmp = 0;
                    i += 1;
                }) {
                    Some(()) => break,
                    None => {
                        (*enable_setjmp_error).setjmp = 0;
                        (*ctx).base.err_detail = if (*enable_setjmp_error).has_detail != 0 {
                            ((*enable_setjmp_error).detail).as_mut_ptr()
                        } else {
                            0 as *mut core::ffi::c_char
                        };
                        return (*enable_setjmp_error).error_code;
                    }
                }
            }
        }
        if !((*(*ctx).ppi).cpi_lap).is_null() {
            let cpi_0: *mut AV1_COMP = (*(*ctx).ppi).cpi_lap as *mut AV1_COMP;
            let enable_setjmp_error_1: *mut aom_internal_error_info = (*cpi_0).common.error;
            loop {
                match crate::jump::scope(
                    (((*enable_setjmp_error_1).jmp).as_mut_ptr()).cast(),
                    || {
                        (*enable_setjmp_error_1).setjmp = 1;
                        av1_change_config(cpi_0, &raw mut (*ctx).oxcf, is_sb_size_changed);
                        let enable_setjmp_error_2: *mut aom_internal_error_info =
                            (*cpi_0).common.error;
                        (*enable_setjmp_error_2).setjmp = 0;
                    },
                ) {
                    Some(()) => break,
                    None => {
                        (*enable_setjmp_error_1).setjmp = 0;
                        (*ctx).base.err_detail = if (*enable_setjmp_error_1).has_detail != 0 {
                            ((*enable_setjmp_error_1).detail).as_mut_ptr()
                        } else {
                            0 as *mut core::ffi::c_char
                        };
                        return (*enable_setjmp_error_1).error_code;
                    }
                }
            }
        }
    }
    if force_key != 0 {
        (*ctx).next_frame_flags |= AOM_EFLAG_FORCE_KF as aom_enc_frame_flags_t;
    }
    return res;
}
unsafe extern "C-unwind" fn encoder_get_global_headers(
    ctx: *mut aom_codec_alg_priv_t,
) -> *mut aom_fixed_buf_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    return av1_get_global_headers((*ctx).ppi);
}
unsafe extern "C-unwind" fn ctrl_get_quantizer(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let arg: *mut i32 = args.next_arg::<*mut i32>();
    if arg.is_null() {
        return AOM_CODEC_INVALID_PARAM;
    }
    *arg = av1_get_quantizer((*(*ctx).ppi).cpi);
    return AOM_CODEC_OK;
}
unsafe extern "C-unwind" fn ctrl_get_quantizer64(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let arg: *mut i32 = args.next_arg::<*mut i32>();
    if arg.is_null() {
        return AOM_CODEC_INVALID_PARAM;
    }
    *arg = av1_qindex_to_quantizer(av1_get_quantizer((*(*ctx).ppi).cpi));
    return AOM_CODEC_OK;
}
unsafe extern "C-unwind" fn ctrl_get_loopfilter_level(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let arg: *mut i32 = args.next_arg::<*mut i32>();
    if arg.is_null() {
        return AOM_CODEC_INVALID_PARAM;
    }
    *arg = (*(*(*ctx).ppi).cpi).common.lf.filter_level[0];
    return AOM_CODEC_OK;
}
unsafe extern "C-unwind" fn ctrl_get_baseline_gf_interval(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let arg: *mut i32 = args.next_arg::<*mut i32>();
    if arg.is_null() {
        return AOM_CODEC_INVALID_PARAM;
    }
    *arg = (*(*ctx).ppi).p_rc.baseline_gf_interval;
    return AOM_CODEC_OK;
}
unsafe extern "C-unwind" fn update_encoder_cfg(ctx: *mut aom_codec_alg_priv) -> aom_codec_err_t {
    if (*(*(*ctx).ppi).cpi).svc.number_spatial_layers > 1 {
        (*ctx).extra_cfg.noise_sensitivity = 0 as u32;
    }
    set_encoder_config(
        &raw mut (*ctx).oxcf,
        &raw mut (*ctx).cfg,
        &raw mut (*ctx).extra_cfg,
    );
    av1_check_fpmt_config((*ctx).ppi, &raw mut (*ctx).oxcf);
    let mut is_sb_size_changed: bool = 0 != 0;
    av1_change_config_seq(
        (*ctx).ppi,
        &raw mut (*ctx).oxcf,
        &raw mut is_sb_size_changed,
    );
    let mut i: i32 = 0;
    while i < (*(*ctx).ppi).num_fp_contexts {
        let cpi: *mut AV1_COMP = (*(*ctx).ppi).parallel_cpi[i as usize];
        let enable_setjmp_error: *mut aom_internal_error_info = (*cpi).common.error;
        loop {
            match crate::jump::scope((((*enable_setjmp_error).jmp).as_mut_ptr()).cast(), || {
                (*enable_setjmp_error).setjmp = 1;
                av1_change_config(cpi, &raw mut (*ctx).oxcf, is_sb_size_changed);
                let enable_setjmp_error_0: *mut aom_internal_error_info = (*cpi).common.error;
                (*enable_setjmp_error_0).setjmp = 0;
                i += 1;
            }) {
                Some(()) => break,
                None => {
                    (*enable_setjmp_error).setjmp = 0;
                    (*ctx).base.err_detail = if (*enable_setjmp_error).has_detail != 0 {
                        ((*enable_setjmp_error).detail).as_mut_ptr()
                    } else {
                        0 as *mut core::ffi::c_char
                    };
                    return (*enable_setjmp_error).error_code;
                }
            }
        }
    }
    if !((*(*ctx).ppi).cpi_lap).is_null() {
        let cpi_lap: *mut AV1_COMP = (*(*ctx).ppi).cpi_lap as *mut AV1_COMP;
        let enable_setjmp_error_1: *mut aom_internal_error_info = (*cpi_lap).common.error;
        loop {
            match crate::jump::scope((((*enable_setjmp_error_1).jmp).as_mut_ptr()).cast(), || {
                (*enable_setjmp_error_1).setjmp = 1;
                av1_change_config(cpi_lap, &raw mut (*ctx).oxcf, is_sb_size_changed);
                let enable_setjmp_error_2: *mut aom_internal_error_info = (*cpi_lap).common.error;
                (*enable_setjmp_error_2).setjmp = 0;
            }) {
                Some(()) => break,
                None => {
                    (*enable_setjmp_error_1).setjmp = 0;
                    (*ctx).base.err_detail = if (*enable_setjmp_error_1).has_detail != 0 {
                        ((*enable_setjmp_error_1).detail).as_mut_ptr()
                    } else {
                        0 as *mut core::ffi::c_char
                    };
                    return (*enable_setjmp_error_1).error_code;
                }
            }
        }
    }
    return AOM_CODEC_OK;
}
unsafe extern "C-unwind" fn update_extra_cfg(
    ctx: *mut aom_codec_alg_priv,
    extra_cfg: *const av1_extracfg,
) -> aom_codec_err_t {
    let res: aom_codec_err_t =
        validate_config(ctx, &raw mut (*ctx).cfg, extra_cfg) as aom_codec_err_t;
    if res as u32 == AOM_CODEC_OK as i32 as u32 {
        (*ctx).extra_cfg = *extra_cfg;
        return update_encoder_cfg(ctx);
    }
    return res;
}
unsafe extern "C-unwind" fn ctrl_get_gop_info(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let gop_info: *mut aom_gop_info_t = args.next_arg::<*mut aom_gop_info_t>();
    if gop_info.is_null() {
        return AOM_CODEC_INVALID_PARAM;
    }
    let gf_group: *const GF_GROUP = &raw mut (*(*ctx).ppi).gf_group;
    (*gop_info).gop_size = (*gf_group).size;
    let mut i: i32 = 0;
    while i < (*gf_group).size {
        (*gop_info).coding_index[i as usize] = i;
        (*gop_info).display_index[i as usize] = (*gf_group).display_idx[i as usize];
        (*gop_info).layer_depth[i as usize] = (*gf_group).layer_depth[i as usize];
        i += 1;
    }
    return AOM_CODEC_OK;
}
unsafe extern "C-unwind" fn ctrl_set_cpuused(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    extra_cfg.cpu_used = args.next_arg::<i32>() as i32;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_enable_auto_alt_ref(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    extra_cfg.enable_auto_alt_ref = args.next_arg::<u32>() as u32;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_enable_auto_bwd_ref(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    extra_cfg.enable_auto_bwd_ref = args.next_arg::<u32>() as u32;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_noise_sensitivity(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    extra_cfg.noise_sensitivity = args.next_arg::<u32>() as u32;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_sharpness(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    extra_cfg.sharpness = args.next_arg::<u32>() as u32;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_enable_adaptive_sharpness(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    extra_cfg.enable_adaptive_sharpness = args.next_arg::<u32>() as u32;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_static_thresh(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    extra_cfg.static_thresh = args.next_arg::<u32>() as u32;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_row_mt(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let row_mt: u32 = args.next_arg::<u32>();
    if row_mt == (*ctx).extra_cfg.row_mt {
        return AOM_CODEC_OK;
    }
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    extra_cfg.row_mt = row_mt;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_tile_columns(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    if (*ctx).extra_cfg.auto_tiles != 0 {
        (*ctx).base.err_detail =
            b"AUTO_TILES is set so AV1E_SET_TILE_COLUMNS should not be called.\0" as *const u8
                as *const core::ffi::c_char;
        return AOM_CODEC_INVALID_PARAM;
    }
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    let tile_columns: u32 = args.next_arg::<u32>();
    if tile_columns == extra_cfg.tile_columns {
        return AOM_CODEC_OK;
    }
    extra_cfg.tile_columns = tile_columns;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_tile_rows(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    if (*ctx).extra_cfg.auto_tiles != 0 {
        (*ctx).base.err_detail = b"AUTO_TILES is set so AV1E_SET_TILE_ROWS should not be called.\0"
            as *const u8 as *const core::ffi::c_char;
        return AOM_CODEC_INVALID_PARAM;
    }
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    let tile_rows: u32 = args.next_arg::<u32>();
    if tile_rows == extra_cfg.tile_rows {
        return AOM_CODEC_OK;
    }
    extra_cfg.tile_rows = tile_rows;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_enable_tpl_model(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    let tpl_model_arg: u32 = args.next_arg::<u32>();
    extra_cfg.enable_tpl_model = tpl_model_arg;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_enable_keyframe_filtering(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    extra_cfg.enable_keyframe_filtering = args.next_arg::<u32>() as u32;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_validate_hbd_input(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    extra_cfg.validate_hbd_input = args.next_arg::<i32>() as u32;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_arnr_max_frames(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    extra_cfg.arnr_max_frames = args.next_arg::<u32>() as u32;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_arnr_strength(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    extra_cfg.arnr_strength = args.next_arg::<u32>() as u32;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn handle_tuning(extra_cfg: *mut av1_extracfg) -> aom_codec_err_t {
    if (*extra_cfg).tuning as u32 == AOM_TUNE_IQ as i32 as u32
        || (*extra_cfg).tuning as u32 == AOM_TUNE_SSIMULACRA2 as i32 as u32
    {
        (*extra_cfg).enable_qm = 1 as u32;
        (*extra_cfg).qm_min = QM_FIRST_IQ_SSIMULACRA2 as u32;
        (*extra_cfg).qm_max = QM_LAST_IQ_SSIMULACRA2 as u32;
        (*extra_cfg).sharpness = 7 as u32;
        (*extra_cfg).dist_metric = AOM_DIST_METRIC_QM_PSNR;
        (*extra_cfg).enable_cdef = CDEF_ADAPTIVE as i32 as u32;
        (*extra_cfg).enable_chroma_deltaq = 1 as u32;
        (*extra_cfg).deltaq_mode = DELTA_Q_VARIANCE_BOOST as i32 as DELTAQ_MODE;
        (*extra_cfg).screen_detection_mode = AOM_SCREEN_DETECTION_ANTIALIASING_AWARE;
    }
    if (*extra_cfg).tuning as u32 == AOM_TUNE_IQ as i32 as u32 {
        (*extra_cfg).enable_adaptive_sharpness = 1 as u32;
    }
    return AOM_CODEC_OK;
}
unsafe extern "C-unwind" fn ctrl_set_tuning(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    extra_cfg.tuning = args.next_arg::<i32>() as aom_tune_metric;
    let err: aom_codec_err_t = handle_tuning(&raw mut extra_cfg);
    if err as u32 != AOM_CODEC_OK as i32 as u32 {
        return err;
    }
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_cq_level(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    extra_cfg.cq_level = args.next_arg::<u32>() as u32;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_rc_max_intra_bitrate_pct(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    extra_cfg.rc_max_intra_bitrate_pct = args.next_arg::<u32>() as u32;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_rc_max_inter_bitrate_pct(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    extra_cfg.rc_max_inter_bitrate_pct = args.next_arg::<u32>() as u32;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_rc_gf_cbr_boost_pct(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    extra_cfg.gf_cbr_boost_pct = args.next_arg::<u32>() as u32;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_lossless(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    extra_cfg.lossless = args.next_arg::<u32>() as u32;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_enable_cdef(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    extra_cfg.enable_cdef = args.next_arg::<u32>() as u32;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_enable_restoration(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    let restoration_arg: u32 = args.next_arg::<u32>();
    extra_cfg.enable_restoration = restoration_arg;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_force_video_mode(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    extra_cfg.force_video_mode = args.next_arg::<u32>() as u32;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_enable_obmc(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    let obmc_arg: u32 = args.next_arg::<u32>();
    extra_cfg.enable_obmc = obmc_arg;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_disable_trellis_quant(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    extra_cfg.disable_trellis_quant = args.next_arg::<u32>() as u32;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_enable_qm(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    extra_cfg.enable_qm = args.next_arg::<u32>() as u32;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_qm_y(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    extra_cfg.qm_y = args.next_arg::<u32>() as u32;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_qm_u(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    extra_cfg.qm_u = args.next_arg::<u32>() as u32;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_qm_v(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    extra_cfg.qm_v = args.next_arg::<u32>() as u32;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_qm_min(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    extra_cfg.qm_min = args.next_arg::<u32>() as u32;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_qm_max(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    extra_cfg.qm_max = args.next_arg::<u32>() as u32;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_num_tg(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    extra_cfg.num_tg = args.next_arg::<u32>() as u32;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_mtu(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    extra_cfg.mtu_size = args.next_arg::<u32>() as u32;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_timing_info_type(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    extra_cfg.timing_info_type = args.next_arg::<i32>() as aom_timing_info_type_t;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_enable_low_complexity_decode(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    extra_cfg.enable_low_complexity_decode = args.next_arg::<u32>() as u32;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_enable_dual_filter(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    extra_cfg.enable_dual_filter = args.next_arg::<i32>() as i32;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_enable_chroma_deltaq(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    extra_cfg.enable_chroma_deltaq = args.next_arg::<i32>() as u32;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_enable_rect_partitions(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    extra_cfg.enable_rect_partitions = args.next_arg::<i32>() as i32;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_enable_ab_partitions(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    extra_cfg.enable_ab_partitions = args.next_arg::<i32>() as i32;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_enable_1to4_partitions(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    extra_cfg.enable_1to4_partitions = args.next_arg::<i32>() as i32;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_min_partition_size(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    extra_cfg.min_partition_size = args.next_arg::<i32>() as i32;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_max_partition_size(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    extra_cfg.max_partition_size = args.next_arg::<i32>() as i32;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_enable_intra_edge_filter(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    extra_cfg.enable_intra_edge_filter = args.next_arg::<i32>() as i32;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_enable_order_hint(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    extra_cfg.enable_order_hint = args.next_arg::<i32>() as i32;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_enable_tx64(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    extra_cfg.enable_tx64 = args.next_arg::<i32>() as i32;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_enable_flip_idtx(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    extra_cfg.enable_flip_idtx = args.next_arg::<i32>() as i32;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_enable_rect_tx(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    extra_cfg.enable_rect_tx = args.next_arg::<i32>() as i32;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_enable_dist_wtd_comp(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    extra_cfg.enable_dist_wtd_comp = args.next_arg::<i32>() as i32;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_max_reference_frames(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    extra_cfg.max_reference_frames = args.next_arg::<i32>() as i32;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_enable_reduced_reference_set(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    extra_cfg.enable_reduced_reference_set = args.next_arg::<i32>() as i32;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_enable_ref_frame_mvs(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    extra_cfg.enable_ref_frame_mvs = args.next_arg::<i32>() as i32;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_allow_ref_frame_mvs(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    extra_cfg.allow_ref_frame_mvs = args.next_arg::<i32>() as i32;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_enable_masked_comp(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    extra_cfg.enable_masked_comp = args.next_arg::<i32>() as i32;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_enable_onesided_comp(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    extra_cfg.enable_onesided_comp = args.next_arg::<i32>() as i32;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_enable_interintra_comp(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    extra_cfg.enable_interintra_comp = args.next_arg::<i32>() as i32;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_enable_smooth_interintra(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    extra_cfg.enable_smooth_interintra = args.next_arg::<i32>() as i32;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_enable_diff_wtd_comp(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    extra_cfg.enable_diff_wtd_comp = args.next_arg::<i32>() as i32;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_enable_interinter_wedge(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    extra_cfg.enable_interinter_wedge = args.next_arg::<i32>() as i32;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_enable_interintra_wedge(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    extra_cfg.enable_interintra_wedge = args.next_arg::<i32>() as i32;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_enable_global_motion(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    let global_motion_arg: i32 = args.next_arg::<i32>();
    extra_cfg.enable_global_motion = global_motion_arg;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_enable_warped_motion(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    let warped_motion_arg: i32 = args.next_arg::<i32>();
    extra_cfg.enable_warped_motion = warped_motion_arg;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_allow_warped_motion(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    extra_cfg.allow_warped_motion = args.next_arg::<i32>() as i32;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_enable_filter_intra(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    extra_cfg.enable_filter_intra = args.next_arg::<i32>() as i32;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_enable_smooth_intra(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    extra_cfg.enable_smooth_intra = args.next_arg::<i32>() as i32;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_enable_directional_intra(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    extra_cfg.enable_directional_intra = args.next_arg::<i32>() as i32;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_enable_diagonal_intra(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    extra_cfg.enable_diagonal_intra = args.next_arg::<i32>() as i32;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_enable_paeth_intra(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    extra_cfg.enable_paeth_intra = args.next_arg::<i32>() as i32;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_enable_cfl_intra(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    extra_cfg.enable_cfl_intra = args.next_arg::<i32>() as i32;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_enable_superres(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    extra_cfg.enable_superres = args.next_arg::<i32>() as i32;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_enable_overlay(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    extra_cfg.enable_overlay = args.next_arg::<i32>() as i32;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_enable_palette(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    extra_cfg.enable_palette = args.next_arg::<i32>() as i32;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_enable_intrabc(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    extra_cfg.enable_intrabc = args.next_arg::<i32>() as i32;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_enable_angle_delta(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    extra_cfg.enable_angle_delta = args.next_arg::<i32>() as i32;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_error_resilient_mode(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    extra_cfg.error_resilient_mode = args.next_arg::<i32>() as i32;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_s_frame_mode(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    extra_cfg.s_frame_mode = args.next_arg::<i32>() as i32;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_frame_parallel_decoding_mode(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    extra_cfg.frame_parallel_decoding_mode = args.next_arg::<u32>() as u32;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_single_tile_decoding(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    extra_cfg.single_tile_decoding = args.next_arg::<u32>() as u32;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_aq_mode(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    extra_cfg.aq_mode = args.next_arg::<u32>() as AQ_MODE;
    if (*(*(*ctx).ppi).cpi).rc.use_external_qp_one_pass != 0 {
        extra_cfg.aq_mode = 0 as AQ_MODE;
    }
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_reduced_tx_type_set(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    extra_cfg.reduced_tx_type_set = args.next_arg::<i32>() as i32;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_intra_dct_only(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    extra_cfg.use_intra_dct_only = args.next_arg::<i32>() as i32;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_inter_dct_only(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    extra_cfg.use_inter_dct_only = args.next_arg::<i32>() as i32;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_intra_default_tx_only(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    extra_cfg.use_intra_default_tx_only = args.next_arg::<i32>() as i32;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_enable_tx_size_search(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    extra_cfg.enable_tx_size_search = args.next_arg::<i32>() as i32;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_quant_b_adapt(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    extra_cfg.quant_b_adapt = args.next_arg::<i32>() as i32;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_vbr_corpus_complexity_lap(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    extra_cfg.vbr_corpus_complexity_lap = args.next_arg::<u32>() as u32;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_coeff_cost_upd_freq(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    extra_cfg.coeff_cost_upd_freq = args.next_arg::<u32>() as COST_UPDATE_TYPE;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_mode_cost_upd_freq(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    extra_cfg.mode_cost_upd_freq = args.next_arg::<u32>() as COST_UPDATE_TYPE;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_mv_cost_upd_freq(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    extra_cfg.mv_cost_upd_freq = args.next_arg::<u32>() as COST_UPDATE_TYPE;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_dv_cost_upd_freq(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    extra_cfg.dv_cost_upd_freq = args.next_arg::<u32>() as COST_UPDATE_TYPE;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_vmaf_model_path(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    let str: *const core::ffi::c_char = args.next_arg::<*const core::ffi::c_char>();
    let ret: aom_codec_err_t = allocate_and_set_string(
        str,
        default_extra_cfg.vmaf_model_path,
        &raw mut extra_cfg.vmaf_model_path,
        ((*(*ctx).ppi).error.detail).as_mut_ptr(),
    ) as aom_codec_err_t;
    if ret as u32 != AOM_CODEC_OK as i32 as u32 {
        return ret;
    }
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_partition_info_path(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    let str: *const core::ffi::c_char = args.next_arg::<*const core::ffi::c_char>();
    let ret: aom_codec_err_t = allocate_and_set_string(
        str,
        default_extra_cfg.partition_info_path,
        &raw mut extra_cfg.partition_info_path,
        ((*(*ctx).ppi).error.detail).as_mut_ptr(),
    ) as aom_codec_err_t;
    if ret as u32 != AOM_CODEC_OK as i32 as u32 {
        return ret;
    }
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_enable_rate_guide_deltaq(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    extra_cfg.enable_rate_guide_deltaq = args.next_arg::<u32>() as u32;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_rate_distribution_info(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    let str: *const core::ffi::c_char = args.next_arg::<*const core::ffi::c_char>();
    let ret: aom_codec_err_t = allocate_and_set_string(
        str,
        default_extra_cfg.rate_distribution_info,
        &raw mut extra_cfg.rate_distribution_info,
        ((*(*ctx).ppi).error.detail).as_mut_ptr(),
    ) as aom_codec_err_t;
    if ret as u32 != AOM_CODEC_OK as i32 as u32 {
        return ret;
    }
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_film_grain_test_vector(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    extra_cfg.film_grain_test_vector = args.next_arg::<i32>() as i32;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_film_grain_table(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    let str: *const core::ffi::c_char = args.next_arg::<*const core::ffi::c_char>();
    if str.is_null() {
        extra_cfg.film_grain_table_filename = str;
    } else {
        let ret: aom_codec_err_t = allocate_and_set_string(
            str,
            default_extra_cfg.film_grain_table_filename,
            &raw mut extra_cfg.film_grain_table_filename,
            ((*(*ctx).ppi).error.detail).as_mut_ptr(),
        ) as aom_codec_err_t;
        if ret as u32 != AOM_CODEC_OK as i32 as u32 {
            return ret;
        }
    }
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_denoise_noise_level(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    extra_cfg.noise_level = args.next_arg::<i32>() as f32 / 10.0f32;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_denoise_block_size(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    extra_cfg.noise_block_size = args.next_arg::<u32>() as i32;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_enable_dnl_denoising(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    extra_cfg.enable_dnl_denoising = args.next_arg::<i32>() as i32;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_deltaq_mode(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    let deltaq_arg: DELTAQ_MODE = args.next_arg::<u32>() as DELTAQ_MODE;
    extra_cfg.deltaq_mode = deltaq_arg;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_deltaq_strength(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    extra_cfg.deltaq_strength = args.next_arg::<u32>() as u32;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_deltalf_mode(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    extra_cfg.deltalf_mode = args.next_arg::<u32>() as i32;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_min_gf_interval(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    extra_cfg.min_gf_interval = args.next_arg::<u32>() as u32;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_max_gf_interval(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    extra_cfg.max_gf_interval = args.next_arg::<u32>() as u32;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_gf_min_pyr_height(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    extra_cfg.gf_min_pyr_height = args.next_arg::<u32>() as u32;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_gf_max_pyr_height(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    extra_cfg.gf_max_pyr_height = args.next_arg::<u32>() as u32;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_frame_periodic_boost(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    extra_cfg.frame_periodic_boost = args.next_arg::<u32>() as u32;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_enable_motion_vector_unit_test(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    extra_cfg.motion_vector_unit_test = args.next_arg::<u32>() as u32;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
extern "C-unwind" fn ctrl_enable_fpmt_unit_test(
    ctx: *mut aom_codec_alg_priv_t,
    args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    return AOM_CODEC_INCAPABLE;
}
unsafe extern "C-unwind" fn ctrl_enable_ext_tile_debug(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    extra_cfg.ext_tile_debug = args.next_arg::<u32>() as u32;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_target_seq_level_idx(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    let val: i32 = args.next_arg::<i32>();
    let level: i32 = val % 100;
    let operating_point_idx: i32 = val / 100;
    if operating_point_idx < 0 || operating_point_idx >= MAX_NUM_OPERATING_POINTS {
        let err_string: *mut core::ffi::c_char = ((*(*ctx).ppi).error.detail).as_mut_ptr();
        snprintf(
            err_string,
            ARG_ERR_MSG_MAX_LEN as usize,
            b"Invalid operating point index: %d\0" as *const u8 as *const core::ffi::c_char,
            operating_point_idx,
        );
        (*ctx).base.err_detail = err_string;
        return AOM_CODEC_INVALID_PARAM;
    }
    extra_cfg.target_seq_level_idx[operating_point_idx as usize] = level as AV1_LEVEL;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_tier_mask(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    extra_cfg.tier_mask = args.next_arg::<u32>() as u32;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_min_cr(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    extra_cfg.min_cr = args.next_arg::<u32>() as u32;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_enable_sb_multipass_unit_test(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    extra_cfg.sb_multipass_unit_test = args.next_arg::<u32>() as u32;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_enable_sb_qp_sweep(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    extra_cfg.sb_qp_sweep = args.next_arg::<u32>() as i32;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_external_partition(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let cpi: *mut AV1_COMP = (*(*ctx).ppi).cpi as *mut AV1_COMP;
    let funcs: aom_ext_part_funcs_t = *args.next_arg::<*mut aom_ext_part_funcs_t>();
    let mut config: aom_ext_part_config_t = aom_ext_part_config { superblock_size: 0 };
    config.superblock_size = (*(*cpi).common.seq_params).sb_size as i32;
    let status: aom_codec_err_t =
        av1_ext_part_create(funcs, config, &raw mut (*cpi).ext_part_controller) as aom_codec_err_t;
    return status;
}
unsafe extern "C-unwind" fn ctrl_set_loopfilter_control(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    extra_cfg.loopfilter_control = args.next_arg::<i32>() as LOOPFILTER_CONTROL;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_skip_postproc_filtering(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    if (*ctx).cfg.g_usage != AOM_USAGE_ALL_INTRA {
        return AOM_CODEC_INCAPABLE;
    }
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    extra_cfg.skip_postproc_filtering = args.next_arg::<u32>() as u32;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_mode_ref_delta_enabled(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    extra_cfg.mode_ref_delta_enabled = args.next_arg::<i32>() as i32;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_rtc_external_rc(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    (*(*(*ctx).ppi).cpi).rc.rtc_external_ratectrl = args.next_arg::<i32>() as i32;
    return AOM_CODEC_OK;
}
unsafe extern "C-unwind" fn ctrl_set_quantizer_one_pass(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let qp: i32 = args.next_arg::<i32>();
    if qp < 0 || qp > 63 {
        return AOM_CODEC_INVALID_PARAM;
    }
    let cfg: *mut aom_codec_enc_cfg_t = &raw mut (*ctx).cfg;
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    (*cfg).rc_max_quantizer = qp as u32;
    (*cfg).rc_min_quantizer = (*cfg).rc_max_quantizer;
    extra_cfg.aq_mode = 0 as AQ_MODE;
    (*(*(*ctx).ppi).cpi).rc.use_external_qp_one_pass = 1;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_bitrate_one_pass_cbr(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let ppi: *mut AV1_PRIMARY = (*ctx).ppi;
    let cpi: *mut AV1_COMP = (*ppi).cpi as *mut AV1_COMP;
    let oxcf: *mut AV1EncoderConfig = &raw mut (*cpi).oxcf;
    if is_one_pass_rt_params(cpi) == 0
        || (*oxcf).rc_cfg.mode as u32 != AOM_CBR as i32 as u32
        || (*(*cpi).ppi).use_svc != 0
        || (*ppi).num_fp_contexts != 1
        || !((*ppi).cpi_lap).is_null()
    {
        return AOM_CODEC_INVALID_PARAM;
    }
    let new_bitrate: i32 = args.next_arg::<u32>() as i32;
    (*ctx).cfg.rc_target_bitrate = new_bitrate as u32;
    (*oxcf).rc_cfg.target_bandwidth = (new_bitrate * 1000) as i64;
    set_primary_rc_buffer_sizes(oxcf, ppi);
    av1_new_framerate(cpi, (*cpi).framerate);
    check_reset_rc_flag(cpi);
    return AOM_CODEC_OK;
}
unsafe extern "C-unwind" fn ctrl_set_max_consec_frame_drop_cbr(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let ppi: *mut AV1_PRIMARY = (*ctx).ppi;
    let cpi: *mut AV1_COMP = (*ppi).cpi as *mut AV1_COMP;
    let max_consec_drop: i32 = args.next_arg::<i32>();
    if max_consec_drop < 0 {
        return AOM_CODEC_INVALID_PARAM;
    }
    (*cpi).rc.max_consec_drop = max_consec_drop;
    (*cpi).rc.drop_count_consec = 0;
    return AOM_CODEC_OK;
}
unsafe extern "C-unwind" fn ctrl_set_max_consec_frame_drop_ms_cbr(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let ppi: *mut AV1_PRIMARY = (*ctx).ppi;
    let cpi: *mut AV1_COMP = (*ppi).cpi as *mut AV1_COMP;
    let max_consec_drop_ms: i32 = args.next_arg::<i32>();
    if max_consec_drop_ms < 0 {
        return AOM_CODEC_INVALID_PARAM;
    }
    (*ctx).oxcf.rc_cfg.max_consec_drop_ms = max_consec_drop_ms;
    (*cpi).rc.drop_count_consec = 0;
    return AOM_CODEC_OK;
}
unsafe extern "C-unwind" fn ctrl_set_svc_frame_drop_mode(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let ppi: *mut AV1_PRIMARY = (*ctx).ppi;
    let cpi: *mut AV1_COMP = (*ppi).cpi as *mut AV1_COMP;
    (*cpi).svc.framedrop_mode = args.next_arg::<u32>() as AOM_SVC_FRAME_DROP_MODE;
    if (*cpi).svc.framedrop_mode as u32 != AOM_LAYER_DROP as i32 as u32
        && (*cpi).svc.framedrop_mode as u32 != AOM_FULL_SUPERFRAME_DROP as i32 as u32
    {
        return AOM_CODEC_INVALID_PARAM;
    } else {
        return AOM_CODEC_OK;
    };
}
unsafe extern "C-unwind" fn ctrl_set_auto_tiles(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let auto_tiles: u32 = args.next_arg::<u32>();
    if auto_tiles == (*ctx).extra_cfg.auto_tiles {
        return AOM_CODEC_OK;
    }
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    extra_cfg.auto_tiles = auto_tiles;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_postencode_drop_rtc(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let ppi: *mut AV1_PRIMARY = (*ctx).ppi;
    let cpi: *mut AV1_COMP = (*ppi).cpi as *mut AV1_COMP;
    let enable_postencode_drop: i32 = args.next_arg::<i32>();
    if enable_postencode_drop > 1 || enable_postencode_drop < 0 {
        return AOM_CODEC_INVALID_PARAM;
    }
    (*cpi).rc.postencode_drop = enable_postencode_drop;
    return AOM_CODEC_OK;
}
unsafe extern "C-unwind" fn ctrl_set_screen_content_detection_mode(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    let screen_detection_mode: aom_screen_detection_mode =
        args.next_arg::<i32>() as aom_screen_detection_mode;
    extra_cfg.screen_detection_mode = screen_detection_mode;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn create_stats_buffer(
    frame_stats_buffer: *mut *mut FIRSTPASS_STATS,
    stats_buf_context: *mut STATS_BUFFER_CTX,
    num_lap_buffers: i32,
) -> aom_codec_err_t {
    let res: aom_codec_err_t = AOM_CODEC_OK;
    let size: i32 = get_stats_buf_size(num_lap_buffers, MAX_LAG_BUFFERS);
    *frame_stats_buffer = aom_calloc(
        size as usize,
        ::core::mem::size_of::<FIRSTPASS_STATS>() as usize,
    ) as *mut FIRSTPASS_STATS;
    if (*frame_stats_buffer).is_null() {
        return AOM_CODEC_MEM_ERROR;
    }
    (*stats_buf_context).stats_in_start = *frame_stats_buffer;
    (*stats_buf_context).stats_in_end = (*stats_buf_context).stats_in_start;
    (*stats_buf_context).stats_in_buf_end =
        ((*stats_buf_context).stats_in_start).offset(size as isize);
    (*stats_buf_context).total_left_stats = aom_calloc(
        1 as usize,
        ::core::mem::size_of::<FIRSTPASS_STATS>() as usize,
    ) as *mut FIRSTPASS_STATS;
    if ((*stats_buf_context).total_left_stats).is_null() {
        return AOM_CODEC_MEM_ERROR;
    }
    av1_twopass_zero_stats((*stats_buf_context).total_left_stats);
    (*stats_buf_context).total_stats = aom_calloc(
        1 as usize,
        ::core::mem::size_of::<FIRSTPASS_STATS>() as usize,
    ) as *mut FIRSTPASS_STATS;
    if ((*stats_buf_context).total_stats).is_null() {
        return AOM_CODEC_MEM_ERROR;
    }
    av1_twopass_zero_stats((*stats_buf_context).total_stats);
    return res;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_create_context_and_bufferpool"
)]
pub unsafe extern "C-unwind" fn av1_create_context_and_bufferpool(
    ppi: *mut AV1_PRIMARY,
    p_cpi: *mut *mut AV1_COMP,
    p_buffer_pool: *mut *mut BufferPool,
    oxcf: *const AV1EncoderConfig,
    stage: COMPRESSOR_STAGE,
    lap_lag_in_frames: i32,
) -> aom_codec_err_t {
    let mut res: aom_codec_err_t = AOM_CODEC_OK;
    let mut buffer_pool: *mut BufferPool = *p_buffer_pool;
    if buffer_pool.is_null() {
        buffer_pool = aom_calloc(1 as usize, ::core::mem::size_of::<BufferPool>() as usize)
            as *mut BufferPool;
        if buffer_pool.is_null() {
            return AOM_CODEC_MEM_ERROR;
        }
        (*buffer_pool).num_frame_bufs = (if (*oxcf).mode as i32 == ALLINTRA as i32 {
            FRAME_BUFFERS_ALLINTRA
        } else {
            REF_FRAMES as i32 + 1 + INTER_REFS_PER_FRAME as i32
        }) as u8;
        (*buffer_pool).frame_bufs = aom_calloc(
            (*buffer_pool).num_frame_bufs as usize,
            ::core::mem::size_of::<RefCntBuffer>() as usize,
        ) as *mut RefCntBuffer;
        if ((*buffer_pool).frame_bufs).is_null() {
            (*buffer_pool).num_frame_bufs = 0 as u8;
            aom_free(buffer_pool as *mut core::ffi::c_void);
            return AOM_CODEC_MEM_ERROR;
        }
        if crate::platform::sync_op(crate::platform::SyncOp::MutexInit(
            &raw mut (*buffer_pool).pool_mutex,
            0 as *const pthread_mutexattr_t,
        )) != 0
        {
            aom_free((*buffer_pool).frame_bufs as *mut core::ffi::c_void);
            (*buffer_pool).frame_bufs = 0 as *mut RefCntBuffer;
            (*buffer_pool).num_frame_bufs = 0 as u8;
            aom_free(buffer_pool as *mut core::ffi::c_void);
            return AOM_CODEC_MEM_ERROR;
        }
        *p_buffer_pool = buffer_pool;
    }
    *p_cpi = av1_create_compressor(
        ppi as *mut AV1_PRIMARY,
        oxcf,
        buffer_pool as *mut BufferPool,
        stage,
        lap_lag_in_frames,
    ) as *mut AV1_COMP;
    if (*p_cpi).is_null() {
        res = AOM_CODEC_MEM_ERROR;
    }
    return res;
}
unsafe extern "C-unwind" fn ctrl_set_fp_mt(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    extra_cfg.fp_mt = args.next_arg::<u32>() as u32;
    let result: aom_codec_err_t = update_extra_cfg(ctx, &raw mut extra_cfg) as aom_codec_err_t;
    let mut num_fp_contexts: i32 = 1;
    if (*(*ctx).ppi).num_fp_contexts == 1 {
        num_fp_contexts = av1_compute_num_fp_contexts(
            (*ctx).ppi,
            &raw mut (**((*(*ctx).ppi).parallel_cpi).as_mut_ptr().offset(0)).oxcf,
        );
        if num_fp_contexts > 1 {
            let mut i: i32 = 0;
            i = 1;
            while i < num_fp_contexts {
                let res: i32 = av1_create_context_and_bufferpool(
                    (*ctx).ppi,
                    &raw mut *((*(*ctx).ppi).parallel_cpi).as_mut_ptr().offset(i as isize),
                    &raw mut (*ctx).buffer_pool,
                    &raw mut (*ctx).oxcf,
                    ENCODE_STAGE as i32 as COMPRESSOR_STAGE,
                    -1,
                ) as i32;
                if res != AOM_CODEC_OK as i32 {
                    return res as aom_codec_err_t;
                }
                (*(*(*ctx).ppi).parallel_cpi[i as usize])
                    .twopass_frame
                    .stats_in = (*(*(*ctx).ppi).twopass.stats_buf_ctx).stats_in_start;
                i += 1;
            }
        }
    }
    (*(*ctx).ppi).num_fp_contexts = num_fp_contexts;
    return result;
}
unsafe extern "C-unwind" fn ctrl_set_auto_intra_tools_off(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    extra_cfg.auto_intra_tools_off = args.next_arg::<u32>() as i32;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn encoder_init(ctx: *mut aom_codec_ctx_t) -> aom_codec_err_t {
    let mut res: aom_codec_err_t = AOM_CODEC_OK;
    if ((*ctx).priv_0).is_null() {
        let priv_0: *mut aom_codec_alg_priv = aom_calloc(
            1 as usize,
            ::core::mem::size_of::<aom_codec_alg_priv>() as usize,
        ) as *mut aom_codec_alg_priv;
        if priv_0.is_null() {
            return AOM_CODEC_MEM_ERROR;
        }
        (*ctx).priv_0 = priv_0 as *mut aom_codec_priv_t;
        (*(*ctx).priv_0).init_flags = (*ctx).init_flags;
        if cfg!(debug_assertions) as i32 != 0 && ((*ctx).config.enc).is_null() {
            crate::platform::ferrisma_assert_fail(
                b"ctx->config.enc\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/av1_cx_iface.c\0" as *const u8 as *const core::ffi::c_char,
                3085 as u32,
                (::core::mem::transmute::<[u8; 13], [core::ffi::c_char; 13]>(*b"encoder_init\0"))
                    .as_ptr(),
            );
        } else {
        };
        (*priv_0).cfg = *(*ctx).config.enc as aom_codec_enc_cfg_t;
        (*ctx).config.enc = &raw mut (*priv_0).cfg;
        (*priv_0).extra_cfg = default_extra_cfg;
        if (*priv_0).cfg.g_usage == AOM_USAGE_ALL_INTRA {
            (*priv_0).extra_cfg.enable_cdef = 0 as u32;
            (*priv_0).extra_cfg.screen_detection_mode = AOM_SCREEN_DETECTION_ANTIALIASING_AWARE;
            (*priv_0).extra_cfg.qm_min = DEFAULT_QM_FIRST_ALLINTRA as u32;
            (*priv_0).extra_cfg.qm_max = DEFAULT_QM_LAST_ALLINTRA as u32;
        }
        av1_initialize_enc((*priv_0).cfg.g_usage, (*priv_0).cfg.rc_end_usage);
        res = validate_config(priv_0, &raw mut (*priv_0).cfg, &raw mut (*priv_0).extra_cfg);
        if res as u32 == AOM_CODEC_OK as i32 as u32 {
            let num_lap_buffers: *mut i32 = &raw mut (*priv_0).num_lap_buffers;
            let mut lap_lag_in_frames: i32 = 0;
            *num_lap_buffers = 0;
            (*priv_0).timestamp_ratio.den = (*priv_0).cfg.g_timebase.den;
            (*priv_0).timestamp_ratio.num =
                (*priv_0).cfg.g_timebase.num as i64 * TICKS_PER_SEC as i64;
            reduce_ratio(&raw mut (*priv_0).timestamp_ratio);
            set_encoder_config(
                &raw mut (*priv_0).oxcf,
                &raw mut (*priv_0).cfg,
                &raw mut (*priv_0).extra_cfg,
            );
            if (*priv_0).oxcf.pass as u32 == AOM_RC_ONE_PASS as i32 as u32 {
                let lag_in_frames: i32 = (*priv_0).cfg.g_lag_in_frames as i32;
                *num_lap_buffers = if lag_in_frames
                    < (if 48 < (*priv_0).oxcf.kf_cfg.key_freq_max + 16 {
                        48
                    } else {
                        (*priv_0).oxcf.kf_cfg.key_freq_max + 16
                    }) {
                    lag_in_frames
                } else if 48 < (*priv_0).oxcf.kf_cfg.key_freq_max + 16 {
                    48
                } else {
                    (*priv_0).oxcf.kf_cfg.key_freq_max + 16
                };
                if (*priv_0).cfg.g_lag_in_frames as i32 - *num_lap_buffers >= LAP_LAG_IN_FRAMES {
                    lap_lag_in_frames = LAP_LAG_IN_FRAMES;
                }
            }
            (*priv_0).oxcf.use_highbitdepth =
                if (*ctx).init_flags & AOM_CODEC_USE_HIGHBITDEPTH as aom_codec_flags_t != 0 {
                    1
                } else {
                    0
                } != 0;
            (*priv_0).monochrome_on_init = (*priv_0).cfg.monochrome != 0;
            (*priv_0).ppi = av1_create_primary_compressor(
                &raw mut (*priv_0).pkt_list.head,
                *num_lap_buffers,
                &raw mut (*priv_0).oxcf,
            ) as *mut AV1_PRIMARY;
            if ((*priv_0).ppi).is_null() {
                return AOM_CODEC_MEM_ERROR;
            }
            res = create_stats_buffer(
                &raw mut (*priv_0).frame_stats_buffer,
                &raw mut (*priv_0).stats_buf_context,
                *num_lap_buffers,
            );
            if res as u32 != AOM_CODEC_OK as i32 as u32 {
                return res;
            }
            if cfg!(debug_assertions) as i32 != 0 && !(48 >= 48) {
                crate::platform::ferrisma_assert_fail(
                    b"MAX_LAP_BUFFERS >= MAX_LAG_BUFFERS\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/av1_cx_iface.c\0" as *const u8 as *const core::ffi::c_char,
                    3160 as u32,
                    (::core::mem::transmute::<[u8; 13], [core::ffi::c_char; 13]>(
                        *b"encoder_init\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            let size: i32 = get_stats_buf_size(*num_lap_buffers, MAX_LAG_BUFFERS);
            let mut i: i32 = 0;
            while i < size {
                (*(*priv_0).ppi).twopass.frame_stats_arr[i as usize] =
                    &raw mut *((*priv_0).frame_stats_buffer).offset(i as isize)
                        as *mut FIRSTPASS_STATS;
                i += 1;
            }
            (*(*priv_0).ppi).twopass.stats_buf_ctx = &raw mut (*priv_0).stats_buf_context;
            if cfg!(debug_assertions) as i32 != 0 && !((*(*priv_0).ppi).num_fp_contexts >= 1) {
                crate::platform::ferrisma_assert_fail(
                    b"priv->ppi->num_fp_contexts >= 1\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/av1_cx_iface.c\0" as *const u8 as *const core::ffi::c_char,
                    3168 as u32,
                    (::core::mem::transmute::<[u8; 13], [core::ffi::c_char; 13]>(
                        *b"encoder_init\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            res = av1_create_context_and_bufferpool(
                (*priv_0).ppi,
                &raw mut *((*(*priv_0).ppi).parallel_cpi).as_mut_ptr().offset(0),
                &raw mut (*priv_0).buffer_pool,
                &raw mut (*priv_0).oxcf,
                ENCODE_STAGE as i32 as COMPRESSOR_STAGE,
                -1,
            );
            if res as u32 != AOM_CODEC_OK as i32 as u32 {
                (*priv_0).base.err_detail = b"av1_create_context_and_bufferpool() failed\0"
                    as *const u8
                    as *const core::ffi::c_char;
                return res;
            }
            (*(*(*priv_0).ppi).parallel_cpi[0]).twopass_frame.stats_in =
                (*(*(*priv_0).ppi).twopass.stats_buf_ctx).stats_in_start;
            (*(*priv_0).ppi).cpi = (*(*priv_0).ppi).parallel_cpi[0];
            if res as u32 == AOM_CODEC_OK as i32 as u32 && *num_lap_buffers != 0 {
                res = av1_create_context_and_bufferpool(
                    (*priv_0).ppi,
                    &raw mut (*(*priv_0).ppi).cpi_lap,
                    &raw mut (*priv_0).buffer_pool_lap,
                    &raw mut (*priv_0).oxcf,
                    LAP_STAGE as i32 as COMPRESSOR_STAGE,
                    clamp(lap_lag_in_frames, 0, MAX_LAG_BUFFERS),
                );
            }
        }
    }
    return res;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_destroy_context_and_bufferpool"
)]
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
        aom_free(*p_buffer_pool as *mut core::ffi::c_void);
        *p_buffer_pool = 0 as *mut BufferPool;
    }
}
unsafe extern "C-unwind" fn destroy_stats_buffer(
    stats_buf_context: *mut STATS_BUFFER_CTX,
    frame_stats_buffer: *mut FIRSTPASS_STATS,
) {
    aom_free((*stats_buf_context).total_left_stats as *mut core::ffi::c_void);
    aom_free((*stats_buf_context).total_stats as *mut core::ffi::c_void);
    aom_free(frame_stats_buffer as *mut core::ffi::c_void);
}
unsafe extern "C-unwind" fn check_and_free_string(
    default_str: *const core::ffi::c_char,
    ptr: *mut *const core::ffi::c_char,
) {
    if *ptr == default_str {
        return;
    }
    aom_free(*ptr as *mut core::ffi::c_void);
    *ptr = 0 as *const core::ffi::c_char;
}
unsafe extern "C-unwind" fn destroy_extra_config(extra_cfg: *mut av1_extracfg) {
    check_and_free_string(
        default_extra_cfg.two_pass_output,
        &raw mut (*extra_cfg).two_pass_output,
    );
    check_and_free_string(
        default_extra_cfg.two_pass_output,
        &raw mut (*extra_cfg).second_pass_log,
    );
    check_and_free_string(
        default_extra_cfg.partition_info_path,
        &raw mut (*extra_cfg).partition_info_path,
    );
    check_and_free_string(
        default_extra_cfg.rate_distribution_info,
        &raw mut (*extra_cfg).rate_distribution_info,
    );
    check_and_free_string(
        default_extra_cfg.film_grain_table_filename,
        &raw mut (*extra_cfg).film_grain_table_filename,
    );
}
unsafe extern "C-unwind" fn encoder_destroy(ctx: *mut aom_codec_alg_priv_t) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    free((*ctx).cx_data as *mut core::ffi::c_void);
    destroy_extra_config(&raw mut (*ctx).extra_cfg);
    if !((*ctx).ppi).is_null() {
        let ppi: *mut AV1_PRIMARY = (*ctx).ppi;
        if !((*ppi).cpi).is_null() {
            av1_extrc_delete(&raw mut (*(*ppi).cpi).ext_ratectrl);
        }
        let mut i: i32 = 0;
        while i < MAX_PARALLEL_FRAMES - 1 {
            if !((*ppi).parallel_frames_data[i as usize].cx_data).is_null() {
                free((*ppi).parallel_frames_data[i as usize].cx_data as *mut core::ffi::c_void);
            }
            i += 1;
        }
        let mut i_0: i32 = 0;
        while i_0 < MAX_PARALLEL_FRAMES {
            av1_destroy_context_and_bufferpool(
                (*ppi).parallel_cpi[i_0 as usize],
                &raw mut (*ctx).buffer_pool,
            );
            i_0 += 1;
        }
        (*ppi).cpi = 0 as *mut AV1_COMP;
        if !((*ppi).cpi_lap).is_null() {
            av1_destroy_context_and_bufferpool(
                (*ppi).cpi_lap as *mut AV1_COMP,
                &raw mut (*ctx).buffer_pool_lap,
            );
        }
        av1_remove_primary_compressor(ppi);
    }
    destroy_stats_buffer(&raw mut (*ctx).stats_buf_context, (*ctx).frame_stats_buffer);
    aom_free(ctx as *mut core::ffi::c_void);
    return AOM_CODEC_OK;
}
unsafe extern "C-unwind" fn get_frame_pkt_flags(
    cpi: *const AV1_COMP,
    lib_flags: u32,
) -> aom_codec_frame_flags_t {
    let mut flags: aom_codec_frame_flags_t = (lib_flags as aom_codec_frame_flags_t) << 16;
    if lib_flags & FRAMEFLAGS_KEY as i32 as u32 != 0 {
        flags = (flags as u32 | AOM_FRAME_IS_KEY) as aom_codec_frame_flags_t;
    }
    if lib_flags & FRAMEFLAGS_INTRAONLY as i32 as u32 != 0 {
        flags = (flags as u32 | AOM_FRAME_IS_INTRAONLY) as aom_codec_frame_flags_t;
    }
    if lib_flags & FRAMEFLAGS_SWITCH as i32 as u32 != 0 {
        flags = (flags as u32 | AOM_FRAME_IS_SWITCH) as aom_codec_frame_flags_t;
    }
    if lib_flags & FRAMEFLAGS_ERROR_RESILIENT as i32 as u32 != 0 {
        flags = (flags as u32 | AOM_FRAME_IS_ERROR_RESILIENT) as aom_codec_frame_flags_t;
    }
    if (*cpi).droppable != 0 {
        flags = (flags as u32 | AOM_FRAME_IS_DROPPABLE) as aom_codec_frame_flags_t;
    }
    return flags;
}
#[inline]
unsafe extern "C-unwind" fn get_src_border_in_pixels(
    cpi: *mut AV1_COMP,
    sb_size: BLOCK_SIZE,
) -> i32 {
    if (*cpi).oxcf.mode as i32 != REALTIME as i32
        || av1_is_resize_needed(&raw mut (*cpi).oxcf) as i32 != 0
    {
        return (*cpi).oxcf.border_in_pixels;
    }
    let sb_size_in_pixels_log2: i32 = mi_size_wide_log2[sb_size as usize] as i32 + MI_SIZE_LOG2;
    let sb_aligned_width: i32 = (*cpi).oxcf.frm_dim_cfg.width + ((1 << sb_size_in_pixels_log2) - 1)
        & !((1 << sb_size_in_pixels_log2) - 1);
    let sb_aligned_height: i32 = (*cpi).oxcf.frm_dim_cfg.height
        + ((1 << sb_size_in_pixels_log2) - 1)
        & !((1 << sb_size_in_pixels_log2) - 1);
    let border_pixels_width: i32 =
        sb_aligned_width - (*cpi).oxcf.frm_dim_cfg.width + ((1 << 5) - 1) & !((1 << 5) - 1);
    let border_pixels_height: i32 =
        sb_aligned_height - (*cpi).oxcf.frm_dim_cfg.height + ((1 << 5) - 1) & !((1 << 5) - 1);
    let border_in_pixels: i32 = if (if border_pixels_width > border_pixels_height {
        border_pixels_width
    } else {
        border_pixels_height
    }) > 32
    {
        if border_pixels_width > border_pixels_height {
            border_pixels_width
        } else {
            border_pixels_height
        }
    } else {
        32
    };
    return border_in_pixels;
}
unsafe extern "C-unwind" fn encoder_encode(
    ctx: *mut aom_codec_alg_priv_t,
    img: *const aom_image_t,
    pts: aom_codec_pts_t,
    duration: core::ffi::c_ulong,
    enc_flags: aom_enc_frame_flags_t,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let kMinCompressedSize: usize = 8192 as usize;
    let mut res: aom_codec_err_t = AOM_CODEC_OK;
    let ppi: *mut AV1_PRIMARY = (*ctx).ppi;
    let mut ptsvol: aom_codec_pts_t = pts;
    let mut cpi_data: AV1_COMP_DATA = {
        let init = AV1_COMP_DATA {
            cx_data: 0 as *mut u8,
            cx_data_sz: 0,
            frame_size: 0,
            lib_flags: 0,
            ts_frame_start: 0,
            ts_frame_end: 0,
            flush: 0,
            timestamp_ratio: 0 as *const aom_rational64_t,
            pop_lookahead: 0,
        };
        init
    };
    cpi_data.timestamp_ratio = &raw mut (*ctx).timestamp_ratio;
    cpi_data.flush = img.is_null() as i32;
    let cpi_lap: *mut AV1_COMP = (*ppi).cpi_lap as *mut AV1_COMP;
    if ((*ppi).cpi).is_null() {
        return AOM_CODEC_INVALID_PARAM;
    }
    (*(*ppi).cpi).last_coded_width = (*(*ppi).cpi).oxcf.frm_dim_cfg.width;
    (*(*ppi).cpi).last_coded_height = (*(*ppi).cpi).oxcf.frm_dim_cfg.height;
    if (*ppi).lap_enabled != 0
        && cpi_lap.is_null()
        && (*(*ppi).cpi).oxcf.pass as u32 == AOM_RC_ONE_PASS as i32 as u32
    {
        return AOM_CODEC_INVALID_PARAM;
    }
    if !img.is_null() {
        ::core::ptr::write_volatile(&raw mut res as *mut aom_codec_err_t, validate_img(ctx, img));
        if res as u32 == AOM_CODEC_OK as i32 as u32 {
            let uncompressed_frame_sz64: u64 = ((((*ctx).cfg.g_w)
                .wrapping_add(((1 as u32) << 5 as i32).wrapping_sub(1 as u32))
                & !((1 as u32) << 5 as i32).wrapping_sub(1 as u32))
                as u64)
                .wrapping_mul(
                    (((*ctx).cfg.g_h).wrapping_add(((1 as u32) << 5 as i32).wrapping_sub(1 as u32))
                        & !((1 as u32) << 5 as i32).wrapping_sub(1 as u32))
                        as u64,
                )
                .wrapping_mul(get_image_bps(img) as u64)
                .wrapping_div(8 as u64);
            let uncompressed_frame_sz: usize = uncompressed_frame_sz64 as usize;
            let mut multiplier: aom_rational_t = aom_rational { num: 0, den: 0 };
            multiplier.num = 8;
            multiplier.den = 1;
            if (*(*ppi).cpi).oxcf.kf_cfg.key_freq_max == 0
                && !(*(*ppi).cpi).oxcf.kf_cfg.fwd_kf_enabled
            {
                multiplier.num = 5;
                multiplier.den = 2;
            }
            if uncompressed_frame_sz > (usize::MAX as usize).wrapping_div(multiplier.num as usize) {
                return AOM_CODEC_MEM_ERROR;
            }
            let mut data_sz: usize = uncompressed_frame_sz
                .wrapping_mul(multiplier.num as usize)
                .wrapping_div(multiplier.den as usize);
            if data_sz < kMinCompressedSize {
                data_sz = kMinCompressedSize;
            }
            if ((*ctx).cx_data).is_null() || (*ctx).cx_data_sz < data_sz {
                (*ctx).cx_data_sz = data_sz;
                free((*ctx).cx_data as *mut core::ffi::c_void);
                (*ctx).cx_data = malloc((*ctx).cx_data_sz) as *mut u8;
                if ((*ctx).cx_data).is_null() {
                    (*ctx).cx_data_sz = 0 as usize;
                    return AOM_CODEC_MEM_ERROR;
                }
            }
            let mut i: i32 = 0;
            while i < (*ppi).num_fp_contexts - 1 {
                if ((*ppi).parallel_frames_data[i as usize].cx_data).is_null()
                    || (*ppi).parallel_frames_data[i as usize].cx_data_sz < data_sz
                {
                    (*ppi).parallel_frames_data[i as usize].cx_data_sz = data_sz;
                    free((*ppi).parallel_frames_data[i as usize].cx_data as *mut core::ffi::c_void);
                    (*ppi).parallel_frames_data[i as usize].frame_size = 0 as usize;
                    (*ppi).parallel_frames_data[i as usize].cx_data =
                        malloc((*ppi).parallel_frames_data[i as usize].cx_data_sz) as *mut u8;
                    if ((*ppi).parallel_frames_data[i as usize].cx_data).is_null() {
                        (*ppi).parallel_frames_data[i as usize].cx_data_sz = 0 as usize;
                        return AOM_CODEC_MEM_ERROR;
                    }
                }
                i += 1;
            }
        }
    }
    (*ctx).pkt_list.alloc.head.cnt = 0 as u32;
    (*ctx).pkt_list.alloc.head.max = (::core::mem::size_of::<[aom_codec_cx_pkt; 256]>() as usize)
        .wrapping_div(::core::mem::size_of::<aom_codec_cx_pkt>() as usize)
        as u32;
    let mut flags: aom_enc_frame_flags_t = enc_flags;
    loop {
        match crate::jump::scope((((*ppi).error.jmp).as_mut_ptr()).cast(), || {
            (*ppi).error.setjmp = 1;
            if (*ppi).use_svc != 0
                && (*(*ppi).cpi).svc.use_flexible_mode == 0
                && flags == 0 as aom_enc_frame_flags_t
            {
                av1_set_svc_fixed_mode((*ppi).cpi);
            }
            av1_apply_encoding_flags((*ppi).cpi as *mut AV1_COMP, flags);
            if !cpi_lap.is_null() {
                av1_apply_encoding_flags(cpi_lap, flags);
            }
            if is_stat_generation_stage((*ppi).cpi) != 0 || is_one_pass_rt_params((*ppi).cpi) != 0 {
                if (*ctx).cfg.kf_mode as u32 == AOM_KF_AUTO as i32 as u32
                    && (*ctx).cfg.kf_min_dist == (*ctx).cfg.kf_max_dist
                {
                    if (*(*ppi).cpi).common.spatial_layer_id == 0 && {
                        (*ctx).fixed_kf_cntr = ((*ctx).fixed_kf_cntr).wrapping_add(1);
                        (*ctx).fixed_kf_cntr > (*ctx).cfg.kf_min_dist
                    } {
                        ::core::ptr::write_volatile(
                            &raw mut flags as *mut aom_enc_frame_flags_t,
                            ::core::ptr::read_volatile::<aom_enc_frame_flags_t>(
                                &flags as *const aom_enc_frame_flags_t,
                            ) | AOM_EFLAG_FORCE_KF as aom_enc_frame_flags_t,
                        );
                        (*ctx).fixed_kf_cntr = 1 as u32;
                    }
                }
            }
            if res as u32 == AOM_CODEC_OK as i32 as u32 {
                let mut cpi: *mut AV1_COMP = (*ppi).cpi as *mut AV1_COMP;
                if flags & AOM_EFLAG_CALCULATE_PSNR as aom_enc_frame_flags_t != 0
                    && (*ctx).cfg.g_lag_in_frames != 0 as u32
                {
                    aom_internal_error(
                        &raw mut (*ppi).error as *mut aom_internal_error_info,
                        AOM_CODEC_INCAPABLE,
                        b"Cannot calculate per-frame PSNR when g_lag_in_frames is nonzero\0"
                            as *const u8 as *const core::ffi::c_char,
                    );
                }
                if flags & AOM_EFLAG_FREEZE_INTERNAL_STATE as aom_enc_frame_flags_t != 0
                    && (*ctx).cfg.g_lag_in_frames != 0 as u32
                {
                    aom_internal_error(
                        &raw mut (*ppi).error as *mut aom_internal_error_info,
                        AOM_CODEC_INCAPABLE,
                        b"Cannot freeze internal state when g_lag_in_frames is nonzero\0"
                            as *const u8 as *const core::ffi::c_char,
                    );
                }
                (*ppi).b_calculate_psnr =
                    ((*ctx).base.init_flags & AOM_CODEC_USE_PSNR as aom_codec_flags_t != 0
                        || flags & AOM_EFLAG_CALCULATE_PSNR as aom_enc_frame_flags_t != 0)
                        as i32;
                (*ppi).b_freeze_internal_state =
                    (flags & AOM_EFLAG_FREEZE_INTERNAL_STATE as aom_enc_frame_flags_t
                        != 0 as aom_enc_frame_flags_t) as i32;
                if !img.is_null() {
                    if (*ctx).pts_offset_initialized == 0 {
                        (*ctx).pts_offset = ptsvol;
                        (*ctx).pts_offset_initialized = 1 as u8;
                    }
                    if ptsvol < (*ctx).pts_offset {
                        aom_internal_error(
                            &raw mut (*ppi).error as *mut aom_internal_error_info,
                            AOM_CODEC_INVALID_PARAM,
                            b"pts is smaller than initial pts\0" as *const u8
                                as *const core::ffi::c_char,
                        );
                    }
                    ::core::ptr::write_volatile(
                        &raw mut ptsvol as *mut aom_codec_pts_t,
                        ::core::ptr::read_volatile::<aom_codec_pts_t>(
                            &ptsvol as *const aom_codec_pts_t,
                        ) - (*ctx).pts_offset,
                    );
                    if ptsvol > i64::MAX as i64 / (*cpi_data.timestamp_ratio).num {
                        aom_internal_error(
                            &raw mut (*ppi).error as *mut aom_internal_error_info,
                            AOM_CODEC_INVALID_PARAM,
                            b"conversion of relative pts to ticks would overflow\0" as *const u8
                                as *const core::ffi::c_char,
                        );
                    }
                    let src_time_stamp: i64 =
                        timebase_units_to_ticks(cpi_data.timestamp_ratio, ptsvol as i64);
                    if duration as u64 > i64::MAX as u64 {
                        aom_internal_error(
                            &raw mut (*ppi).error as *mut aom_internal_error_info,
                            AOM_CODEC_INVALID_PARAM,
                            b"duration is too big\0" as *const u8 as *const core::ffi::c_char,
                        );
                    }
                    if ptsvol > i64::MAX as i64 - duration as i64 {
                        aom_internal_error(
                            &raw mut (*ppi).error as *mut aom_internal_error_info,
                            AOM_CODEC_INVALID_PARAM,
                            b"relative pts + duration is too big\0" as *const u8
                                as *const core::ffi::c_char,
                        );
                    }
                    let pts_end: aom_codec_pts_t = ptsvol + duration as aom_codec_pts_t;
                    if pts_end > i64::MAX as i64 / (*cpi_data.timestamp_ratio).num {
                        aom_internal_error(
                            &raw mut (*ppi).error as *mut aom_internal_error_info,
                            AOM_CODEC_INVALID_PARAM,
                            b"conversion of relative pts + duration to ticks would overflow\0"
                                as *const u8
                                as *const core::ffi::c_char,
                        );
                    }
                    let src_end_time_stamp: i64 =
                        timebase_units_to_ticks(cpi_data.timestamp_ratio, pts_end as i64);
                    let mut sd: YV12_BUFFER_CONFIG = yv12_buffer_config {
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
                                y_buffer: 0 as *mut u8,
                                u_buffer: 0 as *mut u8,
                                v_buffer: 0 as *mut u8,
                            },
                        },
                        use_external_reference_buffers: 0,
                        store_buf_adr: [0 as *mut u8; 3],
                        y_pyramid: 0 as *mut image_pyramid,
                        corners: 0 as *mut corner_list,
                        buffer_alloc: 0 as *mut u8,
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
                        metadata: 0 as *mut aom_metadata_array_t,
                    };
                    ::core::ptr::write_volatile(
                        &raw mut res as *mut aom_codec_err_t,
                        image2yuvconfig(img, &raw mut sd),
                    );
                    if (*ctx).cfg.monochrome != 0 {
                        sd.c2rust_unnamed_4.c2rust_unnamed.v_buffer = 0 as *mut u8;
                        sd.c2rust_unnamed_4.c2rust_unnamed.u_buffer =
                            sd.c2rust_unnamed_4.c2rust_unnamed.v_buffer;
                        sd.c2rust_unnamed_3.c2rust_unnamed.uv_stride = 0;
                        sd.monochrome = 1 as u8;
                    }
                    let use_highbitdepth: i32 = (sd.flags & YV12_FLAG_HIGHBITDEPTH != 0) as i32;
                    let subsampling_x: i32 = sd.subsampling_x;
                    let subsampling_y: i32 = sd.subsampling_y;
                    if ((*ppi).lookahead).is_null() {
                        let lag_in_frames: i32 = if !cpi_lap.is_null() {
                            (*cpi_lap).oxcf.gf_cfg.lag_in_frames
                        } else {
                            (*cpi).oxcf.gf_cfg.lag_in_frames
                        };
                        let oxcf: *mut AV1EncoderConfig = &raw mut (*cpi).oxcf;
                        let sb_size: BLOCK_SIZE = av1_select_sb_size(
                            oxcf,
                            (*oxcf).frm_dim_cfg.width,
                            (*oxcf).frm_dim_cfg.height,
                            (*ppi).number_spatial_layers as i32,
                        ) as BLOCK_SIZE;
                        (*oxcf).border_in_pixels = av1_get_enc_border_size(
                            av1_is_resize_needed(oxcf),
                            (*oxcf).kf_cfg.key_freq_max == 0,
                            sb_size,
                        );
                        let mut i_0: i32 = 0;
                        while i_0 < (*ppi).num_fp_contexts {
                            (*(*ppi).parallel_cpi[i_0 as usize]).oxcf.border_in_pixels =
                                (*oxcf).border_in_pixels;
                            i_0 += 1;
                        }
                        let src_border_in_pixels: i32 =
                            get_src_border_in_pixels(cpi, sb_size) as i32;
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
                    if ((*ppi).lookahead).is_null() {
                        aom_internal_error(
                            &raw mut (*ppi).error as *mut aom_internal_error_info,
                            AOM_CODEC_MEM_ERROR,
                            b"Failed to allocate lag buffers\0" as *const u8
                                as *const core::ffi::c_char,
                        );
                    }
                    let mut i_1: i32 = 0;
                    while i_1 < (*ppi).num_fp_contexts {
                        let err: aom_codec_err_t = av1_check_initial_width(
                            (*ppi).parallel_cpi[i_1 as usize],
                            use_highbitdepth,
                            subsampling_x,
                            subsampling_y,
                        );
                        if err as u32 != AOM_CODEC_OK as i32 as u32 {
                            aom_internal_error(
                                &raw mut (*ppi).error as *mut aom_internal_error_info,
                                err,
                                b"av1_check_initial_width() failed\0" as *const u8
                                    as *const core::ffi::c_char,
                            );
                        }
                        i_1 += 1;
                    }
                    if !cpi_lap.is_null() {
                        let err_0: aom_codec_err_t = av1_check_initial_width(
                            cpi_lap,
                            use_highbitdepth,
                            subsampling_x,
                            subsampling_y,
                        );
                        if err_0 as u32 != AOM_CODEC_OK as i32 as u32 {
                            aom_internal_error(
                                &raw mut (*ppi).error as *mut aom_internal_error_info,
                                err_0,
                                b"av1_check_initial_width() failed\0" as *const u8
                                    as *const core::ffi::c_char,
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
                        ::core::ptr::write_volatile(
                            &raw mut res as *mut aom_codec_err_t,
                            update_error_state(ctx, (*cpi).common.error),
                        );
                    }
                    (*ctx).next_frame_flags = 0 as aom_enc_frame_flags_t;
                }
                cpi_data.cx_data = (*ctx).cx_data;
                cpi_data.cx_data_sz = (*ctx).cx_data_sz;
                if (*ctx).pending_cx_data_sz != 0 {
                    cpi_data.cx_data =
                        (cpi_data.cx_data).offset((*ctx).pending_cx_data_sz as isize);
                    cpi_data.cx_data_sz =
                        (cpi_data.cx_data_sz).wrapping_sub((*ctx).pending_cx_data_sz);
                    if cpi_data.cx_data_sz < ((*ctx).cx_data_sz).wrapping_div(2 as usize) {
                        aom_internal_error(
                            &raw mut (*ppi).error as *mut aom_internal_error_info,
                            AOM_CODEC_ERROR,
                            b"Compressed data buffer too small\0" as *const u8
                                as *const core::ffi::c_char,
                        );
                    }
                }
                let mut is_frame_visible: i32 = 0;
                let mut has_no_show_keyframe: i32 = 0;
                let mut num_workers: i32 = 0;
                if (*cpi).oxcf.pass as u32 == AOM_RC_FIRST_PASS as i32 as u32 {
                    (*ppi).p_mt_info.num_mod_workers[MOD_FP as i32 as usize] =
                        av1_fp_compute_num_enc_workers(cpi);
                    num_workers = (*ppi).p_mt_info.num_mod_workers[MOD_FP as i32 as usize];
                } else {
                    av1_compute_num_workers_for_mt(cpi);
                    num_workers = av1_get_max_num_workers(cpi);
                }
                if num_workers > 1 && (*ppi).p_mt_info.num_workers < num_workers {
                    if is_stat_consumption_stage(cpi) != 0 {
                        (*ppi).num_fp_contexts =
                            av1_compute_num_fp_contexts(ppi, &raw mut (*cpi).oxcf);
                    }
                    if (*ppi).p_mt_info.num_workers > 0 {
                        av1_terminate_workers(ppi);
                        free_thread_data(ppi);
                        aom_free((*ppi).p_mt_info.tile_thr_data as *mut core::ffi::c_void);
                        (*ppi).p_mt_info.tile_thr_data = 0 as *mut EncWorkerData;
                        aom_free((*ppi).p_mt_info.workers as *mut core::ffi::c_void);
                        (*ppi).p_mt_info.workers = 0 as *mut AVxWorker;
                        (*ppi).p_mt_info.num_workers = 0;
                        let mut j: i32 = 0;
                        while j < (*ppi).num_fp_contexts {
                            aom_free(
                                (*(*ppi).parallel_cpi[j as usize]).td.tctx
                                    as *mut core::ffi::c_void,
                            );
                            (*(*ppi).parallel_cpi[j as usize]).td.tctx = 0 as *mut FRAME_CONTEXT;
                            j += 1;
                        }
                    }
                    av1_create_workers(ppi, num_workers);
                    av1_init_tile_thread_data(
                        ppi,
                        ((*cpi).oxcf.pass as u32 == AOM_RC_FIRST_PASS as i32 as u32) as i32,
                    );
                }
                let num_enc_workers: i32 =
                    av1_get_num_mod_workers_for_alloc(&raw mut (*ppi).p_mt_info, MOD_ENC) as i32;
                if (*ppi).p_mt_info.prev_num_enc_workers < num_enc_workers
                    && num_enc_workers <= (*ppi).p_mt_info.num_workers
                {
                    free_thread_data(ppi);
                    let mut j_0: i32 = 0;
                    while j_0 < (*ppi).num_fp_contexts {
                        aom_free(
                            (*(*ppi).parallel_cpi[j_0 as usize]).td.tctx as *mut core::ffi::c_void,
                        );
                        (*(*ppi).parallel_cpi[j_0 as usize]).td.tctx = 0 as *mut FRAME_CONTEXT;
                        j_0 += 1;
                    }
                    av1_init_tile_thread_data(
                        ppi,
                        ((*cpi).oxcf.pass as u32 == AOM_RC_FIRST_PASS as i32 as u32) as i32,
                    );
                }
                let mut i_2: i32 = 0;
                while i_2 < (*ppi).num_fp_contexts {
                    av1_init_frame_mt(ppi, (*ppi).parallel_cpi[i_2 as usize]);
                    i_2 += 1;
                }
                if !cpi_lap.is_null() {
                    av1_init_frame_mt(ppi, cpi_lap);
                }
                if (*ppi).p_mt_info.num_workers > 1 {
                    let mut i_3: i32 = 0;
                    while i_3 < (*ppi).num_fp_contexts {
                        av1_init_mt_sync(
                            (*ppi).parallel_cpi[i_3 as usize],
                            ((*(*ppi).parallel_cpi[i_3 as usize]).oxcf.pass as u32
                                == AOM_RC_FIRST_PASS as i32 as u32)
                                as i32,
                        );
                        i_3 += 1;
                    }
                    if !cpi_lap.is_null() {
                        av1_init_mt_sync(cpi_lap, 1);
                    }
                }
                if !cpi_lap.is_null() && is_one_pass_rt_lag_params(cpi) == 0 {
                    if (*(*cpi_lap).ppi).b_freeze_internal_state != 0 {
                        av1_save_all_coding_context(cpi_lap);
                    }
                    let mut cpi_lap_data: AV1_COMP_DATA = {
                        let init = AV1_COMP_DATA {
                            cx_data: 0 as *mut u8,
                            cx_data_sz: 0,
                            frame_size: 0,
                            lib_flags: 0,
                            ts_frame_start: 0,
                            ts_frame_end: 0,
                            flush: 0,
                            timestamp_ratio: 0 as *const aom_rational64_t,
                            pop_lookahead: 0,
                        };
                        init
                    };
                    cpi_lap_data.flush = img.is_null() as i32;
                    cpi_lap_data.timestamp_ratio = &raw mut (*ctx).timestamp_ratio;
                    let status: i32 =
                        av1_get_compressed_data(cpi_lap, &raw mut cpi_lap_data) as i32;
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
                while cpi_data.cx_data_sz >= ((*ctx).cx_data_sz).wrapping_div(2 as usize)
                    && is_frame_visible == 0
                {
                    let simulate_parallel_frame: i32 = 0;
                    let mut status_0: i32 = -1;
                    (*cpi).do_frame_data_update = 1 != 0;
                    (*cpi).ref_idx_to_skip = INVALID_IDX;
                    (*cpi).ref_refresh_index = INVALID_IDX;
                    (*cpi).refresh_idx_available = 0 != 0;
                    if (*(*cpi).ppi).b_freeze_internal_state != 0 {
                        av1_save_all_coding_context(cpi);
                    }
                    if simulate_parallel_frame == 0 {
                        if (*cpi).gf_frame_index as i32 >= MAX_STATIC_GF_GROUP_LENGTH {
                            aom_internal_error(
                                &raw mut (*ppi).error as *mut aom_internal_error_info,
                                AOM_CODEC_ERROR,
                                b"cpi->gf_frame_index is out of range\0" as *const u8
                                    as *const core::ffi::c_char,
                            );
                        }
                        if (*ppi).gf_group.frame_parallel_level[(*cpi).gf_frame_index as usize] == 0
                        {
                            status_0 = av1_get_compressed_data(cpi, &raw mut cpi_data);
                        } else if (*ppi).gf_group.frame_parallel_level
                            [(*cpi).gf_frame_index as usize]
                            == 1
                        {
                            av1_compress_parallel_frames(ppi, &raw mut cpi_data);
                            status_0 = AOM_CODEC_OK as i32;
                        } else {
                            cpi = av1_get_parallel_frame_enc_data(ppi, &raw mut cpi_data);
                            status_0 = AOM_CODEC_OK as i32;
                        }
                    }
                    if status_0 == -1 {
                        break;
                    }
                    if status_0 != AOM_CODEC_OK as i32 {
                        aom_internal_error_copy(&raw mut (*ppi).error, (*cpi).common.error);
                    }
                    if (*ppi).num_fp_contexts > 0
                        && frame_is_intra_only(&raw mut (*cpi).common) != 0
                    {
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
                    if cfg!(debug_assertions) as i32 != 0
                        && !(!(cpi_data.cx_data).is_null() && cpi_data.cx_data_sz != 0 as usize)
                    {
                        crate::platform::ferrisma_assert_fail(
                            b"cpi_data.cx_data != NULL && cpi_data.cx_data_sz != 0\0" as *const u8
                                as *const core::ffi::c_char,
                            b"upstream/aom/av1/av1_cx_iface.c\0" as *const u8
                                as *const core::ffi::c_char,
                            3764 as u32,
                            (::core::mem::transmute::<[u8; 15], [core::ffi::c_char; 15]>(
                                *b"encoder_encode\0",
                            ))
                            .as_ptr(),
                        );
                    } else {
                    };
                    if cpi_data.frame_size > cpi_data.cx_data_sz {
                        aom_internal_error(
                            &raw mut (*ppi).error as *mut aom_internal_error_info,
                            AOM_CODEC_ERROR,
                            b"cpi_data.cx_data buffer overflow\0" as *const u8
                                as *const core::ffi::c_char,
                        );
                    }
                    let write_temporal_delimiter: i32 = ((*cpi).common.spatial_layer_id == 0
                        && (*ctx).pending_cx_data_sz == 0)
                        as i32;
                    if write_temporal_delimiter != 0 {
                        let mut obu_header_size: u32 = 1 as u32;
                        let obu_payload_size: u32 = 0 as u32;
                        let length_field_size: usize =
                            aom_uleb_size_in_bytes(obu_payload_size as u64) as usize;
                        let move_offset: usize =
                            (obu_header_size as usize).wrapping_add(length_field_size);
                        if cfg!(debug_assertions) as i32 != 0
                            && !((*ctx).cx_data_sz == cpi_data.cx_data_sz)
                        {
                            crate::platform::ferrisma_assert_fail(
                                b"ctx->cx_data_sz == cpi_data.cx_data_sz\0" as *const u8
                                    as *const core::ffi::c_char,
                                b"upstream/aom/av1/av1_cx_iface.c\0" as *const u8
                                    as *const core::ffi::c_char,
                                3779 as u32,
                                (::core::mem::transmute::<[u8; 15], [core::ffi::c_char; 15]>(
                                    *b"encoder_encode\0",
                                ))
                                .as_ptr(),
                            );
                        } else {
                        };
                        if move_offset > ((*ctx).cx_data_sz).wrapping_sub(cpi_data.frame_size) {
                            aom_internal_error(
                                &raw mut (*ppi).error as *mut aom_internal_error_info,
                                AOM_CODEC_ERROR,
                                b"ctx->cx_data buffer full\0" as *const u8
                                    as *const core::ffi::c_char,
                            );
                        }
                        memmove(
                            ((*ctx).cx_data).offset(move_offset as isize) as *mut core::ffi::c_void,
                            (*ctx).cx_data as *const core::ffi::c_void,
                            cpi_data.frame_size,
                        );
                        obu_header_size = av1_write_obu_header(
                            &raw mut (*ppi).level_params,
                            &raw mut (*cpi).frame_header_count,
                            OBU_TEMPORAL_DELIMITER,
                            (*ppi).seq_params.has_nonzero_operating_point_idc,
                            0 != 0,
                            0,
                            (*ctx).cx_data as *mut u8,
                        );
                        if obu_header_size != 1 as u32 {
                            aom_internal_error(
                                &raw mut (*ppi).error as *mut aom_internal_error_info,
                                AOM_CODEC_ERROR,
                                0 as *const core::ffi::c_char,
                            );
                        }
                        if av1_write_uleb_obu_size(
                            obu_payload_size as usize,
                            ((*ctx).cx_data).offset(obu_header_size as isize),
                            length_field_size,
                        ) != AOM_CODEC_OK as i32
                        {
                            aom_internal_error(
                                &raw mut (*ppi).error as *mut aom_internal_error_info,
                                AOM_CODEC_ERROR,
                                0 as *const core::ffi::c_char,
                            );
                        }
                        cpi_data.frame_size = (cpi_data.frame_size).wrapping_add(move_offset);
                    }
                    if (*ctx).oxcf.save_as_annexb {
                        if av1_convert_sect5obus_to_annexb(
                            cpi_data.cx_data as *mut u8,
                            cpi_data.cx_data_sz,
                            &raw mut cpi_data.frame_size,
                        ) != AOM_CODEC_OK as i32
                        {
                            aom_internal_error(
                                &raw mut (*ppi).error as *mut aom_internal_error_info,
                                AOM_CODEC_ERROR,
                                0 as *const core::ffi::c_char,
                            );
                        }
                        let length_field_size_0: usize =
                            aom_uleb_size_in_bytes(cpi_data.frame_size as u64) as usize;
                        if length_field_size_0
                            > (cpi_data.cx_data_sz).wrapping_sub(cpi_data.frame_size)
                        {
                            aom_internal_error(
                                &raw mut (*ppi).error as *mut aom_internal_error_info,
                                AOM_CODEC_ERROR,
                                b"cpi_data.cx_data buffer full\0" as *const u8
                                    as *const core::ffi::c_char,
                            );
                        }
                        memmove(
                            (cpi_data.cx_data).offset(length_field_size_0 as isize)
                                as *mut core::ffi::c_void,
                            cpi_data.cx_data as *const core::ffi::c_void,
                            cpi_data.frame_size,
                        );
                        if av1_write_uleb_obu_size(
                            cpi_data.frame_size,
                            cpi_data.cx_data as *mut u8,
                            length_field_size_0,
                        ) != AOM_CODEC_OK as i32
                        {
                            aom_internal_error(
                                &raw mut (*ppi).error as *mut aom_internal_error_info,
                                AOM_CODEC_ERROR,
                                0 as *const core::ffi::c_char,
                            );
                        }
                        cpi_data.frame_size =
                            (cpi_data.frame_size).wrapping_add(length_field_size_0);
                    }
                    (*ctx).pending_cx_data_sz =
                        ((*ctx).pending_cx_data_sz).wrapping_add(cpi_data.frame_size);
                    cpi_data.cx_data = (cpi_data.cx_data).offset(cpi_data.frame_size as isize);
                    cpi_data.cx_data_sz = (cpi_data.cx_data_sz).wrapping_sub(cpi_data.frame_size);
                    is_frame_visible = (*cpi).common.show_frame;
                    has_no_show_keyframe |= (is_frame_visible == 0
                        && (*cpi).common.current_frame.frame_type as i32 == KEY_FRAME as i32)
                        as i32;
                }
                if is_frame_visible != 0 {
                    let mut pkt: aom_codec_cx_pkt_t = aom_codec_cx_pkt {
                        kind: AOM_CODEC_CX_FRAME_PKT,
                        data: aom_codec_cx_pkt_data {
                            frame: aom_codec_cx_pkt_frame {
                                buf: 0 as *mut core::ffi::c_void,
                                sz: 0,
                                pts: 0,
                                duration: 0,
                                flags: 0,
                                partition_id: 0,
                                vis_frame_size: 0,
                            },
                        },
                    };
                    (*ppi).frames_left = if 0 > (*ppi).frames_left - 1 {
                        0
                    } else {
                        (*ppi).frames_left - 1
                    };
                    if (*ctx).oxcf.save_as_annexb {
                        let tu_size: usize = (*ctx).pending_cx_data_sz;
                        let length_field_size_1: usize =
                            aom_uleb_size_in_bytes(tu_size as u64) as usize;
                        if tu_size > (*ctx).cx_data_sz {
                            aom_internal_error(
                                &raw mut (*ppi).error as *mut aom_internal_error_info,
                                AOM_CODEC_ERROR,
                                b"ctx->cx_data buffer overflow\0" as *const u8
                                    as *const core::ffi::c_char,
                            );
                        }
                        if length_field_size_1 > ((*ctx).cx_data_sz).wrapping_sub(tu_size) {
                            aom_internal_error(
                                &raw mut (*ppi).error as *mut aom_internal_error_info,
                                AOM_CODEC_ERROR,
                                b"ctx->cx_data buffer full\0" as *const u8
                                    as *const core::ffi::c_char,
                            );
                        }
                        memmove(
                            ((*ctx).cx_data).offset(length_field_size_1 as isize)
                                as *mut core::ffi::c_void,
                            (*ctx).cx_data as *const core::ffi::c_void,
                            tu_size,
                        );
                        if av1_write_uleb_obu_size(
                            tu_size,
                            (*ctx).cx_data as *mut u8,
                            length_field_size_1,
                        ) != AOM_CODEC_OK as i32
                        {
                            aom_internal_error(
                                &raw mut (*ppi).error as *mut aom_internal_error_info,
                                AOM_CODEC_ERROR,
                                0 as *const core::ffi::c_char,
                            );
                        }
                        (*ctx).pending_cx_data_sz =
                            ((*ctx).pending_cx_data_sz).wrapping_add(length_field_size_1);
                    }
                    pkt.kind = AOM_CODEC_CX_FRAME_PKT;
                    pkt.data.frame.buf = (*ctx).cx_data as *mut core::ffi::c_void;
                    pkt.data.frame.sz = (*ctx).pending_cx_data_sz;
                    pkt.data.frame.partition_id = -1;
                    pkt.data.frame.vis_frame_size = cpi_data.frame_size;
                    pkt.data.frame.pts =
                        (ticks_to_timebase_units(cpi_data.timestamp_ratio, cpi_data.ts_frame_start)
                            + (*ctx).pts_offset as i64) as aom_codec_pts_t;
                    pkt.data.frame.flags = get_frame_pkt_flags(cpi, cpi_data.lib_flags);
                    if has_no_show_keyframe != 0 {
                        pkt.data.frame.flags = (pkt.data.frame.flags as u32
                            | AOM_FRAME_IS_DELAYED_RANDOM_ACCESS_POINT)
                            as aom_codec_frame_flags_t;
                    }
                    let duration64: i64 = ticks_to_timebase_units(
                        cpi_data.timestamp_ratio,
                        cpi_data.ts_frame_end - cpi_data.ts_frame_start,
                    ) as i64;
                    if duration64 > u32::MAX as i64 {
                        aom_internal_error(
                            &raw mut (*ppi).error as *mut aom_internal_error_info,
                            AOM_CODEC_ERROR,
                            0 as *const core::ffi::c_char,
                        );
                    }
                    pkt.data.frame.duration = duration64 as u32 as core::ffi::c_ulong;
                    aom_codec_pkt_list_add(&raw mut (*ctx).pkt_list.head, &raw mut pkt);
                    (*ctx).pending_cx_data_sz = 0 as usize;
                }
            }
            (*ppi).error.setjmp = 0;
            return res;
        }) {
            Some(value) => return value,
            None => {
                (*ppi).error.setjmp = 0;
                ::core::ptr::write_volatile(
                    &raw mut res as *mut aom_codec_err_t,
                    update_error_state(ctx, &raw mut (*ppi).error),
                );
                return res;
            }
        }
    }
}
unsafe extern "C-unwind" fn encoder_get_cxdata(
    ctx: *mut aom_codec_alg_priv_t,
    iter: *mut aom_codec_iter_t,
) -> *const aom_codec_cx_pkt_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    return aom_codec_pkt_list_get(&raw mut (*ctx).pkt_list.head, iter);
}
unsafe extern "C-unwind" fn ctrl_set_reference(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let frame: *mut av1_ref_frame_t = args.next_arg::<*mut av1_ref_frame_t>();
    if !frame.is_null() {
        let mut sd: YV12_BUFFER_CONFIG = yv12_buffer_config {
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
                    y_buffer: 0 as *mut u8,
                    u_buffer: 0 as *mut u8,
                    v_buffer: 0 as *mut u8,
                },
            },
            use_external_reference_buffers: 0,
            store_buf_adr: [0 as *mut u8; 3],
            y_pyramid: 0 as *mut image_pyramid,
            corners: 0 as *mut corner_list,
            buffer_alloc: 0 as *mut u8,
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
            metadata: 0 as *mut aom_metadata_array_t,
        };
        image2yuvconfig(&raw mut (*frame).img, &raw mut sd);
        av1_set_reference_enc(
            (*(*ctx).ppi).cpi as *mut AV1_COMP,
            (*frame).idx,
            &raw mut sd,
        );
        return AOM_CODEC_OK;
    } else {
        return AOM_CODEC_INVALID_PARAM;
    };
}
unsafe extern "C-unwind" fn ctrl_copy_reference(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    if (*(*(*ctx).ppi).cpi).oxcf.algo_cfg.skip_postproc_filtering {
        return AOM_CODEC_INCAPABLE;
    }
    let frame: *mut av1_ref_frame_t = args.next_arg::<*mut av1_ref_frame_t>();
    if !frame.is_null() {
        let mut sd: YV12_BUFFER_CONFIG = yv12_buffer_config {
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
                    y_buffer: 0 as *mut u8,
                    u_buffer: 0 as *mut u8,
                    v_buffer: 0 as *mut u8,
                },
            },
            use_external_reference_buffers: 0,
            store_buf_adr: [0 as *mut u8; 3],
            y_pyramid: 0 as *mut image_pyramid,
            corners: 0 as *mut corner_list,
            buffer_alloc: 0 as *mut u8,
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
            metadata: 0 as *mut aom_metadata_array_t,
        };
        image2yuvconfig(&raw mut (*frame).img, &raw mut sd);
        av1_copy_reference_enc(
            (*(*ctx).ppi).cpi as *mut AV1_COMP,
            (*frame).idx,
            &raw mut sd,
        );
        return AOM_CODEC_OK;
    } else {
        return AOM_CODEC_INVALID_PARAM;
    };
}
unsafe extern "C-unwind" fn ctrl_get_reference(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    if (*(*(*ctx).ppi).cpi).oxcf.algo_cfg.skip_postproc_filtering {
        return AOM_CODEC_INCAPABLE;
    }
    let frame: *mut av1_ref_frame_t = args.next_arg::<*mut av1_ref_frame_t>();
    if !frame.is_null() {
        let fb: *mut YV12_BUFFER_CONFIG =
            get_ref_frame(&raw mut (*(*(*ctx).ppi).cpi).common, (*frame).idx);
        if fb.is_null() {
            return AOM_CODEC_ERROR;
        }
        yuvconfig2image(
            &raw mut (*frame).img,
            fb,
            core::ptr::null_mut::<core::ffi::c_void>(),
        );
        return AOM_CODEC_OK;
    } else {
        return AOM_CODEC_INVALID_PARAM;
    };
}
unsafe extern "C-unwind" fn ctrl_get_new_frame_image(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let new_img: *mut aom_image_t = args.next_arg::<*mut aom_image_t>();
    if !new_img.is_null() {
        let mut new_frame: YV12_BUFFER_CONFIG = yv12_buffer_config {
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
                    y_buffer: 0 as *mut u8,
                    u_buffer: 0 as *mut u8,
                    v_buffer: 0 as *mut u8,
                },
            },
            use_external_reference_buffers: 0,
            store_buf_adr: [0 as *mut u8; 3],
            y_pyramid: 0 as *mut image_pyramid,
            corners: 0 as *mut corner_list,
            buffer_alloc: 0 as *mut u8,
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
            metadata: 0 as *mut aom_metadata_array_t,
        };
        if av1_get_last_show_frame((*(*ctx).ppi).cpi as *mut AV1_COMP, &raw mut new_frame) == 0 {
            yuvconfig2image(
                new_img,
                &raw mut new_frame,
                core::ptr::null_mut::<core::ffi::c_void>(),
            );
            return AOM_CODEC_OK;
        } else {
            return AOM_CODEC_ERROR;
        }
    } else {
        return AOM_CODEC_INVALID_PARAM;
    };
}
unsafe extern "C-unwind" fn ctrl_copy_new_frame_image(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let new_img: *mut aom_image_t = args.next_arg::<*mut aom_image_t>();
    if !new_img.is_null() {
        let mut new_frame: YV12_BUFFER_CONFIG = yv12_buffer_config {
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
                    y_buffer: 0 as *mut u8,
                    u_buffer: 0 as *mut u8,
                    v_buffer: 0 as *mut u8,
                },
            },
            use_external_reference_buffers: 0,
            store_buf_adr: [0 as *mut u8; 3],
            y_pyramid: 0 as *mut image_pyramid,
            corners: 0 as *mut corner_list,
            buffer_alloc: 0 as *mut u8,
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
            metadata: 0 as *mut aom_metadata_array_t,
        };
        if av1_get_last_show_frame((*(*ctx).ppi).cpi as *mut AV1_COMP, &raw mut new_frame) == 0 {
            let mut sd: YV12_BUFFER_CONFIG = yv12_buffer_config {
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
                        y_buffer: 0 as *mut u8,
                        u_buffer: 0 as *mut u8,
                        v_buffer: 0 as *mut u8,
                    },
                },
                use_external_reference_buffers: 0,
                store_buf_adr: [0 as *mut u8; 3],
                y_pyramid: 0 as *mut image_pyramid,
                corners: 0 as *mut corner_list,
                buffer_alloc: 0 as *mut u8,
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
                metadata: 0 as *mut aom_metadata_array_t,
            };
            image2yuvconfig(new_img, &raw mut sd);
            return av1_copy_new_frame_enc(
                &raw mut (*(*(*ctx).ppi).cpi).common,
                &raw mut new_frame,
                &raw mut sd,
            );
        } else {
            return AOM_CODEC_ERROR;
        }
    } else {
        return AOM_CODEC_INVALID_PARAM;
    };
}
unsafe extern "C-unwind" fn encoder_get_preview(
    ctx: *mut aom_codec_alg_priv_t,
) -> *mut aom_image_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut sd: YV12_BUFFER_CONFIG = yv12_buffer_config {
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
                y_buffer: 0 as *mut u8,
                u_buffer: 0 as *mut u8,
                v_buffer: 0 as *mut u8,
            },
        },
        use_external_reference_buffers: 0,
        store_buf_adr: [0 as *mut u8; 3],
        y_pyramid: 0 as *mut image_pyramid,
        corners: 0 as *mut corner_list,
        buffer_alloc: 0 as *mut u8,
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
        metadata: 0 as *mut aom_metadata_array_t,
    };
    if av1_get_preview_raw_frame((*(*ctx).ppi).cpi as *mut AV1_COMP, &raw mut sd) == 0 {
        yuvconfig2image(
            &raw mut (*ctx).preview_img,
            &raw mut sd,
            core::ptr::null_mut::<core::ffi::c_void>(),
        );
        return &raw mut (*ctx).preview_img;
    } else {
        return 0 as *mut aom_image_t;
    };
}
unsafe extern "C-unwind" fn ctrl_use_reference(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let reference_flag: i32 = args.next_arg::<i32>();
    av1_use_as_reference(
        &raw mut (*(*(*ctx).ppi).cpi).ext_flags.ref_frame_flags,
        reference_flag,
    );
    return AOM_CODEC_OK;
}
unsafe extern "C-unwind" fn ctrl_set_roi_map(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let data: *mut aom_roi_map_t = args.next_arg::<*mut aom_roi_map_t>();
    if !data.is_null() {
        let roi: *mut aom_roi_map_t = data;
        return av1_set_roi_map(
            (*(*ctx).ppi).cpi as *mut AV1_COMP,
            (*roi).roi_map,
            (*roi).rows,
            (*roi).cols,
            ((*roi).delta_q).as_mut_ptr(),
            ((*roi).delta_lf).as_mut_ptr(),
            ((*roi).skip).as_mut_ptr(),
            ((*roi).ref_frame).as_mut_ptr(),
        ) as aom_codec_err_t;
    }
    return AOM_CODEC_INVALID_PARAM;
}
unsafe extern "C-unwind" fn ctrl_set_active_map(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let map: *mut aom_active_map_t = args.next_arg::<*mut aom_active_map_t>();
    if !map.is_null() {
        if av1_set_active_map(
            (*(*ctx).ppi).cpi as *mut AV1_COMP,
            (*map).active_map,
            (*map).rows as i32,
            (*map).cols as i32,
        ) == 0
        {
            return AOM_CODEC_OK;
        } else {
            return AOM_CODEC_INVALID_PARAM;
        }
    } else {
        return AOM_CODEC_INVALID_PARAM;
    };
}
unsafe extern "C-unwind" fn ctrl_get_active_map(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let map: *mut aom_active_map_t = args.next_arg::<*mut aom_active_map_t>();
    if !map.is_null() {
        if av1_get_active_map(
            (*(*ctx).ppi).cpi as *mut AV1_COMP,
            (*map).active_map,
            (*map).rows as i32,
            (*map).cols as i32,
        ) == 0
        {
            return AOM_CODEC_OK;
        } else {
            return AOM_CODEC_INVALID_PARAM;
        }
    } else {
        return AOM_CODEC_INVALID_PARAM;
    };
}
unsafe extern "C-unwind" fn ctrl_set_scale_mode(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mode: *mut aom_scaling_mode_t = args.next_arg::<*mut aom_scaling_mode_t>();
    if !mode.is_null() {
        let oxcf: *mut AV1EncoderConfig = if (*(*ctx).ppi).seq_params_locked != 0 {
            &raw mut (*(*(*ctx).ppi).cpi).oxcf
        } else {
            &raw mut (*ctx).oxcf
        };
        let res: i32 = av1_set_internal_size(
            oxcf,
            &raw mut (*(*(*ctx).ppi).cpi).resize_pending_params,
            (*mode).h_scaling_mode,
            (*mode).v_scaling_mode,
        ) as i32;
        if res == 0 {
            if (*(*ctx).ppi).seq_params_locked != 0 {
                av1_check_fpmt_config((*ctx).ppi, &raw mut (*(*(*ctx).ppi).cpi).oxcf);
                return AOM_CODEC_OK;
            }
            return update_encoder_cfg(ctx);
        }
        return AOM_CODEC_INVALID_PARAM;
    } else {
        return AOM_CODEC_INVALID_PARAM;
    };
}
unsafe extern "C-unwind" fn ctrl_set_spatial_layer_id(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let spatial_layer_id: i32 = args.next_arg::<i32>();
    if spatial_layer_id < 0 || spatial_layer_id >= (*(*ctx).ppi).number_spatial_layers as i32 {
        return AOM_CODEC_INVALID_PARAM;
    }
    (*(*(*ctx).ppi).cpi).common.spatial_layer_id = spatial_layer_id;
    return AOM_CODEC_OK;
}
unsafe extern "C-unwind" fn ctrl_set_number_spatial_layers(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let number_spatial_layers: i32 = args.next_arg::<i32>();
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
    return AOM_CODEC_OK;
}
unsafe extern "C-unwind" fn ctrl_set_layer_id(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let data: *mut aom_svc_layer_id_t = args.next_arg::<*mut aom_svc_layer_id_t>();
    if (*data).spatial_layer_id < 0
        || (*data).temporal_layer_id < 0
        || (*data).spatial_layer_id >= (*(*ctx).ppi).number_spatial_layers as i32
        || (*data).temporal_layer_id >= (*(*ctx).ppi).number_temporal_layers as i32
        || (*data).spatial_layer_id >= (*(*(*ctx).ppi).cpi).svc.number_spatial_layers
        || (*data).temporal_layer_id >= (*(*(*ctx).ppi).cpi).svc.number_temporal_layers
    {
        return AOM_CODEC_INVALID_PARAM;
    }
    (*(*(*ctx).ppi).cpi).common.spatial_layer_id = (*data).spatial_layer_id;
    (*(*(*ctx).ppi).cpi).common.temporal_layer_id = (*data).temporal_layer_id;
    (*(*(*ctx).ppi).cpi).svc.spatial_layer_id = (*data).spatial_layer_id;
    (*(*(*ctx).ppi).cpi).svc.temporal_layer_id = (*data).temporal_layer_id;
    return AOM_CODEC_OK;
}
unsafe extern "C-unwind" fn disable_svc(ppi: *mut AV1_PRIMARY, cpi: *mut AV1_COMP) {
    (*cpi).svc.number_spatial_layers = 1;
    (*cpi).svc.number_temporal_layers = 1;
    (*ppi).number_spatial_layers = 1 as u32;
    (*ppi).number_temporal_layers = 1 as u32;
    (*ppi).use_svc = 0;
}
unsafe extern "C-unwind" fn ctrl_set_svc_params(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let ppi: *mut AV1_PRIMARY = (*ctx).ppi;
    let cpi: *mut AV1_COMP = (*ppi).cpi as *mut AV1_COMP;
    let params: *mut aom_svc_params_t = args.next_arg::<*mut aom_svc_params_t>();
    let mut target_bandwidth: i64 = 0 as i64;
    if (*params).number_spatial_layers <= 0
        || (*params).number_spatial_layers > MAX_NUM_SPATIAL_LAYERS
        || (*params).number_temporal_layers <= 0
        || (*params).number_temporal_layers > MAX_NUM_TEMPORAL_LAYERS
    {
        return AOM_CODEC_INVALID_PARAM;
    }
    (*ppi).number_spatial_layers = (*params).number_spatial_layers as u32;
    (*ppi).number_temporal_layers = (*params).number_temporal_layers as u32;
    (*cpi).svc.number_spatial_layers = (*params).number_spatial_layers;
    (*cpi).svc.number_temporal_layers = (*params).number_temporal_layers;
    if (*cpi).svc.prev_number_temporal_layers != 0
        && (*cpi).svc.prev_number_spatial_layers != 0
        && ((*cpi).svc.number_temporal_layers != (*cpi).svc.prev_number_temporal_layers
            || (*cpi).svc.number_spatial_layers != (*cpi).svc.prev_number_spatial_layers)
    {
        let seq_params: *mut SequenceHeader = &raw mut (*ppi).seq_params;
        (*seq_params).operating_points_cnt_minus_1 = ((*ppi).number_spatial_layers)
            .wrapping_mul((*ppi).number_temporal_layers)
            .wrapping_sub(1 as u32) as i32;
        (*ctx).next_frame_flags |= AOM_EFLAG_FORCE_KF as aom_enc_frame_flags_t;
        av1_set_svc_seq_params(ppi);
        av1_free_svc_cyclic_refresh(cpi as *mut AV1_COMP);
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
    if (*ppi).number_spatial_layers > 1 as u32 || (*ppi).number_temporal_layers > 1 as u32 {
        let mut sl: u32 = 0;
        let mut tl: u32 = 0;
        if (*cpi).oxcf.gf_cfg.lag_in_frames > 0 {
            return AOM_CODEC_INVALID_PARAM;
        }
        let num_layers: i32 =
            ((*ppi).number_spatial_layers).wrapping_mul((*ppi).number_temporal_layers) as i32;
        let mut layer: i32 = 0;
        while layer < num_layers {
            if (*params).max_quantizers[layer as usize] > 63
                || (*params).min_quantizers[layer as usize] < 0
                || (*params).min_quantizers[layer as usize]
                    > (*params).max_quantizers[layer as usize]
            {
                disable_svc(ppi, cpi);
                return AOM_CODEC_INVALID_PARAM;
            }
            layer += 1;
        }
        sl = 0 as u32;
        while sl < (*ppi).number_spatial_layers {
            if (*params).scaling_factor_den[sl as usize] < (*params).scaling_factor_num[sl as usize]
            {
                disable_svc(ppi, cpi);
                return AOM_CODEC_INVALID_PARAM;
            }
            sl = sl.wrapping_add(1);
        }
        if !av1_alloc_layer_context(cpi as *mut AV1_COMP, num_layers) {
            return AOM_CODEC_MEM_ERROR;
        }
        (*ppi).use_svc = 1;
        sl = 0 as u32;
        while sl < (*ppi).number_spatial_layers {
            tl = 0 as u32;
            while tl < (*ppi).number_temporal_layers {
                let layer_0: i32 = sl
                    .wrapping_mul((*ppi).number_temporal_layers)
                    .wrapping_add(tl) as i32;
                let lc: *mut LAYER_CONTEXT = &raw mut *((*cpi).svc.layer_context)
                    .offset(layer_0 as isize)
                    as *mut LAYER_CONTEXT;
                (*lc).max_q = (*params).max_quantizers[layer_0 as usize];
                (*lc).min_q = (*params).min_quantizers[layer_0 as usize];
                (*lc).scaling_factor_num = if 1 > (*params).scaling_factor_num[sl as usize] {
                    1
                } else {
                    (*params).scaling_factor_num[sl as usize]
                };
                (*lc).scaling_factor_den = if 1 > (*params).scaling_factor_den[sl as usize] {
                    1
                } else {
                    (*params).scaling_factor_den[sl as usize]
                };
                let layer_target_bitrate: i32 = (*params).layer_target_bitrate[layer_0 as usize];
                if layer_target_bitrate > i32::MAX / 1000 {
                    (*lc).layer_target_bitrate = i32::MAX as i64;
                } else {
                    (*lc).layer_target_bitrate = (1000 * layer_target_bitrate) as i64;
                }
                (*lc).framerate_factor = if 1 > (*params).framerate_factor[tl as usize] {
                    1
                } else {
                    (*params).framerate_factor[tl as usize]
                };
                if tl == ((*ppi).number_temporal_layers).wrapping_sub(1 as u32) {
                    ::core::ptr::write_volatile(
                        &raw mut target_bandwidth as *mut i64,
                        ::core::ptr::read_volatile::<i64>(&target_bandwidth as *const i64)
                            + (*lc).layer_target_bitrate,
                    );
                }
                tl = tl.wrapping_add(1);
            }
            sl = sl.wrapping_add(1);
        }
        if (*ppi).seq_params_locked != 0 {
            let oxcf: *mut AV1EncoderConfig = &raw mut (*cpi).oxcf;
            (*oxcf).rc_cfg.target_bandwidth = target_bandwidth;
            (*ctx).oxcf.rc_cfg.target_bandwidth = (*oxcf).rc_cfg.target_bandwidth;
            set_primary_rc_buffer_sizes(oxcf, ppi);
            let enable_setjmp_error: *mut aom_internal_error_info = (*cpi).common.error;
            loop {
                match crate::jump::scope((((*enable_setjmp_error).jmp).as_mut_ptr()).cast(), || {
                    (*enable_setjmp_error).setjmp = 1;
                    av1_update_layer_context_change_config(cpi as *mut AV1_COMP, target_bandwidth);
                    let enable_setjmp_error_0: *mut aom_internal_error_info = (*cpi).common.error;
                    (*enable_setjmp_error_0).setjmp = 0;
                    check_reset_rc_flag(cpi);
                }) {
                    Some(()) => break,
                    None => {
                        (*enable_setjmp_error).setjmp = 0;
                        (*ctx).base.err_detail = if (*enable_setjmp_error).has_detail != 0 {
                            ((*enable_setjmp_error).detail).as_mut_ptr()
                        } else {
                            0 as *mut core::ffi::c_char
                        };
                        return (*enable_setjmp_error).error_code;
                    }
                }
            }
        } else {
            (*cpi).oxcf.rc_cfg.target_bandwidth = target_bandwidth;
            (*ctx).oxcf.rc_cfg.target_bandwidth = (*cpi).oxcf.rc_cfg.target_bandwidth;
            let seq_params_0: *mut SequenceHeader = &raw mut (*ppi).seq_params;
            (*seq_params_0).operating_points_cnt_minus_1 = ((*ppi).number_spatial_layers)
                .wrapping_mul((*ppi).number_temporal_layers)
                .wrapping_sub(1 as u32)
                as i32;
            let enable_setjmp_error_1: *mut aom_internal_error_info = (*cpi).common.error;
            loop {
                match crate::jump::scope(
                    (((*enable_setjmp_error_1).jmp).as_mut_ptr()).cast(),
                    || {
                        (*enable_setjmp_error_1).setjmp = 1;
                        av1_init_layer_context(cpi as *mut AV1_COMP);
                        let enable_setjmp_error_2: *mut aom_internal_error_info =
                            (*cpi).common.error;
                        (*enable_setjmp_error_2).setjmp = 0;
                        return update_encoder_cfg(ctx);
                    },
                ) {
                    Some(value) => return value,
                    None => {
                        (*enable_setjmp_error_1).setjmp = 0;
                        (*ctx).base.err_detail = if (*enable_setjmp_error_1).has_detail != 0 {
                            ((*enable_setjmp_error_1).detail).as_mut_ptr()
                        } else {
                            0 as *mut core::ffi::c_char
                        };
                        return (*enable_setjmp_error_1).error_code;
                    }
                }
            }
        }
    } else if (*ppi).seq_params_locked == 0 {
        return update_encoder_cfg(ctx);
    }
    av1_check_fpmt_config((*ctx).ppi, &raw mut (*(*(*ctx).ppi).cpi).oxcf);
    return AOM_CODEC_OK;
}
unsafe extern "C-unwind" fn ctrl_set_svc_ref_frame_config(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let cpi: *mut AV1_COMP = (*(*ctx).ppi).cpi as *mut AV1_COMP;
    let data: *mut aom_svc_ref_frame_config_t = args.next_arg::<*mut aom_svc_ref_frame_config_t>();
    (*(*cpi).ppi).rtc_ref.set_ref_frame_config = 1;
    let mut i: u32 = 0 as u32;
    while i < INTER_REFS_PER_FRAME as i32 as u32 {
        if (*data).reference[i as usize] != 0 && (*data).reference[i as usize] != 1 {
            return AOM_CODEC_INVALID_PARAM;
        }
        if (*data).ref_idx[i as usize] > 7 || (*data).ref_idx[i as usize] < 0 {
            return AOM_CODEC_INVALID_PARAM;
        }
        (*(*cpi).ppi).rtc_ref.reference[i as usize] = (*data).reference[i as usize];
        (*(*cpi).ppi).rtc_ref.ref_idx[i as usize] = (*data).ref_idx[i as usize];
        i = i.wrapping_add(1);
    }
    let mut i_0: u32 = 0 as u32;
    while i_0 < REF_FRAMES as i32 as u32 {
        if (*data).refresh[i_0 as usize] != 0 && (*data).refresh[i_0 as usize] != 1 {
            return AOM_CODEC_INVALID_PARAM;
        }
        (*(*cpi).ppi).rtc_ref.refresh[i_0 as usize] = (*data).refresh[i_0 as usize];
        i_0 = i_0.wrapping_add(1);
    }
    (*cpi).svc.use_flexible_mode = 1;
    (*cpi).svc.ksvc_fixed_mode = 0;
    return AOM_CODEC_OK;
}
unsafe extern "C-unwind" fn ctrl_set_svc_ref_frame_comp_pred(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let cpi: *mut AV1_COMP = (*(*ctx).ppi).cpi as *mut AV1_COMP;
    let data: *mut aom_svc_ref_frame_comp_pred_t =
        args.next_arg::<*mut aom_svc_ref_frame_comp_pred_t>();
    (*(*cpi).ppi).rtc_ref.ref_frame_comp[0] = (*data).use_comp_pred[0];
    (*(*cpi).ppi).rtc_ref.ref_frame_comp[1] = (*data).use_comp_pred[1];
    (*(*cpi).ppi).rtc_ref.ref_frame_comp[2] = (*data).use_comp_pred[2];
    return AOM_CODEC_OK;
}
unsafe extern "C-unwind" fn ctrl_set_tune_content(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    extra_cfg.content = args.next_arg::<i32>() as aom_tune_content;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_cdf_update_mode(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    extra_cfg.cdf_update_mode = args.next_arg::<u32>() as u32;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_color_primaries(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    extra_cfg.color_primaries = args.next_arg::<i32>() as aom_color_primaries_t;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_transfer_characteristics(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    extra_cfg.transfer_characteristics = args.next_arg::<i32>() as aom_transfer_characteristics_t;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_matrix_coefficients(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    extra_cfg.matrix_coefficients = args.next_arg::<i32>() as aom_matrix_coefficients_t;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_chroma_sample_position(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    extra_cfg.chroma_sample_position = args.next_arg::<i32>() as aom_chroma_sample_position_t;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_color_range(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    extra_cfg.color_range = args.next_arg::<i32>() as i32;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_render_size(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    let render_size: *mut i32 = args.next_arg::<*mut i32>();
    extra_cfg.render_width = *render_size.offset(0);
    extra_cfg.render_height = *render_size.offset(1);
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_superblock_size(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    extra_cfg.superblock_size = args.next_arg::<u32>() as aom_superblock_size_t;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_chroma_subsampling_x(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    extra_cfg.chroma_subsampling_x = args.next_arg::<u32>() as u32;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_chroma_subsampling_y(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    extra_cfg.chroma_subsampling_y = args.next_arg::<u32>() as u32;
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_set_external_rate_control(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let funcs: aom_rc_funcs_t = *args.next_arg::<*mut aom_rc_funcs_t>();
    let cpi: *mut AV1_COMP = (*(*ctx).ppi).cpi as *mut AV1_COMP;
    let ext_ratectrl: *mut AOM_EXT_RATECTRL = &raw mut (*cpi).ext_ratectrl;
    let oxcf: *const AV1EncoderConfig = &raw mut (*cpi).oxcf;
    if (*oxcf).pass as u32 == AOM_RC_SECOND_PASS as i32 as u32 {
        let frame_info: *const FRAME_INFO = &raw mut (*cpi).frame_info;
        let mut ratectrl_config: aom_rc_config_t = aom_rc_config {
            frame_width: 0,
            frame_height: 0,
            show_frame_count: 0,
            max_gf_interval: 0,
            min_gf_interval: 0,
            target_bitrate_kbps: 0,
            frame_rate_num: 0,
            frame_rate_den: 0,
            rc_mode: AOM_RC_QMODE,
            overshoot_percent: 0,
            undershoot_percent: 0,
            min_base_q_index: 0,
            max_base_q_index: 0,
            base_qp: 0,
            superblock_size: 0,
        };
        let mut codec_status: aom_codec_err_t = AOM_CODEC_OK;
        memset(
            &raw mut ratectrl_config as *mut aom_rc_config_t as *mut core::ffi::c_void,
            0,
            ::core::mem::size_of::<aom_rc_config_t>() as usize,
        );
        ratectrl_config.frame_width = (*frame_info).frame_width;
        ratectrl_config.frame_height = (*frame_info).frame_height;
        ratectrl_config.show_frame_count = (*(*cpi).ppi).twopass.firstpass_info.stats_count;
        ratectrl_config.max_gf_interval = (*ctx).extra_cfg.max_gf_interval as i32;
        ratectrl_config.min_gf_interval = (*ctx).extra_cfg.min_gf_interval as i32;
        ratectrl_config.target_bitrate_kbps =
            ((*oxcf).rc_cfg.target_bandwidth / 1000 as i64) as i32;
        ratectrl_config.frame_rate_num = (*ctx).cfg.g_timebase.den;
        ratectrl_config.frame_rate_den = (*ctx).cfg.g_timebase.num;
        ratectrl_config.overshoot_percent = (*oxcf).rc_cfg.over_shoot_pct;
        ratectrl_config.undershoot_percent = (*oxcf).rc_cfg.under_shoot_pct;
        ratectrl_config.min_base_q_index = (*oxcf).rc_cfg.best_allowed_q;
        ratectrl_config.max_base_q_index = (*oxcf).rc_cfg.worst_allowed_q;
        ratectrl_config.base_qp = (*ctx).extra_cfg.cq_level as i32;
        let sb_size: BLOCK_SIZE = av1_select_sb_size(
            oxcf,
            (*frame_info).frame_width,
            (*frame_info).frame_height,
            (*(*cpi).ppi).number_spatial_layers as i32,
        ) as BLOCK_SIZE;
        ratectrl_config.superblock_size = if sb_size as i32 == BLOCK_128X128 as i32 {
            128
        } else {
            64
        };
        if (*ctx).cfg.rc_end_usage as u32 == AOM_VBR as i32 as u32 {
            ratectrl_config.rc_mode = AOM_RC_VBR;
        } else if (*ctx).cfg.rc_end_usage as u32 == AOM_Q as i32 as u32 {
            ratectrl_config.rc_mode = AOM_RC_QMODE;
        } else if (*ctx).cfg.rc_end_usage as u32 == AOM_CQ as i32 as u32 {
            ratectrl_config.rc_mode = AOM_RC_CQ;
        }
        codec_status = av1_extrc_create(funcs, ratectrl_config, ext_ratectrl);
        if codec_status as u32 != AOM_CODEC_OK as i32 as u32 {
            return codec_status;
        }
    }
    return AOM_CODEC_OK;
}
unsafe extern "C-unwind" fn encoder_set_option(
    ctx: *mut aom_codec_alg_priv_t,
    name: *const core::ffi::c_char,
    value: *const core::ffi::c_char,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    if ctx.is_null() || name.is_null() || value.is_null() {
        return AOM_CODEC_INVALID_PARAM;
    }
    let mut extra_cfg: av1_extracfg = (*ctx).extra_cfg;
    let mut argv: [*mut core::ffi::c_char; 2] = [
        0 as *mut core::ffi::c_char,
        b"\0" as *const u8 as *const core::ffi::c_char as *mut core::ffi::c_char,
    ];
    let len: usize = (strlen(name))
        .wrapping_add(strlen(value))
        .wrapping_add(4 as usize);
    let err_string: *mut core::ffi::c_char = ((*(*ctx).ppi).error.detail).as_mut_ptr();
    argv[0] = aom_malloc(len.wrapping_mul(::core::mem::size_of::<core::ffi::c_char>() as usize))
        as *mut core::ffi::c_char;
    if (argv[0]).is_null() {
        return AOM_CODEC_MEM_ERROR;
    }
    snprintf(
        argv[0],
        len,
        b"--%s=%s\0" as *const u8 as *const core::ffi::c_char,
        name,
        value,
    );
    let mut arg: arg = arg {
        argv: 0 as *mut *mut core::ffi::c_char,
        name: 0 as *const core::ffi::c_char,
        val: 0 as *const core::ffi::c_char,
        argv_step: 0,
        def: 0 as *const arg_def,
    };
    let mut err: aom_codec_err_t = AOM_CODEC_OK;
    let mut match_0: i32 = 1;
    if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.enable_keyframe_filtering,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        extra_cfg.enable_keyframe_filtering = arg_parse_uint_helper(&raw mut arg, err_string);
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.min_gf_interval,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        extra_cfg.min_gf_interval = arg_parse_uint_helper(&raw mut arg, err_string);
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.max_gf_interval,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        extra_cfg.max_gf_interval = arg_parse_uint_helper(&raw mut arg, err_string);
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.gf_min_pyr_height,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        extra_cfg.gf_min_pyr_height = arg_parse_uint_helper(&raw mut arg, err_string);
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.gf_max_pyr_height,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        extra_cfg.gf_max_pyr_height = arg_parse_uint_helper(&raw mut arg, err_string);
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.cpu_used_av1,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        extra_cfg.cpu_used = arg_parse_uint_helper(&raw mut arg, err_string) as i32;
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.auto_altref,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        extra_cfg.enable_auto_alt_ref = arg_parse_uint_helper(&raw mut arg, err_string);
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.noise_sens,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        extra_cfg.noise_sensitivity = arg_parse_uint_helper(&raw mut arg, err_string);
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.sharpness,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        extra_cfg.sharpness = arg_parse_uint_helper(&raw mut arg, err_string);
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.enable_adaptive_sharpness,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        extra_cfg.enable_adaptive_sharpness = arg_parse_int_helper(&raw mut arg, err_string) as u32;
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.static_thresh,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        extra_cfg.static_thresh = arg_parse_uint_helper(&raw mut arg, err_string);
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.rowmtarg,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        extra_cfg.row_mt = arg_parse_uint_helper(&raw mut arg, err_string);
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.fpmtarg,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        extra_cfg.fp_mt = arg_parse_uint_helper(&raw mut arg, err_string);
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.tile_cols,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        extra_cfg.tile_columns = arg_parse_uint_helper(&raw mut arg, err_string);
        if extra_cfg.auto_tiles != 0 {
            snprintf(
                err_string,
                ARG_ERR_MSG_MAX_LEN as usize,
                b"Cannot set tile-cols because auto-tiles is already set.\0" as *const u8
                    as *const core::ffi::c_char,
            );
            err = AOM_CODEC_INVALID_PARAM;
        }
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.tile_rows,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        extra_cfg.tile_rows = arg_parse_uint_helper(&raw mut arg, err_string);
        if extra_cfg.auto_tiles != 0 {
            snprintf(
                err_string,
                ARG_ERR_MSG_MAX_LEN as usize,
                b"Cannot set tile-rows because auto-tiles is already set.\0" as *const u8
                    as *const core::ffi::c_char,
            );
            err = AOM_CODEC_INVALID_PARAM;
        }
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.auto_tiles,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        extra_cfg.auto_tiles = arg_parse_uint_helper(&raw mut arg, err_string);
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.enable_tpl_model,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        extra_cfg.enable_tpl_model = arg_parse_uint_helper(&raw mut arg, err_string);
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.arnr_maxframes,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        extra_cfg.arnr_max_frames = arg_parse_uint_helper(&raw mut arg, err_string);
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.arnr_strength,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        extra_cfg.arnr_strength = arg_parse_uint_helper(&raw mut arg, err_string);
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.tune_metric,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        extra_cfg.tuning = arg_parse_enum_helper(&raw mut arg, err_string) as aom_tune_metric;
        err = handle_tuning(&raw mut extra_cfg);
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.partition_info_path,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        err = allocate_and_set_string(
            value,
            default_extra_cfg.partition_info_path,
            &raw mut extra_cfg.partition_info_path,
            err_string,
        );
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.enable_rate_guide_deltaq,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        extra_cfg.enable_rate_guide_deltaq = arg_parse_uint_helper(&raw mut arg, err_string);
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.rate_distribution_info,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        err = allocate_and_set_string(
            value,
            default_extra_cfg.rate_distribution_info,
            &raw mut extra_cfg.rate_distribution_info,
            err_string,
        );
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.dist_metric,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        extra_cfg.dist_metric = arg_parse_enum_helper(&raw mut arg, err_string) as aom_dist_metric;
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.cq_level,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        extra_cfg.cq_level = arg_parse_uint_helper(&raw mut arg, err_string);
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.max_intra_rate_pct,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        extra_cfg.rc_max_intra_bitrate_pct = arg_parse_uint_helper(&raw mut arg, err_string);
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.max_inter_rate_pct,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        extra_cfg.rc_max_inter_bitrate_pct = arg_parse_uint_helper(&raw mut arg, err_string);
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.gf_cbr_boost_pct,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        extra_cfg.gf_cbr_boost_pct = arg_parse_uint_helper(&raw mut arg, err_string);
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.lossless,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        extra_cfg.lossless = arg_parse_uint_helper(&raw mut arg, err_string);
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.enable_cdef,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        extra_cfg.enable_cdef = arg_parse_uint_helper(&raw mut arg, err_string);
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.enable_restoration,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        extra_cfg.enable_restoration = arg_parse_uint_helper(&raw mut arg, err_string);
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.force_video_mode,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        extra_cfg.force_video_mode = arg_parse_uint_helper(&raw mut arg, err_string);
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.enable_obmc,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        extra_cfg.enable_obmc = arg_parse_uint_helper(&raw mut arg, err_string);
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.disable_trellis_quant,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        extra_cfg.disable_trellis_quant = arg_parse_uint_helper(&raw mut arg, err_string);
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.enable_qm,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        extra_cfg.enable_qm = arg_parse_uint_helper(&raw mut arg, err_string);
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.qm_max,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        extra_cfg.qm_max = arg_parse_uint_helper(&raw mut arg, err_string);
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.qm_min,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        extra_cfg.qm_min = arg_parse_uint_helper(&raw mut arg, err_string);
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.num_tg,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        extra_cfg.num_tg = arg_parse_uint_helper(&raw mut arg, err_string);
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.mtu_size,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        extra_cfg.mtu_size = arg_parse_uint_helper(&raw mut arg, err_string);
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.timing_info,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        extra_cfg.timing_info_type =
            arg_parse_enum_helper(&raw mut arg, err_string) as aom_timing_info_type_t;
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.frame_parallel_decoding,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        extra_cfg.frame_parallel_decoding_mode = arg_parse_uint_helper(&raw mut arg, err_string);
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.enable_dual_filter,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        extra_cfg.enable_dual_filter = arg_parse_uint_helper(&raw mut arg, err_string) as i32;
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.enable_chroma_deltaq,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        extra_cfg.enable_chroma_deltaq = arg_parse_uint_helper(&raw mut arg, err_string);
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.aq_mode,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        extra_cfg.aq_mode = arg_parse_uint_helper(&raw mut arg, err_string) as AQ_MODE;
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.deltaq_mode,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        extra_cfg.deltaq_mode = arg_parse_uint_helper(&raw mut arg, err_string) as DELTAQ_MODE;
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.deltaq_strength,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        extra_cfg.deltaq_strength = arg_parse_uint_helper(&raw mut arg, err_string);
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.deltalf_mode,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        extra_cfg.deltalf_mode = arg_parse_uint_helper(&raw mut arg, err_string) as i32;
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.frame_periodic_boost,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        extra_cfg.frame_periodic_boost = arg_parse_uint_helper(&raw mut arg, err_string);
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.tune_content,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        extra_cfg.content = arg_parse_enum_helper(&raw mut arg, err_string) as aom_tune_content;
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.input_color_primaries,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        extra_cfg.color_primaries =
            arg_parse_enum_helper(&raw mut arg, err_string) as aom_color_primaries_t;
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.input_transfer_characteristics,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        extra_cfg.transfer_characteristics =
            arg_parse_enum_helper(&raw mut arg, err_string) as aom_transfer_characteristics_t;
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.input_matrix_coefficients,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        extra_cfg.matrix_coefficients =
            arg_parse_enum_helper(&raw mut arg, err_string) as aom_matrix_coefficients_t;
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.input_chroma_sample_position,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        extra_cfg.chroma_sample_position =
            arg_parse_enum_helper(&raw mut arg, err_string) as aom_chroma_sample_position_t;
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.superblock_size,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        extra_cfg.superblock_size =
            arg_parse_enum_helper(&raw mut arg, err_string) as aom_superblock_size_t;
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.error_resilient_mode,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        extra_cfg.error_resilient_mode = arg_parse_int_helper(&raw mut arg, err_string);
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.sframe_mode,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        extra_cfg.s_frame_mode = arg_parse_int_helper(&raw mut arg, err_string);
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.film_grain_test,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        extra_cfg.film_grain_test_vector = arg_parse_int_helper(&raw mut arg, err_string);
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.film_grain_table,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        if value.is_null() {
            extra_cfg.film_grain_table_filename = value;
        } else {
            err = allocate_and_set_string(
                value,
                default_extra_cfg.film_grain_table_filename,
                &raw mut extra_cfg.film_grain_table_filename,
                err_string,
            );
        }
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.cdf_update_mode,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        extra_cfg.cdf_update_mode = arg_parse_int_helper(&raw mut arg, err_string) as u32;
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.enable_rect_partitions,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        extra_cfg.enable_rect_partitions = arg_parse_int_helper(&raw mut arg, err_string);
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.enable_ab_partitions,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        extra_cfg.enable_ab_partitions = arg_parse_int_helper(&raw mut arg, err_string);
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.enable_1to4_partitions,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        extra_cfg.enable_1to4_partitions = arg_parse_int_helper(&raw mut arg, err_string);
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.min_partition_size,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        extra_cfg.min_partition_size = arg_parse_int_helper(&raw mut arg, err_string);
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.max_partition_size,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        extra_cfg.max_partition_size = arg_parse_int_helper(&raw mut arg, err_string);
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.enable_intra_edge_filter,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        extra_cfg.enable_intra_edge_filter = arg_parse_uint_helper(&raw mut arg, err_string) as i32;
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.enable_order_hint,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        extra_cfg.enable_order_hint = arg_parse_int_helper(&raw mut arg, err_string);
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.enable_tx64,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        extra_cfg.enable_tx64 = arg_parse_int_helper(&raw mut arg, err_string);
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.enable_flip_idtx,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        extra_cfg.enable_flip_idtx = arg_parse_int_helper(&raw mut arg, err_string);
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.enable_rect_tx,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        extra_cfg.enable_rect_tx = arg_parse_int_helper(&raw mut arg, err_string);
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.enable_dist_wtd_comp,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        extra_cfg.enable_dist_wtd_comp = arg_parse_int_helper(&raw mut arg, err_string);
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.max_reference_frames,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        extra_cfg.max_reference_frames = arg_parse_int_helper(&raw mut arg, err_string);
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.reduced_reference_set,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        extra_cfg.enable_reduced_reference_set = arg_parse_int_helper(&raw mut arg, err_string);
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.enable_ref_frame_mvs,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        extra_cfg.enable_ref_frame_mvs = arg_parse_int_helper(&raw mut arg, err_string);
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.enable_masked_comp,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        extra_cfg.enable_masked_comp = arg_parse_int_helper(&raw mut arg, err_string);
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.enable_onesided_comp,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        extra_cfg.enable_onesided_comp = arg_parse_int_helper(&raw mut arg, err_string);
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.enable_interintra_comp,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        extra_cfg.enable_interintra_comp = arg_parse_int_helper(&raw mut arg, err_string);
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.enable_smooth_interintra,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        extra_cfg.enable_smooth_interintra = arg_parse_int_helper(&raw mut arg, err_string);
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.enable_diff_wtd_comp,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        extra_cfg.enable_diff_wtd_comp = arg_parse_int_helper(&raw mut arg, err_string);
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.enable_interinter_wedge,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        extra_cfg.enable_interinter_wedge = arg_parse_int_helper(&raw mut arg, err_string);
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.enable_interintra_wedge,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        extra_cfg.enable_interintra_wedge = arg_parse_int_helper(&raw mut arg, err_string);
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.enable_global_motion,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        extra_cfg.enable_global_motion = arg_parse_int_helper(&raw mut arg, err_string);
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.enable_warped_motion,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        extra_cfg.enable_warped_motion = arg_parse_int_helper(&raw mut arg, err_string);
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.enable_filter_intra,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        extra_cfg.enable_filter_intra = arg_parse_int_helper(&raw mut arg, err_string);
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.enable_smooth_intra,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        extra_cfg.enable_smooth_intra = arg_parse_int_helper(&raw mut arg, err_string);
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.enable_paeth_intra,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        extra_cfg.enable_paeth_intra = arg_parse_int_helper(&raw mut arg, err_string);
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.enable_cfl_intra,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        extra_cfg.enable_cfl_intra = arg_parse_int_helper(&raw mut arg, err_string);
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.enable_directional_intra,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        extra_cfg.enable_directional_intra = arg_parse_int_helper(&raw mut arg, err_string);
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.enable_diagonal_intra,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        extra_cfg.enable_diagonal_intra = arg_parse_int_helper(&raw mut arg, err_string);
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.enable_overlay,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        extra_cfg.enable_overlay = arg_parse_int_helper(&raw mut arg, err_string);
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.enable_palette,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        extra_cfg.enable_palette = arg_parse_int_helper(&raw mut arg, err_string);
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.enable_intrabc,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        extra_cfg.enable_intrabc = arg_parse_int_helper(&raw mut arg, err_string);
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.enable_angle_delta,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        extra_cfg.enable_angle_delta = arg_parse_int_helper(&raw mut arg, err_string);
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.enable_low_complexity_decode,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        extra_cfg.enable_low_complexity_decode =
            arg_parse_int_helper(&raw mut arg, err_string) as u32;
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.reduced_tx_type_set,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        extra_cfg.reduced_tx_type_set = arg_parse_int_helper(&raw mut arg, err_string);
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.use_intra_dct_only,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        extra_cfg.use_intra_dct_only = arg_parse_int_helper(&raw mut arg, err_string);
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.use_inter_dct_only,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        extra_cfg.use_inter_dct_only = arg_parse_int_helper(&raw mut arg, err_string);
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.use_intra_default_tx_only,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        extra_cfg.use_intra_default_tx_only = arg_parse_int_helper(&raw mut arg, err_string);
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.quant_b_adapt,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        extra_cfg.quant_b_adapt = arg_parse_int_helper(&raw mut arg, err_string);
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.vbr_corpus_complexity_lap,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        extra_cfg.vbr_corpus_complexity_lap = arg_parse_uint_helper(&raw mut arg, err_string);
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.set_tier_mask,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        extra_cfg.tier_mask = arg_parse_uint_helper(&raw mut arg, err_string);
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.set_min_cr,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        extra_cfg.min_cr = arg_parse_uint_helper(&raw mut arg, err_string);
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.coeff_cost_upd_freq,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        extra_cfg.coeff_cost_upd_freq =
            arg_parse_uint_helper(&raw mut arg, err_string) as COST_UPDATE_TYPE;
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.mode_cost_upd_freq,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        extra_cfg.mode_cost_upd_freq =
            arg_parse_uint_helper(&raw mut arg, err_string) as COST_UPDATE_TYPE;
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.mv_cost_upd_freq,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        extra_cfg.mv_cost_upd_freq =
            arg_parse_uint_helper(&raw mut arg, err_string) as COST_UPDATE_TYPE;
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.dv_cost_upd_freq,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        extra_cfg.dv_cost_upd_freq =
            arg_parse_uint_helper(&raw mut arg, err_string) as COST_UPDATE_TYPE;
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.denoise_noise_level,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        extra_cfg.noise_level = arg_parse_int_helper(&raw mut arg, err_string) as f32 / 10.0f32;
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.denoise_block_size,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        extra_cfg.noise_block_size = arg_parse_uint_helper(&raw mut arg, err_string) as i32;
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.enable_dnl_denoising,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        extra_cfg.enable_dnl_denoising = arg_parse_uint_helper(&raw mut arg, err_string) as i32;
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.target_seq_level_idx,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        let val: i32 = arg_parse_int_helper(&raw mut arg, err_string) as i32;
        let level: i32 = val % 100;
        let operating_point_idx: i32 = val / 100;
        if operating_point_idx < 0 || operating_point_idx >= MAX_NUM_OPERATING_POINTS {
            snprintf(
                err_string,
                ARG_ERR_MSG_MAX_LEN as usize,
                b"Invalid operating point index: %d\0" as *const u8 as *const core::ffi::c_char,
                operating_point_idx,
            );
            err = AOM_CODEC_INVALID_PARAM;
        } else {
            extra_cfg.target_seq_level_idx[operating_point_idx as usize] = level as AV1_LEVEL;
        }
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.input_chroma_subsampling_x,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        extra_cfg.chroma_subsampling_x = arg_parse_uint_helper(&raw mut arg, err_string);
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.input_chroma_subsampling_y,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        extra_cfg.chroma_subsampling_y = arg_parse_uint_helper(&raw mut arg, err_string);
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.passes,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        extra_cfg.passes = arg_parse_int_helper(&raw mut arg, err_string);
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.fwd_kf_dist,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        extra_cfg.fwd_kf_dist = arg_parse_int_helper(&raw mut arg, err_string);
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.two_pass_output,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        err = allocate_and_set_string(
            value,
            default_extra_cfg.two_pass_output,
            &raw mut extra_cfg.two_pass_output,
            err_string,
        );
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.second_pass_log,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        err = allocate_and_set_string(
            value,
            default_extra_cfg.second_pass_log,
            &raw mut extra_cfg.second_pass_log,
            err_string,
        );
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.loopfilter_control,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        extra_cfg.loopfilter_control =
            arg_parse_int_helper(&raw mut arg, err_string) as LOOPFILTER_CONTROL;
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.auto_intra_tools_off,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        extra_cfg.auto_intra_tools_off = arg_parse_uint_helper(&raw mut arg, err_string) as i32;
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.strict_level_conformance,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        extra_cfg.strict_level_conformance = arg_parse_int_helper(&raw mut arg, err_string);
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.sb_qp_sweep,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        extra_cfg.sb_qp_sweep = arg_parse_int_helper(&raw mut arg, err_string);
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.kf_max_pyr_height,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        extra_cfg.kf_max_pyr_height = arg_parse_int_helper(&raw mut arg, err_string);
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.tile_width,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        (*ctx).cfg.tile_width_count = arg_parse_list_helper(
            &raw mut arg,
            ((*ctx).cfg.tile_widths).as_mut_ptr(),
            MAX_TILE_WIDTHS,
            err_string,
        );
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.tile_height,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        (*ctx).cfg.tile_height_count = arg_parse_list_helper(
            &raw mut arg,
            ((*ctx).cfg.tile_heights).as_mut_ptr(),
            MAX_TILE_HEIGHTS,
            err_string,
        );
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.screen_detection_mode,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        extra_cfg.screen_detection_mode =
            arg_parse_int_helper(&raw mut arg, err_string) as aom_screen_detection_mode;
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.validate_hbd_input,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        extra_cfg.validate_hbd_input = arg_parse_int_helper(&raw mut arg, err_string) as u32;
    } else if arg_match_helper(
        &raw mut arg,
        &raw const g_av1_codec_arg_defs.force_max_q,
        argv.as_mut_ptr(),
        err_string,
    ) != 0
    {
        extra_cfg.force_max_q = arg_parse_uint_helper(&raw mut arg, err_string);
    } else {
        match_0 = 0;
        snprintf(
            err_string,
            ARG_ERR_MSG_MAX_LEN as usize,
            b"Cannot find aom option %s\0" as *const u8 as *const core::ffi::c_char,
            name,
        );
    }
    aom_free(argv[0] as *mut core::ffi::c_void);
    if err as u32 != AOM_CODEC_OK as i32 as u32 {
        (*ctx).base.err_detail = err_string;
        return err;
    }
    if strlen(err_string) != 0 as usize {
        (*ctx).base.err_detail = err_string;
        return AOM_CODEC_INVALID_PARAM;
    }
    (*ctx).base.err_detail = 0 as *const core::ffi::c_char;
    if match_0 == 0 {
        return AOM_CODEC_INVALID_PARAM;
    }
    return update_extra_cfg(ctx, &raw mut extra_cfg);
}
unsafe extern "C-unwind" fn ctrl_get_seq_level_idx(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let arg: *mut i32 = args.next_arg::<*mut i32>();
    if arg.is_null() {
        return AOM_CODEC_INVALID_PARAM;
    }
    return av1_get_seq_level_idx(
        &raw mut (*(*ctx).ppi).seq_params,
        &raw mut (*(*ctx).ppi).level_params,
        arg,
    );
}
unsafe extern "C-unwind" fn ctrl_get_target_seq_level_idx(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let arg: *mut i32 = args.next_arg::<*mut i32>();
    if arg.is_null() {
        return AOM_CODEC_INVALID_PARAM;
    }
    return av1_get_target_seq_level_idx(
        &raw mut (*(*ctx).ppi).seq_params,
        &raw mut (*(*ctx).ppi).level_params,
        arg,
    );
}
unsafe extern "C-unwind" fn ctrl_get_num_operating_points(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let arg: *mut i32 = args.next_arg::<*mut i32>();
    if arg.is_null() {
        return AOM_CODEC_INVALID_PARAM;
    }
    *arg = (*(*ctx).ppi).seq_params.operating_points_cnt_minus_1 + 1;
    return AOM_CODEC_OK;
}
unsafe extern "C-unwind" fn ctrl_get_luma_cdef_strength(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let arg: *mut i32 = args.next_arg::<*mut i32>();
    let cm: *const AV1_COMMON = &raw mut (*(*(*ctx).ppi).cpi).common;
    if arg.is_null() {
        return AOM_CODEC_INVALID_PARAM;
    }
    memcpy(
        arg as *mut core::ffi::c_void,
        ((*cm).cdef_info.cdef_strengths).as_ptr() as *const core::ffi::c_void,
        (CDEF_MAX_STRENGTHS as usize).wrapping_mul(::core::mem::size_of::<i32>() as usize),
    );
    return AOM_CODEC_OK;
}
unsafe extern "C-unwind" fn ctrl_get_high_motion_content_screen_rtc(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let arg: *mut i32 = args.next_arg::<*mut i32>();
    let cpi: *mut AV1_COMP = (*(*ctx).ppi).cpi as *mut AV1_COMP;
    if arg.is_null() {
        return AOM_CODEC_INVALID_PARAM;
    }
    *arg = (*cpi).rc.high_motion_content_screen_rtc;
    return AOM_CODEC_OK;
}
static encoder_ctrl_maps: [aom_codec_ctrl_fn_map_t; 169] = [
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1_COPY_REFERENCE as i32,
            fn_0: Some(ctrl_copy_reference),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AOME_USE_REFERENCE as i32,
            fn_0: Some(ctrl_use_reference),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1_SET_REFERENCE as i32,
            fn_0: Some(ctrl_set_reference),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AOME_SET_ROI_MAP as i32,
            fn_0: Some(ctrl_set_roi_map),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AOME_SET_ACTIVEMAP as i32,
            fn_0: Some(ctrl_set_active_map),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AOME_SET_SCALEMODE as i32,
            fn_0: Some(ctrl_set_scale_mode),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AOME_SET_SPATIAL_LAYER_ID as i32,
            fn_0: Some(ctrl_set_spatial_layer_id),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AOME_SET_CPUUSED as i32,
            fn_0: Some(ctrl_set_cpuused),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AOME_SET_ENABLEAUTOALTREF as i32,
            fn_0: Some(ctrl_set_enable_auto_alt_ref),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AOME_SET_ENABLEAUTOBWDREF as i32,
            fn_0: Some(ctrl_set_enable_auto_bwd_ref),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AOME_SET_SHARPNESS as i32,
            fn_0: Some(ctrl_set_sharpness),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AOME_SET_STATIC_THRESHOLD as i32,
            fn_0: Some(ctrl_set_static_thresh),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_ROW_MT as i32,
            fn_0: Some(ctrl_set_row_mt),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_FP_MT as i32,
            fn_0: Some(ctrl_set_fp_mt),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_TILE_COLUMNS as i32,
            fn_0: Some(ctrl_set_tile_columns),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_TILE_ROWS as i32,
            fn_0: Some(ctrl_set_tile_rows),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_ENABLE_TPL_MODEL as i32,
            fn_0: Some(ctrl_set_enable_tpl_model),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_ENABLE_KEYFRAME_FILTERING as i32,
            fn_0: Some(ctrl_set_enable_keyframe_filtering),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AOME_SET_ARNR_MAXFRAMES as i32,
            fn_0: Some(ctrl_set_arnr_max_frames),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AOME_SET_ARNR_STRENGTH as i32,
            fn_0: Some(ctrl_set_arnr_strength),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AOME_SET_TUNING as i32,
            fn_0: Some(ctrl_set_tuning),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AOME_SET_CQ_LEVEL as i32,
            fn_0: Some(ctrl_set_cq_level),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AOME_SET_MAX_INTRA_BITRATE_PCT as i32,
            fn_0: Some(ctrl_set_rc_max_intra_bitrate_pct),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AOME_SET_NUMBER_SPATIAL_LAYERS as i32,
            fn_0: Some(ctrl_set_number_spatial_layers),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_MAX_INTER_BITRATE_PCT as i32,
            fn_0: Some(ctrl_set_rc_max_inter_bitrate_pct),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_GF_CBR_BOOST_PCT as i32,
            fn_0: Some(ctrl_set_rc_gf_cbr_boost_pct),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_LOSSLESS as i32,
            fn_0: Some(ctrl_set_lossless),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_ENABLE_CDEF as i32,
            fn_0: Some(ctrl_set_enable_cdef),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_ENABLE_RESTORATION as i32,
            fn_0: Some(ctrl_set_enable_restoration),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_FORCE_VIDEO_MODE as i32,
            fn_0: Some(ctrl_set_force_video_mode),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_ENABLE_OBMC as i32,
            fn_0: Some(ctrl_set_enable_obmc),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_DISABLE_TRELLIS_QUANT as i32,
            fn_0: Some(ctrl_set_disable_trellis_quant),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_ENABLE_QM as i32,
            fn_0: Some(ctrl_set_enable_qm),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_QM_Y as i32,
            fn_0: Some(ctrl_set_qm_y),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_QM_U as i32,
            fn_0: Some(ctrl_set_qm_u),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_QM_V as i32,
            fn_0: Some(ctrl_set_qm_v),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_QM_MIN as i32,
            fn_0: Some(ctrl_set_qm_min),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_QM_MAX as i32,
            fn_0: Some(ctrl_set_qm_max),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_NUM_TG as i32,
            fn_0: Some(ctrl_set_num_tg),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_MTU as i32,
            fn_0: Some(ctrl_set_mtu),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_TIMING_INFO_TYPE as i32,
            fn_0: Some(ctrl_set_timing_info_type),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_FRAME_PARALLEL_DECODING as i32,
            fn_0: Some(ctrl_set_frame_parallel_decoding_mode),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_ERROR_RESILIENT_MODE as i32,
            fn_0: Some(ctrl_set_error_resilient_mode),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_S_FRAME_MODE as i32,
            fn_0: Some(ctrl_set_s_frame_mode),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_ENABLE_RECT_PARTITIONS as i32,
            fn_0: Some(ctrl_set_enable_rect_partitions),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_ENABLE_AB_PARTITIONS as i32,
            fn_0: Some(ctrl_set_enable_ab_partitions),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_ENABLE_1TO4_PARTITIONS as i32,
            fn_0: Some(ctrl_set_enable_1to4_partitions),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_MIN_PARTITION_SIZE as i32,
            fn_0: Some(ctrl_set_min_partition_size),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_MAX_PARTITION_SIZE as i32,
            fn_0: Some(ctrl_set_max_partition_size),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_ENABLE_DUAL_FILTER as i32,
            fn_0: Some(ctrl_set_enable_dual_filter),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_ENABLE_CHROMA_DELTAQ as i32,
            fn_0: Some(ctrl_set_enable_chroma_deltaq),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_ENABLE_INTRA_EDGE_FILTER as i32,
            fn_0: Some(ctrl_set_enable_intra_edge_filter),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_ENABLE_ORDER_HINT as i32,
            fn_0: Some(ctrl_set_enable_order_hint),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_ENABLE_TX64 as i32,
            fn_0: Some(ctrl_set_enable_tx64),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_ENABLE_FLIP_IDTX as i32,
            fn_0: Some(ctrl_set_enable_flip_idtx),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_ENABLE_RECT_TX as i32,
            fn_0: Some(ctrl_set_enable_rect_tx),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_ENABLE_DIST_WTD_COMP as i32,
            fn_0: Some(ctrl_set_enable_dist_wtd_comp),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_MAX_REFERENCE_FRAMES as i32,
            fn_0: Some(ctrl_set_max_reference_frames),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_REDUCED_REFERENCE_SET as i32,
            fn_0: Some(ctrl_set_enable_reduced_reference_set),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_ENABLE_REF_FRAME_MVS as i32,
            fn_0: Some(ctrl_set_enable_ref_frame_mvs),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_ALLOW_REF_FRAME_MVS as i32,
            fn_0: Some(ctrl_set_allow_ref_frame_mvs),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_ENABLE_MASKED_COMP as i32,
            fn_0: Some(ctrl_set_enable_masked_comp),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_ENABLE_ONESIDED_COMP as i32,
            fn_0: Some(ctrl_set_enable_onesided_comp),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_ENABLE_INTERINTRA_COMP as i32,
            fn_0: Some(ctrl_set_enable_interintra_comp),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_ENABLE_SMOOTH_INTERINTRA as i32,
            fn_0: Some(ctrl_set_enable_smooth_interintra),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_ENABLE_DIFF_WTD_COMP as i32,
            fn_0: Some(ctrl_set_enable_diff_wtd_comp),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_ENABLE_INTERINTER_WEDGE as i32,
            fn_0: Some(ctrl_set_enable_interinter_wedge),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_ENABLE_INTERINTRA_WEDGE as i32,
            fn_0: Some(ctrl_set_enable_interintra_wedge),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_ENABLE_GLOBAL_MOTION as i32,
            fn_0: Some(ctrl_set_enable_global_motion),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_ENABLE_WARPED_MOTION as i32,
            fn_0: Some(ctrl_set_enable_warped_motion),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_ALLOW_WARPED_MOTION as i32,
            fn_0: Some(ctrl_set_allow_warped_motion),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_ENABLE_FILTER_INTRA as i32,
            fn_0: Some(ctrl_set_enable_filter_intra),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_ENABLE_SMOOTH_INTRA as i32,
            fn_0: Some(ctrl_set_enable_smooth_intra),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_ENABLE_PAETH_INTRA as i32,
            fn_0: Some(ctrl_set_enable_paeth_intra),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_ENABLE_CFL_INTRA as i32,
            fn_0: Some(ctrl_set_enable_cfl_intra),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_ENABLE_DIRECTIONAL_INTRA as i32,
            fn_0: Some(ctrl_set_enable_directional_intra),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_ENABLE_DIAGONAL_INTRA as i32,
            fn_0: Some(ctrl_set_enable_diagonal_intra),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_ENABLE_SUPERRES as i32,
            fn_0: Some(ctrl_set_enable_superres),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_ENABLE_OVERLAY as i32,
            fn_0: Some(ctrl_set_enable_overlay),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_ENABLE_PALETTE as i32,
            fn_0: Some(ctrl_set_enable_palette),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_ENABLE_INTRABC as i32,
            fn_0: Some(ctrl_set_enable_intrabc),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_ENABLE_ANGLE_DELTA as i32,
            fn_0: Some(ctrl_set_enable_angle_delta),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_AQ_MODE as i32,
            fn_0: Some(ctrl_set_aq_mode),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_REDUCED_TX_TYPE_SET as i32,
            fn_0: Some(ctrl_set_reduced_tx_type_set),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_INTRA_DCT_ONLY as i32,
            fn_0: Some(ctrl_set_intra_dct_only),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_INTER_DCT_ONLY as i32,
            fn_0: Some(ctrl_set_inter_dct_only),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_INTRA_DEFAULT_TX_ONLY as i32,
            fn_0: Some(ctrl_set_intra_default_tx_only),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_QUANT_B_ADAPT as i32,
            fn_0: Some(ctrl_set_quant_b_adapt),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_COEFF_COST_UPD_FREQ as i32,
            fn_0: Some(ctrl_set_coeff_cost_upd_freq),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_MODE_COST_UPD_FREQ as i32,
            fn_0: Some(ctrl_set_mode_cost_upd_freq),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_MV_COST_UPD_FREQ as i32,
            fn_0: Some(ctrl_set_mv_cost_upd_freq),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_DELTAQ_MODE as i32,
            fn_0: Some(ctrl_set_deltaq_mode),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_DELTAQ_STRENGTH as i32,
            fn_0: Some(ctrl_set_deltaq_strength),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_DELTALF_MODE as i32,
            fn_0: Some(ctrl_set_deltalf_mode),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_FRAME_PERIODIC_BOOST as i32,
            fn_0: Some(ctrl_set_frame_periodic_boost),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_TUNE_CONTENT as i32,
            fn_0: Some(ctrl_set_tune_content),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_CDF_UPDATE_MODE as i32,
            fn_0: Some(ctrl_set_cdf_update_mode),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_COLOR_PRIMARIES as i32,
            fn_0: Some(ctrl_set_color_primaries),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_TRANSFER_CHARACTERISTICS as i32,
            fn_0: Some(ctrl_set_transfer_characteristics),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_MATRIX_COEFFICIENTS as i32,
            fn_0: Some(ctrl_set_matrix_coefficients),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_CHROMA_SAMPLE_POSITION as i32,
            fn_0: Some(ctrl_set_chroma_sample_position),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_COLOR_RANGE as i32,
            fn_0: Some(ctrl_set_color_range),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_NOISE_SENSITIVITY as i32,
            fn_0: Some(ctrl_set_noise_sensitivity),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_MIN_GF_INTERVAL as i32,
            fn_0: Some(ctrl_set_min_gf_interval),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_MAX_GF_INTERVAL as i32,
            fn_0: Some(ctrl_set_max_gf_interval),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_GF_MIN_PYRAMID_HEIGHT as i32,
            fn_0: Some(ctrl_set_gf_min_pyr_height),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_GF_MAX_PYRAMID_HEIGHT as i32,
            fn_0: Some(ctrl_set_gf_max_pyr_height),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_RENDER_SIZE as i32,
            fn_0: Some(ctrl_set_render_size),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_SUPERBLOCK_SIZE as i32,
            fn_0: Some(ctrl_set_superblock_size),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_SINGLE_TILE_DECODING as i32,
            fn_0: Some(ctrl_set_single_tile_decoding),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_VMAF_MODEL_PATH as i32,
            fn_0: Some(ctrl_set_vmaf_model_path),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_PARTITION_INFO_PATH as i32,
            fn_0: Some(ctrl_set_partition_info_path),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_ENABLE_RATE_GUIDE_DELTAQ as i32,
            fn_0: Some(ctrl_enable_rate_guide_deltaq),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_RATE_DISTRIBUTION_INFO as i32,
            fn_0: Some(ctrl_set_rate_distribution_info),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_FILM_GRAIN_TEST_VECTOR as i32,
            fn_0: Some(ctrl_set_film_grain_test_vector),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_FILM_GRAIN_TABLE as i32,
            fn_0: Some(ctrl_set_film_grain_table),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_DENOISE_NOISE_LEVEL as i32,
            fn_0: Some(ctrl_set_denoise_noise_level),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_DENOISE_BLOCK_SIZE as i32,
            fn_0: Some(ctrl_set_denoise_block_size),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_ENABLE_DNL_DENOISING as i32,
            fn_0: Some(ctrl_set_enable_dnl_denoising),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_ENABLE_MOTION_VECTOR_UNIT_TEST as i32,
            fn_0: Some(ctrl_enable_motion_vector_unit_test),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_FP_MT_UNIT_TEST as i32,
            fn_0: Some(ctrl_enable_fpmt_unit_test),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_ENABLE_EXT_TILE_DEBUG as i32,
            fn_0: Some(ctrl_enable_ext_tile_debug),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_TARGET_SEQ_LEVEL_IDX as i32,
            fn_0: Some(ctrl_set_target_seq_level_idx),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_TIER_MASK as i32,
            fn_0: Some(ctrl_set_tier_mask),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_MIN_CR as i32,
            fn_0: Some(ctrl_set_min_cr),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_SVC_LAYER_ID as i32,
            fn_0: Some(ctrl_set_layer_id),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_SVC_PARAMS as i32,
            fn_0: Some(ctrl_set_svc_params),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_SVC_REF_FRAME_CONFIG as i32,
            fn_0: Some(ctrl_set_svc_ref_frame_config),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_SVC_REF_FRAME_COMP_PRED as i32,
            fn_0: Some(ctrl_set_svc_ref_frame_comp_pred),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_VBR_CORPUS_COMPLEXITY_LAP as i32,
            fn_0: Some(ctrl_set_vbr_corpus_complexity_lap),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_ENABLE_SB_MULTIPASS_UNIT_TEST as i32,
            fn_0: Some(ctrl_enable_sb_multipass_unit_test),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_ENABLE_SB_QP_SWEEP as i32,
            fn_0: Some(ctrl_enable_sb_qp_sweep),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_DV_COST_UPD_FREQ as i32,
            fn_0: Some(ctrl_set_dv_cost_upd_freq),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_EXTERNAL_PARTITION as i32,
            fn_0: Some(ctrl_set_external_partition),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_ENABLE_TX_SIZE_SEARCH as i32,
            fn_0: Some(ctrl_set_enable_tx_size_search),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_LOOPFILTER_CONTROL as i32,
            fn_0: Some(ctrl_set_loopfilter_control),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_SKIP_POSTPROC_FILTERING as i32,
            fn_0: Some(ctrl_set_skip_postproc_filtering),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_MODE_REF_DELTA_ENABLED as i32,
            fn_0: Some(ctrl_set_mode_ref_delta_enabled),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_AUTO_INTRA_TOOLS_OFF as i32,
            fn_0: Some(ctrl_set_auto_intra_tools_off),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_RTC_EXTERNAL_RC as i32,
            fn_0: Some(ctrl_set_rtc_external_rc),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_QUANTIZER_ONE_PASS as i32,
            fn_0: Some(ctrl_set_quantizer_one_pass),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_BITRATE_ONE_PASS_CBR as i32,
            fn_0: Some(ctrl_set_bitrate_one_pass_cbr),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_MAX_CONSEC_FRAME_DROP_CBR as i32,
            fn_0: Some(ctrl_set_max_consec_frame_drop_cbr),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_SVC_FRAME_DROP_MODE as i32,
            fn_0: Some(ctrl_set_svc_frame_drop_mode),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_AUTO_TILES as i32,
            fn_0: Some(ctrl_set_auto_tiles),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_POSTENCODE_DROP_RTC as i32,
            fn_0: Some(ctrl_set_postencode_drop_rtc),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_MAX_CONSEC_FRAME_DROP_MS_CBR as i32,
            fn_0: Some(ctrl_set_max_consec_frame_drop_ms_cbr),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_ENABLE_LOW_COMPLEXITY_DECODE as i32,
            fn_0: Some(ctrl_set_enable_low_complexity_decode),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_SCREEN_CONTENT_DETECTION_MODE as i32,
            fn_0: Some(ctrl_set_screen_content_detection_mode),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_ENABLE_ADAPTIVE_SHARPNESS as i32,
            fn_0: Some(ctrl_set_enable_adaptive_sharpness),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_EXTERNAL_RATE_CONTROL as i32,
            fn_0: Some(ctrl_set_external_rate_control),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AOME_SET_VALIDATE_HBD_INPUT as i32,
            fn_0: Some(ctrl_set_validate_hbd_input),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AOME_GET_LAST_QUANTIZER as i32,
            fn_0: Some(ctrl_get_quantizer),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AOME_GET_LAST_QUANTIZER_64 as i32,
            fn_0: Some(ctrl_get_quantizer64),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AOME_GET_LOOPFILTER_LEVEL as i32,
            fn_0: Some(ctrl_get_loopfilter_level),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1_GET_REFERENCE as i32,
            fn_0: Some(ctrl_get_reference),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_GET_ACTIVEMAP as i32,
            fn_0: Some(ctrl_get_active_map),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1_GET_NEW_FRAME_IMAGE as i32,
            fn_0: Some(ctrl_get_new_frame_image),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1_COPY_NEW_FRAME_IMAGE as i32,
            fn_0: Some(ctrl_copy_new_frame_image),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_CHROMA_SUBSAMPLING_X as i32,
            fn_0: Some(ctrl_set_chroma_subsampling_x),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_SET_CHROMA_SUBSAMPLING_Y as i32,
            fn_0: Some(ctrl_set_chroma_subsampling_y),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_GET_SEQ_LEVEL_IDX as i32,
            fn_0: Some(ctrl_get_seq_level_idx),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_GET_BASELINE_GF_INTERVAL as i32,
            fn_0: Some(ctrl_get_baseline_gf_interval),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_GET_TARGET_SEQ_LEVEL_IDX as i32,
            fn_0: Some(ctrl_get_target_seq_level_idx),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_GET_NUM_OPERATING_POINTS as i32,
            fn_0: Some(ctrl_get_num_operating_points),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_GET_LUMA_CDEF_STRENGTH as i32,
            fn_0: Some(ctrl_get_luma_cdef_strength),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_GET_HIGH_MOTION_CONTENT_SCREEN_RTC as i32,
            fn_0: Some(ctrl_get_high_motion_content_screen_rtc),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1E_GET_GOP_INFO as i32,
            fn_0: Some(ctrl_get_gop_info),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: 0,
            fn_0: None,
        };
        init
    },
];
static mut encoder_usage_cfg: [aom_codec_enc_cfg_t; 3] = [
    {
        let init = aom_codec_enc_cfg {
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
            g_timebase: {
                let init = aom_rational { num: 1, den: 30 };
                init
            },
            g_error_resilient: 0 as aom_codec_er_flags_t,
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
            rc_twopass_stats_in: {
                let init = aom_fixed_buf {
                    buf: core::ptr::null_mut::<core::ffi::c_void>(),
                    sz: 0 as usize,
                };
                init
            },
            rc_firstpass_mb_stats_in: {
                let init = aom_fixed_buf {
                    buf: core::ptr::null_mut::<core::ffi::c_void>(),
                    sz: 0 as usize,
                };
                init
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
            encoder_cfg: {
                let init = cfg_options {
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
                };
                init
            },
        };
        init
    },
    {
        let init = aom_codec_enc_cfg {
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
            g_timebase: {
                let init = aom_rational { num: 1, den: 30 };
                init
            },
            g_error_resilient: 0 as aom_codec_er_flags_t,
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
            rc_twopass_stats_in: {
                let init = aom_fixed_buf {
                    buf: core::ptr::null_mut::<core::ffi::c_void>(),
                    sz: 0 as usize,
                };
                init
            },
            rc_firstpass_mb_stats_in: {
                let init = aom_fixed_buf {
                    buf: core::ptr::null_mut::<core::ffi::c_void>(),
                    sz: 0 as usize,
                };
                init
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
            encoder_cfg: {
                let init = cfg_options {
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
                };
                init
            },
        };
        init
    },
    {
        let init = aom_codec_enc_cfg {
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
            g_timebase: {
                let init = aom_rational { num: 1, den: 30 };
                init
            },
            g_error_resilient: 0 as aom_codec_er_flags_t,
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
            rc_twopass_stats_in: {
                let init = aom_fixed_buf {
                    buf: core::ptr::null_mut::<core::ffi::c_void>(),
                    sz: 0 as usize,
                };
                init
            },
            rc_firstpass_mb_stats_in: {
                let init = aom_fixed_buf {
                    buf: core::ptr::null_mut::<core::ffi::c_void>(),
                    sz: 0 as usize,
                };
                init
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
            encoder_cfg: {
                let init = cfg_options {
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
                };
                init
            },
        };
        init
    },
];
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_codec_av1_cx_algo")]
pub static mut aom_codec_av1_cx_algo: aom_codec_iface_t = aom_codec_iface {
    name: 0 as *const core::ffi::c_char,
    abi_version: 0,
    caps: 0,
    init: None,
    destroy: None,
    ctrl_maps: 0 as *const aom_codec_ctrl_fn_map_t,
    dec: aom_codec_dec_iface {
        peek_si: None,
        get_si: None,
        decode: None,
        get_frame: None,
        set_fb_fn: None,
    },
    enc: aom_codec_enc_iface {
        cfg_count: 0,
        cfgs: 0 as *const aom_codec_enc_cfg_t,
        encode: None,
        get_cx_data: None,
        cfg_set: None,
        get_glob_hdrs: None,
        get_preview: None,
    },
    set_option: None,
};
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_codec_av1_cx")]
pub extern "C-unwind" fn aom_codec_av1_cx() -> *const aom_codec_iface_t {
    return &raw const aom_codec_av1_cx_algo;
}
unsafe extern "C-unwind" fn run_static_initializers() {
    aom_codec_av1_cx_algo = {
        let init = aom_codec_iface {
            name: b"AOMedia Project AV1 Encoder v3.15.2\0" as *const u8 as *const core::ffi::c_char,
            abi_version: AOM_CODEC_INTERNAL_ABI_VERSION,
            caps: ((if CONFIG_AV1_HIGHBITDEPTH != 0 {
                AOM_CODEC_CAP_HIGHBITDEPTH
            } else {
                0
            }) | AOM_CODEC_CAP_ENCODER
                | AOM_CODEC_CAP_PSNR) as aom_codec_caps_t,
            init: Some(encoder_init),
            destroy: Some(encoder_destroy),
            ctrl_maps: core::ptr::addr_of!(encoder_ctrl_maps).cast::<aom_codec_ctrl_fn_map_t>(),
            dec: {
                let init = aom_codec_dec_iface {
                    peek_si: None,
                    get_si: None,
                    decode: None,
                    get_frame: None,
                    set_fb_fn: None,
                };
                init
            },
            enc: {
                let init = aom_codec_enc_iface {
                    cfg_count: (::core::mem::size_of::<[aom_codec_enc_cfg_t; 3]>() as usize)
                        .wrapping_div(::core::mem::size_of::<aom_codec_enc_cfg_t>() as usize)
                        as i32,
                    cfgs: core::ptr::addr_of!(encoder_usage_cfg).cast::<aom_codec_enc_cfg_t>(),
                    encode: Some(encoder_encode),
                    get_cx_data: Some(encoder_get_cxdata),
                    cfg_set: Some(encoder_set_config),
                    get_glob_hdrs: Some(encoder_get_global_headers),
                    get_preview: Some(encoder_get_preview),
                };
                init
            },
            set_option: Some(encoder_set_option),
        };
        init
    };
}
#[used]
#[cfg_attr(target_os = "linux", link_section = ".init_array")]
#[cfg_attr(target_os = "windows", link_section = ".CRT$XCU")]
#[cfg_attr(target_os = "macos", link_section = "__DATA,__mod_init_func")]
#[cfg_attr(libavif_rs_asan, sanitize(address = "off"))]
static INIT_ARRAY: [unsafe extern "C-unwind" fn(); 1] = [run_static_initializers];
