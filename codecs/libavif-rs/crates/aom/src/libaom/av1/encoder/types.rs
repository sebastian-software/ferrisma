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

//! The C-ABI types and constants that libaom's encoder modules share.
//!
//! They follow the headers of the pinned original, in the order of those
//! headers. `tools/check_aom_abi.py` compares every record with the original C
//! layout.

#![forbid(unsafe_code)]

use crate::platform::{pthread_cond_t, pthread_mutex_t};
use crate::types::*;

// ---- av1/decoder/decoder.h ----

#[derive(Copy, Clone)]
#[repr(C)]
pub struct ThreadData {
    pub mb: MACROBLOCK,
    pub mv_costs_alloc: *mut MvCosts,
    pub dv_costs_alloc: *mut IntraBCMVCosts,
    pub rd_counts: RD_COUNTS,
    pub counts: *mut FRAME_COUNTS,
    pub shared_coeff_buf: PC_TREE_SHARED_BUFFERS,
    pub sms_tree: *mut SIMPLE_MOTION_DATA_TREE,
    pub sms_root: *mut SIMPLE_MOTION_DATA_TREE,
    pub hash_value_buffer: [*mut u32; 2],
    pub obmc_buffer: OBMCBuffer,
    pub palette_buffer: *mut PALETTE_BUFFER,
    pub comp_rd_buffer: CompoundTypeRdBuffers,
    pub tmp_conv_dst: *mut CONV_BUF_TYPE,
    pub abs_sum_level: u64,
    pub tmp_pred_bufs: [*mut u8; 2],
    pub upsample_pred: *mut u8,
    pub wiener_tmp_pred_buf: *mut u8,
    pub intrabc_used: i32,
    pub deltaq_used: i32,
    pub coefficient_size: i32,
    pub max_mv_magnitude: i32,
    pub interp_filter_selected: [i32; 4],
    pub tctx: *mut FRAME_CONTEXT,
    pub vt64x64: *mut VP64x64,
    pub num_64x64_blocks: i32,
    pub firstpass_ctx: *mut PICK_MODE_CONTEXT,
    pub tf_data: TemporalFilterData,
    pub tpl_tmp_buffers: TplBuffers,
    pub tpl_txfm_stats: TplTxfmStats,
    pub gm_data: GlobalMotionData,
    pub pixel_gradient_info: *mut PixelLevelGradientInfo,
    pub src_var_info_of_4x4_sub_blocks: *mut Block4x4VarInfo,
    pub pc_root: *mut PC_TREE,
}

// ---- av1/encoder/aq_cyclicrefresh.h ----

pub const CR_SEGMENT_ID_BASE: i32 = 0;
pub const CR_SEGMENT_ID_BOOST1: i32 = 1;
pub const CR_SEGMENT_ID_BOOST2: i32 = 2;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct CYCLIC_REFRESH {
    pub percent_refresh: i32,
    pub percent_refresh_adjustment: i32,
    pub max_qdelta_perc: i32,
    pub sb_index: i32,
    pub last_sb_index: i32,
    pub time_for_refresh: i32,
    pub target_num_seg_blocks: i32,
    pub actual_num_seg1_blocks: i32,
    pub actual_num_seg2_blocks: i32,
    pub rdmult: i32,
    pub map: *mut i8,
    pub thresh_rate_sb: i64,
    pub thresh_dist_sb: i64,
    pub motion_thresh: i16,
    pub rate_ratio_qdelta: f64,
    pub rate_ratio_qdelta_adjustment: f64,
    pub rate_boost_fac: i32,
    pub qindex_delta: [i32; 3],
    pub apply_cyclic_refresh: i32,
    pub skip_over4x4: i32,
    pub counter_encode_maxq_scene_change: i32,
    pub use_block_sad_scene_det: i32,
}

// ---- av1/encoder/av1_ext_ratectrl.h ----

#[derive(Copy, Clone)]
#[repr(C)]
pub struct AOM_EXT_RATECTRL {
    pub ready: i32,
    pub ext_rdmult: i32,
    pub use_delta_q: i32,
    pub model: aom_rc_model_t,
    pub funcs: aom_rc_funcs_t,
    pub ratectrl_config: aom_rc_config_t,
    pub rc_firstpass_stats: aom_rc_firstpass_stats_t,
    pub sb_params_list: *mut aom_sb_params,
}

// ---- av1/encoder/av1_fwd_txfm2d_hwy.h ----

pub const kBlockWidth: u32 = 16;
pub const kBlockHeight: u32 = 16;

// ---- av1/encoder/av1_ml_partition_models.h ----

pub const FEATURES: i32 = 31;

// ---- av1/encoder/av1_noise_estimate.h ----

pub const MAX_VAR_HIST_BINS: i32 = 20;

pub type noise_level = u32;

pub const kLowLow: noise_level = 0;
pub const kLow: noise_level = 1;
pub const kMedium: noise_level = 2;
pub const kHigh: noise_level = 3;

pub type NOISE_LEVEL = noise_level;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct noise_estimate {
    pub enabled: i32,
    pub level: NOISE_LEVEL,
    pub value: i32,
    pub thresh: i32,
    pub adapt_thresh: i32,
    pub count: i32,
    pub last_w: i32,
    pub last_h: i32,
    pub num_frames_estimate: i32,
}

pub type NOISE_ESTIMATE = noise_estimate;

// ---- av1/encoder/av1_quantize.h ----

#[derive(Copy, Clone)]
#[repr(C)]
pub struct QUANT_PARAM {
    pub log_scale: i32,
    pub tx_size: TX_SIZE,
    pub qmatrix: *const qm_val_t,
    pub iqmatrix: *const qm_val_t,
    pub use_quant_b_adapt: i32,
    pub use_optimize_b: i32,
    pub xform_quant_idx: i32,
}

pub type AV1_QUANT_FACADE = Option<
    unsafe extern "C-unwind" fn(
        *const tran_low_t,
        isize,
        *const MACROBLOCK_PLANE,
        *mut tran_low_t,
        *mut tran_low_t,
        *mut u16,
        *const SCAN_ORDER,
        *const QUANT_PARAM,
    ) -> (),
