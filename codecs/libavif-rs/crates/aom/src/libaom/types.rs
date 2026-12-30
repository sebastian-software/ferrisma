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

//! The C-ABI types and constants that the libaom modules share.
//!
//! They follow the headers of the pinned original, in the order of those
//! headers. `tools/check_aom_abi.py` compares every record with the original C
//! layout.

#![forbid(unsafe_code)]

pub use crate::platform::{jmp_buf, pthread_cond_t, pthread_mutex_t, pthread_t};

// ---- aom/aom.h ----

pub type aom_com_control_id = u32;

pub const AV1_GET_REFERENCE: aom_com_control_id = 230;
pub const AV1_SET_REFERENCE: aom_com_control_id = 231;
pub const AV1_COPY_REFERENCE: aom_com_control_id = 232;
pub const AV1_GET_NEW_FRAME_IMAGE: aom_com_control_id = 233;
pub const AV1_COPY_NEW_FRAME_IMAGE: aom_com_control_id = 234;
pub const AOM_DECODER_CTRL_ID_START: aom_com_control_id = 256;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct av1_ref_frame {
    pub idx: i32,
    pub use_external_ref: i32,
    pub img: aom_image_t,
}

pub type av1_ref_frame_t = av1_ref_frame;

// ---- aom/aom_codec.h ----

pub const AOM_CODEC_ABI_VERSION: i32 = 7 + AOM_IMAGE_ABI_VERSION;

pub const AOM_CODEC_OK: aom_codec_err_t = 0;
pub const AOM_CODEC_ERROR: aom_codec_err_t = 1;
pub const AOM_CODEC_MEM_ERROR: aom_codec_err_t = 2;
pub const AOM_CODEC_ABI_MISMATCH: aom_codec_err_t = 3;
pub const AOM_CODEC_INCAPABLE: aom_codec_err_t = 4;
pub const AOM_CODEC_UNSUP_BITSTREAM: aom_codec_err_t = 5;
pub const AOM_CODEC_UNSUP_FEATURE: aom_codec_err_t = 6;
pub const AOM_CODEC_CORRUPT_FRAME: aom_codec_err_t = 7;
pub const AOM_CODEC_INVALID_PARAM: aom_codec_err_t = 8;
pub const AOM_CODEC_LIST_END: aom_codec_err_t = 9;

pub type aom_codec_err_t = u32;

pub type aom_codec_caps_t = core::ffi::c_long;

pub const AOM_CODEC_CAP_DECODER: i32 = 0x1;
pub const AOM_CODEC_CAP_ENCODER: i32 = 0x2;

pub type aom_codec_flags_t = core::ffi::c_long;

pub const AOM_CODEC_USE_EXPERIMENTAL: aom_codec_flags_t = 1;

pub type aom_codec_pts_t = i64;

pub type aom_codec_iface_t = aom_codec_iface;

pub type aom_codec_priv_t = aom_codec_priv;

pub type aom_codec_frame_flags_t = u32;

pub const AOM_FRAME_IS_KEY: u32 = 0x1 as u32;
pub const AOM_FRAME_IS_DROPPABLE: u32 = 0x2 as u32;
pub const AOM_FRAME_IS_INTRAONLY: u32 = 0x10 as u32;
pub const AOM_FRAME_IS_SWITCH: u32 = 0x20 as u32;
pub const AOM_FRAME_IS_ERROR_RESILIENT: u32 = 0x40 as u32;

pub const AOM_FRAME_IS_DELAYED_RANDOM_ACCESS_POINT: u32 = 0x80 as u32;

pub type aom_codec_iter_t = *const core::ffi::c_void;

