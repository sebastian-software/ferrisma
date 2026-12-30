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

// Ported from upstream/aom/av1/encoder/rdopt.c.
// Algorithmic RD optimization, mode/reference pruning, cost calculation, and
// scalar DSP/OBMC kernels live in `#[forbid(unsafe_code)] mod core` behind
// narrow, SAFETY-documented boundary shims.

use ::core::mem::MaybeUninit;
use ::core::ptr;
use ::core::slice;

use crate::aom_dsp::aom_convolve::{aom_convolve_copy_c, aom_highbd_convolve_copy_c};
use crate::aom_dsp::variance::{aom_calc_variance_stat_c, aom_highbd_calc_variance_stat_c};
use crate::av1::common::av1_common_int::{
    av1_num_planes, frame_is_intra_only, get_ref_scale_factors_const, set_txfm_ctxs,
};
use crate::av1::common::av1_rtcd::av1_nn_predict;
use crate::av1::common::blockd::{
    av1_get_tx_size, check_num_overlappable_neighbors, get_buf_by_bd, get_plane_block_size,
    is_cur_buf_hbd, is_nontrans_global_motion, max_neighbor_obmc, motion_mode_allowed,
};
use crate::av1::common::cfl::is_cfl_allowed;
use crate::av1::common::common_data::{
    block_size_high, block_size_wide, mi_size_high, mi_size_high_log2, mi_size_wide,
    mi_size_wide_log2,
};
use crate::av1::common::mv::{
    clamp_mv, get_fullmv_from_mv, get_mv_from_fullmv, gm_get_motion_vector,
};
use crate::av1::common::mvref_common::{
    av1_collect_neighbors_ref_counts, av1_findSamples, av1_find_mv_refs, av1_find_ref_dv,
    av1_is_dv_valid, av1_selectSamples, lower_mv_precision,
};
use crate::av1::common::obmc::{foreach_overlappable_nb_above, foreach_overlappable_nb_left};
use crate::av1::common::pred_common::{
    av1_get_comp_reference_type_context, av1_get_intra_inter_context,
    av1_get_pred_context_comp_bwdref_p, av1_get_pred_context_comp_bwdref_p1,
    av1_get_pred_context_comp_ref_p, av1_get_pred_context_comp_ref_p1,
    av1_get_pred_context_comp_ref_p2, av1_get_pred_context_single_ref_p1,
    av1_get_pred_context_single_ref_p2, av1_get_pred_context_single_ref_p3,
    av1_get_pred_context_single_ref_p4, av1_get_pred_context_single_ref_p5,
    av1_get_pred_context_single_ref_p6, av1_get_pred_context_uni_comp_ref_p,
    av1_get_pred_context_uni_comp_ref_p1, av1_get_pred_context_uni_comp_ref_p2,
    av1_get_reference_mode_context, av1_get_skip_mode_context, av1_get_skip_txfm_context,
};
use crate::av1::common::quant_common::av1_ac_quant_QTX;
use crate::av1::common::reconinter::{
    av1_build_obmc_inter_prediction, av1_count_overlappable_neighbors, av1_get_obmc_mask,
    av1_is_interp_needed, av1_setup_dst_planes, is_any_masked_compound_used,
    set_default_interp_filters,
};
use crate::av1::common::reconintra::av1_allow_intrabc;
use crate::av1::common::scale::av1_is_scaled;
use crate::av1::common::seg_common::{get_segdata, segfeature_active};
use crate::av1::common::warped_motion::av1_find_projection;
use crate::av1::encoder::block::zero_winner_mode_stats;
use crate::av1::encoder::compound_type::{av1_compound_type_rd, av1_handle_inter_intra_mode};
use crate::av1::encoder::encodemb::av1_subtract_plane;
use crate::av1::encoder::encodemv::{
    av1_find_best_ref_mvs_from_stack, av1_get_ref_mv, av1_get_ref_mv_from_stack,
};
use crate::av1::encoder::encoder::{
    av1_pixels_to_mi, frame_is_kf_gf_arf, get_frame_update_type, get_ref_frame_yv12_buf,
    set_ref_ptrs,
};
use crate::av1::encoder::interp_search::av1_interpolation_filter_search;
use crate::av1::encoder::intra_mode_search::{
    av1_handle_intra_y_mode, av1_rd_pick_intra_sbuv_mode, av1_rd_pick_intra_sby_mode,
    av1_search_intra_uv_modes_in_interframe, av1_search_palette_mode, set_y_mode_and_delta_angle,
};
use crate::av1::encoder::intra_mode_search_utils::intra_mode_info_cost_uv;
use crate::av1::encoder::mcomp::{
    av1_full_pixel_search, av1_intrabc_hash_search, av1_is_fullmv_in_range,
    av1_make_default_fullpel_ms_params, av1_make_default_subpel_ms_params, av1_mv_bit_cost,
    av1_refine_warped_mv, av1_set_ms_to_intra_mode, av1_set_mv_search_range,
    av1_set_subpel_mv_search_range,
};
use crate::av1::encoder::model_rd::{model_rd_sb_fn, pixel_dist_visible_only};
use crate::av1::encoder::motion_search_facade::{
    av1_get_default_mv_search_method, av1_get_search_site_config, av1_single_motion_search,
};
use crate::av1::encoder::palette::av1_restore_uv_color_map;
use crate::av1::encoder::rd::{
    av1_get_scaled_ref_frame, av1_get_switchable_rate, av1_mv_pred, av1_setup_pred_block,
    av1_update_rd_thresh_fact,
};
use crate::av1::encoder::rdopt_utils::{
    av1_copy_usable_ref_mv_stack_and_weight, check_txfm_eval, get_global_mv_mode_bias,
    get_visible_dimensions, increase_motion_mode_rate, is_winner_mode_processing_enabled,
    restore_dst_buf, set_mode_eval_params, store_cfl_required_rdo, store_winner_mode_stats,
    swap_dst_buf,
};
use crate::av1::encoder::reconinter_enc::{
    av1_build_obmc_inter_predictors_sb, av1_build_prediction_by_above_preds,
    av1_build_prediction_by_left_preds, av1_enc_build_inter_predictor,
    av1_enc_build_inter_predictor_y,
};
use crate::av1::encoder::tpl_model::{av1_tpl_ptr_pos, av1_tpl_stats_ready};
use crate::av1::encoder::tx_search::{
    av1_pick_recursive_tx_size_type_yrd, av1_pick_uniform_tx_size_type_yrd, av1_pixel_diff_dist,
    av1_txfm_search, av1_txfm_uvrd, tx_size_cost,
};
use crate::av1::encoder::types::*;
use crate::av1::encoder::var_based_part::{
    av1_get_force_skip_low_temp_var, av1_get_force_skip_low_temp_var_small_sb,
};
use crate::platform::c_assert;
use crate::types::*;

pub const INTER_SINGLE_ALL: u32 = 122880;
pub const INTER_NEAREST_NEAR_ZERO: u32 = 16703488;
pub const IBC_MOTION_LEFT: IntrabcMotionDirection = 1;
pub const IBC_MOTION_ABOVE: IntrabcMotionDirection = 0;
pub type IntrabcMotionDirection = u32;
pub const IBC_MOTION_DIRECTIONS: IntrabcMotionDirection = 2;
pub const LAST_NEW_MV_INDEX: i32 = 6;
pub const MODE_THRESH_QBITS: i32 = 12;
pub const LEFT_TOP_MARGIN: i32 = AOM_BORDER_IN_PIXELS - AOM_INTERP_EXTEND << 3;
pub const RIGHT_BOTTOM_MARGIN: i32 = AOM_BORDER_IN_PIXELS - AOM_INTERP_EXTEND << 3;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct InterModeSearchState {
    pub best_rd: i64,
    pub best_skip_rd: [i64; 2],
    pub best_mbmode: MB_MODE_INFO,
    pub best_rate_y: i32,
    pub best_rate_uv: i32,
    pub best_mode_skippable: i32,
    pub best_skip2: i32,
    pub best_mode_index: THR_MODES,
    pub num_available_refs: i32,
    pub dist_refs: [i64; 8],
    pub dist_order_refs: [i32; 8],
    pub mode_threshold: [i64; 169],
    pub best_intra_rd: i64,
    pub best_pred_sse: u32,
    pub best_pred_rd: [i64; 3],
    pub single_newmv: [[int_mv; 8]; 3],
    pub single_newmv_rate: [[i32; 8]; 3],
    pub single_newmv_valid: [[i32; 8]; 3],
    pub modelled_rd: [[[i64; 8]; 3]; 25],
    pub simple_rd: [[[i64; 8]; 3]; 25],
    pub best_single_rd: [i64; 8],
    pub best_single_mode: [PREDICTION_MODE; 8],
    pub single_state: [[[SingleInterModeState; 4]; 4]; 2],
    pub single_state_cnt: [[i32; 4]; 2],
    pub single_state_modelled: [[[SingleInterModeState; 4]; 4]; 2],
    pub single_state_modelled_cnt: [[i32; 4]; 2],
    pub single_rd_order: [[[MV_REFERENCE_FRAME; 4]; 4]; 2],
    pub intra_search_state: IntraModeSearchState,
    pub best_y_rdcost: RD_STATS,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct SingleInterModeState {
    pub rd: i64,
    pub ref_frame: MV_REFERENCE_FRAME,
    pub valid: i32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct InterModeSFArgs {
    pub skip_motion_mode: *mut i32,
    pub mode_skip_mask: *mut mode_skip_mask_t,
    pub search_state: *mut InterModeSearchState,
    pub skip_ref_frame_mask: i32,
    pub reach_first_comp_mode: i32,
    pub mode_thresh_mul_fact: i32,
    pub num_single_modes_processed: i32,
    pub prune_cpd_using_sr_stats_ready: i32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct mode_skip_mask_t {
    pub pred_modes: [u32; 8],
    pub ref_combo: [[bool; 9]; 8],
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct motion_mode_best_st_candidate {
    pub motion_mode_cand: [motion_mode_candidate; 10],
    pub num_motion_mode_cand: i32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct motion_mode_candidate {
    pub mbmi: MB_MODE_INFO,
    pub rate_mv: i32,
    pub rate2_nocoeff: i32,
    pub skip_motion_mode: i32,
    pub rd_cost: i64,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct PruneInfoFromTpl {
    pub best_inter_cost: i64,
    pub ref_inter_cost: [i64; 7],
}

pub const REF_SET_REALTIME: REF_SET = 2;
pub type REF_SET = u32;
pub const REF_SET_REDUCED: REF_SET = 1;
pub const REF_SET_FULL: REF_SET = 0;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct calc_target_weighted_pred_ctxt {
    pub obmc_buffer: *const OBMCBuffer,
    pub tmp: *const u8,
    pub tmp_stride: i32,
    pub overlap: i32,
}

#[repr(transparent)]
struct SyncNnConfig(NN_CONFIG);

// SAFETY: `SyncNnConfig` only wraps read-only `NN_CONFIG` descriptors whose
// `weights` and `bias` pointers reference immutable `'static` `f32` arrays and
// are never mutated.
unsafe impl Sync for SyncNnConfig {}

static av1_intrap_hiddenlayer_0_kernel_12: [f32; 144] = [
    7.28372f32,
    -1.3333898f32,
    -1.3180022f32,
    -0.007156151f32,
    -0.40799126f32,
    -0.57538104f32,
    -31.81647f32,
    6.7057495f32,
    6.351472f32,
    -0.029544508f32,
    0.026801195f32,
    1.12863f32,
    -0.70769817f32,
    -0.24183524f32,
    0.0649113f32,
    -0.7189517f32,
    0.21791299f32,
    0.12840256f32,
    -0.56424767f32,
    0.16924907f32,
    0.4605501f32,
    -0.170895f32,
    -0.60358995f32,
    -0.15383226f32,
    -4.0523643f32,
    0.6961917f32,
    1.3100256f32,
    -0.4189354f32,
    0.37264112f32,
    -0.14555685f32,
    10.628014f32,
    8.184437f32,
    8.941916f32,
    -0.011731001f32,
    -0.45127156f32,
    0.42704004f32,
    36.84277f32,
    8.988796f32,
    8.844238f32,
    0.00030091056f32,
    -0.022038324f32,
    1.3566176f32,
    -8.863219f32,
    -0.84811693f32,
    -1.0908632f32,
    0.00023130262f32,
    -1.0698471f32,
    -6.755927f32,
    7.1711984f32,
    4.7216063f32,
    3.5099216f32,
    -0.6650184f32,
    0.5935173f32,
    -0.6696286f32,
    11.8595295f32,
    0.3001874f32,
    0.29822728f32,
    0.04319222f32,
    -1.203178f32,
    1.1210147f32,
    0.035045594f32,
    -0.20559944f32,
    -0.015388541f32,
    -0.7857941f32,
    -0.94100875f32,
    -0.1278549f32,
    -19.22603f32,
    7.9466896f32,
    6.5048656f32,
    -0.22195444f32,
    0.19061874f32,
    1.3927288f32,
    -8.896529f32,
    -0.48146892f32,
    -1.6098932f32,
    -0.0030235797f32,
    -0.6533787f32,
    -2.1333003f32,
    -22.256454f32,
    -4.934058f32,
    -4.4707212f32,
    -0.015831878f32,
    -0.4243649f32,
    -2.776269f32,
    -0.23762038f32,
    0.1820098f32,
    -0.51865315f32,
    -1.1893421f32,
    0.34969202f32,
    0.10636194f32,
    14.545696f32,
    1.3849198f32,
    2.6815193f32,
    -0.5145498f32,
    0.45948258f32,
    -0.8842355f32,
    -0.9111363f32,
    -0.39652422f32,
    0.077266276f32,
    -0.68084997f32,
    0.4593515f32,
    -0.28872707f32,
    -6.936231f32,
    1.12253f32,
    1.7616503f32,
    -0.014069137f32,
    -0.0052156276f32,
    -4.5095444f32,
    6.2076726f32,
    -0.058755957f32,
    -0.4675936f32,
    -0.13039507f32,
    0.12094394f32,
    -0.07285393f32,
    68.26125f32,
    7.4893136f32,
    8.770954f32,
    0.020274093f32,
    -0.027877754f32,
    1.6579602f32,
    -0.1825479f32,
    0.34832543f32,
    0.07472531f32,
    -0.44812247f32,
    -1.0941806f32,
    -0.16749863f32,
    1.1394324f32,
    0.47983396f32,
    -0.99983627f32,
    -0.00064249727f32,
    -1.3345739f32,
    -0.057157427f32,
    -18.14875f32,
    16.506035f32,
    15.539248f32,
    0.013191509f32,
    -0.021674965f32,
    -25.006235f32,
    0.51220596f32,
    0.7334426f32,
    0.81836903f32,
    -1.0443225f32,
    0.4459505f32,
    -1.2045046f32,
];
static av1_intrap_hiddenlayer_0_bias_12: [f32; 24] = [
    -4.154915f32,
    14.33833f32,
    0.0f32,
    0.0f32,
    2.0440118f32,
    12.40922f32,
    -16.77514f32,
    0.5879813f32,
    3.2305415f32,
    0.8303539f32,
    0.0f32,
    14.488708f32,
    2.94393f32,
    1.874383f32,
    0.0f32,
    -0.53140444f32,
    0.0f32,
    1.8456234f32,
    -0.55427986f32,
    -19.856262f32,
    0.0f32,
    0.17281002f32,
    48.31631f32,
    0.0f32,
];
static av1_intrap_logits_kernel_12: [f32; 48] = [
    0.26843873f32,
    -0.09576241f32,
    0.34427166f32,
    0.09914787f32,
    -0.10275399f32,
    0.02999484f32,
    -0.1467772f32,
    0.11594324f32,
    0.29200763f32,
    0.0067976206f32,
    0.050393578f32,
    -0.018694371f32,
    0.3333476f32,
    0.2127221f32,
    0.35128218f32,
    0.19968672f32,
    0.08099991f32,
    0.084850654f32,
    -0.16045967f32,
    0.30286232f32,
    0.6164765f32,
    -0.27140254f32,
    0.08210814f32,
    0.34852806f32,
    0.25028184f32,
    -0.12188078f32,
    0.16310331f32,
    0.31253803f32,
    -0.10792341f32,
    0.065858394f32,
    -0.1349708f32,
    0.08948815f32,
    0.31905392f32,
    0.03680656f32,
    -0.05040944f32,
    -0.051539157f32,
    0.3211852f32,
    0.2137136f32,
    0.45037416f32,
    0.22748767f32,
    -0.10978614f32,
    0.06475646f32,
    -0.16954158f32,
    0.32831904f32,
    0.16479677f32,
    -0.30020145f32,
    0.066221856f32,
    0.37213042f32,
];
static av1_intrap_logits_bias_12: [f32; 2] = [0.95783f32, -0.95823103f32];
static AV1_INTRAP_NN_CONFIG: SyncNnConfig = SyncNnConfig({
    let init = NN_CONFIG {
        num_inputs: NUM_FEATURES_12,
        num_outputs: NUM_LOGITS_12,
        num_hidden_layers: NUM_HIDDEN_LAYERS_12,
        num_hidden_nodes: [NUM_LAYER_0_UNITS_12, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        weights: [
            ::core::ptr::addr_of!(av1_intrap_hiddenlayer_0_kernel_12).cast::<f32>(),
            ::core::ptr::addr_of!(av1_intrap_logits_kernel_12).cast::<f32>(),
            0 as *const f32,
            0 as *const f32,
            0 as *const f32,
            0 as *const f32,
            0 as *const f32,
            0 as *const f32,
            0 as *const f32,
            0 as *const f32,
            0 as *const f32,
        ],
        bias: [
            ::core::ptr::addr_of!(av1_intrap_hiddenlayer_0_bias_12).cast::<f32>(),
            ::core::ptr::addr_of!(av1_intrap_logits_bias_12).cast::<f32>(),
            0 as *const f32,
            0 as *const f32,
            0 as *const f32,
            0 as *const f32,
            0 as *const f32,
            0 as *const f32,
            0 as *const f32,
            0 as *const f32,
            0 as *const f32,
        ],
    };
    init
});
static av1_intraph_hiddenlayer_0_kernel_15: [f32; 144] = [
    -0.77480125f32,
    0.3219551f32,
    -0.015702145f32,
    -0.5310235f32,
    0.5254026f32,
    -1.1522819f32,
    2.682016f32,
    0.08001052f32,
    -0.2539285f32,
    0.04711023f32,
    -0.81296307f32,
    0.2675382f32,
    0.1952474f32,
    -0.0664705f32,
    1.2989824f32,
    -0.3150117f32,
    -0.8022715f32,
    0.045423955f32,
    -27.584324f32,
    -2.5608704f32,
    -3.2280366f32,
    0.05272543f32,
    -0.47141576f32,
    -0.07644298f32,
    -53.77942f32,
    -22.393923f32,
    -23.027853f32,
    -0.00015186476f32,
    -0.010696465f32,
    2.7064638f32,
    -22.776028f32,
    11.514891f32,
    11.138167f32,
    -0.001243723f32,
    -0.4802433f32,
    -8.758646f32,
    0.26398206f32,
    -0.23485385f32,
    0.27586034f32,
    -0.004954741f32,
    -0.4935232f32,
    -0.017607696f32,
    69.56049f32,
    -1.1756641f32,
    -0.052366666f32,
    -0.38052833f32,
    0.32474658f32,
    0.04634263f32,
    0.8583235f32,
    -0.528438f32,
    -0.7868907f32,
    -0.4757781f32,
    0.4620985f32,
    -0.70621157f32,
    231.40195f32,
    6.805205f32,
    9.420295f32,
    0.02585775f32,
    -0.03480937f32,
    1.3577378f32,
    0.1758226f32,
    15.056758f32,
    14.437874f32,
    -0.1305005f32,
    0.115103304f32,
    0.21297209f32,
    55.821743f32,
    -6.611156f32,
    -6.8552365f32,
    -0.011928095f32,
    -0.2042175f32,
    1.2557873f32,
    -1.0722278f32,
    -0.2683614f32,
    0.48318478f32,
    -0.73739994f32,
    0.54055226f32,
    -0.03224738f32,
    -0.06767959f32,
    -0.21015017f32,
    0.29171246f32,
    -0.6937296f32,
    -1.2342545f32,
    -0.41278538f32,
    -37.9365f32,
    17.68424f32,
    16.263042f32,
    -0.074828684f32,
    0.06607806f32,
    -0.16763286f32,
    13.594707f32,
    0.6152676f32,
    -0.4371223f32,
    -0.8365592f32,
    0.8273623f32,
    -1.2126317f32,
    0.1216157f32,
    -1.3002136f32,
    -0.18856938f32,
    -0.2589358f32,
    -0.76897144f32,
    0.21777137f32,
    -122.25033f32,
    -0.23490006f32,
    -3.1238277f32,
    -0.13916978f32,
    0.08576391f32,
    -1.7391548f32,
    -116.24812f32,
    14.906071f32,
    13.468357f32,
    0.02332889f32,
    -0.034617376f32,
    -18.506111f32,
    0.7500542f32,
    -1.1882535f32,
    0.40848416f32,
    -0.28434393f32,
    -0.71471655f32,
    -0.29188696f32,
    -0.46588746f32,
    -0.17324813f32,
    -0.62460244f32,
    -1.1801276f32,
    0.28993344f32,
    -0.22072886f32,
    129.2688f32,
    -0.33782578f32,
    -0.34836572f32,
    -0.034112718f32,
    -0.023666814f32,
    -0.5865087f32,
    -33.484146f32,
    1.1431375f32,
    0.56056374f32,
    -0.0049730353f32,
    -0.24347587f32,
    -1.3003352f32,
    0.88973033f32,
    0.8499571f32,
    -0.5678484f32,
    -0.39009875f32,
    -0.062105156f32,
    -0.13965102f32,
];
static av1_intraph_hiddenlayer_0_bias_15: [f32; 24] = [
    0.0f32,
    -0.2926711f32,
    0.0f32,
    -1.0303509f32,
    -27.459345f32,
    12.412848f32,
    0.0f32,
    -2.5971522f32,
    -0.02733541f32,
    -19.881912f32,
    14.391992f32,
    -8.249469f32,
    0.0f32,
    0.0f32,
    13.676118f32,
    -0.6472994f32,
    -0.07189449f32,
    1.1986839f32,
    52.479107f32,
    0.0f32,
    0.0f32,
    -3.0187025f32,
    1.4435643f32,
    0.0f32,
];
static av1_intraph_logits_kernel_15: [f32; 48] = [
    0.05390722f32,
    -0.06859513f32,
    0.036842898f32,
    0.190772f32,
    0.13623567f32,
    0.09321194f32,
    0.2314745f32,
    -0.13958375f32,
    -0.3058229f32,
    -0.0104543045f32,
    0.11336068f32,
    -0.276115f32,
    0.00470723f32,
    -0.49123898f32,
    -0.15988174f32,
    0.087681435f32,
    0.022517204f32,
    0.073877744f32,
    0.2968856f32,
    -0.1401399f32,
    -0.38788354f32,
    -0.26005393f32,
    -0.39564916f32,
    -0.16195515f32,
    0.2680102f32,
    -0.032179773f32,
    -0.35758728f32,
    0.25819537f32,
    0.11468631f32,
    0.13573235f32,
    -0.2672175f32,
    0.016490124f32,
    0.048118807f32,
    0.020319486f32,
    0.07892215f32,
    -0.21821865f32,
    0.08434734f32,
    0.3129456f32,
    -0.18215221f32,
    0.08884877f32,
    -0.35621428f32,
    0.11405768f32,
    0.27370325f32,
    0.14956686f32,
    0.01604587f32,
    -0.18334487f32,
    -0.42385718f32,
    -0.08033409f32,
];
static av1_intraph_logits_bias_15: [f32; 2] = [0.83619016f32, -0.8340626f32];
static AV1_INTRAP_HD_NN_CONFIG: SyncNnConfig = SyncNnConfig({
    let init = NN_CONFIG {
        num_inputs: NUM_FEATURES_15,
        num_outputs: NUM_LOGITS_15,
        num_hidden_layers: NUM_HIDDEN_LAYERS_15,
        num_hidden_nodes: [NUM_LAYER_0_UNITS_15, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        weights: [
            ::core::ptr::addr_of!(av1_intraph_hiddenlayer_0_kernel_15).cast::<f32>(),
            ::core::ptr::addr_of!(av1_intraph_logits_kernel_15).cast::<f32>(),
            0 as *const f32,
            0 as *const f32,
            0 as *const f32,
            0 as *const f32,
            0 as *const f32,
            0 as *const f32,
            0 as *const f32,
            0 as *const f32,
            0 as *const f32,
        ],
        bias: [
            ::core::ptr::addr_of!(av1_intraph_hiddenlayer_0_bias_15).cast::<f32>(),
            ::core::ptr::addr_of!(av1_intraph_logits_bias_15).cast::<f32>(),
            0 as *const f32,
            0 as *const f32,
            0 as *const f32,
            0 as *const f32,
            0 as *const f32,
            0 as *const f32,
            0 as *const f32,
            0 as *const f32,
            0 as *const f32,
        ],
    };
    init
});

#[inline(always)]
fn mv_bits(mv: int_mv) -> (u32, MV) {
    // SAFETY: `int_mv` is a 4-byte `#[repr(C)]` union of `u32` and `MV { row: i16, col: i16 }`
    // with no padding bytes; every bit pattern is valid for both fields.
    unsafe { (mv.as_int, mv.as_mv) }
}

#[inline(always)]
fn filters_bits(f: int_interpfilters) -> (u32, InterpFilters) {
    // SAFETY: `int_interpfilters` is a 4-byte `#[repr(C)]` union of `u32` and
    // `InterpFilters { y_filter: u16, x_filter: u16 }` with no padding bytes; every bit pattern
    // is valid for both fields.
    unsafe { (f.as_int, f.as_filters) }
}

#[forbid(unsafe_code)]
mod core {
    use ::core::mem::MaybeUninit;

    use crate::av1::common::blockd::{
        av1_allow_palette, block_signals_txsize, comp_ref0, comp_ref1, compound_ref0_mode,
        compound_ref1_mode, have_nearmv_in_inter_mode, have_newmv_in_inter_mode,
        is_comp_ref_allowed, is_inter_compound_mode, is_inter_mode, is_inter_singleref_mode,
        is_interintra_allowed_bsize, is_interintra_allowed_mode,
    };
    use crate::av1::common::common_data::{
        block_size_high, block_size_wide, max_txsize_lookup, mi_size_high, mi_size_high_log2,
        mi_size_wide, mi_size_wide_log2, num_pels_log2_lookup, size_group_lookup,
    };
    use crate::av1::common::filter::{av1_broadcast_interp_filter, av1_unswitchable_filter};
    use crate::av1::common::mvref_common::{compound_mode_ctx_map, ref_frame_map};
    use crate::av1::common::reconintra::{av1_is_directional_mode, av1_use_angle_delta};
    use crate::av1::encoder::encoder::av1_ref_frame_flag_list;
    pub(super) use crate::av1::encoder::rd::core_impl::{init_rd_stats, invalid_rd_stats};
    use crate::av1::encoder::rd::real_time_ref_combos;
    use crate::av1::encoder::rdopt_utils::{
        av1_mode_defs, bsize_to_num_blk, get_rd_thresh_from_best_rd, is_mode_intra,
        winner_mode_count_allowed,
    };
    use crate::av1::encoder::tpl_model::convert_length_to_bsize;
    use crate::av1::encoder::types::*;
    use crate::platform::c_assert;
    use crate::types::*;

    use super::{
        filters_bits, mode_skip_mask_t, motion_mode_candidate, mv_bits, InterModeSearchState,
        IntrabcMotionDirection, PruneInfoFromTpl, SingleInterModeState, IBC_MOTION_ABOVE,
        IBC_MOTION_LEFT, INTER_NEAREST_NEAR_ZERO, INTER_SINGLE_ALL, LAST_NEW_MV_INDEX,
        MODE_THRESH_QBITS, REF_SET, REF_SET_FULL, REF_SET_REALTIME, REF_SET_REDUCED,
    };

    static intra_to_mode_idx: [THR_MODES; 13] = [
        THR_DC as i32 as THR_MODES,
        THR_V_PRED as i32 as THR_MODES,
        THR_H_PRED as i32 as THR_MODES,
        THR_D45_PRED as i32 as THR_MODES,
        THR_D135_PRED as i32 as THR_MODES,
        THR_D113_PRED as i32 as THR_MODES,
        THR_D157_PRED as i32 as THR_MODES,
        THR_D203_PRED as i32 as THR_MODES,
        THR_D67_PRED as i32 as THR_MODES,
        THR_SMOOTH as i32 as THR_MODES,
        THR_SMOOTH_V as i32 as THR_MODES,
        THR_SMOOTH_H as i32 as THR_MODES,
        THR_PAETH as i32 as THR_MODES,
    ];
    static single_inter_to_mode_idx: [[THR_MODES; 8]; 4] = [
        [
            THR_INVALID as i32 as THR_MODES,
            THR_NEARESTMV as i32 as THR_MODES,
            THR_NEARESTL2 as i32 as THR_MODES,
            THR_NEARESTL3 as i32 as THR_MODES,
            THR_NEARESTG as i32 as THR_MODES,
            THR_NEARESTB as i32 as THR_MODES,
            THR_NEARESTA2 as i32 as THR_MODES,
            THR_NEARESTA as i32 as THR_MODES,
        ],
        [
            THR_INVALID as i32 as THR_MODES,
            THR_NEARMV as i32 as THR_MODES,
            THR_NEARL2 as i32 as THR_MODES,
            THR_NEARL3 as i32 as THR_MODES,
            THR_NEARG as i32 as THR_MODES,
            THR_NEARB as i32 as THR_MODES,
            THR_NEARA2 as i32 as THR_MODES,
            THR_NEARA as i32 as THR_MODES,
        ],
        [
            THR_INVALID as i32 as THR_MODES,
            THR_GLOBALMV as i32 as THR_MODES,
            THR_GLOBALL2 as i32 as THR_MODES,
            THR_GLOBALL3 as i32 as THR_MODES,
            THR_GLOBALG as i32 as THR_MODES,
            THR_GLOBALB as i32 as THR_MODES,
            THR_GLOBALA2 as i32 as THR_MODES,
            THR_GLOBALA as i32 as THR_MODES,
        ],
        [
            THR_INVALID as i32 as THR_MODES,
            THR_NEWMV as i32 as THR_MODES,
            THR_NEWL2 as i32 as THR_MODES,
            THR_NEWL3 as i32 as THR_MODES,
            THR_NEWG as i32 as THR_MODES,
            THR_NEWB as i32 as THR_MODES,
            THR_NEWA2 as i32 as THR_MODES,
            THR_NEWA as i32 as THR_MODES,
        ],
    ];
    static comp_inter_to_mode_idx: [[[THR_MODES; 8]; 8]; 8] = [
        [
            [
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
            ],
            [
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_COMP_NEAREST_NEARESTLL2 as i32 as THR_MODES,
                THR_COMP_NEAREST_NEARESTLL3 as i32 as THR_MODES,
                THR_COMP_NEAREST_NEARESTLG as i32 as THR_MODES,
                THR_COMP_NEAREST_NEARESTLB as i32 as THR_MODES,
                THR_COMP_NEAREST_NEARESTLA2 as i32 as THR_MODES,
                THR_COMP_NEAREST_NEARESTLA as i32 as THR_MODES,
            ],
            [
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_COMP_NEAREST_NEARESTL2B as i32 as THR_MODES,
                THR_COMP_NEAREST_NEARESTL2A2 as i32 as THR_MODES,
                THR_COMP_NEAREST_NEARESTL2A as i32 as THR_MODES,
            ],
            [
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_COMP_NEAREST_NEARESTL3B as i32 as THR_MODES,
                THR_COMP_NEAREST_NEARESTL3A2 as i32 as THR_MODES,
                THR_COMP_NEAREST_NEARESTL3A as i32 as THR_MODES,
            ],
            [
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_COMP_NEAREST_NEARESTGB as i32 as THR_MODES,
                THR_COMP_NEAREST_NEARESTGA2 as i32 as THR_MODES,
                THR_COMP_NEAREST_NEARESTGA as i32 as THR_MODES,
            ],
            [
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_COMP_NEAREST_NEARESTBA as i32 as THR_MODES,
            ],
            [
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
            ],
            [
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
            ],
        ],
        [
            [
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
            ],
            [
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_COMP_NEAR_NEARLL2 as i32 as THR_MODES,
                THR_COMP_NEAR_NEARLL3 as i32 as THR_MODES,
                THR_COMP_NEAR_NEARLG as i32 as THR_MODES,
                THR_COMP_NEAR_NEARLB as i32 as THR_MODES,
                THR_COMP_NEAR_NEARLA2 as i32 as THR_MODES,
                THR_COMP_NEAR_NEARLA as i32 as THR_MODES,
            ],
            [
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_COMP_NEAR_NEARL2B as i32 as THR_MODES,
                THR_COMP_NEAR_NEARL2A2 as i32 as THR_MODES,
                THR_COMP_NEAR_NEARL2A as i32 as THR_MODES,
            ],
            [
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_COMP_NEAR_NEARL3B as i32 as THR_MODES,
                THR_COMP_NEAR_NEARL3A2 as i32 as THR_MODES,
                THR_COMP_NEAR_NEARL3A as i32 as THR_MODES,
            ],
            [
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_COMP_NEAR_NEARGB as i32 as THR_MODES,
                THR_COMP_NEAR_NEARGA2 as i32 as THR_MODES,
                THR_COMP_NEAR_NEARGA as i32 as THR_MODES,
            ],
            [
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_COMP_NEAR_NEARBA as i32 as THR_MODES,
            ],
            [
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
            ],
            [
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
            ],
        ],
        [
            [
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
            ],
            [
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_COMP_NEAREST_NEWLL2 as i32 as THR_MODES,
                THR_COMP_NEAREST_NEWLL3 as i32 as THR_MODES,
                THR_COMP_NEAREST_NEWLG as i32 as THR_MODES,
                THR_COMP_NEAREST_NEWLB as i32 as THR_MODES,
                THR_COMP_NEAREST_NEWLA2 as i32 as THR_MODES,
                THR_COMP_NEAREST_NEWLA as i32 as THR_MODES,
            ],
            [
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_COMP_NEAREST_NEWL2B as i32 as THR_MODES,
                THR_COMP_NEAREST_NEWL2A2 as i32 as THR_MODES,
                THR_COMP_NEAREST_NEWL2A as i32 as THR_MODES,
            ],
            [
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_COMP_NEAREST_NEWL3B as i32 as THR_MODES,
                THR_COMP_NEAREST_NEWL3A2 as i32 as THR_MODES,
                THR_COMP_NEAREST_NEWL3A as i32 as THR_MODES,
            ],
            [
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_COMP_NEAREST_NEWGB as i32 as THR_MODES,
                THR_COMP_NEAREST_NEWGA2 as i32 as THR_MODES,
                THR_COMP_NEAREST_NEWGA as i32 as THR_MODES,
            ],
            [
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_COMP_NEAREST_NEWBA as i32 as THR_MODES,
            ],
            [
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
            ],
            [
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
            ],
        ],
        [
            [
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
            ],
            [
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_COMP_NEW_NEARESTLL2 as i32 as THR_MODES,
                THR_COMP_NEW_NEARESTLL3 as i32 as THR_MODES,
                THR_COMP_NEW_NEARESTLG as i32 as THR_MODES,
                THR_COMP_NEW_NEARESTLB as i32 as THR_MODES,
                THR_COMP_NEW_NEARESTLA2 as i32 as THR_MODES,
                THR_COMP_NEW_NEARESTLA as i32 as THR_MODES,
            ],
            [
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_COMP_NEW_NEARESTL2B as i32 as THR_MODES,
                THR_COMP_NEW_NEARESTL2A2 as i32 as THR_MODES,
                THR_COMP_NEW_NEARESTL2A as i32 as THR_MODES,
            ],
            [
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_COMP_NEW_NEARESTL3B as i32 as THR_MODES,
                THR_COMP_NEW_NEARESTL3A2 as i32 as THR_MODES,
                THR_COMP_NEW_NEARESTL3A as i32 as THR_MODES,
            ],
            [
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_COMP_NEW_NEARESTGB as i32 as THR_MODES,
                THR_COMP_NEW_NEARESTGA2 as i32 as THR_MODES,
                THR_COMP_NEW_NEARESTGA as i32 as THR_MODES,
            ],
            [
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_COMP_NEW_NEARESTBA as i32 as THR_MODES,
            ],
            [
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
            ],
            [
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
            ],
        ],
        [
            [
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
            ],
            [
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_COMP_NEAR_NEWLL2 as i32 as THR_MODES,
                THR_COMP_NEAR_NEWLL3 as i32 as THR_MODES,
                THR_COMP_NEAR_NEWLG as i32 as THR_MODES,
                THR_COMP_NEAR_NEWLB as i32 as THR_MODES,
                THR_COMP_NEAR_NEWLA2 as i32 as THR_MODES,
                THR_COMP_NEAR_NEWLA as i32 as THR_MODES,
            ],
            [
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_COMP_NEAR_NEWL2B as i32 as THR_MODES,
                THR_COMP_NEAR_NEWL2A2 as i32 as THR_MODES,
                THR_COMP_NEAR_NEWL2A as i32 as THR_MODES,
            ],
            [
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_COMP_NEAR_NEWL3B as i32 as THR_MODES,
                THR_COMP_NEAR_NEWL3A2 as i32 as THR_MODES,
                THR_COMP_NEAR_NEWL3A as i32 as THR_MODES,
            ],
            [
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_COMP_NEAR_NEWGB as i32 as THR_MODES,
                THR_COMP_NEAR_NEWGA2 as i32 as THR_MODES,
                THR_COMP_NEAR_NEWGA as i32 as THR_MODES,
            ],
            [
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_COMP_NEAR_NEWBA as i32 as THR_MODES,
            ],
            [
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
            ],
            [
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
            ],
        ],
        [
            [
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
            ],
            [
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_COMP_NEW_NEARLL2 as i32 as THR_MODES,
                THR_COMP_NEW_NEARLL3 as i32 as THR_MODES,
                THR_COMP_NEW_NEARLG as i32 as THR_MODES,
                THR_COMP_NEW_NEARLB as i32 as THR_MODES,
                THR_COMP_NEW_NEARLA2 as i32 as THR_MODES,
                THR_COMP_NEW_NEARLA as i32 as THR_MODES,
            ],
            [
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_COMP_NEW_NEARL2B as i32 as THR_MODES,
                THR_COMP_NEW_NEARL2A2 as i32 as THR_MODES,
                THR_COMP_NEW_NEARL2A as i32 as THR_MODES,
            ],
            [
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_COMP_NEW_NEARL3B as i32 as THR_MODES,
                THR_COMP_NEW_NEARL3A2 as i32 as THR_MODES,
                THR_COMP_NEW_NEARL3A as i32 as THR_MODES,
            ],
            [
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_COMP_NEW_NEARGB as i32 as THR_MODES,
                THR_COMP_NEW_NEARGA2 as i32 as THR_MODES,
                THR_COMP_NEW_NEARGA as i32 as THR_MODES,
            ],
            [
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_COMP_NEW_NEARBA as i32 as THR_MODES,
            ],
            [
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
            ],
            [
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
            ],
        ],
        [
            [
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
            ],
            [
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_COMP_GLOBAL_GLOBALLL2 as i32 as THR_MODES,
                THR_COMP_GLOBAL_GLOBALLL3 as i32 as THR_MODES,
                THR_COMP_GLOBAL_GLOBALLG as i32 as THR_MODES,
                THR_COMP_GLOBAL_GLOBALLB as i32 as THR_MODES,
                THR_COMP_GLOBAL_GLOBALLA2 as i32 as THR_MODES,
                THR_COMP_GLOBAL_GLOBALLA as i32 as THR_MODES,
            ],
            [
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_COMP_GLOBAL_GLOBALL2B as i32 as THR_MODES,
                THR_COMP_GLOBAL_GLOBALL2A2 as i32 as THR_MODES,
                THR_COMP_GLOBAL_GLOBALL2A as i32 as THR_MODES,
            ],
            [
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_COMP_GLOBAL_GLOBALL3B as i32 as THR_MODES,
                THR_COMP_GLOBAL_GLOBALL3A2 as i32 as THR_MODES,
                THR_COMP_GLOBAL_GLOBALL3A as i32 as THR_MODES,
            ],
            [
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_COMP_GLOBAL_GLOBALGB as i32 as THR_MODES,
                THR_COMP_GLOBAL_GLOBALGA2 as i32 as THR_MODES,
                THR_COMP_GLOBAL_GLOBALGA as i32 as THR_MODES,
            ],
            [
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_COMP_GLOBAL_GLOBALBA as i32 as THR_MODES,
            ],
            [
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
            ],
            [
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
            ],
        ],
        [
            [
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
            ],
            [
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_COMP_NEW_NEWLL2 as i32 as THR_MODES,
                THR_COMP_NEW_NEWLL3 as i32 as THR_MODES,
                THR_COMP_NEW_NEWLG as i32 as THR_MODES,
                THR_COMP_NEW_NEWLB as i32 as THR_MODES,
                THR_COMP_NEW_NEWLA2 as i32 as THR_MODES,
                THR_COMP_NEW_NEWLA as i32 as THR_MODES,
            ],
            [
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_COMP_NEW_NEWL2B as i32 as THR_MODES,
                THR_COMP_NEW_NEWL2A2 as i32 as THR_MODES,
                THR_COMP_NEW_NEWL2A as i32 as THR_MODES,
            ],
            [
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_COMP_NEW_NEWL3B as i32 as THR_MODES,
                THR_COMP_NEW_NEWL3A2 as i32 as THR_MODES,
                THR_COMP_NEW_NEWL3A as i32 as THR_MODES,
            ],
            [
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_COMP_NEW_NEWGB as i32 as THR_MODES,
                THR_COMP_NEW_NEWGA2 as i32 as THR_MODES,
                THR_COMP_NEW_NEWGA as i32 as THR_MODES,
            ],
            [
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_COMP_NEW_NEWBA as i32 as THR_MODES,
            ],
            [
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
            ],
            [
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
                THR_INVALID as i32 as THR_MODES,
            ],
        ],
    ];

    static mode_threshold_mul_factor: [i32; 256] = [
        10240, 10216, 10192, 10168, 10144, 10120, 10095, 10071, 10047, 10023, 9999, 9975, 9951,
        9927, 9903, 9879, 9854, 9830, 9806, 9782, 9758, 9734, 9710, 9686, 9662, 9638, 9614, 9589,
        9565, 9541, 9517, 9493, 9469, 9445, 9421, 9397, 9373, 9349, 9324, 9300, 9276, 9252, 9228,
        9204, 9180, 9156, 9132, 9108, 9083, 9059, 9035, 9011, 8987, 8963, 8939, 8915, 8891, 8867,
        8843, 8818, 8794, 8770, 8746, 8722, 8698, 8674, 8650, 8626, 8602, 8578, 8553, 8529, 8505,
        8481, 8457, 8433, 8409, 8385, 8361, 8337, 8312, 8288, 8264, 8240, 8216, 8192, 8168, 8144,
        8120, 8096, 8072, 8047, 8023, 7999, 7975, 7951, 7927, 7903, 7879, 7855, 7831, 7806, 7782,
        7758, 7734, 7710, 7686, 7662, 7638, 7614, 7590, 7566, 7541, 7517, 7493, 7469, 7445, 7421,
        7397, 7373, 7349, 7325, 7301, 7276, 7252, 7228, 7204, 7180, 7156, 7132, 7108, 7084, 7060,
        7035, 7011, 6987, 6963, 6939, 6915, 6891, 6867, 6843, 6819, 6795, 6770, 6746, 6722, 6698,
        6674, 6650, 6626, 6602, 6578, 6554, 6530, 6505, 6481, 6457, 6433, 6409, 6385, 6361, 6337,
        6313, 6289, 6264, 6240, 6216, 6192, 6168, 6144, 6120, 6096, 6072, 6048, 6024, 5999, 5975,
        5951, 5927, 5903, 5879, 5855, 5831, 5807, 5783, 5758, 5734, 5710, 5686, 5662, 5638, 5614,
        5590, 5566, 5542, 5518, 5493, 5469, 5445, 5421, 5397, 5373, 5349, 5325, 5301, 5277, 5253,
        5228, 5204, 5180, 5156, 5132, 5108, 5084, 5060, 5036, 5012, 4987, 4963, 4939, 4915, 4891,
        4867, 4843, 4819, 4795, 4771, 4747, 4722, 4698, 4674, 4650, 4626, 4602, 4578, 4554, 4530,
        4506, 4482, 4457, 4433, 4409, 4385, 4361, 4337, 4313, 4289, 4265, 4241, 4216, 4192, 4168,
        4144, 4120, 4096,
    ];
    static av1_default_mode_order: [THR_MODES; 169] = [
        THR_NEARESTMV as i32 as THR_MODES,
        THR_NEARESTL2 as i32 as THR_MODES,
        THR_NEARESTL3 as i32 as THR_MODES,
        THR_NEARESTB as i32 as THR_MODES,
        THR_NEARESTA2 as i32 as THR_MODES,
        THR_NEARESTA as i32 as THR_MODES,
        THR_NEARESTG as i32 as THR_MODES,
        THR_NEWMV as i32 as THR_MODES,
        THR_NEWL2 as i32 as THR_MODES,
        THR_NEWL3 as i32 as THR_MODES,
        THR_NEWB as i32 as THR_MODES,
        THR_NEWA2 as i32 as THR_MODES,
        THR_NEWA as i32 as THR_MODES,
        THR_NEWG as i32 as THR_MODES,
        THR_NEARMV as i32 as THR_MODES,
        THR_NEARL2 as i32 as THR_MODES,
        THR_NEARL3 as i32 as THR_MODES,
        THR_NEARB as i32 as THR_MODES,
        THR_NEARA2 as i32 as THR_MODES,
        THR_NEARA as i32 as THR_MODES,
        THR_NEARG as i32 as THR_MODES,
        THR_GLOBALMV as i32 as THR_MODES,
        THR_GLOBALL2 as i32 as THR_MODES,
        THR_GLOBALL3 as i32 as THR_MODES,
        THR_GLOBALB as i32 as THR_MODES,
        THR_GLOBALA2 as i32 as THR_MODES,
        THR_GLOBALA as i32 as THR_MODES,
        THR_GLOBALG as i32 as THR_MODES,
        THR_COMP_NEAREST_NEARESTLA as i32 as THR_MODES,
        THR_COMP_NEAREST_NEARESTL2A as i32 as THR_MODES,
        THR_COMP_NEAREST_NEARESTL3A as i32 as THR_MODES,
        THR_COMP_NEAREST_NEARESTGA as i32 as THR_MODES,
        THR_COMP_NEAREST_NEARESTLB as i32 as THR_MODES,
        THR_COMP_NEAREST_NEARESTL2B as i32 as THR_MODES,
        THR_COMP_NEAREST_NEARESTL3B as i32 as THR_MODES,
        THR_COMP_NEAREST_NEARESTGB as i32 as THR_MODES,
        THR_COMP_NEAREST_NEARESTLA2 as i32 as THR_MODES,
        THR_COMP_NEAREST_NEARESTL2A2 as i32 as THR_MODES,
        THR_COMP_NEAREST_NEARESTL3A2 as i32 as THR_MODES,
        THR_COMP_NEAREST_NEARESTGA2 as i32 as THR_MODES,
        THR_COMP_NEAREST_NEARESTLL2 as i32 as THR_MODES,
        THR_COMP_NEAREST_NEARESTLL3 as i32 as THR_MODES,
        THR_COMP_NEAREST_NEARESTLG as i32 as THR_MODES,
        THR_COMP_NEAREST_NEARESTBA as i32 as THR_MODES,
        THR_COMP_NEAR_NEARLB as i32 as THR_MODES,
        THR_COMP_NEW_NEWLB as i32 as THR_MODES,
        THR_COMP_NEW_NEARESTLB as i32 as THR_MODES,
        THR_COMP_NEAREST_NEWLB as i32 as THR_MODES,
        THR_COMP_NEW_NEARLB as i32 as THR_MODES,
        THR_COMP_NEAR_NEWLB as i32 as THR_MODES,
        THR_COMP_GLOBAL_GLOBALLB as i32 as THR_MODES,
        THR_COMP_NEAR_NEARLA as i32 as THR_MODES,
        THR_COMP_NEW_NEWLA as i32 as THR_MODES,
        THR_COMP_NEW_NEARESTLA as i32 as THR_MODES,
        THR_COMP_NEAREST_NEWLA as i32 as THR_MODES,
        THR_COMP_NEW_NEARLA as i32 as THR_MODES,
        THR_COMP_NEAR_NEWLA as i32 as THR_MODES,
        THR_COMP_GLOBAL_GLOBALLA as i32 as THR_MODES,
        THR_COMP_NEAR_NEARL2A as i32 as THR_MODES,
        THR_COMP_NEW_NEWL2A as i32 as THR_MODES,
        THR_COMP_NEW_NEARESTL2A as i32 as THR_MODES,
        THR_COMP_NEAREST_NEWL2A as i32 as THR_MODES,
        THR_COMP_NEW_NEARL2A as i32 as THR_MODES,
        THR_COMP_NEAR_NEWL2A as i32 as THR_MODES,
        THR_COMP_GLOBAL_GLOBALL2A as i32 as THR_MODES,
        THR_COMP_NEAR_NEARL3A as i32 as THR_MODES,
        THR_COMP_NEW_NEWL3A as i32 as THR_MODES,
        THR_COMP_NEW_NEARESTL3A as i32 as THR_MODES,
        THR_COMP_NEAREST_NEWL3A as i32 as THR_MODES,
        THR_COMP_NEW_NEARL3A as i32 as THR_MODES,
        THR_COMP_NEAR_NEWL3A as i32 as THR_MODES,
        THR_COMP_GLOBAL_GLOBALL3A as i32 as THR_MODES,
        THR_COMP_NEAR_NEARGA as i32 as THR_MODES,
        THR_COMP_NEW_NEWGA as i32 as THR_MODES,
        THR_COMP_NEW_NEARESTGA as i32 as THR_MODES,
        THR_COMP_NEAREST_NEWGA as i32 as THR_MODES,
        THR_COMP_NEW_NEARGA as i32 as THR_MODES,
        THR_COMP_NEAR_NEWGA as i32 as THR_MODES,
        THR_COMP_GLOBAL_GLOBALGA as i32 as THR_MODES,
        THR_COMP_NEAR_NEARL2B as i32 as THR_MODES,
        THR_COMP_NEW_NEWL2B as i32 as THR_MODES,
        THR_COMP_NEW_NEARESTL2B as i32 as THR_MODES,
        THR_COMP_NEAREST_NEWL2B as i32 as THR_MODES,
        THR_COMP_NEW_NEARL2B as i32 as THR_MODES,
        THR_COMP_NEAR_NEWL2B as i32 as THR_MODES,
        THR_COMP_GLOBAL_GLOBALL2B as i32 as THR_MODES,
        THR_COMP_NEAR_NEARL3B as i32 as THR_MODES,
        THR_COMP_NEW_NEWL3B as i32 as THR_MODES,
        THR_COMP_NEW_NEARESTL3B as i32 as THR_MODES,
        THR_COMP_NEAREST_NEWL3B as i32 as THR_MODES,
        THR_COMP_NEW_NEARL3B as i32 as THR_MODES,
        THR_COMP_NEAR_NEWL3B as i32 as THR_MODES,
        THR_COMP_GLOBAL_GLOBALL3B as i32 as THR_MODES,
        THR_COMP_NEAR_NEARGB as i32 as THR_MODES,
        THR_COMP_NEW_NEWGB as i32 as THR_MODES,
        THR_COMP_NEW_NEARESTGB as i32 as THR_MODES,
        THR_COMP_NEAREST_NEWGB as i32 as THR_MODES,
        THR_COMP_NEW_NEARGB as i32 as THR_MODES,
        THR_COMP_NEAR_NEWGB as i32 as THR_MODES,
        THR_COMP_GLOBAL_GLOBALGB as i32 as THR_MODES,
        THR_COMP_NEAR_NEARLA2 as i32 as THR_MODES,
        THR_COMP_NEW_NEWLA2 as i32 as THR_MODES,
        THR_COMP_NEW_NEARESTLA2 as i32 as THR_MODES,
        THR_COMP_NEAREST_NEWLA2 as i32 as THR_MODES,
        THR_COMP_NEW_NEARLA2 as i32 as THR_MODES,
        THR_COMP_NEAR_NEWLA2 as i32 as THR_MODES,
        THR_COMP_GLOBAL_GLOBALLA2 as i32 as THR_MODES,
        THR_COMP_NEAR_NEARL2A2 as i32 as THR_MODES,
        THR_COMP_NEW_NEWL2A2 as i32 as THR_MODES,
        THR_COMP_NEW_NEARESTL2A2 as i32 as THR_MODES,
        THR_COMP_NEAREST_NEWL2A2 as i32 as THR_MODES,
        THR_COMP_NEW_NEARL2A2 as i32 as THR_MODES,
        THR_COMP_NEAR_NEWL2A2 as i32 as THR_MODES,
        THR_COMP_GLOBAL_GLOBALL2A2 as i32 as THR_MODES,
        THR_COMP_NEAR_NEARL3A2 as i32 as THR_MODES,
        THR_COMP_NEW_NEWL3A2 as i32 as THR_MODES,
        THR_COMP_NEW_NEARESTL3A2 as i32 as THR_MODES,
        THR_COMP_NEAREST_NEWL3A2 as i32 as THR_MODES,
        THR_COMP_NEW_NEARL3A2 as i32 as THR_MODES,
        THR_COMP_NEAR_NEWL3A2 as i32 as THR_MODES,
        THR_COMP_GLOBAL_GLOBALL3A2 as i32 as THR_MODES,
        THR_COMP_NEAR_NEARGA2 as i32 as THR_MODES,
        THR_COMP_NEW_NEWGA2 as i32 as THR_MODES,
        THR_COMP_NEW_NEARESTGA2 as i32 as THR_MODES,
        THR_COMP_NEAREST_NEWGA2 as i32 as THR_MODES,
        THR_COMP_NEW_NEARGA2 as i32 as THR_MODES,
        THR_COMP_NEAR_NEWGA2 as i32 as THR_MODES,
        THR_COMP_GLOBAL_GLOBALGA2 as i32 as THR_MODES,
        THR_COMP_NEAR_NEARLL2 as i32 as THR_MODES,
        THR_COMP_NEW_NEWLL2 as i32 as THR_MODES,
        THR_COMP_NEW_NEARESTLL2 as i32 as THR_MODES,
        THR_COMP_NEAREST_NEWLL2 as i32 as THR_MODES,
        THR_COMP_NEW_NEARLL2 as i32 as THR_MODES,
        THR_COMP_NEAR_NEWLL2 as i32 as THR_MODES,
        THR_COMP_GLOBAL_GLOBALLL2 as i32 as THR_MODES,
        THR_COMP_NEAR_NEARLL3 as i32 as THR_MODES,
        THR_COMP_NEW_NEWLL3 as i32 as THR_MODES,
        THR_COMP_NEW_NEARESTLL3 as i32 as THR_MODES,
        THR_COMP_NEAREST_NEWLL3 as i32 as THR_MODES,
        THR_COMP_NEW_NEARLL3 as i32 as THR_MODES,
        THR_COMP_NEAR_NEWLL3 as i32 as THR_MODES,
        THR_COMP_GLOBAL_GLOBALLL3 as i32 as THR_MODES,
        THR_COMP_NEAR_NEARLG as i32 as THR_MODES,
        THR_COMP_NEW_NEWLG as i32 as THR_MODES,
        THR_COMP_NEW_NEARESTLG as i32 as THR_MODES,
        THR_COMP_NEAREST_NEWLG as i32 as THR_MODES,
        THR_COMP_NEW_NEARLG as i32 as THR_MODES,
        THR_COMP_NEAR_NEWLG as i32 as THR_MODES,
        THR_COMP_GLOBAL_GLOBALLG as i32 as THR_MODES,
        THR_COMP_NEAR_NEARBA as i32 as THR_MODES,
        THR_COMP_NEW_NEWBA as i32 as THR_MODES,
        THR_COMP_NEW_NEARESTBA as i32 as THR_MODES,
        THR_COMP_NEAREST_NEWBA as i32 as THR_MODES,
        THR_COMP_NEW_NEARBA as i32 as THR_MODES,
        THR_COMP_NEAR_NEWBA as i32 as THR_MODES,
        THR_COMP_GLOBAL_GLOBALBA as i32 as THR_MODES,
        THR_DC as i32 as THR_MODES,
        THR_PAETH as i32 as THR_MODES,
        THR_SMOOTH as i32 as THR_MODES,
        THR_SMOOTH_V as i32 as THR_MODES,
        THR_SMOOTH_H as i32 as THR_MODES,
        THR_H_PRED as i32 as THR_MODES,
        THR_V_PRED as i32 as THR_MODES,
        THR_D135_PRED as i32 as THR_MODES,
        THR_D203_PRED as i32 as THR_MODES,
        THR_D157_PRED as i32 as THR_MODES,
        THR_D67_PRED as i32 as THR_MODES,
        THR_D113_PRED as i32 as THR_MODES,
        THR_D45_PRED as i32 as THR_MODES,
    ];

    static reduced_ref_combos: [[MV_REFERENCE_FRAME; 2]; 16] = [
        [
            LAST_FRAME as i32 as MV_REFERENCE_FRAME,
            NONE_FRAME as i32 as MV_REFERENCE_FRAME,
        ],
        [
            ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            NONE_FRAME as i32 as MV_REFERENCE_FRAME,
        ],
        [
            LAST_FRAME as i32 as MV_REFERENCE_FRAME,
            ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
        ],
        [
            GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
            NONE_FRAME as i32 as MV_REFERENCE_FRAME,
        ],
        [
            INTRA_FRAME as i32 as MV_REFERENCE_FRAME,
            NONE_FRAME as i32 as MV_REFERENCE_FRAME,
        ],
        [
            GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
            ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
        ],
        [
            LAST_FRAME as i32 as MV_REFERENCE_FRAME,
            GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
        ],
        [
            LAST_FRAME as i32 as MV_REFERENCE_FRAME,
            INTRA_FRAME as i32 as MV_REFERENCE_FRAME,
        ],
        [
            LAST_FRAME as i32 as MV_REFERENCE_FRAME,
            BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
        ],
        [
            LAST_FRAME as i32 as MV_REFERENCE_FRAME,
            LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
        ],
        [
            GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
            BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
        ],
        [
            GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
            INTRA_FRAME as i32 as MV_REFERENCE_FRAME,
        ],
        [
            BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
            NONE_FRAME as i32 as MV_REFERENCE_FRAME,
        ],
        [
            BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
        ],
        [
            ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            INTRA_FRAME as i32 as MV_REFERENCE_FRAME,
        ],
        [
            BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
            INTRA_FRAME as i32 as MV_REFERENCE_FRAME,
        ],
    ];

    pub(super) static NUM_WINNER_MOTION_MODES: [u32; 3] = [0, 10, 3];

    pub(super) static FILTERS_REF_SET: [InterpFilters; 3] = [
        InterpFilters {
            y_filter: EIGHTTAP_REGULAR as u16,
            x_filter: EIGHTTAP_REGULAR as u16,
        },
        InterpFilters {
            y_filter: EIGHTTAP_SMOOTH as u16,
            x_filter: EIGHTTAP_SMOOTH as u16,
        },
        InterpFilters {
            y_filter: MULTITAP_SHARP as u16,
            x_filter: MULTITAP_SHARP as u16,
        },
    ];

    static TPL_INTER_MODE_PRUNE_MUL_FACTOR: [[i32; 4]; 3] =
        [[6, 6, 6, 4], [6, 4, 4, 4], [5, 4, 4, 4]];

    pub(super) const ZERO_RD_STATS: RD_STATS = RD_STATS {
        rate: 0,
        zero_rate: 0,
        dist: 0,
        rdcost: 0,
        sse: 0,
        skip_txfm: 0,
    };

    pub(super) const ZERO_BUF_2D: buf_2d = buf_2d {
        buf: ::core::ptr::null_mut(),
        buf0: ::core::ptr::null_mut(),
        width: 0,
        height: 0,
        stride: 0,
    };

    pub(super) const ZERO_INTERP_FILTER_STATS: INTERPOLATION_FILTER_STATS =
        INTERPOLATION_FILTER_STATS {
            filters: int_interpfilters { as_int: 0 },
            mv: [int_mv { as_int: 0 }; 2],
            ref_frames: [0; 2],
            comp_type: 0,
            compound_idx: 0,
            rd: 0,
            pred_sse: 0,
        };

    pub(super) const ZERO_MBMI: MB_MODE_INFO = MB_MODE_INFO {
        bsize: BLOCK_4X4,
        partition: 0,
        mode: 0,
        uv_mode: 0,
        current_qindex: 0,
        mv: [int_mv { as_int: 0 }; 2],
        ref_frame: [0; 2],
        interp_filters: int_interpfilters { as_int: 0 },
        motion_mode: 0,
        num_proj_ref: 0,
        overlappable_neighbors: 0,
        wm_params: WarpedMotionParams {
            wmmat: [0; 6],
            alpha: 0,
            beta: 0,
            gamma: 0,
            delta: 0,
            wmtype: 0,
            invalid: 0,
        },
        interintra_mode: 0,
        interintra_wedge_index: 0,
        interinter_comp: INTERINTER_COMPOUND_DATA {
            seg_mask: ::core::ptr::null_mut(),
            wedge_index: 0,
            wedge_sign: 0,
            mask_type: 0,
            type_0: 0,
        },
        angle_delta: [0; 2],
        filter_intra_mode_info: FILTER_INTRA_MODE_INFO {
            filter_intra_mode: 0,
            use_filter_intra: 0,
        },
        cfl_alpha_signs: 0,
        cfl_alpha_idx: 0,
        palette_mode_info: PALETTE_MODE_INFO {
            palette_colors: [0; 24],
            palette_size: [0; 2],
        },
        skip_txfm: 0,
        tx_size: 0,
        inter_tx_size: [0; 16],
        delta_lf_from_base: 0,
        delta_lf: [0; 4],
        segment_id_seg_id_predicted_ref_mv_idx_skip_mode_use_intrabc_comp_group_idx_compound_idx_use_wedge_interintra_cdef_strength: [0; 2],
        c2rust_padding: [0; 7],
    };

    pub(super) const ZERO_SINGLE_STATE: SingleInterModeState = SingleInterModeState {
        rd: i64::MAX,
        ref_frame: NONE_FRAME as MV_REFERENCE_FRAME,
        valid: 0,
    };

    pub(super) const ZERO_INTRA_SEARCH_STATE: IntraModeSearchState = IntraModeSearchState {
        best_intra_mode: 0,
        skip_intra_modes: 0,
        directional_mode_skip_mask: [0; 13],
        dir_mode_skip_mask_ready: 0,
        rate_uv_intra: i32::MAX,
        rate_uv_tokenonly: 0,
        dist_uvs: 0,
        skip_uvs: 0,
        mode_uv: 0,
        pmi_uv: PALETTE_MODE_INFO {
            palette_colors: [0; 24],
            palette_size: [0; 2],
        },
        uv_angle_delta: 0,
    };

    pub(super) const ZERO_MOTION_MODE_CAND: motion_mode_candidate = motion_mode_candidate {
        mbmi: ZERO_MBMI,
        rate_mv: 0,
        rate2_nocoeff: 0,
        skip_motion_mode: 0,
        rd_cost: i64::MAX,
    };

    pub(super) const ZERO_INTER_MODE_INFO: inter_mode_info = inter_mode_info {
        drl_cost: 0,
        full_search_mv: int_mv { as_int: 0 },
        full_mv_rate: 0,
        full_mv_bestsme: 0,
        skip: 0,
    };

    pub(super) const fn default_handle_inter_mode_args() -> HandleInterModeArgs {
        HandleInterModeArgs {
            above_pred_buf: [::core::ptr::null_mut(); 3],
            above_pred_stride: [MAX_SB_SIZE; 3],
            left_pred_buf: [::core::ptr::null_mut(); 3],
            left_pred_stride: [MAX_SB_SIZE >> 1; 3],
            single_newmv: ::core::ptr::null_mut(),
            single_newmv_rate: ::core::ptr::null_mut(),
            single_newmv_valid: ::core::ptr::null_mut(),
            modelled_rd: ::core::ptr::null_mut(),
            ref_frame_cost: i32::MAX,
            single_comp_cost: i32::MAX,
            simple_rd: ::core::ptr::null_mut(),
            skip_motion_mode: 0,
            skip_ifs: false,
            inter_intra_mode: ::core::ptr::null_mut(),
            interp_filter_stats: [ZERO_INTERP_FILTER_STATS; 128],
            start_mv_stack: [fullpel_mv { row: 0, col: 0 }; 6],
            ref_mv_idx_stack: [0; 6],
            start_mv_cnt: 0,
            interp_filter_stats_idx: 0,
            wedge_index: -1,
            wedge_sign: -1,
            diffwtd_index: -1,
            cmp_mode: [-1; 29],
            best_single_sse_in_refs: [0; 8],
            best_pred_sse: u32::MAX,
        }
    }

    // ---- Basic pure helpers ----

    #[inline]
    pub(super) fn rdcost(rate: i32, dist: i64, rdmult: i32) -> i64 {
        ((rate as i64 * rdmult as i64 + (1 << 9 >> 1) as i64) >> 9)
            + dist * (1 << RDDIV_BITS) as i64
    }

    #[inline]
    pub(super) fn rdcost_i64(rate: i64, dist: i64, rdmult: i32) -> i64 {
        ((rate * rdmult as i64 + (1 << 9 >> 1) as i64) >> 9) + dist * (1 << RDDIV_BITS) as i64
    }

    #[inline]
    pub(super) fn rd_cost_update(mult: i32, rd_cost: &mut RD_STATS) {
        if rd_cost.rate < i32::MAX && rd_cost.dist < i64::MAX && rd_cost.rdcost < i64::MAX {
            rd_cost.rdcost = rdcost(rd_cost.rate, rd_cost.dist, mult);
        } else {
            *rd_cost = invalid_rd_stats();
        }
    }

    #[inline]
    pub(super) fn has_second_ref(mbmi: &MB_MODE_INFO) -> bool {
        mbmi.ref_frame[1] as i32 > INTRA_FRAME as i32
    }

    #[inline]
    pub(super) fn is_inter_block(mbmi: &MB_MODE_INFO) -> bool {
        mbmi.use_intrabc() != 0 || mbmi.ref_frame[0] as i32 > INTRA_FRAME as i32
    }

    #[inline]
    pub(super) fn is_interintra_allowed(mbmi: &MB_MODE_INFO) -> bool {
        is_interintra_allowed_bsize(mbmi.bsize) != 0
            && is_interintra_allowed_mode(mbmi.mode) != 0
            && mbmi.ref_frame[0] as i32 > INTRA_FRAME as i32
            && mbmi.ref_frame[1] as i32 <= INTRA_FRAME as i32
    }

    #[inline]
    pub(super) fn ref_frame_type(rf: [MV_REFERENCE_FRAME; 2]) -> i8 {
        if rf[1] as i32 > INTRA_FRAME as i32 {
            if !((rf[0] as i32) < BWDREF_FRAME as i32 && rf[1] as i32 >= BWDREF_FRAME as i32) {
                let mut ref_idx = 0i32;
                while ref_idx < TOTAL_UNIDIR_COMP_REFS as i32 {
                    if rf[0] as i32 == comp_ref0(ref_idx) as i32
                        && rf[1] as i32 == comp_ref1(ref_idx) as i32
                    {
                        let idx = REF_FRAMES as i32 + FWD_REFS as i32 * BWD_REFS as i32 + ref_idx;
                        c_assert!(
                            idx < REF_FRAMES as i32
                                + (FWD_REFS as i32 * BWD_REFS as i32
                                    + TOTAL_UNIDIR_COMP_REFS as i32),
                            c"(REF_FRAMES + FWD_REFS * BWD_REFS + uni_comp_ref_idx) < MODE_CTX_REF_FRAMES",
                            c"upstream/aom/av1/common/mvref_common.h",
                            118,
                            c"av1_ref_frame_type"
                        );
                        return idx as i8;
                    }
                    ref_idx += 1;
                }
            }
            return (REF_FRAMES as i32
                + (rf[0] as i32 - LAST_FRAME as i32)
                + (rf[1] as i32 - BWDREF_FRAME as i32) * FWD_REFS as i32) as i8;
        }
        rf[0]
    }

    #[inline]
    pub(super) fn set_ref_frame(ref_frame_type: MV_REFERENCE_FRAME) -> [MV_REFERENCE_FRAME; 2] {
        if ref_frame_type as i32 >= REF_FRAMES as i32 {
            ref_frame_map[(ref_frame_type as i32 - REF_FRAMES as i32) as usize]
        } else {
            c_assert!(
                ref_frame_type as i32 > NONE_FRAME as i32,
                c"ref_frame_type > NONE_FRAME",
                c"upstream/aom/av1/common/mvref_common.h",
                158,
                c"av1_set_ref_frame"
            );
            [ref_frame_type, NONE_FRAME as MV_REFERENCE_FRAME]
        }
    }

    #[inline]
    pub(super) fn mode_context_analyzer(
        mode_context: &[i16; 29],
        rf: [MV_REFERENCE_FRAME; 2],
    ) -> i16 {
        let rft = ref_frame_type(rf) as usize;
        let ctx = mode_context[rft];
        if rf[1] as i32 <= INTRA_FRAME as i32 {
            return ctx;
        }
        let newmv_ctx = (ctx as i32 & NEWMV_CTX_MASK).min(4) as usize;
        let refmv_ctx = ((ctx as i32 >> REFMV_OFFSET) & REFMV_CTX_MASK) as usize;
        compound_mode_ctx_map[refmv_ctx >> 1][newmv_ctx] as i16
    }

    #[inline]
    pub(super) fn drl_ctx(ref_mv_weight: &[u16; 4], ref_idx: usize) -> usize {
        let w0 = ref_mv_weight[ref_idx] as i32;
        let w1 = ref_mv_weight[ref_idx + 1] as i32;
        if w0 >= REF_CAT_LEVEL && w1 >= REF_CAT_LEVEL {
            0
        } else if w0 >= REF_CAT_LEVEL && w1 < REF_CAT_LEVEL {
            1
        } else if w0 < REF_CAT_LEVEL && w1 < REF_CAT_LEVEL {
            2
        } else {
            0
        }
    }

    #[inline]
    pub(super) fn get_txfm_rd_gate_level(
        is_masked_compound_enabled: bool,
        txfm_rd_gate_level: &[i32; 3],
        bsize: BLOCK_SIZE,
        tx_search_case: TX_SEARCH_CASE,
        eval_motion_mode: i32,
    ) -> i32 {
        c_assert!(
            (tx_search_case as i32) < TX_SEARCH_CASES as i32,
            c"tx_search_case < TX_SEARCH_CASES",
            c"upstream/aom/av1/encoder/rdopt_utils.h",
            891,
            c"get_txfm_rd_gate_level"
        );
        if tx_search_case as i32 == TX_SEARCH_MOTION_MODE as i32
            && eval_motion_mode == 0
            && num_pels_log2_lookup[bsize as usize] as i32 > 8
        {
            txfm_rd_gate_level[TX_SEARCH_MOTION_MODE as usize]
        } else if tx_search_case as i32 == TX_SEARCH_COMP_TYPE_MODE as i32
            && is_masked_compound_enabled
        {
            txfm_rd_gate_level[TX_SEARCH_COMP_TYPE_MODE as usize]
        } else {
            txfm_rd_gate_level[TX_SEARCH_DEFAULT as usize]
        }
    }

    #[inline]
    pub(super) fn coded_to_superres_mi(mi_col: i32, denom: i32) -> i32 {
        (mi_col * denom + SCALE_NUMERATOR / 2) / SCALE_NUMERATOR
    }

    #[inline]
    pub(super) fn encoder_get_relative_dist(a: i32, b: i32) -> i32 {
        c_assert!(
            a >= 0 && b >= 0,
            c"a >= 0 && b >= 0",
            c"upstream/aom/av1/encoder/rdopt.h",
            174,
            c"av1_encoder_get_relative_dist"
        );
        a - b
    }

    pub(super) fn get_prediction_mode_idx(
        this_mode: PREDICTION_MODE,
        ref_frame: MV_REFERENCE_FRAME,
        second_ref_frame: MV_REFERENCE_FRAME,
    ) -> THR_MODES {
        if (this_mode as i32) < INTRA_MODE_END as i32 {
            c_assert!(
                ref_frame as i32 == INTRA_FRAME as i32,
                c"ref_frame == INTRA_FRAME",
                c"upstream/aom/av1/encoder/rdopt_utils.h",
                276,
                c"get_prediction_mode_idx"
            );
            c_assert!(
                second_ref_frame as i32 == NONE_FRAME as i32,
                c"second_ref_frame == NONE_FRAME",
                c"upstream/aom/av1/encoder/rdopt_utils.h",
                277,
                c"get_prediction_mode_idx"
            );
            return intra_to_mode_idx[(this_mode as i32 - INTRA_MODE_START as i32) as usize];
        }
        if this_mode as i32 >= SINGLE_INTER_MODE_START as i32
            && (this_mode as i32) < SINGLE_INTER_MODE_END as i32
        {
            c_assert!(
                ref_frame as i32 > INTRA_FRAME as i32 && ref_frame as i32 <= ALTREF_FRAME as i32,
                c"(ref_frame > INTRA_FRAME) && (ref_frame <= ALTREF_FRAME)",
                c"upstream/aom/av1/encoder/rdopt_utils.h",
                282,
                c"get_prediction_mode_idx"
            );
            return single_inter_to_mode_idx
                [(this_mode as i32 - SINGLE_INTER_MODE_START as i32) as usize][ref_frame as usize];
        }
        if this_mode as i32 >= COMP_INTER_MODE_START as i32
            && (this_mode as i32) < COMP_INTER_MODE_END as i32
            && second_ref_frame as i32 != NONE_FRAME as i32
        {
            c_assert!(
                ref_frame as i32 > INTRA_FRAME as i32 && ref_frame as i32 <= ALTREF_FRAME as i32,
                c"(ref_frame > INTRA_FRAME) && (ref_frame <= ALTREF_FRAME)",
                c"upstream/aom/av1/encoder/rdopt_utils.h",
                288,
                c"get_prediction_mode_idx"
            );
            c_assert!(
                second_ref_frame as i32 > INTRA_FRAME as i32
                    && second_ref_frame as i32 <= ALTREF_FRAME as i32,
                c"(second_ref_frame > INTRA_FRAME) && (second_ref_frame <= ALTREF_FRAME)",
                c"upstream/aom/av1/encoder/rdopt_utils.h",
                290,
                c"get_prediction_mode_idx"
            );
            return comp_inter_to_mode_idx
                [(this_mode as i32 - COMP_INTER_MODE_START as i32) as usize][ref_frame as usize]
                [second_ref_frame as usize];
        }
        c_assert!(
            false,
            c"0",
            c"upstream/aom/av1/encoder/rdopt_utils.h",
            294,
            c"get_prediction_mode_idx"
        );
        THR_INVALID as THR_MODES
    }

    #[inline]
    pub(super) fn inter_mode_data_block_idx(bsize: BLOCK_SIZE) -> i32 {
        if matches!(
            bsize,
            BLOCK_4X4 | BLOCK_4X8 | BLOCK_8X4 | BLOCK_4X16 | BLOCK_16X4
        ) {
            -1
        } else {
            1
        }
    }

    #[inline]
    pub(super) fn conditional_skipintra(
        mode: PREDICTION_MODE,
        best_intra_mode: PREDICTION_MODE,
    ) -> i32 {
        let m = mode as i32;
        let b = best_intra_mode as i32;
        if (m == D113_PRED as i32 && b != V_PRED as i32 && b != D135_PRED as i32)
            || (m == D67_PRED as i32 && b != V_PRED as i32 && b != D45_PRED as i32)
            || (m == D203_PRED as i32 && b != H_PRED as i32 && b != D45_PRED as i32)
            || (m == D157_PRED as i32 && b != H_PRED as i32 && b != D135_PRED as i32)
        {
            1
        } else {
            0
        }
    }

    #[inline]
    pub(super) fn get_single_mode(this_mode: PREDICTION_MODE, ref_idx: i32) -> PREDICTION_MODE {
        if ref_idx != 0 {
            compound_ref1_mode(this_mode)
        } else {
            compound_ref0_mode(this_mode)
        }
    }

    #[inline]
    pub(super) fn prune_ref_mv_idx_using_qindex(
        reduce_inter_modes: i32,
        qindex: i32,
        ref_mv_idx: i32,
    ) -> i32 {
        if reduce_inter_modes >= 3 {
            return 1;
        }
        c_assert!(
            reduce_inter_modes == 2,
            c"reduce_inter_modes == 2",
            c"upstream/aom/av1/encoder/rdopt.c",
            2084,
            c"prune_ref_mv_idx_using_qindex"
        );
        let min_prune_ref_mv_idx = qindex * 3 / QINDEX_RANGE + 1;
        i32::from(ref_mv_idx >= min_prune_ref_mv_idx)
    }

    #[inline]
    pub(super) fn mask_set_bit(mask: &mut i32, index: i32) {
        *mask |= 1 << index;
    }

    #[inline]
    pub(super) fn mask_check_bit(mask: i32, index: i32) -> bool {
        ((mask >> index) & 0x1) != 0
    }

    // ---- DSP / RTCD scalar cores ----

    pub(super) fn get_horver_correlation_full(
        diff: &[i16],
        stride: usize,
        width: usize,
        height: usize,
    ) -> (f32, f32) {
        let first_row = &diff[..width];
        let d0 = first_row[0] as i64;
        let d0_sq = (first_row[0] as i32 * first_row[0] as i32) as i64;

        let mut x_sum = d0;
        let mut x2_sum = d0_sq;
        let mut xy_sum = 0i64;
        let mut xz_sum = 0i64;
        let mut x_firstrow = d0;
        let mut x2_firstrow = d0_sq;
        let mut x_firstcol = d0;
        let mut x2_firstcol = d0_sq;

        for j in 1..width {
            let x = first_row[j] as i32;
            let y = first_row[j - 1] as i32;
            x_sum += x as i64;
            x_firstrow += x as i64;
            x2_sum += (x * x) as i64;
            x2_firstrow += (x * x) as i64;
            xy_sum += (x * y) as i64;
        }

        for i in 1..height {
            let x = diff[i * stride] as i32;
            let z = diff[(i - 1) * stride] as i32;
            x_sum += x as i64;
            x_firstcol += x as i64;
            x2_sum += (x * x) as i64;
            x2_firstcol += (x * x) as i64;
            xz_sum += (x * z) as i64;
        }

        for i in 1..height {
            let cur = &diff[i * stride..i * stride + width];
            let prev = &diff[(i - 1) * stride..(i - 1) * stride + width];
            for j in 1..width {
                let x = cur[j] as i32;
                let y = cur[j - 1] as i32;
                let z = prev[j] as i32;
                x_sum += x as i64;
                x2_sum += (x * x) as i64;
                xy_sum += (x * y) as i64;
                xz_sum += (x * z) as i64;
            }
        }

        let mut x_finalrow = 0i64;
        let mut x2_finalrow = 0i64;
        let last_row = &diff[(height - 1) * stride..(height - 1) * stride + width];
        for &v in last_row {
            let vi = v as i32;
            x_finalrow += vi as i64;
            x2_finalrow += (vi * vi) as i64;
        }

        let mut x_finalcol = 0i64;
        let mut x2_finalcol = 0i64;
        for i in 0..height {
            let vi = diff[i * stride + width - 1] as i32;
            x_finalcol += vi as i64;
            x2_finalcol += (vi * vi) as i64;
        }

        let xhor_sum = x_sum - x_finalcol;
        let xver_sum = x_sum - x_finalrow;
        let y_sum = x_sum - x_firstcol;
        let z_sum = x_sum - x_firstrow;
        let x2hor_sum = x2_sum - x2_finalcol;
        let x2ver_sum = x2_sum - x2_finalrow;
        let y2_sum = x2_sum - x2_firstcol;
        let z2_sum = x2_sum - x2_firstrow;

        let num_hor = (height as i32 * (width as i32 - 1)) as f32;
        let num_ver = ((height as i32 - 1) * width as i32) as f32;

        let xhor_var_n = x2hor_sum as f32 - (xhor_sum * xhor_sum) as f32 / num_hor;
        let xver_var_n = x2ver_sum as f32 - (xver_sum * xver_sum) as f32 / num_ver;
        let y_var_n = y2_sum as f32 - (y_sum * y_sum) as f32 / num_hor;
        let z_var_n = z2_sum as f32 - (z_sum * z_sum) as f32 / num_ver;
        let xy_var_n = xy_sum as f32 - (xhor_sum * y_sum) as f32 / num_hor;
        let xz_var_n = xz_sum as f32 - (xver_sum * z_sum) as f32 / num_ver;

        let hcorr = if xhor_var_n > 0.0f32 && y_var_n > 0.0f32 {
            let v = xy_var_n / (xhor_var_n * y_var_n).sqrt();
            if v < 0.0f32 {
                0.0f32
            } else {
                v
            }
        } else {
            1.0f32
        };

        let vcorr = if xver_var_n > 0.0f32 && z_var_n > 0.0f32 {
            let v = xz_var_n / (xver_var_n * z_var_n).sqrt();
            if v < 0.0f32 {
                0.0f32
            } else {
                v
            }
        } else {
            1.0f32
        };

        (hcorr, vcorr)
    }

    #[inline]
    pub(super) fn block_error(coeff: &[tran_low_t], dqcoeff: &[tran_low_t]) -> (i64, i64) {
        let mut error = 0i64;
        let mut sqcoeff = 0i64;
        for (&c, &dq) in coeff.iter().zip(dqcoeff.iter()) {
            let diff = i64::from(c) - i64::from(dq);
            error += diff * diff;
            sqcoeff += i64::from(c) * i64::from(c);
        }
        (error, sqcoeff)
    }

    #[inline]
    pub(super) fn block_error_lp(coeff: &[i16], dqcoeff: &[i16]) -> i64 {
        let mut error = 0i64;
        for (&c, &dq) in coeff.iter().zip(dqcoeff.iter()) {
            let diff = i64::from(c) - i64::from(dq);
            error += diff * diff;
        }
        error
    }

    #[inline]
    pub(super) fn highbd_block_error(
        coeff: &[tran_low_t],
        dqcoeff: &[tran_low_t],
        bd: i32,
    ) -> (i64, i64) {
        let mut error = 0i64;
        let mut sqcoeff = 0i64;
        let shift = 2 * (bd - 8);
        let rounding = (1 << shift >> 1) as i64;
        for (&c, &dq) in coeff.iter().zip(dqcoeff.iter()) {
            let diff = i64::from(c - dq);
            error += diff * diff;
            sqcoeff += i64::from(c) * i64::from(c);
        }
        error = (error + rounding) >> shift;
        sqcoeff = (sqcoeff + rounding) >> shift;
        (error, sqcoeff)
    }

    // ---- OBMC target weighted prediction pure loops ----

    #[inline]
    pub(super) fn init_obmc_wsrc_mask(
        wsrc: &mut [MaybeUninit<i32>],
        mask: &mut [MaybeUninit<i32>],
    ) {
        for slot in wsrc.iter_mut() {
            slot.write(0);
        }
        for slot in mask.iter_mut() {
            slot.write(AOM_BLEND_A64_MAX_ALPHA);
        }
    }

    #[inline]
    pub(super) fn scale_obmc_wsrc_mask(wsrc: &mut [i32], mask: &mut [i32]) {
        for v in wsrc.iter_mut() {
            *v *= AOM_BLEND_A64_MAX_ALPHA;
        }
        for v in mask.iter_mut() {
            *v *= AOM_BLEND_A64_MAX_ALPHA;
        }
    }

    #[inline]
    pub(super) fn calc_target_weighted_pred_above_row_lbd(
        wsrc_row: &mut [i32],
        mask_row: &mut [i32],
        tmp_row: &[u8],
        m0: u8,
    ) {
        let m1 = (AOM_BLEND_A64_MAX_ALPHA - m0 as i32) as u8;
        for ((w, m), &t) in wsrc_row
            .iter_mut()
            .zip(mask_row.iter_mut())
            .zip(tmp_row.iter())
        {
            *w = m1 as i32 * t as i32;
            *m = m0 as i32;
        }
    }

    #[inline]
    pub(super) fn calc_target_weighted_pred_above_row_hbd(
        wsrc_row: &mut [i32],
        mask_row: &mut [i32],
        tmp_row: &[u16],
        m0: u8,
    ) {
        let m1 = (AOM_BLEND_A64_MAX_ALPHA - m0 as i32) as u8;
        for ((w, m), &t) in wsrc_row
            .iter_mut()
            .zip(mask_row.iter_mut())
            .zip(tmp_row.iter())
        {
            *w = m1 as i32 * t as i32;
            *m = m0 as i32;
        }
    }

    #[inline]
    pub(super) fn calc_target_weighted_pred_left_row_lbd(
        wsrc_row: &mut [i32],
        mask_row: &mut [i32],
        tmp_row: &[u8],
        mask1d: &[u8],
    ) {
        for (((w, m), &t), &m0) in wsrc_row
            .iter_mut()
            .zip(mask_row.iter_mut())
            .zip(tmp_row.iter())
            .zip(mask1d.iter())
        {
            let m1 = (AOM_BLEND_A64_MAX_ALPHA - m0 as i32) as u8;
            *w = (*w >> AOM_BLEND_A64_ROUND_BITS) * m0 as i32
                + ((t as i32) << AOM_BLEND_A64_ROUND_BITS) * m1 as i32;
            *m = (*m >> AOM_BLEND_A64_ROUND_BITS) * m0 as i32;
        }
    }

    #[inline]
    pub(super) fn calc_target_weighted_pred_left_row_hbd(
        wsrc_row: &mut [i32],
        mask_row: &mut [i32],
        tmp_row: &[u16],
        mask1d: &[u8],
    ) {
        for (((w, m), &t), &m0) in wsrc_row
            .iter_mut()
            .zip(mask_row.iter_mut())
            .zip(tmp_row.iter())
            .zip(mask1d.iter())
        {
            let m1 = (AOM_BLEND_A64_MAX_ALPHA - m0 as i32) as u8;
            *w = (*w >> AOM_BLEND_A64_ROUND_BITS) * m0 as i32
                + ((t as i32) << AOM_BLEND_A64_ROUND_BITS) * m1 as i32;
            *m = (*m >> AOM_BLEND_A64_ROUND_BITS) * m0 as i32;
        }
    }

    #[inline]
    pub(super) fn finalize_obmc_wsrc_row_lbd(wsrc_row: &mut [i32], src_row: &[u8]) {
        let src_scale = AOM_BLEND_A64_MAX_ALPHA * AOM_BLEND_A64_MAX_ALPHA;
        for (w, &s) in wsrc_row.iter_mut().zip(src_row.iter()) {
            *w = s as i32 * src_scale - *w;
        }
    }

    #[inline]
    pub(super) fn finalize_obmc_wsrc_row_hbd(wsrc_row: &mut [i32], src_row: &[u16]) {
        let src_scale = AOM_BLEND_A64_MAX_ALPHA * AOM_BLEND_A64_MAX_ALPHA;
        for (w, &s) in wsrc_row.iter_mut().zip(src_row.iter()) {
            *w = s as i32 * src_scale - *w;
        }
    }

    // ---- Inter-mode RD model & candidate sorting ----

    #[derive(Copy, Clone)]
    pub(super) struct RdModelFitResult {
        pub dist_mean: f64,
        pub ld_mean: f64,
        pub sse_mean: f64,
        pub sse_sse_mean: f64,
        pub sse_ld_mean: f64,
        pub a: f64,
        pub b: f64,
    }

    #[inline]
    pub(super) fn est_rate_dist(dist_mean: f64, a: f64, b: f64, sse: i64) -> (i32, i64) {
        if (sse as f64) < dist_mean {
            return (0, sse);
        }
        let mut est_dist = dist_mean.round() as i64;
        let est_ld = a * sse as f64 + b;
        let mut est_residue_cost = if est_ld.abs() < 1e-2f64 {
            i32::MAX / 2
        } else {
            let est_residue_cost_dbl = (sse as f64 - dist_mean) / est_ld;
            if est_residue_cost_dbl < 0.0f64 {
                0
            } else {
                let r = est_residue_cost_dbl.round() as i64;
                let cap = (i32::MAX / 2) as i64;
                (if r < cap { r } else { cap }) as i32
            }
        };
        if est_residue_cost <= 0 {
            est_residue_cost = 0;
            est_dist = sse;
        }
        (est_residue_cost, est_dist)
    }

    #[inline]
    pub(super) fn fit_inter_mode_rd_model(
        prev_means: Option<(f64, f64, f64, f64, f64)>,
        num: i32,
        dist_sum: f64,
        ld_sum: f64,
        sse_sum: f64,
        sse_sse_sum: f64,
        sse_ld_sum: f64,
    ) -> RdModelFitResult {
        let num_f = num as f64;
        let (dist_mean, ld_mean, sse_mean, sse_sse_mean, sse_ld_mean) = match prev_means {
            None => (
                dist_sum / num_f,
                ld_sum / num_f,
                sse_sum / num_f,
                sse_sse_sum / num_f,
                sse_ld_sum / num_f,
            ),
            Some((dm, lm, sm, ssm, slm)) => {
                let factor = 3.0f64;
                let denom = factor + 1.0f64;
                (
                    (dm * factor + dist_sum / num_f) / denom,
                    (lm * factor + ld_sum / num_f) / denom,
                    (sm * factor + sse_sum / num_f) / denom,
                    (ssm * factor + sse_sse_sum / num_f) / denom,
                    (slm * factor + sse_ld_sum / num_f) / denom,
                )
            }
        };
        let my = ld_mean;
        let mx = sse_mean;
        let dx = sse_sse_mean.sqrt();
        let dxy = sse_ld_mean;
        let a = (dxy - mx * my) / (dx * dx - mx * mx);
        let b = my - a * mx;
        RdModelFitResult {
            dist_mean,
            ld_mean,
            sse_mean,
            sse_sse_mean,
            sse_ld_mean,
            a,
            b,
        }
    }

    #[inline]
    pub(super) fn sort_initialized_rd_idx_pairs(pairs: &mut [RdIdxPair]) {
        pairs.sort_unstable_by(|a, b| a.rd.cmp(&b.rd).then_with(|| a.idx.cmp(&b.idx)));
    }

    // ---- Reference-frame pruning ----

    #[inline]
    pub(super) fn prune_ref(
        ref_frame: [MV_REFERENCE_FRAME; 2],
        ref_display_order_hint: &[u32; 7],
        frame_display_order_hint: u32,
        ref_frame_list: [i32; 2],
    ) -> i32 {
        for &rf in &ref_frame_list {
            if rf == NONE_FRAME as i32 {
                continue;
            }
            if ref_frame[0] as i32 == rf || ref_frame[1] as i32 == rf {
                let idx = (rf - LAST_FRAME as i32) as usize;
                if encoder_get_relative_dist(
                    ref_display_order_hint[idx] as i32,
                    frame_display_order_hint as i32,
                ) < 0
                {
                    return 1;
                }
            }
        }
        0
    }

    #[inline]
    pub(super) fn has_closest_ref_frames(
        ref_frame: [MV_REFERENCE_FRAME; 2],
        closest_past_ref: i8,
        closest_future_ref: i8,
    ) -> i32 {
        let has_past = ref_frame[0] as i32 == closest_past_ref as i32
            || ref_frame[1] as i32 == closest_past_ref as i32;
        let has_future = ref_frame[0] as i32 == closest_future_ref as i32
            || ref_frame[1] as i32 == closest_future_ref as i32;
        i32::from(has_past && has_future)
    }

    #[inline]
    pub(super) fn has_best_pred_mv_sad(
        ref_frame: [MV_REFERENCE_FRAME; 2],
        pred_mv_sad: &[i32; 8],
        best_pred_mv_sad: &[i32; 2],
    ) -> i32 {
        let mut has_past = false;
        let mut has_future = false;
        if best_pred_mv_sad[0] < i32::MAX && best_pred_mv_sad[1] < i32::MAX {
            let r0 = ref_frame[0] as usize;
            let r1 = ref_frame[1] as usize;
            has_past =
                pred_mv_sad[r0] == best_pred_mv_sad[0] || pred_mv_sad[r1] == best_pred_mv_sad[0];
            has_future =
                pred_mv_sad[r0] == best_pred_mv_sad[1] || pred_mv_sad[r1] == best_pred_mv_sad[1];
        }
        i32::from(has_past && has_future)
    }

    #[derive(Copy, Clone)]
    pub(super) struct SelectiveRefFrameCfg {
        pub selective_ref_frame: i32,
        pub prune_comp_ref_frames: i32,
        pub nearest_past_ref: i8,
        pub nearest_future_ref: i8,
        pub keep_comp_ref_frame_mask: i32,
    }

    #[derive(Copy, Clone)]
    pub(super) struct SelectiveRefFrameBlock {
        pub tpl_keep_ref_frame: [u8; 8],
        pub pred_mv_sad: [i32; 8],
        pub best_pred_mv_sad: [i32; 2],
    }

    pub(super) fn prune_ref_by_selective_ref_frame(
        cfg: &SelectiveRefFrameCfg,
        blk: Option<&SelectiveRefFrameBlock>,
        ref_frame: [MV_REFERENCE_FRAME; 2],
        ref_display_order_hint: &[u32; 7],
    ) -> i32 {
        if cfg.selective_ref_frame == 0 {
            return 0;
        }
        let comp_pred = ref_frame[1] as i32 > INTRA_FRAME as i32;
        if cfg.selective_ref_frame >= 2 || (cfg.selective_ref_frame == 1 && comp_pred) {
            let mut ref_frame_list = [LAST3_FRAME as i32, LAST2_FRAME as i32];
            if let Some(b) = blk {
                if b.tpl_keep_ref_frame[LAST3_FRAME as usize] != 0
                    || b.pred_mv_sad[LAST3_FRAME as usize] == b.best_pred_mv_sad[0]
                {
                    ref_frame_list[0] = NONE_FRAME as i32;
                }
                if b.tpl_keep_ref_frame[LAST2_FRAME as usize] != 0
                    || b.pred_mv_sad[LAST2_FRAME as usize] == b.best_pred_mv_sad[0]
                {
                    ref_frame_list[1] = NONE_FRAME as i32;
                }
            }
            if prune_ref(
                ref_frame,
                ref_display_order_hint,
                ref_display_order_hint[(GOLDEN_FRAME as i32 - LAST_FRAME as i32) as usize],
                ref_frame_list,
            ) != 0
            {
                return 1;
            }
        }
        if cfg.selective_ref_frame >= 3 {
            let mut ref_frame_list = [ALTREF2_FRAME as i32, BWDREF_FRAME as i32];
            if let Some(b) = blk {
                if b.tpl_keep_ref_frame[ALTREF2_FRAME as usize] != 0
                    || b.pred_mv_sad[ALTREF2_FRAME as usize] == b.best_pred_mv_sad[0]
                {
                    ref_frame_list[0] = NONE_FRAME as i32;
                }
                if b.tpl_keep_ref_frame[BWDREF_FRAME as usize] != 0
                    || b.pred_mv_sad[BWDREF_FRAME as usize] == b.best_pred_mv_sad[0]
                {
                    ref_frame_list[1] = NONE_FRAME as i32;
                }
            }
            if prune_ref(
                ref_frame,
                ref_display_order_hint,
                ref_display_order_hint[(LAST_FRAME as i32 - LAST_FRAME as i32) as usize],
                ref_frame_list,
            ) != 0
            {
                return 1;
            }
        }
        if let Some(b) = blk {
            if cfg.prune_comp_ref_frames != 0 && comp_pred {
                let closest_ref_frames =
                    has_closest_ref_frames(ref_frame, cfg.nearest_past_ref, cfg.nearest_future_ref);
                let ref_idx0 = ref_frame[0] as i32 - LAST_FRAME as i32;
                let ref_idx1 = ref_frame[1] as i32 - LAST_FRAME as i32;
                let keep_comp_ref_pair_mask = (cfg.keep_comp_ref_frame_mask & (1 << ref_idx0)) != 0
                    && (cfg.keep_comp_ref_frame_mask & (1 << ref_idx1)) != 0;
                if !(keep_comp_ref_pair_mask || closest_ref_frames != 0) {
                    if cfg.prune_comp_ref_frames >= 3 {
                        return 1;
                    } else if cfg.prune_comp_ref_frames >= 1
                        && has_best_pred_mv_sad(ref_frame, &b.pred_mv_sad, &b.best_pred_mv_sad) == 0
                    {
                        return 1;
                    }
                }
            }
        }
        0
    }

    // ---- Mode / reference frame / DRL costs ----

    #[inline]
    pub(super) fn cost_mv_ref(
        mode_costs: &ModeCosts,
        mode: PREDICTION_MODE,
        mode_context: i16,
    ) -> i32 {
        if is_inter_compound_mode(mode) != 0 {
            return mode_costs.inter_compound_mode_cost[mode_context as usize]
                [(mode as i32 - NEAREST_NEARESTMV as i32) as usize];
        }
        let mut mode_ctx = (mode_context as i32 & NEWMV_CTX_MASK) as i16;
        c_assert!(
            is_inter_mode(mode) != 0,
            c"is_inter_mode(mode)",
            c"upstream/aom/av1/encoder/rdopt.c",
            728,
            c"cost_mv_ref"
        );
        if mode as i32 == NEWMV as i32 {
            return mode_costs.newmv_mode_cost[mode_ctx as usize][0];
        }
        let mut mode_cost = mode_costs.newmv_mode_cost[mode_ctx as usize][1];
        mode_ctx = ((mode_context as i32 >> GLOBALMV_OFFSET) & GLOBALMV_CTX_MASK) as i16;
        if mode as i32 == GLOBALMV as i32 {
            mode_cost += mode_costs.zeromv_mode_cost[mode_ctx as usize][0];
            mode_cost
        } else {
            mode_cost += mode_costs.zeromv_mode_cost[mode_ctx as usize][1];
            mode_ctx = ((mode_context as i32 >> REFMV_OFFSET) & REFMV_CTX_MASK) as i16;
            mode_cost += mode_costs.refmv_mode_cost[mode_ctx as usize]
                [usize::from(mode as i32 != NEARESTMV as i32)];
            mode_cost
        }
    }

    #[derive(Copy, Clone, Default)]
    pub(super) struct RefFrameCostCtxs {
        pub intra_inter_ctx: usize,
        pub single_p: [usize; 6],
        pub bwdref_comp_p: usize,
        pub bwdref_comp_p1: usize,
        pub ref_comp_p: usize,
        pub ref_comp_p1: usize,
        pub ref_comp_p2: usize,
        pub comp_ref_type_ctx: usize,
        pub uni_comp_p: usize,
        pub uni_comp_p1: usize,
        pub uni_comp_p2: usize,
    }

    pub(super) fn estimate_ref_frame_costs(
        seg_ref_active: bool,
        reference_mode: REFERENCE_MODE,
        mode_costs: &ModeCosts,
        ctxs: &RefFrameCostCtxs,
        ref_costs_single: &mut [u32; 8],
        ref_costs_comp: &mut [[u32; 8]; 8],
    ) {
        if seg_ref_active {
            ref_costs_single.fill(0);
            for row in ref_costs_comp.iter_mut() {
                row.fill(0);
            }
            return;
        }

        ref_costs_single[INTRA_FRAME as usize] =
            mode_costs.intra_inter_cost[ctxs.intra_inter_ctx][0] as u32;
        let base_cost = mode_costs.intra_inter_cost[ctxs.intra_inter_ctx][1] as u32;
        for slot in &mut ref_costs_single[LAST_FRAME as usize..=ALTREF_FRAME as usize] {
            *slot = base_cost;
        }

        let add_single = |arr: &mut [u32; 8], rf: usize, v: i32| {
            arr[rf] = arr[rf].wrapping_add(v as u32);
        };
        let p1_0 = mode_costs.single_ref_cost[ctxs.single_p[0]][0][0];
        let p1_1 = mode_costs.single_ref_cost[ctxs.single_p[0]][0][1];
        add_single(ref_costs_single, LAST_FRAME as usize, p1_0);
        add_single(ref_costs_single, LAST2_FRAME as usize, p1_0);
        add_single(ref_costs_single, LAST3_FRAME as usize, p1_0);
        add_single(ref_costs_single, GOLDEN_FRAME as usize, p1_0);
        add_single(ref_costs_single, BWDREF_FRAME as usize, p1_1);
        add_single(ref_costs_single, ALTREF2_FRAME as usize, p1_1);
        add_single(ref_costs_single, ALTREF_FRAME as usize, p1_1);

        let p3_0 = mode_costs.single_ref_cost[ctxs.single_p[2]][2][0];
        let p3_1 = mode_costs.single_ref_cost[ctxs.single_p[2]][2][1];
        add_single(ref_costs_single, LAST_FRAME as usize, p3_0);
        add_single(ref_costs_single, LAST2_FRAME as usize, p3_0);
        add_single(ref_costs_single, LAST3_FRAME as usize, p3_1);
        add_single(ref_costs_single, GOLDEN_FRAME as usize, p3_1);

        let p2_0 = mode_costs.single_ref_cost[ctxs.single_p[1]][1][0];
        let p2_1 = mode_costs.single_ref_cost[ctxs.single_p[1]][1][1];
        add_single(ref_costs_single, BWDREF_FRAME as usize, p2_0);
        add_single(ref_costs_single, ALTREF2_FRAME as usize, p2_0);
        add_single(ref_costs_single, ALTREF_FRAME as usize, p2_1);

        add_single(
            ref_costs_single,
            LAST_FRAME as usize,
            mode_costs.single_ref_cost[ctxs.single_p[3]][3][0],
        );
        add_single(
            ref_costs_single,
            LAST2_FRAME as usize,
            mode_costs.single_ref_cost[ctxs.single_p[3]][3][1],
        );
        add_single(
            ref_costs_single,
            LAST3_FRAME as usize,
            mode_costs.single_ref_cost[ctxs.single_p[4]][4][0],
        );
        add_single(
            ref_costs_single,
            GOLDEN_FRAME as usize,
            mode_costs.single_ref_cost[ctxs.single_p[4]][4][1],
        );
        add_single(
            ref_costs_single,
            BWDREF_FRAME as usize,
            mode_costs.single_ref_cost[ctxs.single_p[5]][5][0],
        );
        add_single(
            ref_costs_single,
            ALTREF2_FRAME as usize,
            mode_costs.single_ref_cost[ctxs.single_p[5]][5][1],
        );

        if reference_mode as i32 != SINGLE_REFERENCE as i32 {
            let mut ref_bicomp_costs = [0u32; 8];
            let bidir_base = base_cost
                .wrapping_add(mode_costs.comp_ref_type_cost[ctxs.comp_ref_type_ctx][1] as u32);
            ref_bicomp_costs[GOLDEN_FRAME as usize] = bidir_base;
            ref_bicomp_costs[LAST3_FRAME as usize] = bidir_base;
            ref_bicomp_costs[LAST2_FRAME as usize] = bidir_base;
            ref_bicomp_costs[LAST_FRAME as usize] = bidir_base;

            add_single(
                &mut ref_bicomp_costs,
                LAST_FRAME as usize,
                mode_costs.comp_ref_cost[ctxs.ref_comp_p][0][0],
            );
            add_single(
                &mut ref_bicomp_costs,
                LAST2_FRAME as usize,
                mode_costs.comp_ref_cost[ctxs.ref_comp_p][0][0],
            );
            add_single(
                &mut ref_bicomp_costs,
                LAST3_FRAME as usize,
                mode_costs.comp_ref_cost[ctxs.ref_comp_p][0][1],
            );
            add_single(
                &mut ref_bicomp_costs,
                GOLDEN_FRAME as usize,
                mode_costs.comp_ref_cost[ctxs.ref_comp_p][0][1],
            );
            add_single(
                &mut ref_bicomp_costs,
                LAST_FRAME as usize,
                mode_costs.comp_ref_cost[ctxs.ref_comp_p1][1][0],
            );
            add_single(
                &mut ref_bicomp_costs,
                LAST2_FRAME as usize,
                mode_costs.comp_ref_cost[ctxs.ref_comp_p1][1][1],
            );
            add_single(
                &mut ref_bicomp_costs,
                LAST3_FRAME as usize,
                mode_costs.comp_ref_cost[ctxs.ref_comp_p2][2][0],
            );
            add_single(
                &mut ref_bicomp_costs,
                GOLDEN_FRAME as usize,
                mode_costs.comp_ref_cost[ctxs.ref_comp_p2][2][1],
            );
            add_single(
                &mut ref_bicomp_costs,
                BWDREF_FRAME as usize,
                mode_costs.comp_bwdref_cost[ctxs.bwdref_comp_p][0][0],
            );
            add_single(
                &mut ref_bicomp_costs,
                ALTREF2_FRAME as usize,
                mode_costs.comp_bwdref_cost[ctxs.bwdref_comp_p][0][0],
            );
            add_single(
                &mut ref_bicomp_costs,
                ALTREF_FRAME as usize,
                mode_costs.comp_bwdref_cost[ctxs.bwdref_comp_p][0][1],
            );
            add_single(
                &mut ref_bicomp_costs,
                BWDREF_FRAME as usize,
                mode_costs.comp_bwdref_cost[ctxs.bwdref_comp_p1][1][0],
            );
            add_single(
                &mut ref_bicomp_costs,
                ALTREF2_FRAME as usize,
                mode_costs.comp_bwdref_cost[ctxs.bwdref_comp_p1][1][1],
            );

            for ref0 in LAST_FRAME as usize..=GOLDEN_FRAME as usize {
                for ref1 in BWDREF_FRAME as usize..=ALTREF_FRAME as usize {
                    ref_costs_comp[ref0][ref1] =
                        ref_bicomp_costs[ref0].wrapping_add(ref_bicomp_costs[ref1]);
                }
            }

            let uni_base = base_cost
                .wrapping_add(mode_costs.comp_ref_type_cost[ctxs.comp_ref_type_ctx][0] as u32);
            let uni_p0 = mode_costs.uni_comp_ref_cost[ctxs.uni_comp_p][0][0] as u32;
            let uni_p1_0 = mode_costs.uni_comp_ref_cost[ctxs.uni_comp_p1][1][0] as u32;
            let uni_p1_1 = mode_costs.uni_comp_ref_cost[ctxs.uni_comp_p1][1][1] as u32;
            let uni_p2_0 = mode_costs.uni_comp_ref_cost[ctxs.uni_comp_p2][2][0] as u32;
            let uni_p2_1 = mode_costs.uni_comp_ref_cost[ctxs.uni_comp_p2][2][1] as u32;
            let uni_p0_1 = mode_costs.uni_comp_ref_cost[ctxs.uni_comp_p][0][1] as u32;

            ref_costs_comp[LAST_FRAME as usize][LAST2_FRAME as usize] =
                uni_base.wrapping_add(uni_p0).wrapping_add(uni_p1_0);
            ref_costs_comp[LAST_FRAME as usize][LAST3_FRAME as usize] = uni_base
                .wrapping_add(uni_p0)
                .wrapping_add(uni_p1_1)
                .wrapping_add(uni_p2_0);
            ref_costs_comp[LAST_FRAME as usize][GOLDEN_FRAME as usize] = uni_base
                .wrapping_add(uni_p0)
                .wrapping_add(uni_p1_1)
                .wrapping_add(uni_p2_1);
            ref_costs_comp[BWDREF_FRAME as usize][ALTREF_FRAME as usize] =
                uni_base.wrapping_add(uni_p0_1);
        } else {
            for ref0 in LAST_FRAME as usize..=GOLDEN_FRAME as usize {
                for ref1 in BWDREF_FRAME as usize..=ALTREF_FRAME as usize {
                    ref_costs_comp[ref0][ref1] = 512;
                }
            }
            ref_costs_comp[LAST_FRAME as usize][LAST2_FRAME as usize] = 512;
            ref_costs_comp[LAST_FRAME as usize][LAST3_FRAME as usize] = 512;
            ref_costs_comp[LAST_FRAME as usize][GOLDEN_FRAME as usize] = 512;
            ref_costs_comp[BWDREF_FRAME as usize][ALTREF_FRAME as usize] = 512;
        }
    }

    // ---- RD adjustment, motion-mode scaling, MV/DRL helpers ----

    #[inline]
    pub(super) fn scale_rdstats(rd_stats: &mut RD_STATS, rd_scale_pct: f64) {
        rd_stats.rate += (rd_scale_pct * rd_stats.rate as f64 + 0.5f64) as i32;
        rd_stats.dist += (rd_scale_pct * rd_stats.dist as f64 + 0.5f64) as i64;
        rd_stats.sse += (rd_scale_pct * rd_stats.sse as f64 + 0.5f64) as i64;
        rd_stats.zero_rate += (rd_scale_pct * rd_stats.zero_rate as f64 + 0.5f64) as i32;
    }

    #[inline]
    pub(super) fn update_mode_start_end_index(
        motion_mode_for_winner_cand: i32,
        extra_prune_warped: i32,
        bsize: BLOCK_SIZE,
        last_motion_mode_allowed: i32,
        interintra_allowed: i32,
        eval_motion_mode: i32,
    ) -> (i32, i32) {
        let mut mode_index_start = SIMPLE_TRANSLATION as i32;
        let mut mode_index_end = last_motion_mode_allowed + interintra_allowed;
        if motion_mode_for_winner_cand != 0 {
            if eval_motion_mode == 0 {
                mode_index_end = SIMPLE_TRANSLATION as i32;
            } else {
                mode_index_start = 1;
            }
        }
        if extra_prune_warped != 0 && bsize as i32 > BLOCK_16X16 as i32 {
            mode_index_end = SIMPLE_TRANSLATION as i32;
        }
        (mode_index_start, mode_index_end)
    }

    #[inline]
    pub(super) fn check_repeat_ref_mv(
        mbmi_ext: &MB_MODE_INFO_EXT,
        ref_idx: i32,
        ref_frame: [MV_REFERENCE_FRAME; 2],
        single_mode: PREDICTION_MODE,
    ) -> i32 {
        let rft = ref_frame_type(ref_frame) as usize;
        let ref_mv_count = mbmi_ext.ref_mv_count[rft] as i32;
        c_assert!(
            single_mode as i32 != NEWMV as i32,
            c"single_mode != NEWMV",
            c"upstream/aom/av1/encoder/rdopt.c",
            1878,
            c"check_repeat_ref_mv"
        );
        if single_mode as i32 == NEARESTMV as i32 {
            return 0;
        } else if single_mode as i32 == NEARMV as i32 {
            if ref_mv_count < 2 {
                return 1;
            }
        } else if single_mode as i32 == GLOBALMV as i32 {
            if ref_mv_count == 0 {
                return 1;
            } else if ref_mv_count == 1 {
                return 0;
            }
            let stack_size = ref_mv_count.min(4) as usize;
            let global_int = mv_bits(mbmi_ext.global_mvs[ref_frame[ref_idx as usize] as usize]).0;
            for idx in 0..stack_size {
                let this_mv = if ref_idx == 0 {
                    mbmi_ext.ref_mv_stack[rft][idx].this_mv
                } else {
                    mbmi_ext.ref_mv_stack[rft][idx].comp_mv
                };
                if mv_bits(this_mv).0 == global_int {
                    return 1;
                }
            }
        }
        0
    }

    #[inline]
    pub(super) fn get_this_mv(
        this_mv: &mut int_mv,
        this_mode: PREDICTION_MODE,
        ref_idx: i32,
        ref_mv_idx: i32,
        skip_repeated_ref_mv: i32,
        ref_frame: [MV_REFERENCE_FRAME; 2],
        mbmi_ext: &MB_MODE_INFO_EXT,
    ) -> i32 {
        let single_mode = get_single_mode(this_mode, ref_idx);
        c_assert!(
            is_inter_singleref_mode(single_mode) != 0,
            c"is_inter_singleref_mode(single_mode)",
            c"upstream/aom/av1/encoder/rdopt.c",
            1915,
            c"get_this_mv"
        );
        if single_mode as i32 == NEWMV as i32 {
            this_mv.as_int = INVALID_MV as u32;
        } else if single_mode as i32 == GLOBALMV as i32 {
            if skip_repeated_ref_mv != 0
                && check_repeat_ref_mv(mbmi_ext, ref_idx, ref_frame, single_mode) != 0
            {
                return 0;
            }
            *this_mv = mbmi_ext.global_mvs[ref_frame[ref_idx as usize] as usize];
        } else {
            c_assert!(
                single_mode as i32 == NEARMV as i32 || single_mode as i32 == NEARESTMV as i32,
                c"single_mode == NEARMV || single_mode == NEARESTMV",
                c"upstream/aom/av1/encoder/rdopt.c",
                1924,
                c"get_this_mv"
            );
            let rft = ref_frame_type(ref_frame) as usize;
            let ref_mv_offset = if single_mode as i32 == NEARESTMV as i32 {
                0
            } else {
                ref_mv_idx + 1
            };
            if ref_mv_offset < mbmi_ext.ref_mv_count[rft] as i32 {
                c_assert!(
                    ref_mv_offset >= 0,
                    c"ref_mv_offset >= 0",
                    c"upstream/aom/av1/encoder/rdopt.c",
                    1928,
                    c"get_this_mv"
                );
                *this_mv = if ref_idx == 0 {
                    mbmi_ext.ref_mv_stack[rft][ref_mv_offset as usize].this_mv
                } else {
                    mbmi_ext.ref_mv_stack[rft][ref_mv_offset as usize].comp_mv
                };
            } else {
                if skip_repeated_ref_mv != 0
                    && check_repeat_ref_mv(mbmi_ext, ref_idx, ref_frame, single_mode) != 0
                {
                    return 0;
                }
                *this_mv = mbmi_ext.global_mvs[ref_frame[ref_idx as usize] as usize];
            }
        }
        1
    }

    #[inline]
    pub(super) fn skip_nearest_near_mv_using_refmv_weight(
        left_available: bool,
        up_available: bool,
        mbmi_ext: &MB_MODE_INFO_EXT,
        this_mode: PREDICTION_MODE,
        ref_frame_type: usize,
        best_mode: PREDICTION_MODE,
    ) -> i32 {
        if this_mode as i32 != NEARESTMV as i32 && this_mode as i32 != NEARMV as i32 {
            return 0;
        }
        if is_inter_mode(best_mode) == 0 {
            return 0;
        }
        if !left_available || !up_available {
            return 0;
        }
        let ref_mv_weight = &mbmi_ext.weight[ref_frame_type];
        let ref_mv_count = (mbmi_ext.ref_mv_count[ref_frame_type] as i32).min(3);
        if ref_mv_count == 0 {
            return 0;
        }
        if this_mode as i32 == NEARESTMV as i32 && ref_mv_weight[0] as i32 >= REF_CAT_LEVEL {
            return 0;
        }
        let mut nearest_refmv_count = 0i32;
        for &w in &ref_mv_weight[..ref_mv_count as usize] {
            if w as i32 >= REF_CAT_LEVEL {
                nearest_refmv_count += 1;
            }
        }
        let prune_thresh = 1 + i32::from(ref_mv_count >= 2);
        i32::from(nearest_refmv_count < prune_thresh)
    }

    #[inline]
    pub(super) fn get_drl_cost(
        mbmi: &MB_MODE_INFO,
        mbmi_ext: &MB_MODE_INFO_EXT,
        drl_mode_cost0: &[[i32; 2]; 3],
        ref_frame_type: usize,
    ) -> i32 {
        let mut cost = 0i32;
        let ref_mv_count = mbmi_ext.ref_mv_count[ref_frame_type] as i32;
        let weights = &mbmi_ext.weight[ref_frame_type];
        let cur_idx = mbmi.ref_mv_idx() as i32;
        if mbmi.mode as i32 == NEWMV as i32 || mbmi.mode as i32 == NEW_NEWMV as i32 {
            for idx in 0..2i32 {
                if ref_mv_count > idx + 1 {
                    let ctx = drl_ctx(weights, idx as usize);
                    cost += drl_mode_cost0[ctx][usize::from(cur_idx != idx)];
                    if cur_idx == idx {
                        return cost;
                    }
                }
            }
            return cost;
        }
        if have_nearmv_in_inter_mode(mbmi.mode) != 0 {
            for idx in 1..3i32 {
                if ref_mv_count > idx + 1 {
                    let ctx = drl_ctx(weights, idx as usize);
                    cost += drl_mode_cost0[ctx][usize::from(cur_idx != idx - 1)];
                    if cur_idx == idx - 1 {
                        return cost;
                    }
                }
            }
            return cost;
        }
        cost
    }

    #[inline]
    pub(super) fn is_single_newmv_valid(
        single_newmv_valid: &[[i32; 8]; 3],
        mbmi: &MB_MODE_INFO,
        this_mode: PREDICTION_MODE,
    ) -> bool {
        let idx = mbmi.ref_mv_idx() as usize;
        for ref_idx in 0..2 {
            let single_mode = get_single_mode(this_mode, ref_idx);
            let rf = mbmi.ref_frame[ref_idx as usize] as usize;
            if single_mode as i32 == NEWMV as i32 && single_newmv_valid[idx][rf] == 0 {
                return false;
            }
        }
        true
    }

    #[inline]
    pub(super) fn get_drl_refmv_count(
        mbmi_ext: &MB_MODE_INFO_EXT,
        ref_frame: [MV_REFERENCE_FRAME; 2],
        mode: PREDICTION_MODE,
    ) -> i32 {
        let rft = ref_frame_type(ref_frame) as usize;
        let has_nearmv = i32::from(have_nearmv_in_inter_mode(mode) != 0);
        let ref_mv_count = mbmi_ext.ref_mv_count[rft] as i32;
        let only_newmv = mode as i32 == NEWMV as i32 || mode as i32 == NEW_NEWMV as i32;
        let has_drl = (has_nearmv != 0 && ref_mv_count > 2) || (only_newmv && ref_mv_count > 1);
        if has_drl {
            (ref_mv_count - has_nearmv).min(3)
        } else {
            1
        }
    }

    #[inline]
    pub(super) fn ref_mv_idx_early_breakout(
        reduce_inter_modes: i32,
        nearest_past_ref: i8,
        nearest_future_ref: i8,
        qindex: i32,
        rdmult: i32,
        ref_frame_cost: i32,
        single_comp_cost: i32,
        single_newmv_valid: &[[i32; 8]; 3],
        mbmi: &mut MB_MODE_INFO,
        mbmi_ext: &MB_MODE_INFO_EXT,
        drl_mode_cost0: &[[i32; 2]; 3],
        ref_best_rd: i64,
        ref_mv_idx: i32,
    ) -> bool {
        let rft = ref_frame_type(mbmi.ref_frame) as usize;
        let is_comp_pred = has_second_ref(mbmi);
        if reduce_inter_modes != 0 && ref_mv_idx > 0 {
            if mbmi.ref_frame[0] as i32 == LAST2_FRAME as i32
                || mbmi.ref_frame[0] as i32 == LAST3_FRAME as i32
                || mbmi.ref_frame[1] as i32 == LAST2_FRAME as i32
                || mbmi.ref_frame[1] as i32 == LAST3_FRAME as i32
            {
                let has_nearmv = i32::from(have_nearmv_in_inter_mode(mbmi.mode) != 0);
                if (mbmi_ext.weight[rft][(ref_mv_idx + has_nearmv) as usize] as i32) < REF_CAT_LEVEL
                {
                    return true;
                }
            }
            if reduce_inter_modes >= 2
                && !is_comp_pred
                && have_newmv_in_inter_mode(mbmi.mode) != 0
                && mbmi.ref_frame[0] as i32 != nearest_past_ref as i32
                && mbmi.ref_frame[0] as i32 != nearest_future_ref as i32
            {
                let has_nearmv = i32::from(have_nearmv_in_inter_mode(mbmi.mode) != 0);
                let do_prune =
                    prune_ref_mv_idx_using_qindex(reduce_inter_modes, qindex, ref_mv_idx);
                if do_prune != 0
                    && (mbmi_ext.weight[rft][(ref_mv_idx + has_nearmv) as usize] as i32)
                        < REF_CAT_LEVEL
                {
                    return true;
                }
            }
        }
        mbmi.set_ref_mv_idx(ref_mv_idx as u8);
        if is_comp_pred && !is_single_newmv_valid(single_newmv_valid, mbmi, mbmi.mode) {
            return true;
        }
        let mut est_rd_rate = (ref_frame_cost + single_comp_cost) as usize;
        let drl_cost = get_drl_cost(mbmi, mbmi_ext, drl_mode_cost0, rft);
        est_rd_rate = est_rd_rate.wrapping_add(drl_cost as usize);
        if rdcost_i64(est_rd_rate as i64, 0, rdmult) > ref_best_rd
            && mbmi.mode as i32 != NEARESTMV as i32
            && mbmi.mode as i32 != NEAREST_NEARESTMV as i32
        {
            return true;
        }
        false
    }

    #[inline]
    pub(super) fn select_best_ref_mv_indices(
        good_indices: i32,
        idx_rdcost: &[i64; 3],
        ref_set: i32,
        is_comp: bool,
        ref_best_rd: i64,
    ) -> i32 {
        let mut best_idx = 0usize;
        for i in 1..MAX_REF_MV_SEARCH as usize {
            if idx_rdcost[i] < idx_rdcost[best_idx] {
                best_idx = i;
            }
        }
        let dth = if is_comp { 1.05f64 } else { 1.001f64 };
        let ref_dth = 5.0f64;
        let mut result = 0i32;
        for i in 0..ref_set {
            let cost = idx_rdcost[i as usize] as f64;
            if mask_check_bit(good_indices, i)
                && (1.0f64 * cost / idx_rdcost[best_idx] as f64) < dth
                && (1.0f64 * cost / ref_best_rd as f64) < ref_dth
            {
                mask_set_bit(&mut result, i);
            }
        }
        result
    }

    #[inline]
    pub(super) fn ref_match_found_in_nb_blocks(
        cur_mbmi: &MB_MODE_INFO,
        nb_mbmi: &MB_MODE_INFO,
    ) -> bool {
        let count = if has_second_ref(cur_mbmi) { 2 } else { 1 };
        let mut match_found = false;
        for i in 0..count {
            let r = cur_mbmi.ref_frame[i] as i32;
            if r == nb_mbmi.ref_frame[0] as i32 || r == nb_mbmi.ref_frame[1] as i32 {
                match_found = true;
            }
        }
        match_found
    }

    #[inline]
    pub(super) fn prune_modes_based_on_tpl_stats(
        info: &PruneInfoFromTpl,
        refs: [i32; 2],
        ref_mv_idx: i32,
        this_mode: PREDICTION_MODE,
        prune_mode_level: i32,
    ) -> bool {
        let is_ref_last2 = refs[0] == LAST2_FRAME as i32 || refs[1] == LAST2_FRAME as i32;
        if prune_mode_level == 1 && !is_ref_last2 {
            return false;
        }
        if prune_mode_level == 2 && have_newmv_in_inter_mode(this_mode) != 0 {
            return false;
        }
        let best_inter_cost = info.best_inter_cost;
        if best_inter_cost == i64::MAX {
            return false;
        }
        let cur_inter_cost = if refs[1] <= INTRA_FRAME as i32 {
            info.ref_inter_cost[(refs[0] - 1) as usize]
        } else {
            let c0 = info.ref_inter_cost[(refs[0] - 1) as usize];
            let c1 = info.ref_inter_cost[(refs[1] - 1) as usize];
            c0.max(c1)
        };
        if is_ref_last2 {
            return cur_inter_cost > best_inter_cost;
        }
        let is_globalmv =
            this_mode as i32 == GLOBALMV as i32 || this_mode as i32 == GLOBAL_GLOBALMV as i32;
        let prune_index = if is_globalmv {
            MAX_REF_MV_SEARCH as usize
        } else {
            ref_mv_idx as usize
        };
        let prune_level = (prune_mode_level - 2) as usize;
        cur_inter_cost
            > ((TPL_INTER_MODE_PRUNE_MUL_FACTOR[prune_level][prune_index] as i64 * best_inter_cost)
                >> 2)
    }

    #[inline]
    pub(super) fn prune_ref_mv_idx_search(
        ref_mv_idx: i32,
        best_ref_mv_idx: i32,
        save_mv: &mut [[int_mv; 2]; 2],
        mbmi: &MB_MODE_INFO,
        pruning_factor: i32,
    ) -> bool {
        let is_comp_pred = i32::from(has_second_ref(mbmi));
        let count = (1 + is_comp_pred) as usize;
        let thr = (1 + is_comp_pred) << (pruning_factor + 1);
        if ref_mv_idx > 0 {
            for idx in 0..ref_mv_idx as usize {
                if mv_bits(save_mv[idx][0]).0 == INVALID_MV as u32 {
                    continue;
                }
                let mut mv_diff = 0i32;
                for i in 0..count {
                    let dr = (mv_bits(save_mv[idx][i]).1.row as i32
                        - mv_bits(mbmi.mv[i]).1.row as i32)
                        .wrapping_abs();
                    let dc = (mv_bits(save_mv[idx][i]).1.col as i32
                        - mv_bits(mbmi.mv[i]).1.col as i32)
                        .wrapping_abs();
                    mv_diff += dr + dc;
                }
                if best_ref_mv_idx == -1 && mv_diff <= thr {
                    return true;
                }
            }
        }
        if ref_mv_idx < MAX_REF_MV_SEARCH - 1 {
            for i in 0..count {
                save_mv[ref_mv_idx as usize][i] = mbmi.mv[i];
            }
        }
        false
    }

    // ---- Skip mask & reference pruning helpers ----

    #[inline]
    pub(super) fn disable_reference(ref_0: MV_REFERENCE_FRAME, ref_combo: &mut [[bool; 9]; 8]) {
        let r = ref_0 as usize;
        for ref2 in NONE_FRAME as i32..REF_FRAMES as i32 {
            ref_combo[r][(ref2 + 1) as usize] = true;
        }
    }

    #[inline]
    pub(super) fn disable_inter_references_except_altref(ref_combo: &mut [[bool; 9]; 8]) {
        disable_reference(LAST_FRAME as MV_REFERENCE_FRAME, ref_combo);
        disable_reference(LAST2_FRAME as MV_REFERENCE_FRAME, ref_combo);
        disable_reference(LAST3_FRAME as MV_REFERENCE_FRAME, ref_combo);
        disable_reference(GOLDEN_FRAME as MV_REFERENCE_FRAME, ref_combo);
        disable_reference(BWDREF_FRAME as MV_REFERENCE_FRAME, ref_combo);
        disable_reference(ALTREF2_FRAME as MV_REFERENCE_FRAME, ref_combo);
    }

    #[inline]
    pub(super) fn default_skip_mask(mask: &mut mode_skip_mask_t, ref_set: REF_SET) {
        if ref_set == REF_SET_FULL {
            mask.pred_modes.fill(0);
            for row in mask.ref_combo.iter_mut() {
                row.fill(false);
            }
        } else {
            mask.pred_modes.fill(0);
            for ref1 in INTRA_FRAME as usize..REF_FRAMES as usize {
                for ref2 in NONE_FRAME as i32..REF_FRAMES as i32 {
                    mask.ref_combo[ref1][(ref2 + 1) as usize] = true;
                }
            }
            let combos: &[[MV_REFERENCE_FRAME; 2]] = match ref_set {
                REF_SET_REDUCED => &reduced_ref_combos,
                REF_SET_REALTIME => &real_time_ref_combos,
                _ => {
                    c_assert!(
                        false,
                        c"0",
                        c"upstream/aom/av1/encoder/rdopt.c",
                        3967,
                        c"default_skip_mask"
                    );
                    &[]
                }
            };
            for combo in combos {
                mask.ref_combo[combo[0] as usize][(combo[1] as i32 + 1) as usize] = false;
            }
        }
    }

    #[inline]
    pub(super) fn mask_says_skip(
        mode_skip_mask: &mode_skip_mask_t,
        ref_frame: [MV_REFERENCE_FRAME; 2],
        this_mode: PREDICTION_MODE,
    ) -> bool {
        if (mode_skip_mask.pred_modes[ref_frame[0] as usize] & (1u32 << this_mode as i32)) != 0 {
            return true;
        }
        mode_skip_mask.ref_combo[ref_frame[0] as usize][(ref_frame[1] as i32 + 1) as usize]
    }

    #[inline]
    pub(super) fn is_ref_frame_used_by_compound_ref(
        ref_frame: i32,
        skip_ref_frame_mask: i32,
    ) -> bool {
        let end =
            REF_FRAMES as i32 + (FWD_REFS as i32 * BWD_REFS as i32 + TOTAL_UNIDIR_COMP_REFS as i32);
        for r in (ALTREF_FRAME as i32 + 1)..end {
            if (skip_ref_frame_mask & (1 << r)) == 0 {
                let rf = ref_frame_map[(r - REF_FRAMES as i32) as usize];
                if rf[0] as i32 == ref_frame || rf[1] as i32 == ref_frame {
                    return true;
                }
            }
        }
        false
    }

    #[inline]
    pub(super) fn is_ref_frame_used_in_cache(
        ref_frame: MV_REFERENCE_FRAME,
        mi_cache: Option<&MB_MODE_INFO>,
    ) -> bool {
        let Some(cache) = mi_cache else {
            return false;
        };
        if (ref_frame as i32) < REF_FRAMES as i32 {
            return ref_frame as i32 == cache.ref_frame[0] as i32
                || ref_frame as i32 == cache.ref_frame[1] as i32;
        }
        let cached_ref_type = ref_frame_type(cache.ref_frame);
        ref_frame as i32 == cached_ref_type as i32
    }

    #[inline]
    pub(super) fn init_single_inter_mode_search_state(search_state: &mut InterModeSearchState) {
        for dir in 0..2 {
            for mode in 0..SINGLE_INTER_MODE_NUM as usize {
                for rf in 0..FWD_REFS as usize {
                    search_state.single_state[dir][mode][rf].ref_frame =
                        NONE_FRAME as MV_REFERENCE_FRAME;
                    search_state.single_state[dir][mode][rf].rd = i64::MAX;
                    search_state.single_state_modelled[dir][mode][rf].ref_frame =
                        NONE_FRAME as MV_REFERENCE_FRAME;
                    search_state.single_state_modelled[dir][mode][rf].rd = i64::MAX;
                    search_state.single_rd_order[dir][mode][rf] = NONE_FRAME as MV_REFERENCE_FRAME;
                }
            }
        }
        search_state.best_single_rd.fill(i64::MAX);
        search_state
            .best_single_mode
            .fill(PRED_MODE_INVALID as PREDICTION_MODE);
        search_state.single_state_cnt = [[0; 4]; 2];
        search_state.single_state_modelled_cnt = [[0; 4]; 2];
    }

    pub(super) fn init_inter_mode_search_state(
        rd_threshes: &[i32; 169],
        thresh_freq_fact: &[i32; 169],
        reference_mode: REFERENCE_MODE,
        best_rd_so_far: i64,
    ) -> InterModeSearchState {
        let mut s = InterModeSearchState {
            best_rd: best_rd_so_far,
            best_skip_rd: [i64::MAX; 2],
            best_mbmode: ZERO_MBMI,
            best_rate_y: i32::MAX,
            best_rate_uv: i32::MAX,
            best_mode_skippable: 0,
            best_skip2: 0,
            best_mode_index: THR_INVALID as THR_MODES,
            num_available_refs: 0,
            dist_refs: [-1; 8],
            dist_order_refs: [-1; 8],
            mode_threshold: [0; 169],
            best_intra_rd: i64::MAX,
            best_pred_sse: u32::MAX,
            best_pred_rd: [i64::MAX; 3],
            single_newmv: [[int_mv { as_int: 0 }; 8]; 3],
            single_newmv_rate: [[0; 8]; 3],
            single_newmv_valid: [[0; 8]; 3],
            modelled_rd: [[[0; 8]; 3]; 25],
            simple_rd: [[[0; 8]; 3]; 25],
            best_single_rd: [0; 8],
            best_single_mode: [0; 8],
            single_state: [[[ZERO_SINGLE_STATE; 4]; 4]; 2],
            single_state_cnt: [[0; 4]; 2],
            single_state_modelled: [[[ZERO_SINGLE_STATE; 4]; 4]; 2],
            single_state_modelled_cnt: [[0; 4]; 2],
            single_rd_order: [[[0; 4]; 4]; 2],
            intra_search_state: ZERO_INTRA_SEARCH_STATE,
            best_y_rdcost: invalid_rd_stats(),
        };
        for i in (LAST_NEW_MV_INDEX + 1) as usize..SINGLE_REF_MODE_END as usize {
            s.mode_threshold[i] =
                (rd_threshes[i] as i64 * thresh_freq_fact[i] as i64) >> RD_THRESH_FAC_FRAC_BITS;
        }
        for i in SINGLE_INTER_MODE_START as usize..SINGLE_INTER_MODE_END as usize {
            s.modelled_rd[i] = [[i64::MAX; 8]; 3];
            s.simple_rd[i] = [[i64::MAX; 8]; 3];
        }
        if reference_mode as i32 != SINGLE_REFERENCE as i32 {
            for i in SINGLE_REF_MODE_END as usize..THR_INTER_MODE_END as usize {
                s.mode_threshold[i] =
                    (rd_threshes[i] as i64 * thresh_freq_fact[i] as i64) >> RD_THRESH_FAC_FRAC_BITS;
            }
            for i in COMP_INTER_MODE_START as usize..COMP_INTER_MODE_END as usize {
                s.modelled_rd[i] = [[i64::MAX; 8]; 3];
                s.simple_rd[i] = [[i64::MAX; 8]; 3];
            }
            init_single_inter_mode_search_state(&mut s);
        }
        s
    }

    #[inline]
    pub(super) fn fetch_picked_ref_frames_mask(
        picked: &[i32; 1024],
        mi_row: i32,
        mi_col: i32,
        bsize: BLOCK_SIZE,
        mib_size: i32,
    ) -> i32 {
        let sb_size_mask = mib_size - 1;
        let mi_row_in_sb = mi_row & sb_size_mask;
        let mi_col_in_sb = mi_col & sb_size_mask;
        let mi_w = mi_size_wide[bsize as usize] as i32;
        let mi_h = mi_size_high[bsize as usize] as i32;
        let mut mask = 0i32;
        for i in mi_row_in_sb..(mi_row_in_sb + mi_h) {
            for j in mi_col_in_sb..(mi_col_in_sb + mi_w) {
                mask |= picked[(i * 32 + j) as usize];
            }
        }
        mask
    }

    #[inline]
    pub(super) fn match_ref_frame_pair(
        mbmi: &MB_MODE_INFO,
        ref_frames: [MV_REFERENCE_FRAME; 2],
    ) -> i32 {
        i32::from(
            ref_frames[0] as i32 == mbmi.ref_frame[0] as i32
                && ref_frames[1] as i32 == mbmi.ref_frame[1] as i32,
        )
    }

    #[inline]
    pub(super) fn match_ref_frame(
        mbmi: &MB_MODE_INFO,
        ref_frames: [MV_REFERENCE_FRAME; 2],
        is_ref_match: &mut [i32; 2],
    ) {
        if is_inter_block(mbmi) {
            is_ref_match[0] |= i32::from(ref_frames[0] as i32 == mbmi.ref_frame[0] as i32);
            is_ref_match[1] |= i32::from(ref_frames[1] as i32 == mbmi.ref_frame[0] as i32);
            if has_second_ref(mbmi) {
                is_ref_match[0] |= i32::from(ref_frames[0] as i32 == mbmi.ref_frame[1] as i32);
                is_ref_match[1] |= i32::from(ref_frames[1] as i32 == mbmi.ref_frame[1] as i32);
            }
        }
    }

    #[inline]
    pub(super) fn compound_skip_using_neighbor_refs(
        left_mbmi: Option<&MB_MODE_INFO>,
        above_mbmi: Option<&MB_MODE_INFO>,
        this_mode: PREDICTION_MODE,
        ref_frames: [MV_REFERENCE_FRAME; 2],
        prune_ext_comp_using_neighbors: i32,
    ) -> bool {
        if this_mode as i32 == NEAREST_NEARESTMV as i32
            || this_mode as i32 == NEAR_NEARMV as i32
            || this_mode as i32 == NEW_NEWMV as i32
            || this_mode as i32 == GLOBAL_GLOBALMV as i32
        {
            return false;
        }
        if prune_ext_comp_using_neighbors >= 3 {
            return true;
        }
        let mut is_ref_match = [0i32; 2];
        if let Some(l) = left_mbmi {
            match_ref_frame(l, ref_frames, &mut is_ref_match);
        }
        if let Some(a) = above_mbmi {
            match_ref_frame(a, ref_frames, &mut is_ref_match);
        }
        is_ref_match[0] + is_ref_match[1] < prune_ext_comp_using_neighbors
    }

    #[inline]
    pub(super) fn update_best_single_mode(
        search_state: &mut InterModeSearchState,
        this_mode: PREDICTION_MODE,
        ref_frame: MV_REFERENCE_FRAME,
        this_rd: i64,
    ) {
        let rf = ref_frame as usize;
        if this_rd < search_state.best_single_rd[rf] {
            search_state.best_single_rd[rf] = this_rd;
            search_state.best_single_mode[rf] = this_mode;
        }
    }

    #[inline]
    pub(super) fn skip_compound_using_best_single_mode_ref(
        this_mode: PREDICTION_MODE,
        ref_frames: [MV_REFERENCE_FRAME; 2],
        best_single_mode: &[PREDICTION_MODE; 8],
        prune_comp_using_best_single_mode_ref: i32,
    ) -> bool {
        if this_mode as i32 == NEAREST_NEARESTMV as i32
            || this_mode as i32 == NEAR_NEARMV as i32
            || this_mode as i32 == NEW_NEWMV as i32
            || this_mode as i32 == GLOBAL_GLOBALMV as i32
        {
            return false;
        }
        c_assert!(
            this_mode as i32 >= NEAREST_NEWMV as i32 && this_mode as i32 <= NEW_NEARMV as i32,
            c"this_mode >= NEAREST_NEWMV && this_mode <= NEW_NEARMV",
            c"upstream/aom/av1/encoder/rdopt.c",
            5007,
            c"skip_compound_using_best_single_mode_ref"
        );
        let comp_mode_ref0 = compound_ref0_mode(this_mode);
        let newmv_dir = usize::from(comp_mode_ref0 as i32 != NEWMV as i32);
        let single_mode = best_single_mode[ref_frames[newmv_dir] as usize];
        if single_mode as i32 == NEWMV as i32 {
            return false;
        }
        if prune_comp_using_best_single_mode_ref == 1 && single_mode as i32 == MB_MODE_COUNT as i32
        {
            return false;
        }
        true
    }

    #[inline]
    pub(super) fn find_top_ref(ref_frame_rd: &mut [i64; 8]) {
        c_assert!(
            ref_frame_rd[0] == i64::MAX,
            c"ref_frame_rd[0] == INT64_MAX",
            c"upstream/aom/av1/encoder/rdopt.c",
            5080,
            c"find_top_ref"
        );
        let mut cutoff = ref_frame_rd[1..REF_FRAMES as usize]
            .iter()
            .copied()
            .min()
            .unwrap_or(i64::MAX);
        if cutoff != i64::MAX {
            c_assert!(
                cutoff < i64::MAX / 200,
                c"cutoff < INT64_MAX / 200",
                c"upstream/aom/av1/encoder/rdopt.c",
                5089,
                c"find_top_ref"
            );
            cutoff = 110 * cutoff / 100;
        }
        ref_frame_rd[0] = cutoff;
    }

    #[inline]
    pub(super) fn in_single_ref_cutoff(
        ref_frame_rd: &[i64; 8],
        frame1: MV_REFERENCE_FRAME,
        frame2: MV_REFERENCE_FRAME,
    ) -> bool {
        c_assert!(
            frame2 as i32 > 0,
            c"frame2 > 0",
            c"upstream/aom/av1/encoder/rdopt.c",
            5099,
            c"in_single_ref_cutoff"
        );
        ref_frame_rd[frame1 as usize] <= ref_frame_rd[0]
            || ref_frame_rd[frame2 as usize] <= ref_frame_rd[0]
    }

    pub(super) fn collect_single_states(
        mbmi_ext: &MB_MODE_INFO_EXT,
        search_state: &mut InterModeSearchState,
        mbmi: &MB_MODE_INFO,
    ) {
        let ref_frame = mbmi.ref_frame[0];
        let this_mode = mbmi.mode;
        let dir = usize::from(ref_frame as i32 > GOLDEN_FRAME as i32);
        let mode_offset = (this_mode as i32 - NEARESTMV as i32) as usize;
        let ref_set = get_drl_refmv_count(mbmi_ext, mbmi.ref_frame, this_mode) as usize;

        let mut simple_rd = search_state.simple_rd[this_mode as usize][0][ref_frame as usize];
        for idx in 1..ref_set {
            let rd = search_state.simple_rd[this_mode as usize][idx][ref_frame as usize];
            if rd < simple_rd {
                simple_rd = rd;
            }
        }
        let this_state_s = SingleInterModeState {
            rd: simple_rd,
            ref_frame,
            valid: 1,
        };
        let cnt_s = search_state.single_state_cnt[dir][mode_offset] as usize;
        let state_s = &mut search_state.single_state[dir][mode_offset];
        let mut j = cnt_s;
        while j > 0 && state_s[j - 1].rd > this_state_s.rd {
            state_s[j] = state_s[j - 1];
            j -= 1;
        }
        state_s[j] = this_state_s;
        search_state.single_state_cnt[dir][mode_offset] += 1;

        let mut modelled_rd = search_state.modelled_rd[this_mode as usize][0][ref_frame as usize];
        for idx in 1..ref_set {
            let rd = search_state.modelled_rd[this_mode as usize][idx][ref_frame as usize];
            if rd < modelled_rd {
                modelled_rd = rd;
            }
        }
        let this_state_m = SingleInterModeState {
            rd: modelled_rd,
            ref_frame,
            valid: 1,
        };
        let cnt_m = search_state.single_state_modelled_cnt[dir][mode_offset] as usize;
        let state_m = &mut search_state.single_state_modelled[dir][mode_offset];
        let mut j = cnt_m;
        while j > 0 && state_m[j - 1].rd > this_state_m.rd {
            state_m[j] = state_m[j - 1];
            j -= 1;
        }
        state_m[j] = this_state_m;
        search_state.single_state_modelled_cnt[dir][mode_offset] += 1;
    }

    pub(super) fn analyze_single_states(prune_level: i32, search_state: &mut InterModeSearchState) {
        c_assert!(
            prune_level >= 1,
            c"prune_level >= 1",
            c"upstream/aom/av1/encoder/rdopt.c",
            4758,
            c"analyze_single_states"
        );
        let prune_factor = if prune_level >= 2 { 6i64 } else { 5i64 };
        let newmv_off = (NEWMV as i32 - NEARESTMV as i32) as usize;
        let globalmv_off = (GLOBALMV as i32 - NEARESTMV as i32) as usize;

        for dir in 0..2 {
            let best_rd_s = search_state.single_state[dir][newmv_off][0]
                .rd
                .min(search_state.single_state[dir][globalmv_off][0].rd);
            for mode in 0..SINGLE_INTER_MODE_NUM as usize {
                let cnt = search_state.single_state_cnt[dir][mode] as usize;
                for i in 1..cnt {
                    let st = &mut search_state.single_state[dir][mode][i];
                    if st.rd != i64::MAX && (st.rd >> 3) * prune_factor > best_rd_s {
                        st.valid = 0;
                    }
                }
            }

            let best_rd_m = search_state.single_state_modelled[dir][newmv_off][0]
                .rd
                .min(search_state.single_state_modelled[dir][globalmv_off][0].rd);
            for mode in 0..SINGLE_INTER_MODE_NUM as usize {
                let cnt = search_state.single_state_modelled_cnt[dir][mode] as usize;
                for i in 1..cnt {
                    let st = &mut search_state.single_state_modelled[dir][mode][i];
                    if st.rd != i64::MAX && (st.rd >> 3) * prune_factor > best_rd_m {
                        st.valid = 0;
                    }
                }
            }
        }

        for dir in 0..2 {
            for mode in 0..SINGLE_INTER_MODE_NUM as usize {
                let cnt_s = search_state.single_state_cnt[dir][mode] as usize;
                let cnt_m = search_state.single_state_modelled_cnt[dir][mode] as usize;
                let max_candidates = cnt_s.max(cnt_m);
                let mut count = 0usize;
                for i in 0..cnt_s {
                    let st = search_state.single_state[dir][mode][i];
                    if st.rd == i64::MAX {
                        break;
                    }
                    if st.valid != 0 {
                        search_state.single_rd_order[dir][mode][count] = st.ref_frame;
                        count += 1;
                    }
                }
                if count >= max_candidates {
                    continue;
                }
                for i in 0..cnt_m {
                    if count >= max_candidates {
                        break;
                    }
                    let st_m = search_state.single_state_modelled[dir][mode][i];
                    if st_m.rd == i64::MAX {
                        break;
                    }
                    if st_m.valid == 0 {
                        continue;
                    }
                    let rf = st_m.ref_frame as i32;
                    let already = search_state.single_rd_order[dir][mode][..count]
                        .iter()
                        .any(|&r| r as i32 == rf);
                    if already {
                        continue;
                    }
                    let mut valid = 1i32;
                    for j in 0..cnt_s {
                        if rf == search_state.single_state[dir][mode][j].ref_frame as i32 {
                            valid = search_state.single_state[dir][mode][j].valid;
                            break;
                        }
                    }
                    if valid != 0 {
                        search_state.single_rd_order[dir][mode][count] = rf as MV_REFERENCE_FRAME;
                        count += 1;
                    }
                }
            }
        }
    }

    pub(super) fn compound_skip_get_candidates(
        prune_level: i32,
        search_state: &InterModeSearchState,
        dir: usize,
        mode: PREDICTION_MODE,
    ) -> usize {
        let mode_offset = (mode as i32 - NEARESTMV as i32) as usize;
        let state = &search_state.single_state[dir][mode_offset];
        let state_modelled = &search_state.single_state_modelled[dir][mode_offset];
        let mut max_candidates = 0usize;
        for i in 0..FWD_REFS as usize {
            if search_state.single_rd_order[dir][mode_offset][i] as i32 == NONE_FRAME as i32 {
                break;
            }
            max_candidates += 1;
        }
        let mut candidates = max_candidates;
        if prune_level >= 2 {
            candidates = candidates.min(2);
        }
        if prune_level >= 3 {
            if state[0].rd != i64::MAX
                && state_modelled[0].rd != i64::MAX
                && state[0].ref_frame as i32 == state_modelled[0].ref_frame as i32
            {
                candidates = 1;
            }
            if mode as i32 == NEARMV as i32 || mode as i32 == GLOBALMV as i32 {
                candidates = 1;
            }
        }
        if prune_level >= 4 {
            candidates = candidates.min(1);
        }
        candidates
    }

    pub(super) fn compound_skip_by_single_states(
        prune_level: i32,
        search_state: &InterModeSearchState,
        this_mode: PREDICTION_MODE,
        ref_frame: MV_REFERENCE_FRAME,
        second_ref_frame: MV_REFERENCE_FRAME,
        mbmi_ext: &MB_MODE_INFO_EXT,
    ) -> bool {
        let refs = [ref_frame, second_ref_frame];
        let mode = [compound_ref0_mode(this_mode), compound_ref1_mode(this_mode)];
        let mode_offset = [
            (mode[0] as i32 - NEARESTMV as i32) as usize,
            (mode[1] as i32 - NEARESTMV as i32) as usize,
        ];
        let mode_dir = [
            usize::from(refs[0] as i32 > GOLDEN_FRAME as i32),
            usize::from(refs[1] as i32 > GOLDEN_FRAME as i32),
        ];
        let mut ref_searched = [false; 2];
        let mut ref_mv_match = [true; 2];

        for i in 0..2 {
            let cnt = search_state.single_state_cnt[mode_dir[i]][mode_offset[i]] as usize;
            let state = &search_state.single_state[mode_dir[i]][mode_offset[i]];
            for st in &state[..cnt] {
                if st.ref_frame as i32 == refs[i] as i32 {
                    ref_searched[i] = true;
                    break;
                }
            }
        }

        let ref_set = get_drl_refmv_count(mbmi_ext, refs, this_mode);
        for i in 0..2 {
            if !ref_searched[i]
                || (mode[i] as i32 != NEARESTMV as i32 && mode[i] as i32 != NEARMV as i32)
            {
                continue;
            }
            let single_refs = [refs[i], NONE_FRAME as MV_REFERENCE_FRAME];
            for ref_mv_idx in 0..ref_set {
                let mut single_mv = int_mv { as_int: 0 };
                let mut comp_mv = int_mv { as_int: 0 };
                get_this_mv(
                    &mut single_mv,
                    mode[i],
                    0,
                    ref_mv_idx,
                    0,
                    single_refs,
                    mbmi_ext,
                );
                get_this_mv(
                    &mut comp_mv,
                    this_mode,
                    i as i32,
                    ref_mv_idx,
                    0,
                    refs,
                    mbmi_ext,
                );
                if mv_bits(single_mv).0 != mv_bits(comp_mv).0 {
                    ref_mv_match[i] = false;
                    break;
                }
            }
        }

        for i in 0..2 {
            if !ref_searched[i] || !ref_mv_match[i] {
                continue;
            }
            let candidates =
                compound_skip_get_candidates(prune_level, search_state, mode_dir[i], mode[i]);
            let ref_order = &search_state.single_rd_order[mode_dir[i]][mode_offset[i]];
            let matched = ref_order[..candidates]
                .iter()
                .any(|&r| r as i32 == refs[i] as i32);
            if !matched {
                return true;
            }
        }
        false
    }

    #[inline]
    pub(super) fn record_best_compound(
        reference_mode: REFERENCE_MODE,
        rd_stats: &RD_STATS,
        comp_pred: bool,
        rdmult: i32,
        search_state: &mut InterModeSearchState,
        compmode_cost: i32,
    ) {
        let (single_rate, hybrid_rate) = if reference_mode as i32 == REFERENCE_MODE_SELECT as i32 {
            ((rd_stats.rate - compmode_cost) as i64, rd_stats.rate as i64)
        } else {
            (rd_stats.rate as i64, (rd_stats.rate + compmode_cost) as i64)
        };
        let single_rd = rdcost_i64(single_rate, rd_stats.dist, rdmult);
        let hybrid_rd = rdcost_i64(hybrid_rate, rd_stats.dist, rdmult);
        if !comp_pred {
            if single_rd < search_state.best_pred_rd[SINGLE_REFERENCE as usize] {
                search_state.best_pred_rd[SINGLE_REFERENCE as usize] = single_rd;
            }
        } else if single_rd < search_state.best_pred_rd[COMPOUND_REFERENCE as usize] {
            search_state.best_pred_rd[COMPOUND_REFERENCE as usize] = single_rd;
        }
        if hybrid_rd < search_state.best_pred_rd[REFERENCE_MODE_SELECT as usize] {
            search_state.best_pred_rd[REFERENCE_MODE_SELECT as usize] = hybrid_rd;
        }
    }

    pub(super) fn handle_winner_cand(
        mbmi: &MB_MODE_INFO,
        cands: &mut [motion_mode_candidate; 10],
        num_motion_mode_cand: &mut i32,
        max_winner_motion_mode_cand: i32,
        this_rd: i64,
        motion_mode_cand: &mut motion_mode_candidate,
        skip_motion_mode: i32,
    ) {
        let num = *num_motion_mode_cand;
        let mut loc = num;
        for j in 0..num {
            if this_rd < cands[j as usize].rd_cost {
                loc = j;
                break;
            }
        }
        if loc < max_winner_motion_mode_cand {
            if num > 0 && loc < max_winner_motion_mode_cand - 1 {
                let copy_end = num.min(max_winner_motion_mode_cand - 1) as usize;
                let loc_u = loc as usize;
                cands.copy_within(loc_u..copy_end, loc_u + 1);
            }
            motion_mode_cand.mbmi = *mbmi;
            motion_mode_cand.rd_cost = this_rd;
            motion_mode_cand.skip_motion_mode = skip_motion_mode;
            cands[loc as usize] = *motion_mode_cand;
            *num_motion_mode_cand = max_winner_motion_mode_cand.min(*num_motion_mode_cand + 1);
        }
    }

    #[inline]
    pub(super) fn skip_interp_filter_search(
        encoding_mode: MODE,
        reference_mode: REFERENCE_MODE,
        skip_ifs_sf: i32,
        winner_mode_ifs: i32,
        is_single_pred: bool,
    ) -> bool {
        if encoding_mode as i32 == REALTIME as i32 {
            reference_mode as i32 == SINGLE_REFERENCE as i32
                && (skip_ifs_sf != 0 || winner_mode_ifs != 0)
        } else if encoding_mode as i32 == GOOD as i32 {
            skip_ifs_sf != 0 && is_single_pred
        } else {
            false
        }
    }

    #[inline]
    pub(super) fn compute_intrabc_mv_limits(
        dir: IntrabcMotionDirection,
        tile: &TileInfo,
        mi_row: i32,
        mi_col: i32,
        sb_row: i32,
        sb_col: i32,
        mib_size: i32,
        w: i32,
        h: i32,
    ) -> FullMvLimits {
        match dir {
            IBC_MOTION_ABOVE => FullMvLimits {
                col_min: (tile.mi_col_start - mi_col) * MI_SIZE,
                col_max: (tile.mi_col_end - mi_col) * MI_SIZE - w,
                row_min: (tile.mi_row_start - mi_row) * MI_SIZE,
                row_max: (sb_row * mib_size - mi_row) * MI_SIZE - h,
            },
            IBC_MOTION_LEFT => {
                let bottom_coded_mi_edge = ((sb_row + 1) * mib_size).min(tile.mi_row_end);
                FullMvLimits {
                    col_min: (tile.mi_col_start - mi_col) * MI_SIZE,
                    col_max: (sb_col * mib_size - mi_col) * MI_SIZE - w,
                    row_min: (tile.mi_row_start - mi_row) * MI_SIZE,
                    row_max: (bottom_coded_mi_edge - mi_row) * MI_SIZE - h,
                }
            }
            _ => {
                c_assert!(
                    false,
                    c"0",
                    c"upstream/aom/av1/encoder/rdopt.c",
                    3421,
                    c"rd_pick_intrabc_mode_sb"
                );
                FullMvLimits {
                    col_min: 0,
                    col_max: 0,
                    row_min: 0,
                    row_max: 0,
                }
            }
        }
    }

    #[inline]
    pub(super) fn calculate_cost_from_tpl_data(
        sb_size: BLOCK_SIZE,
        tpl_bsize_1d: i32,
        tpl_data_count: i32,
        tpl_stride: i32,
        tpl_inter_cost: &[i64],
        tpl_intra_cost: &[i64],
        bsize: BLOCK_SIZE,
        mi_row: i32,
        mi_col: i32,
        inter_cost: &mut i64,
        intra_cost: &mut i64,
    ) {
        let len = (block_size_wide[sb_size as usize] as i32 / tpl_bsize_1d)
            * (block_size_high[sb_size as usize] as i32 / tpl_bsize_1d);
        if tpl_data_count == len {
            let tpl_bsize = convert_length_to_bsize(tpl_bsize_1d);
            let tplw = mi_size_wide[tpl_bsize as usize] as i32;
            let tplh = mi_size_high[tpl_bsize as usize] as i32;
            let nw = mi_size_wide[bsize as usize] as i32 / tplw;
            let nh = mi_size_high[bsize as usize] as i32 / tplh;
            if nw >= 1 && nh >= 1 {
                let of_h = mi_row % mi_size_high[sb_size as usize] as i32;
                let of_w = mi_col % mi_size_wide[sb_size as usize] as i32;
                let start = of_h / tplh * tpl_stride + of_w / tplw;
                for k in 0..nh {
                    for l in 0..nw {
                        let idx = (start + k * tpl_stride + l) as usize;
                        *inter_cost += tpl_inter_cost[idx];
                        *intra_cost += tpl_intra_cost[idx];
                    }
                }
                *inter_cost /= (nw * nh) as i64;
                *intra_cost /= (nw * nh) as i64;
            }
        }
    }

    #[inline]
    pub(super) fn should_skip_newmv_by_sse(
        skip_newmv_mode_based_on_sse: i32,
        bsize: BLOCK_SIZE,
        best_pred_sse: u32,
        this_sse: u32,
    ) -> bool {
        if skip_newmv_mode_based_on_sse == 0 {
            return false;
        }
        let th_idx = skip_newmv_mode_based_on_sse - 1;
        let pix_idx = num_pels_log2_lookup[bsize as usize] as i32 - 4;
        const SCALE_FACTOR: [[f64; 11]; 3] = [
            [0.7, 0.7, 0.7, 0.7, 0.7, 0.8, 0.8, 0.9, 0.9, 0.9, 0.9],
            [0.7, 0.7, 0.7, 0.7, 0.8, 0.8, 1.0, 1.0, 1.0, 1.0, 1.0],
            [0.7, 0.7, 0.7, 0.7, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0],
        ];
        c_assert!(
            pix_idx >= 0,
            c"pix_idx >= 0",
            c"upstream/aom/av1/encoder/rdopt.c",
            3121,
            c"handle_inter_mode"
        );
        c_assert!(
            th_idx <= 2,
            c"th_idx <= 2",
            c"upstream/aom/av1/encoder/rdopt.c",
            3122,
            c"handle_inter_mode"
        );
        (best_pred_sse as f64) < SCALE_FACTOR[th_idx as usize][pix_idx as usize] * this_sse as f64
    }

    #[inline]
    pub(super) fn init_mbmi_fields(
        mbmi: &mut MB_MODE_INFO,
        curr_mode: PREDICTION_MODE,
        ref_frames: [MV_REFERENCE_FRAME; 2],
    ) {
        mbmi.set_ref_mv_idx(0);
        mbmi.mode = curr_mode;
        mbmi.uv_mode = UV_DC_PRED as UV_PREDICTION_MODE;
        mbmi.ref_frame = ref_frames;
        mbmi.palette_mode_info.palette_size = [0; 2];
        mbmi.filter_intra_mode_info.use_filter_intra = 0;
        mbmi.mv[1].as_int = 0;
        mbmi.mv[0].as_int = 0;
        mbmi.motion_mode = SIMPLE_TRANSLATION as MOTION_MODE;
        mbmi.interintra_mode = (II_DC_PRED as i32 - 1) as INTERINTRA_MODE;
    }

    // ---- Shared frame & block snapshot types for safe RD orchestration ----

    #[derive(Copy, Clone)]
    pub(super) struct FrameConfig {
        pub num_planes: i32,
        pub cm_width: i32,
        pub cm_height: i32,
        pub show_frame: i32,
        pub frame_is_intra_only: bool,
        pub frame_is_kf_gf_arf: bool,
        pub reference_mode: REFERENCE_MODE,
        pub interp_filter: InterpFilter,
        pub switchable_motion_mode: bool,
        pub allow_warped_motion: bool,
        pub allow_high_precision_mv: bool,
        pub cur_frame_force_integer_mv: bool,
        pub allow_screen_content_tools: bool,
        pub enable_interintra_compound: bool,
        pub enable_masked_compound: bool,
        pub enable_dual_filter: bool,
        pub mib_size: i32,
        pub mib_size_log2: i32,
        pub skip_mode_flag: i32,
        pub skip_mode_ref_idx_0: i32,
        pub skip_mode_ref_idx_1: i32,
        pub speed: i32,
        pub encoding_mode: MODE,
        pub tuning: aom_tune_metric,
        pub sharpness: i32,
        pub arnr_max_frames: i32,
        pub enable_obmc: bool,
        pub enable_reduced_reference_set: bool,
        pub enable_onesided_comp: bool,
        pub enable_global_motion: bool,
        pub enable_palette: bool,
        pub enable_tpl_model: bool,
        pub enable_intrabc: bool,
        pub enable_smooth_intra: bool,
        pub enable_paeth_intra: bool,
        pub enable_angle_delta: bool,
        pub allow_intrabc: bool,
        pub motion_vector_unit_test: u32,
        pub ref_frame_flags: i32,
        pub all_one_sided_refs: i32,
        pub prune_ref_frame_mask: i32,
        pub keep_single_ref_frame_mask: i32,
        pub is_src_frame_alt_ref: i32,
        pub frames_since_golden: i32,
        pub gf_group_size: i32,
        pub update_type: FRAME_UPDATE_TYPE,
        pub prune_obmc: bool,
        pub mv_step_param: i32,
        pub ref_frame_dist_info: RefFrameDistanceInfo,
        pub selective_ref_cfg: SelectiveRefFrameCfg,
        pub ref_display_order_hint: [u32; 7],
        pub global_motion_wmtype: [TransformationType; 8],
        pub mi_rows: i32,
        pub mi_cols: i32,
        // Speed features used by rdopt
        pub sf_inter_mode_rd_model_estimation: i32,
        pub sf_txfm_rd_gate_level: [i32; 3],
        pub sf_extra_prune_warped: i32,
        pub sf_bias_warp_mode_rd_scale_pct: f32,
        pub sf_bias_obmc_mode_rd_scale_pct: f32,
        pub sf_reduce_inter_modes: i32,
        pub sf_prune_mode_search_simple_translation: i32,
        pub sf_prune_inter_modes_based_on_tpl: i32,
        pub sf_skip_repeated_ref_mv: i32,
        pub sf_prune_ref_mv_idx_search: i32,
        pub sf_model_based_post_interp_filter_breakout: i32,
        pub sf_disable_onesided_comp: i32,
        pub sf_alt_ref_search_fp: i32,
        pub sf_prune_single_ref: i32,
        pub sf_prune_nearmv_using_neighbors: PRUNE_NEARMV_LEVEL,
        pub sf_prune_comp_search_by_single_result: i32,
        pub sf_prune_compound_using_single_ref: i32,
        pub sf_skip_ext_comp_nearmv_mode: i32,
        pub sf_prune_ext_comp_using_neighbors: i32,
        pub sf_prune_comp_using_best_single_mode_ref: i32,
        pub sf_prune_nearest_near_mv_using_refmv_weight: i32,
        pub sf_limit_inter_mode_cands: i32,
        pub sf_limit_txfm_eval_per_mode: i32,
        pub sf_inter_mode_txfm_breakout: i32,
        pub sf_skip_arf_compound: i32,
        pub sf_prune_ref_frame_for_rect_partitions: i32,
        pub sf_prune_inter_modes_if_skippable: i32,
        pub sf_skip_cmp_using_top_cmp_avg_est_rd_lvl: i32,
        pub sf_adaptive_rd_thresh: i32,
        pub sf_reduce_search_range: i32,
        pub sf_warp_search_method: SEARCH_METHODS,
        pub sf_warp_search_iters: i32,
        pub sf_use_intrabc: i32,
        pub sf_intrabc_search_level: i32,
        pub sf_hash_max_8x8_intrabc_blocks: i32,
        pub sf_prune_zero_mv_with_sse: i32,
        pub sf_motion_mode_for_winner_cand: i32,
        pub sf_multi_winner_mode_type: MULTI_WINNER_MODE_TYPE,
        pub sf_winner_mode_ifs: i32,
        pub sf_skip_interp_filter_search: i32,
        pub sf_max_intra_bsize: BLOCK_SIZE,
        pub sf_intra_y_mode_mask: [i32; 5],
        pub sf_skip_intra_in_interframe: i32,
        pub sf_prune_luma_odd_delta_angles_in_intra: i32,
        pub sf_disable_smooth_intra: i32,
        pub sf_weighted_chroma_distortion: i32,
        pub sf_prune_inter_tx_split_rd_eval_lvl: i32,
        pub sf_use_nonrd_pick_mode: i32,
        pub sf_rt_use_intrabc: i32,
        pub sf_use_simple_rd_model: i32,
        pub sf_skip_newmv_mode_based_on_sse: i32,
        pub sf_use_real_time_ref_set: i32,
        pub sf_prune_inter_modes_wrt_gf_arf_based_on_sad: i32,
        pub sf_mode_search_skip_flags: u32,
        pub sf_prune_inter_modes_with_golden_ref: i32,
        pub sf_num_inter_modes_for_tx_search: i32,
        pub sf_prune_intra_mode_based_on_mv_range: BLOCK_SIZE,
        pub sf_tpl_stats_ready: bool,
    }

    #[derive(Copy, Clone)]
    pub(super) struct BlockContext {
        pub mi_row: i32,
        pub mi_col: i32,
        pub width: u8,
        pub height: u8,
        pub bd: i32,
        pub is_hbd: bool,
        pub qindex: i32,
        pub rdmult: i32,
        pub source_variance: u32,
        pub left_available: bool,
        pub up_available: bool,
        pub is_chroma_ref: bool,
        pub lossless: [i32; 8],
        pub tile: TileInfo,
        pub segment_id: u8,
        pub partition: PARTITION_TYPE,
        pub num_4x4_blk: i32,
        pub use_mb_mode_cache: i32,
        pub must_find_valid_partition: i32,
        pub seg_ref_active: bool,
        pub seg_ref_data: i32,
        pub seg_skip_active: bool,
    }

    #[derive(Copy, Clone)]
    pub(super) struct CoreInterModeSFArgs {
        pub skip_ref_frame_mask: i32,
        pub reach_first_comp_mode: i32,
        pub mode_thresh_mul_fact: i32,
        pub num_single_modes_processed: i32,
        pub prune_cpd_using_sr_stats_ready: i32,
    }

    #[derive(Copy, Clone)]
    pub(super) enum XStateUpdate {
        SetSkipTxfm(u8),
        OrSkipTxfm(u8),
        SetCompoundIdx(u8),
        SetWinnerModeCount(i32),
        SetCompRdStatsIdx(i32),
        SetInterModesNum(i32),
        ResetPredSseAndWarp,
        ResetSegSkipPredArrays,
        InitBestPredMvSad,
        InitRefMvEntry(usize),
        UpdateBestPredMvSad { dir: usize, val: i32 },
        InitCompAvgEstRd(i32),
        InitTopTxNoSplitRd(i32),
        SetCtxSkipTxfm(u8),
    }

    #[derive(Copy, Clone)]
    pub(super) struct WinnerModeEntry {
        pub mbmi: MB_MODE_INFO,
        pub rd_cost: RD_STATS,
        pub rate_y: i32,
        pub rate_uv: i32,
        pub mode_index: THR_MODES,
    }

    #[derive(Copy, Clone)]
    pub(super) struct IntraYModeOut {
        pub valid: bool,
        pub rd_stats_y: RD_STATS,
        pub mode_cost_y: i32,
        pub intra_rd_y: i64,
    }

    #[derive(Copy, Clone)]
    pub(super) struct IntraSbyOut {
        pub intra_yrd: i64,
        pub rate_y: i32,
        pub dist_y: i64,
    }

    #[derive(Copy, Clone)]
    pub(super) struct IntraSbuvOut {
        pub rate_uv: i32,
        pub dist_uv: i64,
    }

    pub(super) struct TxTypeMapScratch {
        buf: [MaybeUninit<u8>; 1024],
        len: usize,
    }

    impl TxTypeMapScratch {
        #[inline]
        pub(super) const fn new() -> Self {
            Self {
                buf: [MaybeUninit::uninit(); 1024],
                len: 0,
            }
        }

        #[inline]
        pub(super) fn write_from_slice(&mut self, src: &[u8]) {
            let n = src.len().min(self.buf.len());
            for (dst, &v) in self.buf[..n].iter_mut().zip(src[..n].iter()) {
                dst.write(v);
            }
            self.len = n;
        }

        #[inline]
        pub(super) fn as_uninit_slice(&self) -> (&[MaybeUninit<u8>], usize) {
            (&self.buf, self.len)
        }
    }

    #[derive(Copy, Clone)]
    pub(super) enum RdoptQuery {
        ReferenceModeCtx,
        SkipTxfmCtx,
        SkipModeCtx,
        IsCflAllowed,
        IsInterpNeeded,
        IsNontransGlobalMotion,
        IsAnyMaskedCompoundUsed(BLOCK_SIZE),
        IsRefScaled(MV_REFERENCE_FRAME),
        SwitchableRate(InterpFilter, bool),
        TxSizeCost(BLOCK_SIZE, TX_SIZE),
        IntraModeInfoCostUv(BLOCK_SIZE, i32),
        StoreCflRequiredRdo,
        XSkipTxfm,
        XWinnerModeCount,
        XPredSse(usize),
        XTxModeSearchType,
        InterModeRdModelReady(BLOCK_SIZE),
        PickedRefFramesMask(BLOCK_SIZE, i32),
        BlockTempVar(BLOCK_SIZE),
    }

    pub(super) enum TxMapOp<'a> {
        Save(&'a mut TxTypeMapScratch, usize),
        Restore(&'a TxTypeMapScratch),
        CopyXdToCtx,
        CopyCtxToXd,
    }

    #[derive(Copy, Clone)]
    pub(super) enum MbmiRateQuery<'a> {
        GlobalMvModeBias(&'a MB_MODE_INFO),
        IncreaseMotionModeRate(&'a MB_MODE_INFO, i32),
        IsWinnerModeProcessingEnabled(&'a MB_MODE_INFO, i32),
    }

    pub(super) enum MvOp<'a> {
        GetRefMv(i32),
        GetRefMvFromStack(i32, [MV_REFERENCE_FRAME; 2], i32),
        IsFullMvInRangeFromMv(MV),
        ClampAndCheck(int_mv, bool, bool),
        ClampInRange(&'a mut int_mv, i32),
        MvBitCost(MV, MV),
    }

    #[derive(Copy, Clone)]
    pub(super) enum MvOpResult {
        Mv(int_mv),
        Bool(bool),
        Clamped(int_mv, bool),
        Cost(i32),
        Unit,
    }

    pub(super) enum PredOp<'a> {
        SetDefaultInterpFilters(&'a mut MB_MODE_INFO, InterpFilter),
        SetRefPtrsAndPre(
            MV_REFERENCE_FRAME,
            MV_REFERENCE_FRAME,
            &'a [[buf_2d; 3]; 8],
            i32,
        ),
        RestoreDstBuf(BUFFER_SET, i32),
        EncBuildInterPredictor(i32, i32, Option<&'a BUFFER_SET>, BLOCK_SIZE, i32, i32),
        BuildObmcInterPrediction(&'a mut HandleInterModeArgs),
        BuildObmcInterPredictorsSb,
        SetupObmcNeighborPreds(
            BLOCK_SIZE,
            i32,
            i32,
            &'a mut HandleInterModeArgs,
            bool,
            bool,
        ),
        CollectNeighborsRefCounts,
        SetTxfmCtxs(TX_SIZE, bool),
    }

    pub(super) enum WarpOp<'a> {
        MotionModeAllowed(bool),
        FindSamples(usize),
        SelectAndProject(usize, i32, BLOCK_SIZE, i32, i32, &'a mut MB_MODE_INFO),
        RefineWarpedMv(usize, i32, BLOCK_SIZE, MV, SEARCH_METHODS, i32),
        SegSkipGmAndWarp(BLOCK_SIZE, i32, i32, MV_REFERENCE_FRAME, bool, bool),
    }

    #[derive(Copy, Clone)]
    pub(super) enum WarpOpResult {
        MotionMode(MOTION_MODE),
        Samples(i32),
        Projected(bool),
        Unit,
    }

    #[derive(Copy, Clone)]
    pub(super) enum InterModesOp<'a> {
        GetEstRateDist(BLOCK_SIZE, i64),
        DataPush(BLOCK_SIZE, i64, i64, i32),
        InfoPush(
            i32,
            i64,
            i64,
            &'a RD_STATS,
            &'a RD_STATS,
            &'a RD_STATS,
            &'a MB_MODE_INFO,
        ),
        SortAndCap(i32),
        ReadCand(i32),
        CheckTxfmEval(BLOCK_SIZE, i64, i64, i32),
    }

    #[derive(Copy, Clone)]
    pub(super) enum InterModesResult {
        Est(Option<(i32, i64)>),
        Sorted(i32, i64),
        Cand(MB_MODE_INFO, i64, i32, i64),
        Bool(bool),
        Unit,
    }

    #[derive(Copy, Clone)]
    pub(super) enum WinnerCtxOp<'a> {
        StoreWinner {
            mbmi: &'a MB_MODE_INFO,
            rd_stats: Option<&'a RD_STATS>,
            rd_stats_y: Option<&'a RD_STATS>,
            rd_stats_uv: Option<&'a RD_STATS>,
            mode_enum: THR_MODES,
            bsize: BLOCK_SIZE,
            rd: i64,
            multi_type: i32,
            txfm_done: i32,
        },
        ZeroWinner(BLOCK_SIZE, i32),
        GetWinner(i32),
        SetModeEvalParams(MODE_EVAL_TYPE),
        StoreCodingContext(i32),
        StoreIntraPickContext,
        UpdateRdThreshFact(i32, BLOCK_SIZE, THR_MODES, THR_MODES, THR_MODES),
    }

    pub(super) enum DistortionOp<'a> {
        VarianceStats(BLOCK_SIZE),
        Sse(BLOCK_SIZE),
        VfSse(BLOCK_SIZE, usize),
        SubtractAndPixelDiffDist(i32, BLOCK_SIZE),
        ModelRdSb {
            model_type: usize,
            bsize: BLOCK_SIZE,
            plane_from: i32,
            plane_to: i32,
            est_rate: &'a mut i32,
            est_dist: &'a mut i64,
            skip_txfm: Option<&'a mut u8>,
            sse: Option<&'a mut i64>,
        },
    }

    #[derive(Copy, Clone)]
    pub(super) enum DistortionResult {
        Pair(i64, i64),
        U32(u32),
        I64(i64),
        Unit,
    }

    pub(super) enum TplNbOp<'a> {
        FindRefMatchInNbs(i32, i32),
        BlockLevelTplStats(BLOCK_SIZE, i32, i32, &'a [i32; 7], &'a mut PruneInfoFromTpl),
        CostFromTplData(BLOCK_SIZE, i32, i32, &'a mut i64, &'a mut i64),
    }

    pub(super) enum IntraOp<'a> {
        PickSby(BLOCK_SIZE, i64),
        PickSbuv(BLOCK_SIZE),
        SetYModeAndDeltaAngle(i32, i32),
        HandleIntraY {
            state: &'a mut IntraModeSearchState,
            bsize: BLOCK_SIZE,
            intra_ref_frame_cost: u32,
            best_rd: i64,
            best_model_rd: &'a mut i64,
            top_intra_model_rd: &'a mut [i64; 4],
        },
        SearchIntraUv {
            state: &'a mut IntraModeSearchState,
            bsize: BLOCK_SIZE,
            intra_rd_stats: &'a mut RD_STATS,
            best_intra_rd_stats_y: &'a mut RD_STATS,
            intra_rd_stats_uv: &'a mut RD_STATS,
            best_rd: i64,
        },
        SearchPalette {
            state: &'a mut IntraModeSearchState,
            bsize: BLOCK_SIZE,
            intra_ref_frame_cost: u32,
            this_rd_cost: &'a mut RD_STATS,
            best_rd: i64,
        },
        RestoreUvColorMap,
    }

    #[derive(Copy, Clone)]
    pub(super) enum IntraOpResult {
        Sby(IntraSbyOut),
        Sbuv(IntraSbuvOut),
        IntraY(IntraYModeOut),
        Bool(bool),
        I32(i32),
        Unit,
    }

    pub(super) trait RdoptOps {
        fn frame_config(&self, bsize: BLOCK_SIZE) -> FrameConfig;
        fn block_ctx(&self) -> BlockContext;
        fn read_mbmi(&self) -> MB_MODE_INFO;
        fn write_mbmi(&mut self, mbmi: &MB_MODE_INFO);
        fn tx_map_op(&mut self, op: TxMapOp<'_>);
        fn with_mode_costs<R>(&self, f: impl FnOnce(&ModeCosts) -> R) -> R;
        fn with_mbmi_ext<R>(&self, f: impl FnOnce(&MB_MODE_INFO_EXT) -> R) -> R;
        fn query_i32(&self, q: RdoptQuery) -> i32;
        fn mbmi_rate_query(&self, q: MbmiRateQuery<'_>) -> f64;
        fn read_x_pred_info(
            &self,
        ) -> (
            SelectiveRefFrameBlock,
            Option<MB_MODE_INFO>,
            Option<MB_MODE_INFO>,
            Option<MB_MODE_INFO>,
        );
        fn read_xd_bufs(&self) -> (BUFFER_SET, *mut u8);
        fn read_search_state_threshes(
            &self,
            segment_id: u8,
            bsize: BLOCK_SIZE,
        ) -> ([i32; 169], [i32; 169]);
        fn update_x_state(&mut self, op: XStateUpdate);
        fn ref_frame_cost_ctxs(&self) -> RefFrameCostCtxs;
        fn mv_op(&self, op: MvOp<'_>) -> MvOpResult;
        fn pred_op(&mut self, op: PredOp<'_>);
        fn warp_op(&mut self, op: WarpOp<'_>) -> WarpOpResult;
        fn inter_modes_op(&mut self, op: InterModesOp<'_>) -> InterModesResult;
        fn winner_ctx_op(&mut self, op: WinnerCtxOp<'_>) -> Option<WinnerModeEntry>;
        fn distortion_op(&mut self, op: DistortionOp<'_>) -> DistortionResult;
        fn tpl_nb_op(&self, op: TplNbOp<'_>) -> (bool, bool);
        fn intra_op(&mut self, op: IntraOp<'_>) -> IntraOpResult;
        fn single_motion_search(
            &mut self,
            bsize: BLOCK_SIZE,
            ref_idx: i32,
            rate_mv: &mut i32,
            search_range: i32,
            mode_info: Option<&mut [inter_mode_info; 3]>,
            best_mv: &mut int_mv,
            args: Option<(
                &mut HandleInterModeArgs,
                &mut InterModeSearchState,
                &mut [INTERINTRA_MODE; 8],
            )>,
        );
        fn handle_inter_intra_mode(
            &mut self,
            bsize: BLOCK_SIZE,
            args: &mut HandleInterModeArgs,
            search_state: &mut InterModeSearchState,
            interintra_modes: &mut [INTERINTRA_MODE; 8],
            ref_best_rd: i64,
            rate_mv: &mut i32,
            rate2: &mut i32,
            orig_dst: &BUFFER_SET,
        ) -> i32;
        fn compound_type_rd(
            &mut self,
            args: &mut HandleInterModeArgs,
            search_state: &mut InterModeSearchState,
            interintra_modes: &mut [INTERINTRA_MODE; 8],
            bsize: BLOCK_SIZE,
            cur_mv: &mut [int_mv; 2],
            mode_search_mask: i32,
            masked_compound_used: i32,
            orig_dst: &BUFFER_SET,
            tmp_dst: &BUFFER_SET,
            rate_mv: &mut i32,
            best_rd_compound: &mut i64,
            rd_stats: &mut RD_STATS,
            ref_best_rd: i64,
            skip_rd_1: i64,
            is_luma_interp_done: &mut i32,
            rd_thresh: i64,
        ) -> i32;
        fn interpolation_filter_search(
            &mut self,
            bsize: BLOCK_SIZE,
            tmp_dst: &BUFFER_SET,
            orig_dst: &BUFFER_SET,
            rd: &mut i64,
            rs: &mut i32,
            skip_build_pred: &mut i32,
            args: &mut HandleInterModeArgs,
            search_state: &mut InterModeSearchState,
            interintra_modes: &mut [INTERINTRA_MODE; 8],
            ref_best_rd: i64,
        ) -> i64;
        fn txfm_search(
            &mut self,
            bsize: BLOCK_SIZE,
            rd_stats: &mut RD_STATS,
            rd_stats_y: &mut RD_STATS,
            rd_stats_uv: &mut RD_STATS,
            mode_rate: i32,
            ref_best_rd: i64,
        ) -> bool;
        fn fast_interp_search_exec(
            &mut self,
            mi_row: i32,
            mi_col: i32,
            bsize: BLOCK_SIZE,
            is_240p_or_lesser: bool,
            use_simple_rd_model: bool,
            interp_filter: InterpFilter,
            enable_dual_filter: bool,
            num_planes: i32,
            rdmult: i32,
        ) -> bool;
        fn refine_winner_yrd_and_uvrd(
            &mut self,
            bsize: BLOCK_SIZE,
            is_inter: bool,
            use_recursive: bool,
            num_planes: i32,
            rd_stats_y: &mut RD_STATS,
            rd_stats_uv: &mut RD_STATS,
        );
        fn setup_ref_mvs(
            &mut self,
            ref_frame: MV_REFERENCE_FRAME,
            bsize: BLOCK_SIZE,
            yv12_mb: Option<&mut [[buf_2d; 3]; 8]>,
        );
        fn intrabc_search_and_eval(
            &mut self,
            bsize: BLOCK_SIZE,
            best_rd: i64,
            rd_stats: &mut RD_STATS,
            cfg: &FrameConfig,
            blk: &BlockContext,
        ) -> i64;
        fn nn_predict_skip_intra(
            &self,
            is_sd: bool,
            qindex: i32,
            bd: i32,
            features: &mut [f32; 6],
        ) -> [f32; 2];
    }

    // ---- Thin safe wrappers over `RdoptOps` (0 unsafe) ----

    #[inline]
    fn get_ref_mv(ops: &impl RdoptOps, ref_idx: i32) -> int_mv {
        match ops.mv_op(MvOp::GetRefMv(ref_idx)) {
            MvOpResult::Mv(m) => m,
            _ => unreachable!(),
        }
    }

    #[inline]
    fn get_ref_mv_from_stack(
        ops: &impl RdoptOps,
        ref_idx: i32,
        ref_frame: [MV_REFERENCE_FRAME; 2],
        idx: i32,
    ) -> int_mv {
        match ops.mv_op(MvOp::GetRefMvFromStack(ref_idx, ref_frame, idx)) {
            MvOpResult::Mv(m) => m,
            _ => unreachable!(),
        }
    }

    #[inline]
    fn mv_bit_cost(ops: &impl RdoptOps, mv: MV, ref_mv: MV) -> i32 {
        match ops.mv_op(MvOp::MvBitCost(mv, ref_mv)) {
            MvOpResult::Cost(c) => c,
            _ => unreachable!(),
        }
    }

    #[inline]
    fn check_newmv_joint_nonzero(ops: &impl RdoptOps, mbmi: &MB_MODE_INFO) -> bool {
        let this_mode = mbmi.mode as i32;
        if this_mode == NEW_NEWMV as i32 {
            let ref_mv_0 = get_ref_mv(ops, 0);
            let ref_mv_1 = get_ref_mv(ops, 1);
            if mv_bits(mbmi.mv[0]).0 == mv_bits(ref_mv_0).0
                || mv_bits(mbmi.mv[1]).0 == mv_bits(ref_mv_1).0
            {
                return false;
            }
        } else if this_mode == NEAREST_NEWMV as i32 || this_mode == NEAR_NEWMV as i32 {
            let ref_mv_1 = get_ref_mv(ops, 1);
            if mv_bits(mbmi.mv[1]).0 == mv_bits(ref_mv_1).0 {
                return false;
            }
        } else if this_mode == NEW_NEARESTMV as i32 || this_mode == NEW_NEARMV as i32 {
            let ref_mv_0 = get_ref_mv(ops, 0);
            if mv_bits(mbmi.mv[0]).0 == mv_bits(ref_mv_0).0 {
                return false;
            }
        } else if this_mode == NEWMV as i32 {
            let ref_mv_0 = get_ref_mv(ops, 0);
            if mv_bits(mbmi.mv[0]).0 == mv_bits(ref_mv_0).0 {
                return false;
            }
        }
        true
    }

    #[inline]
    fn adjust_rdcost(
        ops: &mut impl RdoptOps,
        cfg: &FrameConfig,
        bsize: BLOCK_SIZE,
        rdmult: i32,
        rd_cost: &mut RD_STATS,
        is_inter_pred: bool,
    ) {
        if (cfg.tuning == AOM_TUNE_IQ || cfg.tuning == AOM_TUNE_SSIMULACRA2) && is_inter_pred {
            rd_cost.dist += rd_cost.dist >> 3;
            rd_cost.rdcost += rd_cost.rdcost >> 3;
            return;
        }
        if cfg.sharpness != 3 || cfg.frame_is_kf_gf_arf {
            return;
        }
        let DistortionResult::Pair(src_var, rec_var) =
            ops.distortion_op(DistortionOp::VarianceStats(bsize))
        else {
            unreachable!()
        };
        if src_var <= rec_var {
            return;
        }
        let var_offset = src_var - rec_var;
        rd_cost.dist += var_offset;
        rd_cost.rdcost = rdcost(rd_cost.rate, rd_cost.dist, rdmult);
    }

    #[inline]
    fn adjust_cost(
        ops: &mut impl RdoptOps,
        cfg: &FrameConfig,
        bsize: BLOCK_SIZE,
        rdmult: i32,
        rd_cost: &mut i64,
        is_inter_pred: bool,
    ) {
        if (cfg.tuning == AOM_TUNE_IQ || cfg.tuning == AOM_TUNE_SSIMULACRA2) && is_inter_pred {
            *rd_cost += *rd_cost >> 3;
            return;
        }
        if cfg.sharpness != 3 || cfg.frame_is_kf_gf_arf {
            return;
        }
        let DistortionResult::Pair(src_var, rec_var) =
            ops.distortion_op(DistortionOp::VarianceStats(bsize))
        else {
            unreachable!()
        };
        if src_var <= rec_var {
            return;
        }
        let var_offset = src_var - rec_var;
        *rd_cost += rdcost(0, var_offset, rdmult);
    }

    #[inline]
    fn increase_motion_mode_rdstats(
        ops: &impl RdoptOps,
        cfg: &FrameConfig,
        this_mbmi: &MB_MODE_INFO,
        rd_stats: &mut RD_STATS,
        mut rd_stats_y: Option<&mut RD_STATS>,
        mut rd_stats_uv: Option<&mut RD_STATS>,
    ) {
        if rd_stats.rate == i32::MAX
            || rd_stats_y.as_ref().is_some_and(|s| s.rate == i32::MAX)
            || rd_stats_uv.as_ref().is_some_and(|s| s.rate == i32::MAX)
        {
            return;
        }
        let rd_bias_scale = if this_mbmi.motion_mode as i32 == WARPED_CAUSAL as i32 {
            cfg.sf_bias_warp_mode_rd_scale_pct as f64 / 100.0f64
        } else if this_mbmi.motion_mode as i32 == OBMC_CAUSAL as i32 {
            cfg.sf_bias_obmc_mode_rd_scale_pct as f64 / 100.0f64
        } else if this_mbmi.mode as i32 == GLOBALMV as i32
            || this_mbmi.mode as i32 == GLOBAL_GLOBALMV as i32
        {
            ops.mbmi_rate_query(MbmiRateQuery::GlobalMvModeBias(this_mbmi))
        } else {
            0.0f64
        };
        if rd_bias_scale <= 0.0f64 {
            return;
        }
        scale_rdstats(rd_stats, rd_bias_scale);
        if let Some(s) = rd_stats_y.as_deref_mut() {
            scale_rdstats(s, rd_bias_scale);
        }
        if let Some(s) = rd_stats_uv.as_deref_mut() {
            scale_rdstats(s, rd_bias_scale);
        }
    }

    #[inline]
    pub(super) fn build_cur_mv(
        ops: &impl RdoptOps,
        allow_high_precision_mv: bool,
        cur_frame_force_integer_mv: bool,
        mbmi: &MB_MODE_INFO,
        cur_mv: &mut [int_mv; 2],
        this_mode: PREDICTION_MODE,
        skip_repeated_ref_mv: i32,
    ) -> bool {
        let count = if has_second_ref(mbmi) { 2 } else { 1 };
        let mut ret = true;
        for i in 0..count {
            let mut this_mv = int_mv {
                as_int: INVALID_MV as u32,
            };
            let ok = ops.with_mbmi_ext(|ext| {
                get_this_mv(
                    &mut this_mv,
                    this_mode,
                    i as i32,
                    mbmi.ref_mv_idx() as i32,
                    skip_repeated_ref_mv,
                    mbmi.ref_frame,
                    ext,
                )
            });
            if ok == 0 {
                return false;
            }
            let single_mode = get_single_mode(this_mode, i as i32);
            if single_mode as i32 == NEWMV as i32 {
                let rft = ref_frame_type(mbmi.ref_frame) as usize;
                let idx = mbmi.ref_mv_idx() as usize;
                cur_mv[i] = ops.with_mbmi_ext(|ext| {
                    if i == 0 {
                        ext.ref_mv_stack[rft][idx].this_mv
                    } else {
                        ext.ref_mv_stack[rft][idx].comp_mv
                    }
                });
                // Intentionally matches upstream `rdopt.c`'s per-iteration `ret = get_this_mv(...)`
                // overwrite semantics for compound candidates.
                ret = true;
            } else {
                let MvOpResult::Clamped(clamped, in_range) = ops.mv_op(MvOp::ClampAndCheck(
                    this_mv,
                    allow_high_precision_mv,
                    cur_frame_force_integer_mv,
                )) else {
                    unreachable!()
                };
                cur_mv[i] = clamped;
                // Intentionally matches upstream `rdopt.c`'s per-iteration `ret = get_this_mv(...)`
                // overwrite semantics for compound candidates.
                ret = in_range;
            }
        }
        ret
    }

    #[allow(clippy::too_many_arguments)]
    fn handle_newmv(
        ops: &mut impl RdoptOps,
        cfg: &FrameConfig,
        bsize: BLOCK_SIZE,
        cur_mv: &mut [int_mv; 2],
        rate_mv: &mut i32,
        args: &mut HandleInterModeArgs,
        search_state: &mut InterModeSearchState,
        interintra_modes: &mut [INTERINTRA_MODE; 8],
        mode_info: &mut [inter_mode_info; 3],
    ) -> i64 {
        let mbmi = ops.read_mbmi();
        let is_comp_pred = has_second_ref(&mbmi);
        let this_mode = mbmi.mode;
        let refs = [
            mbmi.ref_frame[0] as usize,
            if (mbmi.ref_frame[1] as i32) < 0 {
                0
            } else {
                mbmi.ref_frame[1] as usize
            },
        ];
        let ref_mv_idx = mbmi.ref_mv_idx() as usize;
        if is_comp_pred {
            let valid_mv0 = search_state.single_newmv_valid[ref_mv_idx][refs[0]] != 0;
            let valid_mv1 = search_state.single_newmv_valid[ref_mv_idx][refs[1]] != 0;
            if this_mode as i32 == NEW_NEWMV as i32 {
                if valid_mv0 {
                    cur_mv[0] = search_state.single_newmv[ref_mv_idx][refs[0]];
                    ops.mv_op(MvOp::ClampInRange(&mut cur_mv[0], 0));
                }
                if valid_mv1 {
                    cur_mv[1] = search_state.single_newmv[ref_mv_idx][refs[1]];
                    ops.mv_op(MvOp::ClampInRange(&mut cur_mv[1], 1));
                }
                *rate_mv = 0;
                for i in 0..2 {
                    let ref_mv = get_ref_mv(ops, i as i32);
                    *rate_mv += mv_bit_cost(ops, mv_bits(cur_mv[i]).1, mv_bits(ref_mv).1);
                }
            } else if this_mode as i32 == NEAREST_NEWMV as i32
                || this_mode as i32 == NEAR_NEWMV as i32
            {
                if valid_mv1 {
                    cur_mv[1] = search_state.single_newmv[ref_mv_idx][refs[1]];
                    ops.mv_op(MvOp::ClampInRange(&mut cur_mv[1], 1));
                }
                let ref_mv = get_ref_mv(ops, 1);
                *rate_mv = mv_bit_cost(ops, mv_bits(cur_mv[1]).1, mv_bits(ref_mv).1);
            } else {
                c_assert!(
                    this_mode as i32 == NEW_NEARESTMV as i32
                        || this_mode as i32 == NEW_NEARMV as i32,
                    c"this_mode == NEW_NEARESTMV || this_mode == NEW_NEARMV",
                    c"upstream/aom/av1/encoder/rdopt.c",
                    1227,
                    c"handle_newmv"
                );
                if valid_mv0 {
                    cur_mv[0] = search_state.single_newmv[ref_mv_idx][refs[0]];
                    ops.mv_op(MvOp::ClampInRange(&mut cur_mv[0], 0));
                }
                let ref_mv = get_ref_mv(ops, 0);
                *rate_mv = mv_bit_cost(ops, mv_bits(cur_mv[0]).1, mv_bits(ref_mv).1);
            }
        } else {
            let ref_idx = 0;
            let mut search_range = i32::MAX;
            if cfg.sf_reduce_search_range != 0 && ref_mv_idx > 0 {
                let ref_mv_2 = mv_bits(get_ref_mv(ops, ref_idx)).1;
                let mut min_mv_diff = i32::MAX;
                let mut best_match = -1i32;
                let mut prev_ref_mv = [MV { row: 0, col: 0 }; 2];
                for idx in 0..ref_mv_idx {
                    prev_ref_mv[idx] = mv_bits(get_ref_mv_from_stack(
                        ops,
                        ref_idx,
                        mbmi.ref_frame,
                        idx as i32,
                    ))
                    .1;
                    let dr = (ref_mv_2.row as i32 - prev_ref_mv[idx].row as i32).wrapping_abs();
                    let dc = (ref_mv_2.col as i32 - prev_ref_mv[idx].col as i32).wrapping_abs();
                    let ref_mv_diff = dr.max(dc);
                    if min_mv_diff > ref_mv_diff {
                        min_mv_diff = ref_mv_diff;
                        best_match = idx as i32;
                    }
                }
                if min_mv_diff < (16 << 3) {
                    let bm = best_match as usize;
                    if search_state.single_newmv_valid[bm][refs[0]] != 0 {
                        let prev_newmv = mv_bits(search_state.single_newmv[bm][refs[0]]).1;
                        let dr =
                            (prev_newmv.row as i32 - prev_ref_mv[bm].row as i32).wrapping_abs();
                        let dc =
                            (prev_newmv.col as i32 - prev_ref_mv[bm].col as i32).wrapping_abs();
                        search_range = (min_mv_diff + dr.max(dc) + 4) >> 3;
                    }
                }
            }
            let mut best_mv = int_mv { as_int: 0 };
            ops.single_motion_search(
                bsize,
                ref_idx,
                rate_mv,
                search_range,
                Some(mode_info),
                &mut best_mv,
                Some((args, search_state, interintra_modes)),
            );
            if mv_bits(best_mv).0 == INVALID_MV as u32 {
                return i64::MAX;
            }
            search_state.single_newmv[ref_mv_idx][refs[0]] = best_mv;
            search_state.single_newmv_rate[ref_mv_idx][refs[0]] = *rate_mv;
            search_state.single_newmv_valid[ref_mv_idx][refs[0]] = 1;
            cur_mv[0] = best_mv;
            if mode_info[ref_mv_idx].skip != 0 {
                return i64::MAX;
            }
        }
        0
    }

    #[allow(clippy::too_many_arguments)]
    fn motion_mode_rd(
        ops: &mut impl RdoptOps,
        cfg: &FrameConfig,
        blk: &BlockContext,
        bsize: BLOCK_SIZE,
        rd_stats: &mut RD_STATS,
        rd_stats_y: &mut RD_STATS,
        rd_stats_uv: &mut RD_STATS,
        args: &mut HandleInterModeArgs,
        search_state: &mut InterModeSearchState,
        interintra_modes: &mut [INTERINTRA_MODE; 8],
        mut ref_best_rd: i64,
        ref_skip_rd: &mut [i64; 2],
        rate_mv: &mut i32,
        orig_dst: &BUFFER_SET,
        best_est_rd: &mut i64,
        do_tx_search: i32,
        eval_motion_mode: i32,
        yrd: &mut i64,
    ) -> i64 {
        let mut mbmi = ops.read_mbmi();
        let is_comp_pred = has_second_ref(&mbmi);
        let this_mode = mbmi.mode;
        let rate2_nocoeff = rd_stats.rate;
        let mut best_xskip_txfm = 0i32;
        let mut best_rd_stats = invalid_rd_stats();
        let mut best_rd_stats_y = ZERO_RD_STATS;
        let mut best_rd_stats_uv = ZERO_RD_STATS;
        let mut best_tx_type_map = TxTypeMapScratch::new();
        let tx_map_len = (blk.height as usize) * (blk.width as usize);
        let rate_mv0 = *rate_mv;
        let interintra_allowed = i32::from(
            cfg.enable_interintra_compound
                && is_interintra_allowed(&mbmi)
                && mbmi.compound_idx() != 0,
        );
        let rf0 = mbmi.ref_frame[0] as usize;
        c_assert!(
            mbmi.ref_frame[1] as i32 != INTRA_FRAME as i32,
            c"mbmi->ref_frame[1] != INTRA_FRAME",
            c"upstream/aom/av1/encoder/rdopt.c",
            1443,
            c"motion_mode_rd"
        );
        let ref_frame_1 = mbmi.ref_frame[1];
        mbmi.num_proj_ref = 1;
        ops.write_mbmi(&mbmi);
        let mut last_motion_mode_allowed = SIMPLE_TRANSLATION as MOTION_MODE;
        *yrd = i64::MAX;
        if cfg.switchable_motion_mode {
            let WarpOpResult::MotionMode(m) =
                ops.warp_op(WarpOp::MotionModeAllowed(cfg.allow_warped_motion))
            else {
                unreachable!()
            };
            last_motion_mode_allowed = m;
        }
        if last_motion_mode_allowed as i32 == WARPED_CAUSAL as i32 {
            let WarpOpResult::Samples(num) = ops.warp_op(WarpOp::FindSamples(rf0)) else {
                unreachable!()
            };
            mbmi.num_proj_ref = num as u8;
            ops.write_mbmi(&mbmi);
        }
        let total_samples = mbmi.num_proj_ref as i32;
        if total_samples == 0 {
            last_motion_mode_allowed = OBMC_CAUSAL as MOTION_MODE;
        }
        let base_mbmi = mbmi;
        let mut best_mbmi = ZERO_MBMI;
        let interp_filter = cfg.interp_filter;
        let switchable_rate = if ops.query_i32(RdoptQuery::IsInterpNeeded) != 0 {
            ops.query_i32(RdoptQuery::SwitchableRate(
                interp_filter,
                cfg.enable_dual_filter,
            ))
        } else {
            0
        };
        let mut best_rd = i64::MAX;
        let mut best_rate_mv = rate_mv0;
        let mi_row = blk.mi_row;
        let mi_col = blk.mi_col;
        let txfm_rd_gate_level = get_txfm_rd_gate_level(
            cfg.enable_masked_compound,
            &cfg.sf_txfm_rd_gate_level,
            bsize,
            TX_SEARCH_MOTION_MODE as TX_SEARCH_CASE,
            eval_motion_mode,
        );
        let (mode_index_start, mode_index_end) = update_mode_start_end_index(
            cfg.sf_motion_mode_for_winner_cand,
            cfg.sf_extra_prune_warped,
            bsize,
            last_motion_mode_allowed as i32,
            interintra_allowed,
            eval_motion_mode,
        );

        for mode_index in mode_index_start..=mode_index_end {
            if args.skip_motion_mode != 0 && mode_index != 0 {
                continue;
            }
            let mut tmp_rate2 = rate2_nocoeff;
            let is_interintra_mode = mode_index > last_motion_mode_allowed as i32;
            let mut tmp_rate_mv = rate_mv0;
            mbmi = base_mbmi;
            if is_interintra_mode {
                mbmi.motion_mode = SIMPLE_TRANSLATION as MOTION_MODE;
            } else {
                mbmi.motion_mode = mode_index as MOTION_MODE;
                c_assert!(
                    mbmi.ref_frame[1] as i32 != INTRA_FRAME as i32,
                    c"mbmi->ref_frame[1] != INTRA_FRAME",
                    c"upstream/aom/av1/encoder/rdopt.c",
                    1513,
                    c"motion_mode_rd"
                );
            }
            ops.write_mbmi(&mbmi);

            if cfg.sharpness == 3
                && (mbmi.motion_mode as i32 == OBMC_CAUSAL as i32
                    || mbmi.motion_mode as i32 == WARPED_CAUSAL as i32)
            {
                continue;
            }
            if (!cfg.enable_obmc || cfg.prune_obmc) && mbmi.motion_mode as i32 == OBMC_CAUSAL as i32
            {
                continue;
            }

            if mbmi.motion_mode as i32 == SIMPLE_TRANSLATION as i32 && !is_interintra_mode {
                // Predictor already built.
            } else if mbmi.motion_mode as i32 == OBMC_CAUSAL as i32 {
                let cur_mv = mv_bits(mbmi.mv[0]).0;
                c_assert!(
                    !is_comp_pred,
                    c"!is_comp_pred",
                    c"upstream/aom/av1/encoder/rdopt.c",
                    1550,
                    c"motion_mode_rd"
                );
                if have_newmv_in_inter_mode(this_mode) != 0 {
                    let mut out_mv = mbmi.mv[0];
                    ops.single_motion_search(
                        bsize,
                        0,
                        &mut tmp_rate_mv,
                        i32::MAX,
                        None,
                        &mut out_mv,
                        None,
                    );
                    mbmi = ops.read_mbmi();
                    mbmi.mv[0] = out_mv;
                    ops.write_mbmi(&mbmi);
                    tmp_rate2 = rate2_nocoeff - rate_mv0 + tmp_rate_mv;
                }
                if mv_bits(mbmi.mv[0]).0 != cur_mv || eval_motion_mode != 0 {
                    ops.pred_op(PredOp::EncBuildInterPredictor(
                        mi_row,
                        mi_col,
                        Some(orig_dst),
                        bsize,
                        0,
                        cfg.num_planes - 1,
                    ));
                }
                ops.pred_op(PredOp::BuildObmcInterPrediction(args));
            } else if mbmi.motion_mode as i32 == WARPED_CAUSAL as i32 {
                mbmi.motion_mode = WARPED_CAUSAL as MOTION_MODE;
                mbmi.wm_params.wmtype = AFFINE as TransformationType;
                mbmi.interp_filters =
                    av1_broadcast_interp_filter(av1_unswitchable_filter(interp_filter));
                let WarpOpResult::Projected(ok) = ops.warp_op(WarpOp::SelectAndProject(
                    rf0,
                    total_samples,
                    bsize,
                    mi_row,
                    mi_col,
                    &mut mbmi,
                )) else {
                    unreachable!()
                };
                ops.write_mbmi(&mbmi);
                if !ok {
                    continue;
                }
                c_assert!(
                    !is_comp_pred,
                    c"!is_comp_pred",
                    c"upstream/aom/av1/encoder/rdopt.c",
                    1588,
                    c"motion_mode_rd"
                );
                if have_newmv_in_inter_mode(this_mode) != 0 {
                    let mv0 = mbmi.mv[0];
                    let wm_params0 = mbmi.wm_params;
                    let num_proj_ref0 = mbmi.num_proj_ref;
                    let ref_mv = get_ref_mv(ops, 0);
                    ops.warp_op(WarpOp::RefineWarpedMv(
                        rf0,
                        total_samples,
                        bsize,
                        mv_bits(ref_mv).1,
                        cfg.sf_warp_search_method,
                        cfg.sf_warp_search_iters,
                    ));
                    mbmi = ops.read_mbmi();
                    if mv_bits(mv0).0 != mv_bits(mbmi.mv[0]).0 {
                        tmp_rate_mv = mv_bit_cost(ops, mv_bits(mbmi.mv[0]).1, mv_bits(ref_mv).1);
                        tmp_rate2 = rate2_nocoeff - rate_mv0 + tmp_rate_mv;
                    } else {
                        mbmi.mv[0] = mv0;
                        mbmi.wm_params = wm_params0;
                        mbmi.num_proj_ref = num_proj_ref0;
                        ops.write_mbmi(&mbmi);
                    }
                }
                ops.pred_op(PredOp::EncBuildInterPredictor(
                    mi_row,
                    mi_col,
                    None,
                    bsize,
                    0,
                    cfg.num_planes - 1,
                ));
            } else if is_interintra_mode {
                let ret = ops.handle_inter_intra_mode(
                    bsize,
                    args,
                    search_state,
                    interintra_modes,
                    ref_best_rd,
                    &mut tmp_rate_mv,
                    &mut tmp_rate2,
                    orig_dst,
                );
                mbmi = ops.read_mbmi();
                if ret < 0 {
                    continue;
                }
            }

            if !check_newmv_joint_nonzero(ops, &mbmi) {
                continue;
            }

            ops.update_x_state(XStateUpdate::SetSkipTxfm(0));
            rd_stats.dist = 0;
            rd_stats.sse = 0;
            rd_stats.skip_txfm = 1;
            rd_stats.rate = tmp_rate2;
            if mbmi.motion_mode as i32 != WARPED_CAUSAL as i32 {
                rd_stats.rate += switchable_rate;
            }
            if interintra_allowed != 0 {
                let c = ops.with_mode_costs(|mc| {
                    mc.interintra_cost[size_group_lookup[bsize as usize] as usize]
                        [usize::from(mbmi.ref_frame[1] as i32 == INTRA_FRAME as i32)]
                });
                rd_stats.rate += c;
            }
            if last_motion_mode_allowed as i32 > SIMPLE_TRANSLATION as i32
                && mbmi.ref_frame[1] as i32 != INTRA_FRAME as i32
            {
                let c = ops.with_mode_costs(|mc| {
                    if last_motion_mode_allowed as i32 == WARPED_CAUSAL as i32 {
                        mc.motion_mode_cost[bsize as usize][mbmi.motion_mode as usize]
                    } else {
                        mc.motion_mode_cost1[bsize as usize][mbmi.motion_mode as usize]
                    }
                });
                rd_stats.rate += c;
            }

            let mut this_yrd = i64::MAX;
            if do_tx_search == 0 {
                let mut curr_sse = -1i64;
                let mut sse_y = -1i64;
                let mut est_residue_cost = 0i32;
                let mut est_dist = 0i64;
                if cfg.sf_inter_mode_rd_model_estimation == 1 {
                    let DistortionResult::Pair(total, y) =
                        ops.distortion_op(DistortionOp::Sse(bsize))
                    else {
                        unreachable!()
                    };
                    curr_sse = total;
                    sse_y = y;
                    let InterModesResult::Est(est) =
                        ops.inter_modes_op(InterModesOp::GetEstRateDist(bsize, curr_sse))
                    else {
                        unreachable!()
                    };
                    c_assert!(
                        est.is_some(),
                        c"has_est_rd",
                        c"upstream/aom/av1/encoder/rdopt.c",
                        1677,
                        c"motion_mode_rd"
                    );
                    if let Some((rc, d)) = est {
                        est_residue_cost = rc;
                        est_dist = d;
                    }
                } else if cfg.sf_inter_mode_rd_model_estimation == 2
                    || cfg.sf_use_nonrd_pick_mode != 0
                {
                    ops.distortion_op(DistortionOp::ModelRdSb {
                        model_type: MODELRD_TYPE_MOTION_MODE_RD as usize,
                        bsize,
                        plane_from: 0,
                        plane_to: cfg.num_planes - 1,
                        est_rate: &mut est_residue_cost,
                        est_dist: &mut est_dist,
                        skip_txfm: None,
                        sse: Some(&mut curr_sse),
                    });
                    mbmi = ops.read_mbmi();
                    sse_y = (ops.query_i32(RdoptQuery::XPredSse(mbmi.ref_frame[0] as usize)) as u32)
                        as i64;
                }
                let est_rd = rdcost(rd_stats.rate + est_residue_cost, est_dist, blk.rdmult);
                if est_rd as f64 * 0.80f64 > *best_est_rd as f64 {
                    mbmi.ref_frame[1] = ref_frame_1;
                    ops.write_mbmi(&mbmi);
                    continue;
                }
                let mode_rate = rd_stats.rate;
                rd_stats.rate += est_residue_cost;
                rd_stats.dist = est_dist;
                rd_stats.rdcost = est_rd;
                if rd_stats.rdcost < *best_est_rd {
                    *best_est_rd = rd_stats.rdcost;
                    c_assert!(
                        sse_y >= 0,
                        c"sse_y >= 0",
                        c"upstream/aom/av1/encoder/rdopt.c",
                        1696,
                        c"motion_mode_rd"
                    );
                    ref_skip_rd[1] = if txfm_rd_gate_level != 0 {
                        rdcost(mode_rate, sse_y << 4, blk.rdmult)
                    } else {
                        i64::MAX
                    };
                }
                if cfg.reference_mode as i32 == SINGLE_REFERENCE as i32 {
                    if !is_comp_pred {
                        c_assert!(
                            curr_sse >= 0,
                            c"curr_sse >= 0",
                            c"upstream/aom/av1/encoder/rdopt.c",
                            1703,
                            c"motion_mode_rd"
                        );
                        ops.inter_modes_op(InterModesOp::InfoPush(
                            mode_rate,
                            curr_sse,
                            rd_stats.rdcost,
                            rd_stats,
                            rd_stats_y,
                            rd_stats_uv,
                            &mbmi,
                        ));
                    }
                } else {
                    c_assert!(
                        curr_sse >= 0,
                        c"curr_sse >= 0",
                        c"upstream/aom/av1/encoder/rdopt.c",
                        1709,
                        c"motion_mode_rd"
                    );
                    ops.inter_modes_op(InterModesOp::InfoPush(
                        mode_rate,
                        curr_sse,
                        rd_stats.rdcost,
                        rd_stats,
                        rd_stats_y,
                        rd_stats_uv,
                        &mbmi,
                    ));
                }
                mbmi.skip_txfm = 0;
                ops.write_mbmi(&mbmi);
                increase_motion_mode_rdstats(ops, cfg, &mbmi, rd_stats, None, None);
            } else {
                let mut skip_rd = i64::MAX;
                let mut skip_rdy = i64::MAX;
                if txfm_rd_gate_level != 0 {
                    let DistortionResult::Pair(curr_sse, sse_y) =
                        ops.distortion_op(DistortionOp::Sse(bsize))
                    else {
                        unreachable!()
                    };
                    skip_rd = rdcost(rd_stats.rate, curr_sse, blk.rdmult);
                    skip_rdy = rdcost(rd_stats.rate, sse_y << 4, blk.rdmult);
                    let InterModesResult::Bool(eval_txfm) =
                        ops.inter_modes_op(InterModesOp::CheckTxfmEval(
                            bsize,
                            ref_skip_rd[0],
                            skip_rd,
                            txfm_rd_gate_level,
                        ))
                    else {
                        unreachable!()
                    };
                    if !eval_txfm {
                        continue;
                    }
                }
                let mode_rate = rd_stats.rate;
                if !ops.txfm_search(
                    bsize,
                    rd_stats,
                    rd_stats_y,
                    rd_stats_uv,
                    rd_stats.rate,
                    ref_best_rd,
                ) {
                    if rd_stats_y.rate == i32::MAX && mode_index == 0 {
                        return i64::MAX;
                    }
                    continue;
                }
                mbmi = ops.read_mbmi();
                let skip_ctx = ops.query_i32(RdoptQuery::SkipTxfmCtx) as usize;
                let skip_txfm_cost = ops.with_mode_costs(|mc| mc.skip_txfm_cost[skip_ctx]);
                if cfg.sf_inter_mode_rd_model_estimation == 1 {
                    ops.inter_modes_op(InterModesOp::DataPush(
                        mbmi.bsize,
                        rd_stats.sse,
                        rd_stats.dist,
                        rd_stats_y.rate
                            + rd_stats_uv.rate
                            + skip_txfm_cost[mbmi.skip_txfm as usize],
                    ));
                }
                increase_motion_mode_rdstats(
                    ops,
                    cfg,
                    &mbmi,
                    rd_stats,
                    Some(rd_stats_y),
                    Some(rd_stats_uv),
                );
                let skip_rate = if rd_stats.skip_txfm != 0 {
                    skip_txfm_cost[1]
                } else {
                    skip_txfm_cost[0]
                };
                let scaled_skip_rate = ops
                    .mbmi_rate_query(MbmiRateQuery::IncreaseMotionModeRate(&mbmi, skip_rate))
                    as i32;
                let y_rate = scaled_skip_rate
                    + if rd_stats.skip_txfm != 0 {
                        0
                    } else {
                        rd_stats_y.rate
                    };
                this_yrd = rdcost(y_rate + mode_rate, rd_stats_y.dist, blk.rdmult);
                let curr_rd = rdcost(rd_stats.rate, rd_stats.dist, blk.rdmult);
                if curr_rd < ref_best_rd {
                    ref_best_rd = curr_rd;
                    ref_skip_rd[0] = skip_rd;
                    ref_skip_rd[1] = skip_rdy;
                }
            }

            if (this_mode as i32 == GLOBALMV as i32 || this_mode as i32 == GLOBAL_GLOBALMV as i32)
                && ops.query_i32(RdoptQuery::IsNontransGlobalMotion) != 0
            {
                mbmi.interp_filters =
                    av1_broadcast_interp_filter(av1_unswitchable_filter(interp_filter));
                ops.write_mbmi(&mbmi);
            }
            if this_yrd < i64::MAX {
                adjust_cost(ops, cfg, bsize, blk.rdmult, &mut this_yrd, true);
            }
            adjust_rdcost(ops, cfg, bsize, blk.rdmult, rd_stats, true);
            if do_tx_search == 0 || rd_stats_y.rdcost < i64::MAX {
                adjust_rdcost(ops, cfg, bsize, blk.rdmult, rd_stats_y, true);
            }
            let tmp_rd = rdcost(rd_stats.rate, rd_stats.dist, blk.rdmult);
            if mode_index == 0 {
                search_state.simple_rd[this_mode as usize][mbmi.ref_mv_idx() as usize]
                    [mbmi.ref_frame[0] as usize] = tmp_rd;
            }
            if mode_index == 0 || tmp_rd < best_rd {
                best_mbmi = mbmi;
                best_rd = tmp_rd;
                best_rd_stats = *rd_stats;
                best_rd_stats_y = *rd_stats_y;
                best_rate_mv = tmp_rate_mv;
                *yrd = this_yrd;
                if cfg.num_planes > 1 {
                    best_rd_stats_uv = *rd_stats_uv;
                }
                ops.tx_map_op(TxMapOp::Save(&mut best_tx_type_map, tx_map_len));
                best_xskip_txfm = mbmi.skip_txfm as i32;
            }
        }

        mbmi = ops.read_mbmi();
        mbmi.ref_frame[1] = ref_frame_1;
        ops.write_mbmi(&mbmi);
        *rate_mv = best_rate_mv;
        if best_rd == i64::MAX || !check_newmv_joint_nonzero(ops, &mbmi) {
            *rd_stats = invalid_rd_stats();
            ops.pred_op(PredOp::RestoreDstBuf(*orig_dst, cfg.num_planes));
            return i64::MAX;
        }
        ops.write_mbmi(&best_mbmi);
        *rd_stats = best_rd_stats;
        *rd_stats_y = best_rd_stats_y;
        if cfg.num_planes > 1 {
            *rd_stats_uv = best_rd_stats_uv;
        }
        ops.tx_map_op(TxMapOp::Restore(&best_tx_type_map));
        ops.update_x_state(XStateUpdate::SetSkipTxfm(best_xskip_txfm as u8));
        ops.pred_op(PredOp::RestoreDstBuf(*orig_dst, cfg.num_planes));
        0
    }

    fn skip_mode_rd(
        ops: &mut impl RdoptOps,
        cfg: &FrameConfig,
        blk: &BlockContext,
        rd_stats: &mut RD_STATS,
        bsize: BLOCK_SIZE,
        orig_dst: &BUFFER_SET,
        best_rd: i64,
    ) -> i64 {
        c_assert!(
            (bsize as i32) < BLOCK_SIZES_ALL as i32,
            c"bsize < BLOCK_SIZES_ALL",
            c"upstream/aom/av1/encoder/rdopt.c",
            1827,
            c"skip_mode_rd"
        );
        let mut total_sse = 0i64;
        let mut this_rd = i64::MAX;
        let skip_mode_ctx = ops.query_i32(RdoptQuery::SkipModeCtx) as usize;
        rd_stats.rate = ops.with_mode_costs(|mc| mc.skip_mode_cost[skip_mode_ctx][1]);
        for plane in 0..cfg.num_planes {
            ops.pred_op(PredOp::EncBuildInterPredictor(
                blk.mi_row,
                blk.mi_col,
                Some(orig_dst),
                bsize,
                plane,
                plane,
            ));
            let DistortionResult::I64(mut sse) =
                ops.distortion_op(DistortionOp::SubtractAndPixelDiffDist(plane, bsize))
            else {
                unreachable!()
            };
            if blk.is_hbd {
                let shift = (blk.bd - 8) * 2;
                sse = (sse + (1 << shift >> 1) as i64) >> shift;
            }
            sse <<= 4;
            total_sse += sse;
            this_rd = rdcost(rd_stats.rate, total_sse, blk.rdmult);
            if this_rd > best_rd {
                break;
            }
        }
        rd_stats.sse = total_sse;
        rd_stats.dist = rd_stats.sse;
        rd_stats.rdcost = this_rd;
        ops.pred_op(PredOp::RestoreDstBuf(*orig_dst, cfg.num_planes));
        0
    }

    fn simple_translation_pred_rd(
        ops: &mut impl RdoptOps,
        cfg: &FrameConfig,
        blk: &BlockContext,
        args: &HandleInterModeArgs,
        ref_mv_idx: i32,
        ref_best_rd: i64,
        bsize: BLOCK_SIZE,
    ) -> i64 {
        let mut mbmi = ops.read_mbmi();
        let rft = ref_frame_type(mbmi.ref_frame) as usize;
        let is_comp_pred = has_second_ref(&mbmi);
        let (orig_dst, _) = ops.read_xd_bufs();
        let mut rd_stats = init_rd_stats();
        mbmi.interinter_comp.type_0 = COMPOUND_AVERAGE as COMPOUND_TYPE;
        mbmi.set_comp_group_idx(0);
        mbmi.set_compound_idx(1);
        if mbmi.ref_frame[1] as i32 == INTRA_FRAME as i32 {
            mbmi.ref_frame[1] = NONE_FRAME as MV_REFERENCE_FRAME;
        }
        let mode_ctx =
            ops.with_mbmi_ext(|ext| mode_context_analyzer(&ext.mode_context, mbmi.ref_frame));
        mbmi.num_proj_ref = 0;
        mbmi.motion_mode = SIMPLE_TRANSLATION as MOTION_MODE;
        mbmi.set_ref_mv_idx(ref_mv_idx as u8);
        rd_stats.rate += args.ref_frame_cost + args.single_comp_cost;
        let drl_cost = ops.with_mbmi_ext(|ext| {
            ops.with_mode_costs(|mc| get_drl_cost(&mbmi, ext, &mc.drl_mode_cost0, rft))
        });
        rd_stats.rate += drl_cost;
        let mut cur_mv = [int_mv { as_int: 0 }; 2];
        if !build_cur_mv(
            ops,
            cfg.allow_high_precision_mv,
            cfg.cur_frame_force_integer_mv,
            &mbmi,
            &mut cur_mv,
            mbmi.mode,
            0,
        ) {
            ops.write_mbmi(&mbmi);
            return i64::MAX;
        }
        c_assert!(
            have_nearmv_in_inter_mode(mbmi.mode) != 0,
            c"have_nearmv_in_inter_mode(mbmi->mode)",
            c"upstream/aom/av1/encoder/rdopt.c",
            2191,
            c"simple_translation_pred_rd"
        );
        let count = if is_comp_pred { 2 } else { 1 };
        for i in 0..count {
            mbmi.mv[i] = cur_mv[i];
        }
        let ref_mv_cost = ops.with_mode_costs(|mc| cost_mv_ref(mc, mbmi.mode, mode_ctx));
        rd_stats.rate += ref_mv_cost;
        if rdcost(rd_stats.rate, 0, blk.rdmult) > ref_best_rd {
            ops.write_mbmi(&mbmi);
            return i64::MAX;
        }
        mbmi.motion_mode = SIMPLE_TRANSLATION as MOTION_MODE;
        mbmi.num_proj_ref = 0;
        if is_comp_pred {
            mbmi.interinter_comp.type_0 = COMPOUND_AVERAGE as COMPOUND_TYPE;
            mbmi.set_comp_group_idx(0);
            mbmi.set_compound_idx(1);
        }
        ops.pred_op(PredOp::SetDefaultInterpFilters(
            &mut mbmi,
            cfg.interp_filter,
        ));
        ops.write_mbmi(&mbmi);
        ops.pred_op(PredOp::EncBuildInterPredictor(
            blk.mi_row,
            blk.mi_col,
            Some(&orig_dst),
            bsize,
            AOM_PLANE_Y,
            AOM_PLANE_Y,
        ));
        let mut est_rate = 0i32;
        let mut est_dist = 0i64;
        ops.distortion_op(DistortionOp::ModelRdSb {
            model_type: MODELRD_CURVFIT as usize,
            bsize,
            plane_from: 0,
            plane_to: 0,
            est_rate: &mut est_rate,
            est_dist: &mut est_dist,
            skip_txfm: None,
            sse: None,
        });
        rdcost(rd_stats.rate + est_rate, est_dist, blk.rdmult)
    }

    #[allow(clippy::too_many_arguments)]
    fn ref_mv_idx_to_search(
        ops: &mut impl RdoptOps,
        cfg: &FrameConfig,
        blk: &BlockContext,
        args: &HandleInterModeArgs,
        search_state: &InterModeSearchState,
        ref_best_rd: i64,
        bsize: BLOCK_SIZE,
        ref_set: i32,
    ) -> i32 {
        if ref_set == 1 {
            return 1;
        }
        let mut mbmi = ops.read_mbmi();
        let this_mode = mbmi.mode;
        let mut good_indices = 0i32;
        for i in 0..ref_set {
            let breakout = ops.with_mbmi_ext(|ext| {
                ops.with_mode_costs(|mc| {
                    ref_mv_idx_early_breakout(
                        cfg.sf_reduce_inter_modes,
                        cfg.ref_frame_dist_info.nearest_past_ref,
                        cfg.ref_frame_dist_info.nearest_future_ref,
                        blk.qindex,
                        blk.rdmult,
                        args.ref_frame_cost,
                        args.single_comp_cost,
                        &search_state.single_newmv_valid,
                        &mut mbmi,
                        ext,
                        &mc.drl_mode_cost0,
                        ref_best_rd,
                        i,
                    )
                })
            });
            if !breakout {
                mask_set_bit(&mut good_indices, i);
            }
        }
        ops.write_mbmi(&mbmi);
        if cfg.sf_prune_mode_search_simple_translation == 0
            || have_nearmv_in_inter_mode(this_mode) == 0
            || num_pels_log2_lookup[bsize as usize] as i32 <= 6
        {
            return good_indices;
        }
        if ops.query_i32(RdoptQuery::IsRefScaled(mbmi.ref_frame[0])) != 0
            || (mbmi.ref_frame[1] as i32 > 0
                && ops.query_i32(RdoptQuery::IsRefScaled(mbmi.ref_frame[1])) != 0)
        {
            return good_indices;
        }
        let mut idx_rdcost = [i64::MAX; 3];
        for ref_mv_idx in 0..ref_set {
            if mask_check_bit(good_indices, ref_mv_idx) {
                idx_rdcost[ref_mv_idx as usize] =
                    simple_translation_pred_rd(ops, cfg, blk, args, ref_mv_idx, ref_best_rd, bsize);
            }
        }
        select_best_ref_mv_indices(
            good_indices,
            &idx_rdcost,
            ref_set,
            has_second_ref(&mbmi),
            ref_best_rd,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn process_compound_inter_mode(
        ops: &mut impl RdoptOps,
        cfg: &FrameConfig,
        blk: &BlockContext,
        args: &mut HandleInterModeArgs,
        search_state: &mut InterModeSearchState,
        interintra_modes: &mut [INTERINTRA_MODE; 8],
        ref_best_rd: i64,
        cur_mv: &mut [int_mv; 2],
        bsize: BLOCK_SIZE,
        compmode_interinter_cost: &mut i32,
        orig_dst: &BUFFER_SET,
        tmp_dst: &BUFFER_SET,
        rate_mv: &mut i32,
        rd_stats: &mut RD_STATS,
        skip_rd: &[i64; 2],
        skip_build_pred: &mut i32,
    ) -> bool {
        let mut mbmi = ops.read_mbmi();
        let masked_compound_used = i32::from(
            ops.query_i32(RdoptQuery::IsAnyMaskedCompoundUsed(bsize)) != 0
                && cfg.enable_masked_compound,
        );
        let mode_search_mask = (1 << COMPOUND_AVERAGE as i32)
            | (1 << COMPOUND_DISTWTD as i32)
            | (1 << COMPOUND_WEDGE as i32)
            | (1 << COMPOUND_DIFFWTD as i32);
        let mut is_luma_interp_done = 0i32;
        ops.pred_op(PredOp::SetDefaultInterpFilters(
            &mut mbmi,
            cfg.interp_filter,
        ));
        ops.write_mbmi(&mbmi);
        let mut best_rd_compound = 0i64;
        let comp_type_rd_shift = COMP_TYPE_RD_THRESH_SHIFT;
        let comp_type_rd_scale = COMP_TYPE_RD_THRESH_SCALE;
        let rd_thresh =
            get_rd_thresh_from_best_rd(ref_best_rd, 1 << comp_type_rd_shift, comp_type_rd_scale);
        *compmode_interinter_cost = ops.compound_type_rd(
            args,
            search_state,
            interintra_modes,
            bsize,
            cur_mv,
            mode_search_mask,
            masked_compound_used,
            orig_dst,
            tmp_dst,
            rate_mv,
            &mut best_rd_compound,
            rd_stats,
            ref_best_rd,
            skip_rd[1],
            &mut is_luma_interp_done,
            rd_thresh,
        );
        if ref_best_rd < i64::MAX
            && (best_rd_compound >> comp_type_rd_shift) * comp_type_rd_scale as i64 > ref_best_rd
        {
            ops.pred_op(PredOp::RestoreDstBuf(*orig_dst, cfg.num_planes));
            return true;
        }
        mbmi = ops.read_mbmi();
        if mbmi.interinter_comp.type_0 as i32 == COMPOUND_AVERAGE as i32 && is_luma_interp_done != 0
        {
            if cfg.num_planes > 1 {
                ops.pred_op(PredOp::EncBuildInterPredictor(
                    blk.mi_row,
                    blk.mi_col,
                    Some(orig_dst),
                    bsize,
                    AOM_PLANE_U,
                    cfg.num_planes - 1,
                ));
            }
            *skip_build_pred = INTERP_SKIP_LUMA_SKIP_CHROMA as i32;
        }
        false
    }

    fn prune_zero_mv_with_sse(
        ops: &mut impl RdoptOps,
        cfg: &FrameConfig,
        mbmi: &MB_MODE_INFO,
        bsize: BLOCK_SIZE,
        args: &HandleInterModeArgs,
        prune_level: i32,
    ) -> bool {
        let count = if has_second_ref(mbmi) { 2 } else { 1 };
        for idx in 0..count {
            let rf = mbmi.ref_frame[idx] as usize;
            let wmtype = cfg.global_motion_wmtype[rf];
            if wmtype as i32 != IDENTITY as i32 {
                c_assert!(
                    wmtype as i32 != TRANSLATION as i32,
                    c"xd->global_motion[refs[idx]].wmtype != TRANSLATION",
                    c"upstream/aom/av1/encoder/rdopt.c",
                    2704,
                    c"prune_zero_mv_with_sse"
                );
                return false;
            }
            c_assert!(
                mv_bits(mbmi.mv[idx]).0 == 0,
                c"mbmi->mv[idx].as_int == 0",
                c"upstream/aom/av1/encoder/rdopt.c",
                2709,
                c"prune_zero_mv_with_sse"
            );
            if args.best_single_sse_in_refs[rf] == i32::MAX as u32 {
                return false;
            }
        }
        let mut this_sse_sum = 0u32;
        let mut best_sse_sum = 0u32;
        for idx in 0..count {
            let DistortionResult::U32(this_sse) =
                ops.distortion_op(DistortionOp::VfSse(bsize, idx))
            else {
                unreachable!()
            };
            this_sse_sum = this_sse_sum.wrapping_add(this_sse);
            best_sse_sum = best_sse_sum
                .wrapping_add(args.best_single_sse_in_refs[mbmi.ref_frame[idx] as usize]);
        }
        let mul = if prune_level > 1 { 1.00f64 } else { 1.25f64 };
        (this_sse_sum as f64) > mul * (best_sse_sum as f64)
    }

    #[allow(clippy::too_many_arguments)]
    fn handle_inter_mode(
        ops: &mut impl RdoptOps,
        cfg: &FrameConfig,
        blk: &BlockContext,
        bsize: BLOCK_SIZE,
        rd_stats: &mut RD_STATS,
        rd_stats_y: &mut RD_STATS,
        rd_stats_uv: &mut RD_STATS,
        args: &mut HandleInterModeArgs,
        search_state: &mut InterModeSearchState,
        interintra_modes: &mut [INTERINTRA_MODE; 8],
        mut ref_best_rd: i64,
        tmp_buf: *mut u8,
        best_est_rd: &mut i64,
        do_tx_search: i32,
        motion_mode_cand: &mut motion_mode_candidate,
        skip_rd: &mut [i64; 2],
        inter_cost_info_from_tpl: &PruneInfoFromTpl,
        yrd: &mut i64,
    ) -> i64 {
        let mut mbmi = ops.read_mbmi();
        let is_comp_pred = has_second_ref(&mbmi);
        let this_mode = mbmi.mode;
        let prune_modes_based_on_tpl =
            cfg.sf_prune_inter_modes_based_on_tpl != 0 && cfg.sf_tpl_stats_ready;
        let refs = [
            mbmi.ref_frame[0] as i32,
            if (mbmi.ref_frame[1] as i32) < 0 {
                0
            } else {
                mbmi.ref_frame[1] as i32
            },
        ];
        let mut rate_mv = 0i32;
        let mut rd = i64::MAX;
        let (orig_dst, _) = ops.read_xd_bufs();
        let tmp_dst = BUFFER_SET {
            plane: [
                tmp_buf,
                tmp_buf.wrapping_offset(MAX_SB_SQUARE as isize),
                tmp_buf.wrapping_offset((2 * MAX_SB_SQUARE) as isize),
            ],
            stride: [MAX_SB_SIZE; 3],
        };
        let rft = ref_frame_type(mbmi.ref_frame) as usize;
        let mut best_rd_stats = ZERO_RD_STATS;
        let mut best_rd_stats_y = ZERO_RD_STATS;
        let mut best_rd_stats_uv = ZERO_RD_STATS;
        let mut best_rd = i64::MAX;
        let mut best_tx_type_map = TxTypeMapScratch::new();
        let tx_map_len = (blk.height as usize) * (blk.width as usize);
        let mut best_yrd = i64::MAX;
        let mut best_mbmi = mbmi;
        let mut best_xskip_txfm = 0i32;
        let mut mode_info = [ZERO_INTER_MODE_INFO; 3];

        let (ref_match_above, ref_match_left) = if prune_modes_based_on_tpl {
            ops.tpl_nb_op(TplNbOp::FindRefMatchInNbs(cfg.mi_rows, cfg.mi_cols))
        } else {
            (false, false)
        };
        let ref_set = ops.with_mbmi_ext(|ext| get_drl_refmv_count(ext, mbmi.ref_frame, this_mode));
        let mut save_mv = [[int_mv {
            as_int: INVALID_MV as u32,
        }; 2]; 2];
        let mut best_ref_mv_idx = -1i32;
        let idx_mask = ref_mv_idx_to_search(
            ops,
            cfg,
            blk,
            args,
            search_state,
            ref_best_rd,
            bsize,
            ref_set,
        );
        let mode_ctx =
            ops.with_mbmi_ext(|ext| mode_context_analyzer(&ext.mode_context, mbmi.ref_frame));
        let ref_mv_cost = ops.with_mode_costs(|mc| cost_mv_ref(mc, this_mode, mode_ctx));
        let base_rate = args.ref_frame_cost + args.single_comp_cost + ref_mv_cost;
        args.start_mv_cnt = 0;

        for ref_mv_idx in 0..ref_set {
            mbmi = ops.read_mbmi();
            mbmi.set_ref_mv_idx(ref_mv_idx as u8);
            ops.write_mbmi(&mbmi);
            let rmi = ref_mv_idx as usize;
            mode_info[rmi].full_search_mv.as_int = INVALID_MV as u32;
            mode_info[rmi].full_mv_bestsme = i32::MAX;
            let drl_cost = ops.with_mbmi_ext(|ext| {
                ops.with_mode_costs(|mc| get_drl_cost(&mbmi, ext, &mc.drl_mode_cost0, rft))
            });
            mode_info[rmi].drl_cost = drl_cost;
            mode_info[rmi].skip = 0;

            if !mask_check_bit(idx_mask, ref_mv_idx) {
                continue;
            }
            if prune_modes_based_on_tpl
                && !ref_match_above
                && !ref_match_left
                && ref_best_rd != i64::MAX
                && prune_modes_based_on_tpl_stats(
                    inter_cost_info_from_tpl,
                    refs,
                    ref_mv_idx,
                    this_mode,
                    cfg.sf_prune_inter_modes_based_on_tpl,
                )
            {
                continue;
            }

            *rd_stats = init_rd_stats();
            mbmi.interinter_comp.type_0 = COMPOUND_AVERAGE as COMPOUND_TYPE;
            mbmi.set_comp_group_idx(0);
            mbmi.set_compound_idx(1);
            if mbmi.ref_frame[1] as i32 == INTRA_FRAME as i32 {
                mbmi.ref_frame[1] = NONE_FRAME as MV_REFERENCE_FRAME;
            }
            mbmi.num_proj_ref = 0;
            mbmi.motion_mode = SIMPLE_TRANSLATION as MOTION_MODE;
            ops.write_mbmi(&mbmi);
            rd_stats.rate = base_rate + drl_cost;

            let mut rs = 0i32;
            let mut compmode_interinter_cost = 0i32;
            let mut cur_mv = [int_mv { as_int: 0 }; 2];
            let skip_repeated_ref_mv = if is_comp_pred {
                0
            } else {
                cfg.sf_skip_repeated_ref_mv
            };
            if !build_cur_mv(
                ops,
                cfg.allow_high_precision_mv,
                cfg.cur_frame_force_integer_mv,
                &mbmi,
                &mut cur_mv,
                this_mode,
                skip_repeated_ref_mv,
            ) {
                continue;
            }

            if have_newmv_in_inter_mode(this_mode) != 0 {
                let newmv_ret = handle_newmv(
                    ops,
                    cfg,
                    bsize,
                    &mut cur_mv,
                    &mut rate_mv,
                    args,
                    search_state,
                    interintra_modes,
                    &mut mode_info,
                );
                if newmv_ret != 0 {
                    continue;
                }
                if is_inter_singleref_mode(this_mode) != 0
                    && mv_bits(cur_mv[0]).0 != INVALID_MV as u32
                {
                    let rf0 = refs[0] as usize;
                    let this_sse = ops.query_i32(RdoptQuery::XPredSse(rf0)) as u32;
                    if this_sse < args.best_single_sse_in_refs[rf0] {
                        args.best_single_sse_in_refs[rf0] = this_sse;
                    }
                    if should_skip_newmv_by_sse(
                        cfg.sf_skip_newmv_mode_based_on_sse,
                        bsize,
                        args.best_pred_sse,
                        this_sse,
                    ) {
                        continue;
                    }
                }
                rd_stats.rate += rate_mv;
            }

            mbmi = ops.read_mbmi();
            let count = if is_comp_pred { 2 } else { 1 };
            for i in 0..count {
                mbmi.mv[i] = cur_mv[i];
            }
            ops.write_mbmi(&mbmi);

            if rdcost(rd_stats.rate, 0, blk.rdmult) > ref_best_rd
                && mbmi.mode as i32 != NEARESTMV as i32
                && mbmi.mode as i32 != NEAREST_NEARESTMV as i32
            {
                continue;
            }

            if cfg.sf_prune_ref_mv_idx_search != 0
                && is_comp_pred
                && prune_ref_mv_idx_search(
                    ref_mv_idx,
                    best_ref_mv_idx,
                    &mut save_mv,
                    &mbmi,
                    cfg.sf_prune_ref_mv_idx_search,
                )
            {
                continue;
            }

            if cfg.sf_prune_zero_mv_with_sse != 0
                && (this_mode as i32 == GLOBALMV as i32
                    || this_mode as i32 == GLOBAL_GLOBALMV as i32)
                && prune_zero_mv_with_sse(
                    ops,
                    cfg,
                    &mbmi,
                    bsize,
                    args,
                    cfg.sf_prune_zero_mv_with_sse,
                )
            {
                continue;
            }

            let mut skip_build_pred = INTERP_EVAL_LUMA_EVAL_CHROMA as i32;
            if is_comp_pred
                && process_compound_inter_mode(
                    ops,
                    cfg,
                    blk,
                    args,
                    search_state,
                    interintra_modes,
                    ref_best_rd,
                    &mut cur_mv,
                    bsize,
                    &mut compmode_interinter_cost,
                    &orig_dst,
                    &tmp_dst,
                    &mut rate_mv,
                    rd_stats,
                    skip_rd,
                    &mut skip_build_pred,
                )
            {
                continue;
            }

            if !args.skip_ifs {
                let ret_val = ops.interpolation_filter_search(
                    bsize,
                    &tmp_dst,
                    &orig_dst,
                    &mut rd,
                    &mut rs,
                    &mut skip_build_pred,
                    args,
                    search_state,
                    interintra_modes,
                    ref_best_rd,
                );
                if !is_comp_pred {
                    search_state.modelled_rd[this_mode as usize][rmi][refs[0] as usize] = rd;
                }
                if ret_val != 0 {
                    ops.pred_op(PredOp::RestoreDstBuf(orig_dst, cfg.num_planes));
                    continue;
                }
                if cfg.sf_model_based_post_interp_filter_breakout != 0
                    && ref_best_rd != i64::MAX
                    && (rd >> 3) * 3 > ref_best_rd
                {
                    ops.pred_op(PredOp::RestoreDstBuf(orig_dst, cfg.num_planes));
                    continue;
                }
                if is_comp_pred {
                    let mode0 = compound_ref0_mode(this_mode) as usize;
                    let mode1 = compound_ref1_mode(this_mode) as usize;
                    let mrd = search_state.modelled_rd[mode0][rmi][refs[0] as usize]
                        .min(search_state.modelled_rd[mode1][rmi][refs[1] as usize]);
                    if (rd >> 3) * 6 > mrd && ref_best_rd < i64::MAX {
                        ops.pred_op(PredOp::RestoreDstBuf(orig_dst, cfg.num_planes));
                        continue;
                    }
                }
            }

            rd_stats.rate += compmode_interinter_cost;
            if skip_build_pred != INTERP_SKIP_LUMA_SKIP_CHROMA as i32 {
                mbmi = ops.read_mbmi();
                let skip_luma_plane = skip_build_pred == INTERP_SKIP_LUMA_EVAL_CHROMA as i32
                    && mbmi.interinter_comp.type_0 as i32 != COMPOUND_DIFFWTD as i32;
                let start_plane = if skip_luma_plane {
                    AOM_PLANE_U
                } else {
                    AOM_PLANE_Y
                };
                ops.pred_op(PredOp::EncBuildInterPredictor(
                    blk.mi_row,
                    blk.mi_col,
                    Some(&orig_dst),
                    bsize,
                    start_plane,
                    cfg.num_planes - 1,
                ));
            }
            let rate2_nocoeff = rd_stats.rate;
            let mut this_yrd = 0i64;
            let ret_val = motion_mode_rd(
                ops,
                cfg,
                blk,
                bsize,
                rd_stats,
                rd_stats_y,
                rd_stats_uv,
                args,
                search_state,
                interintra_modes,
                ref_best_rd,
                skip_rd,
                &mut rate_mv,
                &orig_dst,
                best_est_rd,
                do_tx_search,
                0,
                &mut this_yrd,
            );
            mbmi = ops.read_mbmi();
            c_assert!(
                check_newmv_joint_nonzero(ops, &mbmi) || ret_val == i64::MAX,
                c"IMPLIES(!av1_check_newmv_joint_nonzero(cm, x), ret_val == INT64_MAX)",
                c"upstream/aom/av1/encoder/rdopt.c",
                3245,
                c"handle_inter_mode"
            );
            if ret_val != i64::MAX {
                let tmp_rd = rdcost(rd_stats.rate, rd_stats.dist, blk.rdmult);
                let mode_enum =
                    get_prediction_mode_idx(mbmi.mode, mbmi.ref_frame[0], mbmi.ref_frame[1]);
                ops.winner_ctx_op(WinnerCtxOp::StoreWinner {
                    mbmi: &mbmi,
                    rd_stats: Some(rd_stats),
                    rd_stats_y: Some(rd_stats_y),
                    rd_stats_uv: Some(rd_stats_uv),
                    mode_enum,
                    bsize,
                    rd: tmp_rd,
                    multi_type: cfg.sf_multi_winner_mode_type as i32,
                    txfm_done: do_tx_search,
                });
                if tmp_rd < best_rd {
                    best_yrd = this_yrd;
                    best_rd_stats = *rd_stats;
                    best_rd_stats_y = *rd_stats_y;
                    best_rd_stats_uv = *rd_stats_uv;
                    best_rd = tmp_rd;
                    best_mbmi = mbmi;
                    best_xskip_txfm = ops.query_i32(RdoptQuery::XSkipTxfm);
                    ops.tx_map_op(TxMapOp::Save(&mut best_tx_type_map, tx_map_len));
                    motion_mode_cand.rate_mv = rate_mv;
                    motion_mode_cand.rate2_nocoeff = rate2_nocoeff;
                }
                if tmp_rd < ref_best_rd {
                    ref_best_rd = tmp_rd;
                    best_ref_mv_idx = ref_mv_idx;
                }
            }
            ops.pred_op(PredOp::RestoreDstBuf(orig_dst, cfg.num_planes));
        }

        if best_rd == i64::MAX {
            return i64::MAX;
        }
        *rd_stats = best_rd_stats;
        *rd_stats_y = best_rd_stats_y;
        *rd_stats_uv = best_rd_stats_uv;
        *yrd = best_yrd;
        ops.write_mbmi(&best_mbmi);
        ops.update_x_state(XStateUpdate::SetSkipTxfm(best_xskip_txfm as u8));
        c_assert!(
            best_mbmi.comp_group_idx() != 1
                || best_mbmi.interinter_comp.type_0 as i32 != COMPOUND_AVERAGE as i32,
            c"IMPLIES(mbmi->comp_group_idx == 1, mbmi->interinter_comp.type != COMPOUND_AVERAGE)",
            c"upstream/aom/av1/encoder/rdopt.c",
            3289,
            c"handle_inter_mode"
        );
        ops.tx_map_op(TxMapOp::Restore(&best_tx_type_map));
        rd_stats.rdcost = rdcost(rd_stats.rate, rd_stats.dist, blk.rdmult);
        rd_stats.rdcost
    }

    pub(super) fn pick_intra_mode_sb(
        ops: &mut impl RdoptOps,
        rd_cost: &mut RD_STATS,
        bsize: BLOCK_SIZE,
        mut best_rd: i64,
    ) {
        let cfg = ops.frame_config(bsize);
        let blk = ops.block_ctx();
        let mut mbmi = ops.read_mbmi();
        ops.update_x_state(XStateUpdate::SetCtxSkipTxfm(0));
        mbmi.ref_frame[0] = INTRA_FRAME as MV_REFERENCE_FRAME;
        mbmi.ref_frame[1] = NONE_FRAME as MV_REFERENCE_FRAME;
        mbmi.set_use_intrabc(0);
        mbmi.mv[0].as_int = 0;
        mbmi.set_skip_mode(0);
        ops.write_mbmi(&mbmi);

        let IntraOpResult::Sby(y_out) = ops.intra_op(IntraOp::PickSby(bsize, best_rd)) else {
            unreachable!()
        };
        ops.winner_ctx_op(WinnerCtxOp::SetModeEvalParams(
            DEFAULT_EVAL as MODE_EVAL_TYPE,
        ));

        if y_out.intra_yrd < best_rd {
            let mut rate_uv = 0i32;
            let mut dist_uv = 0i64;
            if cfg.num_planes > 1 {
                if blk.is_chroma_ref && ops.query_i32(RdoptQuery::StoreCflRequiredRdo) != 0 {
                    ops.tx_map_op(TxMapOp::CopyCtxToXd);
                }
                let IntraOpResult::Sbuv(uv_out) = ops.intra_op(IntraOp::PickSbuv(bsize)) else {
                    unreachable!()
                };
                rate_uv = uv_out.rate_uv;
                dist_uv = uv_out.dist_uv;
            }
            let skip_ctx = ops.query_i32(RdoptQuery::SkipTxfmCtx) as usize;
            let skip_cost = ops.with_mode_costs(|mc| mc.skip_txfm_cost[skip_ctx][0]);
            rd_cost.rate = y_out.rate_y + rate_uv + skip_cost;
            rd_cost.dist = y_out.dist_y + dist_uv;
            rd_cost.rdcost = rdcost(rd_cost.rate, rd_cost.dist, blk.rdmult);
            rd_cost.skip_txfm = 0;
        } else {
            rd_cost.rate = i32::MAX;
        }

        if rd_cost.rate != i32::MAX && rd_cost.rdcost < best_rd {
            best_rd = rd_cost.rdcost;
        }

        let ibc_rd = if !cfg.allow_intrabc
            || !cfg.enable_intrabc
            || cfg.sf_use_intrabc == 0
            || (cfg.sf_use_nonrd_pick_mode != 0 && cfg.sf_rt_use_intrabc == 0)
            || (cfg.sf_intrabc_search_level >= 1
                && !matches!(bsize, BLOCK_4X4 | BLOCK_8X8 | BLOCK_16X16))
        {
            i64::MAX
        } else {
            ops.intrabc_search_and_eval(bsize, best_rd, rd_cost, &cfg, &blk)
        };

        if ibc_rd < best_rd {
            mbmi = ops.read_mbmi();
            ops.update_x_state(XStateUpdate::SetCtxSkipTxfm(mbmi.skip_txfm));
            c_assert!(
                rd_cost.rate != i32::MAX,
                c"rd_cost->rate != INT_MAX",
                c"upstream/aom/av1/encoder/rdopt.c",
                3570,
                c"av1_rd_pick_intra_mode_sb"
            );
        }
        if rd_cost.rate == i32::MAX {
            return;
        }
        ops.winner_ctx_op(WinnerCtxOp::StoreIntraPickContext);
        ops.tx_map_op(TxMapOp::CopyXdToCtx);
    }

    fn rd_pick_skip_mode(
        ops: &mut impl RdoptOps,
        cfg: &FrameConfig,
        blk: &BlockContext,
        rd_cost: &mut RD_STATS,
        search_state: &mut InterModeSearchState,
        bsize: BLOCK_SIZE,
        yv12_mb: &[[buf_2d; 3]; 8],
    ) {
        ops.update_x_state(XStateUpdate::SetCompoundIdx(1));
        let mut skip_mode_rd_stats = invalid_rd_stats();
        if cfg.skip_mode_ref_idx_0 == INVALID_IDX || cfg.skip_mode_ref_idx_1 == INVALID_IDX {
            return;
        }
        let ref_frame = (LAST_FRAME as i32 + cfg.skip_mode_ref_idx_0) as MV_REFERENCE_FRAME;
        let second_ref_frame = (LAST_FRAME as i32 + cfg.skip_mode_ref_idx_1) as MV_REFERENCE_FRAME;
        let this_mode = NEAREST_NEARESTMV as PREDICTION_MODE;
        let mode_index = get_prediction_mode_idx(this_mode, ref_frame, second_ref_frame);
        if mode_index as i32 == THR_INVALID as i32 {
            return;
        }
        if (!cfg.enable_onesided_comp || cfg.sf_disable_onesided_comp != 0)
            && cfg.all_one_sided_refs != 0
        {
            return;
        }
        let mut mbmi = ops.read_mbmi();
        mbmi.mode = this_mode;
        mbmi.uv_mode = UV_DC_PRED as UV_PREDICTION_MODE;
        mbmi.ref_frame[0] = ref_frame;
        mbmi.ref_frame[1] = second_ref_frame;
        ops.write_mbmi(&mbmi);

        let rft = ref_frame_type(mbmi.ref_frame) as u8;
        let (rft_cnt, r0_cnt, r1_cnt) = ops.with_mbmi_ext(|ext| {
            (
                ext.ref_mv_count[rft as usize],
                ext.ref_mv_count[ref_frame as usize],
                ext.ref_mv_count[second_ref_frame as usize],
            )
        });
        if rft_cnt == u8::MAX {
            if r0_cnt == u8::MAX || r1_cnt == u8::MAX {
                return;
            }
            ops.setup_ref_mvs(rft as MV_REFERENCE_FRAME, bsize, None);
        }
        c_assert!(
            this_mode as i32 == NEAREST_NEARESTMV as i32,
            c"this_mode == NEAREST_NEARESTMV",
            c"upstream/aom/av1/encoder/rdopt.c",
            3641,
            c"rd_pick_skip_mode"
        );
        let mut mv_out = mbmi.mv;
        if !build_cur_mv(
            ops,
            cfg.allow_high_precision_mv,
            cfg.cur_frame_force_integer_mv,
            &mbmi,
            &mut mv_out,
            this_mode,
            0,
        ) {
            return;
        }
        mbmi.mv = mv_out;
        mbmi.filter_intra_mode_info.use_filter_intra = 0;
        mbmi.interintra_mode = (II_DC_PRED as i32 - 1) as INTERINTRA_MODE;
        mbmi.set_comp_group_idx(0);
        mbmi.set_compound_idx(1);
        mbmi.interinter_comp.type_0 = COMPOUND_AVERAGE as COMPOUND_TYPE;
        mbmi.motion_mode = SIMPLE_TRANSLATION as MOTION_MODE;
        mbmi.set_ref_mv_idx(0);
        mbmi.skip_txfm = 1;
        mbmi.set_skip_mode(1);
        mbmi.palette_mode_info.palette_size = [0; 2];
        ops.pred_op(PredOp::SetDefaultInterpFilters(
            &mut mbmi,
            cfg.interp_filter,
        ));
        ops.write_mbmi(&mbmi);
        ops.pred_op(PredOp::SetRefPtrsAndPre(
            mbmi.ref_frame[0],
            mbmi.ref_frame[1],
            yv12_mb,
            cfg.num_planes,
        ));
        let (orig_dst, _) = ops.read_xd_bufs();
        let skip_mode_ctx = ops.query_i32(RdoptQuery::SkipModeCtx) as usize;
        let mut best_intra_inter_mode_cost = i64::MAX;
        if rd_cost.dist < i64::MAX && rd_cost.rate < i32::MAX {
            let cost0 = ops.with_mode_costs(|mc| mc.skip_mode_cost[skip_mode_ctx][0]);
            best_intra_inter_mode_cost = rdcost(rd_cost.rate + cost0, rd_cost.dist, blk.rdmult);
            rd_cost.rate += cost0;
            rd_cost_update(blk.rdmult, rd_cost);
        }
        skip_mode_rd(
            ops,
            cfg,
            blk,
            &mut skip_mode_rd_stats,
            bsize,
            &orig_dst,
            best_intra_inter_mode_cost,
        );
        if skip_mode_rd_stats.rdcost <= best_intra_inter_mode_cost
            && (blk.lossless[mbmi.segment_id() as usize] == 0 || skip_mode_rd_stats.dist == 0)
        {
            c_assert!(
                mode_index as i32 != THR_INVALID as i32,
                c"mode_index != THR_INVALID",
                c"upstream/aom/av1/encoder/rdopt.c",
                3690,
                c"rd_pick_skip_mode"
            );
            search_state.best_mbmode = mbmi;
            search_state
                .best_mbmode
                .inter_tx_size
                .fill(search_state.best_mbmode.tx_size);
            ops.pred_op(PredOp::SetTxfmCtxs(
                search_state.best_mbmode.tx_size,
                search_state.best_mbmode.skip_txfm != 0 && is_inter_block(&mbmi),
            ));
            search_state.best_mode_index = mode_index;
            rd_cost.rate = skip_mode_rd_stats.rate;
            rd_cost.sse = skip_mode_rd_stats.dist;
            rd_cost.dist = rd_cost.sse;
            rd_cost.rdcost = skip_mode_rd_stats.rdcost;
            search_state.best_rd = rd_cost.rdcost;
            search_state.best_skip2 = 1;
            search_state.best_mode_skippable = 1;
            ops.update_x_state(XStateUpdate::SetSkipTxfm(1));
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn refine_winner_mode_tx(
        ops: &mut impl RdoptOps,
        cfg: &FrameConfig,
        blk: &BlockContext,
        rd_cost: &mut RD_STATS,
        bsize: BLOCK_SIZE,
        search_state: &mut InterModeSearchState,
        yv12_mb: &[[buf_2d; 3]; 8],
        winner_mode_count: i32,
    ) {
        if ops.mbmi_rate_query(MbmiRateQuery::IsWinnerModeProcessingEnabled(
            &search_state.best_mbmode,
            rd_cost.skip_txfm as i32,
        )) == 0.0
        {
            return;
        }
        ops.winner_ctx_op(WinnerCtxOp::SetModeEvalParams(
            WINNER_MODE_EVAL as MODE_EVAL_TYPE,
        ));
        if search_state.best_mode_index as i32 == THR_INVALID as i32 {
            return;
        }
        let mut best_rd = rdcost(rd_cost.rate, rd_cost.dist, blk.rdmult);
        let is_240p_or_lesser = cfg.cm_width.min(cfg.cm_height) <= 240;

        for mode_idx in 0..winner_mode_count {
            let entry = if cfg.sf_multi_winner_mode_type != 0 {
                ops.winner_ctx_op(WinnerCtxOp::GetWinner(mode_idx)).unwrap()
            } else {
                WinnerModeEntry {
                    mbmi: search_state.best_mbmode,
                    rd_cost: *rd_cost,
                    rate_y: search_state.best_rate_y,
                    rate_uv: search_state.best_rate_uv,
                    mode_index: search_state.best_mode_index,
                }
            };
            if blk.lossless[entry.mbmi.segment_id() as usize] != 0
                || entry.mode_index as i32 == THR_INVALID as i32
                || ops.mbmi_rate_query(MbmiRateQuery::IsWinnerModeProcessingEnabled(
                    &entry.mbmi,
                    rd_cost.skip_txfm as i32,
                )) == 0.0
            {
                continue;
            }
            let mut rd_stats = entry.rd_cost;
            let mut rd_stats_y = ZERO_RD_STATS;
            let mut rd_stats_uv = ZERO_RD_STATS;
            let skip_ctx = ops.query_i32(RdoptQuery::SkipTxfmCtx) as usize;
            ops.write_mbmi(&entry.mbmi);
            ops.pred_op(PredOp::SetRefPtrsAndPre(
                entry.mbmi.ref_frame[0],
                entry.mbmi.ref_frame[1],
                yv12_mb,
                cfg.num_planes,
            ));

            let is_inter = is_inter_mode(entry.mbmi.mode) != 0;
            if is_inter {
                let mut is_predictor_built = false;
                if cfg.sf_winner_mode_ifs != 0
                    && cfg.encoding_mode as i32 == REALTIME as i32
                    && cfg.reference_mode as i32 == SINGLE_REFERENCE as i32
                    && entry.mbmi.motion_mode as i32 == SIMPLE_TRANSLATION as i32
                    && is_inter_compound_mode(entry.mbmi.mode) == 0
                {
                    is_predictor_built = ops.fast_interp_search_exec(
                        blk.mi_row,
                        blk.mi_col,
                        bsize,
                        is_240p_or_lesser,
                        cfg.sf_use_simple_rd_model != 0,
                        cfg.interp_filter,
                        cfg.enable_dual_filter,
                        cfg.num_planes,
                        blk.rdmult,
                    );
                }
                if !is_predictor_built {
                    ops.pred_op(PredOp::EncBuildInterPredictor(
                        blk.mi_row,
                        blk.mi_col,
                        None,
                        bsize,
                        0,
                        cfg.num_planes - 1,
                    ));
                }
                if entry.mbmi.motion_mode as i32 == OBMC_CAUSAL as i32 {
                    ops.pred_op(PredOp::BuildObmcInterPredictorsSb);
                }
                let use_recursive = ops.query_i32(RdoptQuery::XTxModeSearchType)
                    == TX_MODE_SELECT as i32
                    && blk.lossless[entry.mbmi.segment_id() as usize] == 0;
                ops.refine_winner_yrd_and_uvrd(
                    bsize,
                    true,
                    use_recursive,
                    cfg.num_planes,
                    &mut rd_stats_y,
                    &mut rd_stats_uv,
                );
            } else {
                ops.refine_winner_yrd_and_uvrd(
                    bsize,
                    false,
                    false,
                    cfg.num_planes,
                    &mut rd_stats_y,
                    &mut rd_stats_uv,
                );
            }

            let mbmi = ops.read_mbmi();
            let comp_pred = mbmi.ref_frame[1] as i32 > INTRA_FRAME as i32;
            let skip_txfm_cost = ops.with_mode_costs(|mc| mc.skip_txfm_cost[skip_ctx]);
            let (mut this_dist, this_sse) = if cfg.sf_weighted_chroma_distortion != 0 {
                (
                    rd_stats_y.dist + rd_stats_uv.dist * 15 / 16,
                    rd_stats_y.sse + rd_stats_uv.sse * 15 / 16,
                )
            } else {
                (
                    rd_stats_y.dist + rd_stats_uv.dist,
                    rd_stats_y.sse + rd_stats_uv.sse,
                )
            };
            let skip_blk = if is_inter
                && (cfg.sharpness == 0 || !comp_pred)
                && rdcost(
                    skip_txfm_cost[0] + rd_stats_y.rate + rd_stats_uv.rate,
                    this_dist,
                    blk.rdmult,
                ) > rdcost(skip_txfm_cost[1], this_sse, blk.rdmult)
            {
                rd_stats_y.rate = skip_txfm_cost[1];
                rd_stats_uv.rate = 0;
                rd_stats_y.dist = rd_stats_y.sse;
                rd_stats_uv.dist = rd_stats_uv.sse;
                this_dist = this_sse;
                1
            } else {
                rd_stats_y.rate += skip_txfm_cost[0];
                0
            };

            increase_motion_mode_rdstats(
                ops,
                cfg,
                &mbmi,
                &mut rd_stats,
                Some(&mut rd_stats_y),
                Some(&mut rd_stats_uv),
            );
            let this_rate =
                rd_stats.rate + rd_stats_y.rate + rd_stats_uv.rate - entry.rate_y - entry.rate_uv;
            let this_rd = rdcost(this_rate, this_dist, blk.rdmult);
            if best_rd > this_rd {
                search_state.best_mbmode = mbmi;
                search_state.best_mode_index = entry.mode_index;
                ops.tx_map_op(TxMapOp::CopyXdToCtx);
                rd_cost.rate = this_rate;
                rd_cost.dist = this_dist;
                rd_cost.sse = this_sse;
                rd_cost.rdcost = this_rd;
                best_rd = this_rd;
                search_state.best_skip2 = skip_blk;
            }
        }
    }

    fn init_mode_skip_mask(
        ops: &impl RdoptOps,
        cfg: &FrameConfig,
        blk: &BlockContext,
        mask: &mut mode_skip_mask_t,
        bsize: BLOCK_SIZE,
    ) {
        let ref_set = if cfg.sf_use_real_time_ref_set != 0 {
            REF_SET_REALTIME
        } else if cfg.enable_reduced_reference_set {
            REF_SET_REDUCED
        } else {
            REF_SET_FULL
        };
        default_skip_mask(mask, ref_set);

        let (sel_blk, _, _, _) = ops.read_x_pred_info();
        let pred_mv_sad = sel_blk.pred_mv_sad;
        let best_pred_mv_sad = sel_blk.best_pred_mv_sad;
        let mut min_pred_mv_sad = i32::MAX;
        if ref_set == REF_SET_REALTIME {
            for combo in &real_time_ref_combos {
                let ref_0 = combo[0];
                if ref_0 as i32 != INTRA_FRAME as i32 {
                    let ref_frames = [ref_0, NONE_FRAME as MV_REFERENCE_FRAME];
                    let ref_mv = get_ref_mv_from_stack(ops, 0, ref_frames, 0);
                    let MvOpResult::Bool(in_range) =
                        ops.mv_op(MvOp::IsFullMvInRangeFromMv(mv_bits(ref_mv).1))
                    else {
                        unreachable!()
                    };
                    if in_range {
                        min_pred_mv_sad = min_pred_mv_sad.min(pred_mv_sad[ref_0 as usize]);
                    }
                }
            }
        } else {
            for rf in LAST_FRAME as usize..=ALTREF_FRAME as usize {
                min_pred_mv_sad = min_pred_mv_sad.min(pred_mv_sad[rf]);
            }
        }

        for rf in LAST_FRAME as i32..=ALTREF_FRAME as i32 {
            let rf_u = rf as usize;
            if (cfg.ref_frame_flags & av1_ref_frame_flag_list[rf_u] as i32) == 0 {
                disable_reference(rf as MV_REFERENCE_FRAME, &mut mask.ref_combo);
            } else if (pred_mv_sad[rf_u] >> 2) > min_pred_mv_sad {
                mask.pred_modes[rf_u] |= INTER_NEAREST_NEAR_ZERO;
            }
            if blk.seg_ref_active && blk.seg_ref_data != rf {
                disable_reference(rf as MV_REFERENCE_FRAME, &mut mask.ref_combo);
            }
        }

        if !blk.seg_ref_active && cfg.is_src_frame_alt_ref != 0 && cfg.arnr_max_frames == 0 {
            disable_inter_references_except_altref(&mut mask.ref_combo);
            mask.pred_modes[ALTREF_FRAME as usize] = !INTER_NEAREST_NEAR_ZERO;
            let tmp_refs = [
                ALTREF_FRAME as MV_REFERENCE_FRAME,
                NONE_FRAME as MV_REFERENCE_FRAME,
            ];
            let (near_mv, nearest_mv, global_mv) = ops.with_mbmi_ext(|ext| {
                let mut near = int_mv { as_int: 0 };
                let mut nearest = int_mv { as_int: 0 };
                let mut global = int_mv { as_int: 0 };
                get_this_mv(
                    &mut nearest,
                    NEARESTMV as PREDICTION_MODE,
                    0,
                    0,
                    0,
                    tmp_refs,
                    ext,
                );
                get_this_mv(&mut near, NEARMV as PREDICTION_MODE, 0, 0, 0, tmp_refs, ext);
                get_this_mv(
                    &mut global,
                    GLOBALMV as PREDICTION_MODE,
                    0,
                    0,
                    0,
                    tmp_refs,
                    ext,
                );
                (near, nearest, global)
            });
            if mv_bits(near_mv).0 != mv_bits(global_mv).0 {
                mask.pred_modes[ALTREF_FRAME as usize] |= 1u32 << NEARMV as i32;
            }
            if mv_bits(nearest_mv).0 != mv_bits(global_mv).0 {
                mask.pred_modes[ALTREF_FRAME as usize] |= 1u32 << NEARESTMV as i32;
            }
        }

        if cfg.is_src_frame_alt_ref != 0
            && cfg.sf_alt_ref_search_fp != 0
            && (cfg.ref_frame_flags & av1_ref_frame_flag_list[ALTREF_FRAME as usize] as i32) != 0
        {
            mask.pred_modes[ALTREF_FRAME as usize] = 0;
            disable_inter_references_except_altref(&mut mask.ref_combo);
            disable_reference(INTRA_FRAME as MV_REFERENCE_FRAME, &mut mask.ref_combo);
        }

        if cfg.sf_alt_ref_search_fp != 0 && cfg.show_frame == 0 && best_pred_mv_sad[0] < i32::MAX {
            let sad_thresh = best_pred_mv_sad[0] + (best_pred_mv_sad[0] >> 3);
            let start_frame = if cfg.sf_alt_ref_search_fp == 1 {
                ALTREF2_FRAME as i32
            } else {
                BWDREF_FRAME as i32
            };
            let last_rel = cfg.ref_frame_dist_info.ref_relative_dist[0];
            for rf in start_frame..=ALTREF_FRAME as i32 {
                let rel =
                    cfg.ref_frame_dist_info.ref_relative_dist[(rf - LAST_FRAME as i32) as usize];
                if rel < 0
                    && (rel - last_rel).wrapping_abs() <= 4
                    && pred_mv_sad[rf as usize] > sad_thresh
                {
                    mask.pred_modes[rf as usize] |= INTER_ALL as u32;
                }
            }
        }

        if cfg.sf_prune_inter_modes_wrt_gf_arf_based_on_sad != 0 && best_pred_mv_sad[0] < i32::MAX {
            let sad_thresh = best_pred_mv_sad[0] + (best_pred_mv_sad[0] >> 1);
            for rf in [GOLDEN_FRAME as usize, ALTREF_FRAME as usize] {
                if pred_mv_sad[rf] > sad_thresh {
                    mask.pred_modes[rf] |= INTER_NEAREST_NEAR_ZERO;
                }
            }
        }

        if bsize as i32 > cfg.sf_max_intra_bsize as i32 {
            disable_reference(INTRA_FRAME as MV_REFERENCE_FRAME, &mut mask.ref_combo);
        }

        if !cfg.enable_global_motion {
            for rf in LAST_FRAME as usize..=ALTREF_FRAME as usize {
                mask.pred_modes[rf] |= 1u32 << GLOBALMV as i32;
                mask.pred_modes[rf] |= 1u32 << GLOBAL_GLOBALMV as i32;
            }
        }

        mask.pred_modes[INTRA_FRAME as usize] |=
            !(cfg.sf_intra_y_mode_mask[max_txsize_lookup[bsize as usize] as usize] as u32);

        if cfg.sf_prune_single_ref != 0 {
            c_assert!(
                cfg.sf_prune_single_ref > 0 && cfg.sf_prune_single_ref < 5,
                c"inter_sf->prune_single_ref > 0 && inter_sf->prune_single_ref < 5",
                c"upstream/aom/av1/encoder/rdopt.c",
                4129,
                c"init_mode_skip_mask"
            );
            let prune_thresh = if cfg.sf_prune_single_ref <= 3 {
                1.20f64
            } else {
                1.05f64
            };
            let dist_info = &cfg.ref_frame_dist_info;
            for rf in LAST_FRAME as i32..=ALTREF_FRAME as i32 {
                let is_closest = rf == dist_info.nearest_past_ref as i32
                    || rf == dist_info.nearest_future_ref as i32;
                let ref_idx = rf - LAST_FRAME as i32;
                if (cfg.keep_single_ref_frame_mask & (1 << ref_idx)) != 0 || is_closest {
                    continue;
                }
                let dir = usize::from(dist_info.ref_relative_dist[ref_idx as usize] >= 0);
                if best_pred_mv_sad[dir] < i32::MAX
                    && (pred_mv_sad[rf as usize] as f64)
                        > prune_thresh * (best_pred_mv_sad[dir] as f64)
                {
                    mask.pred_modes[rf as usize] |= INTER_SINGLE_ALL;
                }
            }
        }
    }

    #[inline]
    fn prune_ref_frame_check(
        ops: &impl RdoptOps,
        cfg: &FrameConfig,
        ref_frame: MV_REFERENCE_FRAME,
    ) -> bool {
        let rf = set_ref_frame(ref_frame);
        if ((cfg.prune_ref_frame_mask >> ref_frame as i32) & 1) != 0 {
            return true;
        }
        let (blk_sel, _, _, _) = ops.read_x_pred_info();
        prune_ref_by_selective_ref_frame(
            &cfg.selective_ref_cfg,
            Some(&blk_sel),
            rf,
            &cfg.ref_display_order_hint,
        ) != 0
    }

    #[allow(clippy::too_many_arguments)]
    fn set_params_rd_pick_inter_mode(
        ops: &mut impl RdoptOps,
        cfg: &FrameConfig,
        blk: &BlockContext,
        args: &mut HandleInterModeArgs,
        bsize: BLOCK_SIZE,
        mode_skip_mask: &mut mode_skip_mask_t,
        skip_ref_frame_mask: i32,
        ref_costs_single: &mut [u32; 8],
        ref_costs_comp: &mut [[u32; 8]; 8],
        yv12_mb: &mut [[buf_2d; 3]; 8],
    ) {
        ops.pred_op(PredOp::CollectNeighborsRefCounts);
        let ctxs = ops.ref_frame_cost_ctxs();
        ops.with_mode_costs(|mc| {
            estimate_ref_frame_costs(
                blk.seg_ref_active,
                cfg.reference_mode,
                mc,
                &ctxs,
                ref_costs_single,
                ref_costs_comp,
            );
        });
        ops.update_x_state(XStateUpdate::InitBestPredMvSad);
        let (_, mb_mode_cache, _, _) = ops.read_x_pred_info();
        let update_sad = cfg.sf_alt_ref_search_fp != 0
            || cfg.sf_prune_single_ref != 0
            || cfg.sf_prune_inter_modes_wrt_gf_arf_based_on_sad != 0;

        for rf in LAST_FRAME as i32..=ALTREF_FRAME as i32 {
            let rf_u = rf as usize;
            let rf_t = rf as MV_REFERENCE_FRAME;
            ops.update_x_state(XStateUpdate::InitRefMvEntry(rf_u));
            let mut skipped_setup = false;
            if (cfg.ref_frame_flags & av1_ref_frame_flag_list[rf_u] as i32) != 0 {
                if (skip_ref_frame_mask & (1 << rf)) != 0
                    && !is_ref_frame_used_by_compound_ref(rf, skip_ref_frame_mask)
                    && !is_ref_frame_used_in_cache(rf_t, mb_mode_cache.as_ref())
                {
                    skipped_setup = true;
                } else {
                    ops.setup_ref_mvs(rf_t, bsize, Some(yv12_mb));
                }
            }
            if !skipped_setup && update_sad {
                let (sel, _, _, _) = ops.read_x_pred_info();
                let dir = usize::from(
                    cfg.ref_frame_dist_info.ref_relative_dist[(rf - LAST_FRAME as i32) as usize]
                        >= 0,
                );
                let val = sel.best_pred_mv_sad[dir].min(sel.pred_mv_sad[rf_u]);
                ops.update_x_state(XStateUpdate::UpdateBestPredMvSad { dir, val });
            }
        }

        if cfg.sf_use_real_time_ref_set == 0 && is_comp_ref_allowed(bsize) != 0 {
            let end = REF_FRAMES as i32
                + (FWD_REFS as i32 * BWD_REFS as i32 + TOTAL_UNIDIR_COMP_REFS as i32);
            for rf in EXTREF_FRAME as i32..end {
                let rf_t = rf as MV_REFERENCE_FRAME;
                ops.update_x_state(XStateUpdate::InitRefMvEntry(rf as usize));
                let pair = ref_frame_map[(rf - REF_FRAMES as i32) as usize];
                if (cfg.ref_frame_flags & av1_ref_frame_flag_list[pair[0] as usize] as i32) != 0
                    && (cfg.ref_frame_flags & av1_ref_frame_flag_list[pair[1] as usize] as i32) != 0
                    && !((skip_ref_frame_mask & (1 << rf)) != 0
                        && !is_ref_frame_used_in_cache(rf_t, mb_mode_cache.as_ref()))
                    && !prune_ref_frame_check(ops, cfg, rf_t)
                {
                    ops.setup_ref_mvs(rf_t, bsize, None);
                }
            }
        }

        ops.pred_op(PredOp::SetupObmcNeighborPreds(
            bsize,
            blk.mi_row,
            blk.mi_col,
            args,
            cfg.enable_obmc,
            cfg.prune_obmc,
        ));
        init_mode_skip_mask(ops, cfg, blk, mode_skip_mask, bsize);
        ops.winner_ctx_op(WinnerCtxOp::SetModeEvalParams(MODE_EVAL as MODE_EVAL_TYPE));
        ops.update_x_state(XStateUpdate::SetCompRdStatsIdx(0));
        args.best_single_sse_in_refs.fill(i32::MAX as u32);
    }

    #[inline]
    fn skip_repeated_mv(
        ops: &impl RdoptOps,
        cfg: &FrameConfig,
        this_mode: PREDICTION_MODE,
        ref_frames: [MV_REFERENCE_FRAME; 2],
        search_state: &mut InterModeSearchState,
    ) -> bool {
        if ref_frames[1] as i32 > INTRA_FRAME as i32 {
            return false;
        }
        let rft = ref_frame_type(ref_frames) as usize;
        let rf0 = ref_frames[0] as usize;
        let (ref_mv_count, mode_ctx) = ops.with_mbmi_ext(|ext| {
            (
                ext.ref_mv_count[rft] as i32,
                mode_context_analyzer(&ext.mode_context, ref_frames),
            )
        });
        let mut compare_mode = MB_MODE_COUNT as PREDICTION_MODE;
        if this_mode as i32 == NEARMV as i32 {
            if ref_mv_count == 0 {
                compare_mode = NEARESTMV as PREDICTION_MODE;
            }
            if ref_mv_count == 1 && cfg.global_motion_wmtype[rf0] as i32 <= TRANSLATION as i32 {
                compare_mode = GLOBALMV as PREDICTION_MODE;
            }
        }
        if this_mode as i32 == GLOBALMV as i32 {
            if ref_mv_count == 0 && cfg.global_motion_wmtype[rf0] as i32 <= TRANSLATION as i32 {
                compare_mode = NEARESTMV as PREDICTION_MODE;
            }
            if ref_mv_count == 1 {
                compare_mode = NEARMV as PREDICTION_MODE;
            }
        }
        if compare_mode as i32 != MB_MODE_COUNT as i32
            && search_state.modelled_rd[compare_mode as usize][0][rf0] != i64::MAX
        {
            let (compare_cost, this_cost) = ops.with_mode_costs(|mc| {
                (
                    cost_mv_ref(mc, compare_mode, mode_ctx),
                    cost_mv_ref(mc, this_mode, mode_ctx),
                )
            });
            if this_cost > compare_cost {
                search_state.modelled_rd[this_mode as usize][0][rf0] =
                    search_state.modelled_rd[compare_mode as usize][0][rf0];
                return true;
            }
        }
        false
    }

    #[inline]
    fn inter_mode_compatible_skip(
        cfg: &FrameConfig,
        blk: &BlockContext,
        bsize: BLOCK_SIZE,
        curr_mode: PREDICTION_MODE,
        ref_frames: [MV_REFERENCE_FRAME; 2],
    ) -> bool {
        let comp_pred = ref_frames[1] as i32 > INTRA_FRAME as i32;
        if comp_pred {
            if is_comp_ref_allowed(bsize) == 0
                || (cfg.ref_frame_flags & av1_ref_frame_flag_list[ref_frames[1] as usize] as i32)
                    == 0
                || cfg.frame_is_intra_only
                || cfg.reference_mode as i32 == SINGLE_REFERENCE as i32
                || blk.seg_ref_active
            {
                return true;
            }
        }
        if ref_frames[0] as i32 > INTRA_FRAME as i32 && ref_frames[1] as i32 == INTRA_FRAME as i32 {
            if is_interintra_allowed_bsize(bsize) == 0 || is_interintra_allowed_mode(curr_mode) == 0
            {
                return true;
            }
        }
        false
    }

    #[allow(clippy::too_many_arguments)]
    fn inter_mode_search_order_independent_skip(
        ops: &impl RdoptOps,
        cfg: &FrameConfig,
        blk: &BlockContext,
        mode_skip_mask: &mode_skip_mask_t,
        search_state: &mut InterModeSearchState,
        skip_ref_frame_mask: i32,
        mode: PREDICTION_MODE,
        ref_frame: [MV_REFERENCE_FRAME; 2],
    ) -> i32 {
        if mask_says_skip(mode_skip_mask, ref_frame, mode) {
            return 1;
        }
        let ref_type = ref_frame_type(ref_frame) as i32;
        if cfg.sf_use_real_time_ref_set == 0
            && prune_ref_frame_check(ops, cfg, ref_type as MV_REFERENCE_FRAME)
        {
            return 1;
        }
        if cfg.motion_vector_unit_test != 0 && ref_frame[0] as i32 == INTRA_FRAME as i32 {
            return 1;
        }
        if skip_repeated_mv(ops, cfg, mode, ref_frame, search_state) {
            return 1;
        }
        let (_, mb_mode_cache, left_mbmi, above_mbmi) = ops.read_x_pred_info();
        if blk.use_mb_mode_cache != 0 {
            if let Some(cached_mi) = mb_mode_cache {
                let cached_mode = cached_mi.mode;
                let cached_frame = cached_mi.ref_frame;
                let cached_mode_is_single = cached_frame[1] as i32 <= INTRA_FRAME as i32;
                if is_mode_intra(cached_mode) != 0 && mode as i32 != cached_mode as i32 {
                    return 1;
                }
                if cached_mode_is_single {
                    if mode as i32 != cached_mode as i32
                        || ref_frame[0] as i32 != cached_frame[0] as i32
                    {
                        return 1;
                    }
                } else {
                    let mode_is_single = ref_frame[1] as i32 <= INTRA_FRAME as i32;
                    if mode_is_single {
                        let skip_motion_mode_only = if cached_mode as i32 == NEW_NEARMV as i32
                            || cached_mode as i32 == NEW_NEARESTMV as i32
                        {
                            i32::from(ref_frame[0] as i32 == cached_frame[0] as i32)
                        } else if cached_mode as i32 == NEAR_NEWMV as i32
                            || cached_mode as i32 == NEAREST_NEWMV as i32
                        {
                            i32::from(ref_frame[0] as i32 == cached_frame[1] as i32)
                        } else if cached_mode as i32 == NEW_NEWMV as i32 {
                            i32::from(
                                ref_frame[0] as i32 == cached_frame[0] as i32
                                    || ref_frame[0] as i32 == cached_frame[1] as i32,
                            )
                        } else {
                            0
                        };
                        return 1 + skip_motion_mode_only;
                    } else if mode as i32 != cached_mode as i32
                        || ref_frame[0] as i32 != cached_frame[0] as i32
                        || ref_frame[1] as i32 != cached_frame[1] as i32
                    {
                        return 1;
                    }
                }
            }
        }
        if search_state.best_rd == i64::MAX
            && blk.partition as i32 == PARTITION_NONE as i32
            && blk.must_find_valid_partition != 0
        {
            return 0;
        }
        if cfg.sf_prune_nearmv_using_neighbors as i32 != 0
            && (mode as i32 == NEAR_NEARMV as i32 || mode as i32 == NEARMV as i32)
            && search_state.best_rd != i64::MAX
            && blk.left_available
            && blk.up_available
        {
            const THRESHOLDS: [[i32; 3]; 3] = [[1, 0, 0], [1, 1, 0], [2, 1, 0]];
            let qindex_sub_range = blk.qindex * 3 / QINDEX_RANGE;
            c_assert!(
                cfg.sf_prune_nearmv_using_neighbors as i32 <= PRUNE_NEARMV_MAX as i32
                    && qindex_sub_range < 3,
                c"sf->inter_sf.prune_nearmv_using_neighbors <= PRUNE_NEARMV_MAX && qindex_sub_range < 3",
                c"upstream/aom/av1/encoder/rdopt.c",
                4626,
                c"inter_mode_search_order_independent_skip"
            );
            let thresh = THRESHOLDS[(cfg.sf_prune_nearmv_using_neighbors as i32 - 1) as usize]
                [qindex_sub_range as usize];
            c_assert!(
                (0..=2).contains(&thresh),
                c"num_ref_frame_pair_match_thresh <= 2 && num_ref_frame_pair_match_thresh >= 0",
                c"upstream/aom/av1/encoder/rdopt.c",
                4632,
                c"inter_mode_search_order_independent_skip"
            );
            let mut matches = 0i32;
            if let Some(l) = left_mbmi {
                matches += match_ref_frame_pair(&l, ref_frame);
            }
            if let Some(a) = above_mbmi {
                matches += match_ref_frame_pair(&a, ref_frame);
            }
            if matches < thresh {
                return 1;
            }
        }
        let mut skip_motion_mode = 0i32;
        if blk.partition as i32 != PARTITION_NONE as i32 {
            c_assert!(
                ref_type > NONE_FRAME as i32,
                c"ref_type > NONE_FRAME",
                c"upstream/aom/av1/encoder/rdopt.c",
                4646,
                c"inter_mode_search_order_independent_skip"
            );
            let mut skip_ref = skip_ref_frame_mask & (1 << ref_type);
            if ref_type <= ALTREF_FRAME as i32
                && skip_ref != 0
                && is_ref_frame_used_by_compound_ref(ref_type, skip_ref_frame_mask)
            {
                skip_motion_mode = 1;
                skip_ref = 0;
            }
            if is_ref_frame_used_in_cache(ref_type as MV_REFERENCE_FRAME, mb_mode_cache.as_ref()) {
                skip_ref = 0;
                skip_motion_mode = i32::from(
                    ref_type <= ALTREF_FRAME as i32
                        && mb_mode_cache
                            .is_some_and(|c| c.ref_frame[1] as i32 > INTRA_FRAME as i32),
                );
            }
            if skip_ref != 0 {
                return 1;
            }
        }
        if ref_frame[0] as i32 == INTRA_FRAME as i32
            && mode as i32 != DC_PRED as i32
            && (cfg.sf_mode_search_skip_flags & FLAG_SKIP_INTRA_LOWVAR as u32) != 0
            && blk.source_variance < 64
        {
            return 1;
        }
        if skip_motion_mode != 0 {
            2
        } else {
            0
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn update_search_state(
        ops: &mut impl RdoptOps,
        search_state: &mut InterModeSearchState,
        best_rd_stats_dst: &mut RD_STATS,
        new_best_rd_stats: &RD_STATS,
        new_best_rd_stats_y: &RD_STATS,
        new_best_rd_stats_uv: &RD_STATS,
        new_best_mode: THR_MODES,
        txfm_search_done: i32,
    ) {
        let mbmi = ops.read_mbmi();
        let skip_ctx = ops.query_i32(RdoptQuery::SkipTxfmCtx) as usize;
        let skip_txfm = i32::from(
            mbmi.skip_txfm != 0 && is_mode_intra(av1_mode_defs[new_best_mode as usize].mode) == 0,
        );
        search_state.best_rd = new_best_rd_stats.rdcost;
        search_state.best_mode_index = new_best_mode;
        *best_rd_stats_dst = *new_best_rd_stats;
        search_state.best_mbmode = mbmi;
        search_state.best_skip2 = skip_txfm;
        search_state.best_mode_skippable = new_best_rd_stats.skip_txfm as i32;
        if txfm_search_done != 0 {
            let skip_rate = ops.with_mode_costs(|mc| {
                mc.skip_txfm_cost[skip_ctx]
                    [usize::from(new_best_rd_stats.skip_txfm != 0 || skip_txfm != 0)]
            });
            let scaled_skip_rate =
                ops.mbmi_rate_query(MbmiRateQuery::IncreaseMotionModeRate(&mbmi, skip_rate)) as i32;
            search_state.best_rate_y = new_best_rd_stats_y.rate + scaled_skip_rate;
            search_state.best_rate_uv = new_best_rd_stats_uv.rate;
        }
        search_state.best_y_rdcost = *new_best_rd_stats_y;
        ops.tx_map_op(TxMapOp::CopyXdToCtx);
    }

    #[allow(clippy::too_many_arguments)]
    fn evaluate_motion_mode_for_winner_candidates(
        ops: &mut impl RdoptOps,
        cfg: &FrameConfig,
        blk: &BlockContext,
        rd_cost: &mut RD_STATS,
        args: &mut HandleInterModeArgs,
        interintra_modes: &mut [INTERINTRA_MODE; 8],
        yv12_mb: &[[buf_2d; 3]; 8],
        cands: &[motion_mode_candidate; 10],
        num_best_cand: i32,
        do_tx_search: i32,
        bsize: BLOCK_SIZE,
        best_est_rd: &mut i64,
        search_state: &mut InterModeSearchState,
        yrd: &mut i64,
    ) {
        for cand in 0..num_best_cand as usize {
            let mut rd_stats = init_rd_stats();
            let mut rd_stats_y = init_rd_stats();
            let mut rd_stats_uv = init_rd_stats();
            let mut rate_mv = cands[cand].rate_mv;
            args.skip_motion_mode = cands[cand].skip_motion_mode;
            let mut mbmi = cands[cand].mbmi;
            rd_stats.rate = cands[cand].rate2_nocoeff;
            if is_inter_singleref_mode(mbmi.mode) == 0 {
                continue;
            }
            ops.update_x_state(XStateUpdate::SetSkipTxfm(0));
            let (orig_dst, _) = ops.read_xd_bufs();
            mbmi.motion_mode = SIMPLE_TRANSLATION as MOTION_MODE;
            ops.write_mbmi(&mbmi);
            ops.pred_op(PredOp::SetRefPtrsAndPre(
                mbmi.ref_frame[0],
                mbmi.ref_frame[1],
                yv12_mb,
                cfg.num_planes,
            ));
            let mut skip_rd = search_state.best_skip_rd;
            let mut this_yrd = i64::MAX;
            let ret_value = motion_mode_rd(
                ops,
                cfg,
                blk,
                bsize,
                &mut rd_stats,
                &mut rd_stats_y,
                &mut rd_stats_uv,
                args,
                search_state,
                interintra_modes,
                search_state.best_rd,
                &mut skip_rd,
                &mut rate_mv,
                &orig_dst,
                best_est_rd,
                do_tx_search,
                1,
                &mut this_yrd,
            );
            if ret_value != i64::MAX {
                mbmi = ops.read_mbmi();
                rd_stats.rdcost = rdcost(rd_stats.rate, rd_stats.dist, blk.rdmult);
                let mode_enum =
                    get_prediction_mode_idx(mbmi.mode, mbmi.ref_frame[0], mbmi.ref_frame[1]);
                ops.winner_ctx_op(WinnerCtxOp::StoreWinner {
                    mbmi: &mbmi,
                    rd_stats: Some(&rd_stats),
                    rd_stats_y: Some(&rd_stats_y),
                    rd_stats_uv: Some(&rd_stats_uv),
                    mode_enum,
                    bsize,
                    rd: rd_stats.rdcost,
                    multi_type: cfg.sf_multi_winner_mode_type as i32,
                    txfm_done: do_tx_search,
                });
                if rd_stats.rdcost < search_state.best_rd {
                    *yrd = this_yrd;
                    update_search_state(
                        ops,
                        search_state,
                        rd_cost,
                        &rd_stats,
                        &rd_stats_y,
                        &rd_stats_uv,
                        mode_enum,
                        do_tx_search,
                    );
                    if do_tx_search != 0 {
                        search_state.best_skip_rd[0] = skip_rd[0];
                    }
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn skip_inter_mode(
        ops: &impl RdoptOps,
        cfg: &FrameConfig,
        blk: &BlockContext,
        bsize: BLOCK_SIZE,
        ref_frame_rd: &mut [i64; 8],
        midx: usize,
        sf_args: &mut CoreInterModeSFArgs,
        skip_motion_mode: &mut i32,
        mode_skip_mask: &mode_skip_mask_t,
        search_state: &mut InterModeSearchState,
        is_low_temp_var: i32,
    ) -> bool {
        let mode_enum = av1_default_mode_order[midx];
        let mode_def = av1_mode_defs[mode_enum as usize];
        let this_mode = mode_def.mode;
        let ref_frames = mode_def.ref_frame;
        let ref_frame = ref_frames[0];
        let second_ref_frame = ref_frames[1];
        let comp_pred = second_ref_frame as i32 > INTRA_FRAME as i32;

        if ref_frame as i32 == INTRA_FRAME as i32 {
            return true;
        }
        if cfg.sf_skip_arf_compound != 0 && cfg.update_type as i32 == ARF_UPDATE as i32 && comp_pred
        {
            return true;
        }
        if is_low_temp_var != 0
            && !comp_pred
            && ref_frame as i32 != LAST_FRAME as i32
            && this_mode as i32 != NEARESTMV as i32
        {
            return true;
        }
        if inter_mode_compatible_skip(cfg, blk, bsize, this_mode, ref_frames) {
            return true;
        }
        let ret = inter_mode_search_order_independent_skip(
            ops,
            cfg,
            blk,
            mode_skip_mask,
            search_state,
            sf_args.skip_ref_frame_mask,
            this_mode,
            ref_frames,
        );
        if ret == 1 {
            return true;
        }
        *skip_motion_mode = i32::from(ret == 2);

        if cfg.sf_skip_interp_filter_search == 0
            && cfg.sf_prune_comp_search_by_single_result > 0
            && comp_pred
            && sf_args.reach_first_comp_mode == 0
        {
            analyze_single_states(cfg.sf_prune_comp_search_by_single_result, search_state);
            sf_args.reach_first_comp_mode = 1;
        }
        let mul_fact = if search_state.best_mode_skippable != 0 {
            sf_args.mode_thresh_mul_fact
        } else {
            1 << MODE_THRESH_QBITS
        };
        let mode_threshold = (search_state.mode_threshold[mode_enum as usize] * mul_fact as i64)
            >> MODE_THRESH_QBITS;
        if search_state.best_rd < mode_threshold {
            return true;
        }
        if cfg.sf_skip_interp_filter_search == 0
            && cfg.sf_prune_comp_search_by_single_result > 0
            && comp_pred
        {
            let skip = ops.with_mbmi_ext(|ext| {
                compound_skip_by_single_states(
                    cfg.sf_prune_comp_search_by_single_result,
                    search_state,
                    this_mode,
                    ref_frame,
                    second_ref_frame,
                    ext,
                )
            });
            if skip {
                return true;
            }
        }
        if cfg.sf_prune_compound_using_single_ref != 0 && comp_pred {
            if sf_args.prune_cpd_using_sr_stats_ready == 0
                && sf_args.num_single_modes_processed == NUM_SINGLE_REF_MODES as i32
            {
                find_top_ref(ref_frame_rd);
                sf_args.prune_cpd_using_sr_stats_ready = 1;
            }
            if sf_args.prune_cpd_using_sr_stats_ready != 0
                && !in_single_ref_cutoff(ref_frame_rd, ref_frame, second_ref_frame)
            {
                return true;
            }
        }
        if cfg.sf_skip_ext_comp_nearmv_mode != 0
            && (this_mode as i32 == NEW_NEARMV as i32 || this_mode as i32 == NEAR_NEWMV as i32)
        {
            return true;
        }
        if cfg.sf_prune_ext_comp_using_neighbors != 0 && comp_pred {
            let (_, _, left_mbmi, above_mbmi) = ops.read_x_pred_info();
            if compound_skip_using_neighbor_refs(
                left_mbmi.as_ref(),
                above_mbmi.as_ref(),
                this_mode,
                ref_frames,
                cfg.sf_prune_ext_comp_using_neighbors,
            ) {
                return true;
            }
        }
        if cfg.sf_prune_comp_using_best_single_mode_ref != 0
            && comp_pred
            && skip_compound_using_best_single_mode_ref(
                this_mode,
                ref_frames,
                &search_state.best_single_mode,
                cfg.sf_prune_comp_using_best_single_mode_ref,
            )
        {
            return true;
        }
        if cfg.sf_prune_nearest_near_mv_using_refmv_weight != 0 && !comp_pred {
            let rft = ref_frame_type(ref_frames) as usize;
            let skip = ops.with_mbmi_ext(|ext| {
                skip_nearest_near_mv_using_refmv_weight(
                    blk.left_available,
                    blk.up_available,
                    ext,
                    this_mode,
                    rft,
                    search_state.best_mbmode.mode,
                ) != 0
            });
            if skip {
                c_assert!(
                    is_inter_mode(search_state.best_mbmode.mode) != 0,
                    c"is_inter_mode(args->search_state->best_mbmode.mode)",
                    c"upstream/aom/av1/encoder/rdopt.c",
                    5314,
                    c"skip_inter_mode"
                );
                return true;
            }
        }
        if cfg.sf_prune_inter_modes_with_golden_ref != 0
            && ref_frame as i32 == GOLDEN_FRAME as i32
            && !comp_pred
        {
            let subgop_size = cfg.gf_group_size.min(16);
            if cfg.frames_since_golden > (subgop_size >> 2)
                && search_state.best_mbmode.ref_frame[0] as i32 != GOLDEN_FRAME as i32
                && ((bsize as i32 > BLOCK_16X16 as i32 && this_mode as i32 == NEWMV as i32)
                    || this_mode as i32 == NEARMV as i32)
            {
                return true;
            }
        }
        false
    }

    #[allow(clippy::too_many_arguments)]
    fn tx_search_best_inter_candidates(
        ops: &mut impl RdoptOps,
        cfg: &FrameConfig,
        blk: &BlockContext,
        best_rd_so_far: i64,
        bsize: BLOCK_SIZE,
        yv12_mb: &[[buf_2d; 3]; 8],
        search_state: &mut InterModeSearchState,
        rd_cost: &mut RD_STATS,
        yrd: &mut i64,
    ) {
        let skip_ctx = ops.query_i32(RdoptQuery::SkipTxfmCtx) as usize;
        let InterModesResult::Sorted(capped_num, top_est_rd) = ops.inter_modes_op(
            InterModesOp::SortAndCap(cfg.sf_num_inter_modes_for_tx_search),
        ) else {
            unreachable!()
        };
        search_state.best_rd = best_rd_so_far;
        search_state.best_mode_index = THR_INVALID as THR_MODES;
        ops.update_x_state(XStateUpdate::SetWinnerModeCount(0));
        let mbmi_cur = ops.read_mbmi();
        ops.winner_ctx_op(WinnerCtxOp::StoreWinner {
            mbmi: &mbmi_cur,
            rd_stats: None,
            rd_stats_y: None,
            rd_stats_uv: None,
            mode_enum: THR_INVALID as THR_MODES,
            bsize,
            rd: best_rd_so_far,
            multi_type: cfg.sf_multi_winner_mode_type as i32,
            txfm_done: 0,
        });

        *yrd = i64::MAX;
        let mut best_rd_in_this_partition = i64::MAX;
        let mut num_inter_mode_cands = capped_num;
        let mut newmv_mode_evaled = false;
        let max_allowed_cands = if cfg.sf_limit_inter_mode_cands != 0 {
            const NUM_ALLOWED: [i32; 5] = [i32::MAX, 10, 9, 6, 2];
            c_assert!(
                cfg.sf_limit_inter_mode_cands <= 4,
                c"cpi->sf.inter_sf.limit_inter_mode_cands <= 4",
                c"upstream/aom/av1/encoder/rdopt.c",
                5404,
                c"tx_search_best_inter_candidates"
            );
            NUM_ALLOWED[cfg.sf_limit_inter_mode_cands as usize]
        } else {
            i32::MAX
        };
        let num_mode_thresh = if cfg.sf_limit_txfm_eval_per_mode != 0 {
            const NUM_THRESH: [i32; 4] = [i32::MAX, 4, 3, 0];
            c_assert!(
                cfg.sf_limit_txfm_eval_per_mode <= 3,
                c"cpi->sf.inter_sf.limit_txfm_eval_per_mode <= 3",
                c"upstream/aom/av1/encoder/rdopt.c",
                5414,
                c"tx_search_best_inter_candidates"
            );
            NUM_THRESH[cfg.sf_limit_txfm_eval_per_mode as usize]
        } else {
            i32::MAX
        };
        let mut num_tx_cands = 0i32;
        let mut num_tx_search_modes = [0i32; 12];
        let txfm_rd_gate_level = get_txfm_rd_gate_level(
            cfg.enable_masked_compound,
            &cfg.sf_txfm_rd_gate_level,
            bsize,
            TX_SEARCH_DEFAULT as TX_SEARCH_CASE,
            0,
        );

        let mut j = 0i32;
        while j < num_inter_mode_cands {
            let InterModesResult::Cand(cand_mbmi, curr_est_rd, mode_rate, curr_sse) =
                ops.inter_modes_op(InterModesOp::ReadCand(j))
            else {
                unreachable!()
            };
            ops.write_mbmi(&cand_mbmi);
            let prediction_mode = cand_mbmi.mode;
            if curr_est_rd as f64 * 0.80f64 > top_est_rd as f64 {
                break;
            }
            let mode_slot = (prediction_mode as i32 - INTER_MODE_START as i32) as usize;
            if num_tx_cands > num_mode_thresh
                && ((prediction_mode as i32 != NEARESTMV as i32
                    && num_tx_search_modes[mode_slot] >= 1)
                    || (prediction_mode as i32 == NEARESTMV as i32
                        && num_tx_search_modes[mode_slot] >= 2))
            {
                j += 1;
                continue;
            }
            ops.update_x_state(XStateUpdate::SetSkipTxfm(0));
            ops.pred_op(PredOp::SetRefPtrsAndPre(
                cand_mbmi.ref_frame[0],
                cand_mbmi.ref_frame[1],
                yv12_mb,
                cfg.num_planes,
            ));
            let mut rd_stats = ZERO_RD_STATS;
            let mut rd_stats_y = ZERO_RD_STATS;
            let mut rd_stats_uv = ZERO_RD_STATS;
            let mut skip_rd = i64::MAX;
            if txfm_rd_gate_level != 0 {
                skip_rd = rdcost(mode_rate, curr_sse, blk.rdmult);
                let InterModesResult::Bool(eval_txfm) =
                    ops.inter_modes_op(InterModesOp::CheckTxfmEval(
                        bsize,
                        search_state.best_skip_rd[0],
                        skip_rd,
                        txfm_rd_gate_level,
                    ))
                else {
                    unreachable!()
                };
                if !eval_txfm {
                    j += 1;
                    continue;
                }
            }
            ops.pred_op(PredOp::EncBuildInterPredictor(
                blk.mi_row,
                blk.mi_col,
                None,
                bsize,
                0,
                cfg.num_planes - 1,
            ));
            if cand_mbmi.motion_mode as i32 == OBMC_CAUSAL as i32 {
                ops.pred_op(PredOp::BuildObmcInterPredictorsSb);
            }
            num_tx_cands += 1;
            if have_newmv_in_inter_mode(prediction_mode) != 0 {
                newmv_mode_evaled = true;
            }
            num_tx_search_modes[mode_slot] += 1;
            if ops.txfm_search(
                bsize,
                &mut rd_stats,
                &mut rd_stats_y,
                &mut rd_stats_uv,
                mode_rate,
                search_state.best_rd,
            ) {
                let mbmi = ops.read_mbmi();
                let skip_txfm_cost = ops.with_mode_costs(|mc| mc.skip_txfm_cost[skip_ctx]);
                if cfg.sf_inter_mode_rd_model_estimation == 1 {
                    ops.inter_modes_op(InterModesOp::DataPush(
                        mbmi.bsize,
                        rd_stats.sse,
                        rd_stats.dist,
                        rd_stats_y.rate
                            + rd_stats_uv.rate
                            + skip_txfm_cost[mbmi.skip_txfm as usize],
                    ));
                }
                increase_motion_mode_rdstats(
                    ops,
                    cfg,
                    &mbmi,
                    &mut rd_stats,
                    Some(&mut rd_stats_y),
                    Some(&mut rd_stats_uv),
                );
                let skip_rate = if rd_stats.skip_txfm != 0 {
                    skip_txfm_cost[1]
                } else {
                    skip_txfm_cost[0]
                };
                let scaled_skip_rate = ops
                    .mbmi_rate_query(MbmiRateQuery::IncreaseMotionModeRate(&mbmi, skip_rate))
                    as i32;
                let y_rate = scaled_skip_rate
                    + if rd_stats.skip_txfm != 0 {
                        0
                    } else {
                        rd_stats_y.rate
                    };
                let this_yrd = rdcost(y_rate + mode_rate, rd_stats_y.dist, blk.rdmult);
                rd_stats.rdcost = rdcost(rd_stats.rate, rd_stats.dist, blk.rdmult);
                let mode_enum =
                    get_prediction_mode_idx(prediction_mode, mbmi.ref_frame[0], mbmi.ref_frame[1]);
                ops.winner_ctx_op(WinnerCtxOp::StoreWinner {
                    mbmi: &mbmi,
                    rd_stats: Some(&rd_stats),
                    rd_stats_y: Some(&rd_stats_y),
                    rd_stats_uv: Some(&rd_stats_uv),
                    mode_enum,
                    bsize,
                    rd: rd_stats.rdcost,
                    multi_type: cfg.sf_multi_winner_mode_type as i32,
                    txfm_done: 1,
                });
                if rd_stats.rdcost < best_rd_in_this_partition {
                    best_rd_in_this_partition = rd_stats.rdcost;
                    *yrd = this_yrd;
                }
                if rd_stats.rdcost < search_state.best_rd {
                    update_search_state(
                        ops,
                        search_state,
                        rd_cost,
                        &rd_stats,
                        &rd_stats_y,
                        &rd_stats_uv,
                        mode_enum,
                        1,
                    );
                    search_state.best_skip_rd[0] = skip_rd;
                    if cfg.sf_inter_mode_txfm_breakout != 0 {
                        if j == 0
                            && (search_state.best_mbmode.skip_txfm != 0 || rd_stats.skip_txfm != 0)
                        {
                            const MAX_CANDS_CAP: [i32; 5] = [2, 3, 5, 7, 9];
                            let qindex_band = (5 * blk.qindex) >> QINDEX_BITS;
                            num_inter_mode_cands =
                                MAX_CANDS_CAP[qindex_band as usize].min(capped_num);
                        } else if j == 0 && has_second_ref(&search_state.best_mbmode) {
                            let aggr = (cfg.sf_inter_mode_txfm_breakout - 1) as usize;
                            const MAX_CANDS_CAP_CMP: [[i32; 4]; 2] = [[10, 7, 5, 4], [10, 7, 5, 3]];
                            let qindex_band_cmp = (4 * blk.qindex) >> QINDEX_BITS;
                            num_inter_mode_cands =
                                MAX_CANDS_CAP_CMP[aggr][qindex_band_cmp as usize].min(capped_num);
                        }
                    }
                }
                if num_tx_cands > max_allowed_cands && newmv_mode_evaled {
                    break;
                }
            }
            j += 1;
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn search_intra_modes_in_interframe(
        ops: &mut impl RdoptOps,
        cfg: &FrameConfig,
        blk: &BlockContext,
        search_state: &mut InterModeSearchState,
        rd_cost: &mut RD_STATS,
        bsize: BLOCK_SIZE,
        mode_skip_mask: &mode_skip_mask_t,
        intra_ref_frame_cost: u32,
        yrd_threshold: i64,
    ) {
        let mut is_best_y_mode_intra = false;
        let mut best_intra_rd_stats_y = ZERO_RD_STATS;
        let mut best_rd_y = i64::MAX;
        let mut best_mode_cost_y = -1i32;
        let mut best_mbmi = ops.read_mbmi();
        let mut best_mode_enum = THR_INVALID as THR_MODES;
        let mut best_tx_type_map = TxTypeMapScratch::new();
        let num_4x4 = bsize_to_num_blk(bsize) as usize;
        let mut best_model_rd = i64::MAX;
        let mut top_intra_model_rd = [i64::MAX; 4];

        if cfg.sharpness != 0 {
            let bh = mi_size_high[bsize as usize] as i32;
            let bw = mi_size_wide[bsize as usize] as i32;
            if bh > 4 || bw > 4 {
                return;
            }
        }
        let mut mbmi = ops.read_mbmi();
        mbmi.skip_txfm = 0;
        ops.write_mbmi(&mbmi);

        let total_modes = PAETH_PRED as i32 - DC_PRED as i32 + 1 + 6 * 8;
        for mode_idx in 0..total_modes {
            if cfg.sf_skip_intra_in_interframe != 0
                && search_state.intra_search_state.skip_intra_modes != 0
            {
                break;
            }
            ops.intra_op(IntraOp::SetYModeAndDeltaAngle(
                mode_idx,
                cfg.sf_prune_luma_odd_delta_angles_in_intra,
            ));
            mbmi = ops.read_mbmi();
            c_assert!(
                (mbmi.mode as i32) < INTRA_MODE_END as i32,
                c"mbmi->mode < INTRA_MODE_END",
                c"upstream/aom/av1/encoder/rdopt.c",
                5680,
                c"search_intra_modes_in_interframe"
            );
            if (mode_skip_mask.pred_modes[INTRA_FRAME as usize] & (1u32 << mbmi.mode as i32)) != 0 {
                continue;
            }
            let mode_enum = get_prediction_mode_idx(
                mbmi.mode,
                INTRA_FRAME as MV_REFERENCE_FRAME,
                NONE_FRAME as MV_REFERENCE_FRAME,
            );
            if (!cfg.enable_smooth_intra || cfg.sf_disable_smooth_intra != 0)
                && matches!(
                    mbmi.mode as u32,
                    SMOOTH_PRED | SMOOTH_H_PRED | SMOOTH_V_PRED
                )
            {
                continue;
            }
            if !cfg.enable_paeth_intra && mbmi.mode as i32 == PAETH_PRED as i32 {
                continue;
            }
            if av1_is_directional_mode(mbmi.mode) != 0
                && !(av1_use_angle_delta(bsize) != 0 && cfg.enable_angle_delta)
                && mbmi.angle_delta[PLANE_TYPE_Y as usize] != 0
            {
                continue;
            }
            let this_mode = mbmi.mode;
            c_assert!(
                av1_mode_defs[mode_enum as usize].ref_frame[0] as i32 == INTRA_FRAME as i32,
                c"av1_mode_defs[mode_enum].ref_frame[0] == INTRA_FRAME",
                c"upstream/aom/av1/encoder/rdopt.c",
                5701,
                c"search_intra_modes_in_interframe"
            );
            c_assert!(
                av1_mode_defs[mode_enum as usize].ref_frame[1] as i32 == NONE_FRAME as i32,
                c"av1_mode_defs[mode_enum].ref_frame[1] == NONE_FRAME",
                c"upstream/aom/av1/encoder/rdopt.c",
                5702,
                c"search_intra_modes_in_interframe"
            );
            init_mbmi_fields(
                &mut mbmi,
                this_mode,
                av1_mode_defs[mode_enum as usize].ref_frame,
            );
            ops.pred_op(PredOp::SetDefaultInterpFilters(
                &mut mbmi,
                cfg.interp_filter,
            ));
            ops.write_mbmi(&mbmi);
            ops.update_x_state(XStateUpdate::SetSkipTxfm(0));

            if this_mode as i32 != DC_PRED as i32 {
                if (cfg.sf_mode_search_skip_flags & FLAG_SKIP_INTRA_BESTINTER as u32) != 0
                    && this_mode as i32 >= D45_PRED as i32
                    && this_mode as i32 <= PAETH_PRED as i32
                    && search_state.best_mode_index as i32 != THR_INVALID as i32
                    && search_state.best_mbmode.ref_frame[0] as i32 > INTRA_FRAME as i32
                {
                    continue;
                }
                if (cfg.sf_mode_search_skip_flags & FLAG_SKIP_INTRA_DIRMISMATCH as u32) != 0
                    && conditional_skipintra(
                        this_mode,
                        search_state.intra_search_state.best_intra_mode,
                    ) != 0
                {
                    continue;
                }
            }

            let IntraOpResult::IntraY(mut out) = ops.intra_op(IntraOp::HandleIntraY {
                state: &mut search_state.intra_search_state,
                bsize,
                intra_ref_frame_cost,
                best_rd: search_state.best_rd,
                best_model_rd: &mut best_model_rd,
                top_intra_model_rd: &mut top_intra_model_rd,
            }) else {
                unreachable!()
            };
            if out.intra_rd_y < i64::MAX {
                adjust_cost(ops, cfg, bsize, blk.rdmult, &mut out.intra_rd_y, false);
            }
            if out.valid && out.intra_rd_y < yrd_threshold {
                is_best_y_mode_intra = true;
                if out.intra_rd_y < best_rd_y {
                    best_intra_rd_stats_y = out.rd_stats_y;
                    best_mode_cost_y = out.mode_cost_y;
                    best_rd_y = out.intra_rd_y;
                    best_mbmi = ops.read_mbmi();
                    best_mode_enum = mode_enum;
                    ops.tx_map_op(TxMapOp::Save(&mut best_tx_type_map, num_4x4));
                }
            }
        }

        if !is_best_y_mode_intra {
            return;
        }
        c_assert!(
            best_rd_y < i64::MAX,
            c"best_rd_y < INT64_MAX",
            c"upstream/aom/av1/encoder/rdopt.c",
            5751,
            c"search_intra_modes_in_interframe"
        );
        ops.write_mbmi(&best_mbmi);
        ops.tx_map_op(TxMapOp::Restore(&best_tx_type_map));

        let mut intra_rd_stats = init_rd_stats();
        let mut intra_rd_stats_uv = init_rd_stats();
        if cfg.num_planes > 1 {
            let IntraOpResult::Bool(valid) = ops.intra_op(IntraOp::SearchIntraUv {
                state: &mut search_state.intra_search_state,
                bsize,
                intra_rd_stats: &mut intra_rd_stats,
                best_intra_rd_stats_y: &mut best_intra_rd_stats_y,
                intra_rd_stats_uv: &mut intra_rd_stats_uv,
                best_rd: search_state.best_rd,
            }) else {
                unreachable!()
            };
            if !valid {
                return;
            }
        }
        c_assert!(
            best_mode_cost_y >= 0,
            c"best_mode_cost_y >= 0",
            c"upstream/aom/av1/encoder/rdopt.c",
            5773,
            c"search_intra_modes_in_interframe"
        );
        mbmi = ops.read_mbmi();
        intra_rd_stats.rate = best_intra_rd_stats_y.rate + best_mode_cost_y;
        if blk.lossless[mbmi.segment_id() as usize] == 0 && block_signals_txsize(bsize) != 0 {
            best_intra_rd_stats_y.rate -=
                ops.query_i32(RdoptQuery::TxSizeCost(bsize, mbmi.tx_size));
        }
        let mode = mbmi.mode;
        if cfg.num_planes > 1 && blk.is_chroma_ref {
            let cfl_ctx = ops.query_i32(RdoptQuery::IsCflAllowed) as usize;
            let uv_mode_cost = ops.with_mode_costs(|mc| {
                mc.intra_uv_mode_cost[cfl_ctx][mode as usize][mbmi.uv_mode as usize]
            });
            intra_rd_stats.rate += intra_rd_stats_uv.rate
                + ops.query_i32(RdoptQuery::IntraModeInfoCostUv(bsize, uv_mode_cost));
        }
        intra_rd_stats.skip_txfm = 0;
        intra_rd_stats.dist = best_intra_rd_stats_y.dist + intra_rd_stats_uv.dist;
        let skip_ctx = ops.query_i32(RdoptQuery::SkipTxfmCtx) as usize;
        intra_rd_stats.rate += ops.with_mode_costs(|mc| mc.skip_txfm_cost[skip_ctx][0]);
        let this_rd = rdcost(intra_rd_stats.rate, intra_rd_stats.dist, blk.rdmult);
        if this_rd < search_state.best_intra_rd {
            search_state.best_intra_rd = this_rd;
            search_state.intra_search_state.best_intra_mode = mode;
        }
        for slot in &mut search_state.best_pred_rd[..REFERENCE_MODES as usize] {
            if this_rd < *slot {
                *slot = this_rd;
            }
        }
        intra_rd_stats.rdcost = this_rd;
        adjust_rdcost(ops, cfg, bsize, blk.rdmult, &mut intra_rd_stats, false);
        ops.winner_ctx_op(WinnerCtxOp::StoreWinner {
            mbmi: &mbmi,
            rd_stats: Some(&intra_rd_stats),
            rd_stats_y: Some(&best_intra_rd_stats_y),
            rd_stats_uv: Some(&intra_rd_stats_uv),
            mode_enum: best_mode_enum,
            bsize,
            rd: intra_rd_stats.rdcost,
            multi_type: cfg.sf_multi_winner_mode_type as i32,
            txfm_done: 1,
        });
        if intra_rd_stats.rdcost < search_state.best_rd {
            update_search_state(
                ops,
                search_state,
                rd_cost,
                &intra_rd_stats,
                &best_intra_rd_stats_y,
                &intra_rd_stats_uv,
                best_mode_enum,
                1,
            );
        }
    }

    fn skip_intra_modes_in_interframe(
        ops: &impl RdoptOps,
        cfg: &FrameConfig,
        blk: &BlockContext,
        bsize: BLOCK_SIZE,
        search_state: &mut InterModeSearchState,
        inter_cost: i64,
        intra_cost: i64,
    ) {
        let comp_pred = search_state.best_mbmode.ref_frame[1] as i32 > INTRA_FRAME as i32;
        if cfg.sf_prune_intra_mode_based_on_mv_range as i32 != 0
            && bsize as i32 > cfg.sf_max_intra_bsize as i32
            && !comp_pred
        {
            let best_mv = mv_bits(search_state.best_mbmode.mv[0]).1;
            let mv_thresh = 16 << cfg.sf_prune_intra_mode_based_on_mv_range as i32;
            if (best_mv.row as i32).wrapping_abs() < mv_thresh
                && (best_mv.col as i32).wrapping_abs() < mv_thresh
                && blk.source_variance > 128
            {
                search_state.intra_search_state.skip_intra_modes = 1;
                return;
            }
        }
        let skip_intra_in_interframe = cfg.sf_skip_intra_in_interframe;
        if !(skip_intra_in_interframe != 0 && blk.source_variance > 1) {
            return;
        }
        if skip_intra_in_interframe >= 2 && search_state.best_mbmode.skip_txfm != 0 {
            const QINDEX_THRESH: [i32; 2] = [200, MAXQ];
            let ind = usize::from(skip_intra_in_interframe >= 3);
            if have_newmv_in_inter_mode(search_state.best_mbmode.mode) == 0
                && blk.qindex <= QINDEX_THRESH[ind]
            {
                search_state.intra_search_state.skip_intra_modes = 1;
                return;
            } else if skip_intra_in_interframe >= 4 && (inter_cost < 0 || intra_cost < 0) {
                search_state.intra_search_state.skip_intra_modes = 1;
                return;
            }
        }
        if inter_cost >= 0 && intra_cost >= 0 {
            let is_sd = cfg.cm_width.min(cfg.cm_height) <= 480;
            let mut nn_features = [
                search_state.best_mbmode.skip_txfm as f32,
                mi_size_wide_log2[bsize as usize] as f32,
                mi_size_high_log2[bsize as usize] as f32,
                intra_cost as f32,
                inter_cost as f32,
                0.0f32,
            ];
            let scores = ops.nn_predict_skip_intra(is_sd, blk.qindex, blk.bd, &mut nn_features);
            const THRESH: [f32; 5] = [1.4f32; 5];
            c_assert!(
                skip_intra_in_interframe <= 5,
                c"skip_intra_in_interframe <= 5",
                c"upstream/aom/av1/encoder/rdopt.c",
                5944,
                c"skip_intra_modes_in_interframe"
            );
            if scores[1] > scores[0] + THRESH[(skip_intra_in_interframe - 1) as usize] {
                search_state.intra_search_state.skip_intra_modes = 1;
            }
        }
    }

    pub(super) fn pick_inter_mode(
        ops: &mut impl RdoptOps,
        rd_cost: &mut RD_STATS,
        bsize: BLOCK_SIZE,
        best_rd_so_far: i64,
    ) {
        let cfg = ops.frame_config(bsize);
        let blk = ops.block_ctx();
        let ref_mode_ctx = ops.query_i32(RdoptQuery::ReferenceModeCtx) as usize;
        let comp_inter_cost = ops.with_mode_costs(|mc| mc.comp_inter_cost[ref_mode_ctx]);
        let (rd_threshes, thresh_freq_fact) = ops.read_search_state_threshes(blk.segment_id, bsize);
        let mut search_state = init_inter_mode_search_state(
            &rd_threshes,
            &thresh_freq_fact,
            cfg.reference_mode,
            best_rd_so_far,
        );
        let mut interintra_modes = [INTERINTRA_MODES as INTERINTRA_MODE; 8];
        ops.update_x_state(XStateUpdate::InitTopTxNoSplitRd(
            cfg.sf_prune_inter_tx_split_rd_eval_lvl,
        ));
        let mut args = default_handle_inter_mode_args();
        let is_low_temp_var = ops.query_i32(RdoptQuery::BlockTempVar(bsize));

        let max_winner_motion_mode_cand =
            NUM_WINNER_MOTION_MODES[cfg.sf_motion_mode_for_winner_cand as usize] as i32;
        c_assert!(
            max_winner_motion_mode_cand <= 10,
            c"max_winner_motion_mode_cand <= MAX_WINNER_MOTION_MODES",
            c"upstream/aom/av1/encoder/rdopt.c",
            6051,
            c"av1_rd_pick_inter_mode"
        );
        let mut motion_mode_cand = ZERO_MOTION_MODE_CAND;
        let mut best_motion_mode_cands: Option<([motion_mode_candidate; 10], i32)> =
            if cfg.sf_motion_mode_for_winner_cand != 0 {
                Some(([ZERO_MOTION_MODE_CAND; 10], 0))
            } else {
                None
            };

        *rd_cost = invalid_rd_stats();
        ops.update_x_state(XStateUpdate::ResetPredSseAndWarp);

        let mut picked_ref_frames_mask = 0i32;
        if cfg.sf_prune_ref_frame_for_rect_partitions != 0
            && blk.partition as i32 != PARTITION_NONE as i32
            && ((blk.partition as i32 != PARTITION_VERT as i32
                && blk.partition as i32 != PARTITION_HORZ as i32)
                || cfg.sf_prune_ref_frame_for_rect_partitions >= 2)
        {
            picked_ref_frames_mask =
                ops.query_i32(RdoptQuery::PickedRefFramesMask(bsize, cfg.mib_size));
        }
        let skip_ref_frame_mask = if picked_ref_frames_mask != 0 {
            !picked_ref_frames_mask
        } else {
            0
        };

        let mut mode_skip_mask = mode_skip_mask_t {
            pred_modes: [0; 8],
            ref_combo: [[false; 9]; 8],
        };
        let mut ref_costs_single = [0u32; 8];
        let mut ref_costs_comp = [[0u32; 8]; 8];
        let mut yv12_mb = [[ZERO_BUF_2D; 3]; 8];
        set_params_rd_pick_inter_mode(
            ops,
            &cfg,
            &blk,
            &mut args,
            bsize,
            &mut mode_skip_mask,
            skip_ref_frame_mask,
            &mut ref_costs_single,
            &mut ref_costs_comp,
            &mut yv12_mb,
        );

        let mut best_est_rd = i64::MAX;
        let md_ready = ops.query_i32(RdoptQuery::InterModeRdModelReady(bsize)) != 0;
        let do_tx_search = i32::from(
            !((cfg.sf_inter_mode_rd_model_estimation == 1 && md_ready)
                || (cfg.sf_inter_mode_rd_model_estimation == 2
                    && num_pels_log2_lookup[bsize as usize] as i32 > 8)),
        );
        ops.update_x_state(XStateUpdate::SetInterModesNum(0));
        let (_, tmp_buf) = ops.read_xd_bufs();
        let mut ref_frame_rd = [i64::MAX; 8];
        let mut inter_cost = -1i64;
        let mut intra_cost = -1i64;
        let mut inter_cost_info_from_tpl = PruneInfoFromTpl {
            best_inter_cost: 0,
            ref_inter_cost: [0; 7],
        };
        if cfg.sf_prune_inter_modes_based_on_tpl != 0 {
            let (blk_sel, _, _, _) = ops.read_x_pred_info();
            let mut valid_refs = [0i32; 7];
            for frame in LAST_FRAME as i32..REF_FRAMES as i32 {
                let refs = [
                    frame as MV_REFERENCE_FRAME,
                    NONE_FRAME as MV_REFERENCE_FRAME,
                ];
                valid_refs[(frame - 1) as usize] = i32::from(
                    blk_sel.tpl_keep_ref_frame[frame as usize] != 0
                        || prune_ref_by_selective_ref_frame(
                            &cfg.selective_ref_cfg,
                            Some(&blk_sel),
                            refs,
                            &cfg.ref_display_order_hint,
                        ) == 0,
                );
            }
            ops.tpl_nb_op(TplNbOp::BlockLevelTplStats(
                bsize,
                blk.mi_row,
                blk.mi_col,
                &valid_refs,
                &mut inter_cost_info_from_tpl,
            ));
        }

        let do_pruning = !(cfg.cm_width.min(cfg.cm_height) > 480 && cfg.speed <= 1);
        if do_pruning && cfg.sf_skip_intra_in_interframe != 0 && cfg.enable_tpl_model {
            ops.tpl_nb_op(TplNbOp::CostFromTplData(
                bsize,
                blk.mi_row,
                blk.mi_col,
                &mut inter_cost,
                &mut intra_cost,
            ));
        }

        let max_winner_mode_count =
            winner_mode_count_allowed[cfg.sf_multi_winner_mode_type as usize];
        ops.winner_ctx_op(WinnerCtxOp::ZeroWinner(bsize, max_winner_mode_count));
        ops.update_x_state(XStateUpdate::SetWinnerModeCount(0));
        let cur_mbmi = ops.read_mbmi();
        ops.winner_ctx_op(WinnerCtxOp::StoreWinner {
            mbmi: &cur_mbmi,
            rd_stats: None,
            rd_stats_y: None,
            rd_stats_uv: None,
            mode_enum: THR_INVALID as THR_MODES,
            bsize,
            rd: best_rd_so_far,
            multi_type: cfg.sf_multi_winner_mode_type as i32,
            txfm_done: 0,
        });

        let mode_thresh_mul_fact = if cfg.sf_prune_inter_modes_if_skippable != 0 {
            mode_threshold_mul_factor[blk.qindex as usize]
        } else {
            1 << MODE_THRESH_QBITS
        };
        let mut sf_args = CoreInterModeSFArgs {
            skip_ref_frame_mask,
            reach_first_comp_mode: 0,
            mode_thresh_mul_fact,
            num_single_modes_processed: 0,
            prune_cpd_using_sr_stats_ready: 0,
        };
        let mut best_inter_yrd = i64::MAX;
        let (mode_start, mode_end) = if cfg.reference_mode as i32 == SINGLE_REFERENCE as i32 {
            (
                SINGLE_REF_MODE_START as THR_MODES,
                SINGLE_REF_MODE_END as THR_MODES,
            )
        } else {
            (
                THR_INTER_MODE_START as THR_MODES,
                THR_INTER_MODE_END as THR_MODES,
            )
        };
        ops.update_x_state(XStateUpdate::InitCompAvgEstRd(
            cfg.sf_skip_cmp_using_top_cmp_avg_est_rd_lvl,
        ));

        for midx in mode_start as usize..mode_end as usize {
            let mode_enum = av1_default_mode_order[midx];
            let mode_def = av1_mode_defs[mode_enum as usize];
            let this_mode = mode_def.mode;
            let ref_frames = mode_def.ref_frame;
            let ref_frame = ref_frames[0];
            let second_ref_frame = ref_frames[1];
            let is_single_pred = ref_frame as i32 > INTRA_FRAME as i32
                && second_ref_frame as i32 == NONE_FRAME as i32;
            let comp_pred = second_ref_frame as i32 > INTRA_FRAME as i32;

            ops.update_x_state(XStateUpdate::SetSkipTxfm(0));
            sf_args.num_single_modes_processed += i32::from(is_single_pred);

            if skip_inter_mode(
                ops,
                &cfg,
                &blk,
                bsize,
                &mut ref_frame_rd,
                midx,
                &mut sf_args,
                &mut args.skip_motion_mode,
                &mode_skip_mask,
                &mut search_state,
                is_low_temp_var,
            ) {
                continue;
            }

            let mut mbmi = ops.read_mbmi();
            init_mbmi_fields(&mut mbmi, this_mode, ref_frames);
            ops.pred_op(PredOp::SetDefaultInterpFilters(
                &mut mbmi,
                cfg.interp_filter,
            ));
            mbmi.angle_delta[PLANE_TYPE_Y as usize] = 0;
            mbmi.angle_delta[PLANE_TYPE_UV as usize] = 0;
            mbmi.filter_intra_mode_info.use_filter_intra = 0;
            mbmi.set_ref_mv_idx(0);
            ops.write_mbmi(&mbmi);
            ops.pred_op(PredOp::SetRefPtrsAndPre(
                ref_frame,
                second_ref_frame,
                &yv12_mb,
                cfg.num_planes,
            ));

            let ref_best_rd = search_state.best_rd;
            let mut rd_stats = init_rd_stats();
            let mut rd_stats_y = ZERO_RD_STATS;
            let mut rd_stats_uv = ZERO_RD_STATS;
            let ref_frame_cost = if comp_pred {
                ref_costs_comp[ref_frame as usize][second_ref_frame as usize] as i32
            } else {
                ref_costs_single[ref_frame as usize] as i32
            };
            let compmode_cost = if is_comp_ref_allowed(mbmi.bsize) != 0 {
                comp_inter_cost[usize::from(comp_pred)]
            } else {
                0
            };
            let real_compmode_cost = if cfg.reference_mode as i32 == REFERENCE_MODE_SELECT as i32 {
                compmode_cost
            } else {
                0
            };
            args.single_comp_cost = real_compmode_cost;
            args.ref_frame_cost = ref_frame_cost;
            args.best_pred_sse = search_state.best_pred_sse;
            args.skip_ifs = skip_interp_filter_search(
                cfg.encoding_mode,
                cfg.reference_mode,
                cfg.sf_skip_interp_filter_search,
                cfg.sf_winner_mode_ifs,
                is_single_pred,
            );
            let mut skip_rd = search_state.best_skip_rd;
            let mut this_yrd = i64::MAX;
            let mut this_rd = handle_inter_mode(
                ops,
                &cfg,
                &blk,
                bsize,
                &mut rd_stats,
                &mut rd_stats_y,
                &mut rd_stats_uv,
                &mut args,
                &mut search_state,
                &mut interintra_modes,
                ref_best_rd,
                tmp_buf,
                &mut best_est_rd,
                do_tx_search,
                &mut motion_mode_cand,
                &mut skip_rd,
                &inter_cost_info_from_tpl,
                &mut this_yrd,
            );

            mbmi = ops.read_mbmi();
            if cfg.reference_mode as i32 != SINGLE_REFERENCE as i32 {
                if !args.skip_ifs
                    && cfg.sf_prune_comp_search_by_single_result > 0
                    && is_inter_singleref_mode(this_mode) != 0
                {
                    ops.with_mbmi_ext(|ext| collect_single_states(ext, &mut search_state, &mbmi));
                }
                if cfg.sf_prune_comp_using_best_single_mode_ref > 0
                    && is_inter_singleref_mode(this_mode) != 0
                {
                    update_best_single_mode(&mut search_state, this_mode, ref_frame, this_rd);
                }
            }
            if this_rd == i64::MAX {
                continue;
            }
            if mbmi.skip_txfm != 0 {
                rd_stats_y.rate = 0;
                rd_stats_uv.rate = 0;
            }
            if cfg.sf_prune_compound_using_single_ref != 0
                && is_single_pred
                && this_rd < ref_frame_rd[ref_frame as usize]
            {
                ref_frame_rd[ref_frame as usize] = this_rd;
            }
            adjust_cost(ops, &cfg, bsize, blk.rdmult, &mut this_rd, true);
            adjust_rdcost(ops, &cfg, bsize, blk.rdmult, &mut rd_stats, true);
            if this_rd < search_state.best_rd {
                c_assert!(
                    !comp_pred || cfg.reference_mode as i32 != SINGLE_REFERENCE as i32,
                    c"IMPLIES(comp_pred, cm->current_frame.reference_mode != SINGLE_REFERENCE)",
                    c"upstream/aom/av1/encoder/rdopt.c",
                    6309,
                    c"av1_rd_pick_inter_mode"
                );
                search_state.best_pred_sse =
                    ops.query_i32(RdoptQuery::XPredSse(ref_frame as usize)) as u32;
                best_inter_yrd = this_yrd;
                update_search_state(
                    ops,
                    &mut search_state,
                    rd_cost,
                    &rd_stats,
                    &rd_stats_y,
                    &rd_stats_uv,
                    mode_enum,
                    do_tx_search,
                );
                if do_tx_search != 0 {
                    search_state.best_skip_rd[0] = skip_rd[0];
                }
                search_state.best_skip_rd[1] = skip_rd[1];
            }
            if let Some((ref mut cands, ref mut num_cands)) = best_motion_mode_cands {
                handle_winner_cand(
                    &mbmi,
                    cands,
                    num_cands,
                    max_winner_motion_mode_cand,
                    this_rd,
                    &mut motion_mode_cand,
                    args.skip_motion_mode,
                );
            }
            record_best_compound(
                cfg.reference_mode,
                &rd_stats,
                comp_pred,
                blk.rdmult,
                &mut search_state,
                compmode_cost,
            );
        }

        if let Some((ref cands, num_cands)) = best_motion_mode_cands {
            evaluate_motion_mode_for_winner_candidates(
                ops,
                &cfg,
                &blk,
                rd_cost,
                &mut args,
                &mut interintra_modes,
                &yv12_mb,
                cands,
                num_cands,
                do_tx_search,
                bsize,
                &mut best_est_rd,
                &mut search_state,
                &mut best_inter_yrd,
            );
        }

        if do_tx_search != 1 {
            tx_search_best_inter_candidates(
                ops,
                &cfg,
                &blk,
                best_rd_so_far,
                bsize,
                &yv12_mb,
                &mut search_state,
                rd_cost,
                &mut best_inter_yrd,
            );
        }

        skip_intra_modes_in_interframe(
            ops,
            &cfg,
            &blk,
            bsize,
            &mut search_state,
            inter_cost,
            intra_cost,
        );
        let intra_ref_frame_cost = ref_costs_single[INTRA_FRAME as usize];
        search_intra_modes_in_interframe(
            ops,
            &cfg,
            &blk,
            &mut search_state,
            rd_cost,
            bsize,
            &mode_skip_mask,
            intra_ref_frame_cost,
            best_inter_yrd,
        );

        let winner_mode_count = if cfg.sf_multi_winner_mode_type != 0 {
            ops.query_i32(RdoptQuery::XWinnerModeCount)
        } else {
            1
        };
        refine_winner_mode_tx(
            ops,
            &cfg,
            &blk,
            rd_cost,
            bsize,
            &mut search_state,
            &yv12_mb,
            winner_mode_count,
        );
        ops.winner_ctx_op(WinnerCtxOp::SetModeEvalParams(
            DEFAULT_EVAL as MODE_EVAL_TYPE,
        ));

        let mut mbmi = ops.read_mbmi();
        let try_palette = cfg.enable_palette
            && av1_allow_palette(i32::from(cfg.allow_screen_content_tools), mbmi.bsize) != 0
            && is_inter_mode(search_state.best_mbmode.mode) == 0
            && rd_cost.rate != i32::MAX;
        if try_palette {
            let mut this_rd_cost = ZERO_RD_STATS;
            let IntraOpResult::I32(this_skippable) = ops.intra_op(IntraOp::SearchPalette {
                state: &mut search_state.intra_search_state,
                bsize,
                intra_ref_frame_cost,
                this_rd_cost: &mut this_rd_cost,
                best_rd: search_state.best_rd,
            }) else {
                unreachable!()
            };
            if this_rd_cost.rdcost < search_state.best_rd {
                search_state.best_mode_index = THR_DC as THR_MODES;
                mbmi = ops.read_mbmi();
                mbmi.mv[0].as_int = 0;
                ops.write_mbmi(&mbmi);
                rd_cost.rate = this_rd_cost.rate;
                rd_cost.dist = this_rd_cost.dist;
                rd_cost.rdcost = this_rd_cost.rdcost;
                search_state.best_rd = rd_cost.rdcost;
                search_state.best_mbmode = mbmi;
                search_state.best_skip2 = 0;
                search_state.best_mode_skippable = this_skippable;
                ops.tx_map_op(TxMapOp::CopyXdToCtx);
            }
        }

        search_state.best_mbmode.set_skip_mode(0);
        if cfg.skip_mode_flag != 0
            && cfg.sharpness != 3
            && is_comp_ref_allowed(bsize) != 0
            && !blk.seg_ref_active
        {
            rd_pick_skip_mode(ops, &cfg, &blk, rd_cost, &mut search_state, bsize, &yv12_mb);
        }

        if search_state.best_mbmode.ref_mv_idx() != 0
            && !(search_state.best_mbmode.mode as i32 == NEWMV as i32
                || search_state.best_mbmode.mode as i32 == NEW_NEWMV as i32
                || have_nearmv_in_inter_mode(search_state.best_mbmode.mode) != 0)
        {
            search_state.best_mbmode.set_ref_mv_idx(0);
        }

        if search_state.best_mode_index as i32 == THR_INVALID as i32
            || search_state.best_rd >= best_rd_so_far
        {
            rd_cost.rate = i32::MAX;
            rd_cost.rdcost = i64::MAX;
            return;
        }

        let interp_filter = cfg.interp_filter;
        c_assert!(
            interp_filter as i32 == SWITCHABLE as i32
                || interp_filter as i32
                    == filters_bits(search_state.best_mbmode.interp_filters).1.y_filter as i32
                || !is_inter_block(&search_state.best_mbmode),
            c"(interp_filter == SWITCHABLE) || (interp_filter == search_state.best_mbmode.interp_filters.as_filters.y_filter) || !is_inter_block(&search_state.best_mbmode)",
            c"upstream/aom/av1/encoder/rdopt.c",
            6458,
            c"av1_rd_pick_inter_mode"
        );
        c_assert!(
            interp_filter as i32 == SWITCHABLE as i32
                || interp_filter as i32
                    == filters_bits(search_state.best_mbmode.interp_filters).1.x_filter as i32
                || !is_inter_block(&search_state.best_mbmode),
            c"(interp_filter == SWITCHABLE) || (interp_filter == search_state.best_mbmode.interp_filters.as_filters.x_filter) || !is_inter_block(&search_state.best_mbmode)",
            c"upstream/aom/av1/encoder/rdopt.c",
            6462,
            c"av1_rd_pick_inter_mode"
        );

        if cfg.is_src_frame_alt_ref == 0 && cfg.sf_adaptive_rd_thresh != 0 {
            ops.winner_ctx_op(WinnerCtxOp::UpdateRdThreshFact(
                cfg.sf_adaptive_rd_thresh,
                bsize,
                search_state.best_mode_index,
                mode_start,
                mode_end,
            ));
        }

        ops.write_mbmi(&search_state.best_mbmode);
        ops.update_x_state(XStateUpdate::OrSkipTxfm(search_state.best_skip2 as u8));
        if (search_state.best_mbmode.mode as i32 == GLOBALMV as i32
            || search_state.best_mbmode.mode as i32 == GLOBAL_GLOBALMV as i32)
            && ops.query_i32(RdoptQuery::IsNontransGlobalMotion) != 0
        {
            let filters = av1_broadcast_interp_filter(av1_unswitchable_filter(interp_filter));
            c_assert!(
                filters_bits(search_state.best_mbmode.interp_filters).0 == filters_bits(filters).0,
                c"mbmi->interp_filters.as_int == filters.as_int",
                c"upstream/aom/av1/encoder/rdopt.c",
                6481,
                c"av1_rd_pick_inter_mode"
            );
        }
        ops.update_x_state(XStateUpdate::OrSkipTxfm(
            search_state.best_mode_skippable as u8,
        ));
        c_assert!(
            search_state.best_mode_index as i32 != THR_INVALID as i32,
            c"search_state.best_mode_index != THR_INVALID",
            c"upstream/aom/av1/encoder/rdopt.c",
            6488,
            c"av1_rd_pick_inter_mode"
        );
        ops.winner_ctx_op(WinnerCtxOp::StoreCodingContext(
            search_state.best_mode_skippable,
        ));
        if search_state.best_mbmode.palette_mode_info.palette_size[1] > 0 {
            c_assert!(
                try_palette,
                c"try_palette",
                c"upstream/aom/av1/encoder/rdopt.c",
                6498,
                c"av1_rd_pick_inter_mode"
            );
            ops.intra_op(IntraOp::RestoreUvColorMap);
        }
    }

    pub(super) fn pick_inter_mode_sb_seg_skip(
        ops: &mut impl RdoptOps,
        mi_row: i32,
        mi_col: i32,
        rd_cost: &mut RD_STATS,
        bsize: BLOCK_SIZE,
        best_rd_so_far: i64,
    ) {
        let cfg = ops.frame_config(bsize);
        let blk = ops.block_ctx();
        let ref_mode_ctx = ops.query_i32(RdoptQuery::ReferenceModeCtx) as usize;
        let comp_inter_cost0 = ops.with_mode_costs(|mc| mc.comp_inter_cost[ref_mode_ctx][0]);
        let mut ref_costs_single = [0u32; 8];
        let mut ref_costs_comp = [[0u32; 8]; 8];
        ops.pred_op(PredOp::CollectNeighborsRefCounts);
        let ctxs = ops.ref_frame_cost_ctxs();
        ops.with_mode_costs(|mc| {
            estimate_ref_frame_costs(
                blk.seg_ref_active,
                cfg.reference_mode,
                mc,
                &ctxs,
                &mut ref_costs_single,
                &mut ref_costs_comp,
            );
        });
        ops.update_x_state(XStateUpdate::ResetSegSkipPredArrays);
        rd_cost.rate = i32::MAX;
        c_assert!(
            blk.seg_skip_active,
            c"segfeature_active(&cm->seg, segment_id, SEG_LVL_SKIP)",
            c"upstream/aom/av1/encoder/rdopt.c",
            6539,
            c"av1_rd_pick_inter_mode_sb_seg_skip"
        );
        let mut mbmi = ops.read_mbmi();
        mbmi.palette_mode_info.palette_size = [0; 2];
        mbmi.filter_intra_mode_info.use_filter_intra = 0;
        mbmi.mode = GLOBALMV as PREDICTION_MODE;
        mbmi.motion_mode = SIMPLE_TRANSLATION as MOTION_MODE;
        mbmi.uv_mode = UV_DC_PRED as UV_PREDICTION_MODE;
        mbmi.ref_frame[0] = if blk.seg_ref_active {
            blk.seg_ref_data as MV_REFERENCE_FRAME
        } else {
            LAST_FRAME as MV_REFERENCE_FRAME
        };
        mbmi.ref_frame[1] = NONE_FRAME as MV_REFERENCE_FRAME;
        mbmi.tx_size = max_txsize_lookup[bsize as usize];
        mbmi.set_ref_mv_idx(0);
        ops.write_mbmi(&mbmi);
        ops.update_x_state(XStateUpdate::SetSkipTxfm(1));

        ops.warp_op(WarpOp::SegSkipGmAndWarp(
            bsize,
            mi_row,
            mi_col,
            mbmi.ref_frame[0],
            cfg.allow_high_precision_mv,
            cfg.cur_frame_force_integer_mv,
        ));

        let interp_filter = cfg.interp_filter;
        mbmi = ops.read_mbmi();
        ops.pred_op(PredOp::SetDefaultInterpFilters(&mut mbmi, interp_filter));
        ops.write_mbmi(&mbmi);

        let best_filter = if interp_filter as i32 != SWITCHABLE as i32 {
            interp_filter
        } else {
            let mut bf = EIGHTTAP_REGULAR;
            if ops.query_i32(RdoptQuery::IsInterpNeeded) != 0 {
                let mut best_rs = i32::MAX;
                for i in 0..SWITCHABLE_FILTERS as i32 {
                    mbmi.interp_filters = av1_broadcast_interp_filter(i as InterpFilter);
                    ops.write_mbmi(&mbmi);
                    let rs = ops.query_i32(RdoptQuery::SwitchableRate(
                        interp_filter,
                        cfg.enable_dual_filter,
                    ));
                    if rs < best_rs {
                        best_rs = rs;
                        bf = filters_bits(mbmi.interp_filters).1.y_filter as InterpFilter;
                    }
                }
            }
            bf
        };
        mbmi.interp_filters = av1_broadcast_interp_filter(best_filter);
        ops.write_mbmi(&mbmi);

        let mut rate2 = ops.query_i32(RdoptQuery::SwitchableRate(
            interp_filter,
            cfg.enable_dual_filter,
        ));
        if cfg.reference_mode as i32 == REFERENCE_MODE_SELECT as i32 {
            rate2 += comp_inter_cost0;
        }
        rate2 = (rate2 as u32).wrapping_add(ref_costs_single[LAST_FRAME as usize]) as i32;
        let this_rd = rdcost(rate2, 0, blk.rdmult);
        rd_cost.rate = rate2;
        rd_cost.dist = 0;
        rd_cost.rdcost = this_rd;
        if this_rd >= best_rd_so_far {
            rd_cost.rate = i32::MAX;
            rd_cost.rdcost = i64::MAX;
            return;
        }
        c_assert!(
            interp_filter as i32 == SWITCHABLE as i32
                || interp_filter as i32 == filters_bits(mbmi.interp_filters).1.y_filter as i32,
            c"(interp_filter == SWITCHABLE) || (interp_filter == mbmi->interp_filters.as_filters.y_filter)",
            c"upstream/aom/av1/encoder/rdopt.c",
            6619,
            c"av1_rd_pick_inter_mode_sb_seg_skip"
        );
        if cfg.sf_adaptive_rd_thresh != 0 {
            ops.winner_ctx_op(WinnerCtxOp::UpdateRdThreshFact(
                cfg.sf_adaptive_rd_thresh,
                bsize,
                THR_GLOBALMV as THR_MODES,
                THR_INTER_MODE_START as THR_MODES,
                THR_INTER_MODE_END as THR_MODES,
            ));
        }
        ops.winner_ctx_op(WinnerCtxOp::StoreCodingContext(0));
    }
}

// ---- Narrow, SAFETY-documented boundary adapter for `mod core` ----

struct RawRdoptOps {
    cpi: *const AV1_COMP,
    cpi_mut: *mut AV1_COMP,
    tile_data: *mut TileDataEnc,
    x: *mut MACROBLOCK,
    ctx: *mut PICK_MODE_CONTEXT,
}

impl RawRdoptOps {
    #[inline(always)]
    fn new_const(
        cpi: *const AV1_COMP,
        tile_data: *mut TileDataEnc,
        x: *mut MACROBLOCK,
        ctx: *mut PICK_MODE_CONTEXT,
    ) -> Self {
        Self {
            cpi,
            cpi_mut: ptr::null_mut(),
            tile_data,
            x,
            ctx,
        }
    }

    #[inline(always)]
    fn new_mut(
        cpi: *mut AV1_COMP,
        tile_data: *mut TileDataEnc,
        x: *mut MACROBLOCK,
        ctx: *mut PICK_MODE_CONTEXT,
    ) -> Self {
        Self {
            cpi: cpi as *const AV1_COMP,
            cpi_mut: cpi,
            tile_data,
            x,
            ctx,
        }
    }

    #[inline(always)]
    fn bind_args(
        args: &mut HandleInterModeArgs,
        search_state: &mut InterModeSearchState,
        interintra_modes: &mut [INTERINTRA_MODE; 8],
    ) {
        args.single_newmv = search_state.single_newmv.as_mut_ptr();
        args.single_newmv_rate = search_state.single_newmv_rate.as_mut_ptr();
        args.single_newmv_valid = search_state.single_newmv_valid.as_mut_ptr();
        args.modelled_rd = search_state.modelled_rd.as_mut_ptr();
        args.simple_rd = search_state.simple_rd.as_mut_ptr();
        args.inter_intra_mode = interintra_modes.as_mut_ptr();
    }
}

impl core::RdoptOps for RawRdoptOps {
    #[inline(always)]
    fn frame_config(&self, bsize: BLOCK_SIZE) -> core::FrameConfig {
        // SAFETY: `self.cpi` points to a valid `AV1_COMP` whose read-only frame/speed/seq/ppi
        // metadata is immutable during tile RD search; all fields are copied via raw projections
        // without creating whole-struct `&AV1_COMP` / `&AV1_COMMON` / `&AV1_PRIMARY` borrows.
        unsafe {
            let cpi = self.cpi;
            let cm = &raw const (*cpi).common;
            let seq = (*cm).seq_params;
            let ppi = (*cpi).ppi;
            let sf = &raw const (*cpi).sf;
            let inter_sf = &raw const (*sf).inter_sf;
            let mv_sf = &raw const (*sf).mv_sf;
            let rt_sf = &raw const (*sf).rt_sf;
            let oxcf = &raw const (*cpi).oxcf;
            let update_type =
                get_frame_update_type(&raw mut (*ppi).gf_group, (*cpi).gf_frame_index as i32);
            let prune_obmc = (*ppi).frame_probs.obmc_probs[update_type as usize][bsize as usize]
                < (*inter_sf).prune_obmc_prob_thresh;
            let cur_frame = (*cm).cur_frame;
            let ref_display_order_hint = if !cur_frame.is_null() {
                (*cur_frame).ref_display_order_hint
            } else {
                [0; 7]
            };
            let mut global_motion_wmtype = [0 as TransformationType; 8];
            for i in 0..8 {
                global_motion_wmtype[i] = (*cm).global_motion[i].wmtype;
            }
            let tpl_stats_ready =
                av1_tpl_stats_ready(&raw const (*ppi).tpl_data, (*cpi).gf_frame_index as i32) != 0;
            core::FrameConfig {
                num_planes: av1_num_planes(cm),
                cm_width: (*cm).width,
                cm_height: (*cm).height,
                show_frame: (*cm).show_frame,
                frame_is_intra_only: frame_is_intra_only(cm) != 0,
                frame_is_kf_gf_arf: frame_is_kf_gf_arf(cpi) != 0,
                reference_mode: (*cm).current_frame.reference_mode,
                interp_filter: (*cm).features.interp_filter,
                switchable_motion_mode: (*cm).features.switchable_motion_mode,
                allow_warped_motion: (*cm).features.allow_warped_motion,
                allow_high_precision_mv: (*cm).features.allow_high_precision_mv,
                cur_frame_force_integer_mv: (*cm).features.cur_frame_force_integer_mv,
                allow_screen_content_tools: (*cm).features.allow_screen_content_tools,
                enable_interintra_compound: (*seq).enable_interintra_compound != 0,
                enable_masked_compound: (*seq).enable_masked_compound != 0,
                enable_dual_filter: (*seq).enable_dual_filter != 0,
                mib_size: (*seq).mib_size,
                mib_size_log2: (*seq).mib_size_log2,
                skip_mode_flag: (*cm).current_frame.skip_mode_info.skip_mode_flag,
                skip_mode_ref_idx_0: (*cm).current_frame.skip_mode_info.ref_frame_idx_0,
                skip_mode_ref_idx_1: (*cm).current_frame.skip_mode_info.ref_frame_idx_1,
                speed: (*cpi).speed,
                encoding_mode: (*oxcf).mode,
                tuning: (*oxcf).tune_cfg.tuning,
                sharpness: (*oxcf).algo_cfg.sharpness,
                arnr_max_frames: (*oxcf).algo_cfg.arnr_max_frames,
                enable_obmc: (*oxcf).motion_mode_cfg.enable_obmc,
                enable_reduced_reference_set: (*oxcf).ref_frm_cfg.enable_reduced_reference_set,
                enable_onesided_comp: (*oxcf).ref_frm_cfg.enable_onesided_comp,
                enable_global_motion: (*oxcf).tool_cfg.enable_global_motion,
                enable_palette: (*oxcf).tool_cfg.enable_palette,
                enable_tpl_model: (*oxcf).algo_cfg.enable_tpl_model,
                enable_intrabc: (*oxcf).kf_cfg.enable_intrabc,
                enable_smooth_intra: (*oxcf).intra_mode_cfg.enable_smooth_intra,
                enable_paeth_intra: (*oxcf).intra_mode_cfg.enable_paeth_intra,
                enable_angle_delta: (*oxcf).intra_mode_cfg.enable_angle_delta,
                allow_intrabc: av1_allow_intrabc(cm) != 0,
                motion_vector_unit_test: (*oxcf).unit_test_cfg.motion_vector_unit_test,
                ref_frame_flags: (*cpi).ref_frame_flags,
                all_one_sided_refs: (*cpi).all_one_sided_refs,
                prune_ref_frame_mask: (*cpi).prune_ref_frame_mask,
                keep_single_ref_frame_mask: (*cpi).keep_single_ref_frame_mask,
                is_src_frame_alt_ref: (*cpi).rc.is_src_frame_alt_ref,
                frames_since_golden: (*cpi).rc.frames_since_golden,
                gf_group_size: (*ppi).gf_group.size,
                update_type,
                prune_obmc,
                mv_step_param: (*cpi).mv_search_params.mv_step_param,
                ref_frame_dist_info: (*cpi).ref_frame_dist_info,
                selective_ref_cfg: core::SelectiveRefFrameCfg {
                    selective_ref_frame: (*inter_sf).selective_ref_frame,
                    prune_comp_ref_frames: (*inter_sf).prune_comp_ref_frames,
                    nearest_past_ref: (*cpi).ref_frame_dist_info.nearest_past_ref,
                    nearest_future_ref: (*cpi).ref_frame_dist_info.nearest_future_ref,
                    keep_comp_ref_frame_mask: (*cpi).keep_comp_ref_frame_mask,
                },
                ref_display_order_hint,
                global_motion_wmtype,
                mi_rows: (*cm).mi_params.mi_rows,
                mi_cols: (*cm).mi_params.mi_cols,
                sf_inter_mode_rd_model_estimation: (*inter_sf).inter_mode_rd_model_estimation,
                sf_txfm_rd_gate_level: (*inter_sf).txfm_rd_gate_level,
                sf_extra_prune_warped: (*inter_sf).extra_prune_warped,
                sf_bias_warp_mode_rd_scale_pct: (*inter_sf).bias_warp_mode_rd_scale_pct,
                sf_bias_obmc_mode_rd_scale_pct: (*inter_sf).bias_obmc_mode_rd_scale_pct,
                sf_reduce_inter_modes: (*inter_sf).reduce_inter_modes,
                sf_prune_mode_search_simple_translation: (*inter_sf)
                    .prune_mode_search_simple_translation,
                sf_prune_inter_modes_based_on_tpl: (*inter_sf).prune_inter_modes_based_on_tpl,
                sf_skip_repeated_ref_mv: (*inter_sf).skip_repeated_ref_mv,
                sf_prune_ref_mv_idx_search: (*inter_sf).prune_ref_mv_idx_search,
                sf_model_based_post_interp_filter_breakout: (*inter_sf)
                    .model_based_post_interp_filter_breakout,
                sf_disable_onesided_comp: (*inter_sf).disable_onesided_comp,
                sf_alt_ref_search_fp: (*inter_sf).alt_ref_search_fp,
                sf_prune_single_ref: (*inter_sf).prune_single_ref,
                sf_prune_nearmv_using_neighbors: (*inter_sf).prune_nearmv_using_neighbors,
                sf_prune_comp_search_by_single_result: (*inter_sf)
                    .prune_comp_search_by_single_result,
                sf_prune_compound_using_single_ref: (*inter_sf).prune_compound_using_single_ref,
                sf_skip_ext_comp_nearmv_mode: (*inter_sf).skip_ext_comp_nearmv_mode,
                sf_prune_ext_comp_using_neighbors: (*inter_sf).prune_ext_comp_using_neighbors,
                sf_prune_comp_using_best_single_mode_ref: (*inter_sf)
                    .prune_comp_using_best_single_mode_ref,
                sf_prune_nearest_near_mv_using_refmv_weight: (*inter_sf)
                    .prune_nearest_near_mv_using_refmv_weight,
                sf_limit_inter_mode_cands: (*inter_sf).limit_inter_mode_cands,
                sf_limit_txfm_eval_per_mode: (*inter_sf).limit_txfm_eval_per_mode,
                sf_inter_mode_txfm_breakout: (*inter_sf).inter_mode_txfm_breakout,
                sf_skip_arf_compound: (*inter_sf).skip_arf_compound,
                sf_prune_ref_frame_for_rect_partitions: (*inter_sf)
                    .prune_ref_frame_for_rect_partitions,
                sf_prune_inter_modes_if_skippable: (*inter_sf).prune_inter_modes_if_skippable,
                sf_skip_cmp_using_top_cmp_avg_est_rd_lvl: (*inter_sf)
                    .skip_cmp_using_top_cmp_avg_est_rd_lvl,
                sf_adaptive_rd_thresh: (*inter_sf).adaptive_rd_thresh,
                sf_reduce_search_range: (*mv_sf).reduce_search_range,
                sf_warp_search_method: (*mv_sf).warp_search_method,
                sf_warp_search_iters: (*mv_sf).warp_search_iters,
                sf_use_intrabc: (*mv_sf).use_intrabc,
                sf_intrabc_search_level: (*mv_sf).intrabc_search_level,
                sf_hash_max_8x8_intrabc_blocks: (*mv_sf).hash_max_8x8_intrabc_blocks,
                sf_prune_zero_mv_with_sse: (*sf).gm_sf.prune_zero_mv_with_sse,
                sf_motion_mode_for_winner_cand: (*sf).winner_mode_sf.motion_mode_for_winner_cand,
                sf_multi_winner_mode_type: (*sf).winner_mode_sf.multi_winner_mode_type,
                sf_winner_mode_ifs: (*sf).winner_mode_sf.winner_mode_ifs,
                sf_skip_interp_filter_search: (*sf).interp_sf.skip_interp_filter_search,
                sf_max_intra_bsize: (*sf).part_sf.max_intra_bsize,
                sf_intra_y_mode_mask: (*sf).intra_sf.intra_y_mode_mask,
                sf_skip_intra_in_interframe: (*sf).intra_sf.skip_intra_in_interframe,
                sf_prune_luma_odd_delta_angles_in_intra: (*sf)
                    .intra_sf
                    .prune_luma_odd_delta_angles_in_intra,
                sf_disable_smooth_intra: (*sf).intra_sf.disable_smooth_intra,
                sf_weighted_chroma_distortion: (*sf).hl_sf.weighted_chroma_distortion,
                sf_prune_inter_tx_split_rd_eval_lvl: (*sf).tx_sf.prune_inter_tx_split_rd_eval_lvl,
                sf_use_nonrd_pick_mode: (*rt_sf).use_nonrd_pick_mode,
                sf_rt_use_intrabc: (*rt_sf).rt_use_intrabc,
                sf_use_simple_rd_model: (*rt_sf).use_simple_rd_model,
                sf_skip_newmv_mode_based_on_sse: (*rt_sf).skip_newmv_mode_based_on_sse,
                sf_use_real_time_ref_set: (*rt_sf).use_real_time_ref_set,
                sf_prune_inter_modes_wrt_gf_arf_based_on_sad: (*rt_sf)
                    .prune_inter_modes_wrt_gf_arf_based_on_sad,
                sf_mode_search_skip_flags: (*rt_sf).mode_search_skip_flags,
                sf_prune_inter_modes_with_golden_ref: (*rt_sf).prune_inter_modes_with_golden_ref,
                sf_num_inter_modes_for_tx_search: (*rt_sf).num_inter_modes_for_tx_search,
                sf_prune_intra_mode_based_on_mv_range: (*rt_sf).prune_intra_mode_based_on_mv_range,
                sf_tpl_stats_ready: tpl_stats_ready,
            }
        }
    }

    #[inline(always)]
    fn block_ctx(&self) -> core::BlockContext {
        // SAFETY: `self.x`, `self.ctx`, and `self.cpi`'s `common.seg` are valid per the entrypoint
        // contract; all block-level scalar fields are copied via raw field projections.
        unsafe {
            let x = self.x;
            let xd = &raw const (*x).e_mbd;
            let mbmi = *(*xd).mi;
            let seg = &raw const (*self.cpi).common.seg;
            let segment_id = (*mbmi).segment_id();
            let seg_ref_active =
                segfeature_active(seg, segment_id, SEG_LVL_REF_FRAME as SEG_LVL_FEATURES) != 0;
            let seg_ref_data = if seg_ref_active {
                get_segdata(
                    seg,
                    segment_id as i32,
                    SEG_LVL_REF_FRAME as SEG_LVL_FEATURES,
                )
            } else {
                0
            };
            let seg_skip_active =
                segfeature_active(seg, segment_id, SEG_LVL_SKIP as SEG_LVL_FEATURES) != 0;
            core::BlockContext {
                mi_row: (*xd).mi_row,
                mi_col: (*xd).mi_col,
                width: (*xd).width,
                height: (*xd).height,
                bd: (*xd).bd,
                is_hbd: is_cur_buf_hbd(xd) != 0,
                qindex: (*x).qindex,
                rdmult: (*x).rdmult,
                source_variance: (*x).source_variance,
                left_available: (*xd).left_available,
                up_available: (*xd).up_available,
                is_chroma_ref: (*xd).is_chroma_ref,
                lossless: (*xd).lossless,
                tile: (*xd).tile,
                segment_id,
                partition: (*mbmi).partition,
                num_4x4_blk: (*self.ctx).num_4x4_blk,
                use_mb_mode_cache: (*x).use_mb_mode_cache,
                must_find_valid_partition: (*x).must_find_valid_partition,
                seg_ref_active,
                seg_ref_data,
                seg_skip_active,
            }
        }
    }

    #[inline(always)]
    fn read_mbmi(&self) -> MB_MODE_INFO {
        // SAFETY: `self.x` is owned by the current tile thread and `e_mbd.mi[0]` points to the
        // current block's initialized `MB_MODE_INFO`.
        unsafe { **(*self.x).e_mbd.mi }
    }

    #[inline(always)]
    fn write_mbmi(&mut self, mbmi: &MB_MODE_INFO) {
        // SAFETY: `self.x` is owned exclusively by this tile thread and `e_mbd.mi[0]` is valid for
        // writes to the current block's `MB_MODE_INFO`.
        unsafe {
            ptr::write(*(*self.x).e_mbd.mi, *mbmi);
        }
    }

    #[inline(always)]
    fn tx_map_op(&mut self, op: core::TxMapOp<'_>) {
        // SAFETY: `(*self.x).e_mbd.tx_type_map` and `(*self.ctx).tx_type_map` point to at least
        // `(*self.ctx).num_4x4_blk` (and `xd.width * xd.height`) bytes owned by this tile thread;
        // `TxTypeMapScratch` only exposes the prefix initialized by `Save`.
        unsafe {
            let xd_map = (*self.x).e_mbd.tx_type_map;
            match op {
                core::TxMapOp::Save(scratch, len) => {
                    let src = if len == 0 {
                        &[]
                    } else {
                        slice::from_raw_parts(xd_map, len)
                    };
                    scratch.write_from_slice(src);
                }
                core::TxMapOp::Restore(scratch) => {
                    let (buf, len) = scratch.as_uninit_slice();
                    if len > 0 {
                        ptr::copy_nonoverlapping(buf.as_ptr().cast::<u8>(), xd_map, len);
                    }
                }
                core::TxMapOp::CopyXdToCtx => {
                    let len = (*self.ctx).num_4x4_blk as usize;
                    if len > 0 {
                        ptr::copy_nonoverlapping(xd_map, (*self.ctx).tx_type_map, len);
                    }
                }
                core::TxMapOp::CopyCtxToXd => {
                    let len = (*self.ctx).num_4x4_blk as usize;
                    if len > 0 {
                        ptr::copy_nonoverlapping((*self.ctx).tx_type_map, xd_map, len);
                    }
                }
            }
        }
    }

    #[inline(always)]
    fn with_mode_costs<R>(&self, f: impl FnOnce(&ModeCosts) -> R) -> R {
        // SAFETY: `(*self.x).mode_costs` is an initialized per-thread table of `i32` costs and is
        // borrowed transiently without calling any mutating operation during `f`.
        unsafe { f(&*(&raw const (*self.x).mode_costs)) }
    }

    #[inline(always)]
    fn with_mbmi_ext<R>(&self, f: impl FnOnce(&MB_MODE_INFO_EXT) -> R) -> R {
        // SAFETY: `(*self.x).mbmi_ext` is a per-thread initialized `MB_MODE_INFO_EXT` and is
        // borrowed transiently without calling any mutating operation during `f`.
        unsafe { f(&*(&raw const (*self.x).mbmi_ext)) }
    }

    #[inline(always)]
    fn query_i32(&self, q: core::RdoptQuery) -> i32 {
        // SAFETY: `self.cpi`, `self.x`, `self.tile_data` (when used), and `e_mbd.mi[0]` are valid
        // per the entrypoint contract; all C helpers receive valid raw pointers and no whole-frame
        // Rust references are formed across tile threads.
        unsafe {
            let cm = &raw const (*self.cpi).common;
            let xd = &raw const (*self.x).e_mbd;
            match q {
                core::RdoptQuery::ReferenceModeCtx => av1_get_reference_mode_context(xd),
                core::RdoptQuery::SkipTxfmCtx => av1_get_skip_txfm_context(xd),
                core::RdoptQuery::SkipModeCtx => av1_get_skip_mode_context(xd),
                core::RdoptQuery::IsCflAllowed => is_cfl_allowed(xd) as i32,
                core::RdoptQuery::IsInterpNeeded => av1_is_interp_needed(xd),
                core::RdoptQuery::IsNontransGlobalMotion => {
                    is_nontrans_global_motion(xd, *(*xd).mi)
                }
                core::RdoptQuery::IsAnyMaskedCompoundUsed(bsize) => {
                    is_any_masked_compound_used(bsize)
                }
                core::RdoptQuery::IsRefScaled(rf) => {
                    av1_is_scaled(get_ref_scale_factors_const(cm, rf))
                }
                core::RdoptQuery::SwitchableRate(filter, dual) => {
                    av1_get_switchable_rate(self.x, xd, filter, i32::from(dual))
                }
                core::RdoptQuery::TxSizeCost(bsize, tx_size) => {
                    tx_size_cost(self.x, bsize, tx_size)
                }
                core::RdoptQuery::IntraModeInfoCostUv(bsize, uv_cost) => {
                    intra_mode_info_cost_uv(self.cpi, self.x, *(*xd).mi, bsize, uv_cost)
                }
                core::RdoptQuery::StoreCflRequiredRdo => store_cfl_required_rdo(cm, self.x) as i32,
                core::RdoptQuery::XSkipTxfm => (*self.x).txfm_search_info.skip_txfm as i32,
                core::RdoptQuery::XWinnerModeCount => (*self.x).winner_mode_count,
                core::RdoptQuery::XPredSse(rf) => (*self.x).pred_sse[rf] as i32,
                core::RdoptQuery::XTxModeSearchType => {
                    (*self.x).txfm_search_params.tx_mode_search_type as i32
                }
                core::RdoptQuery::InterModeRdModelReady(bsize) => {
                    let md = (&raw const (*self.tile_data).inter_mode_rd_models)
                        .cast::<InterModeRdModel>()
                        .add(bsize as usize);
                    i32::from((*md).ready != 0)
                }
                core::RdoptQuery::PickedRefFramesMask(bsize, mib_size) => {
                    let picked = &*(&raw const (*self.x).picked_ref_frames_mask);
                    core::fetch_picked_ref_frames_mask(
                        picked,
                        (*xd).mi_row,
                        (*xd).mi_col,
                        bsize,
                        mib_size,
                    )
                }
                core::RdoptQuery::BlockTempVar(bsize) => {
                    let sf = &raw const (*self.cpi).sf;
                    if (*sf).part_sf.partition_search_type as i32 != VAR_BASED_PARTITION as i32
                        || (*sf).rt_sf.short_circuit_low_temp_var == 0
                        || (*sf).rt_sf.prune_inter_modes_using_temp_var == 0
                    {
                        0
                    } else {
                        let var_low = (*self.x).part_search_info.variance_low.as_ptr();
                        if (*(*cm).seq_params).sb_size as i32 == BLOCK_64X64 as i32 {
                            av1_get_force_skip_low_temp_var_small_sb(
                                var_low,
                                (*xd).mi_row,
                                (*xd).mi_col,
                                bsize,
                            )
                        } else {
                            av1_get_force_skip_low_temp_var(
                                var_low,
                                (*xd).mi_row,
                                (*xd).mi_col,
                                bsize,
                            )
                        }
                    }
                }
            }
        }
    }

    #[inline(always)]
    fn mbmi_rate_query(&self, q: core::MbmiRateQuery<'_>) -> f64 {
        // SAFETY: `self.cpi` and `self.x` are valid per the entrypoint contract, and `mbmi` is a
        // valid local `MB_MODE_INFO`.
        unsafe {
            match q {
                core::MbmiRateQuery::GlobalMvModeBias(mbmi) => {
                    get_global_mv_mode_bias(self.cpi, mbmi as *const MB_MODE_INFO) as f64
                }
                core::MbmiRateQuery::IncreaseMotionModeRate(mbmi, rate) => {
                    increase_motion_mode_rate(self.cpi, mbmi as *const MB_MODE_INFO, rate) as f64
                }
                core::MbmiRateQuery::IsWinnerModeProcessingEnabled(mbmi, skip_txfm) => {
                    let mut m = *mbmi;
                    is_winner_mode_processing_enabled(self.cpi, self.x, &raw mut m, skip_txfm)
                        as f64
                }
            }
        }
    }

    #[inline(always)]
    fn read_x_pred_info(
        &self,
    ) -> (
        core::SelectiveRefFrameBlock,
        Option<MB_MODE_INFO>,
        Option<MB_MODE_INFO>,
        Option<MB_MODE_INFO>,
    ) {
        // SAFETY: `self.x` is owned by this tile thread; `mb_mode_cache`, `left_mbmi`, and
        // `above_mbmi` are valid initialized `MB_MODE_INFO` pointers when non-null / available.
        unsafe {
            let x = self.x;
            let xd = &raw const (*x).e_mbd;
            let sel = core::SelectiveRefFrameBlock {
                tpl_keep_ref_frame: (*x).tpl_keep_ref_frame,
                pred_mv_sad: (*x).pred_mv_sad,
                best_pred_mv_sad: (*x).best_pred_mv_sad,
            };
            let cache = if (*x).mb_mode_cache.is_null() {
                None
            } else {
                Some(*(*x).mb_mode_cache)
            };
            let left = if (*xd).left_available && !(*xd).left_mbmi.is_null() {
                Some(*(*xd).left_mbmi)
            } else {
                None
            };
            let above = if (*xd).up_available && !(*xd).above_mbmi.is_null() {
                Some(*(*xd).above_mbmi)
            } else {
                None
            };
            (sel, cache, left, above)
        }
    }

    #[inline(always)]
    fn read_xd_bufs(&self) -> (BUFFER_SET, *mut u8) {
        // SAFETY: `self.x` is valid and `e_mbd.plane[0..3].dst` and `tmp_pred_bufs[0]` are valid
        // buffer descriptors for the current macroblock.
        unsafe {
            let xd = &raw const (*self.x).e_mbd;
            let p = (*xd).plane.as_ptr();
            let orig_dst = BUFFER_SET {
                plane: [(*p).dst.buf, (*p.add(1)).dst.buf, (*p.add(2)).dst.buf],
                stride: [
                    (*p).dst.stride,
                    (*p.add(1)).dst.stride,
                    (*p.add(2)).dst.stride,
                ],
            };
            let tmp_buf = get_buf_by_bd(xd, (*self.x).tmp_pred_bufs[0]);
            (orig_dst, tmp_buf)
        }
    }

    #[inline(always)]
    fn read_search_state_threshes(
        &self,
        segment_id: u8,
        bsize: BLOCK_SIZE,
    ) -> ([i32; 169], [i32; 169]) {
        // SAFETY: `segment_id < MAX_SEGMENTS` and `bsize < BLOCK_SIZES_ALL`; both threshold tables
        // are initialized and read via raw field projections without forming `&AV1_COMP`.
        unsafe {
            let rd_threshes = (*self.cpi).rd.threshes[segment_id as usize][bsize as usize];
            let thresh_freq_fact = (*self.x).thresh_freq_fact[bsize as usize];
            (rd_threshes, thresh_freq_fact)
        }
    }

    #[inline(always)]
    fn update_x_state(&mut self, op: core::XStateUpdate) {
        // SAFETY: `self.x` and `self.ctx` are owned exclusively by this tile thread for the
        // duration of the mode search call.
        unsafe {
            let x = self.x;
            match op {
                core::XStateUpdate::SetSkipTxfm(v) => (*x).txfm_search_info.skip_txfm = v,
                core::XStateUpdate::OrSkipTxfm(v) => (*x).txfm_search_info.skip_txfm |= v,
                core::XStateUpdate::SetCompoundIdx(v) => (*x).compound_idx = v,
                core::XStateUpdate::SetWinnerModeCount(v) => (*x).winner_mode_count = v,
                core::XStateUpdate::SetCompRdStatsIdx(v) => (*x).comp_rd_stats_idx = v,
                core::XStateUpdate::SetInterModesNum(v) => {
                    (*(*x).inter_modes_info).num = v;
                }
                core::XStateUpdate::ResetPredSseAndWarp => {
                    (*x).pred_sse.fill(i32::MAX as u32);
                    for i in 0..REF_FRAMES as usize {
                        (*x).warp_sample_info[i].num = -1;
                    }
                }
                core::XStateUpdate::ResetSegSkipPredArrays => {
                    (*x).pred_sse.fill(i32::MAX as u32);
                    for i in LAST_FRAME as usize..REF_FRAMES as usize {
                        (*x).pred_mv_sad[i] = i32::MAX;
                    }
                }
                core::XStateUpdate::InitBestPredMvSad => {
                    (*x).best_pred_mv_sad = [i32::MAX; 2];
                }
                core::XStateUpdate::InitRefMvEntry(rf) => {
                    if rf < REF_FRAMES as usize {
                        (*x).pred_mv_sad[rf] = i32::MAX;
                    }
                    (*x).mbmi_ext.mode_context[rf] = 0;
                    (*x).mbmi_ext.ref_mv_count[rf] = u8::MAX;
                }
                core::XStateUpdate::UpdateBestPredMvSad { dir, val } => {
                    (*x).best_pred_mv_sad[dir] = val;
                }
                core::XStateUpdate::InitCompAvgEstRd(lvl) => {
                    if lvl != 0 {
                        (*x).top_comp_avg_est_rd.fill(i64::MAX);
                    }
                }
                core::XStateUpdate::InitTopTxNoSplitRd(lvl) => {
                    if lvl != 0 {
                        for row in &mut (*x).top_inter_tx_no_split_rd {
                            row.fill(i64::MAX);
                        }
                    }
                }
                core::XStateUpdate::SetCtxSkipTxfm(v) => (*self.ctx).rd_stats.skip_txfm = v,
            }
        }
    }

    #[inline(always)]
    fn ref_frame_cost_ctxs(&self) -> core::RefFrameCostCtxs {
        // SAFETY: `self.x` and its embedded `MACROBLOCKD` neighbor pointers are valid for calling
        // the `pred_common` context query helpers.
        unsafe {
            let xd = &raw const (*self.x).e_mbd;
            let ref_mode = (*self.cpi).common.current_frame.reference_mode;
            let mut ctxs = core::RefFrameCostCtxs {
                intra_inter_ctx: av1_get_intra_inter_context(xd) as usize,
                single_p: [
                    av1_get_pred_context_single_ref_p1(xd) as usize,
                    av1_get_pred_context_single_ref_p2(xd) as usize,
                    av1_get_pred_context_single_ref_p3(xd) as usize,
                    av1_get_pred_context_single_ref_p4(xd) as usize,
                    av1_get_pred_context_single_ref_p5(xd) as usize,
                    av1_get_pred_context_single_ref_p6(xd) as usize,
                ],
                ..Default::default()
            };
            if ref_mode as i32 != SINGLE_REFERENCE as i32 {
                ctxs.bwdref_comp_p = av1_get_pred_context_comp_bwdref_p(xd) as usize;
                ctxs.bwdref_comp_p1 = av1_get_pred_context_comp_bwdref_p1(xd) as usize;
                ctxs.ref_comp_p = av1_get_pred_context_comp_ref_p(xd) as usize;
                ctxs.ref_comp_p1 = av1_get_pred_context_comp_ref_p1(xd) as usize;
                ctxs.ref_comp_p2 = av1_get_pred_context_comp_ref_p2(xd) as usize;
                ctxs.comp_ref_type_ctx = av1_get_comp_reference_type_context(xd) as usize;
                ctxs.uni_comp_p = av1_get_pred_context_uni_comp_ref_p(xd) as usize;
                ctxs.uni_comp_p1 = av1_get_pred_context_uni_comp_ref_p1(xd) as usize;
                ctxs.uni_comp_p2 = av1_get_pred_context_uni_comp_ref_p2(xd) as usize;
            }
            ctxs
        }
    }

    #[inline(always)]
    fn mv_op(&self, op: core::MvOp<'_>) -> core::MvOpResult {
        // SAFETY: `self.x`, `(*self.x).mv_costs`, and `(*self.x).mbmi_ext` are valid for the
        // duration of the mode search call.
        unsafe {
            let x = self.x;
            match op {
                core::MvOp::GetRefMv(ref_idx) => core::MvOpResult::Mv(av1_get_ref_mv(x, ref_idx)),
                core::MvOp::GetRefMvFromStack(ref_idx, ref_frame, idx) => {
                    core::MvOpResult::Mv(av1_get_ref_mv_from_stack(
                        ref_idx,
                        ref_frame.as_ptr(),
                        idx,
                        &raw const (*x).mbmi_ext,
                    ))
                }
                core::MvOp::IsFullMvInRangeFromMv(mv) => {
                    let full_mv = get_fullmv_from_mv(&mv);
                    core::MvOpResult::Bool(
                        av1_is_fullmv_in_range(&raw const (*x).mv_limits, full_mv) != 0,
                    )
                }
                core::MvOp::ClampAndCheck(in_mv, allow_hp, force_int) => {
                    let xd = &raw const (*x).e_mbd;
                    let mut out_mv = in_mv;
                    lower_mv_precision(
                        &raw mut out_mv.as_mv,
                        i32::from(allow_hp),
                        i32::from(force_int),
                    );
                    let mv_limits = SubpelMvLimits {
                        col_min: (*xd).mb_to_left_edge - LEFT_TOP_MARGIN,
                        col_max: (*xd).mb_to_right_edge + RIGHT_BOTTOM_MARGIN,
                        row_min: (*xd).mb_to_top_edge - LEFT_TOP_MARGIN,
                        row_max: (*xd).mb_to_bottom_edge + RIGHT_BOTTOM_MARGIN,
                    };
                    clamp_mv(&raw mut out_mv.as_mv, &mv_limits);
                    let in_range = av1_is_fullmv_in_range(
                        &raw const (*x).mv_limits,
                        get_fullmv_from_mv(&out_mv.as_mv),
                    ) != 0;
                    core::MvOpResult::Clamped(out_mv, in_range)
                }
                core::MvOp::ClampInRange(mv, ref_idx) => {
                    let ref_mv = av1_get_ref_mv(x, ref_idx);
                    let mut mv_limits = SubpelMvLimits {
                        col_min: 0,
                        col_max: 0,
                        row_min: 0,
                        row_max: 0,
                    };
                    av1_set_subpel_mv_search_range(
                        &raw mut mv_limits,
                        &raw const (*x).mv_limits,
                        &ref_mv.as_mv,
                    );
                    clamp_mv(&raw mut mv.as_mv, &mv_limits);
                    core::MvOpResult::Unit
                }
                core::MvOp::MvBitCost(mv, ref_mv) => {
                    let mv_costs = (*x).mv_costs;
                    let cost = av1_mv_bit_cost(
                        &mv,
                        &ref_mv,
                        (*mv_costs).nmv_joint_cost.as_ptr(),
                        (*mv_costs).mv_cost_stack as *const *mut i32,
                        MV_COST_WEIGHT,
                    );
                    core::MvOpResult::Cost(cost)
                }
            }
        }
    }

    #[inline(always)]
    fn pred_op(&mut self, op: core::PredOp<'_>) {
        // SAFETY: `self.cpi` and `self.x` are valid per the entrypoint contract; OBMC neighbor
        // prediction buffers use `wrapping_offset` only on `CONVERT_TO_BYTEPTR`-halved pointers
        // and write only within the per-thread `OBMCBuffer`.
        unsafe {
            let cm = &raw const (*self.cpi).common;
            let xd = &raw mut (*self.x).e_mbd;
            match op {
                core::PredOp::SetDefaultInterpFilters(mbmi, filter) => {
                    set_default_interp_filters(mbmi as *mut MB_MODE_INFO, filter);
                }
                core::PredOp::SetRefPtrsAndPre(rf0, rf1, yv12_mb, num_planes) => {
                    set_ref_ptrs(cm, xd, rf0, rf1);
                    let is_comp = rf1 as i32 > INTRA_FRAME as i32;
                    for i in 0..num_planes as usize {
                        (*xd).plane[i].pre[0] = yv12_mb[rf0 as usize][i];
                        if is_comp {
                            (*xd).plane[i].pre[1] = yv12_mb[rf1 as usize][i];
                        }
                    }
                }
                core::PredOp::RestoreDstBuf(orig_dst, num_planes) => {
                    restore_dst_buf(xd, orig_dst, num_planes);
                }
                core::PredOp::EncBuildInterPredictor(
                    mi_row,
                    mi_col,
                    orig_dst,
                    bsize,
                    plane_from,
                    plane_to,
                ) => {
                    let orig_ptr = orig_dst.map_or(ptr::null(), |d| d as *const BUFFER_SET);
                    av1_enc_build_inter_predictor(
                        cm, xd, mi_row, mi_col, orig_ptr, bsize, plane_from, plane_to,
                    );
                }
                core::PredOp::BuildObmcInterPrediction(args) => {
                    av1_build_obmc_inter_prediction(
                        cm,
                        xd,
                        args.above_pred_buf.as_mut_ptr(),
                        args.above_pred_stride.as_mut_ptr(),
                        args.left_pred_buf.as_mut_ptr(),
                        args.left_pred_stride.as_mut_ptr(),
                    );
                }
                core::PredOp::BuildObmcInterPredictorsSb => {
                    av1_build_obmc_inter_predictors_sb(cm, xd);
                }
                core::PredOp::SetupObmcNeighborPreds(
                    bsize,
                    mi_row,
                    mi_col,
                    args,
                    enable_obmc,
                    prune_obmc,
                ) => {
                    let obmc_buffer = &raw const (*self.x).obmc_buffer;
                    let is_hbd = is_cur_buf_hbd(xd) != 0;
                    if is_hbd {
                        let len = ::core::mem::size_of::<u16>() as isize;
                        let half_sq = (MAX_SB_SQUARE >> 1) as isize * len;
                        let full_sq = MAX_SB_SQUARE as isize * len;
                        args.above_pred_buf[0] =
                            (((*obmc_buffer).above_pred as usize) >> 1) as *mut u8;
                        args.above_pred_buf[1] =
                            (((*obmc_buffer).above_pred.offset(half_sq) as usize) >> 1) as *mut u8;
                        args.above_pred_buf[2] =
                            (((*obmc_buffer).above_pred.offset(full_sq) as usize) >> 1) as *mut u8;
                        args.left_pred_buf[0] =
                            (((*obmc_buffer).left_pred as usize) >> 1) as *mut u8;
                        args.left_pred_buf[1] =
                            (((*obmc_buffer).left_pred.offset(half_sq) as usize) >> 1) as *mut u8;
                        args.left_pred_buf[2] =
                            (((*obmc_buffer).left_pred.offset(full_sq) as usize) >> 1) as *mut u8;
                    } else {
                        args.above_pred_buf[0] = (*obmc_buffer).above_pred;
                        args.above_pred_buf[1] = (*obmc_buffer)
                            .above_pred
                            .offset((MAX_SB_SQUARE >> 1) as isize);
                        args.above_pred_buf[2] =
                            (*obmc_buffer).above_pred.offset(MAX_SB_SQUARE as isize);
                        args.left_pred_buf[0] = (*obmc_buffer).left_pred;
                        args.left_pred_buf[1] = (*obmc_buffer)
                            .left_pred
                            .offset((MAX_SB_SQUARE >> 1) as isize);
                        args.left_pred_buf[2] =
                            (*obmc_buffer).left_pred.offset(MAX_SB_SQUARE as isize);
                    }
                    av1_count_overlappable_neighbors(cm, xd);
                    if enable_obmc
                        && !prune_obmc
                        && check_num_overlappable_neighbors(*(*xd).mi) != 0
                        && crate::av1::common::blockd::is_motion_variation_allowed_bsize(bsize) != 0
                    {
                        let mut dst_width1 = [MAX_SB_SIZE; 3];
                        let mut dst_width2 = [MAX_SB_SIZE >> 1; 3];
                        let mut dst_height1 = [MAX_SB_SIZE >> 1; 3];
                        let mut dst_height2 = [MAX_SB_SIZE; 3];
                        av1_build_prediction_by_above_preds(
                            cm,
                            xd,
                            args.above_pred_buf.as_mut_ptr(),
                            dst_width1.as_mut_ptr(),
                            dst_height1.as_mut_ptr(),
                            args.above_pred_stride.as_mut_ptr(),
                        );
                        av1_build_prediction_by_left_preds(
                            cm,
                            xd,
                            args.left_pred_buf.as_mut_ptr(),
                            dst_width2.as_mut_ptr(),
                            dst_height2.as_mut_ptr(),
                            args.left_pred_stride.as_mut_ptr(),
                        );
                        let num_planes = av1_num_planes(cm);
                        av1_setup_dst_planes(
                            (*xd).plane.as_mut_ptr(),
                            bsize,
                            &raw mut (*(*cm).cur_frame).buf,
                            mi_row,
                            mi_col,
                            0,
                            num_planes,
                        );
                        calc_target_weighted_pred(
                            cm,
                            self.x,
                            xd,
                            args.above_pred_buf[0],
                            args.above_pred_stride[0],
                            args.left_pred_buf[0],
                            args.left_pred_stride[0],
                        );
                    }
                }
                core::PredOp::CollectNeighborsRefCounts => {
                    av1_collect_neighbors_ref_counts(xd);
                }
                core::PredOp::SetTxfmCtxs(tx_size, is_skip_inter) => {
                    set_txfm_ctxs(
                        tx_size,
                        (*xd).width as i32,
                        (*xd).height as i32,
                        i32::from(is_skip_inter),
                        xd,
                    );
                }
            }
        }
    }

    #[inline(always)]
    fn warp_op(&mut self, op: core::WarpOp<'_>) -> core::WarpOpResult {
        // SAFETY: `self.cpi`, `self.x`, `(*self.x).warp_sample_info`, and `(*self.x).e_mbd.mi[0]`
        // are valid per the entrypoint contract; sample buffers hold up to 16 `i32` entries.
        unsafe {
            let cm = &raw const (*self.cpi).common;
            let xd = &raw mut (*self.x).e_mbd;
            match op {
                core::WarpOp::MotionModeAllowed(allow_warped) => {
                    core::WarpOpResult::MotionMode(motion_mode_allowed(
                        (*xd).global_motion,
                        xd,
                        *(*xd).mi,
                        i32::from(allow_warped),
                    ))
                }
                core::WarpOp::FindSamples(rf0) => {
                    let info = &raw mut (*self.x).warp_sample_info[rf0];
                    if (*info).num < 0 {
                        (*info).num = av1_findSamples(
                            cm,
                            xd,
                            (*info).pts.as_mut_ptr(),
                            (*info).pts_inref.as_mut_ptr(),
                        ) as i32;
                    }
                    core::WarpOpResult::Samples((*info).num)
                }
                core::WarpOp::SelectAndProject(rf0, total_samples, bsize, mi_row, mi_col, mbmi) => {
                    let info = &raw const (*self.x).warp_sample_info[rf0];
                    let mut pts = [::core::mem::MaybeUninit::<i32>::uninit(); 16];
                    let mut pts_inref = [::core::mem::MaybeUninit::<i32>::uninit(); 16];
                    let n = (total_samples * 2) as usize;
                    ptr::copy_nonoverlapping(
                        (&raw const (*info).pts).cast::<i32>(),
                        pts.as_mut_ptr().cast::<i32>(),
                        n,
                    );
                    ptr::copy_nonoverlapping(
                        (&raw const (*info).pts_inref).cast::<i32>(),
                        pts_inref.as_mut_ptr().cast::<i32>(),
                        n,
                    );
                    if mbmi.num_proj_ref as i32 > 1 {
                        mbmi.num_proj_ref = av1_selectSamples(
                            &raw mut mbmi.mv[0].as_mv,
                            pts.as_mut_ptr().cast::<i32>(),
                            pts_inref.as_mut_ptr().cast::<i32>(),
                            mbmi.num_proj_ref as i32,
                            bsize,
                        );
                    }
                    let ok = av1_find_projection(
                        mbmi.num_proj_ref as i32,
                        pts.as_mut_ptr().cast::<i32>(),
                        pts_inref.as_mut_ptr().cast::<i32>(),
                        bsize,
                        mbmi.mv[0].as_mv.row as i32,
                        mbmi.mv[0].as_mv.col as i32,
                        &raw mut mbmi.wm_params,
                        mi_row,
                        mi_col,
                    ) == 0;
                    core::WarpOpResult::Projected(ok)
                }
                core::WarpOp::RefineWarpedMv(
                    rf0,
                    total_samples,
                    bsize,
                    ref_mv,
                    search_method,
                    search_iters,
                ) => {
                    let info = &raw mut (*self.x).warp_sample_info[rf0];
                    let mut ms_params: SUBPEL_MOTION_SEARCH_PARAMS = ::core::mem::zeroed();
                    av1_make_default_subpel_ms_params(
                        &raw mut ms_params,
                        self.cpi,
                        self.x,
                        bsize,
                        &ref_mv,
                        ptr::null(),
                    );
                    av1_refine_warped_mv(
                        xd,
                        cm,
                        &raw mut ms_params,
                        bsize,
                        (*info).pts.as_mut_ptr(),
                        (*info).pts_inref.as_mut_ptr(),
                        total_samples,
                        search_method,
                        search_iters,
                    );
                    core::WarpOpResult::Unit
                }
                core::WarpOp::SegSkipGmAndWarp(bsize, mi_row, mi_col, rf0, allow_hp, force_int) => {
                    let mbmi = *(*xd).mi;
                    (*mbmi).mv[0].as_int = gm_get_motion_vector(
                        (&raw const (*cm).global_motion)
                            .cast::<WarpedMotionParams>()
                            .add(rf0 as usize),
                        i32::from(allow_hp),
                        bsize,
                        mi_col,
                        mi_row,
                        i32::from(force_int),
                    )
                    .as_int;
                    av1_count_overlappable_neighbors(cm, xd);
                    if crate::av1::common::blockd::is_motion_variation_allowed_bsize(bsize) != 0
                        && (*mbmi).ref_frame[1] as i32 <= INTRA_FRAME as i32
                    {
                        let mut pts = [0i32; 16];
                        let mut pts_inref = [0i32; 16];
                        (*mbmi).num_proj_ref =
                            av1_findSamples(cm, xd, pts.as_mut_ptr(), pts_inref.as_mut_ptr());
                        if (*mbmi).num_proj_ref as i32 > 1 {
                            (*mbmi).num_proj_ref = av1_selectSamples(
                                &raw mut (*mbmi).mv[0].as_mv,
                                pts.as_mut_ptr(),
                                pts_inref.as_mut_ptr(),
                                (*mbmi).num_proj_ref as i32,
                                bsize,
                            );
                        }
                    }
                    core::WarpOpResult::Unit
                }
            }
        }
    }

    #[inline(always)]
    fn inter_modes_op(&mut self, op: core::InterModesOp<'_>) -> core::InterModesResult {
        // SAFETY: `self.tile_data` and `(*self.x).inter_modes_info` are exclusively owned by this
        // tile thread; only initialized fields of `InterModeRdModel` and initialized slots
        // `0..num` of `InterModesInfo` are read or sliced.
        unsafe {
            match op {
                core::InterModesOp::GetEstRateDist(bsize, sse) => {
                    let md = (&raw const (*self.tile_data).inter_mode_rd_models)
                        .cast::<InterModeRdModel>()
                        .add(bsize as usize);
                    if (*md).ready != 0 {
                        core::InterModesResult::Est(Some(core::est_rate_dist(
                            (*md).dist_mean,
                            (*md).a,
                            (*md).b,
                            sse,
                        )))
                    } else {
                        core::InterModesResult::Est(None)
                    }
                }
                core::InterModesOp::DataPush(bsize, sse, dist, residue_cost) => {
                    if residue_cost != 0
                        && sse != dist
                        && core::inter_mode_data_block_idx(bsize) != -1
                    {
                        let md = (&raw mut (*self.tile_data).inter_mode_rd_models)
                            .cast::<InterModeRdModel>()
                            .add(bsize as usize);
                        if (*md).num < INTER_MODE_RD_DATA_OVERALL_SIZE {
                            let ld = (sse - dist) as f64 * 1.0f64 / residue_cost as f64;
                            (*md).num += 1;
                            (*md).dist_sum += dist as f64;
                            (*md).ld_sum += ld;
                            (*md).sse_sum += sse as f64;
                            (*md).sse_sse_sum += sse as f64 * sse as f64;
                            (*md).sse_ld_sum += sse as f64 * ld;
                        }
                    }
                    core::InterModesResult::Unit
                }
                core::InterModesOp::InfoPush(
                    mode_rate,
                    sse,
                    rd,
                    rd_cost,
                    rd_cost_y,
                    rd_cost_uv,
                    mbmi,
                ) => {
                    let info = (*self.x).inter_modes_info;
                    let num = (*info).num;
                    c_assert!(
                        num < 1024,
                        c"num < MAX_INTER_MODES",
                        c"upstream/aom/av1/encoder/rdopt.c",
                        474,
                        c"inter_modes_info_push"
                    );
                    let idx = num as usize;
                    ptr::write(
                        (&raw mut (*info).mbmi_arr).cast::<MB_MODE_INFO>().add(idx),
                        *mbmi,
                    );
                    ptr::write(
                        (&raw mut (*info).mode_rate_arr).cast::<i32>().add(idx),
                        mode_rate,
                    );
                    ptr::write((&raw mut (*info).sse_arr).cast::<i64>().add(idx), sse);
                    ptr::write((&raw mut (*info).est_rd_arr).cast::<i64>().add(idx), rd);
                    ptr::write(
                        (&raw mut (*info).rd_cost_arr).cast::<RD_STATS>().add(idx),
                        *rd_cost,
                    );
                    ptr::write(
                        (&raw mut (*info).rd_cost_y_arr).cast::<RD_STATS>().add(idx),
                        *rd_cost_y,
                    );
                    ptr::write(
                        (&raw mut (*info).rd_cost_uv_arr)
                            .cast::<RD_STATS>()
                            .add(idx),
                        *rd_cost_uv,
                    );
                    (*info).num = num + 1;
                    core::InterModesResult::Unit
                }
                core::InterModesOp::SortAndCap(cap) => {
                    let info = (*self.x).inter_modes_info;
                    let num = (*info).num as usize;
                    if num > 0 {
                        let pairs_ptr = (&raw mut (*info).rd_idx_pair_arr).cast::<RdIdxPair>();
                        let est_ptr = (&raw const (*info).est_rd_arr).cast::<i64>();
                        for i in 0..num {
                            ptr::write(
                                pairs_ptr.add(i),
                                RdIdxPair {
                                    idx: i as i32,
                                    rd: *est_ptr.add(i),
                                },
                            );
                        }
                        let pairs = slice::from_raw_parts_mut(pairs_ptr, num);
                        core::sort_initialized_rd_idx_pairs(pairs);
                    }
                    let capped = (*info).num.min(cap);
                    (*info).num = capped;
                    let top_est_rd = if capped > 0 {
                        let idx0 = (*(&raw const (*info).rd_idx_pair_arr).cast::<RdIdxPair>()).idx
                            as usize;
                        *(&raw const (*info).est_rd_arr).cast::<i64>().add(idx0)
                    } else {
                        i64::MAX
                    };
                    core::InterModesResult::Sorted(capped, top_est_rd)
                }
                core::InterModesOp::ReadCand(j) => {
                    let info = (*self.x).inter_modes_info;
                    let data_idx = (*(&raw const (*info).rd_idx_pair_arr)
                        .cast::<RdIdxPair>()
                        .add(j as usize))
                    .idx as usize;
                    let mbmi = *(&raw const (*info).mbmi_arr)
                        .cast::<MB_MODE_INFO>()
                        .add(data_idx);
                    let est_rd = *(&raw const (*info).est_rd_arr).cast::<i64>().add(data_idx);
                    let mode_rate = *(&raw const (*info).mode_rate_arr)
                        .cast::<i32>()
                        .add(data_idx);
                    let sse = *(&raw const (*info).sse_arr).cast::<i64>().add(data_idx);
                    core::InterModesResult::Cand(mbmi, est_rd, mode_rate, sse)
                }
                core::InterModesOp::CheckTxfmEval(bsize, ref_skip_rd, skip_rd, gate_level) => {
                    core::InterModesResult::Bool(
                        check_txfm_eval(self.x, bsize, ref_skip_rd, skip_rd, gate_level, 0) != 0,
                    )
                }
            }
        }
    }

    #[inline(always)]
    fn winner_ctx_op(&mut self, op: core::WinnerCtxOp<'_>) -> Option<core::WinnerModeEntry> {
        // SAFETY: `self.cpi`, `self.x`, `self.ctx`, and `(*self.x).winner_mode_stats` are valid
        // per the entrypoint contract; `StoreCodingContext` / `StoreIntraPickContext` write
        // `mbmi_ext_best` via `av1_copy_mbmi_ext_to_mbmi_ext_frame`.
        unsafe {
            match op {
                core::WinnerCtxOp::StoreWinner {
                    mbmi,
                    rd_stats,
                    rd_stats_y,
                    rd_stats_uv,
                    mode_enum,
                    bsize,
                    rd,
                    multi_type,
                    txfm_done,
                } => {
                    let mut mbmi_copy = *mbmi;
                    let mut rs = rd_stats.copied();
                    let mut rsy = rd_stats_y.copied();
                    let mut rsuv = rd_stats_uv.copied();
                    store_winner_mode_stats(
                        self.cpi,
                        self.x,
                        &raw mut mbmi_copy,
                        rs.as_mut().map_or(ptr::null_mut(), |v| v as *mut RD_STATS),
                        rsy.as_mut().map_or(ptr::null_mut(), |v| v as *mut RD_STATS),
                        rsuv.as_mut()
                            .map_or(ptr::null_mut(), |v| v as *mut RD_STATS),
                        mode_enum,
                        ptr::null_mut(),
                        bsize,
                        rd,
                        multi_type,
                        txfm_done,
                    );
                    None
                }
                core::WinnerCtxOp::ZeroWinner(bsize, max_count) => {
                    zero_winner_mode_stats(bsize, max_count, (*self.x).winner_mode_stats);
                    None
                }
                core::WinnerCtxOp::GetWinner(mode_idx) => {
                    c_assert!(
                        mode_idx >= 0 && mode_idx < (*self.x).winner_mode_count,
                        c"mode_idx >= 0 && mode_idx < x->winner_mode_count",
                        c"upstream/aom/av1/encoder/rdopt.c",
                        3723,
                        c"get_winner_mode_stats"
                    );
                    let st = (*self.x).winner_mode_stats.add(mode_idx as usize);
                    Some(core::WinnerModeEntry {
                        mbmi: (*st).mbmi,
                        rd_cost: (*st).rd_cost,
                        rate_y: (*st).rate_y,
                        rate_uv: (*st).rate_uv,
                        mode_index: (*st).mode_index,
                    })
                }
                core::WinnerCtxOp::SetModeEvalParams(eval_type) => {
                    set_mode_eval_params(self.cpi, self.x, eval_type);
                    None
                }
                core::WinnerCtxOp::StoreCodingContext(skippable) => {
                    let xd = &raw mut (*self.x).e_mbd;
                    let mbmi = *(*xd).mi;
                    (*self.ctx).rd_stats.skip_txfm = (*self.x).txfm_search_info.skip_txfm;
                    (*self.ctx).skippable = skippable;
                    (*self.ctx).mic = *mbmi;
                    let rft = core::ref_frame_type((*mbmi).ref_frame) as u8;
                    av1_copy_mbmi_ext_to_mbmi_ext_frame(
                        &raw mut (*self.ctx).mbmi_ext_best,
                        &raw const (*self.x).mbmi_ext,
                        rft,
                    );
                    None
                }
                core::WinnerCtxOp::StoreIntraPickContext => {
                    let xd = &raw mut (*self.x).e_mbd;
                    let mbmi = *(*xd).mi;
                    (*self.ctx).mic = *mbmi;
                    let rft = core::ref_frame_type((*mbmi).ref_frame) as u8;
                    av1_copy_mbmi_ext_to_mbmi_ext_frame(
                        &raw mut (*self.ctx).mbmi_ext_best,
                        &raw const (*self.x).mbmi_ext,
                        rft,
                    );
                    None
                }
                core::WinnerCtxOp::UpdateRdThreshFact(
                    adaptive_rd_thresh,
                    bsize,
                    best_mode_index,
                    mode_start,
                    mode_end,
                ) => {
                    av1_update_rd_thresh_fact(
                        &raw const (*self.cpi).common,
                        (*self.x).thresh_freq_fact.as_mut_ptr(),
                        adaptive_rd_thresh,
                        bsize,
                        best_mode_index,
                        mode_start,
                        mode_end,
                        THR_DC as THR_MODES,
                        MAX_MODES as THR_MODES,
                    );
                    None
                }
            }
        }
    }

    #[inline(always)]
    fn distortion_op(&mut self, op: core::DistortionOp<'_>) -> core::DistortionResult {
        // SAFETY: `self.cpi`, `self.x`, `(*self.cpi).ppi`, and the plane/variance function tables
        // are valid for the active macroblock; HBD pointers are converted via `<< 1` as `u16`
        // pointers per `CONVERT_TO_SHORTPTR`.
        unsafe {
            let cm = &raw const (*self.cpi).common;
            let xd = &raw mut (*self.x).e_mbd;
            match op {
                core::DistortionOp::VarianceStats(bsize) => {
                    let bw = block_size_wide[bsize as usize] as i32;
                    let bh = block_size_high[bsize as usize] as i32;
                    let pd = &raw const (*xd).plane[AOM_PLANE_Y as usize];
                    let p = &raw const (*self.x).plane[AOM_PLANE_Y as usize];
                    if is_cur_buf_hbd(xd) != 0 {
                        let shift = 2 * ((*xd).bd - 8);
                        let rounding = (1 << shift >> 1) as i64;
                        let rec_var = (aom_highbd_calc_variance_stat_c(
                            (((*pd).dst.buf as usize) << 1) as *const u16,
                            (*pd).dst.stride,
                            bw,
                            bh,
                        ) + rounding)
                            >> shift;
                        let src_var = (aom_highbd_calc_variance_stat_c(
                            (((*p).src.buf as usize) << 1) as *const u16,
                            (*p).src.stride,
                            bw,
                            bh,
                        ) + rounding)
                            >> shift;
                        core::DistortionResult::Pair(src_var, rec_var)
                    } else {
                        let rec_var =
                            aom_calc_variance_stat_c((*pd).dst.buf, (*pd).dst.stride, bw, bh);
                        let src_var =
                            aom_calc_variance_stat_c((*p).src.buf, (*p).src.stride, bw, bh);
                        core::DistortionResult::Pair(src_var, rec_var)
                    }
                }
                core::DistortionOp::Sse(bsize) => {
                    let num_planes = av1_num_planes(cm);
                    let mut total_sse = 0i64;
                    let mut sse_y = 0i64;
                    for plane in 0..num_planes {
                        if plane != 0 && !(*xd).is_chroma_ref {
                            break;
                        }
                        let p = &raw const (*self.x).plane[plane as usize];
                        let pd = &raw const (*xd).plane[plane as usize];
                        let bs =
                            get_plane_block_size(bsize, (*pd).subsampling_x, (*pd).subsampling_y);
                        let block_width = block_size_wide[bs as usize] as i32;
                        let block_height = block_size_high[bs as usize] as i32;
                        let mut bw = 0i32;
                        let mut bh = 0i32;
                        get_visible_dimensions(
                            self.x,
                            plane,
                            bs,
                            0,
                            0,
                            block_width,
                            block_height,
                            (*self.cpi).do_border_pad,
                            &raw mut bw,
                            &raw mut bh,
                        );
                        let sse = pixel_dist_visible_only(
                            self.cpi,
                            self.x,
                            (*p).src.buf,
                            (*p).src.stride,
                            (*pd).dst.buf,
                            (*pd).dst.stride,
                            bs,
                            block_height,
                            block_width,
                            bh,
                            bw,
                        );
                        total_sse += sse as i64;
                        if plane == 0 {
                            sse_y = sse as i64;
                        }
                    }
                    core::DistortionResult::Pair(total_sse << 4, sse_y)
                }
                core::DistortionOp::VfSse(bsize, idx) => {
                    let fn_ptr = &raw const (*(*self.cpi).ppi).fn_ptr[bsize as usize];
                    let src_buf = &raw const (*self.x).plane[AOM_PLANE_Y as usize].src;
                    let ref_buf = &raw const (*xd).plane[AOM_PLANE_Y as usize].pre[idx];
                    let mut this_sse = 0u32;
                    (*fn_ptr).vf.expect("non-null function pointer")(
                        (*ref_buf).buf,
                        (*ref_buf).stride,
                        (*src_buf).buf,
                        (*src_buf).stride,
                        &raw mut this_sse,
                    );
                    core::DistortionResult::U32(this_sse)
                }
                core::DistortionOp::SubtractAndPixelDiffDist(plane, bsize) => {
                    let pd = &raw const (*xd).plane[plane as usize];
                    let plane_bsize =
                        get_plane_block_size(bsize, (*pd).subsampling_x, (*pd).subsampling_y);
                    av1_subtract_plane(self.x, plane_bsize, plane, (*self.cpi).do_border_pad);
                    let sse = av1_pixel_diff_dist(
                        self.x,
                        plane,
                        0,
                        0,
                        plane_bsize,
                        plane_bsize,
                        ptr::null_mut(),
                    );
                    core::DistortionResult::I64(sse)
                }
                core::DistortionOp::ModelRdSb {
                    model_type,
                    bsize,
                    plane_from,
                    plane_to,
                    est_rate,
                    est_dist,
                    skip_txfm,
                    sse,
                } => {
                    model_rd_sb_fn[model_type].expect("non-null function pointer")(
                        self.cpi,
                        bsize,
                        self.x,
                        xd,
                        plane_from,
                        plane_to,
                        est_rate as *mut i32,
                        est_dist as *mut i64,
                        skip_txfm.map_or(ptr::null_mut(), |p| p as *mut u8),
                        sse.map_or(ptr::null_mut(), |p| p as *mut i64),
                        ptr::null_mut(),
                        ptr::null_mut(),
                        ptr::null_mut(),
                    );
                    core::DistortionResult::Unit
                }
            }
        }
    }

    #[inline(always)]
    fn tpl_nb_op(&self, op: core::TplNbOp<'_>) -> (bool, bool) {
        // SAFETY: `self.cpi`, `(*self.cpi).ppi`, `self.x`, and neighbor `mi` / `tpl_stats_ptr`
        // arrays are valid for the addressed block coordinates per libaom's frame setup invariants.
        unsafe {
            let cm = &raw const (*self.cpi).common;
            let xd = &raw const (*self.x).e_mbd;
            match op {
                core::TplNbOp::FindRefMatchInNbs(total_mi_rows, total_mi_cols) => {
                    let cur_mbmi = &**(*xd).mi;
                    let above_match = if !(*xd).up_available {
                        true
                    } else {
                        let mi_col = (*xd).mi_col;
                        let prev_row_mi = (*xd)
                            .mi
                            .offset(-(mi_col as isize))
                            .offset(-((*xd).mi_stride as isize));
                        let end_col = (mi_col + (*xd).width as i32).min(total_mi_cols);
                        let mut col = mi_col;
                        let mut found = false;
                        while col < end_col {
                            let above_mbmi = &**prev_row_mi.offset(col as isize);
                            let step = mi_size_wide[above_mbmi.bsize as usize] as i32;
                            if core::is_inter_block(above_mbmi)
                                && core::ref_match_found_in_nb_blocks(cur_mbmi, above_mbmi)
                            {
                                found = true;
                                break;
                            }
                            col += step;
                        }
                        found
                    };
                    let left_match = if !(*xd).left_available {
                        true
                    } else {
                        let mi_row = (*xd).mi_row;
                        let prev_col_mi = (*xd)
                            .mi
                            .offset(-1)
                            .offset(-((mi_row * (*xd).mi_stride) as isize));
                        let end_row = (mi_row + (*xd).height as i32).min(total_mi_rows);
                        let mut row = mi_row;
                        let mut found = false;
                        while row < end_row {
                            let left_mbmi = &**prev_col_mi.offset((row * (*xd).mi_stride) as isize);
                            let step = mi_size_high[left_mbmi.bsize as usize] as i32;
                            if core::is_inter_block(left_mbmi)
                                && core::ref_match_found_in_nb_blocks(cur_mbmi, left_mbmi)
                            {
                                found = true;
                                break;
                            }
                            row += step;
                        }
                        found
                    };
                    (above_match, left_match)
                }
                core::TplNbOp::BlockLevelTplStats(bsize, mi_row, mi_col, valid_refs, info) => {
                    let ppi = (*self.cpi).ppi;
                    let gf_size = (*ppi).gf_group.size;
                    let tpl_idx = (*self.cpi).gf_frame_index as i32;
                    c_assert!(
                        !(gf_size > 0) || tpl_idx < gf_size,
                        c"IMPLIES(cpi->ppi->gf_group.size > 0, cpi->gf_frame_index < cpi->ppi->gf_group.size)",
                        c"upstream/aom/av1/encoder/rdopt.c",
                        2428,
                        c"get_block_level_tpl_stats"
                    );
                    let tpl_data = &raw const (*ppi).tpl_data;
                    if av1_tpl_stats_ready(tpl_data, tpl_idx) != 0 {
                        let tpl_frame = (*tpl_data).tpl_frame.offset(tpl_idx as isize);
                        let tpl_stats = (*tpl_frame).tpl_stats_ptr;
                        let mi_wide = mi_size_wide[bsize as usize] as i32;
                        let mi_high = mi_size_high[bsize as usize] as i32;
                        let tpl_stride = (*tpl_frame).stride;
                        let shift_log2 = (*tpl_data).tpl_stats_block_mis_log2;
                        let step = 1 << shift_log2 as i32;
                        let denom = (*cm).superres_scale_denominator as i32;
                        let mi_col_sr = core::coded_to_superres_mi(mi_col, denom);
                        let mi_col_end_sr = core::coded_to_superres_mi(mi_col + mi_wide, denom);
                        let mi_cols_sr = av1_pixels_to_mi((*cm).superres_upscaled_width);
                        let col_step_sr = core::coded_to_superres_mi(step, denom);
                        let row_end = (mi_row + mi_high).min((*cm).mi_params.mi_rows);
                        let col_end = mi_col_end_sr.min(mi_cols_sr);
                        let mut row = mi_row;
                        while row < row_end {
                            let mut col = mi_col_sr;
                            while col < col_end {
                                let pos = av1_tpl_ptr_pos(row, col, tpl_stride, shift_log2);
                                let st = tpl_stats.offset(pos as isize);
                                for ref_idx in 0..INTER_REFS_PER_FRAME as usize {
                                    info.ref_inter_cost[ref_idx] += (*st).pred_error[ref_idx];
                                }
                                col += col_step_sr;
                            }
                            row += step;
                        }
                        let mut best_inter_cost = i64::MAX;
                        for ref_idx in 0..INTER_REFS_PER_FRAME as usize {
                            let cur = info.ref_inter_cost[ref_idx];
                            if cur != 0 && cur < best_inter_cost && valid_refs[ref_idx] != 0 {
                                best_inter_cost = cur;
                            }
                        }
                        info.best_inter_cost = best_inter_cost;
                    }
                    (false, false)
                }
                core::TplNbOp::CostFromTplData(bsize, mi_row, mi_col, inter_cost, intra_cost) => {
                    let sb_size = (*(*cm).seq_params).sb_size;
                    let tpl_bsize_1d = (*(*self.cpi).ppi).tpl_data.tpl_bsize_1d as i32;
                    let sb_enc = &raw const (*self.x).sb_enc;
                    let tpl_data_count = (*sb_enc).tpl_data_count;
                    let tpl_stride = (*sb_enc).tpl_stride;
                    let inter_slice = &*(&raw const (*sb_enc).tpl_inter_cost);
                    let intra_slice = &*(&raw const (*sb_enc).tpl_intra_cost);
                    core::calculate_cost_from_tpl_data(
                        sb_size,
                        tpl_bsize_1d,
                        tpl_data_count,
                        tpl_stride,
                        inter_slice,
                        intra_slice,
                        bsize,
                        mi_row,
                        mi_col,
                        inter_cost,
                        intra_cost,
                    );
                    (false, false)
                }
            }
        }
    }

    #[inline(always)]
    fn intra_op(&mut self, op: core::IntraOp<'_>) -> core::IntraOpResult {
        // SAFETY: `self.cpi`, `self.x`, `self.ctx`, and the `IntraModeSearchState` / `RD_STATS`
        // pointers are valid for the duration of each intra/palette search call.
        unsafe {
            match op {
                core::IntraOp::PickSby(bsize, best_rd) => {
                    let mut rate_y = 0i32;
                    let mut rate_y_tokenonly = 0i32;
                    let mut dist_y = 0i64;
                    let mut y_skip_txfm = 0u8;
                    let intra_yrd = av1_rd_pick_intra_sby_mode(
                        self.cpi,
                        self.x,
                        &raw mut rate_y,
                        &raw mut rate_y_tokenonly,
                        &raw mut dist_y,
                        &raw mut y_skip_txfm,
                        bsize,
                        best_rd,
                        self.ctx,
                    );
                    core::IntraOpResult::Sby(core::IntraSbyOut {
                        intra_yrd,
                        rate_y,
                        dist_y,
                    })
                }
                core::IntraOp::PickSbuv(bsize) => {
                    let mut rate_uv = 0i32;
                    let mut rate_uv_tokenonly = 0i32;
                    let mut dist_uv = 0i64;
                    let mut uv_skip_txfm = 0u8;
                    let max_uv_tx_size = av1_get_tx_size(AOM_PLANE_U, &raw const (*self.x).e_mbd);
                    av1_rd_pick_intra_sbuv_mode(
                        self.cpi,
                        self.x,
                        &raw mut rate_uv,
                        &raw mut rate_uv_tokenonly,
                        &raw mut dist_uv,
                        &raw mut uv_skip_txfm,
                        bsize,
                        max_uv_tx_size,
                    );
                    core::IntraOpResult::Sbuv(core::IntraSbuvOut { rate_uv, dist_uv })
                }
                core::IntraOp::SetYModeAndDeltaAngle(mode_idx, prune_odd) => {
                    set_y_mode_and_delta_angle(mode_idx, *(*self.x).e_mbd.mi, prune_odd);
                    core::IntraOpResult::Unit
                }
                core::IntraOp::HandleIntraY {
                    state,
                    bsize,
                    intra_ref_frame_cost,
                    best_rd,
                    best_model_rd,
                    top_intra_model_rd,
                } => {
                    let mut rd_stats_y = core::ZERO_RD_STATS;
                    let mut mode_cost_y = 0i32;
                    let mut intra_rd_y = i64::MAX;
                    let valid = av1_handle_intra_y_mode(
                        state as *mut IntraModeSearchState,
                        self.cpi,
                        self.x,
                        bsize,
                        intra_ref_frame_cost,
                        self.ctx,
                        &raw mut rd_stats_y,
                        best_rd,
                        &raw mut mode_cost_y,
                        &raw mut intra_rd_y,
                        best_model_rd as *mut i64,
                        top_intra_model_rd.as_mut_ptr(),
                    ) != 0;
                    core::IntraOpResult::IntraY(core::IntraYModeOut {
                        valid,
                        rd_stats_y,
                        mode_cost_y,
                        intra_rd_y,
                    })
                }
                core::IntraOp::SearchIntraUv {
                    state,
                    bsize,
                    intra_rd_stats,
                    best_intra_rd_stats_y,
                    intra_rd_stats_uv,
                    best_rd,
                } => {
                    let valid = av1_search_intra_uv_modes_in_interframe(
                        state as *mut IntraModeSearchState,
                        self.cpi,
                        self.x,
                        bsize,
                        intra_rd_stats as *mut RD_STATS,
                        best_intra_rd_stats_y as *mut RD_STATS,
                        intra_rd_stats_uv as *mut RD_STATS,
                        best_rd,
                    ) != 0;
                    core::IntraOpResult::Bool(valid)
                }
                core::IntraOp::SearchPalette {
                    state,
                    bsize,
                    intra_ref_frame_cost,
                    this_rd_cost,
                    best_rd,
                } => {
                    let skippable = av1_search_palette_mode(
                        state as *mut IntraModeSearchState,
                        self.cpi,
                        self.x,
                        bsize,
                        intra_ref_frame_cost,
                        self.ctx,
                        this_rd_cost as *mut RD_STATS,
                        best_rd,
                    );
                    core::IntraOpResult::I32(skippable)
                }
                core::IntraOp::RestoreUvColorMap => {
                    av1_restore_uv_color_map(self.cpi, self.x);
                    core::IntraOpResult::Unit
                }
            }
        }
    }

    #[inline(always)]
    fn single_motion_search(
        &mut self,
        bsize: BLOCK_SIZE,
        ref_idx: i32,
        rate_mv: &mut i32,
        search_range: i32,
        mode_info: Option<&mut [inter_mode_info; 3]>,
        best_mv: &mut int_mv,
        args: Option<(
            &mut HandleInterModeArgs,
            &mut InterModeSearchState,
            &mut [INTERINTRA_MODE; 8],
        )>,
    ) {
        // SAFETY: `self.cpi`, `self.x`, and the optional `mode_info`/`args` buffers are valid;
        // `args` raw pointers into `search_state`/`interintra_modes` are bound fresh for this call
        // so no conflicting `&mut` borrow is live during `av1_single_motion_search`.
        unsafe {
            let mi_ptr = mode_info.map_or(ptr::null_mut(), |m| m.as_mut_ptr());
            let args_ptr = match args {
                Some((a, s, ii)) => {
                    Self::bind_args(a, s, ii);
                    a as *mut HandleInterModeArgs
                }
                None => ptr::null_mut(),
            };
            av1_single_motion_search(
                self.cpi,
                self.x,
                bsize,
                ref_idx,
                rate_mv as *mut i32,
                search_range,
                mi_ptr,
                best_mv as *mut int_mv,
                args_ptr,
            );
        }
    }

    #[inline(always)]
    fn handle_inter_intra_mode(
        &mut self,
        bsize: BLOCK_SIZE,
        args: &mut HandleInterModeArgs,
        search_state: &mut InterModeSearchState,
        interintra_modes: &mut [INTERINTRA_MODE; 8],
        ref_best_rd: i64,
        rate_mv: &mut i32,
        rate2: &mut i32,
        orig_dst: &BUFFER_SET,
    ) -> i32 {
        // SAFETY: `self.cpi`, `self.x`, `orig_dst`, and `args` (freshly bound to `search_state`
        // and `interintra_modes`) satisfy `av1_handle_inter_intra_mode`'s contract.
        unsafe {
            Self::bind_args(args, search_state, interintra_modes);
            let mbmi = *(*self.x).e_mbd.mi;
            av1_handle_inter_intra_mode(
                self.cpi,
                self.x,
                bsize,
                mbmi,
                args as *mut HandleInterModeArgs,
                ref_best_rd,
                rate_mv as *mut i32,
                rate2 as *mut i32,
                orig_dst as *const BUFFER_SET,
            )
        }
    }

    #[inline(always)]
    fn compound_type_rd(
        &mut self,
        args: &mut HandleInterModeArgs,
        search_state: &mut InterModeSearchState,
        interintra_modes: &mut [INTERINTRA_MODE; 8],
        bsize: BLOCK_SIZE,
        cur_mv: &mut [int_mv; 2],
        mode_search_mask: i32,
        masked_compound_used: i32,
        orig_dst: &BUFFER_SET,
        tmp_dst: &BUFFER_SET,
        rate_mv: &mut i32,
        best_rd_compound: &mut i64,
        rd_stats: &mut RD_STATS,
        ref_best_rd: i64,
        skip_rd_1: i64,
        is_luma_interp_done: &mut i32,
        rd_thresh: i64,
    ) -> i32 {
        // SAFETY: `self.cpi_mut` (non-null in `av1_rd_pick_inter_mode`), `self.x`, `comp_rd_buffer`,
        // `orig_dst`, `tmp_dst`, and freshly bound `args` satisfy `av1_compound_type_rd`'s contract.
        unsafe {
            Self::bind_args(args, search_state, interintra_modes);
            av1_compound_type_rd(
                self.cpi_mut,
                self.x,
                args as *mut HandleInterModeArgs,
                bsize,
                cur_mv.as_mut_ptr(),
                mode_search_mask,
                masked_compound_used,
                orig_dst as *const BUFFER_SET,
                tmp_dst as *const BUFFER_SET,
                &raw const (*self.x).comp_rd_buffer,
                rate_mv as *mut i32,
                best_rd_compound as *mut i64,
                rd_stats as *mut RD_STATS,
                ref_best_rd,
                skip_rd_1,
                is_luma_interp_done as *mut i32,
                rd_thresh,
            )
        }
    }

    #[inline(always)]
    fn interpolation_filter_search(
        &mut self,
        bsize: BLOCK_SIZE,
        tmp_dst: &BUFFER_SET,
        orig_dst: &BUFFER_SET,
        rd: &mut i64,
        rs: &mut i32,
        skip_build_pred: &mut i32,
        args: &mut HandleInterModeArgs,
        search_state: &mut InterModeSearchState,
        interintra_modes: &mut [INTERINTRA_MODE; 8],
        ref_best_rd: i64,
    ) -> i64 {
        // SAFETY: `self.cpi_mut`, `self.tile_data`, `self.x`, `tmp_dst`, `orig_dst`, and freshly
        // bound `args` satisfy `av1_interpolation_filter_search`'s contract.
        unsafe {
            Self::bind_args(args, search_state, interintra_modes);
            av1_interpolation_filter_search(
                self.x,
                self.cpi_mut,
                self.tile_data,
                bsize,
                tmp_dst as *const BUFFER_SET,
                orig_dst as *const BUFFER_SET,
                rd as *mut i64,
                rs as *mut i32,
                skip_build_pred as *mut i32,
                args as *mut HandleInterModeArgs,
                ref_best_rd,
            )
        }
    }

    #[inline(always)]
    fn txfm_search(
        &mut self,
        bsize: BLOCK_SIZE,
        rd_stats: &mut RD_STATS,
        rd_stats_y: &mut RD_STATS,
        rd_stats_uv: &mut RD_STATS,
        mode_rate: i32,
        ref_best_rd: i64,
    ) -> bool {
        // SAFETY: `self.cpi`, `self.x`, and the three `RD_STATS` outputs are valid per the
        // entrypoint contract.
        unsafe {
            av1_txfm_search(
                self.cpi,
                self.x,
                bsize,
                rd_stats as *mut RD_STATS,
                rd_stats_y as *mut RD_STATS,
                rd_stats_uv as *mut RD_STATS,
                mode_rate,
                ref_best_rd,
            ) != 0
        }
    }

    #[inline(always)]
    fn fast_interp_search_exec(
        &mut self,
        mi_row: i32,
        mi_col: i32,
        bsize: BLOCK_SIZE,
        is_240p_or_lesser: bool,
        use_simple_rd_model: bool,
        interp_filter: InterpFilter,
        enable_dual_filter: bool,
        num_planes: i32,
        rdmult: i32,
    ) -> bool {
        // SAFETY: `self.cpi` and `self.x` are valid; `tmp_buf` offsets use `wrapping_offset` to
        // preserve `CONVERT_TO_BYTEPTR`-halved HBD pointers, and `aom_*convolve_copy_c` receives
        // valid width x height buffers.
        unsafe {
            let cm = &raw const (*self.cpi).common;
            let xd = &raw mut (*self.x).e_mbd;
            let mi = *(*xd).mi;
            c_assert!(
                crate::av1::common::blockd::is_inter_mode((*mi).mode) != 0,
                c"is_inter_mode(mi->mode)",
                c"upstream/aom/av1/encoder/rdopt.c",
                2782,
                c"fast_interp_search"
            );
            c_assert!(
                (*mi).motion_mode as i32 == SIMPLE_TRANSLATION as i32,
                c"mi->motion_mode == SIMPLE_TRANSLATION",
                c"upstream/aom/av1/encoder/rdopt.c",
                2783,
                c"fast_interp_search"
            );
            c_assert!(
                crate::av1::common::blockd::is_inter_compound_mode((*mi).mode) == 0,
                c"!is_inter_compound_mode(mi->mode)",
                c"upstream/aom/av1/encoder/rdopt.c",
                2784,
                c"fast_interp_search"
            );
            if av1_is_interp_needed(xd) == 0 {
                return false;
            }
            let pd = (*xd).plane.as_ptr();
            let orig_dst = BUFFER_SET {
                plane: [(*pd).dst.buf, (*pd.add(1)).dst.buf, (*pd.add(2)).dst.buf],
                stride: [
                    (*pd).dst.stride,
                    (*pd.add(1)).dst.stride,
                    (*pd.add(2)).dst.stride,
                ],
            };
            let tmp_buf = get_buf_by_bd(xd, (*self.x).tmp_pred_bufs[0]);
            let tmp_dst = BUFFER_SET {
                plane: [
                    tmp_buf,
                    tmp_buf.wrapping_offset(MAX_SB_SQUARE as isize),
                    tmp_buf.wrapping_offset((2 * MAX_SB_SQUARE) as isize),
                ],
                stride: [MAX_SB_SIZE; 3],
            };
            let mut dst_bufs: [*const BUFFER_SET; 2] = [&raw const orig_dst, &raw const tmp_dst];
            let mut best_cost = i64::MAX;
            let mut best_filter_index = -1i32;
            let model_idx = if use_simple_rd_model {
                MODELRD_LEGACY as usize
            } else {
                MODELRD_TYPE_INTERP_FILTER as usize
            };
            for i in 0..3usize {
                let filt = core::FILTERS_REF_SET[i];
                if is_240p_or_lesser {
                    if filt.x_filter as i32 == EIGHTTAP_SMOOTH as i32 {
                        continue;
                    }
                } else if filt.x_filter as i32 == MULTITAP_SHARP as i32 {
                    continue;
                }
                let mut tmp_rd = core::ZERO_RD_STATS;
                (*mi).interp_filters.as_filters = filt;
                av1_enc_build_inter_predictor_y(xd, mi_row, mi_col);
                model_rd_sb_fn[model_idx].expect("non-null function pointer")(
                    self.cpi,
                    bsize,
                    self.x,
                    xd,
                    AOM_PLANE_Y,
                    AOM_PLANE_Y,
                    &raw mut tmp_rd.rate,
                    &raw mut tmp_rd.dist,
                    &raw mut tmp_rd.skip_txfm,
                    &raw mut tmp_rd.sse,
                    ptr::null_mut(),
                    ptr::null_mut(),
                    ptr::null_mut(),
                );
                tmp_rd.rate += av1_get_switchable_rate(
                    self.x,
                    xd,
                    interp_filter,
                    i32::from(enable_dual_filter),
                );
                let cost = core::rdcost(tmp_rd.rate, tmp_rd.dist, rdmult);
                if cost < best_cost {
                    best_filter_index = i as i32;
                    best_cost = cost;
                    swap_dst_buf(xd, dst_bufs.as_mut_ptr(), num_planes);
                }
            }
            c_assert!(
                best_filter_index >= 0,
                c"best_filter_index >= 0",
                c"upstream/aom/av1/encoder/rdopt.c",
                2832,
                c"fast_interp_search"
            );
            (*mi).interp_filters.as_filters = core::FILTERS_REF_SET[best_filter_index as usize];
            if ptr::eq(&raw const orig_dst, dst_bufs[1]) {
                swap_dst_buf(xd, dst_bufs.as_mut_ptr(), num_planes);
            } else {
                c_assert!(
                    ptr::eq(&raw const orig_dst, dst_bufs[0]),
                    c"&orig_dst == dst_bufs[0]",
                    c"upstream/aom/av1/encoder/rdopt.c",
                    2844,
                    c"fast_interp_search"
                );
                c_assert!(
                    (*xd).plane[0].dst.buf == orig_dst.plane[0],
                    c"xd->plane[AOM_PLANE_Y].dst.buf == orig_dst.plane[AOM_PLANE_Y]",
                    c"upstream/aom/av1/encoder/rdopt.c",
                    2845,
                    c"fast_interp_search"
                );
                let width = block_size_wide[bsize as usize] as i32;
                let height = block_size_high[bsize as usize] as i32;
                if is_cur_buf_hbd(xd) != 0 {
                    aom_highbd_convolve_copy_c(
                        ((tmp_dst.plane[0] as usize) << 1) as *const u16,
                        tmp_dst.stride[AOM_PLANE_Y as usize] as isize,
                        ((orig_dst.plane[0] as usize) << 1) as *mut u16,
                        orig_dst.stride[AOM_PLANE_Y as usize] as isize,
                        width,
                        height,
                    );
                } else {
                    aom_convolve_copy_c(
                        tmp_dst.plane[AOM_PLANE_Y as usize],
                        tmp_dst.stride[AOM_PLANE_Y as usize] as isize,
                        orig_dst.plane[AOM_PLANE_Y as usize],
                        orig_dst.stride[AOM_PLANE_Y as usize] as isize,
                        width,
                        height,
                    );
                }
            }
            if num_planes > 1 {
                av1_enc_build_inter_predictor(
                    cm,
                    xd,
                    mi_row,
                    mi_col,
                    ptr::null(),
                    bsize,
                    AOM_PLANE_U,
                    AOM_PLANE_V,
                );
            }
            true
        }
    }

    #[inline(always)]
    fn refine_winner_yrd_and_uvrd(
        &mut self,
        bsize: BLOCK_SIZE,
        is_inter: bool,
        use_recursive: bool,
        num_planes: i32,
        rd_stats_y: &mut RD_STATS,
        rd_stats_uv: &mut RD_STATS,
    ) {
        // SAFETY: `self.cpi`, `self.x`, `rd_stats_y`, and `rd_stats_uv` are valid per the
        // entrypoint contract.
        unsafe {
            if is_inter {
                av1_subtract_plane(
                    self.x,
                    bsize,
                    PLANE_TYPE_Y as i32,
                    (*self.cpi).do_border_pad,
                );
                if use_recursive {
                    av1_pick_recursive_tx_size_type_yrd(
                        self.cpi,
                        self.x,
                        rd_stats_y as *mut RD_STATS,
                        bsize,
                        i64::MAX,
                    );
                    c_assert!(
                        rd_stats_y.rate != i32::MAX,
                        c"rd_stats_y.rate != INT_MAX",
                        c"upstream/aom/av1/encoder/rdopt.c",
                        3828,
                        c"refine_winner_mode_tx"
                    );
                } else {
                    av1_pick_uniform_tx_size_type_yrd(
                        self.cpi,
                        self.x,
                        rd_stats_y as *mut RD_STATS,
                        bsize,
                        i64::MAX,
                    );
                    let mbmi = *(*self.x).e_mbd.mi;
                    (*mbmi).inter_tx_size.fill((*mbmi).tx_size);
                }
            } else {
                av1_pick_uniform_tx_size_type_yrd(
                    self.cpi,
                    self.x,
                    rd_stats_y as *mut RD_STATS,
                    bsize,
                    i64::MAX,
                );
            }
            if num_planes > 1 {
                av1_txfm_uvrd(
                    self.cpi,
                    self.x,
                    rd_stats_uv as *mut RD_STATS,
                    bsize,
                    i64::MAX,
                );
            } else {
                *rd_stats_uv = core::init_rd_stats();
            }
        }
    }

    #[inline(always)]
    fn setup_ref_mvs(
        &mut self,
        ref_frame: MV_REFERENCE_FRAME,
        bsize: BLOCK_SIZE,
        yv12_mb: Option<&mut [[buf_2d; 3]; 8]>,
    ) {
        // SAFETY: `self.cpi`, `self.x`, `(*self.x).e_mbd`, and `yv12_mb` (when `Some`) are valid
        // for setting up reference prediction blocks and finding MV refs for `ref_frame`.
        unsafe {
            let cm = &raw const (*self.cpi).common;
            let xd = &raw mut (*self.x).e_mbd;
            let mbmi = *(*xd).mi;
            let mbmi_ext = &raw mut (*self.x).mbmi_ext;
            if let Some(yv12_arr) = yv12_mb {
                let num_planes = av1_num_planes(cm);
                let scaled_ref_frame = av1_get_scaled_ref_frame(self.cpi, ref_frame as i32);
                let sf = get_ref_scale_factors_const(cm, ref_frame);
                let yv12 = get_ref_frame_yv12_buf(cm, ref_frame);
                c_assert!(
                    !yv12.is_null(),
                    c"yv12 != NULL",
                    c"upstream/aom/av1/encoder/rdopt.c",
                    1060,
                    c"setup_buffer_ref_mvs_inter"
                );
                let slot = yv12_arr[ref_frame as usize].as_mut_ptr();
                if !scaled_ref_frame.is_null() {
                    av1_setup_pred_block(
                        xd,
                        slot,
                        scaled_ref_frame,
                        ptr::null(),
                        ptr::null(),
                        num_planes,
                    );
                } else {
                    av1_setup_pred_block(xd, slot, yv12, sf, sf, num_planes);
                }
                av1_find_mv_refs(
                    cm,
                    xd,
                    mbmi,
                    ref_frame,
                    (*mbmi_ext).ref_mv_count.as_mut_ptr(),
                    (*xd).ref_mv_stack.as_mut_ptr(),
                    (*xd).weight.as_mut_ptr(),
                    ptr::null_mut(),
                    (*mbmi_ext).global_mvs.as_mut_ptr(),
                    (*mbmi_ext).mode_context.as_mut_ptr(),
                );
                av1_copy_usable_ref_mv_stack_and_weight(xd, mbmi_ext, ref_frame);
                av1_mv_pred(
                    self.cpi,
                    self.x,
                    yv12_arr[ref_frame as usize][0].buf,
                    yv12_arr[ref_frame as usize][0].stride,
                    ref_frame as i32,
                    bsize,
                );
                if !scaled_ref_frame.is_null() {
                    av1_setup_pred_block(xd, slot, yv12, sf, sf, num_planes);
                }
            } else {
                av1_find_mv_refs(
                    cm,
                    xd,
                    mbmi,
                    ref_frame,
                    (*mbmi_ext).ref_mv_count.as_mut_ptr(),
                    (*xd).ref_mv_stack.as_mut_ptr(),
                    (*xd).weight.as_mut_ptr(),
                    ptr::null_mut(),
                    (*mbmi_ext).global_mvs.as_mut_ptr(),
                    (*mbmi_ext).mode_context.as_mut_ptr(),
                );
                av1_copy_usable_ref_mv_stack_and_weight(xd, mbmi_ext, ref_frame);
            }
        }
    }

    #[inline(always)]
    fn intrabc_search_and_eval(
        &mut self,
        bsize: BLOCK_SIZE,
        mut best_rd: i64,
        rd_stats: &mut RD_STATS,
        cfg: &core::FrameConfig,
        blk: &core::BlockContext,
    ) -> i64 {
        // SAFETY: `self.cpi`, `self.x`, `self.ctx`, and `(*self.x).dv_costs` are valid for
        // IntraBC search on this block; `best_tx_type_map` only reads back the initialized prefix.
        unsafe {
            let cm = &raw const (*self.cpi).common;
            let xd = &raw mut (*self.x).e_mbd;
            let mbmi = *(*xd).mi;
            let mbmi_ext = &raw mut (*self.x).mbmi_ext;
            let mi_row = blk.mi_row;
            let mi_col = blk.mi_col;
            let w = block_size_wide[bsize as usize] as i32;
            let h = block_size_high[bsize as usize] as i32;
            let sb_row = mi_row >> cfg.mib_size_log2;
            let sb_col = mi_col >> cfg.mib_size_log2;
            let ref_frame = INTRA_FRAME as MV_REFERENCE_FRAME;
            av1_find_mv_refs(
                cm,
                xd,
                mbmi,
                ref_frame,
                (*mbmi_ext).ref_mv_count.as_mut_ptr(),
                (*xd).ref_mv_stack.as_mut_ptr(),
                (*xd).weight.as_mut_ptr(),
                ptr::null_mut(),
                (*mbmi_ext).global_mvs.as_mut_ptr(),
                (*mbmi_ext).mode_context.as_mut_ptr(),
            );
            av1_copy_usable_ref_mv_stack_and_weight(xd, mbmi_ext, ref_frame);
            let mut nearestmv = int_mv { as_int: 0 };
            let mut nearmv = int_mv { as_int: 0 };
            av1_find_best_ref_mvs_from_stack(
                0,
                mbmi_ext,
                ref_frame,
                &raw mut nearestmv,
                &raw mut nearmv,
                0,
            );
            if nearestmv.as_int == INVALID_MV as u32 {
                nearestmv.as_int = 0;
            }
            if nearmv.as_int == INVALID_MV as u32 {
                nearmv.as_int = 0;
            }
            let mut dv_ref = if nearestmv.as_int == 0 {
                nearmv
            } else {
                nearestmv
            };
            if dv_ref.as_int == 0 {
                av1_find_ref_dv(&raw mut dv_ref, &raw const (*xd).tile, cfg.mib_size, mi_row);
            }
            c_assert!(
                (dv_ref.as_mv.col as i32 & 7) == 0,
                c"(dv_ref.as_mv.col & 7) == 0",
                c"upstream/aom/av1/encoder/rdopt.c",
                3356,
                c"rd_pick_intrabc_mode_sb"
            );
            c_assert!(
                (dv_ref.as_mv.row as i32 & 7) == 0,
                c"(dv_ref.as_mv.row & 7) == 0",
                c"upstream/aom/av1/encoder/rdopt.c",
                3357,
                c"rd_pick_intrabc_mode_sb"
            );
            (*mbmi_ext).ref_mv_stack[INTRA_FRAME as usize][0].this_mv = dv_ref;
            let mut yv12_mb = [core::ZERO_BUF_2D; 3];
            av1_setup_pred_block(
                xd,
                yv12_mb.as_mut_ptr(),
                (*xd).cur_buf,
                ptr::null(),
                ptr::null(),
                cfg.num_planes,
            );
            for i in 0..cfg.num_planes as usize {
                (*xd).plane[i].pre[0] = yv12_mb[i];
            }
            let mut best_mbmi = *mbmi;
            let mut best_rdstats = *rd_stats;
            let mut best_tx_type_map = core::TxTypeMapScratch::new();
            let num_4x4 = blk.num_4x4_blk as usize;
            if num_4x4 > 0 {
                best_tx_type_map
                    .write_from_slice(slice::from_raw_parts((*xd).tx_type_map, num_4x4));
            }
            let mut fullms_params: FULLPEL_MOTION_SEARCH_PARAMS = ::core::mem::zeroed();
            let search_method =
                av1_get_default_mv_search_method(self.x, &raw const (*self.cpi).sf.mv_sf, bsize);
            let src_search_sites = av1_get_search_site_config(self.cpi, self.x, search_method);
            let start_mv = get_fullmv_from_mv(&dv_ref.as_mv);
            av1_make_default_fullpel_ms_params(
                &raw mut fullms_params,
                self.cpi,
                self.x,
                bsize,
                &dv_ref.as_mv,
                start_mv,
                src_search_sites,
                search_method,
                0,
            );
            let dv_costs = (*self.x).dv_costs;
            av1_set_ms_to_intra_mode(&raw mut fullms_params, dv_costs);
            let max_dir = if cfg.sf_intrabc_search_level != 0 {
                IBC_MOTION_LEFT
            } else {
                IBC_MOTION_DIRECTIONS
            };
            let tx_map_len = (blk.height as usize) * (blk.width as usize);
            let mut dir = IBC_MOTION_ABOVE;
            while dir < max_dir {
                fullms_params.mv_limits = core::compute_intrabc_mv_limits(
                    dir,
                    &blk.tile,
                    mi_row,
                    mi_col,
                    sb_row,
                    sb_col,
                    cfg.mib_size,
                    w,
                    h,
                );
                av1_set_mv_search_range(&raw mut fullms_params.mv_limits, &dv_ref.as_mv);
                if !(fullms_params.mv_limits.col_max < fullms_params.mv_limits.col_min
                    || fullms_params.mv_limits.row_max < fullms_params.mv_limits.row_min)
                {
                    let mut best_mv = int_mv { as_int: 0 };
                    let mut best_mv_stats = FULLPEL_MV_STATS {
                        err_cost: 0,
                        distortion: 0,
                        sse: 0,
                    };
                    let mut bestsme = i32::MAX;
                    if cfg.sf_hash_max_8x8_intrabc_blocks == 0 || bsize as i32 <= BLOCK_8X8 as i32 {
                        bestsme = av1_intrabc_hash_search(
                            self.cpi,
                            xd,
                            &raw mut fullms_params,
                            &raw mut (*self.x).intrabc_hash_info,
                            &raw mut best_mv.as_fullmv,
                        );
                    }
                    if bestsme == i32::MAX || cfg.sf_intrabc_search_level == 0 {
                        let mut best_pixel_mv = int_mv { as_int: 0 };
                        let pixelsme = av1_full_pixel_search(
                            start_mv,
                            &raw mut fullms_params,
                            cfg.mv_step_param,
                            ptr::null_mut(),
                            &raw mut best_pixel_mv.as_fullmv,
                            &raw mut best_mv_stats,
                            ptr::null_mut(),
                        );
                        if pixelsme < bestsme {
                            bestsme = pixelsme;
                            best_mv = best_pixel_mv;
                        }
                    }
                    if bestsme != i32::MAX {
                        let dv = get_mv_from_fullmv(&best_mv.as_fullmv);
                        if av1_is_fullmv_in_range(
                            &raw const fullms_params.mv_limits,
                            get_fullmv_from_mv(&dv),
                        ) != 0
                            && av1_is_dv_valid(dv, cm, xd, mi_row, mi_col, bsize, cfg.mib_size_log2)
                                != 0
                        {
                            c_assert!(
                                (dv.col as i32 & 7) == 0,
                                c"(dv.col & 7) == 0",
                                c"upstream/aom/av1/encoder/rdopt.c",
                                3470,
                                c"rd_pick_intrabc_mode_sb"
                            );
                            c_assert!(
                                (dv.row as i32 & 7) == 0,
                                c"(dv.row & 7) == 0",
                                c"upstream/aom/av1/encoder/rdopt.c",
                                3471,
                                c"rd_pick_intrabc_mode_sb"
                            );
                            (*mbmi).palette_mode_info = PALETTE_MODE_INFO {
                                palette_colors: [0; 24],
                                palette_size: [0; 2],
                            };
                            (*mbmi).filter_intra_mode_info.use_filter_intra = 0;
                            (*mbmi).set_use_intrabc(1);
                            (*mbmi).mode = DC_PRED as PREDICTION_MODE;
                            (*mbmi).uv_mode = UV_DC_PRED as UV_PREDICTION_MODE;
                            (*mbmi).motion_mode = SIMPLE_TRANSLATION as MOTION_MODE;
                            (*mbmi).mv[0].as_mv = dv;
                            (*mbmi).interp_filters =
                                crate::av1::common::filter::av1_broadcast_interp_filter(BILINEAR);
                            (*mbmi).skip_txfm = 0;
                            av1_enc_build_inter_predictor(
                                cm,
                                xd,
                                mi_row,
                                mi_col,
                                ptr::null(),
                                bsize,
                                0,
                                cfg.num_planes - 1,
                            );
                            let rate_mv = av1_mv_bit_cost(
                                &dv,
                                &dv_ref.as_mv,
                                (*dv_costs).joint_mv.as_ptr(),
                                (*dv_costs).dv_costs.as_ptr(),
                                MV_COST_WEIGHT_SUB,
                            );
                            let rate_mode = (*self.x).mode_costs.intrabc_cost[1];
                            let mut rd_stats_yuv = core::ZERO_RD_STATS;
                            let mut rd_stats_y = core::ZERO_RD_STATS;
                            let mut rd_stats_uv = core::ZERO_RD_STATS;
                            if av1_txfm_search(
                                self.cpi,
                                self.x,
                                bsize,
                                &raw mut rd_stats_yuv,
                                &raw mut rd_stats_y,
                                &raw mut rd_stats_uv,
                                rate_mode + rate_mv,
                                i64::MAX,
                            ) != 0
                            {
                                rd_stats_yuv.rdcost =
                                    core::rdcost(rd_stats_yuv.rate, rd_stats_yuv.dist, blk.rdmult);
                                if rd_stats_yuv.rdcost < best_rd {
                                    best_rd = rd_stats_yuv.rdcost;
                                    best_mbmi = *mbmi;
                                    best_rdstats = rd_stats_yuv;
                                    if tx_map_len > 0 {
                                        best_tx_type_map.write_from_slice(slice::from_raw_parts(
                                            (*xd).tx_type_map,
                                            tx_map_len,
                                        ));
                                    }
                                }
                            }
                        }
                    }
                }
                dir += 1;
            }
            *mbmi = best_mbmi;
            *rd_stats = best_rdstats;
            let (buf, len) = best_tx_type_map.as_uninit_slice();
            let copy_len = num_4x4.min(len);
            if copy_len > 0 {
                ptr::copy_nonoverlapping(buf.as_ptr().cast::<u8>(), (*xd).tx_type_map, copy_len);
            }
            best_rd
        }
    }

    #[inline(always)]
    fn nn_predict_skip_intra(
        &self,
        is_sd: bool,
        qindex: i32,
        bd: i32,
        features: &mut [f32; 6],
    ) -> [f32; 2] {
        // SAFETY: `AV1_INTRAP_NN_CONFIG` and `AV1_INTRAP_HD_NN_CONFIG` are immutable `'static`
        // `NN_CONFIG` descriptors; `features` (6 `f32`) and `scores` (2 `f32`) match `num_inputs`
        // and `num_outputs`; `av1_nn_predict` RTCD pointer is initialized.
        unsafe {
            let ac_q = av1_ac_quant_QTX(qindex, 0, bd as aom_bit_depth_t) as i32;
            let ac_q_max = av1_ac_quant_QTX(255, 0, bd as aom_bit_depth_t) as i32;
            features[5] = (ac_q_max / ac_q) as f32;
            let nn_config: *const NN_CONFIG = if is_sd {
                &raw const AV1_INTRAP_NN_CONFIG.0
            } else {
                &raw const AV1_INTRAP_HD_NN_CONFIG.0
            };
            let mut scores = [0.0f32; 2];
            av1_nn_predict.expect("non-null function pointer")(
                features.as_mut_ptr(),
                nn_config,
                1,
                scores.as_mut_ptr(),
            );
            scores
        }
    }
}

// ---- OBMC target weighted prediction callbacks & helper ----

// SAFETY: caller (`foreach_overlappable_nb_above`) guarantees `xd` and `fun_ctxt` point to valid
// `MACROBLOCKD` and `calc_target_weighted_pred_ctxt`, `obmc_buffer.{wsrc,mask}` have at least
// `overlap * bw` initialized `i32` entries, `tmp` (or its `<< 1` HBD pointer) covers `overlap`
// rows at `tmp_stride` starting at `rel_mi_col * MI_SIZE`, and `mask1d` has `overlap` bytes.
#[inline]
unsafe extern "C-unwind" fn calc_target_weighted_pred_above(
    xd: *mut MACROBLOCKD,
    _rel_mi_row: i32,
    rel_mi_col: i32,
    op_mi_size: u8,
    _dir: i32,
    _nb_mi: *mut MB_MODE_INFO,
    fun_ctxt: *mut ::core::ffi::c_void,
    _num_planes: i32,
) {
    let ctxt = &*(fun_ctxt as *const calc_target_weighted_pred_ctxt);
    let bw = ((*xd).width as usize) << MI_SIZE_LOG2;
    let overlap = ctxt.overlap as usize;
    let col_off = (rel_mi_col * MI_SIZE) as usize;
    let op_width = (op_mi_size as usize) * (MI_SIZE as usize);
    let tmp_stride = ctxt.tmp_stride as isize;
    if overlap == 0 || op_width == 0 {
        return;
    }
    let mask1d = slice::from_raw_parts(av1_get_obmc_mask(ctxt.overlap), overlap);
    let wsrc_base = (*ctxt.obmc_buffer).wsrc.add(col_off);
    let mask_base = (*ctxt.obmc_buffer).mask.add(col_off);
    if is_cur_buf_hbd(xd) == 0 {
        let tmp_base = ctxt.tmp.add(col_off);
        for row in 0..overlap {
            let wsrc_row = slice::from_raw_parts_mut(wsrc_base.add(row * bw), op_width);
            let mask_row = slice::from_raw_parts_mut(mask_base.add(row * bw), op_width);
            let tmp_row =
                slice::from_raw_parts(tmp_base.offset(row as isize * tmp_stride), op_width);
            core::calc_target_weighted_pred_above_row_lbd(wsrc_row, mask_row, tmp_row, mask1d[row]);
        }
    } else {
        // Convert halved HBD pointer first before adding `col_off` in `u16` elements.
        let tmp16_base = (((ctxt.tmp as usize) << 1) as *const u16).add(col_off);
        for row in 0..overlap {
            let wsrc_row = slice::from_raw_parts_mut(wsrc_base.add(row * bw), op_width);
            let mask_row = slice::from_raw_parts_mut(mask_base.add(row * bw), op_width);
            let tmp_row =
                slice::from_raw_parts(tmp16_base.offset(row as isize * tmp_stride), op_width);
            core::calc_target_weighted_pred_above_row_hbd(wsrc_row, mask_row, tmp_row, mask1d[row]);
        }
    }
}

// SAFETY: caller (`foreach_overlappable_nb_left`) guarantees `xd` and `fun_ctxt` point to valid
// `MACROBLOCKD` and `calc_target_weighted_pred_ctxt`, `obmc_buffer.{wsrc,mask}` have initialized
// rows `rel_mi_row*MI_SIZE..rel_mi_row*MI_SIZE + op_mi_size*MI_SIZE` at stride `bw`, `tmp` (or
// its `<< 1` HBD pointer) covers those rows at `tmp_stride`, and `mask1d` has `overlap` bytes.
#[inline]
unsafe extern "C-unwind" fn calc_target_weighted_pred_left(
    xd: *mut MACROBLOCKD,
    rel_mi_row: i32,
    _rel_mi_col: i32,
    op_mi_size: u8,
    _dir: i32,
    _nb_mi: *mut MB_MODE_INFO,
    fun_ctxt: *mut ::core::ffi::c_void,
    _num_planes: i32,
) {
    let ctxt = &*(fun_ctxt as *const calc_target_weighted_pred_ctxt);
    let bw = ((*xd).width as usize) << MI_SIZE_LOG2;
    let overlap = ctxt.overlap as usize;
    let row_off = (rel_mi_row * MI_SIZE) as usize;
    let op_height = (op_mi_size as usize) * (MI_SIZE as usize);
    let tmp_stride = ctxt.tmp_stride as isize;
    if overlap == 0 || op_height == 0 {
        return;
    }
    let mask1d = slice::from_raw_parts(av1_get_obmc_mask(ctxt.overlap), overlap);
    let wsrc_base = (*ctxt.obmc_buffer).wsrc.add(row_off * bw);
    let mask_base = (*ctxt.obmc_buffer).mask.add(row_off * bw);
    if is_cur_buf_hbd(xd) == 0 {
        let tmp_base = ctxt.tmp.offset(row_off as isize * tmp_stride);
        for row in 0..op_height {
            let wsrc_row = slice::from_raw_parts_mut(wsrc_base.add(row * bw), overlap);
            let mask_row = slice::from_raw_parts_mut(mask_base.add(row * bw), overlap);
            let tmp_row =
                slice::from_raw_parts(tmp_base.offset(row as isize * tmp_stride), overlap);
            core::calc_target_weighted_pred_left_row_lbd(wsrc_row, mask_row, tmp_row, mask1d);
        }
    } else {
        let tmp16_base =
            (((ctxt.tmp as usize) << 1) as *const u16).offset(row_off as isize * tmp_stride);
        for row in 0..op_height {
            let wsrc_row = slice::from_raw_parts_mut(wsrc_base.add(row * bw), overlap);
            let mask_row = slice::from_raw_parts_mut(mask_base.add(row * bw), overlap);
            let tmp_row =
                slice::from_raw_parts(tmp16_base.offset(row as isize * tmp_stride), overlap);
            core::calc_target_weighted_pred_left_row_hbd(wsrc_row, mask_row, tmp_row, mask1d);
        }
    }
}

// SAFETY: caller guarantees `cm`, `x`, `xd` are valid, `(*x).obmc_buffer.{wsrc,mask}` point to
// at least `bw * bh` writable (possibly uninitialized) `i32` entries, `above`/`left` cover the
// OBMC neighbor predictions at `above_stride`/`left_stride`, and `(*x).plane[0].src` covers `bh`
// rows of `bw` samples at `(*x).plane[0].src.stride`.
#[inline]
unsafe fn calc_target_weighted_pred(
    cm: *const AV1_COMMON,
    x: *const MACROBLOCK,
    xd: *const MACROBLOCKD,
    above: *const u8,
    above_stride: i32,
    left: *const u8,
    left_stride: i32,
) {
    let bsize = (**(*xd).mi).bsize;
    let bw = ((*xd).width as usize) << MI_SIZE_LOG2;
    let bh = ((*xd).height as usize) << MI_SIZE_LOG2;
    let obmc_buffer = &raw const (*x).obmc_buffer;
    let mask_ptr = (*obmc_buffer).mask;
    let wsrc_ptr = (*obmc_buffer).wsrc;
    let is_hbd = is_cur_buf_hbd(xd) != 0;
    c_assert!(
        (*xd).plane[0].subsampling_x == 0,
        c"xd->plane[0].subsampling_x == 0",
        c"upstream/aom/av1/encoder/rdopt.c",
        6795,
        c"calc_target_weighted_pred"
    );
    c_assert!(
        (*xd).plane[0].subsampling_y == 0,
        c"xd->plane[0].subsampling_y == 0",
        c"upstream/aom/av1/encoder/rdopt.c",
        6796,
        c"calc_target_weighted_pred"
    );
    let total = bw * bh;
    if total > 0 {
        let wsrc_uninit = slice::from_raw_parts_mut(wsrc_ptr.cast::<MaybeUninit<i32>>(), total);
        let mask_uninit = slice::from_raw_parts_mut(mask_ptr.cast::<MaybeUninit<i32>>(), total);
        core::init_obmc_wsrc_mask(wsrc_uninit, mask_uninit);
    }
    if (*xd).up_available {
        let overlap = (block_size_high[bsize as usize] as i32)
            .min(block_size_high[BLOCK_64X64 as usize] as i32)
            >> 1;
        let mut ctxt = calc_target_weighted_pred_ctxt {
            obmc_buffer,
            tmp: above,
            tmp_stride: above_stride,
            overlap,
        };
        foreach_overlappable_nb_above(
            cm,
            xd as *mut MACROBLOCKD,
            max_neighbor_obmc[mi_size_wide_log2[bsize as usize] as usize],
            Some(calc_target_weighted_pred_above),
            &raw mut ctxt as *mut ::core::ffi::c_void,
        );
    }
    if total > 0 {
        let wsrc = slice::from_raw_parts_mut(wsrc_ptr, total);
        let mask = slice::from_raw_parts_mut(mask_ptr, total);
        core::scale_obmc_wsrc_mask(wsrc, mask);
    }
    if (*xd).left_available {
        let overlap = (block_size_wide[bsize as usize] as i32)
            .min(block_size_wide[BLOCK_64X64 as usize] as i32)
            >> 1;
        let mut ctxt = calc_target_weighted_pred_ctxt {
            obmc_buffer,
            tmp: left,
            tmp_stride: left_stride,
            overlap,
        };
        foreach_overlappable_nb_left(
            cm,
            xd as *mut MACROBLOCKD,
            max_neighbor_obmc[mi_size_high_log2[bsize as usize] as usize],
            Some(calc_target_weighted_pred_left),
            &raw mut ctxt as *mut ::core::ffi::c_void,
        );
    }
    if bw > 0 && bh > 0 {
        let src_stride = (*x).plane[0].src.stride as isize;
        if !is_hbd {
            let src_base = (*x).plane[0].src.buf;
            for row in 0..bh {
                let wsrc_row = slice::from_raw_parts_mut(wsrc_ptr.add(row * bw), bw);
                let src_row = slice::from_raw_parts(src_base.offset(row as isize * src_stride), bw);
                core::finalize_obmc_wsrc_row_lbd(wsrc_row, src_row);
            }
        } else {
            let src16_base = (((*x).plane[0].src.buf as usize) << 1) as *const u16;
            for row in 0..bh {
                let wsrc_row = slice::from_raw_parts_mut(wsrc_ptr.add(row * bw), bw);
                let src_row =
                    slice::from_raw_parts(src16_base.offset(row as isize * src_stride), bw);
                core::finalize_obmc_wsrc_row_hbd(wsrc_row, src_row);
            }
        }
    }
}

// ---- Public / crate-internal C-ABI boundary shims ----

#[inline]
pub(crate) extern "C-unwind" fn coded_to_superres_mi(mi_col: i32, denom: i32) -> i32 {
    core::coded_to_superres_mi(mi_col, denom)
}

#[inline]
pub(crate) extern "C-unwind" fn av1_encoder_get_relative_dist(a: i32, b: i32) -> i32 {
    core::encoder_get_relative_dist(a, b)
}

// SAFETY: caller guarantees `cpi` points to a valid `AV1_COMP`, `x` (when non-null) points to a
// valid `MACROBLOCK`, `ref_frame` points to 2 readable `MV_REFERENCE_FRAME` entries, and
// `ref_display_order_hint` points to 7 readable `u32` entries; only scalar fields are read from
// `cpi` via raw projections without creating a whole-struct `&AV1_COMP` borrow.
#[inline]
pub(crate) unsafe extern "C-unwind" fn prune_ref_by_selective_ref_frame(
    cpi: *const AV1_COMP,
    x: *const MACROBLOCK,
    ref_frame: *const MV_REFERENCE_FRAME,
    ref_display_order_hint: *const u32,
) -> i32 {
    let cfg = core::SelectiveRefFrameCfg {
        selective_ref_frame: (*cpi).sf.inter_sf.selective_ref_frame,
        prune_comp_ref_frames: (*cpi).sf.inter_sf.prune_comp_ref_frames,
        nearest_past_ref: (*cpi).ref_frame_dist_info.nearest_past_ref,
        nearest_future_ref: (*cpi).ref_frame_dist_info.nearest_future_ref,
        keep_comp_ref_frame_mask: (*cpi).keep_comp_ref_frame_mask,
    };
    let blk = if x.is_null() {
        None
    } else {
        Some(core::SelectiveRefFrameBlock {
            tpl_keep_ref_frame: (*x).tpl_keep_ref_frame,
            pred_mv_sad: (*x).pred_mv_sad,
            best_pred_mv_sad: (*x).best_pred_mv_sad,
        })
    };
    let rf = [*ref_frame, *ref_frame.add(1)];
    let hints = &*(ref_display_order_hint as *const [u32; 7]);
    core::prune_ref_by_selective_ref_frame(&cfg, blk.as_ref(), rf, hints)
}

// SAFETY: caller guarantees `mbmi_ext` points to a valid `MB_MODE_INFO_EXT`, `ref_frame_type < 29`,
// and `mbmi_ext_best` is valid for writes (it may point to uninitialized `MB_MODE_INFO_EXT_FRAME`
// storage, so fields are written individually via `ptr::write` without forming `&mut *mbmi_ext_best`).
#[inline]
pub(crate) unsafe extern "C-unwind" fn av1_copy_mbmi_ext_to_mbmi_ext_frame(
    mbmi_ext_best: *mut MB_MODE_INFO_EXT_FRAME,
    mbmi_ext: *const MB_MODE_INFO_EXT,
    ref_frame_type: u8,
) {
    let rft = ref_frame_type as usize;
    ptr::write(
        &raw mut (*mbmi_ext_best).ref_mv_stack,
        (*mbmi_ext).ref_mv_stack[rft],
    );
    ptr::write(&raw mut (*mbmi_ext_best).weight, (*mbmi_ext).weight[rft]);
    ptr::write(
        &raw mut (*mbmi_ext_best).mode_context,
        (*mbmi_ext).mode_context[rft],
    );
    ptr::write(
        &raw mut (*mbmi_ext_best).ref_mv_count,
        (*mbmi_ext).ref_mv_count[rft],
    );
    ptr::write(&raw mut (*mbmi_ext_best).global_mvs, (*mbmi_ext).global_mvs);
}

// SAFETY: caller guarantees `tile_data` points to exclusively accessible `TileDataEnc` storage
// (whose `inter_mode_rd_models` may be uninitialized; only the initialized accumulator fields are
// written via `ptr::write` without forming `&mut InterModeRdModel`).
pub unsafe extern "C-unwind" fn av1_inter_mode_data_init(tile_data: *mut TileDataEnc) {
    let base = (&raw mut (*tile_data).inter_mode_rd_models).cast::<InterModeRdModel>();
    for i in 0..BLOCK_SIZES_ALL as usize {
        let md = base.add(i);
        ptr::write(&raw mut (*md).ready, 0);
        ptr::write(&raw mut (*md).num, 0);
        ptr::write(&raw mut (*md).dist_sum, 0.0f64);
        ptr::write(&raw mut (*md).ld_sum, 0.0f64);
        ptr::write(&raw mut (*md).sse_sum, 0.0f64);
        ptr::write(&raw mut (*md).sse_sse_sum, 0.0f64);
        ptr::write(&raw mut (*md).sse_ld_sum, 0.0f64);
    }
}

// SAFETY: caller guarantees `tile_data` points to exclusively accessible `TileDataEnc` initialized
// by `av1_inter_mode_data_init`; mean/slope fields are only read when `ready != 0` and written via
// `ptr::write`, keeping partially initialized `ready == 0` models Miri-clean.
pub unsafe extern "C-unwind" fn av1_inter_mode_data_fit(tile_data: *mut TileDataEnc, _rdmult: i32) {
    let base = (&raw mut (*tile_data).inter_mode_rd_models).cast::<InterModeRdModel>();
    for bsize in 0..BLOCK_SIZES_ALL as usize {
        if core::inter_mode_data_block_idx(bsize as BLOCK_SIZE) == -1 {
            continue;
        }
        let md = base.add(bsize);
        let ready = (*md).ready;
        let num = (*md).num;
        if (ready == 0 && num < 200) || (ready == 1 && num < 64) {
            continue;
        }
        let prev_means = if ready == 0 {
            None
        } else {
            Some((
                (*md).dist_mean,
                (*md).ld_mean,
                (*md).sse_mean,
                (*md).sse_sse_mean,
                (*md).sse_ld_mean,
            ))
        };
        let fit = core::fit_inter_mode_rd_model(
            prev_means,
            num,
            (*md).dist_sum,
            (*md).ld_sum,
            (*md).sse_sum,
            (*md).sse_sse_sum,
            (*md).sse_ld_sum,
        );
        ptr::write(&raw mut (*md).dist_mean, fit.dist_mean);
        ptr::write(&raw mut (*md).ld_mean, fit.ld_mean);
        ptr::write(&raw mut (*md).sse_mean, fit.sse_mean);
        ptr::write(&raw mut (*md).sse_sse_mean, fit.sse_sse_mean);
        ptr::write(&raw mut (*md).sse_ld_mean, fit.sse_ld_mean);
        ptr::write(&raw mut (*md).a, fit.a);
        ptr::write(&raw mut (*md).b, fit.b);
        ptr::write(&raw mut (*md).ready, 1);
        ptr::write(&raw mut (*md).num, 0);
        ptr::write(&raw mut (*md).dist_sum, 0.0f64);
        ptr::write(&raw mut (*md).ld_sum, 0.0f64);
        ptr::write(&raw mut (*md).sse_sum, 0.0f64);
        ptr::write(&raw mut (*md).sse_sse_sum, 0.0f64);
        ptr::write(&raw mut (*md).sse_ld_sum, 0.0f64);
    }
}

// SAFETY: caller guarantees `width >= 1`, `height >= 1`, `stride >= width`, `diff` points to at
// least `(height - 1) * stride + width` readable `i16` values (with 16/32-byte alignment and
// SIMD padding when called through x86 SSE4.1/AVX2 or NEON RTCD dispatch), and `hcorr`/`vcorr`
// are valid for writes (possibly uninitialized).
pub unsafe extern "C-unwind" fn av1_get_horver_correlation_full_c(
    diff: *const i16,
    stride: i32,
    width: i32,
    height: i32,
    hcorr: *mut f32,
    vcorr: *mut f32,
) {
    let w = width as usize;
    let h = height as usize;
    let s = stride as usize;
    let len = (h - 1) * s + w;
    let slice = slice::from_raw_parts(diff, len);
    let (hc, vc) = core::get_horver_correlation_full(slice, s, w, h);
    ptr::write(hcorr, hc);
    ptr::write(vcorr, vc);
}

// SAFETY: caller guarantees `block_size >= 0`, when `block_size > 0` `coeff` and `dqcoeff` each
// point to `block_size` readable `tran_low_t` values (32-byte aligned and multiple of 16 when
// dispatched through x86 AVX2 / NEON RTCD), and `ssz` is valid for writes (possibly uninitialized).
pub unsafe extern "C-unwind" fn av1_block_error_c(
    coeff: *const tran_low_t,
    dqcoeff: *const tran_low_t,
    block_size: isize,
    ssz: *mut i64,
) -> i64 {
    let n = block_size.max(0) as usize;
    let (c, dq) = if n == 0 {
        (&[][..], &[][..])
    } else {
        (
            slice::from_raw_parts(coeff, n),
            slice::from_raw_parts(dqcoeff, n),
        )
    };
    let (err, sq) = core::block_error(c, dq);
    ptr::write(ssz, sq);
    err
}

// SAFETY: caller guarantees `block_size >= 0`, and when `block_size > 0` `coeff` and `dqcoeff`
// each point to `block_size` readable `i16` values (32-byte aligned and multiple of 16 when
// dispatched through x86 AVX2 / NEON RTCD).
pub unsafe extern "C-unwind" fn av1_block_error_lp_c(
    coeff: *const i16,
    dqcoeff: *const i16,
    block_size: isize,
) -> i64 {
    let n = block_size.max(0) as usize;
    let (c, dq) = if n == 0 {
        (&[][..], &[][..])
    } else {
        (
            slice::from_raw_parts(coeff, n),
            slice::from_raw_parts(dqcoeff, n),
        )
    };
    core::block_error_lp(c, dq)
}

// SAFETY: caller guarantees `block_size >= 0`, `bd >= 8`, when `block_size > 0` `coeff` and
// `dqcoeff` each point to `block_size` readable `tran_low_t` values (32-byte aligned when
// dispatched through x86 AVX2 / NEON RTCD), and `ssz` is valid for writes (possibly uninitialized).
pub unsafe extern "C-unwind" fn av1_highbd_block_error_c(
    coeff: *const tran_low_t,
    dqcoeff: *const tran_low_t,
    block_size: isize,
    ssz: *mut i64,
    bd: i32,
) -> i64 {
    let n = block_size.max(0) as usize;
    let (c, dq) = if n == 0 {
        (&[][..], &[][..])
    } else {
        (
            slice::from_raw_parts(coeff, n),
            slice::from_raw_parts(dqcoeff, n),
        )
    };
    let (err, sq) = core::highbd_block_error(c, dq, bd);
    ptr::write(ssz, sq);
    err
}

// SAFETY: caller guarantees `cpi` points to a valid `AV1_COMP` (read-only during tile encoding),
// `x`, `rd_cost`, and `ctx` point to valid, exclusively owned per-thread structs, and `bsize` is
// a valid `BLOCK_SIZE`.
pub unsafe extern "C-unwind" fn av1_rd_pick_intra_mode_sb(
    cpi: *const AV1_COMP,
    x: *mut macroblock,
    rd_cost: *mut RD_STATS,
    bsize: BLOCK_SIZE,
    ctx: *mut PICK_MODE_CONTEXT,
    best_rd: i64,
) {
    let mut ops = RawRdoptOps::new_const(cpi, ptr::null_mut(), x, ctx);
    let mut local_rd = *rd_cost;
    core::pick_intra_mode_sb(&mut ops, &mut local_rd, bsize, best_rd);
    ptr::write(rd_cost, local_rd);
}

// SAFETY: caller guarantees `cpi` points to a valid `AV1_COMP`, `tile_data`, `x`, `rd_cost`, and
// `ctx` point to valid per-thread/per-tile mutable structs not aliased by other tile threads, and
// `bsize` is a valid `BLOCK_SIZE`.
pub unsafe extern "C-unwind" fn av1_rd_pick_inter_mode(
    cpi: *mut AV1_COMP,
    tile_data: *mut TileDataEnc,
    x: *mut macroblock,
    rd_cost: *mut RD_STATS,
    bsize: BLOCK_SIZE,
    ctx: *mut PICK_MODE_CONTEXT,
    best_rd_so_far: i64,
) {
    let mut ops = RawRdoptOps::new_mut(cpi, tile_data, x, ctx);
    let mut local_rd = core::ZERO_RD_STATS;
    core::pick_inter_mode(&mut ops, &mut local_rd, bsize, best_rd_so_far);
    ptr::write(rd_cost, local_rd);
}

// SAFETY: caller guarantees `cpi` points to a valid `AV1_COMP`, `x`, `rd_cost`, and `ctx` point
// to valid per-thread mutable structs (`tile_data` is unused), and `bsize` is a valid `BLOCK_SIZE`.
pub unsafe extern "C-unwind" fn av1_rd_pick_inter_mode_sb_seg_skip(
    cpi: *const AV1_COMP,
    tile_data: *mut TileDataEnc,
    x: *mut MACROBLOCK,
    mi_row: i32,
    mi_col: i32,
    rd_cost: *mut RD_STATS,
    bsize: BLOCK_SIZE,
    ctx: *mut PICK_MODE_CONTEXT,
    best_rd_so_far: i64,
) {
    let mut ops = RawRdoptOps::new_const(cpi, tile_data, x, ctx);
    let mut local_rd = *rd_cost;
    core::pick_inter_mode_sb_seg_skip(
        &mut ops,
        mi_row,
        mi_col,
        &mut local_rd,
        bsize,
        best_rd_so_far,
    );
    ptr::write(rd_cost, local_rd);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::Aligned32;
    use ::core::mem::MaybeUninit;

    #[test]
    fn horver_correlation_constant_and_directional_patterns() {
        let mut buf = Aligned32([0i16; 64 * 16]);
        let stride = 64usize;

        // Constant block -> zero variance -> (1.0, 1.0).
        buf.0.fill(17);
        let (hc, vc) = core::get_horver_correlation_full(&buf.0[..7 * stride + 8], stride, 8, 8);
        assert_eq!(hc, 1.0);
        assert_eq!(vc, 1.0);

        // Horizontally constant, vertically alternating (+10, -10, ...) -> hcorr=1.0, vcorr clamped to 0.0.
        for r in 0..8 {
            let val = if r % 2 == 0 { 10i16 } else { -10i16 };
            for c in 0..8 {
                buf.0[r * stride + c] = val;
            }
        }
        let (hc2, vc2) = core::get_horver_correlation_full(&buf.0[..7 * stride + 8], stride, 8, 8);
        assert_eq!(hc2, 1.0);
        assert_eq!(vc2, 0.0);

        // Vertically constant, horizontally linear ramp 0..16 -> positive hcorr, vcorr=1.0.
        for r in 0..8 {
            for c in 0..16 {
                buf.0[r * stride + c] = (c as i16) * 4;
            }
        }
        let (hc3, vc3) =
            core::get_horver_correlation_full(&buf.0[..7 * stride + 16], stride, 16, 8);
        assert!((hc3 - 1.0).abs() < 1e-5);
        assert_eq!(vc3, 1.0);
    }

    #[test]
    fn block_error_variants_and_zero_length() {
        let mut coeff = Aligned32([0 as tran_low_t; 32]);
        let mut dqcoeff = Aligned32([0 as tran_low_t; 32]);
        for i in 0..32 {
            coeff.0[i] = ((i as i32) - 16) * 1000;
            dqcoeff.0[i] = ((i as i32) - 16) * 950;
        }
        assert_eq!(core::block_error(&[], &[]), (0, 0));
        assert_eq!(core::block_error_lp(&[], &[]), 0);
        assert_eq!(core::highbd_block_error(&[], &[], 10), (0, 0));

        let (err, sq) = core::block_error(&coeff.0, &dqcoeff.0);
        let mut exp_err = 0i64;
        let mut exp_sq = 0i64;
        for i in 0..32 {
            let c = i64::from(coeff.0[i]);
            let d = c - i64::from(dqcoeff.0[i]);
            exp_err += d * d;
            exp_sq += c * c;
        }
        assert_eq!(err, exp_err);
        assert_eq!(sq, exp_sq);

        // High bit depth 10-bit (shift = 4, rounding = 8) and 12-bit (shift = 8, rounding = 128).
        let (err10, sq10) = core::highbd_block_error(&coeff.0, &dqcoeff.0, 10);
        assert_eq!(err10, (exp_err + 8) >> 4);
        assert_eq!(sq10, (exp_sq + 8) >> 4);

        let (err12, sq12) = core::highbd_block_error(&coeff.0, &dqcoeff.0, 12);
        assert_eq!(err12, (exp_err + 128) >> 8);
        assert_eq!(sq12, (exp_sq + 128) >> 8);

        // LP variant with extreme i16 endpoints (no i32 overflow).
        let mut lp_c = Aligned32([0i16; 32]);
        let mut lp_dq = Aligned32([0i16; 32]);
        lp_c.0[0] = i16::MAX;
        lp_dq.0[0] = i16::MIN;
        let lp_err = core::block_error_lp(&lp_c.0, &lp_dq.0);
        let extreme_diff = i64::from(i16::MAX) - i64::from(i16::MIN);
        assert_eq!(lp_err, extreme_diff * extreme_diff);
    }

    #[test]
    fn inter_mode_rd_model_init_fit_and_est_on_uninit_tile_data() {
        let mut tile = MaybeUninit::<TileDataEnc>::uninit();
        let tile_ptr = tile.as_mut_ptr();
        // SAFETY: `tile_ptr` points to exclusive uninitialized `TileDataEnc` storage;
        // `av1_inter_mode_data_init` initializes accumulator fields via `ptr::write` only.
        unsafe {
            av1_inter_mode_data_init(tile_ptr);
            let md = (&raw mut (*tile_ptr).inter_mode_rd_models)
                .cast::<InterModeRdModel>()
                .add(BLOCK_16X16 as usize);
            assert_eq!((*md).ready, 0);
            assert_eq!((*md).num, 0);

            // Fitting with fewer than 200 samples must leave `ready == 0` without reading uninit means.
            av1_inter_mode_data_fit(tile_ptr, 100);
            assert_eq!((*md).ready, 0);

            // Push 200 linear samples: ld = 0.01 * sse + 2.0, dist = 100.0.
            for k in 0..200 {
                let sse = (k as f64 + 1.0) * 10.0;
                let ld = 0.01 * sse + 2.0;
                (*md).dist_sum += 100.0;
                (*md).ld_sum += ld;
                (*md).sse_sum += sse;
                (*md).sse_sse_sum += sse * sse;
                (*md).sse_ld_sum += sse * ld;
                (*md).num += 1;
            }
            av1_inter_mode_data_fit(tile_ptr, 100);
            assert_eq!((*md).ready, 1);
            assert_eq!((*md).num, 0);
            assert!(((*md).dist_mean - 100.0).abs() < 1e-6);
            assert!(((*md).a - 0.01).abs() < 1e-6);
            assert!(((*md).b - 2.0).abs() < 1e-5);

            // Exercise `core::est_rate_dist`: below dist_mean, normal, and flat slope.
            assert_eq!(
                core::est_rate_dist((*md).dist_mean, (*md).a, (*md).b, 50),
                (0, 50)
            );
            let (rate, dist) = core::est_rate_dist((*md).dist_mean, (*md).a, (*md).b, 500);
            assert_eq!(dist, 100);
            assert_eq!(
                rate,
                ((500.0f64 - 100.0) / (0.01 * 500.0 + 2.0)).round() as i32
            );
            let (cap_rate, _) = core::est_rate_dist(10.0, 0.0, 0.0, 500);
            assert_eq!(cap_rate, i32::MAX / 2);

            // Push 64 more samples to test the `ready == 1` moving-average update path.
            for k in 0..64 {
                let sse = (k as f64 + 1.0) * 10.0;
                let ld = 0.02 * sse + 4.0;
                (*md).dist_sum += 200.0;
                (*md).ld_sum += ld;
                (*md).sse_sum += sse;
                (*md).sse_sse_sum += sse * sse;
                (*md).sse_ld_sum += sse * ld;
                (*md).num += 1;
            }
            av1_inter_mode_data_fit(tile_ptr, 100);
            assert_eq!((*md).ready, 1);
            assert_eq!((*md).num, 0);
            assert!(((*md).dist_mean - 125.0).abs() < 1e-6);
        }
    }

    #[test]
    fn copy_mbmi_ext_to_frame_leaves_cb_offset_uninit_safe() {
        // SAFETY: `MB_MODE_INFO_EXT` is plain-old-data; zero-initializing it is valid.
        let mut src: MB_MODE_INFO_EXT = unsafe { ::core::mem::zeroed() };
        src.ref_mv_count[5] = 3;
        src.mode_context[5] = 0x1234;
        src.weight[5][0] = 640;
        src.ref_mv_stack[5][0].this_mv.as_int = 0x0010_0020;
        src.global_mvs[LAST_FRAME as usize].as_int = 0x0004_0008;

        let mut dst = MaybeUninit::<MB_MODE_INFO_EXT_FRAME>::uninit();
        let dst_ptr = dst.as_mut_ptr();
        // SAFETY: `src` is initialized and `dst_ptr` is valid for per-field `ptr::write`.
        unsafe {
            av1_copy_mbmi_ext_to_mbmi_ext_frame(dst_ptr, &raw const src, 5);
            assert_eq!(ptr::read(&raw const (*dst_ptr).ref_mv_count), 3);
            assert_eq!(ptr::read(&raw const (*dst_ptr).mode_context), 0x1234);
            assert_eq!(ptr::read(&raw const (*dst_ptr).weight)[0], 640);
            assert_eq!(
                mv_bits(ptr::read(&raw const (*dst_ptr).ref_mv_stack)[0].this_mv).0,
                0x0010_0020
            );
            assert_eq!(
                mv_bits(ptr::read(&raw const (*dst_ptr).global_mvs)[LAST_FRAME as usize]).0,
                0x0004_0008
            );
        }
    }

    #[test]
    fn selective_ref_frame_pruning_rules() {
        // Order hints indexed by (ref - LAST_FRAME):
        // LAST=10, LAST2=5, LAST3=4, GOLDEN=7, BWDREF=12, ALTREF2=13, ALTREF=14.
        // LAST3 (4) and LAST2 (5) are strictly older than GOLDEN (7).
        let hints = [10u32, 5, 4, 7, 12, 13, 14];
        let mut cfg = core::SelectiveRefFrameCfg {
            selective_ref_frame: 0,
            prune_comp_ref_frames: 0,
            nearest_past_ref: LAST_FRAME as i8,
            nearest_future_ref: BWDREF_FRAME as i8,
            keep_comp_ref_frame_mask: 0,
        };
        assert_eq!(
            core::prune_ref_by_selective_ref_frame(
                &cfg,
                None,
                [
                    LAST3_FRAME as MV_REFERENCE_FRAME,
                    NONE_FRAME as MV_REFERENCE_FRAME
                ],
                &hints,
            ),
            0
        );

        // Level 1 keeps single-ref LAST3, but prunes compound LAST3 when older than GOLDEN.
        cfg.selective_ref_frame = 1;
        assert_eq!(
            core::prune_ref_by_selective_ref_frame(
                &cfg,
                None,
                [
                    LAST3_FRAME as MV_REFERENCE_FRAME,
                    NONE_FRAME as MV_REFERENCE_FRAME
                ],
                &hints,
            ),
            0
        );
        assert_eq!(
            core::prune_ref_by_selective_ref_frame(
                &cfg,
                None,
                [
                    LAST3_FRAME as MV_REFERENCE_FRAME,
                    ALTREF_FRAME as MV_REFERENCE_FRAME
                ],
                &hints,
            ),
            1
        );

        // Level 2 prunes single-ref LAST3 when older than GOLDEN.
        cfg.selective_ref_frame = 2;
        assert_eq!(
            core::prune_ref_by_selective_ref_frame(
                &cfg,
                None,
                [
                    LAST3_FRAME as MV_REFERENCE_FRAME,
                    NONE_FRAME as MV_REFERENCE_FRAME
                ],
                &hints,
            ),
            1
        );

        // Compound pruning by `prune_comp_ref_frames` keeps closest past+future and best SAD pair.
        cfg.selective_ref_frame = 1;
        cfg.prune_comp_ref_frames = 1;
        let mut blk = core::SelectiveRefFrameBlock {
            tpl_keep_ref_frame: [0; 8],
            pred_mv_sad: [i32::MAX; 8],
            best_pred_mv_sad: [100, 120],
        };
        // Closest pair (LAST + BWDREF) is kept even without best SAD.
        assert_eq!(
            core::prune_ref_by_selective_ref_frame(
                &cfg,
                Some(&blk),
                [
                    LAST_FRAME as MV_REFERENCE_FRAME,
                    BWDREF_FRAME as MV_REFERENCE_FRAME
                ],
                &hints,
            ),
            0
        );
        // Non-closest pair (GOLDEN + ALTREF) is pruned unless its pred_mv_sad matches best.
        assert_eq!(
            core::prune_ref_by_selective_ref_frame(
                &cfg,
                Some(&blk),
                [
                    GOLDEN_FRAME as MV_REFERENCE_FRAME,
                    ALTREF_FRAME as MV_REFERENCE_FRAME
                ],
                &hints,
            ),
            1
        );
        blk.pred_mv_sad[GOLDEN_FRAME as usize] = 100;
        blk.pred_mv_sad[ALTREF_FRAME as usize] = 120;
        assert_eq!(
            core::prune_ref_by_selective_ref_frame(
                &cfg,
                Some(&blk),
                [
                    GOLDEN_FRAME as MV_REFERENCE_FRAME,
                    ALTREF_FRAME as MV_REFERENCE_FRAME
                ],
                &hints,
            ),
            0
        );
    }

    #[test]
    fn pure_core_rd_helpers_and_obmc_loops() {
        assert_eq!(coded_to_superres_mi(4, 8), 4);
        assert_eq!(coded_to_superres_mi(4, 16), 8);
        assert_eq!(av1_encoder_get_relative_dist(15, 10), 5);
        assert_eq!(av1_encoder_get_relative_dist(10, 15), -5);

        // Mode index mapping.
        assert_eq!(
            i32::from(core::get_prediction_mode_idx(
                DC_PRED as PREDICTION_MODE,
                INTRA_FRAME as MV_REFERENCE_FRAME,
                NONE_FRAME as MV_REFERENCE_FRAME,
            )),
            THR_DC as i32
        );
        assert_eq!(
            i32::from(core::get_prediction_mode_idx(
                NEARESTMV as PREDICTION_MODE,
                LAST_FRAME as MV_REFERENCE_FRAME,
                NONE_FRAME as MV_REFERENCE_FRAME,
            )),
            THR_NEARESTMV as i32
        );

        // Winner candidate insertion keeps sorted ascending RD cost and caps at max.
        let mut cands = [core::ZERO_MOTION_MODE_CAND; 10];
        let mut num = 0i32;
        let mbmi = core::ZERO_MOTION_MODE_CAND.mbmi;
        let mut scratch = core::ZERO_MOTION_MODE_CAND;
        for &rd in &[500i64, 200, 350, 100] {
            core::handle_winner_cand(&mbmi, &mut cands, &mut num, 3, rd, &mut scratch, 0);
        }
        assert_eq!(num, 3);
        assert_eq!(
            [cands[0].rd_cost, cands[1].rd_cost, cands[2].rd_cost],
            [100, 200, 350]
        );

        // Skip-mask, top-ref, and SSE/IFS heuristics.
        let mut mask_all = mode_skip_mask_t {
            pred_modes: [0; 8],
            ref_combo: [[false; 9]; 8],
        };
        core::default_skip_mask(&mut mask_all, REF_SET_FULL);
        assert!(!core::mask_says_skip(
            &mask_all,
            [
                LAST_FRAME as MV_REFERENCE_FRAME,
                NONE_FRAME as MV_REFERENCE_FRAME
            ],
            NEARESTMV as PREDICTION_MODE,
        ));
        let mut mask_reduced = mode_skip_mask_t {
            pred_modes: [0; 8],
            ref_combo: [[false; 9]; 8],
        };
        core::default_skip_mask(&mut mask_reduced, REF_SET_REDUCED);
        assert!(!core::mask_says_skip(
            &mask_reduced,
            [
                LAST_FRAME as MV_REFERENCE_FRAME,
                NONE_FRAME as MV_REFERENCE_FRAME
            ],
            NEARESTMV as PREDICTION_MODE,
        ));

        let mut rd_arr = [i64::MAX; 8];
        rd_arr[LAST_FRAME as usize] = 1000;
        rd_arr[GOLDEN_FRAME as usize] = 800;
        rd_arr[ALTREF_FRAME as usize] = 900;
        core::find_top_ref(&mut rd_arr);
        assert!(rd_arr[GOLDEN_FRAME as usize] <= rd_arr[LAST_FRAME as usize]);
        assert!(core::should_skip_newmv_by_sse(1, BLOCK_16X16, 50, 100));
        assert!(!core::should_skip_newmv_by_sse(0, BLOCK_16X16, 50, 100));
        assert!(core::skip_interp_filter_search(
            GOOD as MODE,
            SINGLE_REFERENCE as REFERENCE_MODE,
            1,
            0,
            true
        ));
        assert!(!core::skip_interp_filter_search(
            GOOD as MODE,
            SINGLE_REFERENCE as REFERENCE_MODE,
            1,
            0,
            false
        ));
        assert!(core::skip_interp_filter_search(
            REALTIME as MODE,
            SINGLE_REFERENCE as REFERENCE_MODE,
            0,
            1,
            false
        ));

        // Prune ref_mv_idx search on close MVs.
        let mut save_mv = [[int_mv {
            as_int: INVALID_MV as u32,
        }; 2]; 2];
        let mut mv_mbmi = core::ZERO_MOTION_MODE_CAND.mbmi;
        mv_mbmi.mode = NEARESTMV as PREDICTION_MODE;
        mv_mbmi.ref_frame = [
            LAST_FRAME as MV_REFERENCE_FRAME,
            NONE_FRAME as MV_REFERENCE_FRAME,
        ];
        mv_mbmi.mv[0] = int_mv {
            as_mv: MV { row: 16, col: -8 },
        };
        assert!(!core::prune_ref_mv_idx_search(
            0,
            -1,
            &mut save_mv,
            &mv_mbmi,
            1
        ));
        assert!(core::prune_ref_mv_idx_search(
            1,
            -1,
            &mut save_mv,
            &mv_mbmi,
            1
        ));
        assert!(!core::prune_ref_mv_idx_search(
            1,
            0,
            &mut save_mv,
            &mv_mbmi,
            1
        ));
        mv_mbmi.mv[0] = int_mv {
            as_mv: MV { row: 100, col: -8 },
        };
        assert!(!core::prune_ref_mv_idx_search(
            1,
            -1,
            &mut save_mv,
            &mv_mbmi,
            1
        ));

        // Deterministic RD/idx sort breaks equal-RD ties by idx.
        let mut pairs = [
            RdIdxPair { rd: 40, idx: 3 },
            RdIdxPair { rd: 20, idx: 2 },
            RdIdxPair { rd: 20, idx: 0 },
            RdIdxPair { rd: 20, idx: 1 },
        ];
        core::sort_initialized_rd_idx_pairs(&mut pairs);
        assert_eq!(
            [
                (pairs[0].rd, pairs[0].idx),
                (pairs[1].rd, pairs[1].idx),
                (pairs[2].rd, pairs[2].idx),
                (pairs[3].rd, pairs[3].idx)
            ],
            [(20, 0), (20, 1), (20, 2), (40, 3)]
        );

        // TPL cost calculation preserves upstream `-1` initial accumulator semantics.
        let tpl_inter = [100i64; 16];
        let tpl_intra = [200i64; 16];
        let mut inter_cost = -1i64;
        let mut intra_cost = -1i64;
        core::calculate_cost_from_tpl_data(
            BLOCK_64X64,
            16,
            16,
            4,
            &tpl_inter,
            &tpl_intra,
            BLOCK_32X32,
            0,
            0,
            &mut inter_cost,
            &mut intra_cost,
        );
        assert_eq!(inter_cost, (4 * 100 - 1) / 4);
        assert_eq!(intra_cost, (4 * 200 - 1) / 4);

        // IntraBC MV limits for above and left directions.
        let tile = TileInfo {
            mi_row_start: 0,
            mi_row_end: 64,
            mi_col_start: 0,
            mi_col_end: 64,
            tile_row: 0,
            tile_col: 0,
        };
        let above_lim =
            core::compute_intrabc_mv_limits(IBC_MOTION_ABOVE, &tile, 16, 16, 1, 1, 16, 16, 16);
        assert_eq!(above_lim.row_max, -16);
        let left_lim =
            core::compute_intrabc_mv_limits(IBC_MOTION_LEFT, &tile, 16, 16, 1, 1, 16, 16, 16);
        assert_eq!(left_lim.col_max, -16);

        // OBMC pure weighted prediction pipeline (uninit init -> above -> scale -> left -> finalize).
        let mut wsrc_uninit = [MaybeUninit::<i32>::uninit(); 16];
        let mut mask_uninit = [MaybeUninit::<i32>::uninit(); 16];
        core::init_obmc_wsrc_mask(&mut wsrc_uninit, &mut mask_uninit);
        // SAFETY: `init_obmc_wsrc_mask` initialized every slot in both arrays.
        let mut wsrc: [i32; 16] = unsafe { wsrc_uninit.map(|v| v.assume_init()) };
        let mut mask: [i32; 16] = unsafe { mask_uninit.map(|v| v.assume_init()) };
        assert_eq!(wsrc, [0; 16]);
        assert_eq!(mask, [AOM_BLEND_A64_MAX_ALPHA; 16]);

        let tmp_lbd = [100u8; 4];
        core::calc_target_weighted_pred_above_row_lbd(
            &mut wsrc[0..4],
            &mut mask[0..4],
            &tmp_lbd,
            45,
        );
        assert_eq!(wsrc[0], (64 - 45) * 100);
        assert_eq!(mask[0], 45);

        core::scale_obmc_wsrc_mask(&mut wsrc, &mut mask);
        assert_eq!(wsrc[0], (64 - 45) * 100 * 64);
        assert_eq!(mask[0], 45 * 64);

        let mask1d = [45u8, 57, 62, 64];
        let tmp_hbd = [200u16; 4];
        core::calc_target_weighted_pred_left_row_hbd(
            &mut wsrc[0..4],
            &mut mask[0..4],
            &tmp_hbd,
            &mask1d,
        );
        assert_eq!(mask[0], 45 * 45);

        let src_lbd = [128u8; 4];
        let before = wsrc[0];
        core::finalize_obmc_wsrc_row_lbd(&mut wsrc[0..4], &src_lbd);
        assert_eq!(wsrc[0], 128 * 64 * 64 - before);
    }

    struct MockBuildCurMvOps {
        mbmi_ext: MB_MODE_INFO_EXT,
        max_abs_row: i16,
    }

    impl core::RdoptOps for MockBuildCurMvOps {
        fn with_mbmi_ext<R>(&self, f: impl FnOnce(&MB_MODE_INFO_EXT) -> R) -> R {
            f(&self.mbmi_ext)
        }
        fn mv_op(&self, op: core::MvOp<'_>) -> core::MvOpResult {
            match op {
                core::MvOp::ClampAndCheck(mv, _, _) => {
                    let m = mv_bits(mv).1;
                    let in_range = m.row.abs() <= self.max_abs_row;
                    core::MvOpResult::Clamped(mv, in_range)
                }
                _ => unreachable!(),
            }
        }
        fn frame_config(&self, _: BLOCK_SIZE) -> core::FrameConfig {
            unreachable!()
        }
        fn block_ctx(&self) -> core::BlockContext {
            unreachable!()
        }
        fn read_mbmi(&self) -> MB_MODE_INFO {
            unreachable!()
        }
        fn write_mbmi(&mut self, _: &MB_MODE_INFO) {
            unreachable!()
        }
        fn tx_map_op(&mut self, _: core::TxMapOp<'_>) {
            unreachable!()
        }
        fn with_mode_costs<R>(&self, _: impl FnOnce(&ModeCosts) -> R) -> R {
            unreachable!()
        }
        fn query_i32(&self, _: core::RdoptQuery) -> i32 {
            unreachable!()
        }
        fn mbmi_rate_query(&self, _: core::MbmiRateQuery<'_>) -> f64 {
            unreachable!()
        }
        fn read_x_pred_info(
            &self,
        ) -> (
            core::SelectiveRefFrameBlock,
            Option<MB_MODE_INFO>,
            Option<MB_MODE_INFO>,
            Option<MB_MODE_INFO>,
        ) {
            unreachable!()
        }
        fn read_xd_bufs(&self) -> (BUFFER_SET, *mut u8) {
            unreachable!()
        }
        fn read_search_state_threshes(&self, _: u8, _: BLOCK_SIZE) -> ([i32; 169], [i32; 169]) {
            unreachable!()
        }
        fn update_x_state(&mut self, _: core::XStateUpdate) {
            unreachable!()
        }
        fn ref_frame_cost_ctxs(&self) -> core::RefFrameCostCtxs {
            unreachable!()
        }
        fn pred_op(&mut self, _: core::PredOp<'_>) {
            unreachable!()
        }
        fn warp_op(&mut self, _: core::WarpOp<'_>) -> core::WarpOpResult {
            unreachable!()
        }
        fn inter_modes_op(&mut self, _: core::InterModesOp<'_>) -> core::InterModesResult {
            unreachable!()
        }
        fn winner_ctx_op(&mut self, _: core::WinnerCtxOp<'_>) -> Option<core::WinnerModeEntry> {
            unreachable!()
        }
        fn distortion_op(&mut self, _: core::DistortionOp<'_>) -> core::DistortionResult {
            unreachable!()
        }
        fn tpl_nb_op(&self, _: core::TplNbOp<'_>) -> (bool, bool) {
            unreachable!()
        }
        fn intra_op(&mut self, _: core::IntraOp<'_>) -> core::IntraOpResult {
            unreachable!()
        }
        fn single_motion_search(
            &mut self,
            _: BLOCK_SIZE,
            _: i32,
            _: &mut i32,
            _: i32,
            _: Option<&mut [inter_mode_info; 3]>,
            _: &mut int_mv,
            _: Option<(
                &mut HandleInterModeArgs,
                &mut InterModeSearchState,
                &mut [INTERINTRA_MODE; 8],
            )>,
        ) {
            unreachable!()
        }
        fn handle_inter_intra_mode(
            &mut self,
            _: BLOCK_SIZE,
            _: &mut HandleInterModeArgs,
            _: &mut InterModeSearchState,
            _: &mut [INTERINTRA_MODE; 8],
            _: i64,
            _: &mut i32,
            _: &mut i32,
            _: &BUFFER_SET,
        ) -> i32 {
            unreachable!()
        }
        fn compound_type_rd(
            &mut self,
            _: &mut HandleInterModeArgs,
            _: &mut InterModeSearchState,
            _: &mut [INTERINTRA_MODE; 8],
            _: BLOCK_SIZE,
            _: &mut [int_mv; 2],
            _: i32,
            _: i32,
            _: &BUFFER_SET,
            _: &BUFFER_SET,
            _: &mut i32,
            _: &mut i64,
            _: &mut RD_STATS,
            _: i64,
            _: i64,
            _: &mut i32,
            _: i64,
        ) -> i32 {
            unreachable!()
        }
        fn interpolation_filter_search(
            &mut self,
            _: BLOCK_SIZE,
            _: &BUFFER_SET,
            _: &BUFFER_SET,
            _: &mut i64,
            _: &mut i32,
            _: &mut i32,
            _: &mut HandleInterModeArgs,
            _: &mut InterModeSearchState,
            _: &mut [INTERINTRA_MODE; 8],
            _: i64,
        ) -> i64 {
            unreachable!()
        }
        fn txfm_search(
            &mut self,
            _: BLOCK_SIZE,
            _: &mut RD_STATS,
            _: &mut RD_STATS,
            _: &mut RD_STATS,
            _: i32,
            _: i64,
        ) -> bool {
            unreachable!()
        }
        fn fast_interp_search_exec(
            &mut self,
            _: i32,
            _: i32,
            _: BLOCK_SIZE,
            _: bool,
            _: bool,
            _: InterpFilter,
            _: bool,
            _: i32,
            _: i32,
        ) -> bool {
            unreachable!()
        }
        fn refine_winner_yrd_and_uvrd(
            &mut self,
            _: BLOCK_SIZE,
            _: bool,
            _: bool,
            _: i32,
            _: &mut RD_STATS,
            _: &mut RD_STATS,
        ) {
            unreachable!()
        }
        fn setup_ref_mvs(
            &mut self,
            _: MV_REFERENCE_FRAME,
            _: BLOCK_SIZE,
            _: Option<&mut [[buf_2d; 3]; 8]>,
        ) {
            unreachable!()
        }
        fn intrabc_search_and_eval(
            &mut self,
            _: BLOCK_SIZE,
            _: i64,
            _: &mut RD_STATS,
            _: &core::FrameConfig,
            _: &core::BlockContext,
        ) -> i64 {
            unreachable!()
        }
        fn nn_predict_skip_intra(&self, _: bool, _: i32, _: i32, _: &mut [f32; 6]) -> [f32; 2] {
            unreachable!()
        }
    }

    #[test]
    fn build_cur_mv_matches_upstream_last_ref_overwrite() {
        // SAFETY: `MB_MODE_INFO_EXT` is plain-old-data; zero-initializing it is valid.
        let mut ext: MB_MODE_INFO_EXT = unsafe { ::core::mem::zeroed() };
        let comp_refs = [
            LAST_FRAME as MV_REFERENCE_FRAME,
            ALTREF_FRAME as MV_REFERENCE_FRAME,
        ];
        let rft = core::ref_frame_type(comp_refs) as usize;
        ext.ref_mv_count[rft] = 2;
        // Ref 0 MV is out of range (row = 500 > 100), ref 1 MV is in range (row = 16 <= 100).
        ext.ref_mv_stack[rft][0].this_mv = int_mv {
            as_mv: MV { row: 500, col: 0 },
        };
        ext.ref_mv_stack[rft][0].comp_mv = int_mv {
            as_mv: MV { row: 16, col: 8 },
        };

        let ops = MockBuildCurMvOps {
            mbmi_ext: ext,
            max_abs_row: 100,
        };
        let mut mbmi = core::ZERO_MOTION_MODE_CAND.mbmi;
        mbmi.ref_frame = comp_refs;
        mbmi.set_ref_mv_idx(0);

        // Compound NEAREST_NEARESTMV: ref 0 out of range, ref 1 in range -> upstream returns true.
        let mut cur_mv = [int_mv { as_int: 0 }; 2];
        assert!(core::build_cur_mv(
            &ops,
            true,
            false,
            &mbmi,
            &mut cur_mv,
            NEAREST_NEARESTMV as PREDICTION_MODE,
            0,
        ));
        assert_eq!(mv_bits(cur_mv[0]).1.row, 500);
        assert_eq!(mv_bits(cur_mv[1]).1.row, 16);

        // Compound NEAREST_NEWMV: ref 0 out of range, ref 1 is NEWMV -> upstream overwrites ret = true.
        let mut cur_mv_new = [int_mv { as_int: 0 }; 2];
        assert!(core::build_cur_mv(
            &ops,
            true,
            false,
            &mbmi,
            &mut cur_mv_new,
            NEAREST_NEWMV as PREDICTION_MODE,
            0,
        ));
        assert_eq!(mv_bits(cur_mv_new[1]).1.row, 16);

        // Compound NEAREST_NEARESTMV: ref 0 in range, ref 1 out of range -> returns false.
        let mut ext_rev = ext;
        ext_rev.ref_mv_stack[rft][0].this_mv = int_mv {
            as_mv: MV { row: 16, col: 0 },
        };
        ext_rev.ref_mv_stack[rft][0].comp_mv = int_mv {
            as_mv: MV { row: 500, col: 8 },
        };
        let ops_rev = MockBuildCurMvOps {
            mbmi_ext: ext_rev,
            max_abs_row: 100,
        };
        assert!(!core::build_cur_mv(
            &ops_rev,
            true,
            false,
            &mbmi,
            &mut cur_mv,
            NEAREST_NEARESTMV as PREDICTION_MODE,
            0,
        ));

        // Single-ref NEARESTMV out of range -> returns false.
        let single_refs = [
            LAST_FRAME as MV_REFERENCE_FRAME,
            NONE_FRAME as MV_REFERENCE_FRAME,
        ];
        let single_rft = core::ref_frame_type(single_refs) as usize;
        let mut ext_single = ext;
        ext_single.ref_mv_count[single_rft] = 1;
        ext_single.ref_mv_stack[single_rft][0].this_mv = int_mv {
            as_mv: MV { row: 500, col: 0 },
        };
        let ops_single = MockBuildCurMvOps {
            mbmi_ext: ext_single,
            max_abs_row: 100,
        };
        mbmi.ref_frame = single_refs;
        assert!(!core::build_cur_mv(
            &ops_single,
            true,
            false,
            &mbmi,
            &mut cur_mv,
            NEARESTMV as PREDICTION_MODE,
            0,
        ));
    }

    #[cfg(all(not(miri), feature = "encode", feature = "decode"))]
    #[test]
    fn multiframe_inter_encode_decode_round_trip() {
        use crate::{
            DecodeConfig, Decoder, EncodeConfig, EncodeFlags, Encoder, EncoderControl, Frame,
            Packet, PixelFormat, RateControlMode, Usage,
        };

        let mut cfg = EncodeConfig::default_for(Usage::GoodQuality).unwrap();
        cfg.set_size(64, 64)
            .set_threads(1)
            .set_lag_in_frames(25)
            .set_end_usage(RateControlMode::Q);

        let mut enc = Encoder::open(&cfg).unwrap();
        enc.set_control(EncoderControl::CpuUsed(6)).unwrap();
        enc.set_control(EncoderControl::CqLevel(32)).unwrap();
        enc.set_control(EncoderControl::EnableQm(true)).unwrap();
        enc.set_option("max-reference-frames", "3").unwrap();

        let mut packets_out: Vec<Vec<u8>> = Vec::new();
        let u_plane = vec![128u8; 32 * 32];
        let v_plane = vec![128u8; 32 * 32];
        let mut y_plane = vec![0u8; 64 * 64];

        for f in 0..10u64 {
            let shift_x = (f as usize) * 3;
            let shift_y = (f as usize) * 2;
            for r in 0..64usize {
                for c in 0..64usize {
                    let xr = (r + shift_y) % 64;
                    let xc = (c + shift_x) % 64;
                    let block = if ((xr / 8) + (xc / 8)) % 2 == 0 {
                        40
                    } else {
                        0
                    };
                    y_plane[r * 64 + c] = (24 + (xr * 2 + xc) % 160 + block) as u8;
                }
            }
            let frame = Frame::from_u8(
                64,
                64,
                PixelFormat::I420,
                [&y_plane, &u_plane, &v_plane],
                [64, 32, 32],
            )
            .unwrap();
            let mut pkts = enc.encode(&frame, f as i64, 1, EncodeFlags::NONE).unwrap();
            while let Some(pkt) = pkts.next_packet() {
                if let Packet::Frame(frame_pkt) = pkt {
                    packets_out.push(frame_pkt.data.to_vec());
                }
            }
        }
        loop {
            let mut got_packet = false;
            let mut pkts = enc.flush(0, 0, EncodeFlags::NONE).unwrap();
            while let Some(pkt) = pkts.next_packet() {
                if let Packet::Frame(frame_pkt) = pkt {
                    packets_out.push(frame_pkt.data.to_vec());
                    got_packet = true;
                }
            }
            if !got_packet {
                break;
            }
        }

        assert_eq!(packets_out.len(), 10);
        let mut dec = Decoder::open(DecodeConfig {
            threads: 1,
            allow_lowbitdepth: true,
        })
        .unwrap();
        let mut decoded_frames = 0usize;
        for pkt in &packets_out {
            dec.decode(pkt).unwrap();
            while let Some(pic) = dec.next_picture().unwrap() {
                assert_eq!((pic.width(), pic.height()), (64, 64));
                decoded_frames += 1;
            }
        }
        assert_eq!(decoded_frames, 10);
    }
}