>;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct QUANTS {
    pub __aom_align_y_quant: [crate::platform::Align16; 0],

    pub y_quant: [[i16; 8]; 256],
    pub __aom_align_y_quant_shift: [crate::platform::Align16; 0],
    pub y_quant_shift: [[i16; 8]; 256],
    pub __aom_align_y_zbin: [crate::platform::Align16; 0],
    pub y_zbin: [[i16; 8]; 256],
    pub __aom_align_y_round: [crate::platform::Align16; 0],
    pub y_round: [[i16; 8]; 256],
    pub __aom_align_y_quant_fp: [crate::platform::Align16; 0],
    pub y_quant_fp: [[i16; 8]; 256],
    pub __aom_align_u_quant_fp: [crate::platform::Align16; 0],
    pub u_quant_fp: [[i16; 8]; 256],
    pub __aom_align_v_quant_fp: [crate::platform::Align16; 0],
    pub v_quant_fp: [[i16; 8]; 256],
    pub __aom_align_y_round_fp: [crate::platform::Align16; 0],
    pub y_round_fp: [[i16; 8]; 256],
    pub __aom_align_u_round_fp: [crate::platform::Align16; 0],
    pub u_round_fp: [[i16; 8]; 256],
    pub __aom_align_v_round_fp: [crate::platform::Align16; 0],
    pub v_round_fp: [[i16; 8]; 256],
    pub __aom_align_u_quant: [crate::platform::Align16; 0],
    pub u_quant: [[i16; 8]; 256],
    pub __aom_align_v_quant: [crate::platform::Align16; 0],
    pub v_quant: [[i16; 8]; 256],
    pub __aom_align_u_quant_shift: [crate::platform::Align16; 0],
    pub u_quant_shift: [[i16; 8]; 256],
    pub __aom_align_v_quant_shift: [crate::platform::Align16; 0],
    pub v_quant_shift: [[i16; 8]; 256],
    pub __aom_align_u_zbin: [crate::platform::Align16; 0],
    pub u_zbin: [[i16; 8]; 256],
    pub __aom_align_v_zbin: [crate::platform::Align16; 0],
    pub v_zbin: [[i16; 8]; 256],
    pub __aom_align_u_round: [crate::platform::Align16; 0],
    pub u_round: [[i16; 8]; 256],
    pub __aom_align_v_round: [crate::platform::Align16; 0],
    pub v_round: [[i16; 8]; 256],
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct Dequants {
    pub __aom_align_y_dequant_QTX: [crate::platform::Align16; 0],

    pub y_dequant_QTX: [[i16; 8]; 256],
    pub __aom_align_u_dequant_QTX: [crate::platform::Align16; 0],
    pub u_dequant_QTX: [[i16; 8]; 256],
    pub __aom_align_v_dequant_QTX: [crate::platform::Align16; 0],
    pub v_dequant_QTX: [[i16; 8]; 256],
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct DeltaQuantParams {
    pub y_dc_delta_q: i32,
    pub u_dc_delta_q: i32,
    pub u_ac_delta_q: i32,
    pub v_dc_delta_q: i32,
    pub v_ac_delta_q: i32,
    pub sharpness: i32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct EncQuantDequantParams {
    pub quants: QUANTS,
    pub dequants: Dequants,
    pub prev_deltaq_params: DeltaQuantParams,
}

// ---- av1/encoder/bitstream.h ----

#[derive(Copy, Clone)]
#[repr(C)]
pub struct TileBufferEnc {
    pub data: *mut u8,
    pub size: usize,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct FrameHeaderInfo {
    pub frame_header: *mut u8,
    pub obu_header_byte_offset: usize,
    pub total_length: usize,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct PackBSParams {
    pub saved_wb: *mut aom_write_bit_buffer,
    pub buf: TileBufferEnc,
    pub total_size: *mut u32,
    pub dst: *mut u8,
    pub tile_data_curr: *mut u8,
    pub tile_buf_size: usize,
    pub obu_extn_header: u8,
    pub obu_header_size: u32,
    pub curr_tg_hdr_size: i32,
    pub tile_size_mi: i32,
    pub tile_row: i32,
    pub tile_col: i32,
    pub is_last_tile_in_tg: i32,
    pub new_tg: i32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct PackBSTileOrder {
    pub abs_sum_level: u64,
    pub tile_idx: u16,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct AV1EncPackBSSync {
    pub mutex_: *mut pthread_mutex_t,
    pub pack_bs_tile_order: [PackBSTileOrder; 512],
    pub next_job_idx: i32,
    pub pack_bs_mt_exit: bool,
}

// ---- av1/encoder/block.h ----

pub const RD_RECORD_BUFFER_LEN: i32 = 8;
pub const MAX_TX_TYPE_PROB: i32 = 1024;
pub const TOP_INTER_TX_NO_SPLIT_COUNT: i32 = 4;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct SuperBlockEnc {
    pub min_partition_size: BLOCK_SIZE,
    pub max_partition_size: BLOCK_SIZE,
    pub tpl_data_count: i32,
    pub tpl_inter_cost: [i64; 64],
    pub tpl_intra_cost: [i64; 64],
    pub tpl_mv: [[int_mv; 7]; 64],
    pub tpl_stride: i32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct WinnerModeStats {
    pub mbmi: MB_MODE_INFO,
    pub rd_cost: RD_STATS,
    pub rd: i64,
    pub rate_y: i32,
    pub rate_uv: i32,
    pub color_index_map: [u8; 16384],
    pub mode_index: THR_MODES,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct macroblock_plane {
    pub src_diff: *mut i16,
    pub dqcoeff: *mut tran_low_t,
    pub qcoeff: *mut tran_low_t,
    pub coeff: *mut tran_low_t,
    pub eobs: *mut u16,
    pub txb_entropy_ctx: *mut u8,
    pub src: buf_2d,
    pub quant_fp_QTX: *const i16,
    pub round_fp_QTX: *const i16,
    pub quant_QTX: *const i16,
    pub round_QTX: *const i16,
    pub quant_shift_QTX: *const i16,
    pub zbin_QTX: *const i16,
    pub dequant_QTX: *const i16,
}

pub type MACROBLOCK_PLANE = macroblock_plane;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct LV_MAP_COEFF_COST {
    pub txb_skip_cost: [[i32; 2]; 13],
    pub base_eob_cost: [[i32; 3]; 4],
    pub base_cost: [[i32; 8]; 42],
    pub eob_extra_cost: [[i32; 2]; 9],
    pub dc_sign_cost: [[i32; 2]; 3],
    pub lps_cost: [[i32; 26]; 21],
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct LV_MAP_EOB_COST {
    pub eob_cost: [[i32; 11]; 2],
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct CB_COEFF_BUFFER {
    pub tcoeff: [*mut tran_low_t; 3],
    pub eobs: [*mut u16; 3],
    pub entropy_ctx: [*mut u8; 3],
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct MB_MODE_INFO_EXT {
    pub ref_mv_stack: [[CANDIDATE_MV; 4]; 29],
    pub weight: [[u16; 4]; 29],
    pub ref_mv_count: [u8; 29],
    pub global_mvs: [int_mv; 8],
    pub mode_context: [i16; 29],
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct MB_MODE_INFO_EXT_FRAME {
    pub ref_mv_stack: [CANDIDATE_MV; 4],
    pub weight: [u16; 4],
    pub ref_mv_count: u8,
    pub global_mvs: [int_mv; 8],
    pub mode_context: i16,
    pub cb_offset: [u16; 2],
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct MB_RD_INFO {
    pub tx_size: TX_SIZE,
    pub inter_tx_size: [TX_SIZE; 16],
    pub blk_skip: [u8; 1024],
    pub tx_type_map: [u8; 1024],
    pub rd_stats: RD_STATS,
    pub hash_value: u32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct MB_RD_RECORD {
    pub mb_rd_info: [MB_RD_INFO; 8],
    pub index_start: i32,
    pub num: i32,
    pub crc_calculator: CRC32C,
}

pub const MAX_COMP_RD_STATS: i32 = 64;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct COMP_RD_STATS {
    pub rate: [i32; 4],
    pub dist: [i64; 4],
    pub model_rate: [i32; 4],
    pub model_dist: [i64; 4],
    pub comp_rs2: [i32; 4],
    pub mv: [int_mv; 2],
    pub ref_frames: [MV_REFERENCE_FRAME; 2],
    pub mode: PREDICTION_MODE,
    pub filter: int_interpfilters,
    pub ref_mv_idx: i32,
    pub is_global: [i32; 2],
    pub interinter_comp: INTERINTER_COMPOUND_DATA,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct OBMCBuffer {
    pub wsrc: *mut i32,
    pub mask: *mut i32,
    pub above_pred: *mut u8,
    pub left_pred: *mut u8,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct PALETTE_BUFFER {
    pub best_palette_color_map: [u8; 4096],
    pub kmeans_data_buf: [i16; 8192],
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct CompoundTypeRdBuffers {
    pub pred0: *mut u8,
    pub pred1: *mut u8,
    pub residual1: *mut i16,
    pub diff10: *mut i16,
    pub tmp_best_mask_buf: *mut u8,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct PartitionSearchInfo {
    pub quad_tree_idx: i32,
    pub cnn_output_valid: i32,
    pub cnn_buffer: [f32; 1636],
    pub log_q: f32,
    pub variance_low: [u8; 105],
}

pub const TX_PRUNE_NONE: u32 = 0;
pub const TX_PRUNE_LARGEST: u32 = 1;
pub const TX_PRUNE_SPLIT: u32 = 2;

pub type TX_PRUNE_TYPE = u8;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct TxfmSearchParams {
    pub use_default_intra_tx_type: i32,
    pub use_derived_intra_tx_type_set: i32,
    pub default_inter_tx_type_prob_thresh: i32,
    pub prune_2d_txfm_mode: i32,
    pub coeff_opt_thresholds: [u32; 2],
    pub tx_domain_dist_threshold: u32,
    pub tx_size_search_method: TX_SIZE_SEARCH_METHOD,
    pub use_transform_domain_distortion: u32,
    pub skip_txfm_level: u32,
    pub tx_mode_search_type: TX_MODE,
    pub predict_dc_level: u32,
    pub use_qm_dist_metric: i32,
    pub mode_eval_type: i32,
    pub nn_prune_depths_for_intra_tx: TX_PRUNE_TYPE,
    pub enable_nn_prune_intra_tx_depths: bool,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct TxfmSearchInfo {
    pub skip_txfm: u8,
    pub blk_skip: [u8; 1024],
    pub tx_type_map_: [u8; 1024],
    pub mb_rd_record: *mut MB_RD_RECORD,
    pub txb_split_count: u32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct ModeCosts {
    pub partition_cost: [[i32; 10]; 20],
    pub mbmode_cost: [[i32; 13]; 4],
    pub y_mode_costs: [[[i32; 13]; 13]; 13],
    pub intra_uv_mode_cost: [[[i32; 14]; 13]; 2],
    pub filter_intra_cost: [[i32; 2]; 22],
    pub filter_intra_mode_cost: [i32; 5],
    pub angle_delta_cost: [[i32; 7]; 8],
    pub cfl_cost: [[[i32; 16]; 2]; 8],
    pub intrabc_cost: [i32; 2],
    pub palette_y_size_cost: [[i32; 7]; 7],
    pub palette_uv_size_cost: [[i32; 7]; 7],
    pub palette_y_color_cost: [[[i32; 8]; 5]; 7],
    pub palette_uv_color_cost: [[[i32; 8]; 5]; 7],
    pub palette_y_mode_cost: [[[i32; 2]; 3]; 7],
    pub palette_uv_mode_cost: [[i32; 2]; 2],
    pub skip_mode_cost: [[i32; 2]; 3],
    pub newmv_mode_cost: [[i32; 2]; 6],
    pub zeromv_mode_cost: [[i32; 2]; 2],
    pub refmv_mode_cost: [[i32; 2]; 6],
    pub drl_mode_cost0: [[i32; 2]; 3],
    pub single_ref_cost: [[[i32; 2]; 6]; 3],
    pub comp_inter_cost: [[i32; 2]; 5],
    pub comp_ref_type_cost: [[i32; 3]; 5],
    pub uni_comp_ref_cost: [[[i32; 3]; 3]; 3],
    pub comp_ref_cost: [[[i32; 2]; 3]; 3],
    pub comp_bwdref_cost: [[[i32; 2]; 2]; 3],
    pub intra_inter_cost: [[i32; 2]; 4],
    pub inter_compound_mode_cost: [[i32; 8]; 8],
    pub compound_type_cost: [[i32; 2]; 22],
    pub wedge_idx_cost: [[i32; 16]; 22],
    pub interintra_cost: [[i32; 2]; 4],
    pub wedge_interintra_cost: [[i32; 2]; 22],
    pub interintra_mode_cost: [[i32; 4]; 4],
    pub comp_idx_cost: [[i32; 2]; 6],
    pub comp_group_idx_cost: [[i32; 2]; 6],
    pub motion_mode_cost: [[i32; 3]; 22],
    pub motion_mode_cost1: [[i32; 2]; 22],
    pub switchable_interp_costs: [[i32; 3]; 16],
    pub skip_txfm_cost: [[i32; 2]; 3],
    pub tx_size_cost: [[[i32; 5]; 3]; 4],
    pub txfm_partition_cost: [[i32; 2]; 21],
    pub inter_tx_type_costs: [[[i32; 16]; 4]; 4],
    pub intra_tx_type_costs: [[[[i32; 16]; 13]; 4]; 3],
    pub switchable_restore_cost: [i32; 3],
    pub wiener_restore_cost: [i32; 2],
    pub sgrproj_restore_cost: [i32; 2],
    pub tmp_pred_cost: [[i32; 2]; 3],
    pub spatial_pred_cost: [[i32; 8]; 3],
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct MvCosts {
    pub nmv_joint_cost: [i32; 4],
    pub nmv_cost_alloc: [[i32; 32767]; 2],
    pub nmv_cost_hp_alloc: [[i32; 32767]; 2],
    pub nmv_cost: [*mut i32; 2],
    pub nmv_cost_hp: [*mut i32; 2],
    pub mv_cost_stack: *mut *mut i32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct IntraBCMVCosts {
    pub joint_mv: [i32; 4],
    pub dv_costs_alloc: [[i32; 32767]; 2],
    pub dv_costs: [*mut i32; 2],
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct CoeffCosts {
    pub coeff_costs: [[LV_MAP_COEFF_COST; 2]; 5],
    pub eob_costs: [[LV_MAP_EOB_COST; 2]; 7],
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct WARP_SAMPLE_INFO {
    pub num: i32,
    pub pts: [i32; 16],
    pub pts_inref: [i32; 16],
}

pub const kZeroSad: SOURCE_SAD = 0;
pub const kVeryLowSad: SOURCE_SAD = 1;
pub const kLowSad: SOURCE_SAD = 2;
pub const kMedSad: SOURCE_SAD = 3;
pub const kHighSad: SOURCE_SAD = 4;

pub type SOURCE_SAD = u32;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct CONTENT_STATE_SB {
    pub source_sad_nonrd: SOURCE_SAD,
    pub source_sad_rd: SOURCE_SAD,
    pub lighting_change: i32,
    pub low_sumdiff: i32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct PixelLevelGradientInfo {
    pub abs_dx_abs_dy_sum: u16,
    pub hist_bin_idx: i8,
    pub is_dx_zero: bool,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct Block4x4VarInfo {
    pub log_var: f64,
    pub var: i32,
}

#[cfg(debug_assertions)]
#[derive(Copy, Clone)]
#[repr(C)]
pub struct SetOffsetsLoc {
    pub mi_row: i32,
    pub mi_col: i32,
    pub bsize: BLOCK_SIZE,
}

pub const TOP_COMP_AVG_EST_RD_COUNT: i32 = 5;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct macroblock {
    pub plane: [macroblock_plane; 3],
    pub e_mbd: MACROBLOCKD,
    pub mbmi_ext: MB_MODE_INFO_EXT,
    pub mbmi_ext_frame: *mut MB_MODE_INFO_EXT_FRAME,
    pub row_ctx: *mut FRAME_CONTEXT,
    pub tile_pb_ctx: *mut FRAME_CONTEXT,
    pub cb_coef_buff: *mut CB_COEFF_BUFFER,
    pub cb_offset: [u16; 2],
    pub obmc_buffer: OBMCBuffer,
    pub palette_buffer: *mut PALETTE_BUFFER,
    pub comp_rd_buffer: CompoundTypeRdBuffers,
    pub tmp_conv_dst: *mut CONV_BUF_TYPE,
    pub tmp_pred_bufs: [*mut u8; 2],
    pub upsample_pred: *mut u8,
    pub qindex: i32,
    pub delta_qindex: i32,
    pub rdmult_delta_qindex: i32,
    pub rdmult_cur_qindex: i32,
    pub rdmult: i32,
    pub intra_sb_rdmult_modifier: i32,
    pub rb: f64,
    pub mb_energy: i32,
    pub sb_energy_level: i32,
    pub mode_costs: ModeCosts,
    pub mv_costs: *mut MvCosts,
    pub dv_costs: *mut IntraBCMVCosts,
    pub coeff_costs: CoeffCosts,
    pub errorperbit: i32,
    pub sadperbit: i32,
    pub seg_skip_block: i32,
    pub actual_num_seg1_blocks: i32,
    pub actual_num_seg2_blocks: i32,
    pub cnt_zeromv: i32,
    pub force_zeromv_skip_for_sb: i32,
    pub force_zeromv_skip_for_blk: i32,
    pub prev_segment_id: i32,
    pub sb_enc: SuperBlockEnc,
    pub content_state_sb: CONTENT_STATE_SB,
    pub pred_mv_sad: [i32; 8],
    pub best_pred_mv_sad: [i32; 2],
    pub pred_mv0_sad: [i32; 8],
    pub pred_mv1_sad: [i32; 8],
    pub tpl_keep_ref_frame: [u8; 8],
    pub warp_sample_info: [WARP_SAMPLE_INFO; 8],
    pub picked_ref_frames_mask: [i32; 1024],
    pub nonrd_prune_ref_frame_search: i32,
    pub part_search_info: PartitionSearchInfo,
    pub must_find_valid_partition: i32,
    pub skip_mode: i32,
    pub thresh_freq_fact: [[i32; 169]; 22],
    pub winner_mode_stats: *mut WinnerModeStats,
    pub winner_mode_count: i32,
    pub rd_model: TXFM_RD_MODEL,
    pub inter_modes_info: *mut inter_modes_info,
    pub compound_idx: u8,
    pub comp_rd_stats: [COMP_RD_STATS; 64],
    pub comp_rd_stats_idx: i32,
    pub recalc_luma_mc_data: i32,
    pub intrabc_hash_info: IntraBCHashInfo,
    pub use_mb_mode_cache: i32,
    pub mb_mode_cache: *const MB_MODE_INFO,
    pub pixel_gradient_info: *mut PixelLevelGradientInfo,
    pub is_sb_gradient_cached: [bool; 2],
    pub reuse_inter_pred: bool,
    pub max_mv_context: [u32; 8],
    pub mv_limits: FullMvLimits,
    pub search_site_cfg_buf: [search_site_config; 6],
    pub txfm_search_params: TxfmSearchParams,
    pub txfm_search_info: TxfmSearchInfo,
    pub color_sensitivity_sb: [u8; 2],
    pub color_sensitivity_sb_g: [u8; 2],
    pub color_sensitivity_sb_alt: [u8; 2],
    pub color_sensitivity: [u8; 2],
    pub min_dist_inter_uv: i64,
    pub color_palette_thresh: i32,
    pub force_color_check_block_level: i32,
    pub dqcoeff_buf: *mut tran_low_t,
    pub source_variance: u32,
    pub block_is_zero_sad: i32,
    pub sb_me_partition: i32,
    pub sb_me_block: i32,
    pub sb_col_scroll: i32,
    pub sb_row_scroll: i32,
    pub sb_me_mv: int_mv,
    pub sb_force_fixed_part: i32,
    pub pred_sse: [u32; 8],
    pub try_merge_partition: i32,
    pub src_var_info_of_4x4_sub_blocks: *mut Block4x4VarInfo,
    #[cfg(debug_assertions)]
    pub last_set_offsets_loc: SetOffsetsLoc,
    pub palette_pixels: i32,
    pub top_inter_tx_no_split_rd: [[i64; 4]; 4],
    pub sb_stats_cache: *mut SB_FIRST_PASS_STATS,
    pub sb_fp_stats: *mut SB_FIRST_PASS_STATS,
    pub top_comp_avg_est_rd: [i64; 5],
    pub pix_to_bottom_edge: i32,
    pub pix_to_right_edge: i32,
}

pub type MACROBLOCK = macroblock;

// ---- av1/encoder/cnn.h ----

pub const CNN_MAX_BRANCHES: i32 = 4;
pub const PADDING_SAME_ZERO: u32 = 0;
pub const PADDING_SAME_REPLICATE: u32 = 1;
pub const PADDING_VALID: u32 = 2;

pub type PADDING_TYPE = u8;

pub const BRANCH_NO_COPY: u32 = 0;
pub const BRANCH_INPUT: u32 = 1;
pub const BRANCH_OUTPUT: u32 = 2;
pub const BRANCH_COMBINED: u32 = 3;

pub type BRANCH_COPY = u8;

pub const BRANCH_NOC: u32 = 0;
pub const BRANCH_ADD: u32 = 1;
pub const BRANCH_CAT: u32 = 2;

pub type BRANCH_COMBINE = u8;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct CNN_BATCHNORM_PARAMS {
    pub bn_gamma: *const f32,
    pub bn_beta: *const f32,
    pub bn_mean: *const f32,
    pub bn_std: *const f32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct CNN_BRANCH_CONFIG {
    pub input_to_branches: i32,
    pub channels_to_copy: i32,
    pub branches_to_combine: i32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct CNN_LAYER_CONFIG {
    pub in_channels: i32,
    pub filter_width: i32,
    pub filter_height: i32,
    pub out_channels: i32,
    pub skip_width: i32,
    pub skip_height: i32,
    pub maxpool: i32,
    pub weights: *const f32,
    pub bias: *const f32,
    pub pad: PADDING_TYPE,
    pub activation: ACTIVATION,
    pub deconvolve: i32,
    pub branch: i32,
    pub branch_copy_type: BRANCH_COPY,
    pub branch_combine_type: BRANCH_COMBINE,
    pub branch_config: CNN_BRANCH_CONFIG,
    pub bn_params: CNN_BATCHNORM_PARAMS,
    pub output_num: i32,
}

pub type ACTIVATION = u8;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct CNN_CONFIG {
    pub num_layers: i32,
    pub is_residue: i32,
    pub ext_width: i32,
    pub ext_height: i32,
    pub strict_bounds: i32,
    pub layer_config: [CNN_LAYER_CONFIG; 65],
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct CNN_THREAD_DATA {
    pub num_workers: i32,
    pub workers: *mut AVxWorker,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct CNN_MULTI_OUT {
    pub num_outputs: i32,
    pub output_channels: *const i32,
    pub output_strides: *const i32,
    pub output_buffer: *mut *mut f32,
}

pub const SIGMOID: u32 = 3;
pub const SOFTSIGN: u32 = 2;

// ---- av1/encoder/compound_type.h ----

#[derive(Copy, Clone)]
#[repr(C)]
pub struct BEST_COMP_TYPE_STATS {
    pub best_compound_data: INTERINTER_COMPOUND_DATA,
    pub comp_best_model_rd: i64,
    pub best_compmode_interinter_cost: i32,
}

pub const IGNORE_MODE: i32 = -1;

// ---- av1/encoder/context_tree.h ----

#[derive(Copy, Clone)]
#[repr(C)]
pub struct PC_TREE_SHARED_BUFFERS {
    pub coeff_buf: [*mut tran_low_t; 3],
    pub qcoeff_buf: [*mut tran_low_t; 3],
    pub dqcoeff_buf: [*mut tran_low_t; 3],
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct PICK_MODE_CONTEXT {
    pub mic: MB_MODE_INFO,
    pub mbmi_ext_best: MB_MODE_INFO_EXT_FRAME,
    pub color_index_map: [*mut u8; 2],
    pub coeff: [*mut tran_low_t; 3],
    pub qcoeff: [*mut tran_low_t; 3],
    pub dqcoeff: [*mut tran_low_t; 3],
    pub eobs: [*mut u16; 3],
    pub txb_entropy_ctx: [*mut u8; 3],
    pub tx_type_map: *mut u8,
    pub num_4x4_blk: i32,
    pub skippable: i32,
    pub rd_stats: RD_STATS,
    pub rd_mode_is_ready: i32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct PC_TREE {
    pub partitioning: PARTITION_TYPE,
    pub block_size: BLOCK_SIZE,
    pub none: *mut PICK_MODE_CONTEXT,
    pub horizontal: [*mut PICK_MODE_CONTEXT; 2],
    pub vertical: [*mut PICK_MODE_CONTEXT; 2],
    pub horizontala: [*mut PICK_MODE_CONTEXT; 3],
    pub horizontalb: [*mut PICK_MODE_CONTEXT; 3],
    pub verticala: [*mut PICK_MODE_CONTEXT; 3],
    pub verticalb: [*mut PICK_MODE_CONTEXT; 3],
    pub horizontal4: [*mut PICK_MODE_CONTEXT; 4],
    pub vertical4: [*mut PICK_MODE_CONTEXT; 4],
    pub split: [*mut PC_TREE; 4],
    pub index: i32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct SIMPLE_MOTION_DATA_TREE {
    pub block_size: BLOCK_SIZE,
    pub partitioning: PARTITION_TYPE,
    pub split: [*mut SIMPLE_MOTION_DATA_TREE; 4],
    pub start_mvs: [FULLPEL_MV; 8],
    pub sms_none_feat: [u32; 2],
    pub sms_rect_feat: [u32; 8],
    pub sms_none_valid: i32,
    pub sms_rect_valid: i32,
}

// ---- av1/encoder/cost.h ----

pub const AV1_PROB_COST_SHIFT: i32 = 9;

// ---- av1/encoder/enc_enums.h ----

pub const MAX_NUM_THREADS: i32 = 64;
pub const THR_NEARESTMV: u32 = 0;
pub const THR_NEARESTL2: u32 = 1;
pub const THR_NEARESTL3: u32 = 2;
pub const THR_NEARESTB: u32 = 3;
pub const THR_NEARESTA2: u32 = 4;
pub const THR_NEARESTA: u32 = 5;
pub const THR_NEARESTG: u32 = 6;
pub const THR_NEWMV: u32 = 7;
pub const THR_NEWL2: u32 = 8;
pub const THR_NEWL3: u32 = 9;
pub const THR_NEWB: u32 = 10;
pub const THR_NEWA2: u32 = 11;
pub const THR_NEWA: u32 = 12;
pub const THR_NEWG: u32 = 13;
pub const THR_NEARMV: u32 = 14;
pub const THR_NEARL2: u32 = 15;
pub const THR_NEARL3: u32 = 16;
pub const THR_NEARB: u32 = 17;
pub const THR_NEARA2: u32 = 18;
pub const THR_NEARA: u32 = 19;
pub const THR_NEARG: u32 = 20;
pub const THR_GLOBALMV: u32 = 21;
pub const THR_GLOBALL2: u32 = 22;
pub const THR_GLOBALL3: u32 = 23;
pub const THR_GLOBALB: u32 = 24;
pub const THR_GLOBALA2: u32 = 25;
pub const THR_GLOBALA: u32 = 26;
pub const THR_GLOBALG: u32 = 27;
pub const THR_COMP_NEAREST_NEARESTLA: u32 = 28;
pub const THR_COMP_NEAREST_NEARESTL2A: u32 = 29;
pub const THR_COMP_NEAREST_NEARESTL3A: u32 = 30;
pub const THR_COMP_NEAREST_NEARESTGA: u32 = 31;
pub const THR_COMP_NEAREST_NEARESTLB: u32 = 32;
pub const THR_COMP_NEAREST_NEARESTL2B: u32 = 33;
pub const THR_COMP_NEAREST_NEARESTL3B: u32 = 34;
pub const THR_COMP_NEAREST_NEARESTGB: u32 = 35;
pub const THR_COMP_NEAREST_NEARESTLA2: u32 = 36;
pub const THR_COMP_NEAREST_NEARESTL2A2: u32 = 37;
pub const THR_COMP_NEAREST_NEARESTL3A2: u32 = 38;
pub const THR_COMP_NEAREST_NEARESTGA2: u32 = 39;
pub const THR_COMP_NEAREST_NEARESTLL2: u32 = 40;
pub const THR_COMP_NEAREST_NEARESTLL3: u32 = 41;
pub const THR_COMP_NEAREST_NEARESTLG: u32 = 42;
pub const THR_COMP_NEAREST_NEARESTBA: u32 = 43;
pub const THR_COMP_NEAR_NEARLB: u32 = 44;
pub const THR_COMP_NEW_NEWLB: u32 = 45;
pub const THR_COMP_NEW_NEARESTLB: u32 = 46;
pub const THR_COMP_NEAREST_NEWLB: u32 = 47;
pub const THR_COMP_NEW_NEARLB: u32 = 48;
pub const THR_COMP_NEAR_NEWLB: u32 = 49;
pub const THR_COMP_GLOBAL_GLOBALLB: u32 = 50;
pub const THR_COMP_NEAR_NEARLA: u32 = 51;
pub const THR_COMP_NEW_NEWLA: u32 = 52;
pub const THR_COMP_NEW_NEARESTLA: u32 = 53;
pub const THR_COMP_NEAREST_NEWLA: u32 = 54;
pub const THR_COMP_NEW_NEARLA: u32 = 55;
pub const THR_COMP_NEAR_NEWLA: u32 = 56;
pub const THR_COMP_GLOBAL_GLOBALLA: u32 = 57;
pub const THR_COMP_NEAR_NEARL2A: u32 = 58;
pub const THR_COMP_NEW_NEWL2A: u32 = 59;
pub const THR_COMP_NEW_NEARESTL2A: u32 = 60;
pub const THR_COMP_NEAREST_NEWL2A: u32 = 61;
pub const THR_COMP_NEW_NEARL2A: u32 = 62;
pub const THR_COMP_NEAR_NEWL2A: u32 = 63;
pub const THR_COMP_GLOBAL_GLOBALL2A: u32 = 64;
pub const THR_COMP_NEAR_NEARL3A: u32 = 65;
pub const THR_COMP_NEW_NEWL3A: u32 = 66;
pub const THR_COMP_NEW_NEARESTL3A: u32 = 67;
pub const THR_COMP_NEAREST_NEWL3A: u32 = 68;
pub const THR_COMP_NEW_NEARL3A: u32 = 69;
pub const THR_COMP_NEAR_NEWL3A: u32 = 70;
pub const THR_COMP_GLOBAL_GLOBALL3A: u32 = 71;
pub const THR_COMP_NEAR_NEARGA: u32 = 72;
pub const THR_COMP_NEW_NEWGA: u32 = 73;
pub const THR_COMP_NEW_NEARESTGA: u32 = 74;
pub const THR_COMP_NEAREST_NEWGA: u32 = 75;
pub const THR_COMP_NEW_NEARGA: u32 = 76;
pub const THR_COMP_NEAR_NEWGA: u32 = 77;
pub const THR_COMP_GLOBAL_GLOBALGA: u32 = 78;
pub const THR_COMP_NEAR_NEARL2B: u32 = 79;
pub const THR_COMP_NEW_NEWL2B: u32 = 80;
pub const THR_COMP_NEW_NEARESTL2B: u32 = 81;
pub const THR_COMP_NEAREST_NEWL2B: u32 = 82;
pub const THR_COMP_NEW_NEARL2B: u32 = 83;
pub const THR_COMP_NEAR_NEWL2B: u32 = 84;
pub const THR_COMP_GLOBAL_GLOBALL2B: u32 = 85;
pub const THR_COMP_NEAR_NEARL3B: u32 = 86;
pub const THR_COMP_NEW_NEWL3B: u32 = 87;
pub const THR_COMP_NEW_NEARESTL3B: u32 = 88;
pub const THR_COMP_NEAREST_NEWL3B: u32 = 89;
pub const THR_COMP_NEW_NEARL3B: u32 = 90;
pub const THR_COMP_NEAR_NEWL3B: u32 = 91;
pub const THR_COMP_GLOBAL_GLOBALL3B: u32 = 92;
pub const THR_COMP_NEAR_NEARGB: u32 = 93;
pub const THR_COMP_NEW_NEWGB: u32 = 94;
pub const THR_COMP_NEW_NEARESTGB: u32 = 95;
pub const THR_COMP_NEAREST_NEWGB: u32 = 96;
pub const THR_COMP_NEW_NEARGB: u32 = 97;
pub const THR_COMP_NEAR_NEWGB: u32 = 98;
pub const THR_COMP_GLOBAL_GLOBALGB: u32 = 99;
pub const THR_COMP_NEAR_NEARLA2: u32 = 100;
pub const THR_COMP_NEW_NEWLA2: u32 = 101;
pub const THR_COMP_NEW_NEARESTLA2: u32 = 102;
pub const THR_COMP_NEAREST_NEWLA2: u32 = 103;
pub const THR_COMP_NEW_NEARLA2: u32 = 104;
pub const THR_COMP_NEAR_NEWLA2: u32 = 105;
pub const THR_COMP_GLOBAL_GLOBALLA2: u32 = 106;
pub const THR_COMP_NEAR_NEARL2A2: u32 = 107;
pub const THR_COMP_NEW_NEWL2A2: u32 = 108;
pub const THR_COMP_NEW_NEARESTL2A2: u32 = 109;
pub const THR_COMP_NEAREST_NEWL2A2: u32 = 110;
pub const THR_COMP_NEW_NEARL2A2: u32 = 111;
pub const THR_COMP_NEAR_NEWL2A2: u32 = 112;
pub const THR_COMP_GLOBAL_GLOBALL2A2: u32 = 113;
pub const THR_COMP_NEAR_NEARL3A2: u32 = 114;
pub const THR_COMP_NEW_NEWL3A2: u32 = 115;
pub const THR_COMP_NEW_NEARESTL3A2: u32 = 116;
pub const THR_COMP_NEAREST_NEWL3A2: u32 = 117;
pub const THR_COMP_NEW_NEARL3A2: u32 = 118;
pub const THR_COMP_NEAR_NEWL3A2: u32 = 119;
pub const THR_COMP_GLOBAL_GLOBALL3A2: u32 = 120;
pub const THR_COMP_NEAR_NEARGA2: u32 = 121;
pub const THR_COMP_NEW_NEWGA2: u32 = 122;
pub const THR_COMP_NEW_NEARESTGA2: u32 = 123;
pub const THR_COMP_NEAREST_NEWGA2: u32 = 124;
pub const THR_COMP_NEW_NEARGA2: u32 = 125;
pub const THR_COMP_NEAR_NEWGA2: u32 = 126;
pub const THR_COMP_GLOBAL_GLOBALGA2: u32 = 127;
pub const THR_COMP_NEAR_NEARLL2: u32 = 128;
pub const THR_COMP_NEW_NEWLL2: u32 = 129;
pub const THR_COMP_NEW_NEARESTLL2: u32 = 130;
pub const THR_COMP_NEAREST_NEWLL2: u32 = 131;
pub const THR_COMP_NEW_NEARLL2: u32 = 132;
pub const THR_COMP_NEAR_NEWLL2: u32 = 133;
pub const THR_COMP_GLOBAL_GLOBALLL2: u32 = 134;
pub const THR_COMP_NEAR_NEARLL3: u32 = 135;
pub const THR_COMP_NEW_NEWLL3: u32 = 136;
pub const THR_COMP_NEW_NEARESTLL3: u32 = 137;
pub const THR_COMP_NEAREST_NEWLL3: u32 = 138;
pub const THR_COMP_NEW_NEARLL3: u32 = 139;
pub const THR_COMP_NEAR_NEWLL3: u32 = 140;
pub const THR_COMP_GLOBAL_GLOBALLL3: u32 = 141;
pub const THR_COMP_NEAR_NEARLG: u32 = 142;
pub const THR_COMP_NEW_NEWLG: u32 = 143;
pub const THR_COMP_NEW_NEARESTLG: u32 = 144;
pub const THR_COMP_NEAREST_NEWLG: u32 = 145;
pub const THR_COMP_NEW_NEARLG: u32 = 146;
pub const THR_COMP_NEAR_NEWLG: u32 = 147;
pub const THR_COMP_GLOBAL_GLOBALLG: u32 = 148;
pub const THR_COMP_NEAR_NEARBA: u32 = 149;
pub const THR_COMP_NEW_NEWBA: u32 = 150;
pub const THR_COMP_NEW_NEARESTBA: u32 = 151;
pub const THR_COMP_NEAREST_NEWBA: u32 = 152;
pub const THR_COMP_NEW_NEARBA: u32 = 153;
pub const THR_COMP_NEAR_NEWBA: u32 = 154;
pub const THR_COMP_GLOBAL_GLOBALBA: u32 = 155;
pub const THR_DC: u32 = 156;
pub const THR_PAETH: u32 = 157;
pub const THR_SMOOTH: u32 = 158;
pub const THR_SMOOTH_V: u32 = 159;
pub const THR_SMOOTH_H: u32 = 160;
pub const THR_H_PRED: u32 = 161;
pub const THR_V_PRED: u32 = 162;
pub const THR_D135_PRED: u32 = 163;
pub const THR_D203_PRED: u32 = 164;
pub const THR_D157_PRED: u32 = 165;
pub const THR_D67_PRED: u32 = 166;
pub const THR_D113_PRED: u32 = 167;
pub const THR_D45_PRED: u32 = 168;
pub const MAX_MODES: u32 = 169;
pub const SINGLE_REF_MODE_START: u32 = 0;
pub const SINGLE_REF_MODE_END: u32 = 28;
pub const NUM_SINGLE_REF_MODES: u32 = 28;
pub const THR_MODE_START: u32 = 0;
pub const THR_MODE_END: u32 = 169;
pub const THR_INTER_MODE_START: u32 = 0;
pub const THR_INTER_MODE_END: u32 = 156;
pub const THR_INVALID: u32 = 255;

pub type THR_MODES = u8;

pub const FULL_TXFM_RD: u32 = 0;
pub const LOW_TXFM_RD: u32 = 1;

pub type TXFM_RD_MODEL = u8;

pub const USE_FULL_RD: u32 = 0;
pub const USE_FAST_RD: u32 = 1;
pub const USE_LARGESTALL: u32 = 2;

pub type TX_SIZE_SEARCH_METHOD = u8;

pub const GOOD: u32 = 0;
pub const REALTIME: u32 = 1;
pub const ALLINTRA: u32 = 2;

pub type MODE = u8;

// ---- av1/encoder/encodeframe.h ----

pub const DELTA_Q_PERCEPTUAL_MODULATION: i32 = 1;

// ---- av1/encoder/encodeframe_utils.h ----

pub const WRITE_FEATURE_TO_FILE: i32 = 0;
pub const FEATURE_SIZE_SMS_SPLIT: i32 = 17;
pub const FEATURE_SIZE_SMS_PRUNE_PART: i32 = 25;
pub const FEATURE_SIZE_SMS_TERM_NONE: i32 = 28;
pub const MAX_NUM_CLASSES_MAX_MIN_PART_PRED: i32 = 4;
pub const FEATURE_SMS_NONE_FLAG: i32 = 1;

pub const FEATURE_SMS_SPLIT_FLAG: i32 = 1 << 1;

pub const FEATURE_SMS_RECT_FLAG: i32 = 1 << 2;

pub const FEATURE_SMS_PRUNE_PART_FLAG: i32 =
    FEATURE_SMS_NONE_FLAG | FEATURE_SMS_SPLIT_FLAG | FEATURE_SMS_RECT_FLAG;

pub const FEATURE_SMS_SPLIT_MODEL_FLAG: i32 = FEATURE_SMS_NONE_FLAG | FEATURE_SMS_SPLIT_FLAG;

pub const SUB_PARTITIONS_RECT: i32 = 2;
pub const SUB_PARTITIONS_SPLIT: i32 = 4;
pub const SUB_PARTITIONS_AB: i32 = 3;
pub const SUB_PARTITIONS_PART4: i32 = 4;
pub const HORZ4: u32 = 0;
pub const VERT4: u32 = 1;
pub const NUM_PART4_TYPES: u32 = 2;

pub type PART4_TYPES = u8;

pub const HORZ_A: u32 = 0;
pub const HORZ_B: u32 = 1;
pub const VERT_A: u32 = 2;
pub const VERT_B: u32 = 3;
pub const NUM_AB_PARTS: u32 = 4;

pub type AB_PART_TYPE = u8;

pub const HORZ: u32 = 0;
pub const VERT: u32 = 1;
pub const NUM_RECT_PARTS: u32 = 2;

pub type RECT_PART_TYPE = u8;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct RD_RECT_PART_WIN_INFO {
    pub rect_part_win: [i32; 2],
}

pub const SB_SINGLE_PASS: u32 = 0;
pub const SB_DRY_PASS: u32 = 1;
pub const SB_WET_PASS: u32 = 2;

pub type SB_MULTI_PASS_MODE = u8;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct RD_SEARCH_MACROBLOCK_CONTEXT {
    pub a: [ENTROPY_CONTEXT; 96],
    pub l: [ENTROPY_CONTEXT; 96],
    pub sa: [PARTITION_CONTEXT; 32],
    pub sl: [PARTITION_CONTEXT; 32],
    pub p_ta: *mut TXFM_CONTEXT,
    pub p_tl: *mut TXFM_CONTEXT,
    pub ta: [TXFM_CONTEXT; 32],
    pub tl: [TXFM_CONTEXT; 32],
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct SB_FIRST_PASS_STATS {
    pub x_ctx: RD_SEARCH_MACROBLOCK_CONTEXT,
    pub rd_count: RD_COUNTS,
    pub split_count: i32,
    pub fc: FRAME_COUNTS,
    pub inter_mode_rd_models: [InterModeRdModel; 22],
    pub thresh_freq_fact: [[i32; 169]; 22],
    pub current_qindex: i32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct PartitionBlkParams {
    pub mi_step: i32,
    pub mi_row: i32,
    pub mi_col: i32,
    pub mi_row_edge: i32,
    pub mi_col_edge: i32,
    pub width: i32,
    pub min_partition_size_1d: i32,
    pub bsize_at_least_8x8: i32,
    pub has_rows: i32,
    pub has_cols: i32,
    pub bsize: BLOCK_SIZE,
    pub subsize: BLOCK_SIZE,
    pub split_bsize2: BLOCK_SIZE,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct PartitionSearchState {
    pub intra_part_info: *mut PartitionSearchInfo,
    pub part_blk_params: PartitionBlkParams,
    pub split_part_rect_win: [RD_RECT_PART_WIN_INFO; 4],
    pub this_rdc: RD_STATS,
    pub sum_rdc: RD_STATS,
    pub tmp_partition_cost: [i32; 4],
    pub partition_cost: *mut i32,
    pub none_rd: i64,
    pub split_rd: [i64; 4],
    pub rect_part_rd: [[i64; 2]; 2],
    pub is_split_ctx_is_ready: [i32; 2],
    pub is_rect_ctx_is_ready: [i32; 2],
    pub terminate_partition_search: i32,
    pub partition_none_allowed: i32,
    pub partition_rect_allowed: [i32; 2],
    pub do_rectangular_split: i32,
    pub do_square_split: i32,
    pub prune_rect_part: [i32; 2],
    pub ss_x: i32,
    pub ss_y: i32,
    pub pl_ctx_idx: i32,
    pub found_best_partition: bool,
}

// ---- av1/encoder/encodemb.h ----

pub const AV1_XFORM_QUANT_FP: u32 = 0;
pub const AV1_XFORM_QUANT_B: u32 = 1;
pub const AV1_XFORM_QUANT_DC: u32 = 2;
pub const AV1_XFORM_QUANT_SKIP_QUANT: u32 = 3;
pub const AV1_XFORM_QUANT_TYPES: u32 = 4;
pub const NO_TRELLIS_OPT: u32 = 0;
pub const FULL_TRELLIS_OPT: u32 = 1;
pub const FINAL_PASS_TRELLIS_OPT: u32 = 2;
pub const NO_ESTIMATE_YRD_TRELLIS_OPT: u32 = 3;

pub type TRELLIS_OPT_TYPE = u8;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct optimize_ctx {
    pub ta: [[ENTROPY_CONTEXT; 32]; 3],
    pub tl: [[ENTROPY_CONTEXT; 32]; 3],
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct encode_b_args {
    pub cpi: *const AV1_COMP,
    pub x: *mut MACROBLOCK,
    pub ctx: *mut optimize_ctx,
    pub ta: *mut ENTROPY_CONTEXT,
    pub tl: *mut ENTROPY_CONTEXT,
    pub dry_run: RUN_TYPE,
    pub enable_optimize_b: TRELLIS_OPT_TYPE,
}

// ---- av1/encoder/encoder.h ----

pub const SCENE_CUT_KEY_TEST_INTERVAL: i32 = 16;
pub const TF_LOOKAHEAD_IDX_THR: i32 = 7;
pub const CHROMA_CB_QP_SCALE: f64 = 1.04f64;
pub const CHROMA_CR_QP_SCALE: f64 = 1.04f64;
pub const CHROMA_QP_SCALE: f64 = -0.46f64;
pub const CHROMA_QP_OFFSET: f64 = 9.26f64;
pub const QP_SCALE_FACTOR: f64 = 2.0f64;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_rational64 {
    pub num: i64,
    pub den: i32,
}

pub type aom_rational64_t = aom_rational64;

pub const FRAMEFLAGS_KEY: u32 = 1;
pub const FRAMEFLAGS_GOLDEN: u32 = 2;
pub const FRAMEFLAGS_BWDREF: u32 = 4;
pub const FRAMEFLAGS_ALTREF: u32 = 8;
pub const FRAMEFLAGS_INTRAONLY: u32 = 16;
pub const FRAMEFLAGS_SWITCH: u32 = 32;
pub const FRAMEFLAGS_ERROR_RESILIENT: u32 = 64;
pub const MIN_PYR_LEVEL: i32 = 1;
pub const NO_AQ: u32 = 0;
pub const VARIANCE_AQ: u32 = 1;
pub const COMPLEXITY_AQ: u32 = 2;
pub const CYCLIC_REFRESH_AQ: u32 = 3;
pub const AQ_MODE_COUNT: u32 = 4;

pub type AQ_MODE = u8;

pub const NO_DELTA_Q: u32 = 0;
pub const DELTA_Q_OBJECTIVE: u32 = 1;
pub const DELTA_Q_PERCEPTUAL: u32 = 2;
pub const DELTA_Q_PERCEPTUAL_AI: u32 = 3;
pub const DELTA_Q_USER_RATING_BASED: u32 = 4;
pub const DELTA_Q_HDR: u32 = 5;
pub const DELTA_Q_VARIANCE_BOOST: u32 = 6;
pub const DELTA_Q_MODE_COUNT: u32 = 7;

pub type DELTAQ_MODE = u8;

pub const RESIZE_NONE: u32 = 0;
pub const RESIZE_FIXED: u32 = 1;
pub const RESIZE_RANDOM: u32 = 2;
pub const RESIZE_DYNAMIC: u32 = 3;
pub const RESIZE_MODES: u32 = 4;

pub type RESIZE_MODE = u8;

pub const SS_CFG_SRC: u32 = 0;
pub const SS_CFG_LOOKAHEAD: u32 = 1;
pub const SS_CFG_FPF: u32 = 2;
pub const SS_CFG_TOTAL: u32 = 3;
pub const DISABLE_SCENECUT: u32 = 0;
pub const ENABLE_SCENECUT_MODE_1: u32 = 1;
pub const ENABLE_SCENECUT_MODE_2: u32 = 2;
pub const MOD_FP: MULTI_THREADED_MODULES = 0;
pub const MOD_TF: MULTI_THREADED_MODULES = 1;
pub const MOD_TPL: MULTI_THREADED_MODULES = 2;
pub const MOD_GME: MULTI_THREADED_MODULES = 3;
pub const MOD_ENC: MULTI_THREADED_MODULES = 4;
pub const MOD_LPF: MULTI_THREADED_MODULES = 5;
pub const MOD_CDEF_SEARCH: MULTI_THREADED_MODULES = 6;
pub const MOD_CDEF: MULTI_THREADED_MODULES = 7;
pub const MOD_LR: MULTI_THREADED_MODULES = 8;
pub const MOD_PACK_BS: MULTI_THREADED_MODULES = 9;
pub const MOD_FRAME_ENC: MULTI_THREADED_MODULES = 10;
pub const MOD_AI: MULTI_THREADED_MODULES = 11;
pub const NUM_MT_MODULES: MULTI_THREADED_MODULES = 12;

pub type MULTI_THREADED_MODULES = u32;

pub const COST_UPD_SB: COST_UPDATE_TYPE = 0;
pub const COST_UPD_SBROW: COST_UPDATE_TYPE = 1;
pub const COST_UPD_TILE: COST_UPDATE_TYPE = 2;
pub const COST_UPD_OFF: COST_UPDATE_TYPE = 3;
pub const NUM_COST_UPDATE_TYPES: COST_UPDATE_TYPE = 4;

pub type COST_UPDATE_TYPE = u32;

pub const LOOPFILTER_NONE: LOOPFILTER_CONTROL = 0;
pub const LOOPFILTER_ALL: LOOPFILTER_CONTROL = 1;
pub const LOOPFILTER_REFERENCE: LOOPFILTER_CONTROL = 2;
pub const LOOPFILTER_SELECTIVELY: LOOPFILTER_CONTROL = 3;

pub type LOOPFILTER_CONTROL = u32;

pub const SKIP_APPLY_RESTORATION: u32 = 1;
pub const SKIP_APPLY_SUPERRES: u32 = 2;
pub const SKIP_APPLY_CDEF: u32 = 4;
pub const SKIP_APPLY_LOOPFILTER: u32 = 8;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct ResizeCfg {
    pub resize_mode: RESIZE_MODE,
    pub resize_scale_denominator: u8,
    pub resize_kf_scale_denominator: u8,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct PartitionCfg {
    pub enable_rect_partitions: bool,
    pub enable_ab_partitions: bool,
    pub enable_1to4_partitions: bool,
    pub min_partition_size: BLOCK_SIZE,
    pub max_partition_size: BLOCK_SIZE,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct IntraModeCfg {
    pub enable_intra_edge_filter: bool,
    pub enable_filter_intra: bool,
    pub enable_smooth_intra: bool,
    pub enable_paeth_intra: bool,
    pub enable_cfl_intra: bool,
    pub enable_directional_intra: bool,
    pub enable_diagonal_intra: bool,
    pub enable_angle_delta: bool,
    pub auto_intra_tools_off: bool,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct TxfmSizeTypeCfg {
    pub enable_tx64: bool,
    pub enable_flip_idtx: bool,
    pub enable_rect_tx: bool,
    pub reduced_tx_type_set: bool,
    pub use_intra_dct_only: bool,
    pub use_inter_dct_only: bool,
    pub use_intra_default_tx_only: bool,
    pub enable_tx_size_search: bool,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct CompoundTypeCfg {
    pub enable_dist_wtd_comp: bool,
    pub enable_masked_comp: bool,
    pub enable_smooth_interintra: bool,
    pub enable_diff_wtd_comp: bool,
    pub enable_interinter_wedge: bool,
    pub enable_interintra_wedge: bool,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct SuperResCfg {
    pub superres_qthresh: i32,
    pub superres_kf_qthresh: i32,
    pub superres_scale_denominator: u8,
    pub superres_kf_scale_denominator: u8,
    pub superres_mode: aom_superres_mode,
    pub enable_superres: bool,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct KeyFrameCfg {
    pub key_freq_min: i32,
    pub key_freq_max: i32,
    pub enable_keyframe_filtering: i32,
    pub sframe_dist: i32,
    pub sframe_mode: i32,
    pub auto_key: bool,
    pub fwd_kf_dist: i32,
    pub fwd_kf_enabled: bool,
    pub enable_sframe: bool,
    pub enable_intrabc: bool,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct RateControlCfg {
    pub starting_buffer_level_ms: i64,
    pub optimal_buffer_level_ms: i64,
    pub maximum_buffer_size_ms: i64,
    pub target_bandwidth: i64,
    pub vbr_corpus_complexity_lap: u32,
    pub max_intra_bitrate_pct: u32,
    pub max_inter_bitrate_pct: u32,
    pub gf_cbr_boost_pct: u32,
    pub min_cr: u32,
    pub drop_frames_water_mark: i32,
    pub under_shoot_pct: i32,
    pub over_shoot_pct: i32,
    pub worst_allowed_q: i32,
    pub best_allowed_q: i32,
    pub cq_level: i32,
    pub mode: aom_rc_mode,
    pub vbrbias: i32,
    pub vbrmin_section: i32,
    pub vbrmax_section: i32,
    pub max_consec_drop_ms: i32,
    pub force_max_q: i32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct GFConfig {
    pub lag_in_frames: i32,
    pub min_gf_interval: i32,
    pub max_gf_interval: i32,
    pub gf_min_pyr_height: i32,
    pub gf_max_pyr_height: i32,
    pub enable_auto_arf: bool,
    pub enable_auto_brf: bool,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct TileConfig {
    pub num_tile_groups: u32,
    pub mtu: u32,
    pub tile_columns: i32,
    pub tile_rows: i32,
    pub tile_width_count: i32,
    pub tile_height_count: i32,
    pub tile_widths: [i32; 64],
    pub tile_heights: [i32; 64],
    pub enable_large_scale_tile: bool,
    pub enable_single_tile_decoding: bool,
    pub enable_ext_tile_debug: bool,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct FrameDimensionCfg {
    pub width: i32,
    pub height: i32,
    pub forced_max_frame_width: i32,
    pub forced_max_frame_height: i32,
    pub render_width: i32,
    pub render_height: i32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct MotionModeCfg {
    pub enable_warped_motion: bool,
    pub allow_warped_motion: bool,
    pub enable_obmc: bool,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct DecoderModelCfg {
    pub timing_info: aom_timing_info_t,
    pub num_units_in_decoding_tick: u32,
    pub decoder_model_info_present_flag: bool,
    pub display_model_info_present_flag: bool,
    pub timing_info_present: bool,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct CostUpdateFreq {
    pub coeff: COST_UPDATE_TYPE,
    pub mode: COST_UPDATE_TYPE,
    pub mv: COST_UPDATE_TYPE,
    pub dv: COST_UPDATE_TYPE,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct RefFrameCfg {
    pub max_reference_frames: u32,
    pub enable_reduced_reference_set: bool,
    pub enable_onesided_comp: bool,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct ColorCfg {
    pub color_primaries: aom_color_primaries_t,
    pub transfer_characteristics: aom_transfer_characteristics_t,
    pub matrix_coefficients: aom_matrix_coefficients_t,
    pub chroma_sample_position: aom_chroma_sample_position_t,
    pub color_range: aom_color_range_t,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct UnitTestCfg {
    pub motion_vector_unit_test: u32,
    pub sb_multipass_unit_test: u32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct TuneCfg {
    pub vmaf_model_path: *const core::ffi::c_char,
    pub film_grain_table_filename: *const core::ffi::c_char,
    pub tuning: aom_tune_metric,
    pub content: aom_tune_content,
    pub film_grain_test_vector: i32,
    pub dist_metric: aom_dist_metric,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct InputCfg {
    pub init_framerate: f64,
    pub input_bit_depth: u32,
    pub limit: u32,
    pub chroma_subsampling_x: u32,
    pub chroma_subsampling_y: u32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct QuantizationCfg {
    pub use_fixed_qp_offsets: i32,
    pub qm_minlevel: i32,
    pub qm_maxlevel: i32,
    pub quant_b_adapt: i32,
    pub aq_mode: AQ_MODE,
    pub deltaq_mode: DELTAQ_MODE,
    pub deltaq_strength: u32,
    pub enable_chroma_deltaq: bool,
    pub enable_hdr_deltaq: bool,
    pub using_qm: bool,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct AlgoCfg {
    pub sharpness: i32,
    pub enable_adaptive_sharpness: bool,
    pub disable_trellis_quant: i32,
    pub arnr_max_frames: i32,
    pub arnr_strength: i32,
    pub cdf_update_mode: u8,
    pub enable_tpl_model: bool,
    pub enable_overlay: bool,
    pub loopfilter_control: LOOPFILTER_CONTROL,
    pub skip_postproc_filtering: bool,
    pub mode_ref_delta_enabled: i32,
    pub screen_detection_mode: aom_screen_detection_mode,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct ToolCfg {
    pub bit_depth: aom_bit_depth_t,
    pub superblock_size: aom_superblock_size_t,
    pub enable_deltalf_mode: bool,
    pub cdef_control: CDEF_CONTROL,
    pub enable_restoration: bool,
    pub force_video_mode: bool,
    pub error_resilient_mode: bool,
    pub frame_parallel_decoding_mode: bool,
    pub enable_monochrome: bool,
    pub full_still_picture_hdr: bool,
    pub enable_dual_filter: bool,
    pub enable_order_hint: bool,
    pub ref_frame_mvs_present: bool,
    pub enable_ref_frame_mvs: bool,
    pub enable_interintra_comp: bool,
    pub enable_global_motion: bool,
    pub enable_palette: bool,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct AV1EncoderConfig {
    pub input_cfg: InputCfg,
    pub frm_dim_cfg: FrameDimensionCfg,
    pub algo_cfg: AlgoCfg,
    pub kf_cfg: KeyFrameCfg,
    pub rc_cfg: RateControlCfg,
    pub q_cfg: QuantizationCfg,
    pub resize_cfg: ResizeCfg,
    pub superres_cfg: SuperResCfg,
    pub twopass_stats_in: aom_fixed_buf_t,
    pub tool_cfg: ToolCfg,
    pub gf_cfg: GFConfig,
    pub tile_cfg: TileConfig,
    pub tune_cfg: TuneCfg,
    pub color_cfg: ColorCfg,
    pub dec_model_cfg: DecoderModelCfg,
    pub ref_frm_cfg: RefFrameCfg,
    pub unit_test_cfg: UnitTestCfg,
    pub motion_mode_cfg: MotionModeCfg,
    pub intra_mode_cfg: IntraModeCfg,
    pub txfm_cfg: TxfmSizeTypeCfg,
    pub comp_type_cfg: CompoundTypeCfg,
    pub part_cfg: PartitionCfg,
    pub cost_upd_freq: CostUpdateFreq,
    pub noise_level: f32,
    pub noise_block_size: i32,
    pub enable_dnl_denoising: i32,
    pub tier_mask: u32,
    pub border_in_pixels: i32,
    pub max_threads: i32,
    pub speed: i32,
    pub enable_low_complexity_decode: u32,
    pub target_seq_level_idx: [AV1_LEVEL; 32],
    pub profile: BITSTREAM_PROFILE,
    pub pass: aom_enc_pass,
    pub passes: i32,
    pub two_pass_output: *const core::ffi::c_char,
    pub second_pass_log: *const core::ffi::c_char,
    pub mode: MODE,
    pub row_mt: bool,
    pub fp_mt: bool,
    pub use_highbitdepth: bool,
    pub save_as_annexb: bool,
    pub partition_info_path: *const core::ffi::c_char,
    pub enable_rate_guide_deltaq: u32,
    pub rate_distribution_info: *const core::ffi::c_char,
    pub strict_level_conformance: i32,
    pub kf_max_pyr_height: i32,
    pub sb_qp_sweep: i32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct FrameProbInfo {
    pub obmc_probs: [[i32; 22]; 7],
    pub warped_probs: [i32; 7],
    pub tx_type_probs: [[[i32; 16]; 19]; 7],
    pub switchable_interp_probs: [[[i32; 3]; 16]; 7],
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct FRAME_COUNTS {
    pub switchable_interp: [[u32; 3]; 16],
}

pub const INTER_MODE_RD_DATA_OVERALL_SIZE: i32 = 6400;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct InterModeRdModel {
    pub ready: i32,
    pub a: f64,
    pub b: f64,
    pub dist_mean: f64,
    pub ld_mean: f64,
    pub sse_mean: f64,
    pub sse_sse_mean: f64,
    pub sse_ld_mean: f64,
    pub num: i32,
    pub dist_sum: f64,
    pub ld_sum: f64,
    pub sse_sum: f64,
    pub sse_sse_sum: f64,
    pub sse_ld_sum: f64,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct RdIdxPair {
    pub idx: i32,
    pub rd: i64,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct inter_modes_info {
    pub num: i32,
    pub mbmi_arr: [MB_MODE_INFO; 1024],
    pub mode_rate_arr: [i32; 1024],
    pub sse_arr: [i64; 1024],
    pub est_rd_arr: [i64; 1024],
    pub rd_idx_pair_arr: [RdIdxPair; 1024],
    pub rd_cost_arr: [RD_STATS; 1024],
    pub rd_cost_y_arr: [RD_STATS; 1024],
    pub rd_cost_uv_arr: [RD_STATS; 1024],
}

pub type InterModesInfo = inter_modes_info;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct VPartVar {
    pub sum_square_error: u32,
    pub sum_error: i32,
    pub log2_count: i32,
    pub variance: i32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct VPVariance {
    pub none: VPartVar,
    pub horz: [VPartVar; 2],
    pub vert: [VPartVar; 2],
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct VP4x4 {
    pub part_variances: VPVariance,
    pub split: [VPartVar; 4],
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct VP8x8 {
    pub part_variances: VPVariance,
    pub split: [VP4x4; 4],
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct VP16x16 {
    pub part_variances: VPVariance,
    pub split: [VP8x8; 4],
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct VP32x32 {
    pub part_variances: VPVariance,
    pub split: [VP16x16; 4],
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct VP64x64 {
    pub part_variances: VPVariance,
    pub split: [VP32x32; 4],
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct VP128x128 {
    pub part_variances: VPVariance,
    pub split: *mut VP64x64,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct VarBasedPartitionInfo {
    pub thresholds: [i64; 5],
    pub threshold_minmax: i64,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct AV1EncRowMultiThreadSync {
    pub mutex_: *mut pthread_mutex_t,
    pub cond_: *mut pthread_cond_t,
    pub num_finished_cols: *mut i32,
    pub sync_range: i32,
    pub intrabc_extra_top_right_sb_delay: i32,
    pub rows: i32,
    pub next_mi_row: i32,
    pub num_threads_working: i32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct TileDataEnc {
    pub tile_info: TileInfo,
    pub __aom_align_tctx: [crate::platform::Align16; 0],
    pub tctx: FRAME_CONTEXT,
    pub row_ctx: *mut FRAME_CONTEXT,
    pub abs_sum_level: u64,
    pub allow_update_cdf: u8,
    pub inter_mode_rd_models: [InterModeRdModel; 22],
    pub row_mt_sync: AV1EncRowMultiThreadSync,
    pub firstpass_top_mv: MV,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct RD_COUNTS {
    pub compound_ref_used_flag: i32,
    pub skip_mode_used_flag: i32,
    pub tx_type_used: [[i32; 16]; 19],
    pub obmc_used: [[i32; 2]; 22],
    pub warped_used: [i32; 2],
    pub newmv_or_intra_blocks: i32,
    pub seg_tmp_pred_cost: [u64; 2],
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct AV1EncRowMultiThreadInfo {
    pub allocated_tile_rows: i32,
    pub allocated_tile_cols: i32,
    pub allocated_rows: i32,
    pub allocated_cols: i32,
    pub thread_id_to_tile_id: [i32; 64],
    pub num_tile_cols_done: *mut i32,
    pub allocated_sb_rows: i32,
    pub row_mt_exit: bool,
    pub firstpass_mt_exit: bool,
    pub mb_wiener_mt_exit: bool,
    pub mutex_: *mut pthread_mutex_t,
    pub cond_: *mut pthread_cond_t,
    pub sync_read_ptr:
        Option<unsafe extern "C-unwind" fn(*mut AV1EncRowMultiThreadSync, i32, i32) -> ()>,
    pub sync_write_ptr:
        Option<unsafe extern "C-unwind" fn(*mut AV1EncRowMultiThreadSync, i32, i32, i32) -> ()>,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct AV1EncAllIntraMultiThreadInfo {
    pub mutex_: *mut pthread_mutex_t,
    pub cond_: *mut pthread_cond_t,
    pub intra_sync_read_ptr:
        Option<unsafe extern "C-unwind" fn(*mut AV1EncRowMultiThreadSync, i32, i32) -> ()>,
    pub intra_sync_write_ptr:
        Option<unsafe extern "C-unwind" fn(*mut AV1EncRowMultiThreadSync, i32, i32, i32) -> ()>,
}

pub const NUM_RECODES_PER_FRAME: i32 = 10;
pub const MAX_PARALLEL_FRAMES: i32 = 4;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct RestoreStateBuffers {
    pub cdef_srcbuf: *mut u16,
    pub cdef_colbuf: [*mut u16; 3],
    pub rst_tmpbuf: *mut i32,
    pub rlbs: *mut RestorationLineBuffers,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct RestUnitSearchInfo {
    pub wiener: WienerInfo,
    pub sgrproj: SgrprojInfo,
    pub best_rtype: [RestorationType; 3],
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct AV1LrPickStruct {
    pub rusi: [*mut RestUnitSearchInfo; 3],
    pub dgd_avg: *mut i16,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct PrimaryMultiThreadInfo {
    pub num_workers: i32,
    pub num_mod_workers: [i32; 12],
    pub workers: *mut AVxWorker,
    pub tile_thr_data: *mut EncWorkerData,
    pub cdef_worker: *mut AV1CdefWorkerData,
    pub p_workers: [*mut AVxWorker; 4],
    pub p_num_workers: i32,
    pub prev_num_enc_workers: i32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct MultiThreadInfo {
    pub num_workers: i32,
    pub num_mod_workers: [i32; 12],
    pub workers: *mut AVxWorker,
    pub tile_thr_data: *mut EncWorkerData,
    pub row_mt_enabled: bool,
    pub pack_bs_mt_enabled: bool,
    pub enc_row_mt: AV1EncRowMultiThreadInfo,
    pub intra_mt: AV1EncAllIntraMultiThreadInfo,
    pub tpl_row_mt: AV1TplRowMultiThreadInfo,
    pub lf_row_sync: AV1LfSync,
    pub lr_row_sync: AV1LrSync,
    pub pack_bs_sync: AV1EncPackBSSync,
    pub gm_sync: AV1GlobalMotionSync,
    pub tf_sync: AV1TemporalFilterSync,
    pub cdef_sync: AV1CdefSync,
    pub cdef_worker: *mut AV1CdefWorkerData,
    pub restore_state_buf: RestoreStateBuffers,
    pub pipeline_lpf_mt_with_enc: i32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct ActiveMap {
    pub enabled: i32,
    pub update: i32,
    pub map: *mut u8,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct ForceIntegerMVInfo {
    pub cs_rate_array: [f64; 32],
    pub rate_index: i32,
    pub rate_size: i32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct MBMIExtFrameBufferInfo {
    pub frame_base: *mut MB_MODE_INFO_EXT_FRAME,
    pub alloc_size: i32,
    pub stride: i32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct GlobalMotionInfo {
    pub search_done: bool,
    pub ref_buf: [*mut YV12_BUFFER_CONFIG; 8],
    pub num_ref_frames: [i32; 2],
    pub reference_frames: [[FrameDistPair; 7]; 2],
    pub segment_map_w: i32,
    pub segment_map_h: i32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct InterpSearchFlags {
    pub default_interp_skip_flags: i32,
    pub interp_filter_search_mask: u16,
}

pub type fractional_mv_step_fp = unsafe extern "C-unwind" fn(
    *mut MACROBLOCKD,
    *const AV1_COMMON,
    *const SUBPEL_MOTION_SEARCH_PARAMS,
    MV,
    *const FULLPEL_MV_STATS,
    *mut MV,
    *mut i32,
    *mut u32,
    *mut int_mv,
) -> i32;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct MotionVectorSearchParams {
    pub max_mv_magnitude: i32,
    pub mv_step_param: i32,
    pub find_fractional_mv_step: Option<fractional_mv_step_fp>,
    pub search_site_cfg: [[search_site_config; 6]; 3],
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct RefreshFrameInfo {
    pub golden_frame: bool,
    pub bwd_ref_frame: bool,
    pub alt_ref_frame: bool,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct ResizePendingParams {
    pub width: i32,
    pub height: i32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct RefFrameDistanceInfo {
    pub ref_relative_dist: [i32; 7],
    pub nearest_past_ref: i8,
    pub nearest_future_ref: i8,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct WinnerModeParams {
    pub coeff_opt_thresholds: [[u32; 2]; 3],
    pub tx_size_search_methods: [TX_SIZE_SEARCH_METHOD; 3],
    pub use_transform_domain_distortion: [u32; 3],
    pub tx_domain_dist_threshold: [u32; 3],
    pub skip_txfm_level: [u32; 3],
    pub predict_dc_level: [u32; 3],
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct ExtRefreshFrameFlagsInfo {
    pub last_frame: bool,
    pub golden_frame: bool,
    pub bwd_ref_frame: bool,
    pub alt2_ref_frame: bool,
    pub alt_ref_frame: bool,
    pub update_pending: bool,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct ExternalFlags {
    pub ref_frame_flags: i32,
    pub refresh_frame: ExtRefreshFrameFlagsInfo,
    pub refresh_frame_context: bool,
    pub refresh_frame_context_pending: bool,
    pub use_ref_frame_mvs: bool,
    pub use_error_resilient: bool,
    pub use_s_frame: bool,
    pub use_primary_ref_none: bool,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct MV_STATS {
    pub high_prec: i32,
    pub q: i32,
    pub order: i32,
    pub inter_count: i32,
    pub intra_count: i32,
    pub default_mvs: i32,
    pub mv_joint_count: [i32; 4],
    pub last_bit_zero: i32,
    pub last_bit_nonzero: i32,
    pub total_mv_rate: i32,
    pub hp_total_mv_rate: i32,
    pub lp_total_mv_rate: i32,
    pub horz_text: i32,
    pub vert_text: i32,
    pub diag_text: i32,
    pub valid: i32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct WeberStats {
    pub mb_wiener_variance: i64,
    pub src_variance: i64,
    pub rec_variance: i64,
    pub src_pix_max: i16,
    pub rec_pix_max: i16,
    pub distortion: i64,
    pub satd: i64,
    pub max_scale: f64,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct FRAME_INDEX_SET {
    pub show_frame_count: i32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct CODING_CONTEXT {
    pub lf: loopfilter,
    pub cdef_info: CdefInfo,
    pub copy_buffer: YV12_BUFFER_CONFIG,
    pub rc: RATE_CONTROL,
    pub mv_stats: MV_STATS,
    pub frame_number: u32,
    pub frame_index_set: FRAME_INDEX_SET,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct FRAME_INFO {
    pub frame_width: i32,
    pub frame_height: i32,
    pub mi_rows: i32,
    pub mi_cols: i32,
    pub mb_rows: i32,
    pub mb_cols: i32,
    pub num_mbs: i32,
    pub bit_depth: aom_bit_depth_t,
    pub subsampling_x: i32,
    pub subsampling_y: i32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct EncSegmentationInfo {
    pub map: *mut u8,
    pub has_lossless_segment: bool,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct TimeStamps {
    pub prev_ts_start: i64,
    pub prev_ts_end: i64,
    pub first_ts_start: i64,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct CoeffBufferPool {
    pub tcoeff: *mut tran_low_t,
    pub eobs: *mut u16,
    pub entropy_ctx: *mut u8,
}

pub const DUCKY_ENCODE_FRAME_MODE_NONE: u32 = 0;
pub const DUCKY_ENCODE_FRAME_MODE_QINDEX: u32 = 1;
pub const DUCKY_ENCODE_FRAME_MODE_QINDEX_RDMULT: u32 = 2;

pub type DUCKY_ENCODE_FRAME_MODE = u8;

pub const DUCKY_ENCODE_GOP_MODE_NONE: u32 = 0;
pub const DUCKY_ENCODE_GOP_MODE_RCL: u32 = 1;

pub type DUCKY_ENCODE_GOP_MODE = u8;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct DuckyEncodeFrameInfo {
    pub qp_mode: DUCKY_ENCODE_FRAME_MODE,
    pub gop_mode: DUCKY_ENCODE_GOP_MODE,
    pub q_index: i32,
    pub rdmult: i32,
    pub superblock_encode_qindex: *mut i32,
    pub superblock_encode_rdmult: *mut i32,
    pub delta_q_enabled: i32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct DuckyEncodeFrameResult {
    pub global_order_idx: i32,
    pub q_index: i32,
    pub rdmult: i32,
    pub rate: i32,
    pub dist: i64,
    pub psnr: f64,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct DuckyEncodeInfo {
    pub frame_info: DuckyEncodeFrameInfo,
    pub frame_result: DuckyEncodeFrameResult,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct RTC_REF {
    pub reference: [i32; 7],
    pub ref_idx: [i32; 7],
    pub refresh: [i32; 8],
    pub set_ref_frame_config: i32,
    pub non_reference_frame: i32,
    pub ref_frame_comp: [i32; 3],
    pub gld_idx_1layer: i32,
    pub buffer_time_index: [u32; 8],
    pub buffer_spatial_layer: [u8; 8],
    pub reference_was_previous_frame: bool,
    pub bias_recovery_frame: bool,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct AV1_COMP_DATA {
    pub cx_data: *mut u8,
    pub cx_data_sz: usize,
    pub frame_size: usize,
    pub lib_flags: u32,
    pub ts_frame_start: i64,
    pub ts_frame_end: i64,
    pub flush: i32,
    pub timestamp_ratio: *const aom_rational64_t,
    pub pop_lookahead: i32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct AV1_PRIMARY {
    pub parallel_cpi: [*mut AV1_COMP; 4],
    pub parallel_frames_data: [AV1_COMP_DATA; 3],
    pub ref_frame_map_copy: [*mut RefCntBuffer; 8],
    pub ts_start_last_show_frame: i64,
    pub ts_end_last_show_frame: i64,
    pub num_fp_contexts: i32,
    pub filter_level: [i32; 2],
    pub filter_level_u: i32,
    pub filter_level_v: i32,
    pub cpi: *mut AV1_COMP,
    pub cpi_lap: *mut AV1_COMP,
    pub lookahead: *mut lookahead_ctx,
    pub seq_params_locked: i32,
    pub output_pkt_list: *mut aom_codec_pkt_list,
    pub internal_altref_allowed: i32,
    pub show_existing_alt_ref: i32,
    pub gf_group: GF_GROUP,
    pub gf_state: GF_STATE,
    pub lap_enabled: i32,
    pub level_params: AV1LevelParams,
    pub b_calculate_psnr: i32,
    pub frames_left: i32,
    pub twopass: TWO_PASS,
    pub p_rc: PRIMARY_RATE_CONTROL,
    pub tf_info: TEMPORAL_FILTER_INFO,
    pub seq_params: SequenceHeader,
    pub use_svc: i32,
    pub buffer_removal_time_present: bool,
    pub number_temporal_layers: u32,
    pub number_spatial_layers: u32,
    pub error: aom_internal_error_info,
    pub fn_ptr: [aom_variance_fn_ptr_t; 22],
    pub tpl_sb_rdmult_scaling_factors: *mut f64,
    pub tpl_data: TplParams,
    pub mv_stats: MV_STATS,
    pub fb_of_context_type: [i32; 8],
    pub p_mt_info: PrimaryMultiThreadInfo,
    pub frame_probs: FrameProbInfo,
    pub valid_gm_model_found: [i32; 7],
    pub rtc_ref: RTC_REF,
    pub intra_row_mt_sync: AV1EncRowMultiThreadSync,
    pub b_freeze_internal_state: i32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct AV1_COMP {
    pub ppi: *mut AV1_PRIMARY,
    pub enc_quant_dequant_params: EncQuantDequantParams,
    pub td: ThreadData,
    pub counts: FRAME_COUNTS,
    pub mbmi_ext_info: MBMIExtFrameBufferInfo,
    pub coeff_buffer_base: *mut CB_COEFF_BUFFER,
    pub coeff_buffer_pool: CoeffBufferPool,
    pub common: AV1_COMMON,
    pub oxcf: AV1EncoderConfig,
    pub optimize_seg_arr: [TRELLIS_OPT_TYPE; 8],
    pub source: *mut YV12_BUFFER_CONFIG,
    pub last_source: *mut YV12_BUFFER_CONFIG,
    pub unscaled_source: *mut YV12_BUFFER_CONFIG,
    pub scaled_source: YV12_BUFFER_CONFIG,
    pub unscaled_last_source: *mut YV12_BUFFER_CONFIG,
    pub scaled_last_source: YV12_BUFFER_CONFIG,
    pub unfiltered_source: *mut YV12_BUFFER_CONFIG,
    pub orig_source: YV12_BUFFER_CONFIG,
    pub skip_tpl_setup_stats: i32,
    pub cb_delta_rdmult_enabled: i32,
    pub tpl_rdmult_scaling_factors: *mut f64,
    pub tf_ctx: TemporalFilterCtx,
    pub cdef_search_ctx: *mut CdefSearchCtx,
    pub force_intpel_info: ForceIntegerMVInfo,
    pub scaled_ref_buf: [*mut RefCntBuffer; 7],
    pub last_show_frame_buf: *mut RefCntBuffer,
    pub refresh_frame: RefreshFrameInfo,
    pub rt_reduce_num_ref_buffers: i32,
    pub ext_flags: ExternalFlags,
    pub last_frame_uf: YV12_BUFFER_CONFIG,
    pub trial_frame_rst: YV12_BUFFER_CONFIG,
    pub ambient_err: i64,
    pub rd: RD_OPT,
    pub coding_context: CODING_CONTEXT,
    pub gm_info: GlobalMotionInfo,
    pub winner_mode_params: WinnerModeParams,
    pub time_stamps: TimeStamps,
    pub rc: RATE_CONTROL,
    pub framerate: f64,
    pub ref_frame_flags: i32,
    pub speed: i32,
    pub sf: SPEED_FEATURES,
    pub mv_search_params: MotionVectorSearchParams,
    pub all_one_sided_refs: i32,
    pub enc_seg: EncSegmentationInfo,
    pub cyclic_refresh: *mut CYCLIC_REFRESH,
    pub active_map: ActiveMap,
    pub gf_frame_index: u8,
    pub droppable: i32,
    pub frame_info: FRAME_INFO,
    pub frame_index_set: FRAME_INDEX_SET,
    pub data_alloc_width: i32,
    pub data_alloc_height: i32,
    pub initial_mbs: i32,
    pub frame_size_related_setup_done: bool,
    pub last_coded_width: i32,
    pub last_coded_height: i32,
    pub resize_pending_params: ResizePendingParams,
    pub tile_data: *mut TileDataEnc,
    pub allocated_tiles: i32,
    pub token_info: TokenInfo,
    pub vaq_refresh: i32,
    pub vbp_info: VarBasedPartitionInfo,
    pub num_frame_recode: i32,
    pub frame_new_probs: [FrameProbInfo; 10],
    pub do_update_frame_probs_txtype: [i32; 10],
    pub do_update_frame_probs_obmc: [i32; 10],
    pub do_update_frame_probs_warp: [i32; 10],
    pub do_update_frame_probs_interpfilter: [i32; 10],
    pub new_framerate: f64,
    pub do_update_vbr_bits_off_target_fast: i32,
    pub mt_info: MultiThreadInfo,
    pub existing_fb_idx_to_show: i32,
    pub intrabc_used: i32,
    pub prune_ref_frame_mask: i32,
    pub keep_single_ref_frame_mask: i32,
    pub keep_comp_ref_frame_mask: i32,
    pub lr_ctxt: AV1LrStruct,
    pub pick_lr_ctxt: AV1LrPickStruct,
    pub film_grain_table: *mut aom_film_grain_table_t,
    pub denoise_and_model: *mut aom_denoise_and_model_t,
    pub interp_search_flags: InterpSearchFlags,
    pub use_screen_content_tools: i32,
    pub is_screen_content_type: i32,
    pub frame_header_count: i32,
    pub deltaq_used: i32,
    pub ref_frame_dist_info: RefFrameDistanceInfo,
    pub ssim_rdmult_scaling_factors: *mut f64,
    pub svc: SVC,
    pub compressor_stage: COMPRESSOR_STAGE,
    pub last_frame_type: FRAME_TYPE,
    pub num_tg: i32,
    pub superres_mode: aom_superres_mode,
    pub firstpass_data: FirstPassData,
    pub noise_estimate: NOISE_ESTIMATE,
    pub consec_zero_mv: *mut u8,
    pub consec_zero_mv_alloc_size: i32,
    pub fp_block_size: BLOCK_SIZE,
    pub sb_counter: i32,
    pub ext_part_controller: ExtPartController,
    pub mv_stats: MV_STATS,
    pub ref_refresh_index: i32,
    pub refresh_idx_available: bool,
    pub ref_idx_to_skip: i32,
    pub do_frame_data_update: bool,
    pub mb_weber_stats: *mut WeberStats,
    pub prep_rate_estimates: *mut i32,
    pub ext_rate_distribution: *mut f64,
    pub ext_rate_scale: f64,
    pub weber_bsize: BLOCK_SIZE,
    pub norm_wiener_variance: i64,
    pub mb_delta_q: *mut i32,
    pub is_dropped_frame: bool,
    pub twopass_frame: TWO_PASS_FRAME,
    pub second_pass_log_stream: *mut FILE,
    pub src_sad_blk_64x64: *mut u64,
    pub src_sad_blk_alloc_size: i32,
    pub rec_sse: u64,
    pub use_ducky_encode: i32,
    pub ducky_encode_info: DuckyEncodeInfo,
    pub frames_since_last_update: i32,
    pub zeromv_skip_thresh_exit_part: [u32; 22],
    pub alloc_pyramid: bool,
    pub palette_pixel_num: i32,
    pub scaled_last_source_available: i32,
    pub roi: aom_roi_map_t,
    pub ext_ratectrl: AOM_EXT_RATECTRL,
    pub extrc_tpl_gop_stats: AomTplGopStats,
    pub do_border_pad: bool,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct EncodeFrameInput {
    pub source: *mut YV12_BUFFER_CONFIG,
    pub last_source: *mut YV12_BUFFER_CONFIG,
    pub ts_duration: i64,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct EncodeFrameParams {
    pub error_resilient_mode: i32,
    pub frame_type: FRAME_TYPE,
    pub primary_ref_frame: i32,
    pub order_offset: i32,
    pub show_frame: i32,
    pub refresh_frame_flags: i32,
    pub show_existing_frame: i32,
    pub existing_fb_idx_to_show: i32,
    pub ref_frame_flags: i32,
    pub remapped_ref_idx: [i32; 8],
    pub refresh_frame: RefreshFrameInfo,
    pub speed: i32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct RefFrameMapPair {
    pub pyr_level: i32,
    pub disp_order: i32,
}

pub const TICKS_PER_SEC: i64 = 10000000 as i64;
pub const ALT_MIN_LAG: i32 = 3;
pub const MAX_GFUBOOST_FACTOR: f64 = 10.0f64;

// ---- av1/encoder/encoder_utils.h ----

pub const AM_SEGMENT_ID_INACTIVE: i32 = 7;
pub const AM_SEGMENT_ID_ACTIVE: i32 = 0;

// ---- av1/encoder/encodetxb.h ----

pub const TXB_SKIP_CTX_MASK: i32 = 15;
pub const DC_SIGN_CTX_SHIFT: i32 = 4;
pub const DC_SIGN_CTX_MASK: i32 = 3;

// ---- av1/encoder/ethread.h ----

#[derive(Copy, Clone)]
#[repr(C)]
pub struct EncWorkerData {
    pub cpi: *mut AV1_COMP,
    pub td: *mut ThreadData,
    pub original_td: *mut ThreadData,
    pub error_info: aom_internal_error_info,
    pub lf_sync: *mut AV1LfSync,
    pub lf_data: *mut LFWorkerData,
    pub start: i32,
    pub thread_id: i32,
}

// ---- av1/encoder/external_partition.h ----

#[derive(Copy, Clone)]
#[repr(C)]
pub struct ExtPartController {
    pub ready: i32,
    pub test_mode: i32,
    pub config: aom_ext_part_config_t,
    pub model: aom_ext_part_model_t,
    pub funcs: aom_ext_part_funcs_t,
}

// ---- av1/encoder/firstpass.h ----

pub const MIN_ZERO_MOTION: f64 = 0.95f64;
pub const MAX_SR_CODED_ERROR: i32 = 40;
pub const MAX_RAW_ERR_VAR: i32 = 2000;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct FIRSTPASS_STATS {
    pub frame: f64,
    pub weight: f64,
    pub intra_error: f64,
    pub frame_avg_wavelet_energy: f64,
    pub coded_error: f64,
    pub sr_coded_error: f64,
    pub lt_coded_error: f64,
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

pub const FIRSTPASS_INFO_STATS_PAST_MIN: i32 = 1;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct FIRSTPASS_INFO {
    pub static_stats_buf: [FIRSTPASS_STATS; 49],
    pub stats_buf: *mut FIRSTPASS_STATS,
    pub stats_buf_size: i32,
    pub start_index: i32,
    pub stats_count: i32,
    pub cur_index: i32,
    pub future_stats_count: i32,
    pub past_stats_count: i32,
    pub total_stats: FIRSTPASS_STATS,
}

pub const FC_ANIMATION_THRESH: f64 = 0.15f64;
pub const FC_NORMAL: u32 = 0;
pub const FC_GRAPHICS_ANIMATION: u32 = 1;
pub const FRAME_CONTENT_TYPES: u32 = 2;

pub type FRAME_CONTENT_TYPE = u8;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct GF_GROUP {
    pub update_type: [FRAME_UPDATE_TYPE; 250],
    pub arf_src_offset: [u8; 250],
    pub cur_frame_idx: [u8; 250],
    pub layer_depth: [i32; 250],
    pub arf_boost: [i32; 250],
    pub max_layer_depth: i32,
    pub max_layer_depth_allowed: i32,
    pub q_val: [i32; 250],
    pub rdmult_val: [i32; 250],
    pub bit_allocation: [i32; 250],
    pub frame_type: [FRAME_TYPE; 250],
    pub refbuf_state: [REFBUF_STATE; 250],
    pub arf_index: i32,
    pub size: i32,
    pub src_offset: [i32; 250],
    pub display_idx: [i32; 250],
    pub ref_frame_list: [[i8; 8]; 250],
    pub update_ref_idx: [i32; 250],
    pub primary_ref_idx: [i32; 250],
    pub frame_parallel_level: [i32; 250],
    pub is_frame_non_ref: [bool; 250],
    pub is_frame_dropped: [bool; 250],
    pub skip_frame_refresh: [[i32; 8]; 250],
    pub skip_frame_as_ref: [i32; 250],
    pub is_sframe_due: bool,
    pub use_ext_ref_frame_map: [i32; 250],
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct GF_STATE {
    pub arf_gf_boost_lst: i32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct STATS_BUFFER_CTX {
    pub stats_in_start: *mut FIRSTPASS_STATS,
    pub stats_in_end: *mut FIRSTPASS_STATS,
    pub stats_in_buf_end: *mut FIRSTPASS_STATS,
    pub total_stats: *mut FIRSTPASS_STATS,
    pub total_left_stats: *mut FIRSTPASS_STATS,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct TWO_PASS {
    pub section_intra_rating: u32,
    pub frame_stats_arr: [*mut FIRSTPASS_STATS; 49],
    pub frame_stats_next_idx: i32,
    pub stats_buf_ctx: *mut STATS_BUFFER_CTX,
    pub firstpass_info: FIRSTPASS_INFO,
    pub first_pass_done: i32,
    pub bits_left: i64,
    pub modified_error_min: f64,
    pub modified_error_max: f64,
    pub modified_error_left: f64,
    pub kf_group_bits: i64,
    pub kf_group_error_left: f64,
    pub bpm_factor: f64,
    pub rolling_arf_group_target_bits: i32,
    pub rolling_arf_group_actual_bits: i32,
    pub sr_update_lag: i32,
    pub kf_zeromotion_pct: i32,
    pub last_kfgroup_zeromotion_pct: i32,
    pub extend_minq: i32,
    pub extend_maxq: i32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct TWO_PASS_FRAME {
    pub stats_in: *const FIRSTPASS_STATS,
    pub this_frame: *const FIRSTPASS_STATS,
    pub mb_av_energy: f64,
    pub fr_content_type: FRAME_CONTENT_TYPE,
    pub frame_avg_haar_energy: f64,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct FRAME_STATS {
    pub intra_error: i64,
    pub frame_avg_wavelet_energy: i64,
    pub coded_error: i64,
    pub sr_coded_error: i64,
    pub lt_coded_error: i64,
    pub mv_count: i32,
    pub inter_count: i32,
    pub second_ref_count: i32,
    pub neutral_count: f64,
    pub intra_skip_count: i32,
    pub image_data_start_row: i32,
    pub new_mv_count: i32,
    pub sum_in_vectors: i32,
    pub sum_mvr: i32,
    pub sum_mvc: i32,
    pub sum_mvr_abs: i32,
    pub sum_mvc_abs: i32,
    pub sum_mvrs: i64,
    pub sum_mvcs: i64,
    pub intra_factor: f64,
    pub brightness_factor: f64,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct FirstPassData {
    pub mb_stats: *mut FRAME_STATS,
    pub raw_motion_err_list: *mut i32,
}

// ---- av1/encoder/global_motion.h ----

pub const RANSAC_NUM_MOTIONS: i32 = 1;
pub const GM_MAX_REFINEMENT_STEPS: i32 = 5;
pub const MAX_DIRECTIONS: i32 = 2;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct FrameDistPair {
    pub distance: i32,
    pub frame: MV_REFERENCE_FRAME,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct GlobalMotionData {
    pub motion_models: [MotionModel; 1],
    pub segment_map: *mut u8,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct GlobalMotionJobInfo {
    pub thread_id_to_dir: [i8; 64],
    pub early_exit: [i8; 2],
    pub next_frame_to_process: [i8; 2],
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct AV1GlobalMotionSync {
    pub job_info: GlobalMotionJobInfo,
    pub mutex_: *mut pthread_mutex_t,
    pub gm_mt_exit: bool,
}

// ---- av1/encoder/gop_structure.h ----

pub const NORMAL_BOOST: i32 = 100;

// ---- av1/encoder/hash.h ----

#[derive(Copy, Clone)]
#[repr(C)]
pub struct _CRC32C {
    pub table: [[u32; 256]; 8],
}

pub type CRC32C = _CRC32C;

// ---- av1/encoder/hash_motion.h ----

pub const FORCE_INT_MV_DECISION_BLOCK_SIZE: i32 = 8;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct _block_hash {
    pub x: i16,
    pub y: i16,
    pub hash_value2: u32,
}

pub type block_hash = _block_hash;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct _hash_table {
    pub p_lookup_table: *mut *mut Vector,
}

pub type hash_table = _hash_table;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct intrabc_hash_info {
    pub hash_value_buffer: [*mut u32; 2],
    pub intrabc_hash_table: hash_table,
    pub crc_calculator: CRC32C,
    pub crc_initialized: i32,
}

pub type IntraBCHashInfo = intrabc_hash_info;

// ---- av1/encoder/interp_search.h ----

pub const MAX_INTERP_FILTER_STATS: i32 = 128;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct INTERPOLATION_FILTER_STATS {
    pub filters: int_interpfilters,
    pub mv: [int_mv; 2],
    pub ref_frames: [i8; 2],
    pub comp_type: COMPOUND_TYPE,
    pub compound_idx: i32,
    pub rd: i64,
    pub pred_sse: u32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct HandleInterModeArgs {
    pub above_pred_buf: [*mut u8; 3],
    pub above_pred_stride: [i32; 3],
    pub left_pred_buf: [*mut u8; 3],
    pub left_pred_stride: [i32; 3],
    pub single_newmv: *mut [int_mv; 8],
    pub single_newmv_rate: *mut [i32; 8],
    pub single_newmv_valid: *mut [i32; 8],
    pub modelled_rd: *mut [[i64; 8]; 3],
    pub ref_frame_cost: i32,
    pub single_comp_cost: i32,
    pub simple_rd: *mut [[i64; 8]; 3],
    pub skip_motion_mode: i32,
    pub skip_ifs: bool,
    pub inter_intra_mode: *mut INTERINTRA_MODE,
    pub interp_filter_stats: [INTERPOLATION_FILTER_STATS; 128],
    pub start_mv_stack: [FULLPEL_MV; 6],
    pub ref_mv_idx_stack: [u8; 6],
    pub start_mv_cnt: i32,
    pub interp_filter_stats_idx: i32,
    pub wedge_index: i32,
    pub wedge_sign: i32,
    pub diffwtd_index: i32,
    pub cmp_mode: [i32; 29],
    pub best_single_sse_in_refs: [u32; 8],
    pub best_pred_sse: u32,
}

// ---- av1/encoder/intra_mode_search.h ----

#[derive(Copy, Clone)]
#[repr(C)]
pub struct IntraModeSearchState {
    pub best_intra_mode: PREDICTION_MODE,
    pub skip_intra_modes: i32,
    pub directional_mode_skip_mask: [u8; 13],
    pub dir_mode_skip_mask_ready: i32,
    pub rate_uv_intra: i32,
    pub rate_uv_tokenonly: i32,
    pub dist_uvs: i64,
    pub skip_uvs: u8,
    pub mode_uv: UV_PREDICTION_MODE,
    pub pmi_uv: PALETTE_MODE_INFO,
    pub uv_angle_delta: i8,
}

// ---- av1/encoder/intra_mode_search_utils.h ----

pub const BINS: i32 = 32;
pub const FIX_PREC_BITS: i32 = 16;

// ---- av1/encoder/level.h ----

#[derive(Copy, Clone)]
#[repr(C)]
pub struct AV1LevelSpec {
    pub level: AV1_LEVEL,
    pub max_picture_size: i32,
    pub max_h_size: i32,
    pub max_v_size: i32,
    pub max_header_rate: i32,
    pub max_tile_rate: i32,
    pub max_tiles: i32,
    pub max_tile_cols: i32,
    pub max_display_rate: i64,
    pub max_decode_rate: i64,
    pub main_mbps: f64,
    pub high_mbps: f64,
    pub main_cr: f64,
    pub high_cr: f64,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct FrameRecord {
    pub ts_start: i64,
    pub ts_end: i64,
    pub encoded_size_in_bytes: usize,
    pub pic_size: i32,
    pub frame_header_count: i32,
    pub tiles: i32,
    pub show_frame: i32,
    pub show_existing_frame: i32,
}

pub const FRAME_WINDOW_SIZE: i32 = 256;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct FrameWindowBuffer {
    pub buf: [FrameRecord; 256],
    pub num: i32,
    pub start: i32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct AV1LevelStats {
    pub max_bitrate: i32,
    pub max_tile_size: i32,
    pub max_superres_tile_width: i32,
    pub min_cropped_tile_width: i32,
    pub min_cropped_tile_height: i32,
    pub tile_width_is_valid: i32,
    pub min_frame_width: i32,
    pub min_frame_height: i32,
    pub total_compressed_size: f64,
    pub total_time_encoded: f64,
    pub min_cr: f64,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct FRAME_BUFFER {
    pub decoder_ref_count: i32,
    pub player_ref_count: i32,
    pub display_index: i32,
    pub frame_type: FRAME_TYPE,
    pub presentation_time: f64,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct DFG_INTERVAL {
    pub first_bit_arrival_time: f64,
    pub last_bit_arrival_time: f64,
    pub removal_time: f64,
}

pub const DFG_INTERVAL_QUEUE_SIZE: i32 = 64;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct DFG_INTERVAL_QUEUE {
    pub head: i32,
    pub size: i32,
    pub total_interval: f64,
    pub buf: [DFG_INTERVAL; 64],
}

pub const RESOURCE_MODE: u32 = 0;
pub const SCHEDULE_MODE: u32 = 1;

pub type DECODER_MODEL_MODE = u8;

pub const DECODER_MODEL_OK: u32 = 0;
pub const DECODE_BUFFER_AVAILABLE_LATE: u32 = 1;
pub const DECODE_FRAME_BUF_UNAVAILABLE: u32 = 2;
pub const DECODE_EXISTING_FRAME_BUF_EMPTY: u32 = 3;
pub const DISPLAY_FRAME_LATE: u32 = 4;
pub const SMOOTHING_BUFFER_UNDERFLOW: u32 = 5;
pub const SMOOTHING_BUFFER_OVERFLOW: u32 = 6;
pub const DECODER_MODEL_DISABLED: u32 = 7;

pub type DECODER_MODEL_STATUS = u8;

pub const BUFFER_POOL_MAX_SIZE: i32 = 10;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct DECODER_MODEL {
    pub status: DECODER_MODEL_STATUS,
    pub mode: DECODER_MODEL_MODE,
    pub is_low_delay_mode: bool,
    pub level: AV1_LEVEL,
    pub encoder_buffer_delay: i32,
    pub decoder_buffer_delay: i32,
    pub num_ticks_per_picture: i32,
    pub initial_display_delay: i32,
    pub decode_rate: i64,
    pub display_clock_tick: f64,
    pub current_time: f64,
    pub initial_presentation_delay: f64,
    pub bit_rate: f64,
    pub num_frame: i32,
    pub num_decoded_frame: i32,
    pub num_shown_frame: i32,
    pub vbi: [i32; 8],
    pub frame_buffer_pool: [FRAME_BUFFER; 10],
    pub dfg_interval_queue: DFG_INTERVAL_QUEUE,
    pub first_bit_arrival_time: f64,
    pub last_bit_arrival_time: f64,
    pub coded_bits: usize,
    pub removal_time: f64,
    pub presentation_time: f64,
    pub decode_samples: i32,
    pub display_samples: i32,
    pub max_display_rate: f64,
    pub max_decode_rate: f64,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct AV1LevelInfo {
    pub level_stats: AV1LevelStats,
    pub level_spec: AV1LevelSpec,
    pub frame_window_buffer: FrameWindowBuffer,
    pub decoder_models: [DECODER_MODEL; 28],
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct AV1LevelParams {
    pub target_seq_level_idx: [AV1_LEVEL; 32],
    pub keep_level_stats: u32,
    pub level_info: [*mut AV1LevelInfo; 32],
}

// ---- av1/encoder/lookahead.h ----

pub const MAX_LAG_BUFFERS: i32 = 48;
pub const MAX_LAP_BUFFERS: i32 = 48;
pub const MAX_TOTAL_BUFFERS: i32 = MAX_LAG_BUFFERS + MAX_LAP_BUFFERS;
pub const LAP_LAG_IN_FRAMES: i32 = 17;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct lookahead_entry {
    pub img: YV12_BUFFER_CONFIG,
    pub ts_start: i64,
    pub ts_end: i64,
    pub display_idx: i32,
    pub flags: aom_enc_frame_flags_t,
}

pub const MAX_PRE_FRAMES: i32 = 1;
pub const ENCODE_STAGE: u32 = 0;
pub const LAP_STAGE: u32 = 1;
pub const MAX_STAGES: u32 = 2;

pub type COMPRESSOR_STAGE = u8;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct read_ctx {
    pub sz: i32,
    pub read_idx: i32,
    pub pop_sz: i32,
    pub valid: i32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct lookahead_ctx {
    pub max_sz: i32,
    pub write_idx: i32,
    pub read_ctxs: [read_ctx; 2],
    pub buf: *mut lookahead_entry,
    pub push_frame_count: i32,
    pub max_pre_frames: u8,
}

// ---- av1/encoder/mcomp.h ----

pub const MV_COST_ENTROPY: u32 = 0;
pub const MV_COST_L1_LOWRES: u32 = 1;
pub const MV_COST_L1_MIDRES: u32 = 2;
pub const MV_COST_L1_HDRES: u32 = 3;
pub const MV_COST_NONE: u32 = 4;

pub type MV_COST_TYPE = u8;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct MV_COST_PARAMS {
    pub ref_mv: *const MV,
    pub full_ref_mv: FULLPEL_MV,
    pub mv_cost_type: MV_COST_TYPE,
    pub mvjcost: *const i32,
    pub mvcost: [*const i32; 2],
    pub error_per_bit: i32,
    pub sad_per_bit: i32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct MSBuffers {
    pub ref_0: *const buf_2d,
    pub src: *const buf_2d,
    pub second_pred: *const u8,
    pub mask: *const u8,
    pub mask_stride: i32,
    pub inv_mask: i32,
    pub wsrc: *const i32,
    pub obmc_mask: *const i32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct FULLPEL_MOTION_SEARCH_PARAMS {
    pub bsize: BLOCK_SIZE,
    pub vfp: *const aom_variance_fn_ptr_t,
    pub ms_buffers: MSBuffers,
    pub search_method: SEARCH_METHODS,
    pub search_sites: *const search_site_config,
    pub mv_limits: FullMvLimits,
    pub run_mesh_search: i32,
    pub prune_mesh_search: i32,
    pub mesh_search_mv_diff_threshold: i32,
    pub force_mesh_thresh: i32,
    pub mesh_patterns: [*const MESH_PATTERN; 2],
    pub fine_search_interval: i32,
    pub is_intra_mode: i32,
    pub fast_obmc_search: i32,
    pub mv_cost_params: MV_COST_PARAMS,
    pub sdf: aom_sad_fn_t,
    pub sdx4df: aom_sad_multi_d_fn_t,
    pub sdx3df: aom_sad_multi_d_fn_t,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct FULLPEL_MV_STATS {
    pub err_cost: i32,
    pub distortion: u32,
    pub sse: u32,
}

pub type av1_init_search_site_config =
    Option<unsafe extern "C-unwind" fn(*mut search_site_config, i32, i32) -> ()>;

pub const DIAMOND: u32 = 0;
pub const NSTEP: u32 = 1;
pub const NSTEP_8PT: u32 = 2;
pub const CLAMPED_DIAMOND: u32 = 3;
pub const HEX: u32 = 4;
pub const BIGDIA: u32 = 5;
pub const EIGHTH_PEL: u32 = 0;
pub const QUARTER_PEL: u32 = 1;
pub const HALF_PEL: u32 = 2;
pub const FULL_PEL: u32 = 3;

pub type SUBPEL_FORCE_STOP = u8;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct SUBPEL_SEARCH_VAR_PARAMS {
    pub vfp: *const aom_variance_fn_ptr_t,
    pub subpel_search_type: SUBPEL_SEARCH_TYPE,
    pub ms_buffers: MSBuffers,
    pub w: i32,
    pub h: i32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct SUBPEL_MOTION_SEARCH_PARAMS {
    pub allow_hp: i32,
    pub cost_list: *const i32,
    pub forced_stop: SUBPEL_FORCE_STOP,
    pub iters_per_step: i32,
    pub mv_limits: SubpelMvLimits,
    pub mv_cost_params: MV_COST_PARAMS,
    pub var_params: SUBPEL_SEARCH_VAR_PARAMS,
}

// ---- av1/encoder/mcomp_structs.h ----

pub const MAX_MVSEARCH_STEPS: i32 = 11;

pub const MAX_FULL_PEL_VAL: i32 = (1 << MAX_MVSEARCH_STEPS - 1) - 1;

pub const MAX_FIRST_STEP: i32 = 1 << MAX_MVSEARCH_STEPS - 1;

pub const SEARCH_RANGE_8P: i32 = 3;

pub const SEARCH_GRID_STRIDE_8P: i32 = 2 * SEARCH_RANGE_8P + 1;

pub const SEARCH_GRID_CENTER_8P: i32 = SEARCH_RANGE_8P * SEARCH_GRID_STRIDE_8P + SEARCH_RANGE_8P;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct search_neighbors {
    pub coord: FULLPEL_MV,
    pub coord_offset: i32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct search_site {
    pub mv: FULLPEL_MV,
    pub offset: i32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct search_site_config {
    pub site: [[search_site; 17]; 22],
    pub num_search_steps: i32,
    pub searches_per_step: [i32; 22],
    pub radius: [i32; 22],
    pub stride: i32,
}

pub const FAST_DIAMOND: u32 = 6;
pub const FAST_BIGDIA: u32 = 7;
pub const VFAST_DIAMOND: u32 = 8;
pub const NUM_SEARCH_METHODS: u32 = 9;
pub const NUM_DISTINCT_SEARCH_METHODS: u32 = 6;

pub type SEARCH_METHODS = u8;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct warp_search_config {
    pub num_neighbors: i32,
    pub neighbors: [MV; 8],
    pub neighbor_mask: [u8; 8],
}

pub const WARP_SEARCH_DIAMOND: u32 = 0;
pub const WARP_SEARCH_SQUARE: u32 = 1;
pub const WARP_SEARCH_METHODS: u32 = 2;

pub type WARP_SEARCH_METHOD = u8;

// ---- av1/encoder/misc_model_weights.h ----

pub const MV_PREC_FEATURE_SIZE: i32 = 18;
pub const NUM_DNN_LAYERS: i32 = 1;
pub const NUM_DNN_FEATURES: i32 = MV_PREC_FEATURE_SIZE;
pub const MV_PREC_LAYER_SIZE_0: i32 = 32;

// ---- av1/encoder/ml.h ----

#[derive(Copy, Clone)]
#[repr(C)]
pub struct NN_CONFIG {
    pub num_inputs: i32,
    pub num_outputs: i32,
    pub num_hidden_layers: i32,
    pub num_hidden_nodes: [i32; 10],
    pub weights: [*const f32; 11],
    pub bias: [*const f32; 11],
}

// ---- av1/encoder/mode_prune_model_weights.h ----

pub const NUM_HIDDEN_LAYERS_12: i32 = 1;
pub const NUM_FEATURES_12: i32 = 6;
pub const NUM_LAYER_0_UNITS_12: i32 = 24;
pub const NUM_LOGITS_12: i32 = 2;
pub const NUM_HIDDEN_LAYERS_15: i32 = 1;
pub const NUM_FEATURES_15: i32 = 6;
pub const NUM_LAYER_0_UNITS_15: i32 = 24;
pub const NUM_LOGITS_15: i32 = 2;

// ---- av1/encoder/model_rd.h ----

pub const MODELRD_TYPE_INTERP_FILTER: i32 = 1;
pub const MODELRD_TYPE_TX_SEARCH_PRUNE: i32 = 1;
pub const MODELRD_TYPE_MASKED_COMPOUND: i32 = 1;
pub const MODELRD_TYPE_INTERINTRA: i32 = 1;
pub const MODELRD_TYPE_MOTION_MODE_RD: i32 = 1;

pub type model_rd_for_sb_type = Option<
    unsafe extern "C-unwind" fn(
        *const AV1_COMP,
        BLOCK_SIZE,
        *mut MACROBLOCK,
        *mut MACROBLOCKD,
        i32,
        i32,
        *mut i32,
        *mut i64,
        *mut u8,
        *mut i64,
        *mut i32,
        *mut i64,
        *mut i64,
    ) -> (),
>;

pub type model_rd_from_sse_type = Option<
    unsafe extern "C-unwind" fn(
        *const AV1_COMP,
        *const MACROBLOCK,
        BLOCK_SIZE,
        i32,
        i64,
        i32,
        *mut i32,
        *mut i64,
    ) -> (),
>;

pub const MODELRD_LEGACY: u32 = 0;
pub const MODELRD_CURVFIT: u32 = 1;
pub const MODELRD_TYPES: u32 = 2;

// ---- av1/encoder/motion_search_facade.h ----

pub const NUM_JOINT_ME_REFINE_ITER: i32 = 2;
pub const REDUCED_JOINT_ME_REFINE_ITER: i32 = 1;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct inter_mode_info {
    pub drl_cost: i32,
    pub full_search_mv: int_mv,
    pub full_mv_rate: i32,
    pub full_mv_bestsme: i32,
    pub skip: i32,
}

// ---- av1/encoder/mv_prec.h ----

pub const HIGH_PRECISION_MV_QTHRESH: i32 = 128;

// ---- av1/encoder/nonrd_opt.h ----

pub const RTC_INTER_MODES: i32 = 4;
pub const RTC_INTRA_MODES: i32 = 4;
pub const NUM_COMP_INTER_MODES_RT: i32 = 6;
pub const NUM_COMP_INTER_MODES_RT_FULL: i32 = 10;
pub const NUM_INTER_MODES: i32 = 12;
pub const NUM_INTER_MODES_FULL: i32 = 28;
pub const FILTER_SEARCH_SIZE: i32 = 2;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct PRED_BUFFER {
    pub data: *mut u8,
    pub stride: i32,
    pub in_use: i32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct BEST_PICKMODE {
    pub best_pred: *mut PRED_BUFFER,
    pub best_mode: PREDICTION_MODE,
    pub best_tx_size: TX_SIZE,
    pub tx_type: TX_TYPE,
    pub best_ref_frame: MV_REFERENCE_FRAME,
    pub best_second_ref_frame: MV_REFERENCE_FRAME,
    pub best_mode_skip_txfm: u8,
    pub best_mode_initial_skip_flag: u8,
    pub best_pred_filter: int_interpfilters,
    pub best_motion_mode: MOTION_MODE,
    pub wm_params: WarpedMotionParams,
    pub num_proj_ref: i32,
    pub pmi: PALETTE_MODE_INFO,
    pub best_sse: i64,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct REF_MODE {
    pub ref_frame: MV_REFERENCE_FRAME,
    pub pred_mode: PREDICTION_MODE,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct COMP_REF_MODE {
    pub ref_frame: [MV_REFERENCE_FRAME; 2],
    pub pred_mode: PREDICTION_MODE,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct estimate_block_intra_args {
    pub cpi: *mut AV1_COMP,
    pub x: *mut MACROBLOCK,
    pub mode: PREDICTION_MODE,
    pub skippable: i32,
    pub rdc: *mut RD_STATS,
    pub best_sad: u32,
    pub prune_mode_based_on_sad: bool,
    pub prune_palette_sad: bool,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct InterModeSearchStateNonrd {
    pub best_pickmode: BEST_PICKMODE,
    pub this_rdc: RD_STATS,
    pub best_rdc: RD_STATS,
    pub uv_dist: [[i64; 8]; 4],
    pub yv12_mb: [[buf_2d; 3]; 8],
    pub vars: [[u32; 8]; 4],
    pub ref_costs_single: [u32; 8],
    pub frame_mv: [[int_mv; 8]; 25],
    pub frame_mv_best: [[int_mv; 8]; 25],
    pub single_inter_mode_costs: [[i32; 8]; 4],
    pub use_ref_frame_mask: [i32; 8],
    pub mode_checked: [[u8; 8]; 25],
    pub use_scaled_ref_frame: [bool; 8],
}

// ---- av1/encoder/partition_cnn_weights.h ----

pub const CNN_BRANCH_0_OUT_CH: i32 = 20;
pub const CNN_BRANCH_1_OUT_CH: i32 = 4;
pub const CNN_BRANCH_2_OUT_CH: i32 = 20;
pub const CNN_BRANCH_3_OUT_CH: i32 = 20;
pub const CNN_BRANCH_0_OUT_SIZE: i32 = 20;

pub const CNN_BRANCH_1_OUT_SIZE: i32 = 4 * 2 * 2;

pub const CNN_BRANCH_2_OUT_SIZE: i32 = 20 * 4 * 4;

pub const NUM_CNN_LAYERS: i32 = 5;
pub const BRANCH_0_NUM_DNN_LAYERS: i32 = 2;
pub const BRANCH_1_NUM_DNN_LAYERS: i32 = 2;
pub const BRANCH_2_NUM_DNN_LAYERS: i32 = 2;
pub const BRANCH_3_NUM_DNN_LAYERS: i32 = 2;
pub const CNN_LAYER_0_WIDTH: i32 = 5;
pub const CNN_LAYER_0_IN_CH: i32 = 1;
pub const CNN_LAYER_0_OUT_CH: i32 = 20;
pub const CNN_LAYER_0_HORZ_STRIDE: i32 = 4;
pub const CNN_LAYER_0_VERT_STRIDE: i32 = 4;
pub const CNN_LAYER_1_WIDTH: i32 = 2;
pub const CNN_LAYER_1_IN_CH: i32 = 20;
pub const CNN_LAYER_1_OUT_CH: i32 = 20;
pub const CNN_LAYER_1_HORZ_STRIDE: i32 = 2;
pub const CNN_LAYER_1_VERT_STRIDE: i32 = 2;
pub const CNN_LAYER_2_WIDTH: i32 = 2;
pub const CNN_LAYER_2_IN_CH: i32 = 20;
pub const CNN_LAYER_2_OUT_CH: i32 = 20;
pub const CNN_LAYER_2_HORZ_STRIDE: i32 = 2;
pub const CNN_LAYER_2_VERT_STRIDE: i32 = 2;
pub const CNN_LAYER_3_WIDTH: i32 = 2;
pub const CNN_LAYER_3_IN_CH: i32 = 20;
pub const CNN_LAYER_3_OUT_CH: i32 = 4;
pub const CNN_LAYER_3_HORZ_STRIDE: i32 = 2;
pub const CNN_LAYER_3_VERT_STRIDE: i32 = 2;
pub const CNN_LAYER_4_WIDTH: i32 = 2;
pub const CNN_LAYER_4_IN_CH: i32 = 4;
pub const CNN_LAYER_4_OUT_CH: i32 = 20;
pub const CNN_LAYER_4_HORZ_STRIDE: i32 = 2;
pub const CNN_LAYER_4_VERT_STRIDE: i32 = 2;
pub const BRANCH_0_NUM_DNN_FEATURES: i32 = 37;
pub const BRANCH_0_NUM_DNN_LAYER_0_UNITS: i32 = 16;
pub const BRANCH_0_NUM_DNN_LAYER_1_UNITS: i32 = 24;
pub const BRANCH_0_NUM_LOGITS: i32 = 1;
pub const BRANCH_1_NUM_DNN_FEATURES: i32 = 25;
pub const BRANCH_1_NUM_DNN_LAYER_0_UNITS: i32 = 16;
pub const BRANCH_1_NUM_DNN_LAYER_1_UNITS: i32 = 24;
pub const BRANCH_1_NUM_LOGITS: i32 = 1;
pub const BRANCH_2_NUM_DNN_FEATURES: i32 = 25;
pub const BRANCH_2_NUM_DNN_LAYER_0_UNITS: i32 = 16;
pub const BRANCH_2_NUM_DNN_LAYER_1_UNITS: i32 = 24;
pub const BRANCH_2_NUM_LOGITS: i32 = 1;
pub const BRANCH_3_NUM_DNN_FEATURES: i32 = 41;
pub const BRANCH_3_NUM_DNN_LAYER_0_UNITS: i32 = 16;
pub const BRANCH_3_NUM_DNN_LAYER_1_UNITS: i32 = 24;
pub const BRANCH_3_NUM_LOGITS: i32 = 1;
pub const RELU: u32 = 1;

// ---- av1/encoder/partition_model_weights.h ----

pub const FEATURE_SIZE: i32 = 10;
pub const LABEL_SIZE: i32 = 16;
pub const NEW_LABEL_SIZE: i32 = 3;
pub const NUM_NODES: i32 = 32;
pub const NUM_HIDDEN_LAYERS_128: i32 = 1;
pub const NUM_FEATURES_128: i32 = 17;
pub const NUM_LAYER_0_UNITS_128: i32 = 20;
pub const NUM_LOGITS_128: i32 = 1;
pub const NUM_HIDDEN_LAYERS_64: i32 = 1;
pub const NUM_FEATURES_64: i32 = 17;
pub const NUM_LAYER_0_UNITS_64: i32 = 24;
pub const NUM_LOGITS_64: i32 = 1;
pub const NUM_HIDDEN_LAYERS_32: i32 = 1;
pub const NUM_FEATURES_32: i32 = 17;
pub const NUM_LAYER_0_UNITS_32: i32 = 20;
pub const NUM_LOGITS_32: i32 = 1;
pub const NUM_HIDDEN_LAYERS_16: i32 = 1;
pub const NUM_FEATURES_16: i32 = 17;
pub const NUM_LAYER_0_UNITS_16: i32 = 20;
pub const NUM_LOGITS_16: i32 = 1;
pub const NUM_HIDDEN_LAYERS_8: i32 = 1;
pub const NUM_FEATURES_8: i32 = 17;
pub const NUM_LAYER_0_UNITS_8: i32 = 20;
pub const NUM_LOGITS_8: i32 = 1;
pub const NUM_HIDDEN_LAYERS: i32 = 1;
pub const NUM_FEATURES: i32 = 13;
pub const NUM_LAYER_0_UNITS: i32 = 48;
pub const HIDDEN_NODES: i32 = 32;

// ---- av1/encoder/pass2_strategy.h ----

#[derive(Copy, Clone)]
#[repr(C)]
pub struct GF_GROUP_STATS {
    pub gf_group_err: f64,
    pub gf_group_raw_error: f64,
    pub gf_group_skip_pct: f64,
    pub gf_group_inactive_zone_rows: f64,
    pub mv_ratio_accumulator: f64,
    pub decay_accumulator: f64,
    pub zero_motion_accumulator: f64,
    pub loop_decay_rate: f64,
    pub last_loop_decay_rate: f64,
    pub this_frame_mv_in_out: f64,
    pub mv_in_out_accumulator: f64,
    pub abs_mv_in_out_accumulator: f64,
    pub avg_sr_coded_error: f64,
    pub avg_pcnt_second_ref: f64,
    pub avg_new_mv_count: f64,
    pub avg_wavelet_energy: f64,
    pub avg_raw_err_stdev: f64,
    pub non_zero_stdev_count: i32,
}

// ---- av1/encoder/pickcdef.h ----

pub const CDEF_NONE: CDEF_CONTROL = 0;
pub const CDEF_ALL: CDEF_CONTROL = 1;
pub const CDEF_REFERENCE: CDEF_CONTROL = 2;
pub const CDEF_ADAPTIVE: CDEF_CONTROL = 3;

pub type CDEF_CONTROL = u32;

pub const REDUCED_PRI_STRENGTHS_LVL1: i32 = 8;
pub const REDUCED_PRI_STRENGTHS_LVL2: i32 = 5;
pub const REDUCED_SEC_STRENGTHS_LVL3: i32 = 2;
pub const REDUCED_SEC_STRENGTHS_LVL5: i32 = 1;
pub const REDUCED_PRI_STRENGTHS_LVL4: i32 = 2;

pub const REDUCED_TOTAL_STRENGTHS_LVL1: i32 = REDUCED_PRI_STRENGTHS_LVL1 * CDEF_SEC_STRENGTHS;

pub const REDUCED_TOTAL_STRENGTHS_LVL2: i32 = REDUCED_PRI_STRENGTHS_LVL2 * CDEF_SEC_STRENGTHS;

pub const REDUCED_TOTAL_STRENGTHS_LVL3: i32 =
    REDUCED_PRI_STRENGTHS_LVL2 * REDUCED_SEC_STRENGTHS_LVL3;

pub const REDUCED_TOTAL_STRENGTHS_LVL4: i32 =
    REDUCED_PRI_STRENGTHS_LVL4 * REDUCED_SEC_STRENGTHS_LVL3;

pub const REDUCED_TOTAL_STRENGTHS_LVL5: i32 =
    REDUCED_PRI_STRENGTHS_LVL4 * REDUCED_SEC_STRENGTHS_LVL5;

pub const TOTAL_STRENGTHS: i32 = CDEF_PRI_STRENGTHS * CDEF_SEC_STRENGTHS;

pub type copy_fn_t =
    Option<unsafe extern "C-unwind" fn(*mut u16, i32, *const u8, i32, i32, i32, i32, i32) -> ()>;

pub type compute_cdef_dist_t = Option<
    unsafe extern "C-unwind" fn(
        *mut core::ffi::c_void,
        i32,
        *mut u16,
        *mut cdef_list,
        i32,
        BLOCK_SIZE,
        i32,
        i32,
        i32,
    ) -> u64,
>;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct CdefSearchCtx {
    pub ref_0: *const YV12_BUFFER_CONFIG,
    pub mi_params: *mut CommonModeInfoParams,
    pub plane: [macroblockd_plane; 3],
    pub copy_fn: copy_fn_t,
    pub compute_cdef_dist_fn: compute_cdef_dist_t,
    pub total_strengths: i32,
    pub coeff_shift: i32,
    pub damping: i32,
    pub pick_method: i32,
    pub num_planes: i32,
    pub mi_wide_l2: [i32; 3],
    pub mi_high_l2: [i32; 3],
    pub xdec: [i32; 3],
    pub ydec: [i32; 3],
    pub bsize: [i32; 3],
    pub nvfb: i32,
    pub nhfb: i32,
    pub mse: [*mut [u64; 64]; 2],
    pub sb_index: *mut i32,
    pub sb_count: i32,
    pub use_highbitdepth: bool,
}

// ---- av1/encoder/ratectrl.h ----

pub const BPER_MB_NORMBITS: i32 = 9;
pub const STATIC_KF_GROUP_THRESH: i32 = 99;
pub const STATIC_KF_GROUP_FLOAT_THRESH: f64 = 0.99f64;
pub const MAX_STATIC_GF_GROUP_LENGTH: i32 = 250;
pub const MIN_GF_INTERVAL: i32 = 4;
pub const MAX_GF_INTERVAL: i32 = 32;
pub const FIXED_GF_INTERVAL: i32 = 16;
pub const MAX_GF_LENGTH_LAP: i32 = 16;
pub const FIXED_GF_INTERVAL_RT: i32 = 80;
pub const MAX_NUM_GF_INTERVALS: i32 = 15;
pub const MAX_ARF_LAYERS: i32 = 6;
pub const DEFAULT_KF_BOOST_RT: i32 = 2300;
pub const DEFAULT_GF_BOOST_RT: i32 = 2000;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct size_params_type {
    pub resize_width: i32,
    pub resize_height: i32,
    pub superres_denom: u8,
}

pub const INTER_NORMAL: u32 = 0;
pub const GF_ARF_LOW: u32 = 1;
pub const GF_ARF_STD: u32 = 2;
pub const KF_STD: u32 = 3;
pub const RATE_FACTOR_LEVELS: u32 = 4;

pub type RATE_FACTOR_LEVEL = u8;

pub const KF_UPDATE: u32 = 0;
pub const LF_UPDATE: u32 = 1;
pub const GF_UPDATE: u32 = 2;
pub const ARF_UPDATE: u32 = 3;
pub const OVERLAY_UPDATE: u32 = 4;
pub const INTNL_OVERLAY_UPDATE: u32 = 5;
pub const INTNL_ARF_UPDATE: u32 = 6;
pub const FRAME_UPDATE_TYPES: u32 = 7;

pub type FRAME_UPDATE_TYPE = u8;

pub const REFBUF_RESET: u32 = 0;
pub const REFBUF_UPDATE: u32 = 1;
pub const REFBUF_STATES: u32 = 2;

pub type REFBUF_STATE = u8;

pub const NO_RESIZE: RESIZE_ACTION = 0;
pub const DOWN_THREEFOUR: RESIZE_ACTION = 1;
pub const DOWN_ONEHALF: RESIZE_ACTION = 2;
pub const UP_THREEFOUR: RESIZE_ACTION = -1;
pub const UP_ORIG: RESIZE_ACTION = -2;

pub type RESIZE_ACTION = i32;

pub const ORIG: RESIZE_STATE = 0;
pub const THREE_QUARTER: RESIZE_STATE = 1;
pub const ONE_HALF: RESIZE_STATE = 2;

pub type RESIZE_STATE = u32;

pub type region_types = u32;

pub const STABLE_REGION: region_types = 0;
pub const HIGH_VAR_REGION: region_types = 1;
pub const SCENECUT_REGION: region_types = 2;
pub const BLENDING_REGION: region_types = 3;

pub type REGION_TYPES = region_types;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct regions {
    pub start: i32,
    pub last: i32,
    pub avg_noise_var: f64,
    pub avg_cor_coeff: f64,
    pub avg_sr_fr_ratio: f64,
    pub avg_intra_err: f64,
    pub avg_coded_err: f64,
    pub type_0: REGION_TYPES,
}

pub type REGIONS = regions;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct RATE_CONTROL {
    pub base_frame_target: i32,
    pub this_frame_target: i32,
    pub projected_frame_size: i32,
    pub coefficient_size: i32,
    pub sb64_target_rate: i32,
    pub frames_since_golden: i32,
    pub frames_till_gf_update_due: i32,
    pub intervals_till_gf_calculate_due: i32,
    pub min_gf_interval: i32,
    pub max_gf_interval: i32,
    pub static_scene_max_gf_interval: i32,
    pub frames_to_key: i32,
    pub frames_since_key: i32,
    pub frames_to_fwd_kf: i32,
    pub is_src_frame_alt_ref: i32,
    pub sframe_due: i32,
    pub high_source_sad: i32,
    pub high_source_sad_lag: [i32; 32],
    pub high_motion_content_screen_rtc: i32,
    pub avg_source_sad: u64,
    pub prev_avg_source_sad: u64,
    pub frame_source_sad: u64,
    pub frame_source_sad_lag: [u64; 32],
    pub last_frame_low_source_sad: u32,
    pub frame_spatial_variance: u64,
    pub static_since_last_scene_change: i32,
    pub last_encoded_size_keyframe: i32,
    pub last_target_size_keyframe: i32,
    pub frames_since_scene_change: i32,
    pub perc_spatial_flat_blocks: i32,
    pub num_col_blscroll_last_tl0: i32,
    pub num_row_blscroll_last_tl0: i32,
    pub avg_frame_bandwidth: i32,
    pub min_frame_bandwidth: i32,
    pub max_frame_bandwidth: i32,
    pub prev_avg_frame_bandwidth: i32,
    pub ni_av_qi: i32,
    pub ni_tot_qi: i32,
    pub decimation_factor: i32,
    pub decimation_count: i32,
    pub prev_frame_is_dropped: i32,
    pub drop_count_consec: i32,
    pub max_consec_drop: i32,
    pub force_max_q: i32,
    pub postencode_drop: i32,
    pub frame_number_encoded: u32,
    pub worst_quality: i32,
    pub best_quality: i32,
    pub rc_1_frame: i32,
    pub rc_2_frame: i32,
    pub q_1_frame: i32,
    pub q_2_frame: i32,
    pub active_worst_quality: i32,
    pub avg_frame_low_motion: i32,
    pub cnt_zeromv: i32,
    pub percent_blocks_with_motion: i32,
    pub percent_blocks_inactive: i32,
    pub max_block_source_sad: u64,
    pub resize_state: RESIZE_STATE,
    pub resize_avg_qp: i32,
    pub resize_buffer_underflow: i32,
    pub resize_count: i32,
    pub rtc_external_ratectrl: i32,
    pub frame_level_fast_extra_bits: i32,
    pub frame_level_rate_correction_factors: [f64; 4],
    pub frame_num_last_gf_refresh: i32,
    pub prev_coded_width: i32,
    pub prev_coded_height: i32,
    pub bit_est_ratio: i32,
    pub use_external_qp_one_pass: i32,
}

pub type float_t = f32;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct PRIMARY_RATE_CONTROL {
    pub gf_group_bits: i64,
    pub kf_boost: i32,
    pub gfu_boost: i32,
    pub gfu_boost_average: i32,
    pub gf_intervals: [i32; 15],
    pub cur_gf_index: i32,
    pub num_regions: i32,
    pub regions: [REGIONS; 150],
    pub regions_offset: i32,
    pub frames_till_regions_update: i32,
    pub baseline_gf_interval: i32,
    pub constrained_gf_group: i32,
    pub this_key_frame_forced: i32,
    pub next_key_frame_forced: i32,
    pub starting_buffer_level: i64,
    pub optimal_buffer_level: i64,
    pub maximum_buffer_size: i64,
    pub arf_q: i32,
    pub arf_boost_factor: float_t,
    pub base_layer_qp: i32,
    pub num_stats_used_for_kf_boost: i32,
    pub num_stats_used_for_gfu_boost: i32,
    pub num_stats_required_for_gfu_boost: i32,
    pub enable_scenecut_detection: i32,
    pub use_arf_in_this_kf_group: i32,
    pub ni_frames: i32,
    pub tot_q: f64,
    pub last_kf_qindex: i32,
    pub avg_frame_qindex: [i32; 4],
    pub active_best_quality: [i32; 7],
    pub last_boosted_qindex: i32,
    pub avg_q: f64,
    pub last_q: [i32; 4],
    pub rate_correction_factors: [f64; 4],
    pub total_actual_bits: i64,
    pub total_target_bits: i64,
    pub buffer_level: i64,
    pub rate_error_estimate: i32,
    pub vbr_bits_off_target: i64,
    pub vbr_bits_off_target_fast: i64,
    pub bits_off_target: i64,
    pub rolling_target_bits: i32,
    pub rolling_actual_bits: i32,
    pub q_history: [i32; 1000],
}

// ---- av1/encoder/rd.h ----

pub const RDDIV_BITS: i32 = 7;
pub const MV_COST_WEIGHT: i32 = 108;
pub const MV_COST_WEIGHT_SUB: i32 = 120;
pub const RD_THRESH_FAC_FRAC_BITS: i32 = 5;

pub const RD_THRESH_FAC_FRAC_VAL: i32 = 1 << 5;

pub const RD_THRESH_MAX_FACT: i32 = (1 << 5) << 1;

pub const RD_THRESH_LOG_DEC_FACTOR: i32 = 4;
pub const SWITCHABLE_INTERP_RATE_FACTOR: i32 = 1;

pub const RESOLUTION_288P: i32 = 352 * 288;

pub const RESOLUTION_360P: i32 = 640 * 360;

pub const RESOLUTION_480P: i32 = 640 * 480;

pub const RESOLUTION_720P: i32 = 1280 * 720;

pub const RESOLUTION_1080P: i32 = 1920 * 1080;

pub const RESOLUTION_1440P: i32 = 2560 * 1440;

pub const RTC_REFS: i32 = 4;
pub const DEFAULT_EVAL: u32 = 0;
pub const MODE_EVAL: u32 = 1;
pub const WINNER_MODE_EVAL: u32 = 2;
pub const MODE_EVAL_TYPES: u32 = 3;

pub type MODE_EVAL_TYPE = u8;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct RD_OPT {
    pub thresh_mult: [i32; 169],
    pub threshes: [[[i32; 169]; 22]; 8],
    pub RDMULT: i32,
    pub r0: f64,
}

// ---- av1/encoder/rdopt.h ----

pub const COMP_TYPE_RD_THRESH_SCALE: i32 = 11;
pub const COMP_TYPE_RD_THRESH_SHIFT: i32 = 4;
pub const MAX_WINNER_MOTION_MODES: i32 = 10;

// ---- av1/encoder/rdopt_utils.h ----

pub const MAX_REF_MV_SEARCH: i32 = 3;
pub const INTER_INTRA_RD_THRESH_SCALE: i32 = 9;
pub const INTER_INTRA_RD_THRESH_SHIFT: i32 = 4;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct MODE_DEFINITION {
    pub mode: PREDICTION_MODE,
    pub ref_frame: [MV_REFERENCE_FRAME; 2],
}

pub const TX_TYPE_PRUNE_3: u32 = 3;
pub const TX_TYPE_PRUNE_0: u32 = 0;
pub const TX_TYPE_PRUNE_4: u32 = 4;
pub const TX_TYPE_PRUNE_5: u32 = 5;
pub const TX_TYPE_PRUNE_2: u32 = 2;

// ---- av1/encoder/speed_features.h ----

pub const MAX_MESH_STEP: i32 = 4;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct MESH_PATTERN {
    pub range: i32,
    pub interval: i32,
}

pub const GM_FULL_SEARCH: u32 = 0;
pub const GM_REDUCED_REF_SEARCH_SKIP_L2_L3: u32 = 1;
pub const GM_REDUCED_REF_SEARCH_SKIP_L2_L3_ARF2: u32 = 2;
pub const GM_SEARCH_CLOSEST_REFS_ONLY: u32 = 3;
pub const GM_DISABLE_SEARCH: u32 = 4;

pub type GM_SEARCH_TYPE = u8;

pub const DIST_WTD_COMP_ENABLED: u32 = 0;
pub const DIST_WTD_COMP_SKIP_MV_SEARCH: u32 = 1;
pub const DIST_WTD_COMP_DISABLED: u32 = 2;

pub type DIST_WTD_COMP_FLAG = u8;

pub const INTRA_ALL: u32 = 8191;
pub const INTER_ALL: u32 = 33546240;
pub const DISALLOW_RECODE: u32 = 0;
pub const ALLOW_RECODE_KFARFGF: u32 = 1;
pub const ALLOW_RECODE: u32 = 2;

pub type RECODE_LOOP_TYPE = u8;

pub const SUBPEL_TREE: u32 = 0;
pub const SUBPEL_TREE_PRUNED: u32 = 1;
pub const SUBPEL_TREE_PRUNED_MORE: u32 = 2;
pub const SUBPEL_SEARCH_METHODS: u32 = 3;

pub type SUBPEL_SEARCH_METHOD = u8;

pub const LPF_PICK_FROM_FULL_IMAGE: u32 = 0;
pub const LPF_PICK_FROM_FULL_IMAGE_NON_DUAL: u32 = 1;
pub const LPF_PICK_FROM_SUBIMAGE: u32 = 2;
pub const LPF_PICK_FROM_Q: u32 = 3;
pub const LPF_PICK_MINIMAL_LPF: u32 = 4;

pub type LPF_PICK_METHOD = u8;

pub const CDEF_FULL_SEARCH: CDEF_PICK_METHOD = 0;
pub const CDEF_FAST_SEARCH_LVL1: CDEF_PICK_METHOD = 1;
pub const CDEF_FAST_SEARCH_LVL2: CDEF_PICK_METHOD = 2;
pub const CDEF_FAST_SEARCH_LVL3: CDEF_PICK_METHOD = 3;
pub const CDEF_FAST_SEARCH_LVL4: CDEF_PICK_METHOD = 4;
pub const CDEF_FAST_SEARCH_LVL5: CDEF_PICK_METHOD = 5;
pub const CDEF_PICK_FROM_Q: CDEF_PICK_METHOD = 6;
pub const CDEF_PICK_METHODS: CDEF_PICK_METHOD = 7;

pub type CDEF_PICK_METHOD = u32;

pub const FLAG_EARLY_TERMINATE: u32 = 1;
pub const FLAG_SKIP_COMP_BESTINTRA: u32 = 2;
pub const FLAG_SKIP_INTRA_BESTINTER: u32 = 8;
pub const FLAG_SKIP_INTRA_DIRMISMATCH: u32 = 16;
pub const FLAG_SKIP_INTRA_LOWVAR: u32 = 32;
pub const TX_TYPE_PRUNE_1: u32 = 1;

pub type TX_TYPE_PRUNE_MODE = u8;

pub const NO_DETECTION: u32 = 0;
pub const FAST_DETECTION_MAXQ: u32 = 1;

pub type OVERSHOOT_DETECTION_CBR = u8;

pub const MULTI_WINNER_MODE_OFF: u32 = 0;
pub const MULTI_WINNER_MODE_FAST: u32 = 1;
pub const MULTI_WINNER_MODE_DEFAULT: u32 = 2;
pub const MULTI_WINNER_MODE_LEVELS: u32 = 3;

pub type MULTI_WINNER_MODE_TYPE = u8;

pub const PRUNE_NEARMV_OFF: u32 = 0;
pub const PRUNE_NEARMV_LEVEL1: u32 = 1;
pub const PRUNE_NEARMV_LEVEL2: u32 = 2;
pub const PRUNE_NEARMV_LEVEL3: u32 = 3;
pub const PRUNE_NEARMV_MAX: u32 = 3;

pub type PRUNE_NEARMV_LEVEL = u8;

pub const TX_SEARCH_DEFAULT: u32 = 0;
pub const TX_SEARCH_MOTION_MODE: u32 = 1;
pub const TX_SEARCH_COMP_TYPE_MODE: u32 = 2;
pub const TX_SEARCH_CASES: u32 = 3;

pub type TX_SEARCH_CASE = u8;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct TX_TYPE_SEARCH {
    pub prune_2d_txfm_mode: TX_TYPE_PRUNE_MODE,
    pub fast_intra_tx_type_search: i32,
    pub fast_inter_tx_type_prob_thresh: i32,
    pub use_reduced_intra_txset: i32,
    pub use_skip_flag_prediction: i32,
    pub ml_tx_split_thresh: i32,
    pub skip_tx_search: i32,
    pub prune_tx_type_using_stats: i32,
    pub prune_tx_type_est_rd: i32,
    pub winner_mode_tx_type_pruning: i32,
}

pub const SEARCH_PARTITION: u32 = 0;
pub const FIXED_PARTITION: u32 = 1;
pub const VAR_BASED_PARTITION: u32 = 2;

pub type PARTITION_SEARCH_TYPE = u8;

pub const NOT_IN_USE: u32 = 0;
pub const DIRECT_PRED: u32 = 1;
pub const RELAXED_PRED: u32 = 2;
pub const ADAPT_PRED: u32 = 3;

pub type MAX_PART_PRED_MODE = u8;

pub const LAST_MV_DATA: u32 = 0;
pub const CURRENT_Q: u32 = 1;
pub const QTR_ONLY: u32 = 2;

pub type MV_PREC_LOGIC = u8;

pub const SUPERRES_AUTO_ALL: u32 = 0;
pub const SUPERRES_AUTO_DUAL: u32 = 1;
pub const SUPERRES_AUTO_SOLO: u32 = 2;

pub type SUPERRES_AUTO_SEARCH_TYPE = u8;

pub const INTERNAL_COST_UPD_OFF: INTERNAL_COST_UPDATE_TYPE = 0;
pub const INTERNAL_COST_UPD_TILE: INTERNAL_COST_UPDATE_TYPE = 1;
pub const INTERNAL_COST_UPD_SBROW_SET: INTERNAL_COST_UPDATE_TYPE = 2;
pub const INTERNAL_COST_UPD_SBROW: INTERNAL_COST_UPDATE_TYPE = 3;
pub const INTERNAL_COST_UPD_SB: INTERNAL_COST_UPDATE_TYPE = 4;

pub type INTERNAL_COST_UPDATE_TYPE = u32;

pub const NO_PRUNING: i32 = -1;
pub const SIMPLE_AGG_LVL0: i32 = 0;
pub const SIMPLE_AGG_LVL1: i32 = 1;
pub const SIMPLE_AGG_LVL2: i32 = 2;
pub const SIMPLE_AGG_LVL3: i32 = 3;
pub const SIMPLE_AGG_LVL4: i32 = 4;
pub const SIMPLE_AGG_LVL5: i32 = 5;
pub const QIDX_BASED_AGG_LVL1: i32 = 6;
pub const TOTAL_SIMPLE_AGG_LVLS: i32 = 6;
pub const TOTAL_QINDEX_BASED_AGG_LVLS: i32 = 1;
pub const TOTAL_AGG_LVLS: i32 = 7;
pub const PRUNE_MESH_SEARCH_DISABLED: PRUNE_MESH_SEARCH_LEVEL = 0;
pub const PRUNE_MESH_SEARCH_LVL_1: PRUNE_MESH_SEARCH_LEVEL = 1;
pub const PRUNE_MESH_SEARCH_LVL_2: PRUNE_MESH_SEARCH_LEVEL = 2;

pub type PRUNE_MESH_SEARCH_LEVEL = u32;

pub const EARLY_TERM_DISABLED: INTER_SEARCH_EARLY_TERM_IDX = 0;
pub const EARLY_TERM_IDX_1: INTER_SEARCH_EARLY_TERM_IDX = 1;
pub const EARLY_TERM_IDX_2: INTER_SEARCH_EARLY_TERM_IDX = 2;
pub const EARLY_TERM_IDX_3: INTER_SEARCH_EARLY_TERM_IDX = 3;
pub const EARLY_TERM_IDX_4: INTER_SEARCH_EARLY_TERM_IDX = 4;
pub const EARLY_TERM_INDICES: INTER_SEARCH_EARLY_TERM_IDX = 5;

pub type INTER_SEARCH_EARLY_TERM_IDX = u32;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct HIGH_LEVEL_SPEED_FEATURES {
    pub frame_parameter_update: i32,
    pub recode_loop: RECODE_LOOP_TYPE,
    pub recode_tolerance: i32,
    pub high_precision_mv_usage: MV_PREC_LOGIC,
    pub static_segmentation: i32,
    pub superres_auto_search_type: SUPERRES_AUTO_SEARCH_TYPE,
    pub disable_extra_sc_testing: i32,
    pub second_alt_ref_filtering: i32,
    pub adjust_num_frames_for_arf_filtering: i32,
    pub accurate_bit_estimate: i32,
    pub weight_calc_level_in_tf: i32,
    pub allow_sub_blk_me_in_tf: i32,
    pub ref_frame_mvs_lvl: i32,
    pub screen_detection_mode2_fast_detection: i32,
    pub weighted_chroma_distortion: i32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct FIRST_PASS_SPEED_FEATURES {
    pub reduce_mv_step_param: i32,
    pub skip_motion_search_threshold: i32,
    pub disable_recon: i32,
    pub skip_zeromv_motion_search: i32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct TPL_SPEED_FEATURES {
    pub gop_length_decision_method: i32,
    pub prune_intra_modes: i32,
    pub reduce_first_step_size: i32,
    pub skip_alike_starting_mv: i32,
    pub subpel_force_stop: SUBPEL_FORCE_STOP,
    pub search_method: SEARCH_METHODS,
    pub prune_starting_mv: i32,
    pub prune_ref_frames_in_tpl: i32,
    pub allow_compound_pred: i32,
    pub use_y_only_rate_distortion: i32,
    pub use_sad_for_mode_decision: i32,
    pub reduce_num_frames: i32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct GLOBAL_MOTION_SPEED_FEATURES {
    pub gm_search_type: GM_SEARCH_TYPE,
    pub prune_ref_frame_for_gm_search: i32,
    pub prune_zero_mv_with_sse: i32,
    pub disable_gm_search_based_on_stats: i32,
    pub downsample_level: i32,
    pub num_refinement_steps: i32,
    pub gm_erroradv_tr_level: i32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct PARTITION_SPEED_FEATURES {
    pub partition_search_type: PARTITION_SEARCH_TYPE,
    pub fixed_partition_size: BLOCK_SIZE,
    pub prune_ext_partition_types_search_level: i32,
    pub prune_part4_search: i32,
    pub ml_prune_partition: i32,
    pub ml_early_term_after_part_split_level: i32,
    pub less_rectangular_check_level: i32,
    pub use_square_partition_only_threshold: BLOCK_SIZE,
    pub auto_max_partition_based_on_simple_motion: MAX_PART_PRED_MODE,
    pub default_min_partition_size: BLOCK_SIZE,
    pub default_max_partition_size: BLOCK_SIZE,
    pub adjust_var_based_rd_partitioning: i32,
    pub partition_search_breakout_dist_thr: i64,
    pub partition_search_breakout_rate_thr: i32,
    pub ml_partition_search_breakout_thresh: [f32; 5],
    pub ml_partition_search_breakout_model_index: i32,
    pub ml_4_partition_search_level_index: i32,
    pub simple_motion_search_prune_agg: i32,
    pub simple_motion_search_prune_rect: i32,
    pub simple_motion_search_split: i32,
    pub simple_motion_search_early_term_none: i32,
    pub simple_motion_search_reduce_search_steps: i32,
    pub max_intra_bsize: BLOCK_SIZE,
    pub intra_cnn_based_part_prune_level: i32,
    pub ext_partition_eval_thresh: BLOCK_SIZE,
    pub ext_part_eval_based_on_cur_best: i32,
    pub rect_partition_eval_thresh: i32,
    pub prune_ext_part_using_split_info: i32,
    pub prune_rectangular_split_based_on_qidx: i32,
    pub prune_rect_part_using_4x4_var_deviation: bool,
    pub prune_rect_part_using_none_pred_mode: bool,
    pub early_term_after_none_split: i32,
    pub ml_predict_breakout_level: i32,
    pub prune_sub_8x8_partition_level: i32,
    pub simple_motion_search_rect_split: i32,
    pub reuse_prev_rd_results_for_part_ab: i32,
    pub reuse_best_prediction_for_part_ab: i32,
    pub use_best_rd_for_pruning: i32,
    pub skip_non_sq_part_based_on_none: i32,
    pub disable_8x8_part_based_on_qidx: i32,
    pub prune_h_or_v_4part_using_sms_info: bool,
    pub split_partition_penalty_level: i32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct MV_SPEED_FEATURES {
    pub search_method: SEARCH_METHODS,
    pub use_bsize_dependent_search_method: i32,
    pub auto_mv_step_size: i32,
    pub subpel_search_method: SUBPEL_SEARCH_METHOD,
    pub subpel_iters_per_step: i32,
    pub subpel_force_stop: SUBPEL_FORCE_STOP,
    pub simple_motion_subpel_force_stop: SUBPEL_FORCE_STOP,
    pub use_accurate_subpel_search: SUBPEL_SEARCH_TYPE,
    pub exhaustive_searches_thresh: i32,
    pub mesh_patterns: [MESH_PATTERN; 4],
    pub intrabc_mesh_patterns: [MESH_PATTERN; 4],
    pub reduce_search_range: i32,
    pub prune_mesh_search: PRUNE_MESH_SEARCH_LEVEL,
    pub use_fullpel_costlist: i32,
    pub obmc_full_pixel_search_level: i32,
    pub full_pixel_search_level: i32,
    pub use_intrabc: i32,
    pub prune_intrabc_candidate_block_hash_search: i32,
    pub intrabc_search_level: i32,
    pub hash_max_8x8_intrabc_blocks: i32,
    pub use_downsampled_sad: i32,
    pub disable_extensive_joint_motion_search: i32,
    pub disable_second_mv: i32,
    pub skip_fullpel_search_using_startmv_refmv: i32,
    pub warp_search_method: WARP_SEARCH_METHOD,
    pub warp_search_iters: i32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct INTER_MODE_SPEED_FEATURES {
    pub inter_mode_rd_model_estimation: i32,
    pub txfm_rd_gate_level: [i32; 3],
    pub reduce_inter_modes: i32,
    pub adaptive_rd_thresh: i32,
    pub prune_inter_modes_if_skippable: i32,
    pub selective_ref_frame: i32,
    pub prune_ref_frame_for_rect_partitions: i32,
    pub alt_ref_search_fp: i32,
    pub prune_single_ref: i32,
    pub prune_comp_ref_frames: i32,
    pub skip_newmv_in_drl: i32,
    pub skip_repeated_ref_mv: i32,
    pub perform_best_rd_based_gating_for_chroma: i32,
    pub reuse_inter_intra_mode: i32,
    pub prune_comp_type_by_model_rd: i32,
    pub prune_comp_type_by_comp_avg: i32,
    pub prune_comp_search_by_single_result: i32,
    pub prune_mode_search_simple_translation: i32,
    pub prune_compound_using_single_ref: i32,
    pub prune_ext_comp_using_neighbors: i32,
    pub skip_ext_comp_nearmv_mode: i32,
    pub prune_comp_using_best_single_mode_ref: i32,
    pub prune_nearest_near_mv_using_refmv_weight: i32,
    pub prune_ref_mv_idx_search: i32,
    pub disable_onesided_comp: i32,
    pub prune_obmc_prob_thresh: i32,
    pub prune_warped_prob_thresh: i32,
    pub disable_interintra_wedge_var_thresh: u32,
    pub disable_interinter_wedge_var_thresh: u32,
    pub fast_interintra_wedge_search: i32,
    pub fast_wedge_sign_estimate: i32,
    pub disable_interinter_wedge_newmv_search: i32,
    pub use_dist_wtd_comp_flag: DIST_WTD_COMP_FLAG,
    pub mv_cost_upd_level: INTERNAL_COST_UPDATE_TYPE,
    pub coeff_cost_upd_level: INTERNAL_COST_UPDATE_TYPE,
    pub mode_cost_upd_level: INTERNAL_COST_UPDATE_TYPE,
    pub prune_inter_modes_based_on_tpl: i32,
    pub prune_nearmv_using_neighbors: PRUNE_NEARMV_LEVEL,
    pub model_based_post_interp_filter_breakout: i32,
    pub reuse_compound_type_decision: i32,
    pub disable_masked_comp: i32,
    pub enable_fast_compound_mode_search: i32,
    pub reuse_mask_search_results: i32,
    pub enable_fast_wedge_mask_search: i32,
    pub inter_mode_txfm_breakout: i32,
    pub limit_inter_mode_cands: i32,
    pub limit_txfm_eval_per_mode: i32,
    pub extra_prune_warped: i32,
    pub skip_arf_compound: i32,
    pub bias_warp_mode_rd_scale_pct: f32,
    pub bias_obmc_mode_rd_scale_pct: f32,
    pub bias_gm_mode_rd_scale_pct: f32,
    pub skip_cmp_using_top_cmp_avg_est_rd_lvl: i32,
    pub skip_interinter_wedge_search_based_on_mse: i32,
    pub enable_comp_wedge_search_using_model_rd: i32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct INTERP_FILTER_SPEED_FEATURES {
    pub use_fast_interpolation_filter_search: i32,
    pub disable_dual_filter: i32,
    pub use_interp_filter: i32,
    pub skip_sharp_interp_filter_search: i32,
    pub cb_pred_filter_search: i32,
    pub adaptive_interp_filter_search: i32,
    pub skip_interp_filter_search: i32,
    pub use_more_sharp_interp: i32,
    pub skip_model_rd_uv: i32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct INTRA_MODE_SPEED_FEATURES {
    pub intra_y_mode_mask: [i32; 5],
    pub intra_uv_mode_mask: [i32; 5],
    pub skip_intra_in_interframe: i32,
    pub intra_pruning_with_hog: i32,
    pub chroma_intra_pruning_with_hog: i32,
    pub disable_smooth_intra: i32,
    pub prune_smooth_intra_mode_for_chroma: bool,
    pub prune_filter_intra_level: i32,
    pub prune_palette_search_level: i32,
    pub prune_luma_palette_size_search_level: i32,
    pub prune_chroma_modes_using_luma_winner: i32,
    pub dv_cost_upd_level: INTERNAL_COST_UPDATE_TYPE,
    pub cfl_search_range: i32,
    pub top_intra_model_count_allowed: i32,
    pub adapt_top_model_rd_count_using_neighbors: i32,
    pub prune_luma_odd_delta_angles_in_intra: i32,
    pub early_term_chroma_palette_size_search: i32,
    pub skip_filter_intra_in_inter_frames: i32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct TX_SPEED_FEATURES {
    pub inter_tx_size_search_init_depth_sqr: i32,
    pub inter_tx_size_search_init_depth_rect: i32,
    pub intra_tx_size_search_init_depth_sqr: i32,
    pub intra_tx_size_search_init_depth_rect: i32,
    pub tx_size_search_lgr_block: i32,
    pub tx_type_search: TX_TYPE_SEARCH,
    pub txb_split_cap: i32,
    pub adaptive_txb_search_level: i32,
    pub model_based_prune_tx_search_level: i32,
    pub refine_fast_tx_search_results: i32,
    pub prune_tx_size_level: i32,
    pub prune_intra_tx_depths_using_nn: bool,
    pub use_rd_based_breakout_for_intra_tx_search: bool,
    pub prune_inter_tx_split_rd_eval_lvl: i32,
    pub use_chroma_trellis_rd_mult: i32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct RD_CALC_SPEED_FEATURES {
    pub simple_model_rd_from_var: i32,
    pub tx_domain_dist_level: i32,
    pub tx_domain_dist_thres_level: i32,
    pub optimize_coefficients: TRELLIS_OPT_TYPE,
    pub use_mb_rd_hash: i32,
    pub perform_coeff_opt: i32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct WINNER_MODE_SPEED_FEATURES {
    pub enable_winner_mode_for_coeff_opt: i32,
    pub enable_winner_mode_for_tx_size_srch: i32,
    pub tx_size_search_level: i32,
    pub enable_winner_mode_for_use_tx_domain_dist: i32,
    pub multi_winner_mode_type: MULTI_WINNER_MODE_TYPE,
    pub motion_mode_for_winner_cand: i32,
    pub dc_blk_pred_level: i32,
    pub winner_mode_ifs: i32,
    pub prune_winner_mode_eval_level: i32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct LOOP_FILTER_SPEED_FEATURES {
    pub lpf_pick: LPF_PICK_METHOD,
    pub use_coarse_filter_level_search: i32,
    pub adaptive_luma_loop_filter_skip: i32,
    pub skip_loop_filter_using_filt_error: i32,
    pub cdef_pick_method: CDEF_PICK_METHOD,
    pub zero_low_cdef_strengths: bool,
    pub adaptive_cdef_mode: i32,
    pub dual_sgr_penalty_level: i32,
    pub switchable_lr_with_bias_level: i32,
    pub enable_sgr_ep_pruning: i32,
    pub disable_loop_restoration_chroma: i32,
    pub disable_loop_restoration_luma: i32,
    pub min_lr_unit_size: i32,
    pub max_lr_unit_size: i32,
    pub prune_wiener_based_on_src_var: i32,
    pub prune_sgr_based_on_wiener: i32,
    pub reduce_wiener_window_size: i32,
    pub disable_wiener_filter: bool,
    pub disable_sgr_filter: bool,
    pub disable_wiener_coeff_refine_search: bool,
    pub use_downsampled_wiener_stats: i32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct REAL_TIME_SPEED_FEATURES {
    pub check_intra_pred_nonrd: i32,
    pub skip_intra_pred: i32,
    pub estimate_motion_for_var_based_partition: i32,
    pub nonrd_check_partition_merge_mode: i32,
    pub nonrd_check_partition_split: i32,
    pub mode_search_skip_flags: u32,
    pub nonrd_prune_ref_frame_search: i32,
    pub use_nonrd_pick_mode: i32,
    pub discount_color_cost: i32,
    pub use_nonrd_altref_frame: i32,
    pub use_comp_ref_nonrd: i32,
    pub ref_frame_comp_nonrd: [i32; 3],
    pub use_real_time_ref_set: i32,
    pub short_circuit_low_temp_var: i32,
    pub reuse_inter_pred_nonrd: i32,
    pub num_inter_modes_for_tx_search: i32,
    pub use_nonrd_filter_search: i32,
    pub use_simple_rd_model: i32,
    pub hybrid_intra_pickmode: i32,
    pub prune_palette_search_nonrd: i32,
    pub source_metrics_sb_nonrd: i32,
    pub overshoot_detection_cbr: OVERSHOOT_DETECTION_CBR,
    pub check_scene_detection: i32,
    pub rc_adjust_keyframe: i32,
    pub rc_compute_spatial_var_sc_kf: i32,
    pub prefer_large_partition_blocks: i32,
    pub use_temporal_noise_estimate: i32,
    pub fullpel_search_step_param: i32,
    pub intra_y_mode_bsize_mask_nrd: [i32; 16],
    pub prune_hv_pred_modes_using_src_sad: bool,
    pub nonrd_aggressive_skip: i32,
    pub skip_cdef_sb: i32,
    pub selective_cdf_update: i32,
    pub rt_use_intrabc: i32,
    pub rt_prune_intrabc_nonrd: i32,
    pub rt_intrabc_miss_mode: i32,
    pub force_only_last_ref: i32,
    pub force_large_partition_blocks_intra: i32,
    pub use_fast_fixed_part: i32,
    pub increase_source_sad_thresh: i32,
    pub skip_tx_no_split_var_based_partition: i32,
    pub skip_newmv_mode_based_on_sse: i32,
    pub gf_length_lvl: i32,
    pub prune_inter_modes_with_golden_ref: i32,
    pub prune_inter_modes_wrt_gf_arf_based_on_sad: i32,
    pub prune_inter_modes_using_temp_var: i32,
    pub reduce_mv_pel_precision_highmotion: i32,
    pub reduce_mv_pel_precision_lowcomplex: i32,
    pub prune_intra_mode_based_on_mv_range: BLOCK_SIZE,
    pub var_part_split_threshold_shift: i32,
    pub var_part_based_on_qidx: i32,
    pub gf_refresh_based_on_qp: i32,
    pub use_rtc_tf: i32,
    pub use_idtx_nonrd: i32,
    pub prune_idtx_nonrd: i32,
    pub dct_only_palette_nonrd: i32,
    pub skip_lf_screen: i32,
    pub thresh_active_maps_skip_lf_cdef: i32,
    pub part_early_exit_zeromv: i32,
    pub sse_early_term_inter_search: INTER_SEARCH_EARLY_TERM_IDX,
    pub sad_based_adp_altref_lag: i32,
    pub partition_direct_merging: i32,
    pub tx_size_level_based_on_qstep: i32,
    pub vbp_prune_16x16_split_using_min_max_sub_blk_var: bool,
    pub screen_content_cdef_filter_qindex_thresh: i32,
    pub prune_compoundmode_with_singlecompound_var: bool,
    pub frame_level_mode_cost_update: bool,
    pub prune_h_pred_using_best_mode_so_far: bool,
    pub enable_intra_mode_pruning_using_neighbors: bool,
    pub prune_intra_mode_using_best_sad_so_far: bool,
    pub check_only_zero_zeromv_on_large_blocks: bool,
    pub disable_cdf_update_non_reference_frame: bool,
    pub prune_compoundmode_with_singlemode_var: bool,
    pub skip_compound_based_on_var: bool,
    pub set_zeromv_skip_based_on_source_sad: i32,
    pub use_adaptive_subpel_search: bool,
    pub enable_ref_short_signaling: bool,
    pub check_globalmv_on_single_ref: bool,
    pub increase_color_thresh_palette: bool,
    pub higher_thresh_scene_detection: i32,
    pub skip_newmv_flat_blocks_screen: i32,
    pub skip_encoding_non_reference_slide_change: i32,
    pub rc_faster_convergence_static: i32,
    pub skip_newmv_mode_sad_screen: i32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct SPEED_FEATURES {
    pub hl_sf: HIGH_LEVEL_SPEED_FEATURES,
    pub fp_sf: FIRST_PASS_SPEED_FEATURES,
    pub tpl_sf: TPL_SPEED_FEATURES,
    pub gm_sf: GLOBAL_MOTION_SPEED_FEATURES,
    pub part_sf: PARTITION_SPEED_FEATURES,
    pub mv_sf: MV_SPEED_FEATURES,
    pub inter_sf: INTER_MODE_SPEED_FEATURES,
    pub interp_sf: INTERP_FILTER_SPEED_FEATURES,
    pub intra_sf: INTRA_MODE_SPEED_FEATURES,
    pub tx_sf: TX_SPEED_FEATURES,
    pub rd_sf: RD_CALC_SPEED_FEATURES,
    pub winner_mode_sf: WINNER_MODE_SPEED_FEATURES,
    pub lpf_sf: LOOP_FILTER_SPEED_FEATURES,
    pub rt_sf: REAL_TIME_SPEED_FEATURES,
}

// ---- av1/encoder/svc_layercontext.h ----

#[derive(Copy, Clone)]
#[repr(C)]
pub struct LAYER_CONTEXT {
    pub rc: RATE_CONTROL,
    pub p_rc: PRIMARY_RATE_CONTROL,
    pub framerate_factor: i32,
    pub layer_target_bitrate: i64,
    pub scaling_factor_num: i32,
    pub scaling_factor_den: i32,
    pub target_bandwidth: i64,
    pub spatial_layer_target_bandwidth: i64,
    pub framerate: f64,
    pub avg_frame_size: i32,
    pub max_q: i32,
    pub min_q: i32,
    pub frames_from_key_frame: i32,
    pub sb_index: i32,
    pub map: *mut i8,
    pub actual_num_seg1_blocks: i32,
    pub actual_num_seg2_blocks: i32,
    pub counter_encode_maxq_scene_change: i32,
    pub speed: u8,
    pub group_index: u8,
    pub is_key_frame: i32,
    pub max_mv_magnitude: i32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct SVC {
    pub spatial_layer_id: i32,
    pub temporal_layer_id: i32,
    pub number_spatial_layers: i32,
    pub number_temporal_layers: i32,
    pub prev_number_spatial_layers: i32,
    pub prev_number_temporal_layers: i32,
    pub use_flexible_mode: i32,
    pub ksvc_fixed_mode: i32,
    pub base_framerate: f64,
    pub current_superframe: u32,
    pub skip_mvsearch_last: i32,
    pub skip_mvsearch_gf: i32,
    pub skip_mvsearch_altref: i32,
    pub spatial_layer_fb: [i32; 8],
    pub temporal_layer_fb: [i32; 8],
    pub num_encoded_top_layer: i32,
    pub first_layer_denoise: i32,
    pub source_last_TL0: YV12_BUFFER_CONFIG,
    pub layer_context: *mut LAYER_CONTEXT,
    pub num_allocated_layers: i32,
    pub downsample_filter_type: [InterpFilter; 4],
    pub downsample_filter_phase: [i32; 4],
    pub force_zero_mode_spatial_ref: i32,
    pub has_lower_quality_layer: i32,
    pub framedrop_mode: AOM_SVC_FRAME_DROP_MODE,
    pub last_layer_dropped: [bool; 4],
    pub drop_spatial_layer: [bool; 4],
}

// ---- av1/encoder/temporal_filter.h ----

pub const TF_WINDOW_LENGTH: i32 = 5;
pub const NUM_16X16: i32 = 16;
pub const TF_WEIGHT_SCALE: i32 = 1000;
pub const TF_WINDOW_BLOCK_BALANCE_WEIGHT: i32 = 5;
pub const TF_Q_DECAY_THRESHOLD: i32 = 20;
pub const TF_SEARCH_ERROR_NORM_WEIGHT: i32 = 20;
pub const TF_STRENGTH_THRESHOLD: i32 = 4;
pub const TF_SEARCH_DISTANCE_THRESHOLD: f64 = 0.1f64;
pub const TF_QINDEX_CUTOFF: i32 = 128;
pub const NOISE_ESTIMATION_EDGE_THRESHOLD: i32 = 50;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct FRAME_DIFF {
    pub sum: i64,
    pub sse: i64,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct TemporalFilterCtx {
    pub frames: [*mut YV12_BUFFER_CONFIG; 48],
    pub num_frames: i32,
    pub output_frame: *mut YV12_BUFFER_CONFIG,
    pub filter_frame_idx: i32,
    pub compute_frame_diff: i32,
    pub sf: scale_factors,
    pub noise_levels: [f64; 3],
    pub num_pels: i32,
    pub mb_rows: i32,
    pub mb_cols: i32,
    pub is_highbitdepth: i32,
    pub q_factor: i32,
}

pub const TF_INFO_BUF_COUNT: i32 = 2;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct TEMPORAL_FILTER_INFO {
    pub is_temporal_filter_on: i32,
    pub tf_buf: [YV12_BUFFER_CONFIG; 2],
    pub tf_buf_second_arf: YV12_BUFFER_CONFIG,
    pub frame_diff: [FRAME_DIFF; 2],
    pub tf_buf_gf_index: [i32; 2],
    pub tf_buf_display_index_offset: [i32; 2],
    pub tf_buf_valid: [i32; 2],
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct TemporalFilterData {
    pub diff: FRAME_DIFF,
    pub tmp_mbmi: *mut MB_MODE_INFO,
    pub accum: *mut u32,
    pub count: *mut u16,
    pub pred: *mut u8,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct AV1TemporalFilterSync {
    pub mutex_: *mut pthread_mutex_t,
    pub next_tf_row: i32,
    pub tf_mt_exit: bool,
}

// ---- av1/encoder/tokenize.h ----

#[derive(Copy, Clone)]
#[repr(C)]
pub struct TokenExtra {
    pub token_reserved_color_ctx: [u8; 1],
}
impl TokenExtra {
    #[inline(always)]
    pub fn token(&self) -> u8 {
        self.token_reserved_color_ctx[0] & 0x07
    }
    #[inline(always)]
    pub fn set_token(&mut self, val: u8) {
        self.token_reserved_color_ctx[0] =
            (self.token_reserved_color_ctx[0] & !0x07) | (val & 0x07);
    }
    #[inline(always)]
    pub fn reserved(&self) -> u8 {
        (self.token_reserved_color_ctx[0] >> 3) & 0x01
    }
    #[inline(always)]
    pub fn set_reserved(&mut self, val: u8) {
        self.token_reserved_color_ctx[0] =
            (self.token_reserved_color_ctx[0] & !(0x01 << 3)) | ((val & 0x01) << 3);
    }
    #[inline(always)]
    pub fn color_ctx(&self) -> i8 {
        (self.token_reserved_color_ctx[0] as i8) >> 4
    }
    #[inline(always)]
    pub fn set_color_ctx(&mut self, val: i8) {
        self.token_reserved_color_ctx[0] =
            (self.token_reserved_color_ctx[0] & !(0x0f << 4)) | (((val as u8) & 0x0f) << 4);
    }
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct TokenList {
    pub start: *mut TokenExtra,
    pub count: u32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct TokenInfo {
    pub tokens_allocated: u32,
    pub tile_tok: [[*mut TokenExtra; 64]; 64],
    pub tplist: [[*mut TokenList; 64]; 64],
}

pub const OUTPUT_ENABLED: u32 = 0;
pub const DRY_RUN_NORMAL: u32 = 1;
pub const DRY_RUN_COSTCOEFFS: u32 = 2;

pub type RUN_TYPE = u8;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct tokenize_b_args {
    pub cpi: *const AV1_COMP,
    pub td: *mut ThreadData,
    pub this_rate: i32,
    pub allow_update_cdf: u8,
    pub dry_run: RUN_TYPE,
}

// ---- av1/encoder/tpl_model.h ----

#[derive(Copy, Clone)]
#[repr(C)]
pub struct AV1TplRowMultiThreadSync {
    pub mutex_: *mut pthread_mutex_t,
    pub cond_: *mut pthread_cond_t,
    pub num_finished_cols: *mut i32,
    pub sync_range: i32,
    pub rows: i32,
    pub num_threads_working: i32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct AV1TplRowMultiThreadInfo {
    pub tpl_mt_exit: bool,
    pub mutex_: *mut pthread_mutex_t,
    pub sync_read_ptr:
        Option<unsafe extern "C-unwind" fn(*mut AV1TplRowMultiThreadSync, i32, i32) -> ()>,
    pub sync_write_ptr:
        Option<unsafe extern "C-unwind" fn(*mut AV1TplRowMultiThreadSync, i32, i32, i32) -> ()>,
}

pub const MAX_TPL_FRAME_IDX: i32 = 2 * MAX_LAG_BUFFERS;
pub const TPL_DEP_COST_SCALE_LOG2: i32 = 4;
pub const TPL_EPSILON: f64 = 0.0000001f64;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct TplTxfmStats {
    pub ready: i32,
    pub abs_coeff_sum: [f64; 256],
    pub abs_coeff_mean: [f64; 256],
    pub txfm_block_count: i32,
    pub coeff_num: i32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct TplBuffers {
    pub predictor8: *mut u8,
    pub src_diff: *mut i16,
    pub coeff: *mut tran_low_t,
    pub qcoeff: *mut tran_low_t,
    pub dqcoeff: *mut tran_low_t,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct TplDepStats {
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
    pub mv: [int_mv; 7],
    pub ref_frame_index: [i8; 2],
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct TplDepFrame {
    pub is_valid: u8,
    pub tpl_stats_ptr: *mut TplDepStats,
    pub gf_picture: *const YV12_BUFFER_CONFIG,
    pub rec_picture: *mut YV12_BUFFER_CONFIG,
    pub ref_map_index: [i32; 8],
    pub stride: i32,
    pub width: i32,
    pub height: i32,
    pub mi_rows: i32,
    pub mi_cols: i32,
    pub base_rdmult: i32,
    pub frame_display_index: u32,
    pub use_pred_sad: i32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct TplParams {
    pub ready: i32,
    pub tpl_stats_block_mis_log2: u8,
    pub tpl_bsize_1d: u8,
    pub tpl_stats_buffer: [TplDepFrame; 105],
    pub tpl_stats_pool: [*mut TplDepStats; 48],
    pub txfm_stats_list: *mut TplTxfmStats,
    pub tpl_rec_pool: [YV12_BUFFER_CONFIG; 48],
    pub tpl_frame: *mut TplDepFrame,
    pub sf: scale_factors,
    pub frame_idx: i32,
    pub src_ref_frame: [*const YV12_BUFFER_CONFIG; 7],
    pub ref_frame: [*const YV12_BUFFER_CONFIG; 7],
    pub prev_gop_arf_src: YV12_BUFFER_CONFIG,
    pub prev_gop_arf_tpl_recon: YV12_BUFFER_CONFIG,
    pub prev_gop_arf_disp_order: i64,
    pub tpl_mt_sync: AV1TplRowMultiThreadSync,
    pub border_in_pixels: i32,
    pub r0_adjust_factor: f64,
}

// ---- av1/encoder/tx_prune_model_weights.h ----

pub const NONE: u32 = 0;
pub const NUM_INTRA_TX_SPLIT_FEATURES: i32 = 14;
pub const NUM_INTRA_TX_SPLIT_HIDDEN_LAYERS: i32 = 1;
pub const NUM_INTRA_TX_SPLIT_HIDDEN_NODES: i32 = 16;

// ---- av1/encoder/tx_search.h ----

pub const FTXS_NONE: u32 = 0;
pub const FTXS_DCT_AND_1D_DCT_ONLY: u32 = 1;
pub const FTXS_DISABLE_TRELLIS_OPT: u32 = 2;
pub const FTXS_USE_TRANSFORM_DOMAIN: u32 = 4;

pub type FAST_TX_SEARCH_MODE = u8;

// ---- av1/encoder/var_based_part.h ----

pub const QINDEX_LARGE_BLOCK_THR: i32 = 100;