#[derive(Copy, Clone)]
#[repr(C)]
pub union aom_codec_ctx_config {
    pub dec: *const aom_codec_dec_cfg,
    pub enc: *const aom_codec_enc_cfg,
    pub raw: *const core::ffi::c_void,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_codec_ctx {
    pub name: *const core::ffi::c_char,
    pub iface: *const aom_codec_iface_t,
    pub err: aom_codec_err_t,
    pub err_detail: *const core::ffi::c_char,
    pub init_flags: aom_codec_flags_t,
    pub config: aom_codec_ctx_config,
    pub priv_0: *mut aom_codec_priv_t,
}

pub type aom_codec_ctx_t = aom_codec_ctx;

pub type aom_bit_depth = u32;

pub const AOM_BITS_8: aom_bit_depth = 8;
pub const AOM_BITS_10: aom_bit_depth = 10;
pub const AOM_BITS_12: aom_bit_depth = 12;

pub type aom_bit_depth_t = aom_bit_depth;

pub type aom_superblock_size = u32;

pub const AOM_SUPERBLOCK_SIZE_64X64: aom_superblock_size = 0;
pub const AOM_SUPERBLOCK_SIZE_128X128: aom_superblock_size = 1;
pub const AOM_SUPERBLOCK_SIZE_DYNAMIC: aom_superblock_size = 2;

pub type aom_superblock_size_t = aom_superblock_size;

pub const OBU_SEQUENCE_HEADER: OBU_TYPE = 1;
pub const OBU_TEMPORAL_DELIMITER: OBU_TYPE = 2;
pub const OBU_FRAME_HEADER: OBU_TYPE = 3;
pub const OBU_TILE_GROUP: OBU_TYPE = 4;
pub const OBU_METADATA: OBU_TYPE = 5;
pub const OBU_FRAME: OBU_TYPE = 6;
pub const OBU_REDUNDANT_FRAME_HEADER: OBU_TYPE = 7;
pub const OBU_TILE_LIST: OBU_TYPE = 8;
pub const OBU_PADDING: OBU_TYPE = 15;

pub type OBU_TYPE = u8;

pub const OBU_METADATA_TYPE_AOM_RESERVED_0: OBU_METADATA_TYPE = 0;
pub const OBU_METADATA_TYPE_HDR_CLL: OBU_METADATA_TYPE = 1;
pub const OBU_METADATA_TYPE_HDR_MDCV: OBU_METADATA_TYPE = 2;
pub const OBU_METADATA_TYPE_SCALABILITY: OBU_METADATA_TYPE = 3;
pub const OBU_METADATA_TYPE_ITUT_T35: OBU_METADATA_TYPE = 4;
pub const OBU_METADATA_TYPE_TIMECODE: OBU_METADATA_TYPE = 5;

pub type OBU_METADATA_TYPE = u32;

// ---- aom/aom_decoder.h ----

pub const AOM_DECODER_ABI_VERSION: i32 = 6 + AOM_CODEC_ABI_VERSION;

pub const AOM_CODEC_CAP_EXTERNAL_FRAME_BUFFER: i32 = 0x200000;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_codec_stream_info {
    pub w: u32,
    pub h: u32,
    pub is_kf: u32,
    pub number_spatial_layers: u32,
    pub number_temporal_layers: u32,
    pub is_annexb: u32,
}

pub type aom_codec_stream_info_t = aom_codec_stream_info;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_codec_dec_cfg {
    pub threads: u32,
    pub w: u32,
    pub h: u32,
    pub allow_lowbitdepth: u32,
}

pub type aom_codec_dec_cfg_t = aom_codec_dec_cfg;

// ---- aom/aom_encoder.h ----

pub const AOM_ENCODER_ABI_VERSION: i32 = 10 + AOM_CODEC_ABI_VERSION + 3;

pub const AOM_CODEC_CAP_PSNR: i32 = 0x10000;
pub const AOM_CODEC_CAP_HIGHBITDEPTH: i32 = 0x40000;
pub const AOM_CODEC_USE_PSNR: i32 = 0x10000;
pub const AOM_CODEC_USE_HIGHBITDEPTH: i32 = 0x40000;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_fixed_buf {
    pub buf: *mut core::ffi::c_void,
    pub sz: usize,
}

pub type aom_fixed_buf_t = aom_fixed_buf;

pub type aom_codec_er_flags_t = u32;

pub type aom_codec_cx_pkt_kind = u32;

pub const AOM_CODEC_CX_FRAME_PKT: aom_codec_cx_pkt_kind = 0;
pub const AOM_CODEC_STATS_PKT: aom_codec_cx_pkt_kind = 1;
pub const AOM_CODEC_FPMB_STATS_PKT: aom_codec_cx_pkt_kind = 2;
pub const AOM_CODEC_PSNR_PKT: aom_codec_cx_pkt_kind = 3;
pub const AOM_CODEC_CUSTOM_PKT: aom_codec_cx_pkt_kind = 256;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_codec_cx_pkt_frame {
    pub buf: *mut core::ffi::c_void,
    pub sz: usize,
    pub pts: aom_codec_pts_t,
    pub duration: core::ffi::c_ulong,
    pub flags: aom_codec_frame_flags_t,
    pub partition_id: i32,
    pub vis_frame_size: usize,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub union aom_codec_cx_pkt_data {
    pub frame: aom_codec_cx_pkt_frame,
    pub twopass_stats: aom_fixed_buf_t,
    pub firstpass_mb_stats: aom_fixed_buf_t,
    pub psnr: aom_psnr_pkt,
    pub raw: aom_fixed_buf_t,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_codec_cx_pkt {
    pub kind: aom_codec_cx_pkt_kind,
    pub data: aom_codec_cx_pkt_data,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_psnr_pkt {
    pub samples: [u32; 4],
    pub sse: [u64; 4],
    pub psnr: [f64; 4],
    pub samples_hbd: [u32; 4],
    pub sse_hbd: [u64; 4],
    pub psnr_hbd: [f64; 4],
}

pub type aom_codec_cx_pkt_t = aom_codec_cx_pkt;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_rational {
    pub num: i32,
    pub den: i32,
}

pub type aom_rational_t = aom_rational;

pub type aom_enc_pass = u32;

pub const AOM_RC_ONE_PASS: aom_enc_pass = 0;
pub const AOM_RC_FIRST_PASS: aom_enc_pass = 1;
pub const AOM_RC_SECOND_PASS: aom_enc_pass = 2;
pub const AOM_RC_THIRD_PASS: aom_enc_pass = 3;
pub const AOM_RC_LAST_PASS: aom_enc_pass = 2;

pub type aom_rc_mode = u32;

pub const AOM_VBR: aom_rc_mode = 0;
pub const AOM_CBR: aom_rc_mode = 1;
pub const AOM_CQ: aom_rc_mode = 2;
pub const AOM_Q: aom_rc_mode = 3;

pub type aom_kf_mode = u32;

pub const AOM_KF_FIXED: aom_kf_mode = 0;
pub const AOM_KF_AUTO: aom_kf_mode = 1;
pub const AOM_KF_DISABLED: aom_kf_mode = 0;
pub const AOM_SUPERRES_NONE: aom_superres_mode = 0;
pub const AOM_SUPERRES_FIXED: aom_superres_mode = 1;
pub const AOM_SUPERRES_RANDOM: aom_superres_mode = 2;
pub const AOM_SUPERRES_QTHRESH: aom_superres_mode = 3;
pub const AOM_SUPERRES_AUTO: aom_superres_mode = 4;

pub type aom_superres_mode = u32;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct cfg_options {
    pub init_by_cfg_file: u32,
    pub super_block_size: u32,
    pub max_partition_size: u32,
    pub min_partition_size: u32,
    pub disable_ab_partition_type: u32,
    pub disable_rect_partition_type: u32,
    pub disable_1to4_partition_type: u32,
    pub disable_flip_idtx: u32,
    pub disable_cdef: u32,
    pub disable_lr: u32,
    pub disable_obmc: u32,
    pub disable_warp_motion: u32,
    pub disable_global_motion: u32,
    pub disable_dist_wtd_comp: u32,
    pub disable_diff_wtd_comp: u32,
    pub disable_inter_intra_comp: u32,
    pub disable_masked_comp: u32,
    pub disable_one_sided_comp: u32,
    pub disable_palette: u32,
    pub disable_intrabc: u32,
    pub disable_cfl: u32,
    pub disable_smooth_intra: u32,
    pub disable_filter_intra: u32,
    pub disable_dual_filter: u32,
    pub disable_intra_angle_delta: u32,
    pub disable_intra_edge_filter: u32,
    pub disable_tx_64x64: u32,
    pub disable_smooth_inter_intra: u32,
    pub disable_inter_inter_wedge: u32,
    pub disable_inter_intra_wedge: u32,
    pub disable_paeth_intra: u32,
    pub disable_trellis_quant: u32,
    pub disable_ref_frame_mv: u32,
    pub reduced_reference_set: u32,
    pub reduced_tx_type_set: u32,
}

pub type cfg_options_t = cfg_options;

pub type aom_enc_frame_flags_t = core::ffi::c_long;

pub const AOM_EFLAG_FORCE_KF: i32 = 1 << 0;

pub const AOM_EFLAG_CALCULATE_PSNR: i32 = 1 << 1;

pub const AOM_EFLAG_FREEZE_INTERNAL_STATE: i32 = 1 << 2;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_codec_enc_cfg {
    pub g_usage: u32,
    pub g_threads: u32,
    pub g_profile: u32,
    pub g_w: u32,
    pub g_h: u32,
    pub g_limit: u32,
    pub g_forced_max_frame_width: u32,
    pub g_forced_max_frame_height: u32,
    pub g_bit_depth: aom_bit_depth_t,
    pub g_input_bit_depth: u32,
    pub g_timebase: aom_rational,
    pub g_error_resilient: aom_codec_er_flags_t,
    pub g_pass: aom_enc_pass,
    pub g_lag_in_frames: u32,
    pub rc_dropframe_thresh: u32,
    pub rc_resize_mode: u32,
    pub rc_resize_denominator: u32,
    pub rc_resize_kf_denominator: u32,
    pub rc_superres_mode: aom_superres_mode,
    pub rc_superres_denominator: u32,
    pub rc_superres_kf_denominator: u32,
    pub rc_superres_qthresh: u32,
    pub rc_superres_kf_qthresh: u32,
    pub rc_end_usage: aom_rc_mode,
    pub rc_twopass_stats_in: aom_fixed_buf_t,
    pub rc_firstpass_mb_stats_in: aom_fixed_buf_t,
    pub rc_target_bitrate: u32,
    pub rc_min_quantizer: u32,
    pub rc_max_quantizer: u32,
    pub rc_undershoot_pct: u32,
    pub rc_overshoot_pct: u32,
    pub rc_buf_sz: u32,
    pub rc_buf_initial_sz: u32,
    pub rc_buf_optimal_sz: u32,
    pub rc_2pass_vbr_bias_pct: u32,
    pub rc_2pass_vbr_minsection_pct: u32,
    pub rc_2pass_vbr_maxsection_pct: u32,
    pub fwd_kf_enabled: i32,
    pub kf_mode: aom_kf_mode,
    pub kf_min_dist: u32,
    pub kf_max_dist: u32,
    pub sframe_dist: u32,
    pub sframe_mode: u32,
    pub large_scale_tile: u32,
    pub monochrome: u32,
    pub full_still_picture_hdr: u32,
    pub save_as_annexb: u32,
    pub tile_width_count: i32,
    pub tile_height_count: i32,
    pub tile_widths: [i32; 64],
    pub tile_heights: [i32; 64],
    pub use_fixed_qp_offsets: u32,
    pub fixed_qp_offsets: [i32; 5],
    pub encoder_cfg: cfg_options_t,
}

pub const MAX_TILE_WIDTHS: i32 = 64;
pub const MAX_TILE_HEIGHTS: i32 = 64;

pub type aom_codec_enc_cfg_t = aom_codec_enc_cfg;

pub const AOM_USAGE_GOOD_QUALITY: u32 = 0 as u32;
pub const AOM_USAGE_REALTIME: u32 = 1 as u32;
pub const AOM_USAGE_ALL_INTRA: u32 = 2 as u32;

// ---- aom/aom_ext_ratectrl.h ----

pub const AOM_EXT_RATECTRL_ABI_VERSION: i32 = 3;
pub const AOM_RC_MAX_REF_FRAMES: i32 = 8;

pub type aom_rc_type = u32;

pub const AOM_RC_NONE: aom_rc_type = 0;
pub const AOM_RC_QP: aom_rc_type = 1;
pub const AOM_RC_GOP: aom_rc_type = 2;
pub const AOM_RC_RDMULT: aom_rc_type = 4;
pub const AOM_RC_GOP_QP: aom_rc_type = 3;
pub const AOM_RC_GOP_QP_RDMULT: aom_rc_type = 7;

pub type aom_rc_type_t = aom_rc_type;

pub type aom_ext_rc_mode = u32;

pub const AOM_RC_QMODE: aom_ext_rc_mode = 0;
pub const AOM_RC_VBR: aom_ext_rc_mode = 1;
pub const AOM_RC_CQ: aom_ext_rc_mode = 2;

pub type aom_ext_rc_mode_t = aom_ext_rc_mode;

pub type aom_rc_frame_update_type = i32;

pub const AOM_RC_INVALID_UPDATE_TYPE: aom_rc_frame_update_type = -1;
pub const AOM_RC_KF_UPDATE: aom_rc_frame_update_type = 0;
pub const AOM_RC_LF_UPDATE: aom_rc_frame_update_type = 1;
pub const AOM_RC_GF_UPDATE: aom_rc_frame_update_type = 2;
pub const AOM_RC_ARF_UPDATE: aom_rc_frame_update_type = 3;
pub const AOM_RC_OVERLAY_UPDATE: aom_rc_frame_update_type = 4;
pub const AOM_RC_INTNL_OVERLAY_UPDATE: aom_rc_frame_update_type = 5;
pub const AOM_RC_INTNL_ARF_UPDATE: aom_rc_frame_update_type = 6;

pub type aom_rc_frame_update_type_t = aom_rc_frame_update_type;

pub type aom_rc_ref_name = i32;

pub const AOM_RC_INVALID_REF_FRAME: aom_rc_ref_name = -1;
pub const AOM_RC_INTRA_FRAME: aom_rc_ref_name = 0;
pub const AOM_RC_LAST_FRAME: aom_rc_ref_name = 1;
pub const AOM_RC_LAST2_FRAME: aom_rc_ref_name = 2;
pub const AOM_RC_LAST3_FRAME: aom_rc_ref_name = 3;
pub const AOM_RC_GOLDEN_FRAME: aom_rc_ref_name = 4;
pub const AOM_RC_BWDREF_FRAME: aom_rc_ref_name = 5;
pub const AOM_RC_ALTREF2_FRAME: aom_rc_ref_name = 6;
pub const AOM_RC_ALTREF_FRAME: aom_rc_ref_name = 7;

pub type aom_rc_ref_name_t = aom_rc_ref_name;

pub type aom_rc_model_t = *mut core::ffi::c_void;

pub const AOM_DEFAULT_Q: i32 = -1;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_sb_parameters {
    pub q_index: i32,
    pub rdmult: i32,
}

pub type aom_sb_params = aom_sb_parameters;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_rc_encodeframe_decision {
    pub q_index: i32,
    pub rdmult: i32,
    pub use_delta_q: *mut i32,
    pub sb_params_list: *mut aom_sb_params,
}

pub type aom_rc_encodeframe_decision_t = aom_rc_encodeframe_decision;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_rc_encodeframe_info {
    pub frame_type: i32,
    pub show_index: i32,
    pub coding_index: i32,
    pub gop_index: i32,
    pub ref_frame_coding_indexes: [i32; 8],
    pub ref_frame_valid_list: [i32; 8],
    pub gop_size: i32,
    pub use_alt_ref: i32,
}

pub type aom_rc_encodeframe_info_t = aom_rc_encodeframe_info;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_rc_encodeframe_result {
    pub bit_count: i64,
    pub actual_encoding_qindex: i32,
}

pub type aom_rc_encodeframe_result_t = aom_rc_encodeframe_result;

pub type aom_rc_status = u32;

pub const AOM_RC_OK: aom_rc_status = 0;
pub const AOM_RC_ERROR: aom_rc_status = 1;

pub type aom_rc_status_t = aom_rc_status;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_rc_frame_stats {
    pub frame: f64,
    pub weight: f64,
    pub intra_error: f64,
    pub frame_avg_wavelet_energy: f64,
    pub coded_error: f64,
    pub sr_coded_error: f64,
    pub pcnt_inter: f64,
    pub pcnt_motion: f64,
    pub pcnt_second_ref: f64,
    pub pcnt_neutral: f64,
    pub intra_skip_pct: f64,
    pub inactive_zone_rows: f64,
    pub inactive_zone_cols: f64,
    pub MVr: f64,
    pub mvr_abs: f64,
    pub MVc: f64,
    pub mvc_abs: f64,
    pub MVrv: f64,
    pub MVcv: f64,
    pub mv_in_out_count: f64,
    pub new_mv_count: f64,
    pub duration: f64,
    pub count: f64,
    pub raw_error_stdev: f64,
    pub is_flash: i64,
    pub noise_var: f64,
    pub cor_coeff: f64,
    pub log_intra_error: f64,
    pub log_coded_error: f64,
}

pub type aom_rc_frame_stats_t = aom_rc_frame_stats;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_rc_firstpass_stats {
    pub frame_stats: *mut aom_rc_frame_stats_t,
    pub num_frames: i32,
}

pub type aom_rc_firstpass_stats_t = aom_rc_firstpass_stats;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_rc_config {
    pub frame_width: i32,
    pub frame_height: i32,
    pub show_frame_count: i32,
    pub max_gf_interval: i32,
    pub min_gf_interval: i32,
    pub target_bitrate_kbps: i32,
    pub frame_rate_num: i32,
    pub frame_rate_den: i32,
    pub rc_mode: aom_ext_rc_mode_t,
    pub overshoot_percent: i32,
    pub undershoot_percent: i32,
    pub min_base_q_index: i32,
    pub max_base_q_index: i32,
    pub base_qp: i32,
    pub superblock_size: i32,
}

pub type aom_rc_config_t = aom_rc_config;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_rc_ref_frame {
    pub index: [i32; 8],
    pub name: [aom_rc_ref_name_t; 8],
}

pub type aom_rc_ref_frame_t = aom_rc_ref_frame;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_rc_single_ref_frame {
    pub index: i32,
    pub name: aom_rc_ref_name_t,
}

pub type aom_rc_single_ref_frame_t = aom_rc_single_ref_frame;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_rc_gop_frame {
    pub order_idx: i32,
    pub coding_idx: i32,
    pub display_idx: i32,
    pub order_hint: i32,
    pub global_order_idx: i32,
    pub global_coding_idx: i32,
    pub is_key_frame: i32,
    pub update_type: aom_rc_frame_update_type_t,
    pub colocated_ref_idx: i32,
    pub update_ref_idx: i32,
    pub extra_refresh_frame_flags: i32,
    pub ref_frame_list: aom_rc_ref_frame_t,
    pub layer_depth: i32,
    pub primary_ref_frame: aom_rc_single_ref_frame_t,
}

pub type aom_rc_gop_frame_t = aom_rc_gop_frame;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_rc_gop_decision {
    pub show_frame_count: i32,
    pub order_hint_offset: i32,
    pub global_order_idx_offset: i32,
    pub global_coding_idx_offset: i32,
    pub is_scene_cut: i32,
    pub base_q_ratio: f64,
    pub gop_frame_list: *mut aom_rc_gop_frame_t,
    pub gop_frame_count: i32,
}

pub type aom_rc_gop_decision_t = aom_rc_gop_decision;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_rc_key_frame_decision {
    pub key_frame_show_index: i32,
    pub key_frame_group_size: i32,
}

pub type aom_rc_key_frame_decision_t = aom_rc_key_frame_decision;

pub type aom_rc_create_model_cb_fn_t = Option<
    unsafe extern "C-unwind" fn(
        *mut core::ffi::c_void,
        *const aom_rc_config_t,
        *mut aom_rc_model_t,
    ) -> aom_rc_status_t,
>;

pub type aom_rc_send_firstpass_stats_cb_fn_t = Option<
    unsafe extern "C-unwind" fn(aom_rc_model_t, *const aom_rc_firstpass_stats_t) -> aom_rc_status_t,
>;

pub type aom_rc_send_tpl_gop_stats_cb_fn_t =
    Option<unsafe extern "C-unwind" fn(aom_rc_model_t, *const AomTplGopStats) -> aom_rc_status_t>;

pub type aom_rc_get_encodeframe_decision_cb_fn_t = Option<
    unsafe extern "C-unwind" fn(
        aom_rc_model_t,
        i32,
        *mut aom_rc_encodeframe_decision_t,
    ) -> aom_rc_status_t,
>;

pub type aom_rc_update_encodeframe_result_cb_fn_t = Option<
    unsafe extern "C-unwind" fn(
        aom_rc_model_t,
        *const aom_rc_encodeframe_result_t,
    ) -> aom_rc_status_t,
>;

pub type aom_rc_get_key_frame_decision_cb_fn_t = Option<
    unsafe extern "C-unwind" fn(
        aom_rc_model_t,
        *mut aom_rc_key_frame_decision_t,
    ) -> aom_rc_status_t,
>;

pub type aom_rc_get_gop_decision_cb_fn_t = Option<
    unsafe extern "C-unwind" fn(aom_rc_model_t, *mut aom_rc_gop_decision_t) -> aom_rc_status_t,
>;

pub type aom_rc_get_frame_rdmult_cb_fn_t = Option<
    unsafe extern "C-unwind" fn(
        aom_rc_model_t,
        *const aom_rc_encodeframe_info_t,
        *mut i32,
    ) -> aom_rc_status_t,
>;

pub type aom_rc_delete_model_cb_fn_t =
    Option<unsafe extern "C-unwind" fn(aom_rc_model_t) -> aom_rc_status_t>;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_rc_funcs {
    pub rc_type: aom_rc_type_t,
    pub create_model: aom_rc_create_model_cb_fn_t,
    pub send_firstpass_stats: aom_rc_send_firstpass_stats_cb_fn_t,
    pub send_tpl_gop_stats: aom_rc_send_tpl_gop_stats_cb_fn_t,
    pub get_encodeframe_decision: aom_rc_get_encodeframe_decision_cb_fn_t,
    pub update_encodeframe_result: aom_rc_update_encodeframe_result_cb_fn_t,
    pub get_key_frame_decision: aom_rc_get_key_frame_decision_cb_fn_t,
    pub get_gop_decision: aom_rc_get_gop_decision_cb_fn_t,
    pub get_frame_rdmult: aom_rc_get_frame_rdmult_cb_fn_t,
    pub delete_model: aom_rc_delete_model_cb_fn_t,
    pub priv_0: *mut core::ffi::c_void,
}

pub type aom_rc_funcs_t = aom_rc_funcs;

// ---- aom/aom_external_partition.h ----

pub const AOM_EXT_PART_ABI_VERSION: i32 = 8;

pub type aom_ext_part_model_t = *mut core::ffi::c_void;

pub type aom_ext_part_decision_mode = u32;

pub const AOM_EXT_PART_WHOLE_TREE: aom_ext_part_decision_mode = 0;
pub const AOM_EXT_PART_RECURSIVE: aom_ext_part_decision_mode = 1;

pub type aom_ext_part_decision_mode_t = aom_ext_part_decision_mode;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_ext_part_config {
    pub superblock_size: i32,
}

pub type aom_ext_part_config_t = aom_ext_part_config;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_partition_features_before_none {
    pub f: [f32; 17],
    pub f_part2: [f32; 25],
}

pub type aom_partition_features_before_none_t = aom_partition_features_before_none;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_partition_features_none {
    pub f: [f32; 4],
    pub f_terminate: [f32; 28],
}

pub type aom_partition_features_none_t = aom_partition_features_none;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_partition_features_split {
    pub f_terminate: [f32; 31],
    pub f_prune_rect: [f32; 9],
}

pub type aom_partition_features_split_t = aom_partition_features_split;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_partition_features_rect {
    pub f: [f32; 10],
}

pub type aom_partition_features_rect_t = aom_partition_features_rect;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_partition_features_ab {
    pub f: [f32; 18],
}

pub type aom_partition_features_ab_t = aom_partition_features_ab;

pub const AOM_EXT_PART_FEATURE_BEFORE_NONE: AOM_EXT_PART_FEATURE_ID = 0;
pub const AOM_EXT_PART_FEATURE_BEFORE_NONE_PART2: AOM_EXT_PART_FEATURE_ID = 1;
pub const AOM_EXT_PART_FEATURE_AFTER_NONE: AOM_EXT_PART_FEATURE_ID = 2;
pub const AOM_EXT_PART_FEATURE_AFTER_NONE_PART2: AOM_EXT_PART_FEATURE_ID = 3;
pub const AOM_EXT_PART_FEATURE_AFTER_SPLIT: AOM_EXT_PART_FEATURE_ID = 4;
pub const AOM_EXT_PART_FEATURE_AFTER_SPLIT_PART2: AOM_EXT_PART_FEATURE_ID = 5;
pub const AOM_EXT_PART_FEATURE_AFTER_RECT: AOM_EXT_PART_FEATURE_ID = 6;
pub const AOM_EXT_PART_FEATURE_AFTER_AB: AOM_EXT_PART_FEATURE_ID = 7;

pub type AOM_EXT_PART_FEATURE_ID = u32;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_sb_tpl_features {
    pub available: i32,
    pub tpl_unit_length: i32,
    pub num_units: i32,
    pub intra_cost: [i64; 64],
    pub inter_cost: [i64; 64],
    pub mc_dep_cost: [i64; 64],
}

pub type aom_sb_tpl_features_t = aom_sb_tpl_features;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_sb_simple_motion_features {
    pub unit_length: i32,
    pub num_units: i32,
    pub block_sse: [i32; 64],
    pub block_var: [i32; 64],
}

pub type aom_sb_simple_motion_features_t = aom_sb_simple_motion_features;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_sb_features {
    pub motion_features: aom_sb_simple_motion_features_t,
    pub tpl_features: aom_sb_tpl_features_t,
}

pub type aom_sb_features_t = aom_sb_features;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_partition_features {
    pub id: AOM_EXT_PART_FEATURE_ID,
    pub before_part_none: aom_partition_features_before_none_t,
    pub after_part_none: aom_partition_features_none_t,
    pub after_part_split: aom_partition_features_split_t,
    pub after_part_rect: aom_partition_features_rect_t,
    pub after_part_ab: aom_partition_features_ab_t,
    pub sb_features: aom_sb_features_t,
    pub mi_row: i32,
    pub mi_col: i32,
    pub frame_width: i32,
    pub frame_height: i32,
    pub block_size: i32,
    pub valid_partition_types: i32,
    pub update_type: i32,
    pub qindex: i32,
    pub rdmult: i32,
    pub pyramid_level: i32,
    pub has_above_block: i32,
    pub above_block_width: i32,
    pub above_block_height: i32,
    pub has_left_block: i32,
    pub left_block_width: i32,
    pub left_block_height: i32,
    pub block_sse: u32,
    pub block_var: u32,
    pub sub_block_sse: [u32; 4],
    pub sub_block_var: [u32; 4],
    pub horz_block_sse: [u32; 2],
    pub horz_block_var: [u32; 2],
    pub vert_block_sse: [u32; 2],
    pub vert_block_var: [u32; 2],
    pub tpl_intra_cost: i64,
    pub tpl_inter_cost: i64,
    pub tpl_mc_dep_cost: i64,
}

pub type aom_partition_features_t = aom_partition_features;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_partition_decision {
    pub is_final_decision: i32,
    pub num_nodes: i32,
    pub partition_decision: [i32; 2048],
    pub current_decision: i32,
    pub terminate_partition_search: i32,
    pub partition_none_allowed: i32,
    pub partition_rect_allowed: [i32; 2],
    pub do_rectangular_split: i32,
    pub do_square_split: i32,
    pub prune_rect_part: [i32; 2],
    pub horza_partition_allowed: i32,
    pub horzb_partition_allowed: i32,
    pub verta_partition_allowed: i32,
    pub vertb_partition_allowed: i32,
    pub partition_horz4_allowed: i32,
    pub partition_vert4_allowed: i32,
}

pub type aom_partition_decision_t = aom_partition_decision;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_partition_stats {
    pub rate: i32,
    pub dist: i64,
    pub rdcost: i64,
}

pub type aom_partition_stats_t = aom_partition_stats;

pub type aom_ext_part_status = u32;

pub const AOM_EXT_PART_OK: aom_ext_part_status = 0;
pub const AOM_EXT_PART_ERROR: aom_ext_part_status = 1;
pub const AOM_EXT_PART_TEST: aom_ext_part_status = 2;

pub type aom_ext_part_status_t = aom_ext_part_status;

pub type aom_ext_part_create_model_fn_t = Option<
    unsafe extern "C-unwind" fn(
        *mut core::ffi::c_void,
        *const aom_ext_part_config_t,
        *mut aom_ext_part_model_t,
    ) -> aom_ext_part_status_t,
>;

pub type aom_ext_part_send_features_fn_t = Option<
    unsafe extern "C-unwind" fn(
        aom_ext_part_model_t,
        *const aom_partition_features_t,
    ) -> aom_ext_part_status_t,
>;

pub type aom_ext_part_get_decision_fn_t = Option<
    unsafe extern "C-unwind" fn(
        aom_ext_part_model_t,
        *mut aom_partition_decision_t,
    ) -> aom_ext_part_status_t,
>;

pub type aom_ext_part_send_partition_stats_fn_t = Option<
    unsafe extern "C-unwind" fn(
        aom_ext_part_model_t,
        *const aom_partition_stats_t,
    ) -> aom_ext_part_status_t,
>;

pub type aom_ext_part_delete_model_fn_t =
    Option<unsafe extern "C-unwind" fn(aom_ext_part_model_t) -> aom_ext_part_status_t>;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_ext_part_funcs {
    pub create_model: aom_ext_part_create_model_fn_t,
    pub send_features: aom_ext_part_send_features_fn_t,
    pub get_partition_decision: aom_ext_part_get_decision_fn_t,
    pub send_partition_stats: aom_ext_part_send_partition_stats_fn_t,
    pub delete_model: aom_ext_part_delete_model_fn_t,
    pub decision_mode: aom_ext_part_decision_mode_t,
    pub priv_0: *mut core::ffi::c_void,
}

pub type aom_ext_part_funcs_t = aom_ext_part_funcs;

// ---- aom/aom_frame_buffer.h ----

pub const AOM_MAXIMUM_WORK_BUFFERS: i32 = 8;
pub const AOM_MAXIMUM_REF_BUFFERS: i32 = 8;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_codec_frame_buffer {
    pub data: *mut u8,
    pub size: usize,
    pub priv_0: *mut core::ffi::c_void,
}

pub type aom_codec_frame_buffer_t = aom_codec_frame_buffer;

pub type aom_get_frame_buffer_cb_fn_t = Option<
    unsafe extern "C-unwind" fn(
        *mut core::ffi::c_void,
        usize,
        *mut aom_codec_frame_buffer_t,
    ) -> i32,
>;

pub type aom_release_frame_buffer_cb_fn_t = Option<
    unsafe extern "C-unwind" fn(*mut core::ffi::c_void, *mut aom_codec_frame_buffer_t) -> i32,
>;

// ---- aom/aom_image.h ----

pub const AOM_IMAGE_ABI_VERSION: i32 = 9;
pub const AOM_IMG_FMT_PLANAR: i32 = 0x100;
pub const AOM_IMG_FMT_UV_FLIP: i32 = 0x200;
pub const AOM_IMG_FMT_HIGHBITDEPTH: i32 = 0x800;

pub type aom_img_fmt = u32;

pub const AOM_IMG_FMT_NONE: aom_img_fmt = 0;
pub const AOM_IMG_FMT_YV12: aom_img_fmt = 769;
pub const AOM_IMG_FMT_I420: aom_img_fmt = 258;
pub const AOM_IMG_FMT_AOMYV12: aom_img_fmt = 771;
pub const AOM_IMG_FMT_AOMI420: aom_img_fmt = 260;
pub const AOM_IMG_FMT_I422: aom_img_fmt = 261;
pub const AOM_IMG_FMT_I444: aom_img_fmt = 262;
pub const AOM_IMG_FMT_NV12: aom_img_fmt = 263;
pub const AOM_IMG_FMT_I42016: aom_img_fmt = 2306;
pub const AOM_IMG_FMT_YV1216: aom_img_fmt = 2817;
pub const AOM_IMG_FMT_I42216: aom_img_fmt = 2309;
pub const AOM_IMG_FMT_I44416: aom_img_fmt = 2310;

pub type aom_img_fmt_t = aom_img_fmt;

pub type aom_color_primaries = u32;

pub const AOM_CICP_CP_RESERVED_0: aom_color_primaries = 0;
pub const AOM_CICP_CP_BT_709: aom_color_primaries = 1;
pub const AOM_CICP_CP_UNSPECIFIED: aom_color_primaries = 2;
pub const AOM_CICP_CP_RESERVED_3: aom_color_primaries = 3;
pub const AOM_CICP_CP_BT_470_M: aom_color_primaries = 4;
pub const AOM_CICP_CP_BT_470_B_G: aom_color_primaries = 5;
pub const AOM_CICP_CP_BT_601: aom_color_primaries = 6;
pub const AOM_CICP_CP_SMPTE_240: aom_color_primaries = 7;
pub const AOM_CICP_CP_GENERIC_FILM: aom_color_primaries = 8;
pub const AOM_CICP_CP_BT_2020: aom_color_primaries = 9;
pub const AOM_CICP_CP_XYZ: aom_color_primaries = 10;
pub const AOM_CICP_CP_SMPTE_431: aom_color_primaries = 11;
pub const AOM_CICP_CP_SMPTE_432: aom_color_primaries = 12;
pub const AOM_CICP_CP_RESERVED_13: aom_color_primaries = 13;
pub const AOM_CICP_CP_EBU_3213: aom_color_primaries = 22;
pub const AOM_CICP_CP_RESERVED_23: aom_color_primaries = 23;

pub type aom_color_primaries_t = aom_color_primaries;

pub type aom_transfer_characteristics = u32;

pub const AOM_CICP_TC_RESERVED_0: aom_transfer_characteristics = 0;
pub const AOM_CICP_TC_BT_709: aom_transfer_characteristics = 1;
pub const AOM_CICP_TC_UNSPECIFIED: aom_transfer_characteristics = 2;
pub const AOM_CICP_TC_RESERVED_3: aom_transfer_characteristics = 3;
pub const AOM_CICP_TC_BT_470_M: aom_transfer_characteristics = 4;
pub const AOM_CICP_TC_BT_470_B_G: aom_transfer_characteristics = 5;
pub const AOM_CICP_TC_BT_601: aom_transfer_characteristics = 6;
pub const AOM_CICP_TC_SMPTE_240: aom_transfer_characteristics = 7;
pub const AOM_CICP_TC_LINEAR: aom_transfer_characteristics = 8;
pub const AOM_CICP_TC_LOG_100: aom_transfer_characteristics = 9;
pub const AOM_CICP_TC_LOG_100_SQRT10: aom_transfer_characteristics = 10;
pub const AOM_CICP_TC_IEC_61966: aom_transfer_characteristics = 11;
pub const AOM_CICP_TC_BT_1361: aom_transfer_characteristics = 12;
pub const AOM_CICP_TC_SRGB: aom_transfer_characteristics = 13;
pub const AOM_CICP_TC_BT_2020_10_BIT: aom_transfer_characteristics = 14;
pub const AOM_CICP_TC_BT_2020_12_BIT: aom_transfer_characteristics = 15;
pub const AOM_CICP_TC_SMPTE_2084: aom_transfer_characteristics = 16;
pub const AOM_CICP_TC_SMPTE_428: aom_transfer_characteristics = 17;
pub const AOM_CICP_TC_HLG: aom_transfer_characteristics = 18;
pub const AOM_CICP_TC_RESERVED_19: aom_transfer_characteristics = 19;

pub type aom_transfer_characteristics_t = aom_transfer_characteristics;

pub type aom_matrix_coefficients = u32;

pub const AOM_CICP_MC_IDENTITY: aom_matrix_coefficients = 0;
pub const AOM_CICP_MC_BT_709: aom_matrix_coefficients = 1;
pub const AOM_CICP_MC_UNSPECIFIED: aom_matrix_coefficients = 2;
pub const AOM_CICP_MC_RESERVED_3: aom_matrix_coefficients = 3;
pub const AOM_CICP_MC_FCC: aom_matrix_coefficients = 4;
pub const AOM_CICP_MC_BT_470_B_G: aom_matrix_coefficients = 5;
pub const AOM_CICP_MC_BT_601: aom_matrix_coefficients = 6;
pub const AOM_CICP_MC_SMPTE_240: aom_matrix_coefficients = 7;
pub const AOM_CICP_MC_SMPTE_YCGCO: aom_matrix_coefficients = 8;
pub const AOM_CICP_MC_BT_2020_NCL: aom_matrix_coefficients = 9;
pub const AOM_CICP_MC_BT_2020_CL: aom_matrix_coefficients = 10;
pub const AOM_CICP_MC_SMPTE_2085: aom_matrix_coefficients = 11;
pub const AOM_CICP_MC_CHROMAT_NCL: aom_matrix_coefficients = 12;
pub const AOM_CICP_MC_CHROMAT_CL: aom_matrix_coefficients = 13;
pub const AOM_CICP_MC_ICTCP: aom_matrix_coefficients = 14;
pub const AOM_CICP_MC_RESERVED_15: aom_matrix_coefficients = 15;
pub const AOM_CICP_MC_IPT_C2: aom_matrix_coefficients = 15;
pub const AOM_CICP_MC_YCGCO_RE: aom_matrix_coefficients = 16;
pub const AOM_CICP_MC_YCGCO_RO: aom_matrix_coefficients = 17;

pub type aom_matrix_coefficients_t = aom_matrix_coefficients;

pub type aom_color_range = u32;

pub const AOM_CR_STUDIO_RANGE: aom_color_range = 0;
pub const AOM_CR_FULL_RANGE: aom_color_range = 1;

pub type aom_color_range_t = aom_color_range;

pub type aom_chroma_sample_position = u32;

pub const AOM_CSP_UNKNOWN: aom_chroma_sample_position = 0;
pub const AOM_CSP_VERTICAL: aom_chroma_sample_position = 1;
pub const AOM_CSP_COLOCATED: aom_chroma_sample_position = 2;
pub const AOM_CSP_RESERVED: aom_chroma_sample_position = 3;

pub type aom_chroma_sample_position_t = aom_chroma_sample_position;

pub type aom_metadata_insert_flags = u32;

pub const AOM_MIF_NON_KEY_FRAME: aom_metadata_insert_flags = 0;
pub const AOM_MIF_KEY_FRAME: aom_metadata_insert_flags = 1;
pub const AOM_MIF_ANY_FRAME: aom_metadata_insert_flags = 2;
pub const AOM_MIF_NON_KEY_FRAME_LAYER_SPECIFIC: aom_metadata_insert_flags = 16;
pub const AOM_MIF_KEY_FRAME_LAYER_SPECIFIC: aom_metadata_insert_flags = 17;
pub const AOM_MIF_ANY_FRAME_LAYER_SPECIFIC: aom_metadata_insert_flags = 18;

pub type aom_metadata_insert_flags_t = aom_metadata_insert_flags;

pub type aom_metadata_array_t = aom_metadata_array;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_metadata {
    pub type_0: u32,
    pub payload: *mut u8,
    pub sz: usize,
    pub insert_flag: aom_metadata_insert_flags_t,
}

pub type aom_metadata_t = aom_metadata;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_image {
    pub fmt: aom_img_fmt_t,
    pub cp: aom_color_primaries_t,
    pub tc: aom_transfer_characteristics_t,
    pub mc: aom_matrix_coefficients_t,
    pub monochrome: i32,
    pub csp: aom_chroma_sample_position_t,
    pub range: aom_color_range_t,
    pub w: u32,
    pub h: u32,
    pub bit_depth: u32,
    pub d_w: u32,
    pub d_h: u32,
    pub r_w: u32,
    pub r_h: u32,
    pub x_chroma_shift: u32,
    pub y_chroma_shift: u32,
    pub planes: [*mut u8; 3],
    pub stride: [i32; 3],
    pub sz: usize,
    pub bps: i32,
    pub temporal_id: i32,
    pub spatial_id: i32,
    pub user_priv: *mut core::ffi::c_void,
    pub img_data: *mut u8,
    pub img_data_owner: i32,
    pub self_allocd: i32,
    pub metadata: *mut aom_metadata_array_t,
    pub fb_priv: *mut core::ffi::c_void,
}

pub const AOM_PLANE_PACKED: i32 = 0;
pub const AOM_PLANE_Y: i32 = 0;
pub const AOM_PLANE_U: i32 = 1;
pub const AOM_PLANE_V: i32 = 2;

pub type aom_image_t = aom_image;

// ---- aom/aom_tpl.h ----

pub const AOM_TPL_ABI_VERSION: i32 = 1;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_fullpel_mv {
    pub row: i16,
    pub col: i16,
}

pub type AOM_FULLPEL_MV = aom_fullpel_mv;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_mv {
    pub row: i16,
    pub col: i16,
}

pub type AOM_MV = aom_mv;

#[derive(Copy, Clone)]
#[repr(C)]
pub union aom_int_mv {
    pub as_int: u32,
    pub as_mv: AOM_MV,
    pub as_fullmv: AOM_FULLPEL_MV,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct AomTplBlockStats {
    pub row: i16,
    pub col: i16,
    pub srcrf_sse: i64,
    pub srcrf_dist: i64,
    pub recrf_sse: i64,
    pub recrf_dist: i64,
    pub intra_sse: i64,
    pub intra_dist: i64,
    pub cmp_recrf_dist: [i64; 2],
    pub mc_dep_rate: i64,
    pub mc_dep_dist: i64,
    pub pred_error: [i64; 7],
    pub intra_cost: i32,
    pub inter_cost: i32,
    pub srcrf_rate: i32,
    pub recrf_rate: i32,
    pub intra_rate: i32,
    pub cmp_recrf_rate: [i32; 2],
    pub mv: [aom_int_mv; 7],
    pub ref_frame_index: [i8; 2],
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct AomTplFrameStats {
    pub frame_width: i32,
    pub frame_height: i32,
    pub num_blocks: i32,
    pub block_stats_list: *mut AomTplBlockStats,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct AomTplGopStats {
    pub size: i32,
    pub frame_stats_list: *mut AomTplFrameStats,
}

// ---- aom/aomcx.h ----

pub const AOM_EFLAG_NO_REF_LAST: i32 = 1 << 16;

pub const AOM_EFLAG_NO_REF_LAST2: i32 = 1 << 17;

pub const AOM_EFLAG_NO_REF_LAST3: i32 = 1 << 18;

pub const AOM_EFLAG_NO_REF_GF: i32 = 1 << 19;

pub const AOM_EFLAG_NO_REF_ARF: i32 = 1 << 20;

pub const AOM_EFLAG_NO_REF_BWD: i32 = 1 << 21;

pub const AOM_EFLAG_NO_REF_ARF2: i32 = 1 << 22;

pub const AOM_EFLAG_NO_UPD_LAST: i32 = 1 << 23;

pub const AOM_EFLAG_NO_UPD_GF: i32 = 1 << 24;

pub const AOM_EFLAG_NO_UPD_ARF: i32 = 1 << 25;

pub const AOM_EFLAG_NO_UPD_ENTROPY: i32 = 1 << 26;

pub const AOM_EFLAG_NO_REF_FRAME_MVS: i32 = 1 << 27;

pub const AOM_EFLAG_ERROR_RESILIENT: i32 = 1 << 28;

pub const AOM_EFLAG_SET_S_FRAME: i32 = 1 << 29;

pub const AOM_EFLAG_SET_PRIMARY_REF_NONE: i32 = 1 << 30;

pub type aome_enc_control_id = u32;

pub const AOME_USE_REFERENCE: aome_enc_control_id = 7;
pub const AOME_SET_ROI_MAP: aome_enc_control_id = 8;
pub const AOME_SET_ACTIVEMAP: aome_enc_control_id = 9;
pub const AOME_SET_SCALEMODE: aome_enc_control_id = 11;
pub const AOME_SET_SPATIAL_LAYER_ID: aome_enc_control_id = 12;
pub const AOME_SET_CPUUSED: aome_enc_control_id = 13;
pub const AOME_SET_ENABLEAUTOALTREF: aome_enc_control_id = 14;
pub const AOME_SET_SHARPNESS: aome_enc_control_id = 16;
pub const AOME_SET_STATIC_THRESHOLD: aome_enc_control_id = 17;
pub const AOME_GET_LAST_QUANTIZER: aome_enc_control_id = 19;
pub const AOME_GET_LAST_QUANTIZER_64: aome_enc_control_id = 20;
pub const AOME_SET_ARNR_MAXFRAMES: aome_enc_control_id = 21;
pub const AOME_SET_ARNR_STRENGTH: aome_enc_control_id = 22;
pub const AOME_SET_TUNING: aome_enc_control_id = 24;
pub const AOME_SET_CQ_LEVEL: aome_enc_control_id = 25;
pub const AOME_SET_MAX_INTRA_BITRATE_PCT: aome_enc_control_id = 26;
pub const AOME_SET_NUMBER_SPATIAL_LAYERS: aome_enc_control_id = 27;
pub const AV1E_SET_MAX_INTER_BITRATE_PCT: aome_enc_control_id = 28;
pub const AV1E_SET_GF_CBR_BOOST_PCT: aome_enc_control_id = 29;
pub const AV1E_SET_LOSSLESS: aome_enc_control_id = 31;
pub const AV1E_SET_ROW_MT: aome_enc_control_id = 32;
pub const AV1E_SET_TILE_COLUMNS: aome_enc_control_id = 33;
pub const AV1E_SET_TILE_ROWS: aome_enc_control_id = 34;
pub const AV1E_SET_ENABLE_TPL_MODEL: aome_enc_control_id = 35;
pub const AV1E_SET_ENABLE_KEYFRAME_FILTERING: aome_enc_control_id = 36;
pub const AV1E_SET_FRAME_PARALLEL_DECODING: aome_enc_control_id = 37;
pub const AV1E_SET_ERROR_RESILIENT_MODE: aome_enc_control_id = 38;
pub const AV1E_SET_S_FRAME_MODE: aome_enc_control_id = 39;
pub const AV1E_SET_AQ_MODE: aome_enc_control_id = 40;
pub const AV1E_SET_FRAME_PERIODIC_BOOST: aome_enc_control_id = 41;
pub const AV1E_SET_NOISE_SENSITIVITY: aome_enc_control_id = 42;
pub const AV1E_SET_TUNE_CONTENT: aome_enc_control_id = 43;
pub const AV1E_SET_CDF_UPDATE_MODE: aome_enc_control_id = 44;
pub const AV1E_SET_COLOR_PRIMARIES: aome_enc_control_id = 45;
pub const AV1E_SET_TRANSFER_CHARACTERISTICS: aome_enc_control_id = 46;
pub const AV1E_SET_MATRIX_COEFFICIENTS: aome_enc_control_id = 47;
pub const AV1E_SET_CHROMA_SAMPLE_POSITION: aome_enc_control_id = 48;
pub const AV1E_SET_MIN_GF_INTERVAL: aome_enc_control_id = 49;
pub const AV1E_SET_MAX_GF_INTERVAL: aome_enc_control_id = 50;
pub const AV1E_GET_ACTIVEMAP: aome_enc_control_id = 51;
pub const AV1E_SET_COLOR_RANGE: aome_enc_control_id = 52;
pub const AV1E_SET_RENDER_SIZE: aome_enc_control_id = 53;
pub const AV1E_SET_TARGET_SEQ_LEVEL_IDX: aome_enc_control_id = 54;
pub const AV1E_GET_SEQ_LEVEL_IDX: aome_enc_control_id = 55;
pub const AV1E_SET_SUPERBLOCK_SIZE: aome_enc_control_id = 56;
pub const AOME_SET_ENABLEAUTOBWDREF: aome_enc_control_id = 57;
pub const AV1E_SET_ENABLE_CDEF: aome_enc_control_id = 58;
pub const AV1E_SET_ENABLE_RESTORATION: aome_enc_control_id = 59;
pub const AV1E_SET_FORCE_VIDEO_MODE: aome_enc_control_id = 60;
pub const AV1E_SET_ENABLE_OBMC: aome_enc_control_id = 61;
pub const AV1E_SET_DISABLE_TRELLIS_QUANT: aome_enc_control_id = 62;
pub const AV1E_SET_ENABLE_QM: aome_enc_control_id = 63;
pub const AV1E_SET_QM_MIN: aome_enc_control_id = 64;
pub const AV1E_SET_QM_MAX: aome_enc_control_id = 65;
pub const AV1E_SET_QM_Y: aome_enc_control_id = 66;
pub const AV1E_SET_QM_U: aome_enc_control_id = 67;
pub const AV1E_SET_QM_V: aome_enc_control_id = 68;
pub const AV1E_SET_NUM_TG: aome_enc_control_id = 70;
pub const AV1E_SET_MTU: aome_enc_control_id = 71;
pub const AV1E_SET_ENABLE_RECT_PARTITIONS: aome_enc_control_id = 73;
pub const AV1E_SET_ENABLE_AB_PARTITIONS: aome_enc_control_id = 74;
pub const AV1E_SET_ENABLE_1TO4_PARTITIONS: aome_enc_control_id = 75;
pub const AV1E_SET_MIN_PARTITION_SIZE: aome_enc_control_id = 76;
pub const AV1E_SET_MAX_PARTITION_SIZE: aome_enc_control_id = 77;
pub const AV1E_SET_ENABLE_INTRA_EDGE_FILTER: aome_enc_control_id = 78;
pub const AV1E_SET_ENABLE_ORDER_HINT: aome_enc_control_id = 79;
pub const AV1E_SET_ENABLE_TX64: aome_enc_control_id = 80;
pub const AV1E_SET_ENABLE_FLIP_IDTX: aome_enc_control_id = 81;
pub const AV1E_SET_ENABLE_RECT_TX: aome_enc_control_id = 82;
pub const AV1E_SET_ENABLE_DIST_WTD_COMP: aome_enc_control_id = 83;
pub const AV1E_SET_ENABLE_REF_FRAME_MVS: aome_enc_control_id = 84;
pub const AV1E_SET_ALLOW_REF_FRAME_MVS: aome_enc_control_id = 85;
pub const AV1E_SET_ENABLE_DUAL_FILTER: aome_enc_control_id = 86;
pub const AV1E_SET_ENABLE_CHROMA_DELTAQ: aome_enc_control_id = 87;
pub const AV1E_SET_ENABLE_MASKED_COMP: aome_enc_control_id = 88;
pub const AV1E_SET_ENABLE_ONESIDED_COMP: aome_enc_control_id = 89;
pub const AV1E_SET_ENABLE_INTERINTRA_COMP: aome_enc_control_id = 90;
pub const AV1E_SET_ENABLE_SMOOTH_INTERINTRA: aome_enc_control_id = 91;
pub const AV1E_SET_ENABLE_DIFF_WTD_COMP: aome_enc_control_id = 92;
pub const AV1E_SET_ENABLE_INTERINTER_WEDGE: aome_enc_control_id = 93;
pub const AV1E_SET_ENABLE_INTERINTRA_WEDGE: aome_enc_control_id = 94;
pub const AV1E_SET_ENABLE_GLOBAL_MOTION: aome_enc_control_id = 95;
pub const AV1E_SET_ENABLE_WARPED_MOTION: aome_enc_control_id = 96;
pub const AV1E_SET_ALLOW_WARPED_MOTION: aome_enc_control_id = 97;
pub const AV1E_SET_ENABLE_FILTER_INTRA: aome_enc_control_id = 98;
pub const AV1E_SET_ENABLE_SMOOTH_INTRA: aome_enc_control_id = 99;
pub const AV1E_SET_ENABLE_PAETH_INTRA: aome_enc_control_id = 100;
pub const AV1E_SET_ENABLE_CFL_INTRA: aome_enc_control_id = 101;
pub const AV1E_SET_ENABLE_SUPERRES: aome_enc_control_id = 102;
pub const AV1E_SET_ENABLE_OVERLAY: aome_enc_control_id = 103;
pub const AV1E_SET_ENABLE_PALETTE: aome_enc_control_id = 104;
pub const AV1E_SET_ENABLE_INTRABC: aome_enc_control_id = 105;
pub const AV1E_SET_ENABLE_ANGLE_DELTA: aome_enc_control_id = 106;
pub const AV1E_SET_DELTAQ_MODE: aome_enc_control_id = 107;
pub const AV1E_SET_DELTALF_MODE: aome_enc_control_id = 108;
pub const AV1E_SET_SINGLE_TILE_DECODING: aome_enc_control_id = 109;
pub const AV1E_ENABLE_MOTION_VECTOR_UNIT_TEST: aome_enc_control_id = 110;
pub const AV1E_SET_TIMING_INFO_TYPE: aome_enc_control_id = 111;
pub const AV1E_SET_FILM_GRAIN_TEST_VECTOR: aome_enc_control_id = 112;
pub const AV1E_SET_FILM_GRAIN_TABLE: aome_enc_control_id = 113;
pub const AV1E_SET_DENOISE_NOISE_LEVEL: aome_enc_control_id = 114;
pub const AV1E_SET_DENOISE_BLOCK_SIZE: aome_enc_control_id = 115;
pub const AV1E_SET_CHROMA_SUBSAMPLING_X: aome_enc_control_id = 116;
pub const AV1E_SET_CHROMA_SUBSAMPLING_Y: aome_enc_control_id = 117;
pub const AV1E_SET_REDUCED_TX_TYPE_SET: aome_enc_control_id = 118;
pub const AV1E_SET_INTRA_DCT_ONLY: aome_enc_control_id = 119;
pub const AV1E_SET_INTER_DCT_ONLY: aome_enc_control_id = 120;
pub const AV1E_SET_INTRA_DEFAULT_TX_ONLY: aome_enc_control_id = 121;
pub const AV1E_SET_QUANT_B_ADAPT: aome_enc_control_id = 122;
pub const AV1E_SET_GF_MAX_PYRAMID_HEIGHT: aome_enc_control_id = 123;
pub const AV1E_SET_MAX_REFERENCE_FRAMES: aome_enc_control_id = 124;
pub const AV1E_SET_REDUCED_REFERENCE_SET: aome_enc_control_id = 125;
pub const AV1E_SET_COEFF_COST_UPD_FREQ: aome_enc_control_id = 126;
pub const AV1E_SET_MODE_COST_UPD_FREQ: aome_enc_control_id = 127;
pub const AV1E_SET_MV_COST_UPD_FREQ: aome_enc_control_id = 128;
pub const AV1E_SET_TIER_MASK: aome_enc_control_id = 129;
pub const AV1E_SET_MIN_CR: aome_enc_control_id = 130;
pub const AV1E_SET_SVC_LAYER_ID: aome_enc_control_id = 131;
pub const AV1E_SET_SVC_PARAMS: aome_enc_control_id = 132;
pub const AV1E_SET_SVC_REF_FRAME_CONFIG: aome_enc_control_id = 133;
pub const AV1E_SET_VMAF_MODEL_PATH: aome_enc_control_id = 134;
pub const AV1E_ENABLE_EXT_TILE_DEBUG: aome_enc_control_id = 135;
pub const AV1E_ENABLE_SB_MULTIPASS_UNIT_TEST: aome_enc_control_id = 136;
pub const AV1E_SET_GF_MIN_PYRAMID_HEIGHT: aome_enc_control_id = 137;
pub const AV1E_SET_VBR_CORPUS_COMPLEXITY_LAP: aome_enc_control_id = 138;
pub const AV1E_GET_BASELINE_GF_INTERVAL: aome_enc_control_id = 139;
pub const AV1E_SET_ENABLE_DNL_DENOISING: aome_enc_control_id = 140;
pub const AV1E_SET_ENABLE_DIAGONAL_INTRA: aome_enc_control_id = 141;
pub const AV1E_SET_DV_COST_UPD_FREQ: aome_enc_control_id = 142;
pub const AV1E_SET_PARTITION_INFO_PATH: aome_enc_control_id = 143;
pub const AV1E_SET_EXTERNAL_PARTITION: aome_enc_control_id = 144;
pub const AV1E_SET_ENABLE_DIRECTIONAL_INTRA: aome_enc_control_id = 145;
pub const AV1E_SET_ENABLE_TX_SIZE_SEARCH: aome_enc_control_id = 146;
pub const AV1E_SET_SVC_REF_FRAME_COMP_PRED: aome_enc_control_id = 147;
pub const AV1E_SET_DELTAQ_STRENGTH: aome_enc_control_id = 148;
pub const AV1E_SET_LOOPFILTER_CONTROL: aome_enc_control_id = 149;
pub const AOME_GET_LOOPFILTER_LEVEL: aome_enc_control_id = 150;
pub const AV1E_SET_AUTO_INTRA_TOOLS_OFF: aome_enc_control_id = 151;
pub const AV1E_SET_RTC_EXTERNAL_RC: aome_enc_control_id = 152;
pub const AV1E_SET_FP_MT: aome_enc_control_id = 153;
pub const AV1E_SET_FP_MT_UNIT_TEST: aome_enc_control_id = 154;
pub const AV1E_GET_TARGET_SEQ_LEVEL_IDX: aome_enc_control_id = 155;
pub const AV1E_GET_NUM_OPERATING_POINTS: aome_enc_control_id = 156;
pub const AV1E_SET_SKIP_POSTPROC_FILTERING: aome_enc_control_id = 157;
pub const AV1E_ENABLE_SB_QP_SWEEP: aome_enc_control_id = 158;
pub const AV1E_SET_QUANTIZER_ONE_PASS: aome_enc_control_id = 159;
pub const AV1E_ENABLE_RATE_GUIDE_DELTAQ: aome_enc_control_id = 160;
pub const AV1E_SET_RATE_DISTRIBUTION_INFO: aome_enc_control_id = 161;
pub const AV1E_GET_LUMA_CDEF_STRENGTH: aome_enc_control_id = 162;
pub const AV1E_SET_BITRATE_ONE_PASS_CBR: aome_enc_control_id = 163;
pub const AV1E_SET_MAX_CONSEC_FRAME_DROP_CBR: aome_enc_control_id = 164;
pub const AV1E_SET_SVC_FRAME_DROP_MODE: aome_enc_control_id = 165;
pub const AV1E_SET_AUTO_TILES: aome_enc_control_id = 166;
pub const AV1E_GET_HIGH_MOTION_CONTENT_SCREEN_RTC: aome_enc_control_id = 167;
pub const AV1E_SET_POSTENCODE_DROP_RTC: aome_enc_control_id = 168;
pub const AV1E_SET_MAX_CONSEC_FRAME_DROP_MS_CBR: aome_enc_control_id = 169;
pub const AV1E_SET_ENABLE_LOW_COMPLEXITY_DECODE: aome_enc_control_id = 170;
pub const AV1E_SET_SCREEN_CONTENT_DETECTION_MODE: aome_enc_control_id = 171;
pub const AV1E_SET_ENABLE_ADAPTIVE_SHARPNESS: aome_enc_control_id = 172;
pub const AV1E_SET_EXTERNAL_RATE_CONTROL: aome_enc_control_id = 173;
pub const AV1E_GET_GOP_INFO: aome_enc_control_id = 174;
pub const AOME_SET_VALIDATE_HBD_INPUT: aome_enc_control_id = 175;
pub const AV1E_SET_MODE_REF_DELTA_ENABLED: aome_enc_control_id = 176;

pub type aom_scaling_mode_1d = u32;

pub const AOME_NORMAL: aom_scaling_mode_1d = 0;
pub const AOME_FOURFIVE: aom_scaling_mode_1d = 1;
pub const AOME_THREEFIVE: aom_scaling_mode_1d = 2;
pub const AOME_THREEFOUR: aom_scaling_mode_1d = 3;
pub const AOME_ONEFOUR: aom_scaling_mode_1d = 4;
pub const AOME_ONEEIGHT: aom_scaling_mode_1d = 5;
pub const AOME_ONETWO: aom_scaling_mode_1d = 6;
pub const AOME_TWOTHREE: aom_scaling_mode_1d = 7;
pub const AOME_ONETHREE: aom_scaling_mode_1d = 8;

pub type AOM_SCALING_MODE = aom_scaling_mode_1d;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_roi_map {
    pub enabled: u8,
    pub roi_map: *mut u8,
    pub rows: u32,
    pub cols: u32,
    pub delta_q: [i32; 8],
    pub delta_lf: [i32; 8],
    pub skip: [i32; 8],
    pub ref_frame: [i32; 8],
    pub delta_qp_enabled: i32,
    pub reference_enabled: i32,
    pub rdmult_delta_qp: i32,
}

pub type aom_roi_map_t = aom_roi_map;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_active_map {
    pub active_map: *mut u8,
    pub rows: u32,
    pub cols: u32,
}

pub type aom_active_map_t = aom_active_map;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_scaling_mode {
    pub h_scaling_mode: AOM_SCALING_MODE,
    pub v_scaling_mode: AOM_SCALING_MODE,
}

pub type aom_scaling_mode_t = aom_scaling_mode;

pub const AOM_CONTENT_DEFAULT: aom_tune_content = 0;
pub const AOM_CONTENT_SCREEN: aom_tune_content = 1;
pub const AOM_CONTENT_FILM: aom_tune_content = 2;
pub const AOM_CONTENT_INVALID: aom_tune_content = 3;

pub type aom_tune_content = u32;

pub const AOM_SCREEN_DETECTION_STANDARD: aom_screen_detection_mode = 1;
pub const AOM_SCREEN_DETECTION_ANTIALIASING_AWARE: aom_screen_detection_mode = 2;

pub type aom_screen_detection_mode = u32;

pub const AOM_TIMING_UNSPECIFIED: aom_timing_info_type_t = 0;
pub const AOM_TIMING_EQUAL: aom_timing_info_type_t = 1;
pub const AOM_TIMING_DEC_MODEL: aom_timing_info_type_t = 2;

pub type aom_timing_info_type_t = u32;

pub const AOM_TUNE_PSNR: aom_tune_metric = 0;
pub const AOM_TUNE_SSIM: aom_tune_metric = 1;
pub const AOM_TUNE_VMAF_WITH_PREPROCESSING: aom_tune_metric = 4;
pub const AOM_TUNE_VMAF_WITHOUT_PREPROCESSING: aom_tune_metric = 5;
pub const AOM_TUNE_VMAF_MAX_GAIN: aom_tune_metric = 6;
pub const AOM_TUNE_VMAF_NEG_MAX_GAIN: aom_tune_metric = 7;
pub const AOM_TUNE_BUTTERAUGLI: aom_tune_metric = 8;
pub const AOM_TUNE_VMAF_SALIENCY_MAP: aom_tune_metric = 9;
pub const AOM_TUNE_IQ: aom_tune_metric = 10;
pub const AOM_TUNE_SSIMULACRA2: aom_tune_metric = 11;

pub type aom_tune_metric = u32;

pub const AOM_DIST_METRIC_PSNR: aom_dist_metric = 0;
pub const AOM_DIST_METRIC_QM_PSNR: aom_dist_metric = 1;

pub type aom_dist_metric = u32;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_svc_layer_id {
    pub spatial_layer_id: i32,
    pub temporal_layer_id: i32,
}

pub type aom_svc_layer_id_t = aom_svc_layer_id;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_svc_params {
    pub number_spatial_layers: i32,
    pub number_temporal_layers: i32,
    pub max_quantizers: [i32; 32],
    pub min_quantizers: [i32; 32],
    pub scaling_factor_num: [i32; 4],
    pub scaling_factor_den: [i32; 4],
    pub layer_target_bitrate: [i32; 32],
    pub framerate_factor: [i32; 8],
}

pub type aom_svc_params_t = aom_svc_params;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_svc_ref_frame_config {
    pub reference: [i32; 7],
    pub ref_idx: [i32; 7],
    pub refresh: [i32; 8],
}

pub type aom_svc_ref_frame_config_t = aom_svc_ref_frame_config;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_svc_ref_frame_comp_pred {
    pub use_comp_pred: [i32; 3],
}

pub type aom_svc_ref_frame_comp_pred_t = aom_svc_ref_frame_comp_pred;

pub const AOM_LAYER_DROP: AOM_SVC_FRAME_DROP_MODE = 0;
pub const AOM_FULL_SUPERFRAME_DROP: AOM_SVC_FRAME_DROP_MODE = 1;

pub type AOM_SVC_FRAME_DROP_MODE = u32;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_gop_info {
    pub gop_size: i32,
    pub coding_index: [i32; 250],
    pub display_index: [i32; 250],
    pub layer_depth: [i32; 250],
}

pub type aom_gop_info_t = aom_gop_info;

// ---- aom/aomdx.h ----

#[derive(Copy, Clone)]
#[repr(C)]
pub struct Av1DecodeReturn {
    pub buf: *const u8,
    pub idx: i32,
    pub show_existing: i32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_tile_data {
    pub coded_tile_data_size: usize,
    pub coded_tile_data: *const core::ffi::c_void,
    pub extra_size: usize,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_tile_info {
    pub tile_columns: i32,
    pub tile_rows: i32,
    pub tile_widths: [i32; 64],
    pub tile_heights: [i32; 64],
    pub num_tile_groups: i32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_still_picture_info {
    pub is_still_picture: i32,
    pub is_reduced_still_picture_hdr: i32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_s_frame_info {
    pub is_s_frame: i32,
    pub is_s_frame_at_altref: i32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_screen_content_tools_info {
    pub allow_screen_content_tools: i32,
    pub allow_intrabc: i32,
    pub force_integer_mv: i32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct av1_ext_ref_frame {
    pub img: *mut aom_image_t,
    pub num: i32,
}

pub type av1_ext_ref_frame_t = av1_ext_ref_frame;

pub type aom_dec_control_id = u32;

pub const AOMD_GET_LAST_REF_UPDATES: aom_dec_control_id = 256;
pub const AOMD_GET_FRAME_CORRUPTED: aom_dec_control_id = 257;
pub const AOMD_GET_LAST_REF_USED: aom_dec_control_id = 258;
pub const AV1D_GET_FRAME_SIZE: aom_dec_control_id = 259;
pub const AV1D_GET_DISPLAY_SIZE: aom_dec_control_id = 260;
pub const AV1D_GET_BIT_DEPTH: aom_dec_control_id = 261;
pub const AV1D_GET_IMG_FORMAT: aom_dec_control_id = 262;
pub const AV1D_GET_TILE_SIZE: aom_dec_control_id = 263;
pub const AV1D_GET_TILE_COUNT: aom_dec_control_id = 264;
pub const AV1_SET_BYTE_ALIGNMENT: aom_dec_control_id = 265;
pub const AV1_INVERT_TILE_DECODE_ORDER: aom_dec_control_id = 266;
pub const AV1_SET_SKIP_LOOP_FILTER: aom_dec_control_id = 267;
pub const AV1_GET_ACCOUNTING: aom_dec_control_id = 268;
pub const AOMD_GET_LAST_QUANTIZER: aom_dec_control_id = 269;
pub const AV1_SET_DECODE_TILE_ROW: aom_dec_control_id = 270;
pub const AV1_SET_DECODE_TILE_COL: aom_dec_control_id = 271;
pub const AV1_SET_TILE_MODE: aom_dec_control_id = 272;
pub const AV1D_GET_FRAME_HEADER_INFO: aom_dec_control_id = 273;
pub const AV1D_GET_TILE_DATA: aom_dec_control_id = 274;
pub const AV1D_SET_EXT_REF_PTR: aom_dec_control_id = 275;
pub const AV1D_EXT_TILE_DEBUG: aom_dec_control_id = 276;
pub const AV1D_SET_ROW_MT: aom_dec_control_id = 277;
pub const AV1D_SET_IS_ANNEXB: aom_dec_control_id = 278;
pub const AV1D_SET_OPERATING_POINT: aom_dec_control_id = 279;
pub const AV1D_SET_OUTPUT_ALL_LAYERS: aom_dec_control_id = 280;
pub const AV1_SET_INSPECTION_CALLBACK: aom_dec_control_id = 281;
pub const AV1D_SET_SKIP_FILM_GRAIN: aom_dec_control_id = 282;
pub const AOMD_GET_FWD_KF_PRESENT: aom_dec_control_id = 283;
pub const AOMD_GET_FRAME_FLAGS: aom_dec_control_id = 284;
pub const AOMD_GET_ALTREF_PRESENT: aom_dec_control_id = 285;
pub const AOMD_GET_TILE_INFO: aom_dec_control_id = 286;
pub const AOMD_GET_SCREEN_CONTENT_TOOLS_INFO: aom_dec_control_id = 287;
pub const AOMD_GET_STILL_PICTURE: aom_dec_control_id = 288;
pub const AOMD_GET_SB_SIZE: aom_dec_control_id = 289;
pub const AOMD_GET_SHOW_EXISTING_FRAME_FLAG: aom_dec_control_id = 290;
pub const AOMD_GET_S_FRAME_INFO: aom_dec_control_id = 291;
pub const AOMD_GET_SHOW_FRAME_FLAG: aom_dec_control_id = 292;
pub const AOMD_GET_BASE_Q_IDX: aom_dec_control_id = 293;
pub const AOMD_GET_ORDER_HINT: aom_dec_control_id = 294;
pub const AV1D_GET_MI_INFO: aom_dec_control_id = 295;
pub const AOMD_SET_FRAME_SIZE_LIMIT: aom_dec_control_id = 296;

// ---- aom/internal/aom_codec_internal.h ----

pub const AOM_CODEC_INTERNAL_ABI_VERSION: i32 = 7;

#[repr(C)]
pub struct aom_codec_alg_priv(
    [u8; 0],
    core::marker::PhantomData<(*mut u8, core::marker::PhantomPinned)>,
);

pub type aom_codec_alg_priv_t = aom_codec_alg_priv;

pub type aom_codec_init_fn_t =
    Option<unsafe extern "C-unwind" fn(*mut aom_codec_ctx_t) -> aom_codec_err_t>;

pub type aom_codec_destroy_fn_t =
    Option<unsafe extern "C-unwind" fn(*mut aom_codec_alg_priv_t) -> aom_codec_err_t>;

pub type aom_codec_peek_si_fn_t = Option<
    unsafe extern "C-unwind" fn(*const u8, usize, *mut aom_codec_stream_info_t) -> aom_codec_err_t,
>;

pub type aom_codec_get_si_fn_t = Option<
    unsafe extern "C-unwind" fn(
        *mut aom_codec_alg_priv_t,
        *mut aom_codec_stream_info_t,
    ) -> aom_codec_err_t,
>;

pub type aom_codec_control_fn_t = Option<
    unsafe extern "C-unwind" fn(
        *mut aom_codec_alg_priv_t,
        core::ffi::VaList<'_>,
    ) -> aom_codec_err_t,
>;

pub type aom_codec_set_option_fn_t = Option<
    unsafe extern "C-unwind" fn(
        *mut aom_codec_alg_priv_t,
        *const core::ffi::c_char,
        *const core::ffi::c_char,
    ) -> aom_codec_err_t,
>;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_codec_ctrl_fn_map {
    pub ctrl_id: i32,
    pub fn_0: aom_codec_control_fn_t,
}

pub type aom_codec_ctrl_fn_map_t = aom_codec_ctrl_fn_map;

pub type aom_codec_decode_fn_t = Option<
    unsafe extern "C-unwind" fn(
        *mut aom_codec_alg_priv_t,
        *const u8,
        usize,
        *mut core::ffi::c_void,
    ) -> aom_codec_err_t,
>;

pub type aom_codec_get_frame_fn_t = Option<
    unsafe extern "C-unwind" fn(
        *mut aom_codec_alg_priv_t,
        *mut aom_codec_iter_t,
    ) -> *mut aom_image_t,
>;

pub type aom_codec_set_fb_fn_t = Option<
    unsafe extern "C-unwind" fn(
        *mut aom_codec_alg_priv_t,
        aom_get_frame_buffer_cb_fn_t,
        aom_release_frame_buffer_cb_fn_t,
        *mut core::ffi::c_void,
    ) -> aom_codec_err_t,
>;

pub type aom_codec_encode_fn_t = Option<
    unsafe extern "C-unwind" fn(
        *mut aom_codec_alg_priv_t,
        *const aom_image_t,
        aom_codec_pts_t,
        core::ffi::c_ulong,
        aom_enc_frame_flags_t,
    ) -> aom_codec_err_t,
>;

pub type aom_codec_get_cx_data_fn_t = Option<
    unsafe extern "C-unwind" fn(
        *mut aom_codec_alg_priv_t,
        *mut aom_codec_iter_t,
    ) -> *const aom_codec_cx_pkt_t,
>;

pub type aom_codec_enc_config_set_fn_t = Option<
    unsafe extern "C-unwind" fn(
        *mut aom_codec_alg_priv_t,
        *const aom_codec_enc_cfg_t,
    ) -> aom_codec_err_t,
>;

pub type aom_codec_get_global_headers_fn_t =
    Option<unsafe extern "C-unwind" fn(*mut aom_codec_alg_priv_t) -> *mut aom_fixed_buf_t>;

pub type aom_codec_get_preview_frame_fn_t =
    Option<unsafe extern "C-unwind" fn(*mut aom_codec_alg_priv_t) -> *mut aom_image_t>;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_codec_iface {
    pub name: *const core::ffi::c_char,
    pub abi_version: i32,
    pub caps: aom_codec_caps_t,
    pub init: aom_codec_init_fn_t,
    pub destroy: aom_codec_destroy_fn_t,
    pub ctrl_maps: *const aom_codec_ctrl_fn_map_t,
    pub dec: aom_codec_dec_iface,
    pub enc: aom_codec_enc_iface,
    pub set_option: aom_codec_set_option_fn_t,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_codec_dec_iface {
    pub peek_si: aom_codec_peek_si_fn_t,
    pub get_si: aom_codec_get_si_fn_t,
    pub decode: aom_codec_decode_fn_t,
    pub get_frame: aom_codec_get_frame_fn_t,
    pub set_fb_fn: aom_codec_set_fb_fn_t,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_codec_enc_iface {
    pub cfg_count: i32,
    pub cfgs: *const aom_codec_enc_cfg_t,
    pub encode: aom_codec_encode_fn_t,
    pub get_cx_data: aom_codec_get_cx_data_fn_t,
    pub cfg_set: aom_codec_enc_config_set_fn_t,
    pub get_glob_hdrs: aom_codec_get_global_headers_fn_t,
    pub get_preview: aom_codec_get_preview_frame_fn_t,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_codec_priv_enc {
    pub cx_data_dst_buf: aom_fixed_buf_t,
    pub cx_data_pad_before: u32,
    pub cx_data_pad_after: u32,
    pub cx_data_pkt: aom_codec_cx_pkt_t,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_codec_priv {
    pub err_detail: *const core::ffi::c_char,
    pub init_flags: aom_codec_flags_t,
    pub enc: aom_codec_priv_enc,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_codec_pkt_list {
    pub cnt: u32,
    pub max: u32,
    pub pkts: [aom_codec_cx_pkt; 1],
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_internal_error_info {
    pub error_code: aom_codec_err_t,
    pub has_detail: i32,
    pub detail: [core::ffi::c_char; 200],
    pub setjmp: i32,
    pub jmp: jmp_buf,
}

// ---- aom/internal/aom_image_internal.h ----

#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_metadata_array {
    pub sz: usize,
    pub metadata_array: *mut *mut aom_metadata_t,
}

pub const AOM_MIF_LAYER_SPECIFIC: i32 = 0x10;
pub const AOM_MIF_INSERT_LOCATION_MASK: i32 = 0xf;

pub type aom_alloc_img_data_cb_fn_t =
    Option<unsafe extern "C-unwind" fn(*mut core::ffi::c_void, usize) -> *mut core::ffi::c_void>;

// ---- aom_ports/arm.h ----

#[cfg(target_arch = "aarch64")]
pub const HAS_NEON: i32 = 1 << 0;

// ---- aom_ports/x86.h ----

#[cfg(target_arch = "x86_64")]
pub const HAS_MMX: i32 = 0x1;

#[cfg(target_arch = "x86_64")]
pub const HAS_SSE: i32 = 0x2;

#[cfg(target_arch = "x86_64")]
pub const HAS_SSE2: i32 = 0x4;

#[cfg(target_arch = "x86_64")]
pub const HAS_SSE3: i32 = 0x8;

#[cfg(target_arch = "x86_64")]
pub const HAS_SSSE3: i32 = 0x10;

#[cfg(target_arch = "x86_64")]
pub const HAS_SSE4_1: i32 = 0x20;

#[cfg(target_arch = "x86_64")]
pub const HAS_AVX: i32 = 0x40;

#[cfg(target_arch = "x86_64")]
pub const HAS_AVX2: i32 = 0x80;

#[cfg(target_arch = "x86_64")]
pub const HAS_SSE4_2: i32 = 0x100;

#[cfg(target_arch = "x86_64")]
pub const HAS_AVX512: i32 = 0x200;

#[cfg(target_arch = "x86_64")]
pub const MMX_BITS: u32 = (1 as u32) << 23;

#[cfg(target_arch = "x86_64")]
pub const SSE_BITS: u32 = (1 as u32) << 25;

#[cfg(target_arch = "x86_64")]
pub const SSE2_BITS: u32 = (1 as u32) << 26;

#[cfg(target_arch = "x86_64")]
pub const SSE3_BITS: u32 = (1 as u32) << 0;

#[cfg(target_arch = "x86_64")]
pub const SSSE3_BITS: u32 = (1 as u32) << 9;

#[cfg(target_arch = "x86_64")]
pub const SSE4_1_BITS: u32 = (1 as u32) << 19;

#[cfg(target_arch = "x86_64")]
pub const SSE4_2_BITS: u32 = (1 as u32) << 20;

#[cfg(target_arch = "x86_64")]
pub const AVX_BITS: u32 = (1 as u32) << 27 | (1 as u32) << 28;

#[cfg(target_arch = "x86_64")]
pub const AVX2_BITS: u32 = (1 as u32) << 5;

#[cfg(target_arch = "x86_64")]
pub const AVX512_BITS: u32 =
    (1 as u32) << 16 | (1 as u32) << 17 | (1 as u32) << 28 | (1 as u32) << 30 | (1 as u32) << 31;

#[cfg(target_arch = "x86_64")]
pub const AVX512_DL_BITS: u32 = (1 as u32) << 1
    | (1 as u32) << 6
    | (1 as u32) << 8
    | (1 as u32) << 9
    | (1 as u32) << 10
    | (1 as u32) << 11
    | (1 as u32) << 12
    | (1 as u32) << 14;

// ---- aom_mem/aom_mem.h ----

pub const AOM_MAX_ALLOCABLE_MEMORY: u64 = 8_589_934_592;

// ---- aom_mem/include/aom_mem_intrnl.h ----

pub const ADDRESS_STORAGE_SIZE: usize = ::core::mem::size_of::<usize>();

pub const DEFAULT_ALIGNMENT: usize =
    (2 as usize).wrapping_mul(::core::mem::size_of::<*mut core::ffi::c_void>() as usize);

// ---- aom_util/aom_pthread.h ----

pub const THREAD_EXIT_SUCCESS: *mut core::ffi::c_void = core::ptr::null_mut::<core::ffi::c_void>();

// ---- aom_util/aom_thread.h ----

pub const AVX_WORKER_STATUS_NOT_OK: AVxWorkerStatus = 0;
pub const AVX_WORKER_STATUS_OK: AVxWorkerStatus = 1;
pub const AVX_WORKER_STATUS_WORKING: AVxWorkerStatus = 2;

pub type AVxWorkerStatus = u32;

pub type AVxWorkerHook =
    Option<unsafe extern "C-unwind" fn(*mut core::ffi::c_void, *mut core::ffi::c_void) -> i32>;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct AVxWorkerImpl {
    pub mutex_: pthread_mutex_t,
    pub condition_: pthread_cond_t,
    pub thread_: pthread_t,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct AVxWorker {
    pub impl_: *mut AVxWorkerImpl,
    pub status_: AVxWorkerStatus,
    pub thread_name: *const core::ffi::c_char,
    pub hook: AVxWorkerHook,
    pub data1: *mut core::ffi::c_void,
    pub data2: *mut core::ffi::c_void,
    pub had_error: i32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct AVxWorkerInterface {
    pub init: Option<unsafe extern "C-unwind" fn(*mut AVxWorker) -> ()>,
    pub reset: Option<unsafe extern "C-unwind" fn(*mut AVxWorker) -> i32>,
    pub sync: Option<unsafe extern "C-unwind" fn(*mut AVxWorker) -> i32>,
    pub launch: Option<unsafe extern "C-unwind" fn(*mut AVxWorker) -> ()>,
    pub execute: Option<unsafe extern "C-unwind" fn(*mut AVxWorker) -> ()>,
    pub end: Option<unsafe extern "C-unwind" fn(*mut AVxWorker) -> ()>,
}

// ---- aom_scale/yv12config.h ----

pub const AOM_INTERP_EXTEND: i32 = 4;
pub const AOM_BORDER_IN_PIXELS: i32 = 288;
pub const AOM_ENC_ALLINTRA_BORDER: i32 = 64;
pub const AOM_DEC_BORDER_IN_PIXELS: i32 = 64;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct yv12_buffer_config_plane_buffers {
    pub y_buffer: *mut u8,
    pub u_buffer: *mut u8,
    pub v_buffer: *mut u8,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct yv12_buffer_config_plane_strides {
    pub y_stride: i32,
    pub uv_stride: i32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct yv12_buffer_config_plane_crop_heights {
    pub y_crop_height: i32,
    pub uv_crop_height: i32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct yv12_buffer_config_plane_crop_widths {
    pub y_crop_width: i32,
    pub uv_crop_width: i32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct yv12_buffer_config_plane_heights {
    pub y_height: i32,
    pub uv_height: i32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct yv12_buffer_config_plane_widths {
    pub y_width: i32,
    pub uv_width: i32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub union yv12_buffer_config_buffers {
    pub c2rust_unnamed: yv12_buffer_config_plane_buffers,
    pub buffers: [*mut u8; 3],
}

#[derive(Copy, Clone)]
#[repr(C)]
pub union yv12_buffer_config_strides {
    pub c2rust_unnamed: yv12_buffer_config_plane_strides,
    pub strides: [i32; 2],
}

#[derive(Copy, Clone)]
#[repr(C)]
pub union yv12_buffer_config_crop_heights {
    pub c2rust_unnamed: yv12_buffer_config_plane_crop_heights,
    pub crop_heights: [i32; 2],
}

#[derive(Copy, Clone)]
#[repr(C)]
pub union yv12_buffer_config_crop_widths {
    pub c2rust_unnamed: yv12_buffer_config_plane_crop_widths,
    pub crop_widths: [i32; 2],
}

#[derive(Copy, Clone)]
#[repr(C)]
pub union yv12_buffer_config_heights {
    pub c2rust_unnamed: yv12_buffer_config_plane_heights,
    pub heights: [i32; 2],
}

#[derive(Copy, Clone)]
#[repr(C)]
pub union yv12_buffer_config_widths {
    pub c2rust_unnamed: yv12_buffer_config_plane_widths,
    pub widths: [i32; 2],
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct yv12_buffer_config {
    pub c2rust_unnamed: yv12_buffer_config_widths,
    pub c2rust_unnamed_0: yv12_buffer_config_heights,
    pub c2rust_unnamed_1: yv12_buffer_config_crop_widths,
    pub c2rust_unnamed_2: yv12_buffer_config_crop_heights,
    pub c2rust_unnamed_3: yv12_buffer_config_strides,
    pub c2rust_unnamed_4: yv12_buffer_config_buffers,
    pub use_external_reference_buffers: i32,
    pub store_buf_adr: [*mut u8; 3],
    pub y_pyramid: *mut image_pyramid,
    pub corners: *mut corner_list,
    pub buffer_alloc: *mut u8,
    pub buffer_alloc_sz: usize,
    pub border: i32,
    pub frame_size: usize,
    pub subsampling_x: i32,
    pub subsampling_y: i32,
    pub bit_depth: u32,
    pub color_primaries: aom_color_primaries_t,
    pub transfer_characteristics: aom_transfer_characteristics_t,
    pub matrix_coefficients: aom_matrix_coefficients_t,
    pub monochrome: u8,
    pub chroma_sample_position: aom_chroma_sample_position_t,
    pub color_range: aom_color_range_t,
    pub render_width: i32,
    pub render_height: i32,
    pub corrupted: i32,
    pub flags: i32,
    pub metadata: *mut aom_metadata_array_t,
}

pub type YV12_BUFFER_CONFIG = yv12_buffer_config;

pub const YV12_FLAG_HIGHBITDEPTH: i32 = 8;

// ---- aom_dsp/aom_dsp_common.h ----

pub const PI: f64 = 3.141592653589793238462643383279502884f64;

pub type qm_val_t = u8;

pub const AOM_QM_BITS: i32 = 5;

pub type tran_high_t = i64;

pub type tran_low_t = i32;

// ---- aom_dsp/aom_filter.h ----

pub const FILTER_BITS: i32 = 7;
pub const SUBPEL_BITS: i32 = 4;

pub const SUBPEL_MASK: i32 = (1 << SUBPEL_BITS) - 1;

pub const SUBPEL_SHIFTS: i32 = 1 << SUBPEL_BITS;
pub const SUBPEL_TAPS: i32 = 8;
pub const SCALE_SUBPEL_BITS: i32 = 10;

pub const SCALE_SUBPEL_SHIFTS: i32 = 1 << SCALE_SUBPEL_BITS;

pub const SCALE_SUBPEL_MASK: i32 = SCALE_SUBPEL_SHIFTS - 1;

pub const SCALE_EXTRA_BITS: i32 = SCALE_SUBPEL_BITS - SUBPEL_BITS;

pub const SCALE_EXTRA_OFF: i32 = (1 << SCALE_EXTRA_BITS) / 2;

pub const RS_SUBPEL_BITS: i32 = 6;

pub const RS_SUBPEL_MASK: i32 = (1 << RS_SUBPEL_BITS) - 1;

pub const RS_SCALE_SUBPEL_BITS: i32 = 14;

pub const RS_SCALE_SUBPEL_MASK: i32 = (1 << RS_SCALE_SUBPEL_BITS) - 1;

pub const RS_SCALE_EXTRA_BITS: i32 = RS_SCALE_SUBPEL_BITS - RS_SUBPEL_BITS;

pub const RS_SCALE_EXTRA_OFF: i32 = 1 << RS_SCALE_EXTRA_BITS - 1;

pub type InterpKernel = [i16; 8];

// ---- aom_dsp/bitreader.h ----

#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_reader {
    pub buffer: *const u8,
    pub buffer_end: *const u8,
    pub buffer_len: usize,
    pub ec: od_ec_dec,
    pub allow_update_cdf: u8,
}

// ---- aom_dsp/bitreader_buffer.h ----

pub type aom_rb_error_handler = Option<unsafe extern "C-unwind" fn(*mut core::ffi::c_void) -> ()>;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_read_bit_buffer {
    pub bit_buffer: *const u8,
    pub bit_buffer_end: *const u8,
    pub bit_offset: u32,
    pub error_handler_data: *mut core::ffi::c_void,
    pub error_handler: aom_rb_error_handler,
}

// ---- aom_dsp/bitwriter.h ----

pub struct aom_writer {
    pub pos: u32,
    pub buffer: *mut u8,
    pub size: usize,
    pub ec: od_ec_enc,
    pub allow_update_cdf: u8,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct TOKEN_STATS {
    pub cost: i32,
}

// ---- aom_dsp/bitwriter_buffer.h ----

#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_write_bit_buffer {
    pub bit_buffer: *mut u8,
    pub bit_offset: u32,
}

// ---- aom_dsp/blend.h ----

pub const AOM_BLEND_A64_ROUND_BITS: i32 = 6;

pub const AOM_BLEND_A64_MAX_ALPHA: i32 = 1 << AOM_BLEND_A64_ROUND_BITS;

pub const DIFF_FACTOR_LOG2: i32 = 4;
pub const DIFF_FACTOR: i32 = 1 << DIFF_FACTOR_LOG2;

// ---- aom_dsp/entcode.h ----

pub const EC_PROB_SHIFT: i32 = 6;
pub const EC_MIN_PROB: i32 = 4;

pub type od_ec_window = u32;

pub const OD_EC_WINDOW_SIZE: i32 = ::core::mem::size_of::<od_ec_window>() as i32 * 8;

pub const OD_BITRES: i32 = 3;

// ---- aom_dsp/entdec.h ----

#[derive(Copy, Clone, Default)]
pub struct OdEcDecCore {
    pub tell_offs: i32,
    pub pos: usize,
    pub dif: od_ec_window,
    pub rng: u16,
    pub cnt: i16,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct od_ec_dec {
    pub buf: *const u8,
    pub len: usize,
    pub core: OdEcDecCore,
}

// ---- aom_dsp/entenc.h ----

pub type od_ec_enc_window = u64;

#[derive(Default)]
pub struct od_ec_enc {
    pub buf: Vec<u8>,
    pub offs: u32,
    pub low: od_ec_enc_window,
    pub rng: u16,
    pub cnt: i16,
    pub error: i32,
}

// ---- aom_dsp/fft_common.h ----

pub type aom_fft_1d_func_t = Option<unsafe extern "C-unwind" fn(*const f32, *mut f32, i32) -> ()>;

pub type aom_fft_transpose_func_t =
    Option<unsafe extern "C-unwind" fn(*const f32, *mut f32, i32) -> ()>;

pub type aom_fft_unpack_func_t =
    Option<unsafe extern "C-unwind" fn(*const f32, *mut f32, i32) -> ()>;

// ---- aom_dsp/flow_estimation/corner_detect.h ----

pub const MAX_CORNERS: i32 = 4096;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct corner_list {
    pub mutex: pthread_mutex_t,
    pub valid: bool,
    pub num_corners: i32,
    pub corners: [i32; 8192],
}

pub type CornerList = corner_list;

// ---- aom_dsp/flow_estimation/corner_match.h ----

pub const MATCH_SZ: i32 = 16;

pub const MATCH_SZ_BY2: i32 = (MATCH_SZ - 1) / 2;

pub const MATCH_SZ_SQ: i32 = MATCH_SZ * MATCH_SZ;
pub const MIN_FEATURE_VARIANCE: i32 = 1 * MATCH_SZ_SQ;

// ---- aom_dsp/flow_estimation/disflow.h ----

pub const DISFLOW_PYRAMID_LEVELS: i32 = 12;
pub const DISFLOW_PATCH_SIZE_LOG2: i32 = 3;

pub const DISFLOW_PATCH_SIZE: i32 = 1 << DISFLOW_PATCH_SIZE_LOG2;

pub const DISFLOW_PATCH_CENTER: i32 = DISFLOW_PATCH_SIZE / 2 - 1;

pub const DISFLOW_DERIV_SCALE_LOG2: i32 = 3;
pub const DISFLOW_STEP_SIZE: f64 = 1.0f64;
pub const DISFLOW_STEP_SIZE_THRESOLD: f64 = 1.0f64 / 8.0f64;
pub const DISFLOW_MAX_ITR: i32 = 4;
pub const DISFLOW_INTERP_BITS: i32 = 14;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct FlowField {
    pub buf0: *mut f64,
    pub u: *mut f64,
    pub v: *mut f64,
    pub width: i32,
    pub height: i32,
    pub stride: i32,
}

// ---- aom_dsp/flow_estimation/flow_estimation.h ----

pub const MAX_PARAMDIM: i32 = 6;
pub const IDENTITY: u32 = 0;
pub const TRANSLATION: u32 = 1;
pub const ROTZOOM: u32 = 2;
pub const AFFINE: u32 = 3;
pub const TRANS_TYPES: u32 = 4;

pub type TransformationType = u8;

pub const GLOBAL_MOTION_METHOD_FEATURE_MATCH: GlobalMotionMethod = 0;
pub const GLOBAL_MOTION_METHOD_DISFLOW: GlobalMotionMethod = 1;
pub const GLOBAL_MOTION_METHOD_LAST: GlobalMotionMethod = 1;
pub const GLOBAL_MOTION_METHODS: GlobalMotionMethod = 2;

pub type GlobalMotionMethod = u32;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct MotionModel {
    pub params: [f64; 6],
    pub inliers: *mut i32,
    pub num_inliers: i32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct Correspondence {
    pub x: f64,
    pub y: f64,
    pub rx: f64,
    pub ry: f64,
}

// ---- aom_dsp/grain_params.h ----

#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_film_grain_t {
    pub apply_grain: i32,
    pub update_parameters: i32,
    pub scaling_points_y: [[i32; 2]; 14],
    pub num_y_points: i32,
    pub scaling_points_cb: [[i32; 2]; 10],
    pub num_cb_points: i32,
    pub scaling_points_cr: [[i32; 2]; 10],
    pub num_cr_points: i32,
    pub scaling_shift: i32,
    pub ar_coeff_lag: i32,
    pub ar_coeffs_y: [i32; 24],
    pub ar_coeffs_cb: [i32; 25],
    pub ar_coeffs_cr: [i32; 25],
    pub ar_coeff_shift: i32,
    pub cb_mult: i32,
    pub cb_luma_mult: i32,
    pub cb_offset: i32,
    pub cr_mult: i32,
    pub cr_luma_mult: i32,
    pub cr_offset: i32,
    pub overlap_flag: i32,
    pub clip_to_restricted_range: i32,
    pub bit_depth: u32,
    pub chroma_scaling_from_luma: i32,
    pub grain_scale_shift: i32,
    pub random_seed: u16,
}

// ---- aom_dsp/grain_table.h ----

#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_film_grain_table_entry_t {
    pub params: aom_film_grain_t,
    pub start_time: i64,
    pub end_time: i64,
    pub next: *mut aom_film_grain_table_entry_t,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_film_grain_table_t {
    pub head: *mut aom_film_grain_table_entry_t,
    pub tail: *mut aom_film_grain_table_entry_t,
}

// ---- aom_dsp/intrapred_common.h ----

pub const SMOOTH_WEIGHT_LOG2_SCALE: i32 = 8;

// ---- aom_dsp/noise_model.h ----

#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_equation_system_t {
    pub A: *mut f64,
    pub b: *mut f64,
    pub x: *mut f64,
    pub n: i32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_noise_strength_lut_t {
    pub points: *mut [f64; 2],
    pub num_points: i32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_noise_strength_solver_t {
    pub eqns: aom_equation_system_t,
    pub min_intensity: f64,
    pub max_intensity: f64,
    pub num_bins: i32,
    pub num_equations: i32,
    pub total: f64,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_flat_block_finder_t {
    pub AtA_inv: *mut f64,
    pub A: *mut f64,
    pub num_params: i32,
    pub block_size: i32,
    pub normalization: f64,
    pub use_highbd: i32,
}

pub const AOM_NOISE_SHAPE_DIAMOND: u32 = 0;
pub const AOM_NOISE_SHAPE_SQUARE: u32 = 1;

pub type aom_noise_shape = u8;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_noise_model_params_t {
    pub shape: aom_noise_shape,
    pub lag: i32,
    pub bit_depth: i32,
    pub use_highbd: i32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_noise_state_t {
    pub eqns: aom_equation_system_t,
    pub strength_solver: aom_noise_strength_solver_t,
    pub num_observations: i32,
    pub ar_gain: f64,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_noise_model_t {
    pub params: aom_noise_model_params_t,
    pub combined_state: [aom_noise_state_t; 3],
    pub latest_state: [aom_noise_state_t; 3],
    pub coords: *mut [i32; 2],
    pub n: i32,
    pub bit_depth: i32,
}

pub const AOM_NOISE_STATUS_OK: u32 = 0;
pub const AOM_NOISE_STATUS_INVALID_ARGUMENT: u32 = 1;
pub const AOM_NOISE_STATUS_INSUFFICIENT_FLAT_BLOCKS: u32 = 2;
pub const AOM_NOISE_STATUS_DIFFERENT_NOISE_TYPE: u32 = 3;
pub const AOM_NOISE_STATUS_INTERNAL_ERROR: u32 = 4;

pub type aom_noise_status_t = u8;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_denoise_and_model_t {
    pub block_size: i32,
    pub bit_depth: i32,
    pub noise_level: f32,
    pub width: i32,
    pub height: i32,
    pub y_stride: i32,
    pub uv_stride: i32,
    pub num_blocks_w: i32,
    pub num_blocks_h: i32,
    pub noise_psd: [*mut f32; 3],
    pub denoised: [*mut u8; 3],
    pub flat_blocks: *mut u8,
    pub flat_block_finder: aom_flat_block_finder_t,
    pub noise_model: aom_noise_model_t,
}

// ---- aom_dsp/noise_util.h ----

#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_noise_tx_t {
    pub tx_block: *mut f32,
    pub temp: *mut f32,
    pub block_size: i32,
    pub fft: Option<unsafe extern "C-unwind" fn(*const f32, *mut f32, *mut f32) -> ()>,
    pub ifft: Option<unsafe extern "C-unwind" fn(*const f32, *mut f32, *mut f32) -> ()>,
}

// ---- aom_dsp/odintrin.h ----

pub const OD_DIVU_DMAX: i32 = 1024;

// ---- aom_dsp/prob.h ----

pub type aom_cdf_prob = u16;

pub const CDF_PROB_BITS: i32 = 15;
pub const CDF_PROB_TOP: i32 = 1 << CDF_PROB_BITS;

// ---- aom_dsp/psnr.h ----

pub const MAX_PSNR: f64 = 100.0f64;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct PSNR_STATS {
    pub psnr: [f64; 4],
    pub sse: [u64; 4],
    pub samples: [u32; 4],
    pub psnr_hbd: [f64; 4],
    pub sse_hbd: [u64; 4],
    pub samples_hbd: [u32; 4],
}

// ---- aom_dsp/pyramid.h ----

pub const PYRAMID_PADDING: i32 = 16;
pub const PYRAMID_ALIGNMENT: i32 = 32;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct PyramidLayer {
    pub buffer: *mut u8,
    pub width: i32,
    pub height: i32,
    pub stride: i32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct image_pyramid {
    pub mutex: pthread_mutex_t,
    pub max_levels: i32,
    pub filled_levels: i32,
    pub buffer_alloc: *mut u8,
    pub layers: *mut PyramidLayer,
}

pub type ImagePyramid = image_pyramid;

// ---- aom_dsp/quantize.h ----

pub const EOB_FACTOR: i32 = 325;
pub const SKIP_EOB_FACTOR_ADJUST: i32 = 200;

// ---- aom_dsp/txfm_common.h ----

pub const UNIT_QUANT_SHIFT: i32 = 2;

pub const UNIT_QUANT_FACTOR: i32 = 1 << UNIT_QUANT_SHIFT;

pub const TX_4X4: u32 = 0;
pub const TX_8X8: u32 = 1;
pub const TX_16X16: u32 = 2;
pub const TX_32X32: u32 = 3;
pub const TX_64X64: u32 = 4;
pub const TX_4X8: u32 = 5;
pub const TX_8X4: u32 = 6;
pub const TX_8X16: u32 = 7;
pub const TX_16X8: u32 = 8;
pub const TX_16X32: u32 = 9;
pub const TX_32X16: u32 = 10;
pub const TX_32X64: u32 = 11;
pub const TX_64X32: u32 = 12;
pub const TX_4X16: u32 = 13;
pub const TX_16X4: u32 = 14;
pub const TX_8X32: u32 = 15;
pub const TX_32X8: u32 = 16;
pub const TX_16X64: u32 = 17;
pub const TX_64X16: u32 = 18;
pub const TX_SIZES_ALL: u32 = 19;
pub const TX_SIZES: u32 = 5;
pub const TX_SIZES_LARGEST: u32 = 4;
pub const TX_INVALID: u32 = 255;

pub type TX_SIZE = u8;

pub const DCT_DCT: u32 = 0;
pub const ADST_DCT: u32 = 1;
pub const DCT_ADST: u32 = 2;
pub const ADST_ADST: u32 = 3;
pub const FLIPADST_DCT: u32 = 4;
pub const DCT_FLIPADST: u32 = 5;
pub const FLIPADST_FLIPADST: u32 = 6;
pub const ADST_FLIPADST: u32 = 7;
pub const FLIPADST_ADST: u32 = 8;
pub const IDTX: u32 = 9;
pub const V_DCT: u32 = 10;
pub const H_DCT: u32 = 11;
pub const V_ADST: u32 = 12;
pub const H_ADST: u32 = 13;
pub const V_FLIPADST: u32 = 14;
pub const H_FLIPADST: u32 = 15;
pub const TX_TYPES: u32 = 16;
pub const DCT_ADST_TX_MASK: u32 = 15;
pub const TX_TYPE_INVALID: u32 = 255;

pub type TX_TYPE = u8;

pub const EXT_TX_SET_DCTONLY: u32 = 0;
pub const EXT_TX_SET_DCT_IDTX: u32 = 1;
pub const EXT_TX_SET_DTT4_IDTX: u32 = 2;
pub const EXT_TX_SET_DTT4_IDTX_1DDCT: u32 = 3;
pub const EXT_TX_SET_DTT9_IDTX_1DDCT: u32 = 4;
pub const EXT_TX_SET_ALL16: u32 = 5;
pub const EXT_TX_SET_TYPES: u32 = 6;

pub type TxSetType = u8;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct txfm_param {
    pub tx_type: TX_TYPE,
    pub tx_size: TX_SIZE,
    pub lossless: i32,
    pub bd: i32,
    pub is_hbd: i32,
    pub tx_set_type: TxSetType,
    pub eob: i32,
}

pub type TxfmParam = txfm_param;

// ---- aom_dsp/variance.h ----

pub type aom_sad_fn_t = Option<unsafe extern "C-unwind" fn(*const u8, i32, *const u8, i32) -> u32>;

pub type aom_sad_avg_fn_t =
    Option<unsafe extern "C-unwind" fn(*const u8, i32, *const u8, i32, *const u8) -> u32>;

pub type aom_sad_multi_d_fn_t =
    Option<unsafe extern "C-unwind" fn(*const u8, i32, *const *const u8, i32, *mut u32) -> ()>;

pub type aom_variance_fn_t =
    Option<unsafe extern "C-unwind" fn(*const u8, i32, *const u8, i32, *mut u32) -> u32>;

pub type aom_subpixvariance_fn_t =
    Option<unsafe extern "C-unwind" fn(*const u8, i32, i32, i32, *const u8, i32, *mut u32) -> u32>;

pub type aom_subp_avg_variance_fn_t = Option<
    unsafe extern "C-unwind" fn(
        *const u8,
        i32,
        i32,
        i32,
        *const u8,
        i32,
        *mut u32,
        *const u8,
    ) -> u32,
>;

pub type aom_masked_sad_fn_t = Option<
    unsafe extern "C-unwind" fn(
        *const u8,
        i32,
        *const u8,
        i32,
        *const u8,
        *const u8,
        i32,
        i32,
    ) -> u32,
>;

pub type aom_masked_subpixvariance_fn_t = Option<
    unsafe extern "C-unwind" fn(
        *const u8,
        i32,
        i32,
        i32,
        *const u8,
        i32,
        *const u8,
        *const u8,
        i32,
        i32,
        *mut u32,
    ) -> u32,
>;

pub type aom_obmc_sad_fn_t =
    Option<unsafe extern "C-unwind" fn(*const u8, i32, *const i32, *const i32) -> u32>;

pub type aom_obmc_variance_fn_t =
    Option<unsafe extern "C-unwind" fn(*const u8, i32, *const i32, *const i32, *mut u32) -> u32>;

pub type aom_obmc_subpixvariance_fn_t = Option<
    unsafe extern "C-unwind" fn(*const u8, i32, i32, i32, *const i32, *const i32, *mut u32) -> u32,
>;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_variance_vtable {
    pub sdf: aom_sad_fn_t,
    pub sdsf: aom_sad_fn_t,
    pub sdaf: aom_sad_avg_fn_t,
    pub vf: aom_variance_fn_t,
    pub svf: aom_subpixvariance_fn_t,
    pub svaf: aom_subp_avg_variance_fn_t,
    pub sdx4df: aom_sad_multi_d_fn_t,
    pub sdx3df: aom_sad_multi_d_fn_t,
    pub sdsx4df: aom_sad_multi_d_fn_t,
    pub msdf: aom_masked_sad_fn_t,
    pub msvf: aom_masked_subpixvariance_fn_t,
    pub osdf: aom_obmc_sad_fn_t,
    pub ovf: aom_obmc_variance_fn_t,
    pub osvf: aom_obmc_subpixvariance_fn_t,
}

pub type aom_variance_fn_ptr_t = aom_variance_vtable;

// ---- common/args.h ----

pub type FILE = libc::FILE;

// ---- common/args_helper.h ----

pub const ARG_ERR_MSG_MAX_LEN: i32 = 200;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct arg {
    pub argv: *mut *mut core::ffi::c_char,
    pub name: *const core::ffi::c_char,
    pub val: *const core::ffi::c_char,
    pub argv_step: u32,
    pub def: *const arg_def,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct arg_enum_list {
    pub name: *const core::ffi::c_char,
    pub val: i32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct arg_def {
    pub short_name: *const core::ffi::c_char,
    pub long_name: *const core::ffi::c_char,
    pub has_val: i32,
    pub desc: *const core::ffi::c_char,
    pub enums: *const arg_enum_list,
}

pub type arg_def_t = arg_def;

// ---- common/webmenc.h ----

pub const STEREO_FORMAT_MONO: u32 = 0;
pub const STEREO_FORMAT_LEFT_RIGHT: u32 = 1;
pub const STEREO_FORMAT_BOTTOM_TOP: u32 = 2;
pub const STEREO_FORMAT_TOP_BOTTOM: u32 = 3;
pub const STEREO_FORMAT_RIGHT_LEFT: u32 = 11;

// ---- av1/common/alloccommon.h ----

pub const INVALID_IDX: i32 = -1;

// ---- av1/common/av1_common_int.h ----

pub const CDEF_MAX_STRENGTHS: i32 = 16;
pub const FRAME_ID_LENGTH: i32 = 15;
pub const DELTA_FRAME_ID_LENGTH: i32 = 14;
pub const PRIMARY_REF_BITS: i32 = 3;
pub const PRIMARY_REF_NONE: i32 = 7;
pub const MAX_NUM_TEMPORAL_LAYERS: i32 = 8;
pub const MAX_NUM_SPATIAL_LAYERS: i32 = 4;

pub const MAX_NUM_OPERATING_POINTS: i32 = MAX_NUM_TEMPORAL_LAYERS * MAX_NUM_SPATIAL_LAYERS;

pub const SINGLE_REFERENCE: u32 = 0;
pub const COMPOUND_REFERENCE: u32 = 1;
pub const REFERENCE_MODE_SELECT: u32 = 2;
pub const REFERENCE_MODES: u32 = 3;

pub type REFERENCE_MODE = u8;

pub const REFRESH_FRAME_CONTEXT_DISABLED: u32 = 0;
pub const REFRESH_FRAME_CONTEXT_BACKWARD: u32 = 1;

pub type REFRESH_FRAME_CONTEXT_MODE = u8;

pub const MFMV_STACK_SIZE: i32 = 3;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct TPL_MV_REF {
    pub mfmv0: int_mv,
    pub ref_frame_offset: u8,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct MV_REF {
    pub mv: int_mv,
    pub ref_frame: MV_REFERENCE_FRAME,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct RefCntBuffer {
    pub ref_count: i32,
    pub order_hint: u32,
    pub ref_order_hints: [u32; 7],
    pub display_order_hint: u32,
    pub ref_display_order_hint: [u32; 7],
    pub pyramid_level: u32,
    pub base_qindex: i32,
    pub mvs: *mut MV_REF,
    pub seg_map: *mut u8,
    pub seg: segmentation,
    pub mi_rows: i32,
    pub mi_cols: i32,
    pub width: i32,
    pub height: i32,
    pub global_motion: [WarpedMotionParams; 8],
    pub showable_frame: i32,
    pub film_grain_params_present: u8,
    pub film_grain_params: aom_film_grain_t,
    pub raw_frame_buffer: aom_codec_frame_buffer_t,
    pub buf: YV12_BUFFER_CONFIG,
    pub temporal_id: i32,
    pub spatial_id: i32,
    pub frame_type: FRAME_TYPE,
    pub interp_filter_selected: [i32; 4],
    pub ref_deltas: [i8; 8],
    pub mode_deltas: [i8; 2],
    pub frame_context: FRAME_CONTEXT,
    pub filter_level: [i32; 2],
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct BufferPool {
    pub pool_mutex: pthread_mutex_t,
    pub cb_priv: *mut core::ffi::c_void,
    pub get_fb_cb: aom_get_frame_buffer_cb_fn_t,
    pub release_fb_cb: aom_release_frame_buffer_cb_fn_t,
    pub frame_bufs: *mut RefCntBuffer,
    pub num_frame_bufs: u8,
    pub int_frame_buffers: InternalFrameBufferList,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct CdefInfo {
    pub colbuf: [*mut u16; 3],
    pub linebuf: [*mut u16; 3],
    pub srcbuf: *mut u16,
    pub allocated_colbuf_size: [usize; 3],
    pub allocated_linebuf_size: [usize; 3],
    pub allocated_srcbuf_size: usize,
    pub cdef_damping: i32,
    pub nb_cdef_strengths: i32,
    pub cdef_strengths: [i32; 16],
    pub cdef_uv_strengths: [i32; 16],
    pub cdef_bits: i32,
    pub allocated_mi_rows: i32,
    pub allocated_num_workers: i32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct DeltaQInfo {
    pub delta_q_present_flag: i32,
    pub delta_q_res: i32,
    pub delta_lf_present_flag: i32,
    pub delta_lf_res: i32,
    pub delta_lf_multi: i32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct OrderHintInfo {
    pub enable_order_hint: i32,
    pub order_hint_bits_minus_1: i32,
    pub enable_dist_wtd_comp: i32,
    pub enable_ref_frame_mvs: i32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct SequenceHeader {
    pub num_bits_width: i32,
    pub num_bits_height: i32,
    pub max_frame_width: i32,
    pub max_frame_height: i32,
    pub frame_id_numbers_present_flag: u8,
    pub frame_id_length: i32,
    pub delta_frame_id_length: i32,
    pub sb_size: BLOCK_SIZE,
    pub mib_size: i32,
    pub mib_size_log2: i32,
    pub order_hint_info: OrderHintInfo,
    pub force_screen_content_tools: u8,
    pub still_picture: u8,
    pub reduced_still_picture_hdr: u8,
    pub force_integer_mv: u8,
    pub enable_filter_intra: u8,
    pub enable_intra_edge_filter: u8,
    pub enable_interintra_compound: u8,
    pub enable_masked_compound: u8,
    pub enable_dual_filter: u8,
    pub enable_warped_motion: u8,
    pub enable_superres: u8,
    pub enable_cdef: u8,
    pub enable_restoration: u8,
    pub profile: BITSTREAM_PROFILE,
    pub bit_depth: aom_bit_depth_t,
    pub use_highbitdepth: u8,
    pub monochrome: u8,
    pub color_primaries: aom_color_primaries_t,
    pub transfer_characteristics: aom_transfer_characteristics_t,
    pub matrix_coefficients: aom_matrix_coefficients_t,
    pub color_range: i32,
    pub subsampling_x: i32,
    pub subsampling_y: i32,
    pub chroma_sample_position: aom_chroma_sample_position_t,
    pub separate_uv_delta_q: u8,
    pub film_grain_params_present: u8,
    pub operating_points_cnt_minus_1: i32,
    pub operating_point_idc: [i32; 32],
    pub has_nonzero_operating_point_idc: bool,
    pub timing_info_present: i32,
    pub timing_info: aom_timing_info_t,
    pub decoder_model_info_present_flag: u8,
    pub decoder_model_info: aom_dec_model_info_t,
    pub display_model_info_present_flag: u8,
    pub seq_level_idx: [AV1_LEVEL; 32],
    pub tier: [u8; 32],
    pub op_params: [aom_dec_model_op_parameters_t; 33],
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct SkipModeInfo {
    pub skip_mode_allowed: i32,
    pub skip_mode_flag: i32,
    pub ref_frame_idx_0: i32,
    pub ref_frame_idx_1: i32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct CurrentFrame {
    pub frame_type: FRAME_TYPE,
    pub reference_mode: REFERENCE_MODE,
    pub order_hint: u32,
    pub display_order_hint: u32,
    pub pyramid_level: u32,
    pub frame_number: u32,
    pub skip_mode_info: SkipModeInfo,
    pub refresh_frame_flags: i32,
    pub frame_refs_short_signaling: i32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct FeatureFlags {
    pub disable_cdf_update: bool,
    pub allow_high_precision_mv: bool,
    pub cur_frame_force_integer_mv: bool,
    pub allow_screen_content_tools: bool,
    pub allow_intrabc: bool,
    pub allow_warped_motion: bool,
    pub allow_ref_frame_mvs: bool,
    pub coded_lossless: bool,
    pub all_lossless: bool,
    pub reduced_tx_set_used: bool,
    pub error_resilient_mode: bool,
    pub switchable_motion_mode: bool,
    pub tx_mode: TX_MODE,
    pub interp_filter: InterpFilter,
    pub primary_ref_frame: i32,
    pub byte_alignment: i32,
    pub refresh_frame_context: REFRESH_FRAME_CONTEXT_MODE,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct CommonTileParams {
    pub cols: i32,
    pub rows: i32,
    pub max_width_sb: i32,
    pub max_height_sb: i32,
    pub min_inner_width: i32,
    pub uniform_spacing: i32,
    pub log2_cols: i32,
    pub log2_rows: i32,
    pub width: i32,
    pub height: i32,
    pub min_log2_cols: i32,
    pub min_log2_rows: i32,
    pub max_log2_cols: i32,
    pub max_log2_rows: i32,
    pub min_log2: i32,
    pub col_start_sb: [i32; 65],
    pub row_start_sb: [i32; 65],
    pub large_scale: u32,
    pub single_tile_decoding: u32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct CommonModeInfoParams {
    pub mb_rows: i32,
    pub mb_cols: i32,
    pub MBs: i32,
    pub mi_rows: i32,
    pub mi_cols: i32,
    pub mi_alloc: *mut MB_MODE_INFO,
    pub mi_alloc_size: i32,
    pub mi_alloc_stride: i32,
    pub mi_alloc_bsize: BLOCK_SIZE,
    pub mi_grid_base: *mut *mut MB_MODE_INFO,
    pub mi_grid_size: i32,
    pub mi_stride: i32,
    pub tx_type_map: *mut TX_TYPE,
    pub free_mi: Option<unsafe extern "C-unwind" fn(*mut CommonModeInfoParams) -> ()>,
    pub setup_mi: Option<unsafe extern "C-unwind" fn(*mut CommonModeInfoParams) -> ()>,
    pub set_mb_mi:
        Option<unsafe extern "C-unwind" fn(*mut CommonModeInfoParams, i32, i32, BLOCK_SIZE) -> ()>,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct CommonQuantParams {
    pub base_qindex: i32,
    pub sharpness: i32,
    pub y_dc_delta_q: i32,
    pub u_dc_delta_q: i32,
    pub v_dc_delta_q: i32,
    pub u_ac_delta_q: i32,
    pub v_ac_delta_q: i32,
    pub y_dequant_QTX: [[i16; 2]; 8],
    pub u_dequant_QTX: [[i16; 2]; 8],
    pub v_dequant_QTX: [[i16; 2]; 8],
    pub giqmatrix: [[[*const qm_val_t; 19]; 3]; 16],
    pub gqmatrix: [[[*const qm_val_t; 19]; 3]; 16],
    pub y_iqmatrix: [[*const qm_val_t; 19]; 8],
    pub u_iqmatrix: [[*const qm_val_t; 19]; 8],
    pub v_iqmatrix: [[*const qm_val_t; 19]; 8],
    pub using_qmatrix: bool,
    pub qmatrix_level_y: i32,
    pub qmatrix_level_u: i32,
    pub qmatrix_level_v: i32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct CommonContexts {
    pub partition: *mut *mut PARTITION_CONTEXT,
    pub entropy: [*mut *mut ENTROPY_CONTEXT; 3],
    pub txfm: *mut *mut TXFM_CONTEXT,
    pub num_planes: i32,
    pub num_tile_rows: i32,
    pub num_mi_cols: i32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct AV1Common {
    pub current_frame: CurrentFrame,
    pub error: *mut aom_internal_error_info,
    pub width: i32,
    pub height: i32,
    pub render_width: i32,
    pub render_height: i32,
    pub superres_upscaled_width: i32,
    pub superres_upscaled_height: i32,
    pub superres_scale_denominator: u8,
    pub buffer_removal_times: [u32; 33],
    pub frame_presentation_time: u32,
    pub prev_frame: *mut RefCntBuffer,
    pub cur_frame: *mut RefCntBuffer,
    pub remapped_ref_idx: [i32; 8],
    pub sf_identity: scale_factors,
    pub ref_scale_factors: [scale_factors; 8],
    pub ref_frame_map: [*mut RefCntBuffer; 8],
    pub show_frame: i32,
    pub showable_frame: i32,
    pub show_existing_frame: i32,
    pub features: FeatureFlags,
    pub mi_params: CommonModeInfoParams,
    pub quant_params: CommonQuantParams,
    pub seg: segmentation,
    pub last_frame_seg_map: *mut u8,
    pub lf_info: loop_filter_info_n,
    pub lf: loopfilter,
    pub rst_info: [RestorationInfo; 3],
    pub rst_tmpbuf: *mut i32,
    pub rlbs: *mut RestorationLineBuffers,
    pub rst_frame: YV12_BUFFER_CONFIG,
    pub cdef_info: CdefInfo,
    pub film_grain_params: aom_film_grain_t,
    pub delta_q_info: DeltaQInfo,
    pub global_motion: [WarpedMotionParams; 8],
    pub seq_params: *mut SequenceHeader,
    pub fc: *mut FRAME_CONTEXT,
    pub default_frame_context: *mut FRAME_CONTEXT,
    pub tiles: CommonTileParams,
    pub buffer_pool: *mut BufferPool,
    pub above_contexts: CommonContexts,
    pub current_frame_id: i32,
    pub ref_frame_id: [i32; 8],
    pub tpl_mvs: *mut TPL_MV_REF,
    pub tpl_mvs_mem_size: i32,
    pub ref_frame_sign_bias: [i32; 8],
    pub ref_frame_side: [i8; 8],
    pub temporal_layer_id: i32,
    pub spatial_layer_id: i32,
}

pub type AV1_COMMON = AV1Common;

pub const PARTITION_INVALID: u32 = 255;
pub const PARTITION_HORZ: u32 = 1;
pub const PARTITION_VERT: u32 = 2;
pub const PARTITION_SPLIT: u32 = 3;

// ---- av1/common/av1_inv_txfm1d_cfg.h ----

pub const INV_COS_BIT: i32 = 12;

// ---- av1/common/av1_loopfilter.h ----

pub const MAX_LOOP_FILTER: i32 = 63;
pub const SIMD_WIDTH: i32 = 16;
pub const VERT_EDGE: u32 = 0;
pub const HORZ_EDGE: u32 = 1;
pub const NUM_EDGE_DIRS: u32 = 2;

pub type EDGE_DIR = u8;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct loopfilter {
    pub filter_level: [i32; 2],
    pub filter_level_u: i32,
    pub filter_level_v: i32,
    pub backup_filter_level: [i32; 2],
    pub backup_filter_level_u: i32,
    pub backup_filter_level_v: i32,
    pub sharpness_level: i32,
    pub mode_ref_delta_enabled: u8,
    pub mode_ref_delta_update: u8,
    pub ref_deltas: [i8; 8],
    pub mode_deltas: [i8; 2],
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct loop_filter_thresh {
    pub __aom_align_mblim: [crate::platform::Align16; 0],

    pub mblim: [u8; 16],
    pub __aom_align_lim: [crate::platform::Align16; 0],
    pub lim: [u8; 16],
    pub __aom_align_hev_thr: [crate::platform::Align16; 0],
    pub hev_thr: [u8; 16],
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct loop_filter_info_n {
    pub lfthr: [loop_filter_thresh; 64],
    pub lvl: [[[[[u8; 2]; 8]; 2]; 8]; 3],
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct AV1_DEBLOCKING_PARAMETERS {
    pub filter_length: u8,
    pub lfthr: *const loop_filter_thresh,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct LoopFilterWorkerData {
    pub frame_buffer: *mut YV12_BUFFER_CONFIG,
    pub cm: *mut AV1Common,
    pub planes: [macroblockd_plane; 3],
    pub xd: *mut MACROBLOCKD,
    pub params_buf: [AV1_DEBLOCKING_PARAMETERS; 32],
    pub tx_buf: [TX_SIZE; 32],
    pub error_info: aom_internal_error_info,
}

pub type LFWorkerData = LoopFilterWorkerData;

// ---- av1/common/av1_txfm.h ----

pub const MAX_TXFM_STAGE_NUM: i32 = 12;
pub const NewSqrt2Bits: i32 = 12;

pub type TxfmFunc = Option<unsafe extern "C-unwind" fn(*const i32, *mut i32, i8, *const i8) -> ()>;

pub const TXFM_TYPE_DCT4: u32 = 0;
pub const TXFM_TYPE_DCT8: u32 = 1;
pub const TXFM_TYPE_DCT16: u32 = 2;
pub const TXFM_TYPE_DCT32: u32 = 3;
pub const TXFM_TYPE_DCT64: u32 = 4;
pub const TXFM_TYPE_ADST4: u32 = 5;
pub const TXFM_TYPE_ADST8: u32 = 6;
pub const TXFM_TYPE_ADST16: u32 = 7;
pub const TXFM_TYPE_IDENTITY4: u32 = 8;
pub const TXFM_TYPE_IDENTITY8: u32 = 9;
pub const TXFM_TYPE_IDENTITY16: u32 = 10;
pub const TXFM_TYPE_IDENTITY32: u32 = 11;
pub const TXFM_TYPES: u32 = 12;
pub const TXFM_TYPE_INVALID: u32 = 13;

pub type TXFM_TYPE = u8;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct TXFM_2D_FLIP_CFG {
    pub tx_size: TX_SIZE,
    pub ud_flip: i32,
    pub lr_flip: i32,
    pub shift: *const i8,
    pub cos_bit_col: i8,
    pub cos_bit_row: i8,
    pub stage_range_col: [i8; 12],
    pub stage_range_row: [i8; 12],
    pub txfm_type_col: TXFM_TYPE,
    pub txfm_type_row: TXFM_TYPE,
    pub stage_num_col: i32,
    pub stage_num_row: i32,
}

// ---- av1/common/blockd.h ----

pub const USE_B_QUANT_NO_TRELLIS: i32 = 1;
pub const MAX_MB_PLANE: i32 = 3;
pub const MAX_DIFFWTD_MASK_BITS: i32 = 1;
pub const INTERINTRA_WEDGE_SIGN: i32 = 0;
pub const MAX_PALETTE_BLOCK_WIDTH: i32 = 64;
pub const MAX_PALETTE_BLOCK_HEIGHT: i32 = 64;
pub const DIFFWTD_38: u32 = 0;
pub const DIFFWTD_38_INV: u32 = 1;
pub const DIFFWTD_MASK_TYPES: u32 = 2;

pub type DIFFWTD_MASK_TYPE = u8;

pub const KEY_FRAME: u32 = 0;
pub const INTER_FRAME: u32 = 1;
pub const INTRA_ONLY_FRAME: u32 = 2;
pub const S_FRAME: u32 = 3;
pub const FRAME_TYPES: u32 = 4;

pub type FRAME_TYPE = u8;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct BUFFER_SET {
    pub plane: [*mut u8; 3],
    pub stride: [i32; 3],
}

pub const DC_PRED: u32 = 0;
pub const V_PRED: u32 = 1;
pub const H_PRED: u32 = 2;
pub const D45_PRED: u32 = 3;
pub const D135_PRED: u32 = 4;
pub const D113_PRED: u32 = 5;
pub const D157_PRED: u32 = 6;
pub const D203_PRED: u32 = 7;
pub const D67_PRED: u32 = 8;
pub const SMOOTH_PRED: u32 = 9;
pub const SMOOTH_V_PRED: u32 = 10;
pub const SMOOTH_H_PRED: u32 = 11;
pub const PAETH_PRED: u32 = 12;
pub const NEARESTMV: u32 = 13;
pub const NEARMV: u32 = 14;
pub const GLOBALMV: u32 = 15;
pub const NEWMV: u32 = 16;
pub const MB_MODE_COUNT: u32 = 25;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct PALETTE_MODE_INFO {
    pub palette_colors: [u16; 24],
    pub palette_size: [u8; 2],
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct FILTER_INTRA_MODE_INFO {
    pub filter_intra_mode: FILTER_INTRA_MODE,
    pub use_filter_intra: u8,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct RD_STATS {
    pub rate: i32,
    pub zero_rate: i32,
    pub dist: i64,
    pub rdcost: i64,
    pub sse: i64,
    pub skip_txfm: u8,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct INTERINTER_COMPOUND_DATA {
    pub seg_mask: *mut u8,
    pub wedge_index: i8,
    pub wedge_sign: i8,
    pub mask_type: DIFFWTD_MASK_TYPE,
    pub type_0: COMPOUND_TYPE,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct MB_MODE_INFO {
    pub bsize: BLOCK_SIZE,
    pub partition: PARTITION_TYPE,
    pub mode: PREDICTION_MODE,
    pub uv_mode: UV_PREDICTION_MODE,
    pub current_qindex: i32,
    pub mv: [int_mv; 2],
    pub ref_frame: [MV_REFERENCE_FRAME; 2],
    pub interp_filters: int_interpfilters,
    pub motion_mode: MOTION_MODE,
    pub num_proj_ref: u8,
    pub overlappable_neighbors: u8,
    pub wm_params: WarpedMotionParams,
    pub interintra_mode: INTERINTRA_MODE,
    pub interintra_wedge_index: i8,
    pub interinter_comp: INTERINTER_COMPOUND_DATA,
    pub angle_delta: [i8; 2],
    pub filter_intra_mode_info: FILTER_INTRA_MODE_INFO,
    pub cfl_alpha_signs: i8,
    pub cfl_alpha_idx: u8,
    pub palette_mode_info: PALETTE_MODE_INFO,
    pub skip_txfm: u8,
    pub tx_size: TX_SIZE,
    pub inter_tx_size: [TX_SIZE; 16],
    pub delta_lf_from_base: i8,
    pub delta_lf: [i8; 4],
    pub segment_id_seg_id_predicted_ref_mv_idx_skip_mode_use_intrabc_comp_group_idx_compound_idx_use_wedge_interintra_cdef_strength:
        [u8; 2],
    pub c2rust_padding: [u8; 7],
}
impl MB_MODE_INFO {
    #[inline(always)]
    pub fn segment_id(&self) -> u8 {
        self.segment_id_seg_id_predicted_ref_mv_idx_skip_mode_use_intrabc_comp_group_idx_compound_idx_use_wedge_interintra_cdef_strength[0] & 0x07
    }
    #[inline(always)]
    pub fn set_segment_id(&mut self, val: u8) {
        self.segment_id_seg_id_predicted_ref_mv_idx_skip_mode_use_intrabc_comp_group_idx_compound_idx_use_wedge_interintra_cdef_strength[0] = (self.segment_id_seg_id_predicted_ref_mv_idx_skip_mode_use_intrabc_comp_group_idx_compound_idx_use_wedge_interintra_cdef_strength[0] & !0x07) | (val & 0x07);
    }
    #[inline(always)]
    pub fn seg_id_predicted(&self) -> u8 {
        (self.segment_id_seg_id_predicted_ref_mv_idx_skip_mode_use_intrabc_comp_group_idx_compound_idx_use_wedge_interintra_cdef_strength[0] >> 3) & 0x01
    }
    #[inline(always)]
    pub fn set_seg_id_predicted(&mut self, val: u8) {
        self.segment_id_seg_id_predicted_ref_mv_idx_skip_mode_use_intrabc_comp_group_idx_compound_idx_use_wedge_interintra_cdef_strength[0] = (self.segment_id_seg_id_predicted_ref_mv_idx_skip_mode_use_intrabc_comp_group_idx_compound_idx_use_wedge_interintra_cdef_strength[0] & !(0x01 << 3)) | ((val & 0x01) << 3);
    }
    #[inline(always)]
    pub fn ref_mv_idx(&self) -> u8 {
        (self.segment_id_seg_id_predicted_ref_mv_idx_skip_mode_use_intrabc_comp_group_idx_compound_idx_use_wedge_interintra_cdef_strength[0] >> 4) & 0x03
    }
    #[inline(always)]
    pub fn set_ref_mv_idx(&mut self, val: u8) {
        self.segment_id_seg_id_predicted_ref_mv_idx_skip_mode_use_intrabc_comp_group_idx_compound_idx_use_wedge_interintra_cdef_strength[0] = (self.segment_id_seg_id_predicted_ref_mv_idx_skip_mode_use_intrabc_comp_group_idx_compound_idx_use_wedge_interintra_cdef_strength[0] & !(0x03 << 4)) | ((val & 0x03) << 4);
    }
    #[inline(always)]
    pub fn skip_mode(&self) -> u8 {
        (self.segment_id_seg_id_predicted_ref_mv_idx_skip_mode_use_intrabc_comp_group_idx_compound_idx_use_wedge_interintra_cdef_strength[0] >> 6) & 0x01
    }
    #[inline(always)]
    pub fn set_skip_mode(&mut self, val: u8) {
        self.segment_id_seg_id_predicted_ref_mv_idx_skip_mode_use_intrabc_comp_group_idx_compound_idx_use_wedge_interintra_cdef_strength[0] = (self.segment_id_seg_id_predicted_ref_mv_idx_skip_mode_use_intrabc_comp_group_idx_compound_idx_use_wedge_interintra_cdef_strength[0] & !(0x01 << 6)) | ((val & 0x01) << 6);
    }
    #[inline(always)]
    pub fn use_intrabc(&self) -> u8 {
        self.segment_id_seg_id_predicted_ref_mv_idx_skip_mode_use_intrabc_comp_group_idx_compound_idx_use_wedge_interintra_cdef_strength[0] >> 7
    }
    #[inline(always)]
    pub fn set_use_intrabc(&mut self, val: u8) {
        self.segment_id_seg_id_predicted_ref_mv_idx_skip_mode_use_intrabc_comp_group_idx_compound_idx_use_wedge_interintra_cdef_strength[0] = (self.segment_id_seg_id_predicted_ref_mv_idx_skip_mode_use_intrabc_comp_group_idx_compound_idx_use_wedge_interintra_cdef_strength[0] & !(0x01 << 7)) | ((val & 0x01) << 7);
    }
    #[inline(always)]
    pub fn comp_group_idx(&self) -> u8 {
        self.segment_id_seg_id_predicted_ref_mv_idx_skip_mode_use_intrabc_comp_group_idx_compound_idx_use_wedge_interintra_cdef_strength[1] & 0x01
    }
    #[inline(always)]
    pub fn set_comp_group_idx(&mut self, val: u8) {
        self.segment_id_seg_id_predicted_ref_mv_idx_skip_mode_use_intrabc_comp_group_idx_compound_idx_use_wedge_interintra_cdef_strength[1] = (self.segment_id_seg_id_predicted_ref_mv_idx_skip_mode_use_intrabc_comp_group_idx_compound_idx_use_wedge_interintra_cdef_strength[1] & !0x01) | (val & 0x01);
    }
    #[inline(always)]
    pub fn compound_idx(&self) -> u8 {
        (self.segment_id_seg_id_predicted_ref_mv_idx_skip_mode_use_intrabc_comp_group_idx_compound_idx_use_wedge_interintra_cdef_strength[1] >> 1) & 0x01
    }
    #[inline(always)]
    pub fn set_compound_idx(&mut self, val: u8) {
        self.segment_id_seg_id_predicted_ref_mv_idx_skip_mode_use_intrabc_comp_group_idx_compound_idx_use_wedge_interintra_cdef_strength[1] = (self.segment_id_seg_id_predicted_ref_mv_idx_skip_mode_use_intrabc_comp_group_idx_compound_idx_use_wedge_interintra_cdef_strength[1] & !(0x01 << 1)) | ((val & 0x01) << 1);
    }
    #[inline(always)]
    pub fn use_wedge_interintra(&self) -> u8 {
        (self.segment_id_seg_id_predicted_ref_mv_idx_skip_mode_use_intrabc_comp_group_idx_compound_idx_use_wedge_interintra_cdef_strength[1] >> 2) & 0x01
    }
    #[inline(always)]
    pub fn set_use_wedge_interintra(&mut self, val: u8) {
        self.segment_id_seg_id_predicted_ref_mv_idx_skip_mode_use_intrabc_comp_group_idx_compound_idx_use_wedge_interintra_cdef_strength[1] = (self.segment_id_seg_id_predicted_ref_mv_idx_skip_mode_use_intrabc_comp_group_idx_compound_idx_use_wedge_interintra_cdef_strength[1] & !(0x01 << 2)) | ((val & 0x01) << 2);
    }
    #[inline(always)]
    pub fn cdef_strength(&self) -> i8 {
        ((self.segment_id_seg_id_predicted_ref_mv_idx_skip_mode_use_intrabc_comp_group_idx_compound_idx_use_wedge_interintra_cdef_strength[1] << 1) as i8) >> 4
    }
    #[inline(always)]
    pub fn set_cdef_strength(&mut self, val: i8) {
        self.segment_id_seg_id_predicted_ref_mv_idx_skip_mode_use_intrabc_comp_group_idx_compound_idx_use_wedge_interintra_cdef_strength[1] = (self.segment_id_seg_id_predicted_ref_mv_idx_skip_mode_use_intrabc_comp_group_idx_compound_idx_use_wedge_interintra_cdef_strength[1] & !(0x0f << 3)) | (((val as u8) & 0x0f) << 3);
    }
}

pub const INTRA_INVALID: u32 = 25;
pub const LAST_FRAME: i32 = 1;
pub const BWDREF_FRAME: i32 = 5;
pub const LAST2_FRAME: i32 = 2;
pub const LAST3_FRAME: i32 = 3;
pub const ALTREF2_FRAME: i32 = 6;
pub const GOLDEN_FRAME: i32 = 4;
pub const ALTREF_FRAME: i32 = 7;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct buf_2d {
    pub buf: *mut u8,
    pub buf0: *mut u8,
    pub width: i32,
    pub height: i32,
    pub stride: i32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct eob_info {
    pub eob: u16,
    pub max_scan_line: u16,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct CB_BUFFER {
    pub __aom_align_dqcoeff: [crate::platform::Align32; 0],

    pub dqcoeff: [[tran_low_t; 16384]; 3],
    pub eob_data: [[eob_info; 1024]; 3],
    pub __aom_align_color_index_map: [crate::platform::Align16; 0],
    pub color_index_map: [[u8; 16384]; 2],
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct macroblockd_plane {
    pub plane_type: PLANE_TYPE,
    pub subsampling_x: i32,
    pub subsampling_y: i32,
    pub dst: buf_2d,
    pub pre: [buf_2d; 2],
    pub above_entropy_context: *mut ENTROPY_CONTEXT,
    pub left_entropy_context: *mut ENTROPY_CONTEXT,
    pub seg_dequant_QTX: [[i16; 2]; 8],
    pub color_index_map: *mut u8,
    pub width: u8,
    pub height: u8,
    pub seg_iqmatrix: [[*mut qm_val_t; 19]; 8],
    pub seg_qmatrix: [[*mut qm_val_t; 19]; 8],
}

pub type MACROBLOCKD_PLANE = macroblockd_plane;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct WienerInfo {
    pub __aom_align_vfilter: [crate::platform::Align16; 0],

    pub vfilter: InterpKernel,
    pub __aom_align_hfilter: [crate::platform::Align16; 0],
    pub hfilter: InterpKernel,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct SgrprojInfo {
    pub ep: i32,
    pub xqd: [i32; 2],
}

pub const CFL_BUF_LINE: i32 = 32;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct cfl_ctx {
    pub recon_buf_q3: [u16; 1024],
    pub ac_buf_q3: [i16; 1024],
    pub dc_pred_is_cached: [bool; 2],
    pub use_dc_pred_cache: bool,
    pub dc_pred_cache: [[i16; 32]; 2],
    pub buf_height: i32,
    pub buf_width: i32,
    pub are_parameters_computed: i32,
    pub subsampling_x: i32,
    pub subsampling_y: i32,
    pub store_y: i32,
}

pub type CFL_CTX = cfl_ctx;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct macroblockd {
    pub mi_row: i32,
    pub mi_col: i32,
    pub mi_stride: i32,
    pub is_chroma_ref: bool,
    pub plane: [macroblockd_plane; 3],
    pub tile: TileInfo,
    pub mi: *mut *mut MB_MODE_INFO,
    pub up_available: bool,
    pub left_available: bool,
    pub chroma_up_available: bool,
    pub chroma_left_available: bool,
    pub left_mbmi: *mut MB_MODE_INFO,
    pub above_mbmi: *mut MB_MODE_INFO,
    pub chroma_left_mbmi: *mut MB_MODE_INFO,
    pub chroma_above_mbmi: *mut MB_MODE_INFO,
    pub tx_type_map: *mut u8,
    pub tx_type_map_stride: i32,
    pub mb_to_left_edge: i32,
    pub mb_to_right_edge: i32,
    pub mb_to_top_edge: i32,
    pub mb_to_bottom_edge: i32,
    pub block_ref_scale_factors: [*const scale_factors; 2],
    pub cur_buf: *const YV12_BUFFER_CONFIG,
    pub above_entropy_context: [*mut ENTROPY_CONTEXT; 3],
    pub left_entropy_context: [[ENTROPY_CONTEXT; 32]; 3],
    pub above_partition_context: *mut PARTITION_CONTEXT,
    pub left_partition_context: [PARTITION_CONTEXT; 32],
    pub above_txfm_context: *mut TXFM_CONTEXT,
    pub left_txfm_context: *mut TXFM_CONTEXT,
    pub left_txfm_context_buffer: [TXFM_CONTEXT; 32],
    pub wiener_info: [WienerInfo; 3],
    pub sgrproj_info: [SgrprojInfo; 3],
    pub width: u8,
    pub height: u8,
    pub ref_mv_stack: [[CANDIDATE_MV; 8]; 29],
    pub weight: [[u16; 8]; 29],
    pub is_last_vertical_rect: bool,
    pub is_first_horizontal_rect: bool,
    pub neighbors_ref_counts: [u8; 8],
    pub tile_ctx: *mut FRAME_CONTEXT,
    pub bd: i32,
    pub qindex: [i32; 8],
    pub lossless: [i32; 8],
    pub current_base_qindex: i32,
    pub cur_frame_force_integer_mv: i32,
    pub error_info: *mut aom_internal_error_info,
    pub global_motion: *const WarpedMotionParams,
    pub delta_lf_from_base: i8,
    pub delta_lf: [i8; 4],
    pub cdef_transmitted: [bool; 4],
    pub seg_mask: *mut u8,
    pub cfl: CFL_CTX,
    pub color_index_map_offset: [u16; 2],
    pub tmp_conv_dst: *mut CONV_BUF_TYPE,
    pub tmp_obmc_bufs: [*mut u8; 2],
    pub tmp_upsample_pred: *mut u8,
}

pub type MACROBLOCKD = macroblockd;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct BitDepthInfo {
    pub bit_depth: i32,
    pub use_highbitdepth_buf: i32,
}

pub type foreach_transformed_block_visitor = Option<
    unsafe extern "C-unwind" fn(
        i32,
        i32,
        i32,
        i32,
        BLOCK_SIZE,
        TX_SIZE,
        *mut core::ffi::c_void,
    ) -> (),
>;

pub type MapCdf = *mut [[aom_cdf_prob; 9]; 5];

pub type ColorCost = *const [[i32; 8]; 5];

#[derive(Copy, Clone)]
#[repr(C)]
pub struct Av1ColorMapParam {
    pub rows: i32,
    pub cols: i32,
    pub n_colors: i32,
    pub plane_width: i32,
    pub plane_height: i32,
    pub color_map: *mut u8,
    pub map_cdf: MapCdf,
    pub color_cost: ColorCost,
}

// ---- av1/common/cdef.h ----

pub const CDEF_STRENGTH_BITS: i32 = 6;
pub const CDEF_PRI_STRENGTHS: i32 = 16;
pub const CDEF_SEC_STRENGTHS: i32 = 4;
pub const TOP: u32 = 0;
pub const LEFT: u32 = 1;
pub const BOTTOM: u32 = 2;
pub const RIGHT: u32 = 3;
pub const BOUNDARIES: u32 = 4;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct CdefBlockInfo {
    pub src: *mut u16,
    pub top_linebuf: [*mut u16; 3],
    pub bot_linebuf: [*mut u16; 3],
    pub dst: *mut u8,
    pub dlist: [cdef_list; 256],
    pub xdec: i32,
    pub ydec: i32,
    pub mi_wide_l2: i32,
    pub mi_high_l2: i32,
    pub frame_boundary: [i32; 4],
    pub damping: i32,
    pub coeff_shift: i32,
    pub level: i32,
    pub sec_strength: i32,
    pub cdef_count: i32,
    pub dir: [[i32; 16]; 16],
    pub var: [[i32; 16]; 16],
    pub dst_stride: i32,
    pub coffset: i32,
    pub roffset: i32,
}

pub type cdef_init_fb_row_t = Option<
    unsafe extern "C-unwind" fn(
        *const AV1_COMMON,
        *const MACROBLOCKD,
        *mut CdefBlockInfo,
        *mut *mut u16,
        *mut u16,
        *mut AV1CdefSyncData,
        i32,
    ) -> (),
>;

// ---- av1/common/cdef_block.h ----

pub const CDEF_BLOCKSIZE: i32 = 64;
pub const CDEF_VBORDER: i32 = 2;
pub const CDEF_HBORDER: i32 = 8;

pub const CDEF_BSTRIDE: i32 = (1 << 7) + 2 * 8 + ((1 << 3) - 1) & !((1 << 3) - 1);

pub const CDEF_VERY_LARGE: i32 = 0x4000;

pub const CDEF_INBUF_SIZE: i32 = CDEF_BSTRIDE * ((1 << MAX_SB_SIZE_LOG2) + 2 * CDEF_VBORDER);

#[derive(Copy, Clone)]
#[repr(C)]
pub struct cdef_list {
    pub by: u8,
    pub bx: u8,
}

pub type cdef_filter_block_func = Option<
    unsafe extern "C-unwind" fn(
        *mut core::ffi::c_void,
        i32,
        *const u16,
        i32,
        i32,
        i32,
        i32,
        i32,
        i32,
        i32,
        i32,
    ) -> (),
>;

// ---- av1/common/cfl.h ----

pub type cfl_subtract_average_fn = Option<unsafe extern "C-unwind" fn(*const u16, *mut i16) -> ()>;

pub type cfl_subsample_lbd_fn = Option<unsafe extern "C-unwind" fn(*const u8, i32, *mut u16) -> ()>;

pub type cfl_subsample_hbd_fn =
    Option<unsafe extern "C-unwind" fn(*const u16, i32, *mut u16) -> ()>;

pub type cfl_predict_hbd_fn =
    Option<unsafe extern "C-unwind" fn(*const i16, *mut u16, i32, i32, i32) -> ()>;

pub type cfl_predict_lbd_fn =
    Option<unsafe extern "C-unwind" fn(*const i16, *mut u8, i32, i32) -> ()>;

// ---- av1/common/common.h ----

pub const AV1_MIN_TILE_SIZE_BYTES: i32 = 1;

// ---- av1/common/common_data.h ----

pub const BLOCK_4X4: BLOCK_SIZE = 0;
pub const BLOCK_8X8: BLOCK_SIZE = 3;
pub const BLOCK_16X16: BLOCK_SIZE = 6;
pub const BLOCK_32X32: BLOCK_SIZE = 9;
pub const BLOCK_64X64: BLOCK_SIZE = 12;
pub const BLOCK_128X128: BLOCK_SIZE = 15;
pub const BLOCK_INVALID: BLOCK_SIZE = 255;
pub const BLOCK_8X4: BLOCK_SIZE = 2;
pub const BLOCK_16X8: BLOCK_SIZE = 5;
pub const BLOCK_32X16: BLOCK_SIZE = 8;
pub const BLOCK_64X32: BLOCK_SIZE = 11;
pub const BLOCK_128X64: BLOCK_SIZE = 14;
pub const BLOCK_4X8: BLOCK_SIZE = 1;
pub const BLOCK_8X16: BLOCK_SIZE = 4;
pub const BLOCK_16X32: BLOCK_SIZE = 7;
pub const BLOCK_32X64: BLOCK_SIZE = 10;
pub const BLOCK_64X128: BLOCK_SIZE = 13;
pub const BLOCK_16X4: BLOCK_SIZE = 17;
pub const BLOCK_32X8: BLOCK_SIZE = 19;
pub const BLOCK_64X16: BLOCK_SIZE = 21;
pub const BLOCK_4X16: BLOCK_SIZE = 16;
pub const BLOCK_8X32: BLOCK_SIZE = 18;
pub const BLOCK_16X64: BLOCK_SIZE = 20;
pub const DCT_1D: u32 = 0;
pub const ADST_1D: u32 = 1;
pub const FLIPADST_1D: u32 = 2;
pub const IDTX_1D: u32 = 3;
pub const TX_SIZE_W_MIN: i32 = 4;
pub const TX_SIZE_H_MIN: i32 = 4;

pub const MAX_FRAME_DISTANCE: i32 = (1 << FRAME_OFFSET_BITS) - 1;

// ---- av1/common/convolve.h ----

pub type CONV_BUF_TYPE = u16;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct ConvolveParams {
    pub do_average: i32,
    pub dst: *mut CONV_BUF_TYPE,
    pub dst_stride: i32,
    pub round_0: i32,
    pub round_1: i32,
    pub plane: i32,
    pub is_compound: i32,
    pub use_dist_wtd_comp_avg: i32,
    pub fwd_offset: i32,
    pub bck_offset: i32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct WienerConvolveParams {
    pub round_0: i32,
    pub round_1: i32,
}

pub const ROUND0_BITS: i32 = 3;
pub const COMPOUND_ROUND1_BITS: i32 = 7;
pub const WIENER_ROUND0_BITS: i32 = 3;

// ---- av1/common/entropy.h ----

pub const TXB_SKIP_CONTEXTS: i32 = 13;
pub const EOB_COEF_CONTEXTS: i32 = 9;
pub const SIG_COEF_CONTEXTS_2D: i32 = 26;
pub const SIG_COEF_CONTEXTS_1D: i32 = 16;
pub const SIG_COEF_CONTEXTS_EOB: i32 = 4;

pub const SIG_COEF_CONTEXTS: i32 = SIG_COEF_CONTEXTS_2D + SIG_COEF_CONTEXTS_1D;

pub const DC_SIGN_CONTEXTS: i32 = 3;
pub const LEVEL_CONTEXTS: i32 = 21;
pub const NUM_BASE_LEVELS: i32 = 2;
pub const BR_CDF_SIZE: i32 = 4;

pub const COEFF_BASE_RANGE: i32 = 4 * (BR_CDF_SIZE - 1);

pub const COEFF_CONTEXT_BITS: i32 = 3;

pub const COEFF_CONTEXT_MASK: i32 = (1 << COEFF_CONTEXT_BITS) - 1;

pub const MAX_BASE_BR_RANGE: i32 = COEFF_BASE_RANGE + NUM_BASE_LEVELS + 1;

pub const TX_CLASS_2D: u32 = 0;
pub const TX_CLASS_HORIZ: u32 = 1;
pub const TX_CLASS_VERT: u32 = 2;
pub const TX_CLASSES: u32 = 3;

pub type TX_CLASS = u8;

pub type ENTROPY_CONTEXT = core::ffi::c_char;

// ---- av1/common/entropymode.h ----

pub const BLOCK_SIZE_GROUPS: i32 = 4;
pub const TX_SIZE_CONTEXTS: i32 = 3;
pub const PALETTE_COLOR_INDEX_CONTEXTS: i32 = 5;
pub const PALETTE_Y_MODE_CONTEXTS: i32 = 3;
pub const PALETTE_UV_MODE_CONTEXTS: i32 = 2;
pub const PALATTE_BSIZE_CTXS: i32 = 7;
pub const NUM_PALETTE_NEIGHBORS: i32 = 3;
pub const KF_MODE_CONTEXTS: i32 = 5;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct SCAN_ORDER {
    pub scan: *const i16,
    pub iscan: *const i16,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct frame_contexts {
    pub txb_skip_cdf: [[[aom_cdf_prob; 3]; 13]; 5],
    pub eob_extra_cdf: [[[[aom_cdf_prob; 3]; 9]; 2]; 5],
    pub dc_sign_cdf: [[[aom_cdf_prob; 3]; 3]; 2],
    pub eob_flag_cdf16: [[[aom_cdf_prob; 6]; 2]; 2],
    pub eob_flag_cdf32: [[[aom_cdf_prob; 7]; 2]; 2],
    pub eob_flag_cdf64: [[[aom_cdf_prob; 8]; 2]; 2],
    pub eob_flag_cdf128: [[[aom_cdf_prob; 9]; 2]; 2],
    pub eob_flag_cdf256: [[[aom_cdf_prob; 10]; 2]; 2],
    pub eob_flag_cdf512: [[[aom_cdf_prob; 11]; 2]; 2],
    pub eob_flag_cdf1024: [[[aom_cdf_prob; 12]; 2]; 2],
    pub coeff_base_eob_cdf: [[[[aom_cdf_prob; 4]; 4]; 2]; 5],
    pub coeff_base_cdf: [[[[aom_cdf_prob; 5]; 42]; 2]; 5],
    pub coeff_br_cdf: [[[[aom_cdf_prob; 5]; 21]; 2]; 5],
    pub newmv_cdf: [[aom_cdf_prob; 3]; 6],
    pub zeromv_cdf: [[aom_cdf_prob; 3]; 2],
    pub refmv_cdf: [[aom_cdf_prob; 3]; 6],
    pub drl_cdf: [[aom_cdf_prob; 3]; 3],
    pub inter_compound_mode_cdf: [[aom_cdf_prob; 9]; 8],
    pub compound_type_cdf: [[aom_cdf_prob; 3]; 22],
    pub wedge_idx_cdf: [[aom_cdf_prob; 17]; 22],
    pub interintra_cdf: [[aom_cdf_prob; 3]; 4],
    pub wedge_interintra_cdf: [[aom_cdf_prob; 3]; 22],
    pub interintra_mode_cdf: [[aom_cdf_prob; 5]; 4],
    pub motion_mode_cdf: [[aom_cdf_prob; 4]; 22],
    pub obmc_cdf: [[aom_cdf_prob; 3]; 22],
    pub palette_y_size_cdf: [[aom_cdf_prob; 8]; 7],
    pub palette_uv_size_cdf: [[aom_cdf_prob; 8]; 7],
    pub palette_y_color_index_cdf: [[[aom_cdf_prob; 9]; 5]; 7],
    pub palette_uv_color_index_cdf: [[[aom_cdf_prob; 9]; 5]; 7],
    pub palette_y_mode_cdf: [[[aom_cdf_prob; 3]; 3]; 7],
    pub palette_uv_mode_cdf: [[aom_cdf_prob; 3]; 2],
    pub comp_inter_cdf: [[aom_cdf_prob; 3]; 5],
    pub single_ref_cdf: [[[aom_cdf_prob; 3]; 6]; 3],
    pub comp_ref_type_cdf: [[aom_cdf_prob; 3]; 5],
    pub uni_comp_ref_cdf: [[[aom_cdf_prob; 3]; 3]; 3],
    pub comp_ref_cdf: [[[aom_cdf_prob; 3]; 3]; 3],
    pub comp_bwdref_cdf: [[[aom_cdf_prob; 3]; 2]; 3],
    pub txfm_partition_cdf: [[aom_cdf_prob; 3]; 21],
    pub compound_index_cdf: [[aom_cdf_prob; 3]; 6],
    pub comp_group_idx_cdf: [[aom_cdf_prob; 3]; 6],
    pub skip_mode_cdfs: [[aom_cdf_prob; 3]; 3],
    pub skip_txfm_cdfs: [[aom_cdf_prob; 3]; 3],
    pub intra_inter_cdf: [[aom_cdf_prob; 3]; 4],
    pub nmvc: nmv_context,
    pub ndvc: nmv_context,
    pub intrabc_cdf: [aom_cdf_prob; 3],
    pub seg: segmentation_probs,
    pub filter_intra_cdfs: [[aom_cdf_prob; 3]; 22],
    pub filter_intra_mode_cdf: [aom_cdf_prob; 6],
    pub switchable_restore_cdf: [aom_cdf_prob; 4],
    pub wiener_restore_cdf: [aom_cdf_prob; 3],
    pub sgrproj_restore_cdf: [aom_cdf_prob; 3],
    pub y_mode_cdf: [[aom_cdf_prob; 14]; 4],
    pub uv_mode_cdf: [[[aom_cdf_prob; 15]; 13]; 2],
    pub partition_cdf: [[aom_cdf_prob; 11]; 20],
    pub switchable_interp_cdf: [[aom_cdf_prob; 4]; 16],
    pub kf_y_cdf: [[[aom_cdf_prob; 14]; 5]; 5],
    pub angle_delta_cdf: [[aom_cdf_prob; 8]; 8],
    pub tx_size_cdf: [[[aom_cdf_prob; 4]; 3]; 4],
    pub delta_q_cdf: [aom_cdf_prob; 5],
    pub delta_lf_multi_cdf: [[aom_cdf_prob; 5]; 4],
    pub delta_lf_cdf: [aom_cdf_prob; 5],
    pub intra_ext_tx_cdf: [[[[aom_cdf_prob; 17]; 13]; 4]; 3],
    pub inter_ext_tx_cdf: [[[aom_cdf_prob; 17]; 4]; 4],
    pub cfl_sign_cdf: [aom_cdf_prob; 9],
    pub cfl_alpha_cdf: [[aom_cdf_prob; 17]; 6],
    pub initialized: i32,
}

pub type FRAME_CONTEXT = frame_contexts;

// ---- av1/common/entropymv.h ----

pub const MV_JOINTS: i32 = 4;
pub const MV_JOINT_ZERO: u32 = 0;
pub const MV_JOINT_HNZVZ: u32 = 1;
pub const MV_JOINT_HZVNZ: u32 = 2;
pub const MV_JOINT_HNZVNZ: u32 = 3;

pub type MV_JOINT_TYPE = u8;

pub const MV_CLASSES: i32 = 11;
pub const MV_CLASS_0: u32 = 0;
pub const MV_CLASS_1: u32 = 1;
pub const MV_CLASS_2: u32 = 2;
pub const MV_CLASS_3: u32 = 3;
pub const MV_CLASS_4: u32 = 4;
pub const MV_CLASS_5: u32 = 5;
pub const MV_CLASS_6: u32 = 6;
pub const MV_CLASS_7: u32 = 7;
pub const MV_CLASS_8: u32 = 8;
pub const MV_CLASS_9: u32 = 9;
pub const MV_CLASS_10: u32 = 10;

pub type MV_CLASS_TYPE = u8;

pub const CLASS0_BITS: i32 = 1;
pub const CLASS0_SIZE: i32 = 1 << CLASS0_BITS;

pub const MV_OFFSET_BITS: i32 = MV_CLASSES + CLASS0_BITS - 2;

pub const MV_FP_SIZE: i32 = 4;

pub const MV_MAX_BITS: i32 = MV_CLASSES + CLASS0_BITS + 2;

pub const MV_MAX: i32 = (1 << MV_MAX_BITS) - 1;

pub const MV_IN_USE_BITS: i32 = 14;
pub const MV_UPP: i32 = 1 << MV_IN_USE_BITS;
pub const MV_LOW: i32 = -(1 << MV_IN_USE_BITS);

#[derive(Copy, Clone)]
#[repr(C)]
pub struct nmv_component {
    pub classes_cdf: [aom_cdf_prob; 12],
    pub class0_fp_cdf: [[aom_cdf_prob; 5]; 2],
    pub fp_cdf: [aom_cdf_prob; 5],
    pub sign_cdf: [aom_cdf_prob; 3],
    pub class0_hp_cdf: [aom_cdf_prob; 3],
    pub hp_cdf: [aom_cdf_prob; 3],
    pub class0_cdf: [aom_cdf_prob; 3],
    pub bits_cdf: [[aom_cdf_prob; 3]; 10],
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct nmv_context {
    pub joints_cdf: [aom_cdf_prob; 5],
    pub comps: [nmv_component; 2],
}

pub const MV_SUBPEL_NONE: i32 = -1;
pub const MV_SUBPEL_LOW_PRECISION: i32 = 0;
pub const MV_SUBPEL_HIGH_PRECISION: i32 = 1;

pub type MvSubpelPrecision = i8;

// ---- av1/common/enums.h ----

pub const MAX_SB_SIZE_LOG2: i32 = 7;
pub const MAX_SB_SIZE: i32 = 1 << MAX_SB_SIZE_LOG2;
pub const MAX_SB_SQUARE: i32 = MAX_SB_SIZE * MAX_SB_SIZE;
pub const MIN_SB_SIZE_LOG2: i32 = 6;
pub const MI_SIZE_LOG2: i32 = 2;
pub const MI_SIZE: i32 = 1 << MI_SIZE_LOG2;
pub const MAX_MIB_SIZE_LOG2: i32 = MAX_SB_SIZE_LOG2 - MI_SIZE_LOG2;
pub const MAX_MIB_SIZE: i32 = 1 << MAX_MIB_SIZE_LOG2;
pub const MAX_MIB_MASK: i32 = MAX_MIB_SIZE - 1;
pub const MAX_TILE_ROWS: i32 = 64;
pub const MAX_TILE_COLS: i32 = 64;
pub const MAX_VARTX_DEPTH: i32 = 2;
pub const MI_SIZE_64X64: i32 = 64 >> MI_SIZE_LOG2;

pub const MAX_PALETTE_SQUARE: i32 = 64 * 64;

pub const PALETTE_MAX_SIZE: i32 = 8;
pub const PALETTE_MIN_SIZE: i32 = 2;
pub const FRAME_OFFSET_BITS: i32 = 5;
pub const FRAME_LF_COUNT: i32 = 4;
pub const DEFAULT_DELTA_LF_MULTI: i32 = 0;
pub const MAX_MODE_LF_DELTAS: i32 = 2;
pub const DIST_PRECISION_BITS: i32 = 4;
pub const PROFILE_BITS: i32 = 3;
pub const PROFILE_0: u32 = 0;
pub const PROFILE_1: u32 = 1;
pub const PROFILE_2: u32 = 2;
pub const MAX_PROFILES: u32 = 3;

pub type BITSTREAM_PROFILE = i8;

pub const OP_POINTS_CNT_MINUS_1_BITS: i32 = 5;
pub const OP_POINTS_IDC_BITS: i32 = 12;
pub const BLOCK_SIZES_ALL: BLOCK_SIZE = 22;
pub const BLOCK_SIZES: BLOCK_SIZE = 16;
pub const BLOCK_LARGEST: BLOCK_SIZE = 15;

pub type BLOCK_SIZE = u8;

pub const SQR_BLOCK_SIZES: i32 = 6;
pub const PARTITION_NONE: u32 = 0;
pub const PARTITION_HORZ_A: u32 = 4;
pub const PARTITION_HORZ_B: u32 = 5;
pub const PARTITION_VERT_A: u32 = 6;
pub const PARTITION_VERT_B: u32 = 7;
pub const PARTITION_HORZ_4: u32 = 8;
pub const PARTITION_VERT_4: u32 = 9;
pub const EXT_PARTITION_TYPES: u32 = 10;
pub const PARTITION_TYPES: u32 = 4;

pub type PARTITION_TYPE = u8;

pub type PARTITION_CONTEXT = core::ffi::c_char;

pub const PARTITION_PLOFFSET: i32 = 4;
pub const PARTITION_BLOCK_SIZES: i32 = 5;

pub const PARTITION_CONTEXTS: i32 = PARTITION_BLOCK_SIZES * PARTITION_PLOFFSET;

pub const MAX_TX_DEPTH: i32 = 2;
pub const MAX_TX_SIZE_LOG2: i32 = 6;
pub const MAX_TX_SIZE: i32 = 1 << MAX_TX_SIZE_LOG2;
pub const TX_PAD_HOR_LOG2: i32 = 2;
pub const TX_PAD_HOR: i32 = 4;
pub const TX_PAD_TOP: i32 = 0;
pub const TX_PAD_BOTTOM: i32 = 4;
pub const TX_PAD_VER: i32 = TX_PAD_TOP + TX_PAD_BOTTOM;
pub const TX_PAD_END: i32 = 16;

pub const MAX_TX_BLOCKS_IN_MAX_SB_LOG2: i32 = (MAX_SB_SIZE_LOG2 - MAX_TX_SIZE_LOG2) * 2;

pub const MAX_TX_BLOCKS_IN_MAX_SB: i32 = 1 << MAX_TX_BLOCKS_IN_MAX_SB_LOG2;

pub const ONLY_4X4: u32 = 0;
pub const TX_MODE_LARGEST: u32 = 1;
pub const TX_MODE_SELECT: u32 = 2;
pub const TX_MODES: u32 = 3;

pub type TX_MODE = u8;

pub const TX_TYPES_1D: u32 = 4;

pub type TX_TYPE_1D = u8;

pub const REG_REG: u32 = 0;
pub const REG_SMOOTH: u32 = 1;
pub const REG_SHARP: u32 = 2;
pub const SMOOTH_REG: u32 = 3;
pub const SMOOTH_SMOOTH: u32 = 4;
pub const SMOOTH_SHARP: u32 = 5;
pub const SHARP_REG: u32 = 6;
pub const SHARP_SMOOTH: u32 = 7;
pub const SHARP_SHARP: u32 = 8;

pub type DUAL_FILTER_TYPE = u8;

pub const EXT_TX_SIZES: i32 = 4;
pub const EXT_TX_SETS_INTER: i32 = 4;
pub const EXT_TX_SETS_INTRA: i32 = 3;
pub const AOM_LAST_FLAG: u32 = 1;
pub const AOM_LAST2_FLAG: u32 = 2;
pub const AOM_LAST3_FLAG: u32 = 4;
pub const AOM_GOLD_FLAG: u32 = 8;
pub const AOM_BWD_FLAG: u32 = 16;
pub const AOM_ALT2_FLAG: u32 = 32;
pub const AOM_ALT_FLAG: u32 = 64;
pub const AOM_REFFRAME_ALL: u32 = 127;
pub const UNIDIR_COMP_REFERENCE: u32 = 0;
pub const BIDIR_COMP_REFERENCE: u32 = 1;
pub const COMP_REFERENCE_TYPES: u32 = 2;

pub type COMP_REFERENCE_TYPE = u8;

pub const PLANE_TYPE_Y: u32 = 0;
pub const PLANE_TYPE_UV: u32 = 1;
pub const PLANE_TYPES: u32 = 2;

pub type PLANE_TYPE = u8;

pub const CFL_ALPHABET_SIZE_LOG2: i32 = 4;

pub const CFL_ALPHABET_SIZE: i32 = 1 << CFL_ALPHABET_SIZE_LOG2;

pub const CFL_MAGS_SIZE: i32 = (2 << CFL_ALPHABET_SIZE_LOG2) + 1;

pub const CFL_INDEX_ZERO: i32 = CFL_ALPHABET_SIZE;
pub const CFL_PRED_U: u32 = 0;
pub const CFL_PRED_V: u32 = 1;
pub const CFL_PRED_PLANES: u32 = 2;

pub type CFL_PRED_TYPE = u8;

pub const CFL_SIGN_ZERO: u32 = 0;
pub const CFL_SIGN_NEG: u32 = 1;
pub const CFL_SIGN_POS: u32 = 2;
pub const CFL_SIGNS: u32 = 3;

pub type CFL_SIGN_TYPE = u8;

pub const CFL_DISALLOWED: u32 = 0;
pub const CFL_ALLOWED: u32 = 1;
pub const CFL_ALLOWED_TYPES: u32 = 2;

pub type CFL_ALLOWED_TYPE = u8;

pub const PALETTE_MAP: u32 = 0;
pub const COLOR_MAP_TYPES: u32 = 1;

pub type COLOR_MAP_TYPE = u8;

pub const TWO_COLORS: u32 = 0;
pub const THREE_COLORS: u32 = 1;
pub const FOUR_COLORS: u32 = 2;
pub const FIVE_COLORS: u32 = 3;
pub const SIX_COLORS: u32 = 4;
pub const SEVEN_COLORS: u32 = 5;
pub const EIGHT_COLORS: u32 = 6;
pub const PALETTE_SIZES: u32 = 7;
pub const PALETTE_COLOR_ONE: u32 = 0;
pub const PALETTE_COLOR_TWO: u32 = 1;
pub const PALETTE_COLOR_THREE: u32 = 2;
pub const PALETTE_COLOR_FOUR: u32 = 3;
pub const PALETTE_COLOR_FIVE: u32 = 4;
pub const PALETTE_COLOR_SIX: u32 = 5;
pub const PALETTE_COLOR_SEVEN: u32 = 6;
pub const PALETTE_COLOR_EIGHT: u32 = 7;
pub const PALETTE_COLORS: u32 = 8;
pub const NEAREST_NEARESTMV: u32 = 17;
pub const NEAR_NEARMV: u32 = 18;
pub const NEAREST_NEWMV: u32 = 19;
pub const NEW_NEARESTMV: u32 = 20;
pub const NEAR_NEWMV: u32 = 21;
pub const NEW_NEARMV: u32 = 22;
pub const GLOBAL_GLOBALMV: u32 = 23;
pub const NEW_NEWMV: u32 = 24;
pub const PRED_MODE_INVALID: u32 = 25;
pub const INTRA_MODE_START: u32 = 0;
pub const INTRA_MODE_END: u32 = 13;
pub const DIR_MODE_START: u32 = 1;
pub const DIR_MODE_END: u32 = 9;
pub const INTRA_MODE_NUM: u32 = 13;
pub const SINGLE_INTER_MODE_START: u32 = 13;
pub const SINGLE_INTER_MODE_END: u32 = 17;
pub const SINGLE_INTER_MODE_NUM: u32 = 4;
pub const COMP_INTER_MODE_START: u32 = 17;
pub const COMP_INTER_MODE_END: u32 = 25;
pub const COMP_INTER_MODE_NUM: u32 = 8;
pub const INTER_MODE_START: u32 = 13;
pub const INTER_MODE_END: u32 = 25;
pub const INTRA_MODES: u32 = 13;

pub type PREDICTION_MODE = u8;

pub const UV_DC_PRED: u32 = 0;
pub const UV_V_PRED: u32 = 1;
pub const UV_H_PRED: u32 = 2;
pub const UV_D45_PRED: u32 = 3;
pub const UV_D135_PRED: u32 = 4;
pub const UV_D113_PRED: u32 = 5;
pub const UV_D157_PRED: u32 = 6;
pub const UV_D203_PRED: u32 = 7;
pub const UV_D67_PRED: u32 = 8;
pub const UV_SMOOTH_PRED: u32 = 9;
pub const UV_SMOOTH_V_PRED: u32 = 10;
pub const UV_SMOOTH_H_PRED: u32 = 11;
pub const UV_PAETH_PRED: u32 = 12;
pub const UV_CFL_PRED: u32 = 13;
pub const UV_INTRA_MODES: u32 = 14;
pub const UV_MODE_INVALID: u32 = 15;

pub type UV_PREDICTION_MODE = u8;

pub const TOP_INTRA_MODEL_COUNT: i32 = 4;
pub const SIMPLE_TRANSLATION: u32 = 0;
pub const OBMC_CAUSAL: u32 = 1;
pub const WARPED_CAUSAL: u32 = 2;
pub const MOTION_MODES: u32 = 3;

pub type MOTION_MODE = u8;

pub const II_DC_PRED: u32 = 0;
pub const II_V_PRED: u32 = 1;
pub const II_H_PRED: u32 = 2;
pub const II_SMOOTH_PRED: u32 = 3;
pub const INTERINTRA_MODES: u32 = 4;

pub type INTERINTRA_MODE = u8;

pub const COMPOUND_AVERAGE: u32 = 0;
pub const COMPOUND_DISTWTD: u32 = 1;
pub const COMPOUND_WEDGE: u32 = 2;
pub const COMPOUND_DIFFWTD: u32 = 3;
pub const COMPOUND_TYPES: u32 = 4;
pub const MASKED_COMPOUND_TYPES: u32 = 2;

pub type COMPOUND_TYPE = u8;

pub const FILTER_DC_PRED: u32 = 0;
pub const FILTER_V_PRED: u32 = 1;
pub const FILTER_H_PRED: u32 = 2;
pub const FILTER_D157_PRED: u32 = 3;
pub const FILTER_PAETH_PRED: u32 = 4;
pub const FILTER_INTRA_MODES: u32 = 5;

pub type FILTER_INTRA_MODE = u8;

pub const SEQ_LEVEL_2_0: u32 = 0;
pub const SEQ_LEVEL_2_1: u32 = 1;
pub const SEQ_LEVEL_2_2: u32 = 2;
pub const SEQ_LEVEL_2_3: u32 = 3;
pub const SEQ_LEVEL_3_0: u32 = 4;
pub const SEQ_LEVEL_3_1: u32 = 5;
pub const SEQ_LEVEL_3_2: u32 = 6;
pub const SEQ_LEVEL_3_3: u32 = 7;
pub const SEQ_LEVEL_4_0: u32 = 8;
pub const SEQ_LEVEL_4_1: u32 = 9;
pub const SEQ_LEVEL_4_2: u32 = 10;
pub const SEQ_LEVEL_4_3: u32 = 11;
pub const SEQ_LEVEL_5_0: u32 = 12;
pub const SEQ_LEVEL_5_1: u32 = 13;
pub const SEQ_LEVEL_5_2: u32 = 14;
pub const SEQ_LEVEL_5_3: u32 = 15;
pub const SEQ_LEVEL_6_0: u32 = 16;
pub const SEQ_LEVEL_6_1: u32 = 17;
pub const SEQ_LEVEL_6_2: u32 = 18;
pub const SEQ_LEVEL_6_3: u32 = 19;
pub const SEQ_LEVEL_7_0: u32 = 20;
pub const SEQ_LEVEL_7_1: u32 = 21;
pub const SEQ_LEVEL_7_2: u32 = 22;
pub const SEQ_LEVEL_7_3: u32 = 23;
pub const SEQ_LEVEL_8_0: u32 = 24;
pub const SEQ_LEVEL_8_1: u32 = 25;
pub const SEQ_LEVEL_8_2: u32 = 26;
pub const SEQ_LEVEL_8_3: u32 = 27;
pub const SEQ_LEVELS: u32 = 28;
pub const SEQ_LEVEL_MAX: u32 = 31;
pub const SEQ_LEVEL_KEEP_STATS: u32 = 32;

pub type AV1_LEVEL = u8;

pub const LEVEL_BITS: i32 = 5;
pub const DIRECTIONAL_MODES: i32 = 8;
pub const MAX_ANGLE_DELTA: i32 = 3;
pub const ANGLE_STEP: i32 = 3;
pub const SKIP_CONTEXTS: i32 = 3;
pub const SKIP_MODE_CONTEXTS: i32 = 3;
pub const COMP_INDEX_CONTEXTS: i32 = 6;
pub const COMP_GROUP_IDX_CONTEXTS: i32 = 6;
pub const NEWMV_MODE_CONTEXTS: i32 = 6;
pub const GLOBALMV_MODE_CONTEXTS: i32 = 2;
pub const REFMV_MODE_CONTEXTS: i32 = 6;
pub const DRL_MODE_CONTEXTS: i32 = 3;
pub const GLOBALMV_OFFSET: i32 = 3;
pub const REFMV_OFFSET: i32 = 4;

pub const NEWMV_CTX_MASK: i32 = (1 << GLOBALMV_OFFSET) - 1;

pub const GLOBALMV_CTX_MASK: i32 = (1 << REFMV_OFFSET - GLOBALMV_OFFSET) - 1;

pub const REFMV_CTX_MASK: i32 = (1 << 8 - REFMV_OFFSET) - 1;

pub const INTER_MODE_CONTEXTS: i32 = 8;
pub const DELTA_Q_SMALL: i32 = 3;
pub const DELTA_Q_PROBS: i32 = 3;
pub const DEFAULT_DELTA_Q_RES_PERCEPTUAL: i32 = 4;
pub const DEFAULT_DELTA_Q_RES_OBJECTIVE: i32 = 4;
pub const DEFAULT_DELTA_Q_RES_DUCKY_ENCODE: i32 = 4;
pub const DELTA_LF_SMALL: i32 = 3;
pub const DELTA_LF_PROBS: i32 = 3;
pub const DEFAULT_DELTA_LF_RES: i32 = 2;
pub const MAX_MV_REF_CANDIDATES: i32 = 2;
pub const MAX_REF_MV_STACK_SIZE: i32 = 8;
pub const USABLE_REF_MV_STACK_SIZE: i32 = 4;
pub const REF_CAT_LEVEL: i32 = 640;
pub const INTRA_INTER_CONTEXTS: i32 = 4;
pub const COMP_INTER_CONTEXTS: i32 = 5;
pub const REF_CONTEXTS: i32 = 3;
pub const COMP_REF_TYPE_CONTEXTS: i32 = 5;
pub const UNI_COMP_REF_CONTEXTS: i32 = 3;

pub type TXFM_CONTEXT = u8;

pub const NONE_FRAME: i32 = -1;
pub const INTRA_FRAME: i32 = 0;
pub const REF_FRAMES: i32 = 8;
pub const EXTREF_FRAME: i32 = 8;
pub const INTER_REFS_PER_FRAME: i32 = 7;
pub const FWD_REFS: i32 = 4;
pub const BWD_REFS: i32 = 3;
pub const SINGLE_REFS: i32 = 7;
pub const REF_FRAMES_LOG2: i32 = 3;
pub const FRAME_BUFFERS_ALLINTRA: i32 = 2;
pub const SELECT_ALL_BUF_SLOTS: i32 = 0xff;
pub const LAST_LAST2_FRAMES: u32 = 0;
pub const LAST_LAST3_FRAMES: u32 = 1;
pub const LAST_GOLDEN_FRAMES: u32 = 2;
pub const BWDREF_ALTREF_FRAMES: u32 = 3;
pub const LAST2_LAST3_FRAMES: u32 = 4;
pub const LAST2_GOLDEN_FRAMES: u32 = 5;
pub const LAST3_GOLDEN_FRAMES: u32 = 6;
pub const BWDREF_ALTREF2_FRAMES: u32 = 7;
pub const ALTREF2_ALTREF_FRAMES: u32 = 8;
pub const TOTAL_UNIDIR_COMP_REFS: u32 = 9;
pub const UNIDIR_COMP_REFS: u32 = 4;

pub type MV_REFERENCE_FRAME = i8;

pub const RESTORE_NONE: RestorationType = 0;
pub const RESTORE_WIENER: RestorationType = 1;
pub const RESTORE_SGRPROJ: RestorationType = 2;
pub const RESTORE_SWITCHABLE: RestorationType = 3;
pub const RESTORE_SWITCHABLE_TYPES: RestorationType = 3;
pub const RESTORE_TYPES: RestorationType = 4;

pub type RestorationType = u32;

pub const SCALABILITY_L1T2: u32 = 0;
pub const SCALABILITY_L1T3: u32 = 1;
pub const SCALABILITY_L2T1: u32 = 2;
pub const SCALABILITY_L2T2: u32 = 3;
pub const SCALABILITY_L2T3: u32 = 4;
pub const SCALABILITY_S2T1: u32 = 5;
pub const SCALABILITY_S2T2: u32 = 6;
pub const SCALABILITY_S2T3: u32 = 7;
pub const SCALABILITY_L2T1h: u32 = 8;
pub const SCALABILITY_L2T2h: u32 = 9;
pub const SCALABILITY_L2T3h: u32 = 10;
pub const SCALABILITY_S2T1h: u32 = 11;
pub const SCALABILITY_S2T2h: u32 = 12;
pub const SCALABILITY_S2T3h: u32 = 13;
pub const SCALABILITY_SS: u32 = 14;
pub const SUPERRES_SCALE_BITS: i32 = 3;

pub const SUPERRES_SCALE_DENOMINATOR_MIN: i32 = SCALE_NUMERATOR + 1;

pub const MAX_EXTERNAL_REFERENCES: i32 = 128;
pub const MAX_TILES: i32 = 512;

// ---- av1/common/filter.h ----

pub const EIGHTTAP_REGULAR: InterpFilter = 0;
pub const EIGHTTAP_SMOOTH: InterpFilter = 1;
pub const MULTITAP_SHARP: InterpFilter = 2;
pub const BILINEAR: InterpFilter = 3;
pub const MULTITAP_SHARP2: InterpFilter = 4;
pub const INTERP_FILTERS_ALL: InterpFilter = 5;
pub const SWITCHABLE_FILTERS: InterpFilter = 3;
pub const SWITCHABLE: InterpFilter = 4;
pub const EXTRA_FILTERS: InterpFilter = 2;
pub const INTERP_INVALID: InterpFilter = 255;

pub type InterpFilter = u8;

pub const USE_2_TAPS_ORIG: u32 = 0;
pub const USE_2_TAPS: u32 = 1;
pub const USE_4_TAPS: u32 = 2;
pub const USE_8_TAPS: u32 = 3;

pub type SUBPEL_SEARCH_TYPE = u8;

pub const INTERP_EVAL_LUMA_EVAL_CHROMA: u32 = 0;
pub const INTERP_SKIP_LUMA_EVAL_CHROMA: u32 = 1;
pub const INTERP_EVAL_LUMA_SKIP_CHROMA: u32 = 2;
pub const INTERP_SKIP_LUMA_SKIP_CHROMA: u32 = 3;
pub const INTERP_HORZ_NEQ_VERT_NEQ: u32 = 0;
pub const INTERP_HORZ_EQ_VERT_NEQ: u32 = 1;
pub const INTERP_HORZ_NEQ_VERT_EQ: u32 = 2;
pub const INTERP_HORZ_EQ_VERT_EQ: u32 = 3;
pub const INTERP_PRED_TYPE_ALL: u32 = 4;

pub type INTERP_PRED_TYPE = u8;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct InterpFilters {
    pub y_filter: u16,
    pub x_filter: u16,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub union int_interpfilters {
    pub as_int: u32,
    pub as_filters: InterpFilters,
}

pub const LOG_SWITCHABLE_FILTERS: i32 = 2;
pub const ALLOW_ALL_INTERP_FILT_MASK: i32 = 0x1ff;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct InterpFilterParams {
    pub filter_ptr: *const i16,
    pub taps: u16,
    pub interp_filter: InterpFilter,
}

// ---- av1/common/frame_buffers.h ----

#[derive(Copy, Clone)]
#[repr(C)]
pub struct InternalFrameBuffer {
    pub data: *mut u8,
    pub size: usize,
    pub in_use: i32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct InternalFrameBufferList {
    pub num_internal_frame_buffers: i32,
    pub int_fb: *mut InternalFrameBuffer,
}

// ---- av1/common/idct.h ----

pub const MAX_TX_SCALE: i32 = 1;

// ---- av1/common/mv.h ----

pub const INVALID_MV: u32 = 0x80008000 as u32;
pub const INVALID_MV_ROW_COL: i32 = -32768;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct fullpel_mv {
    pub row: i16,
    pub col: i16,
}

pub type FULLPEL_MV = fullpel_mv;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct mv {
    pub row: i16,
    pub col: i16,
}

pub type MV = mv;

#[derive(Copy, Clone)]
#[repr(C)]
pub union int_mv {
    pub as_int: u32,
    pub as_mv: MV,
    pub as_fullmv: FULLPEL_MV,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct mv32 {
    pub row: i32,
    pub col: i32,
}

pub type MV32 = mv32;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct FullMvLimits {
    pub col_min: i32,
    pub col_max: i32,
    pub row_min: i32,
    pub row_max: i32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct SubpelMvLimits {
    pub col_min: i32,
    pub col_max: i32,
    pub row_min: i32,
    pub row_max: i32,
}

pub const WARPEDMODEL_PREC_BITS: i32 = 16;

pub const WARPEDMODEL_TRANS_CLAMP: i32 = 128 << WARPEDMODEL_PREC_BITS;

pub const WARPEDMODEL_NONDIAGAFFINE_CLAMP: i32 = 1 << WARPEDMODEL_PREC_BITS - 3;

pub const WARPEDPIXEL_PREC_BITS: i32 = 6;

pub const WARPEDPIXEL_PREC_SHIFTS: i32 = 1 << WARPEDPIXEL_PREC_BITS;

pub const WARP_PARAM_REDUCE_BITS: i32 = 6;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct WarpTypesAllowed {
    pub global_warp_allowed: i32,
    pub local_warp_allowed: i32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct WarpedMotionParams {
    pub wmmat: [i32; 6],
    pub alpha: i16,
    pub beta: i16,
    pub gamma: i16,
    pub delta: i16,
    pub wmtype: TransformationType,
    pub invalid: i8,
}

pub const SUBEXPFIN_K: i32 = 3;
pub const GM_TRANS_PREC_BITS: i32 = 6;
pub const GM_ABS_TRANS_BITS: i32 = 12;

pub const GM_ABS_TRANS_ONLY_BITS: i32 = GM_ABS_TRANS_BITS - GM_TRANS_PREC_BITS + 3;

pub const GM_TRANS_PREC_DIFF: i32 = WARPEDMODEL_PREC_BITS - GM_TRANS_PREC_BITS;

pub const GM_TRANS_ONLY_PREC_DIFF: i32 = WARPEDMODEL_PREC_BITS - 3;

pub const GM_TRANS_DECODE_FACTOR: i32 = 1 << GM_TRANS_PREC_DIFF;

pub const GM_TRANS_ONLY_DECODE_FACTOR: i32 = 1 << GM_TRANS_ONLY_PREC_DIFF;

pub const GM_ALPHA_PREC_BITS: i32 = 15;
pub const GM_ABS_ALPHA_BITS: i32 = 12;

pub const GM_ALPHA_PREC_DIFF: i32 = WARPEDMODEL_PREC_BITS - GM_ALPHA_PREC_BITS;

pub const GM_ALPHA_DECODE_FACTOR: i32 = 1 << GM_ALPHA_PREC_DIFF;

pub const GM_TRANS_MAX: i32 = 1 << GM_ABS_TRANS_BITS;
pub const GM_ALPHA_MAX: i32 = 1 << GM_ABS_ALPHA_BITS;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct candidate_mv {
    pub this_mv: int_mv,
    pub comp_mv: int_mv,
}

pub type CANDIDATE_MV = candidate_mv;

// ---- av1/common/mvref_common.h ----

pub const MVREF_ROW_COLS: i32 = 3;

pub const REFMVS_LIMIT: i32 = (1 << 12) - 1;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct position {
    pub row: i32,
    pub col: i32,
}

pub type POSITION = position;

pub const MV_BORDER: i32 = 16 << 3;

pub const INTRABC_DELAY_PIXELS: i32 = 256;

pub const INTRABC_DELAY_SB64: i32 = INTRABC_DELAY_PIXELS / 64;

// ---- av1/common/obmc.h ----

pub type overlappable_nb_visitor_t = Option<
    unsafe extern "C-unwind" fn(
        *mut MACROBLOCKD,
        i32,
        i32,
        u8,
        i32,
        *mut MB_MODE_INFO,
        *mut core::ffi::c_void,
        i32,
    ) -> (),
>;

// ---- av1/common/obu_util.h ----

#[derive(Copy, Clone)]
#[repr(C)]
pub struct ObuHeader {
    pub size: usize,
    pub type_0: OBU_TYPE,
    pub has_size_field: i32,
    pub has_extension: i32,
    pub temporal_layer_id: i32,
    pub spatial_layer_id: i32,
}

// ---- av1/common/quant_common.h ----

pub const MINQ: i32 = 0;
pub const MAXQ: i32 = 255;
pub const QINDEX_RANGE: i32 = MAXQ - MINQ + 1;
pub const QINDEX_BITS: i32 = 8;
pub const QM_LEVEL_BITS: i32 = 4;
pub const NUM_QM_LEVELS: i32 = 1 << QM_LEVEL_BITS;
pub const DEFAULT_QM_Y: i32 = 10;
pub const DEFAULT_QM_U: i32 = 11;
pub const DEFAULT_QM_V: i32 = 12;
pub const DEFAULT_QM_FIRST: i32 = 5;
pub const DEFAULT_QM_LAST: i32 = 9;
pub const DEFAULT_QM_FIRST_ALLINTRA: i32 = 4;
pub const DEFAULT_QM_LAST_ALLINTRA: i32 = 10;
pub const QM_FIRST_IQ_SSIMULACRA2: i32 = 2;
pub const QM_LAST_IQ_SSIMULACRA2: i32 = 10;

// ---- av1/common/reconinter.h ----

pub const MAX_WEDGE_TYPES: i32 = 16;
pub const WEDGE_WEIGHT_BITS: i32 = 6;
pub const WEDGE_HORIZONTAL: u32 = 0;
pub const WEDGE_VERTICAL: u32 = 1;
pub const WEDGE_OBLIQUE27: u32 = 2;
pub const WEDGE_OBLIQUE63: u32 = 3;
pub const WEDGE_OBLIQUE117: u32 = 4;
pub const WEDGE_OBLIQUE153: u32 = 5;
pub const WEDGE_DIRECTIONS: u32 = 6;

pub type WedgeDirectionType = u8;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct wedge_code_type {
    pub direction: WedgeDirectionType,
    pub x_offset: i32,
    pub y_offset: i32,
}

pub type wedge_masks_type = [u32; 16];

#[derive(Copy, Clone)]
#[repr(C)]
pub struct wedge_params_type {
    pub wedge_types: i32,
    pub codebook: *const wedge_code_type,
    pub signflip: *const u8,
    pub masks: *const wedge_masks_type,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct SubpelParams {
    pub xs: i32,
    pub ys: i32,
    pub subpel_x: i32,
    pub subpel_y: i32,
    pub pos_x: i32,
    pub pos_y: i32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct build_prediction_ctxt {
    pub cm: *const AV1_COMMON,
    pub tmp_buf: *mut *mut u8,
    pub tmp_width: *mut i32,
    pub tmp_height: *mut i32,
    pub tmp_stride: *mut i32,
    pub mb_to_far_edge: i32,
    pub dcb: *mut core::ffi::c_void,
}

pub type InterPredMode = u32;

pub const TRANSLATION_PRED: InterPredMode = 0;
pub const WARP_PRED: InterPredMode = 1;

pub type InterCompMode = u32;

pub const UNIFORM_SINGLE: InterCompMode = 0;
pub const UNIFORM_COMP: InterCompMode = 1;
pub const MASK_COMP: InterCompMode = 2;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct InterPredParams {
    pub mode: InterPredMode,
    pub comp_mode: InterCompMode,
    pub warp_params: WarpedMotionParams,
    pub conv_params: ConvolveParams,
    pub interp_filter_params: [*const InterpFilterParams; 2],
    pub block_width: i32,
    pub block_height: i32,
    pub pix_row: i32,
    pub pix_col: i32,
    pub ref_frame_buf: buf_2d,
    pub subsampling_x: i32,
    pub subsampling_y: i32,
    pub scale_factors: *const scale_factors,
    pub bit_depth: i32,
    pub use_hbd_buf: i32,
    pub mask_comp: INTERINTER_COMPOUND_DATA,
    pub sb_type: BLOCK_SIZE,
    pub is_intrabc: i32,
    pub top: i32,
    pub left: i32,
}

// ---- av1/common/resize.h ----

pub const UPSCALE_NORMATIVE_TAPS: i32 = 8;

// ---- av1/common/restoration.h ----

pub const AOM_RESTORATION_FRAME_BORDER: i32 = 32;
pub const RESTORATION_PROC_UNIT_SIZE: i32 = 64;
pub const RESTORATION_UNIT_OFFSET: i32 = 8;
pub const SGRPROJ_BORDER_VERT: i32 = 3;
pub const SGRPROJ_BORDER_HORZ: i32 = 3;
pub const WIENER_HALFWIN: i32 = 3;
pub const RESTORATION_BORDER_VERT: i32 = 3;
pub const RESTORATION_BORDER_HORZ: i32 = 3;
pub const RESTORATION_BORDER: i32 = 3;
pub const RESTORATION_CTX_VERT: i32 = 2;
pub const RESTORATION_EXTRA_HORZ: i32 = 4;
pub const RESTORATION_UNITSIZE_MAX: i32 = 256;

pub const RESTORATION_UNITPELS_HORZ_MAX: i32 =
    RESTORATION_UNITSIZE_MAX * 3 / 2 + 2 * RESTORATION_BORDER_HORZ + 16;

pub const RESTORATION_UNITPELS_VERT_MAX: i32 =
    RESTORATION_UNITSIZE_MAX * 3 / 2 + 2 * RESTORATION_BORDER_VERT + RESTORATION_UNIT_OFFSET;

pub const RESTORATION_UNITPELS_MAX: i32 =
    RESTORATION_UNITPELS_HORZ_MAX * RESTORATION_UNITPELS_VERT_MAX;

pub const SGRPROJ_PARAMS_BITS: i32 = 4;

pub const SGRPROJ_PARAMS: i32 = 1 << SGRPROJ_PARAMS_BITS;

pub const SGRPROJ_PRJ_BITS: i32 = 7;
pub const SGRPROJ_RST_BITS: i32 = 4;

pub const SGRPROJ_PRJ_MIN0: i32 = -(1 << SGRPROJ_PRJ_BITS) * 3 / 4;

pub const SGRPROJ_PRJ_MAX0: i32 = SGRPROJ_PRJ_MIN0 + (1 << SGRPROJ_PRJ_BITS) - 1;

pub const SGRPROJ_PRJ_MIN1: i32 = -(1 << SGRPROJ_PRJ_BITS) / 4;

pub const SGRPROJ_PRJ_MAX1: i32 = SGRPROJ_PRJ_MIN1 + (1 << SGRPROJ_PRJ_BITS) - 1;

pub const SGRPROJ_PRJ_SUBEXP_K: i32 = 4;

pub const WIENER_WIN: i32 = 2 * WIENER_HALFWIN + 1;

pub const WIENER_WIN2: i32 = (2 * WIENER_HALFWIN + 1) * (2 * WIENER_HALFWIN + 1);

pub const WIENER_WIN_CHROMA: i32 = WIENER_WIN - 2;
pub const WIENER_WIN_REDUCED: i32 = WIENER_WIN - 2;
pub const WIENER_STATS_DOWNSAMPLE_FACTOR: i32 = 4;
pub const WIENER_FILT_PREC_BITS: i32 = 7;

pub const WIENER_FILT_STEP: i32 = 1 << WIENER_FILT_PREC_BITS;

pub const WIENER_FILT_TAP0_MIDV: i32 = 3;
pub const WIENER_FILT_TAP1_MIDV: i32 = -7;
pub const WIENER_FILT_TAP2_MIDV: i32 = 15;

pub const WIENER_FILT_TAP3_MIDV: i32 =
    WIENER_FILT_STEP - 2 * (WIENER_FILT_TAP0_MIDV + WIENER_FILT_TAP1_MIDV + WIENER_FILT_TAP2_MIDV);

pub const WIENER_FILT_TAP0_BITS: i32 = 4;
pub const WIENER_FILT_TAP1_BITS: i32 = 5;
pub const WIENER_FILT_TAP2_BITS: i32 = 6;

pub const WIENER_FILT_TAP0_MINV: i32 = WIENER_FILT_TAP0_MIDV - (1 << WIENER_FILT_TAP0_BITS) / 2;

pub const WIENER_FILT_TAP1_MINV: i32 = WIENER_FILT_TAP1_MIDV - (1 << WIENER_FILT_TAP1_BITS) / 2;

pub const WIENER_FILT_TAP2_MINV: i32 = WIENER_FILT_TAP2_MIDV - (1 << WIENER_FILT_TAP2_BITS) / 2;

pub const WIENER_FILT_TAP0_MAXV: i32 = WIENER_FILT_TAP0_MIDV - 1 + (1 << WIENER_FILT_TAP0_BITS) / 2;

pub const WIENER_FILT_TAP1_MAXV: i32 = WIENER_FILT_TAP1_MIDV - 1 + (1 << WIENER_FILT_TAP1_BITS) / 2;

pub const WIENER_FILT_TAP2_MAXV: i32 = WIENER_FILT_TAP2_MIDV - 1 + (1 << WIENER_FILT_TAP2_BITS) / 2;

pub const WIENER_FILT_TAP0_SUBEXP_K: i32 = 1;
pub const WIENER_FILT_TAP1_SUBEXP_K: i32 = 2;
pub const WIENER_FILT_TAP2_SUBEXP_K: i32 = 3;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct sgr_params_type {
    pub r: [i32; 2],
    pub s: [i32; 2],
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct RestorationUnitInfo {
    pub restoration_type: RestorationType,
    pub wiener_info: WienerInfo,
    pub sgrproj_info: SgrprojInfo,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct RestorationLineBuffers {
    pub tmp_save_above: [[u16; 392]; 3],
    pub tmp_save_below: [[u16; 392]; 3],
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct RestorationStripeBoundaries {
    pub stripe_boundary_above: *mut u8,
    pub stripe_boundary_below: *mut u8,
    pub stripe_boundary_stride: i32,
    pub stripe_boundary_size: i32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct RestorationInfo {
    pub frame_restoration_type: RestorationType,
    pub restoration_unit_size: i32,
    pub num_rest_units: i32,
    pub vert_units: i32,
    pub horz_units: i32,
    pub unit_info: *mut RestorationUnitInfo,
    pub boundaries: RestorationStripeBoundaries,
    pub optimized_lr: i32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct RestorationTileLimits {
    pub h_start: i32,
    pub h_end: i32,
    pub v_start: i32,
    pub v_end: i32,
}

pub type rest_unit_visitor_t = Option<
    unsafe extern "C-unwind" fn(
        *const RestorationTileLimits,
        i32,
        *mut core::ffi::c_void,
        *mut i32,
        *mut RestorationLineBuffers,
        *mut aom_internal_error_info,
    ) -> (),
>;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct FilterFrameCtxt {
    pub rsi: *const RestorationInfo,
    pub ss_x: i32,
    pub ss_y: i32,
    pub plane_w: i32,
    pub plane_h: i32,
    pub highbd: i32,
    pub bit_depth: i32,
    pub data8: *mut u8,
    pub dst8: *mut u8,
    pub data_stride: i32,
    pub dst_stride: i32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct AV1LrStruct {
    pub on_rest_unit: rest_unit_visitor_t,
    pub ctxt: [FilterFrameCtxt; 3],
    pub frame: *mut YV12_BUFFER_CONFIG,
    pub dst: *mut YV12_BUFFER_CONFIG,
}

pub type sync_read_fn_t =
    Option<unsafe extern "C-unwind" fn(*mut core::ffi::c_void, i32, i32, i32) -> ()>;

pub type sync_write_fn_t =
    Option<unsafe extern "C-unwind" fn(*mut core::ffi::c_void, i32, i32, i32, i32) -> ()>;

// ---- av1/common/scale.h ----

pub const SCALE_NUMERATOR: i32 = 8;
pub const REF_SCALE_SHIFT: i32 = 14;
pub const REF_NO_SCALE: i32 = 1 << REF_SCALE_SHIFT;
pub const REF_INVALID_SCALE: i32 = -1;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct scale_factors {
    pub x_scale_fp: i32,
    pub y_scale_fp: i32,
    pub x_step_q4: i32,
    pub y_step_q4: i32,
}

// ---- av1/common/seg_common.h ----

pub const MAX_SEGMENTS: i32 = 8;
pub const SEG_TEMPORAL_PRED_CTXS: i32 = 3;
pub const SPATIAL_PREDICTION_PROBS: i32 = 3;
pub const SEG_LVL_ALT_Q: u32 = 0;
pub const SEG_LVL_ALT_LF_Y_V: u32 = 1;
pub const SEG_LVL_ALT_LF_Y_H: u32 = 2;
pub const SEG_LVL_ALT_LF_U: u32 = 3;
pub const SEG_LVL_ALT_LF_V: u32 = 4;
pub const SEG_LVL_REF_FRAME: u32 = 5;
pub const SEG_LVL_SKIP: u32 = 6;
pub const SEG_LVL_GLOBALMV: u32 = 7;
pub const SEG_LVL_MAX: u32 = 8;

pub type SEG_LVL_FEATURES = u8;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct segmentation {
    pub enabled: u8,
    pub update_map: u8,
    pub update_data: u8,
    pub temporal_update: u8,
    pub feature_data: [[i16; 8]; 8],
    pub feature_mask: [u32; 8],
    pub last_active_segid: i32,
    pub segid_preskip: u8,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct segmentation_probs {
    pub pred_cdf: [[aom_cdf_prob; 3]; 3],
    pub spatial_pred_seg_cdf: [[aom_cdf_prob; 9]; 3],
}

// ---- av1/common/thread_common.h ----

#[derive(Copy, Clone)]
#[repr(C)]
pub struct AV1LfMTInfo {
    pub mi_row: i32,
    pub plane: i32,
    pub dir: i32,
    pub lpf_opt_level: i32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct AV1LfSyncData {
    pub mutex_: [*mut pthread_mutex_t; 3],
    pub cond_: [*mut pthread_cond_t; 3],
    pub cur_sb_col: [*mut i32; 3],
    pub sync_range: i32,
    pub rows: i32,
    pub lfdata: *mut LFWorkerData,
    pub num_workers: i32,
    pub job_mutex: *mut pthread_mutex_t,
    pub job_queue: *mut AV1LfMTInfo,
    pub jobs_enqueued: i32,
    pub jobs_dequeued: i32,
    pub lf_mt_exit: bool,
}

pub type AV1LfSync = AV1LfSyncData;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct AV1LrMTInfo {
    pub v_start: i32,
    pub v_end: i32,
    pub lr_unit_row: i32,
    pub plane: i32,
    pub sync_mode: i32,
    pub v_copy_start: i32,
    pub v_copy_end: i32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct LoopRestorationWorkerData {
    pub rst_tmpbuf: *mut i32,
    pub rlbs: *mut core::ffi::c_void,
    pub lr_ctxt: *mut core::ffi::c_void,
    pub do_extend_border: i32,
    pub error_info: aom_internal_error_info,
}

pub type LRWorkerData = LoopRestorationWorkerData;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct AV1LrSyncData {
    pub mutex_: [*mut pthread_mutex_t; 3],
    pub cond_: [*mut pthread_cond_t; 3],
    pub cur_sb_col: [*mut i32; 3],
    pub sync_range: i32,
    pub rows: i32,
    pub num_planes: i32,
    pub num_workers: i32,
    pub job_mutex: *mut pthread_mutex_t,
    pub lrworkerdata: *mut LRWorkerData,
    pub job_queue: *mut AV1LrMTInfo,
    pub jobs_enqueued: i32,
    pub jobs_dequeued: i32,
    pub lr_mt_exit: bool,
}

pub type AV1LrSync = AV1LrSyncData;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct AV1CdefWorker {
    pub cm: *mut AV1_COMMON,
    pub xd: *mut MACROBLOCKD,
    pub colbuf: [*mut u16; 3],
    pub srcbuf: *mut u16,
    pub linebuf: [*mut u16; 3],
    pub cdef_init_fb_row_fn: cdef_init_fb_row_t,
    pub do_extend_border: i32,
    pub error_info: aom_internal_error_info,
}

pub type AV1CdefWorkerData = AV1CdefWorker;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct AV1CdefRowSync {
    pub row_mutex_: *mut pthread_mutex_t,
    pub row_cond_: *mut pthread_cond_t,
    pub is_row_done: i32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct AV1CdefSyncData {
    pub mutex_: *mut pthread_mutex_t,
    pub cdef_row_mt: *mut AV1CdefRowSync,
    pub end_of_frame: i32,
    pub fbr: i32,
    pub fbc: i32,
    pub cdef_mt_exit: bool,
}

pub type AV1CdefSync = AV1CdefSyncData;

// ---- av1/common/tile_common.h ----

pub const DEFAULT_MAX_NUM_TG: i32 = 1;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct TileInfo {
    pub mi_row_start: i32,
    pub mi_row_end: i32,
    pub mi_col_start: i32,
    pub mi_col_end: i32,
    pub tile_row: i32,
    pub tile_col: i32,
}

pub const MAX_TILE_WIDTH: i32 = 4096;

pub const MAX_TILE_AREA: i32 = 4096 * 2304;

// ---- av1/common/timing.h ----

#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_timing {
    pub num_units_in_display_tick: u32,
    pub time_scale: u32,
    pub equal_picture_interval: i32,
    pub num_ticks_per_picture: u32,
}

pub type aom_timing_info_t = aom_timing;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_dec_model_info {
    pub num_units_in_decoding_tick: u32,
    pub encoder_decoder_buffer_delay_length: i32,
    pub buffer_removal_time_length: i32,
    pub frame_presentation_time_length: i32,
}

pub type aom_dec_model_info_t = aom_dec_model_info;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_dec_model_op_parameters {
    pub decoder_model_param_present_flag: i32,
    pub bitrate: i64,
    pub buffer_size: i64,
    pub decoder_buffer_delay: u32,
    pub encoder_buffer_delay: u32,
    pub low_delay_mode_flag: i32,
    pub display_model_param_present_flag: i32,
    pub initial_display_delay: i32,
}

pub type aom_dec_model_op_parameters_t = aom_dec_model_op_parameters;

// ---- av1/common/txb_common.h ----

#[derive(Copy, Clone)]
#[repr(C)]
pub struct txb_ctx {
    pub txb_skip_ctx: i32,
    pub dc_sign_ctx: i32,
}

pub type TXB_CTX = txb_ctx;

pub const NZ_MAP_CTX_0: i32 = SIG_COEF_CONTEXTS_2D;
pub const NZ_MAP_CTX_5: i32 = NZ_MAP_CTX_0 + 5;
pub const NZ_MAP_CTX_10: i32 = NZ_MAP_CTX_0 + 10;
pub const MAX_TX_SIZE_UNIT: i32 = 16;

// ---- av1/common/warped_motion.h ----

pub const LEAST_SQUARES_SAMPLES_MAX_BITS: i32 = 3;

pub const LEAST_SQUARES_SAMPLES_MAX: i32 = 1 << LEAST_SQUARES_SAMPLES_MAX_BITS;

pub const WARP_ERROR_BLOCK_LOG: i32 = 5;

pub const WARP_ERROR_BLOCK: i32 = 1 << WARP_ERROR_BLOCK_LOG;

pub type WarpedFilterCoeff = i8;

// ---- av1/arg_defs.h ----

pub type TestDecodeFatality = u32;

pub const TEST_DECODE_OFF: TestDecodeFatality = 0;
pub const TEST_DECODE_FATAL: TestDecodeFatality = 1;
pub const TEST_DECODE_WARN: TestDecodeFatality = 2;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct av1_codec_arg_definitions {
    pub help: arg_def_t,
    pub debugmode: arg_def_t,
    pub outputfile: arg_def_t,
    pub use_nv12: arg_def_t,
    pub use_yv12: arg_def_t,
    pub use_i420: arg_def_t,
    pub use_i422: arg_def_t,
    pub use_i444: arg_def_t,
    pub codecarg: arg_def_t,
    pub passes: arg_def_t,
    pub pass_arg: arg_def_t,
    pub fpf_name: arg_def_t,
    pub limit: arg_def_t,
    pub skip: arg_def_t,
    pub good_dl: arg_def_t,
    pub rt_dl: arg_def_t,
    pub ai_dl: arg_def_t,
    pub quietarg: arg_def_t,
    pub verbosearg: arg_def_t,
    pub psnrarg: arg_def_t,
    pub use_cfg: arg_def_t,
    pub recontest: arg_def_t,
    pub framerate: arg_def_t,
    pub use_webm: arg_def_t,
    pub use_ivf: arg_def_t,
    pub use_obu: arg_def_t,
    pub q_hist_n: arg_def_t,
    pub rate_hist_n: arg_def_t,
    pub disable_warnings: arg_def_t,
    pub disable_warning_prompt: arg_def_t,
    pub bitdeptharg: arg_def_t,
    pub inbitdeptharg: arg_def_t,
    pub input_chroma_subsampling_x: arg_def_t,
    pub input_chroma_subsampling_y: arg_def_t,
    pub usage: arg_def_t,
    pub threads: arg_def_t,
    pub profile: arg_def_t,
    pub width: arg_def_t,
    pub height: arg_def_t,
    pub forced_max_frame_width: arg_def_t,
    pub forced_max_frame_height: arg_def_t,
    pub stereo_mode: arg_def_t,
    pub timebase: arg_def_t,
    pub global_error_resilient: arg_def_t,
    pub lag_in_frames: arg_def_t,
    pub large_scale_tile: arg_def_t,
    pub monochrome: arg_def_t,
    pub full_still_picture_hdr: arg_def_t,
    pub use_16bit_internal: arg_def_t,
    pub dropframe_thresh: arg_def_t,
    pub resize_mode: arg_def_t,
    pub resize_denominator: arg_def_t,
    pub resize_kf_denominator: arg_def_t,
    pub superres_mode: arg_def_t,
    pub superres_denominator: arg_def_t,
    pub superres_kf_denominator: arg_def_t,
    pub superres_qthresh: arg_def_t,
    pub superres_kf_qthresh: arg_def_t,
    pub end_usage: arg_def_t,
    pub target_bitrate: arg_def_t,
    pub min_quantizer: arg_def_t,
    pub max_quantizer: arg_def_t,
    pub undershoot_pct: arg_def_t,
    pub overshoot_pct: arg_def_t,
    pub buf_sz: arg_def_t,
    pub buf_initial_sz: arg_def_t,
    pub buf_optimal_sz: arg_def_t,
    pub bias_pct: arg_def_t,
    pub minsection_pct: arg_def_t,
    pub maxsection_pct: arg_def_t,
    pub fwd_kf_enabled: arg_def_t,
    pub kf_min_dist: arg_def_t,
    pub kf_max_dist: arg_def_t,
    pub kf_disabled: arg_def_t,
    pub sframe_dist: arg_def_t,
    pub sframe_mode: arg_def_t,
    pub save_as_annexb: arg_def_t,
    pub noise_sens: arg_def_t,
    pub sharpness: arg_def_t,
    pub enable_adaptive_sharpness: arg_def_t,
    pub static_thresh: arg_def_t,
    pub auto_altref: arg_def_t,
    pub arnr_maxframes: arg_def_t,
    pub arnr_strength: arg_def_t,
    pub tune_metric: arg_def_t,
    pub dist_metric: arg_def_t,
    pub cq_level: arg_def_t,
    pub max_intra_rate_pct: arg_def_t,
    pub cpu_used_av1: arg_def_t,
    pub rowmtarg: arg_def_t,
    pub fpmtarg: arg_def_t,
    pub tile_cols: arg_def_t,
    pub tile_rows: arg_def_t,
    pub auto_tiles: arg_def_t,
    pub enable_tpl_model: arg_def_t,
    pub enable_keyframe_filtering: arg_def_t,
    pub tile_width: arg_def_t,
    pub tile_height: arg_def_t,
    pub lossless: arg_def_t,
    pub enable_cdef: arg_def_t,
    pub enable_restoration: arg_def_t,
    pub enable_rect_partitions: arg_def_t,
    pub enable_ab_partitions: arg_def_t,
    pub enable_1to4_partitions: arg_def_t,
    pub min_partition_size: arg_def_t,
    pub max_partition_size: arg_def_t,
    pub enable_dual_filter: arg_def_t,
    pub enable_chroma_deltaq: arg_def_t,
    pub enable_intra_edge_filter: arg_def_t,
    pub enable_order_hint: arg_def_t,
    pub enable_tx64: arg_def_t,
    pub enable_flip_idtx: arg_def_t,
    pub enable_rect_tx: arg_def_t,
    pub enable_dist_wtd_comp: arg_def_t,
    pub enable_masked_comp: arg_def_t,
    pub enable_onesided_comp: arg_def_t,
    pub enable_interintra_comp: arg_def_t,
    pub enable_smooth_interintra: arg_def_t,
    pub enable_diff_wtd_comp: arg_def_t,
    pub enable_interinter_wedge: arg_def_t,
    pub enable_interintra_wedge: arg_def_t,
    pub enable_global_motion: arg_def_t,
    pub enable_warped_motion: arg_def_t,
    pub enable_filter_intra: arg_def_t,
    pub enable_smooth_intra: arg_def_t,
    pub enable_paeth_intra: arg_def_t,
    pub enable_cfl_intra: arg_def_t,
    pub enable_directional_intra: arg_def_t,
    pub enable_diagonal_intra: arg_def_t,
    pub force_video_mode: arg_def_t,
    pub enable_obmc: arg_def_t,
    pub enable_overlay: arg_def_t,
    pub enable_palette: arg_def_t,
    pub enable_intrabc: arg_def_t,
    pub enable_angle_delta: arg_def_t,
    pub disable_trellis_quant: arg_def_t,
    pub enable_qm: arg_def_t,
    pub qm_min: arg_def_t,
    pub qm_max: arg_def_t,
    pub reduced_tx_type_set: arg_def_t,
    pub use_intra_dct_only: arg_def_t,
    pub use_inter_dct_only: arg_def_t,
    pub use_intra_default_tx_only: arg_def_t,
    pub quant_b_adapt: arg_def_t,
    pub coeff_cost_upd_freq: arg_def_t,
    pub mode_cost_upd_freq: arg_def_t,
    pub mv_cost_upd_freq: arg_def_t,
    pub dv_cost_upd_freq: arg_def_t,
    pub num_tg: arg_def_t,
    pub mtu_size: arg_def_t,
    pub timing_info: arg_def_t,
    pub partition_info_path: arg_def_t,
    pub enable_rate_guide_deltaq: arg_def_t,
    pub rate_distribution_info: arg_def_t,
    pub film_grain_test: arg_def_t,
    pub film_grain_table: arg_def_t,
    pub denoise_noise_level: arg_def_t,
    pub denoise_block_size: arg_def_t,
    pub enable_dnl_denoising: arg_def_t,
    pub enable_ref_frame_mvs: arg_def_t,
    pub frame_parallel_decoding: arg_def_t,
    pub error_resilient_mode: arg_def_t,
    pub aq_mode: arg_def_t,
    pub deltaq_mode: arg_def_t,
    pub deltaq_strength: arg_def_t,
    pub deltalf_mode: arg_def_t,
    pub frame_periodic_boost: arg_def_t,
    pub gf_cbr_boost_pct: arg_def_t,
    pub max_inter_rate_pct: arg_def_t,
    pub min_gf_interval: arg_def_t,
    pub max_gf_interval: arg_def_t,
    pub gf_min_pyr_height: arg_def_t,
    pub gf_max_pyr_height: arg_def_t,
    pub max_reference_frames: arg_def_t,
    pub reduced_reference_set: arg_def_t,
    pub target_seq_level_idx: arg_def_t,
    pub set_min_cr: arg_def_t,
    pub input_color_primaries: arg_def_t,
    pub input_transfer_characteristics: arg_def_t,
    pub input_matrix_coefficients: arg_def_t,
    pub input_chroma_sample_position: arg_def_t,
    pub tune_content: arg_def_t,
    pub cdf_update_mode: arg_def_t,
    pub superblock_size: arg_def_t,
    pub set_tier_mask: arg_def_t,
    pub use_fixed_qp_offsets: arg_def_t,
    pub fixed_qp_offsets: arg_def_t,
    pub vbr_corpus_complexity_lap: arg_def_t,
    pub fwd_kf_dist: arg_def_t,
    pub enable_tx_size_search: arg_def_t,
    pub loopfilter_control: arg_def_t,
    pub two_pass_input: arg_def_t,
    pub two_pass_output: arg_def_t,
    pub two_pass_width: arg_def_t,
    pub two_pass_height: arg_def_t,
    pub second_pass_log: arg_def_t,
    pub auto_intra_tools_off: arg_def_t,
    pub strict_level_conformance: arg_def_t,
    pub kf_max_pyr_height: arg_def_t,
    pub sb_qp_sweep: arg_def_t,
    pub enable_low_complexity_decode: arg_def_t,
    pub screen_detection_mode: arg_def_t,
    pub validate_hbd_input: arg_def_t,
    pub force_max_q: arg_def_t,
}

pub type av1_codec_arg_definitions_t = av1_codec_arg_definitions;

// ---- third_party/fastfeat/fast.h ----

#[derive(Copy, Clone)]
#[repr(C)]
pub struct xy {
    pub x: i32,
    pub y: i32,
}

pub type byte = u8;

// ---- third_party/vector/vector.h ----

pub const VECTOR_MINIMUM_CAPACITY: i32 = 2;
pub const VECTOR_ERROR: i32 = -1;
pub const VECTOR_SUCCESS: i32 = 0;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct Vector {
    pub size: usize,
    pub capacity: usize,
    pub element_size: usize,
    pub data: *mut core::ffi::c_void,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct VectorIterator {
    pub pointer: *mut core::ffi::c_void,
    pub element_size: usize,
}
