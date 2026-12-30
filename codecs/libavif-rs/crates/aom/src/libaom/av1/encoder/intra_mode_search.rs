/*
 * Copyright (c) 2020, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

// Ported from upstream/aom/av1/encoder/intra_mode_search.c.
// Safe Rust intra mode search & pruning heuristics behind narrow shims.

use core::mem::MaybeUninit;

use crate::aom_dsp::avg::aom_satd_c;
use crate::aom_ports::mem::CONVERT_TO_SHORTPTR;
use crate::av1::common::av1_common_int::{
    av1_num_planes, frame_is_intra_only, max_block_high, max_block_wide,
};
use crate::av1::common::av1_rtcd::av1_nn_predict;
use crate::av1::common::blockd::{
    av1_above_block_mode, av1_allow_palette, av1_get_block_dimensions, av1_get_tx_size,
    av1_left_block_mode, block_signals_txsize, get_bit_depth_info, get_plane_block_size,
    get_uv_mode, is_cur_buf_hbd, is_inter_block,
};
use crate::av1::common::cfl::{clear_cfl_dc_pred_cache_flags, get_cfl_pred_type, is_cfl_allowed};
use crate::av1::common::common_data::{
    block_size_high, block_size_wide, intra_mode_context, max_txsize_lookup, mi_size_high,
    mi_size_wide, size_group_lookup, tx_size_2d, tx_size_high, tx_size_high_unit, tx_size_wide,
    tx_size_wide_unit, txsize_sqr_up_map,
};
use crate::av1::common::pred_common::av1_get_skip_txfm_context;
use crate::av1::common::reconintra::{
    av1_filter_intra_allowed_bsize, av1_is_directional_mode, av1_predict_intra_block_facade,
    av1_use_angle_delta,
};
use crate::av1::encoder::block::zero_winner_mode_stats;
use crate::av1::encoder::encodeframe::av1_get_perpixel_variance_facade;
use crate::av1::encoder::encodemb::{av1_encode_intra_block_plane, av1_subtract_block};
use crate::av1::encoder::hybrid_fwd_txfm::av1_quick_txfm;
use crate::av1::encoder::intra_mode_search_utils::{
    get_hist_bin_idx, intra_mode_info_cost_uv, intra_mode_info_cost_y,
};
use crate::av1::encoder::palette::{av1_rd_pick_palette_intra_sbuv, av1_rd_pick_palette_intra_sby};
use crate::av1::encoder::rd::{av1_init_rd_stats, av1_rd_cost_update, core_impl as rd_core};
use crate::av1::encoder::rdopt_utils::{
    is_winner_mode_processing_enabled, set_mode_eval_params, store_cfl_required_rdo,
    store_winner_mode_stats, winner_mode_count_allowed,
};
use crate::av1::encoder::tx_search::{
    av1_pick_uniform_tx_size_type_yrd, av1_txfm_rd_in_plane, av1_txfm_uvrd, tx_size_cost,
};
use crate::av1::encoder::types::*;
use crate::platform::{c_assert, Aligned32};
use crate::types::*;

pub const SIZE_OF_ANGLE_DELTA_RD_COST_ARRAY: i32 = 2 * MAX_ANGLE_DELTA + 3;

static AV1_INTRA_HOG_MODEL_BIAS: [f32; 8] = [
    0.450578f32,
    0.695518f32,
    -0.717944f32,
    -0.639894f32,
    -0.602019f32,
    -0.453454f32,
    0.055857f32,
    -0.465480f32,
];

static AV1_INTRA_HOG_MODEL_WEIGHTS: [f32; 256] = [
    -3.076402f32,
    -3.757063f32,
    -3.275266f32,
    -3.180665f32,
    -3.452105f32,
    -3.216593f32,
    -2.871212f32,
    -3.134296f32,
    -1.822324f32,
    -2.401411f32,
    -1.541016f32,
    -1.195322f32,
    -0.434156f32,
    0.322868f32,
    2.260546f32,
    3.368715f32,
    3.989290f32,
    3.308487f32,
    2.277893f32,
    0.923793f32,
    0.026412f32,
    -0.385174f32,
    -0.718622f32,
    -1.408867f32,
    -1.050558f32,
    -2.323941f32,
    -2.225827f32,
    -2.585453f32,
    -3.054283f32,
    -2.875087f32,
    -2.985709f32,
    -3.447155f32,
    3.758139f32,
    3.204353f32,
    2.170998f32,
    0.826587f32,
    -0.269665f32,
    -0.702068f32,
    -1.085776f32,
    -2.175249f32,
    -1.623180f32,
    -2.975142f32,
    -2.779629f32,
    -3.190799f32,
    -3.521900f32,
    -3.375480f32,
    -3.319355f32,
    -3.897389f32,
    -3.172334f32,
    -3.594528f32,
    -2.879132f32,
    -2.547777f32,
    -2.921023f32,
    -2.281844f32,
    -1.818988f32,
    -2.041771f32,
    -0.618268f32,
    -1.396458f32,
    -0.567153f32,
    -0.285868f32,
    -0.088058f32,
    0.753494f32,
    2.092413f32,
    3.215266f32,
    -3.300277f32,
    -2.748658f32,
    -2.315784f32,
    -2.423671f32,
    -2.257283f32,
    -2.269583f32,
    -2.196660f32,
    -2.301076f32,
    -2.646516f32,
    -2.271319f32,
    -2.254366f32,
    -2.300102f32,
    -2.217960f32,
    -2.473300f32,
    -2.116866f32,
    -2.528246f32,
    -3.314712f32,
    -1.701010f32,
    -0.589040f32,
    -0.088077f32,
    0.813112f32,
    1.702213f32,
    2.653045f32,
    3.351749f32,
    3.243554f32,
    3.199409f32,
    2.437856f32,
    1.468854f32,
    0.533039f32,
    -0.099065f32,
    -0.622643f32,
    -2.200732f32,
    -4.228861f32,
    -2.875263f32,
    -1.273956f32,
    -0.433280f32,
    0.803771f32,
    1.975043f32,
    3.179528f32,
    3.939064f32,
    3.454379f32,
    3.689386f32,
    3.116411f32,
    1.970991f32,
    0.798406f32,
    -0.628514f32,
    -1.252546f32,
    -2.825176f32,
    -4.090178f32,
    -3.777448f32,
    -3.227314f32,
    -3.479403f32,
    -3.320569f32,
    -3.159372f32,
    -2.729202f32,
    -2.722341f32,
    -3.054913f32,
    -2.742923f32,
    -2.612703f32,
    -2.662632f32,
    -2.907314f32,
    -3.117794f32,
    -3.102660f32,
    -3.970972f32,
    -4.891357f32,
    -3.935582f32,
    -3.347758f32,
    -2.721924f32,
    -2.219011f32,
    -1.702391f32,
    -0.866529f32,
    -0.153743f32,
    0.107733f32,
    1.416882f32,
    2.572884f32,
    3.607755f32,
    3.974820f32,
    3.997783f32,
    2.970459f32,
    0.791687f32,
    -1.478921f32,
    -1.228154f32,
    -1.216955f32,
    -1.765932f32,
    -1.951003f32,
    -1.985301f32,
    -1.975881f32,
    -1.985593f32,
    -2.422371f32,
    -2.419978f32,
    -2.531288f32,
    -2.951853f32,
    -3.071380f32,
    -3.277027f32,
    -3.373539f32,
    -4.462010f32,
    -0.967888f32,
    0.805524f32,
    2.794130f32,
    3.685984f32,
    3.745195f32,
    3.252444f32,
    2.316108f32,
    1.399146f32,
    -0.136519f32,
    -0.162811f32,
    -1.004357f32,
    -1.667911f32,
    -1.964662f32,
    -2.937579f32,
    -3.019533f32,
    -3.942766f32,
    -5.102767f32,
    -3.882073f32,
    -3.532027f32,
    -3.451956f32,
    -2.944015f32,
    -2.643064f32,
    -2.529872f32,
    -2.077290f32,
    -2.809965f32,
    -1.803734f32,
    -1.783593f32,
    -1.662585f32,
    -1.415484f32,
    -1.392673f32,
    -0.788794f32,
    -1.204819f32,
    -1.998864f32,
    -1.182102f32,
    -0.892110f32,
    -1.317415f32,
    -1.359112f32,
    -1.522867f32,
    -1.468552f32,
    -1.779072f32,
    -2.332959f32,
    -2.160346f32,
    -2.329387f32,
    -2.631259f32,
    -2.744936f32,
    -3.052494f32,
    -2.787363f32,
    -3.442548f32,
    -4.245075f32,
    -3.032172f32,
    -2.061609f32,
    -1.768116f32,
    -1.286072f32,
    -0.706587f32,
    -0.192413f32,
    0.386938f32,
    0.716997f32,
    1.481393f32,
    2.216702f32,
    2.737986f32,
    3.109809f32,
    3.226084f32,
    2.490098f32,
    -0.095827f32,
    -3.864816f32,
    -3.507248f32,
    -3.128925f32,
    -2.908251f32,
    -2.883836f32,
    -2.881411f32,
    -2.524377f32,
    -2.624478f32,
    -2.399573f32,
    -2.367718f32,
    -1.918255f32,
    -1.926277f32,
    -1.694584f32,
    -1.723790f32,
    -0.966491f32,
    -1.183115f32,
    -1.430687f32,
    0.872896f32,
    2.766550f32,
    3.610080f32,
    3.578041f32,
    3.334928f32,
    2.586680f32,
    1.895721f32,
    1.122195f32,
    0.488519f32,
    -0.140689f32,
    -0.799076f32,
    -1.222860f32,
    -1.502437f32,
    -1.900969f32,
    -3.206816f32,
];

const AV1_INTRA_HOG_MODEL_NNCONFIG: NN_CONFIG = NN_CONFIG {
    num_inputs: BINS,
    num_outputs: DIRECTIONAL_MODES,
    num_hidden_layers: 0,
    num_hidden_nodes: [0; 10],
    weights: [
        core::ptr::addr_of!(AV1_INTRA_HOG_MODEL_WEIGHTS).cast::<f32>(),
        core::ptr::null(),
        core::ptr::null(),
        core::ptr::null(),
        core::ptr::null(),
        core::ptr::null(),
        core::ptr::null(),
        core::ptr::null(),
        core::ptr::null(),
        core::ptr::null(),
        core::ptr::null(),
    ],
    bias: [
        core::ptr::addr_of!(AV1_INTRA_HOG_MODEL_BIAS).cast::<f32>(),
        core::ptr::null(),
        core::ptr::null(),
        core::ptr::null(),
        core::ptr::null(),
        core::ptr::null(),
        core::ptr::null(),
        core::ptr::null(),
        core::ptr::null(),
        core::ptr::null(),
        core::ptr::null(),
    ],
};

static ALL_ZEROS: Aligned32<[u8; 128]> = Aligned32([0; 128]);
static HIGHBD_ALL_ZEROS: Aligned32<[u16; 128]> = Aligned32([0; 128]);

#[forbid(unsafe_code)]
pub(crate) mod core_impl {
    use super::*;

    pub(crate) const LUMA_DELTA_ANGLES_ORDER: [i8; 6] = [-2, 2, -3, -1, 1, 3];

    pub(crate) const INTRA_RD_SEARCH_MODE_ORDER: [PREDICTION_MODE; 13] = [
        DC_PRED as PREDICTION_MODE,
        H_PRED as PREDICTION_MODE,
        V_PRED as PREDICTION_MODE,
        SMOOTH_PRED as PREDICTION_MODE,
        PAETH_PRED as PREDICTION_MODE,
        SMOOTH_V_PRED as PREDICTION_MODE,
        SMOOTH_H_PRED as PREDICTION_MODE,
        D135_PRED as PREDICTION_MODE,
        D203_PRED as PREDICTION_MODE,
        D157_PRED as PREDICTION_MODE,
        D67_PRED as PREDICTION_MODE,
        D113_PRED as PREDICTION_MODE,
        D45_PRED as PREDICTION_MODE,
    ];

    pub(crate) const UV_RD_SEARCH_MODE_ORDER: [UV_PREDICTION_MODE; 14] = [
        UV_DC_PRED as UV_PREDICTION_MODE,
        UV_CFL_PRED as UV_PREDICTION_MODE,
        UV_H_PRED as UV_PREDICTION_MODE,
        UV_V_PRED as UV_PREDICTION_MODE,
        UV_SMOOTH_PRED as UV_PREDICTION_MODE,
        UV_PAETH_PRED as UV_PREDICTION_MODE,
        UV_SMOOTH_V_PRED as UV_PREDICTION_MODE,
        UV_SMOOTH_H_PRED as UV_PREDICTION_MODE,
        UV_D135_PRED as UV_PREDICTION_MODE,
        UV_D203_PRED as UV_PREDICTION_MODE,
        UV_D157_PRED as UV_PREDICTION_MODE,
        UV_D67_PRED as UV_PREDICTION_MODE,
        UV_D113_PRED as UV_PREDICTION_MODE,
        UV_D45_PRED as UV_PREDICTION_MODE,
    ];

    pub(crate) const AV1_DERIVED_FILTER_INTRA_MODE_USED_FLAG: [u8; 13] = [
        0x1, 0x3, 0x5, 0x1, 0x1, 0x1, 0x9, 0x1, 0x1, 0x1, 0x1, 0x1, 0x11,
    ];

    pub(crate) const AV1_DERIVED_CHROMA_INTRA_MODE_USED_FLAG: [u16; 13] = [
        0x2201, 0x2203, 0x2205, 0x2209, 0x2211, 0x2221, 0x2241, 0x2281, 0x2301, 0x2201, 0x2601,
        0x2a01, 0x3201,
    ];

    pub(crate) const CFL_DIR_LS: [i32; 2] = [1, -1];

    pub(crate) const CHROMA_HOG_THRESH: [[f32; 4]; 2] = [
        [-1.2f32, 0.0f32, 0.0f32, 1.2f32],
        [-1.2f32, -1.2f32, -0.6f32, 0.4f32],
    ];

    pub(crate) const LUMA_HOG_THRESH_INTER: [f32; 4] = [-1.2f32, 0.0f32, 0.0f32, 1.2f32];
    pub(crate) const LUMA_HOG_THRESH_INTRA: [f32; 4] = [-1.2f32, -1.2f32, -0.6f32, 0.4f32];

    #[inline]
    pub(crate) fn is_diagonal_mode(mode: PREDICTION_MODE) -> bool {
        mode as i32 >= D45_PRED as i32 && mode as i32 <= D67_PRED as i32
    }

    #[inline]
    pub(crate) fn initial_intra_mode_search_state() -> IntraModeSearchState {
        IntraModeSearchState {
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
        }
    }

    #[inline]
    pub(crate) fn normalize_hog(total: f32, hist: &mut [f32; 32]) {
        for slot in hist.iter_mut() {
            *slot /= total;
        }
    }

    #[inline]
    pub(crate) fn lowbd_generate_hog(
        src: &[u8],
        stride: usize,
        rows: usize,
        cols: usize,
        hist: &mut [f32; 32],
    ) {
        let mut total = 0.1f32;
        if rows > 2 && cols > 2 {
            for r in 1..(rows - 1) {
                let above = &src[(r - 1) * stride..][..cols];
                let cur = &src[r * stride..][..cols];
                let below = &src[(r + 1) * stride..][..cols];
                for c in 1..(cols - 1) {
                    let dx = i32::from(above[c + 1])
                        + 2 * i32::from(cur[c + 1])
                        + i32::from(below[c + 1])
                        - (i32::from(above[c - 1])
                            + 2 * i32::from(cur[c - 1])
                            + i32::from(below[c - 1]));
                    let dy =
                        i32::from(below[c - 1]) + 2 * i32::from(below[c]) + i32::from(below[c + 1])
                            - (i32::from(above[c - 1])
                                + 2 * i32::from(above[c])
                                + i32::from(above[c + 1]));
                    if dx == 0 && dy == 0 {
                        continue;
                    }
                    let temp = dx.abs() + dy.abs();
                    if temp == 0 {
                        continue;
                    }
                    total += temp as f32;
                    if dx == 0 {
                        let half = (temp / 2) as f32;
                        hist[0] += half;
                        hist[BINS as usize - 1] += half;
                    } else {
                        let idx = get_hist_bin_idx(dx, dy);
                        c_assert!(
                            idx >= 0 && idx < 32,
                            c"idx >= 0 && idx < BINS",
                            c"upstream/aom/av1/encoder/intra_mode_search_utils.h",
                            173,
                            c"lowbd_generate_hog"
                        );
                        hist[idx as usize] += temp as f32;
                    }
                }
            }
        }
        normalize_hog(total, hist);
    }

    #[inline]
    pub(crate) fn highbd_generate_hog(
        src: &[u16],
        stride: usize,
        rows: usize,
        cols: usize,
        hist: &mut [f32; 32],
    ) {
        let mut total = 0.1f32;
        if rows > 2 && cols > 2 {
            for r in 1..(rows - 1) {
                let above = &src[(r - 1) * stride..][..cols];
                let cur = &src[r * stride..][..cols];
                let below = &src[(r + 1) * stride..][..cols];
                for c in 1..(cols - 1) {
                    let dx = i32::from(above[c + 1])
                        + 2 * i32::from(cur[c + 1])
                        + i32::from(below[c + 1])
                        - (i32::from(above[c - 1])
                            + 2 * i32::from(cur[c - 1])
                            + i32::from(below[c - 1]));
                    let dy =
                        i32::from(below[c - 1]) + 2 * i32::from(below[c]) + i32::from(below[c + 1])
                            - (i32::from(above[c - 1])
                                + 2 * i32::from(above[c])
                                + i32::from(above[c + 1]));
                    if dx == 0 && dy == 0 {
                        continue;
                    }
                    let temp = dx.abs() + dy.abs();
                    if temp == 0 {
                        continue;
                    }
                    total += temp as f32;
                    if dx == 0 {
                        let half = (temp / 2) as f32;
                        hist[0] += half;
                        hist[BINS as usize - 1] += half;
                    } else {
                        let idx = get_hist_bin_idx(dx, dy);
                        c_assert!(
                            idx >= 0 && idx < 32,
                            c"idx >= 0 && idx < BINS",
                            c"upstream/aom/av1/encoder/intra_mode_search_utils.h",
                            244,
                            c"highbd_generate_hog"
                        );
                        hist[idx as usize] += temp as f32;
                    }
                }
            }
        }
        normalize_hog(total, hist);
    }

    #[inline]
    pub(crate) fn generate_hog_using_gradient_cache<'a>(
        rows: usize,
        cols: usize,
        hist: &mut [f32; 32],
        mut interior_row: impl FnMut(usize) -> &'a [PixelLevelGradientInfo],
    ) {
        let mut total = 0.1f32;
        if rows > 2 && cols > 2 {
            for r in 1..(rows - 1) {
                for info in interior_row(r) {
                    let abs_sum = info.abs_dx_abs_dy_sum;
                    if abs_sum == 0 {
                        continue;
                    }
                    total += i32::from(abs_sum) as f32;
                    if info.is_dx_zero {
                        let half = (i32::from(abs_sum) >> 1) as f32;
                        hist[0] += half;
                        hist[BINS as usize - 1] += half;
                    } else {
                        let idx = info.hist_bin_idx;
                        c_assert!(
                            idx >= 0 && idx < 32,
                            c"idx >= 0 && idx < BINS",
                            c"upstream/aom/av1/encoder/intra_mode_search_utils.h",
                            398,
                            c"generate_hog_using_gradient_cache"
                        );
                        hist[idx as usize] += i32::from(abs_sum) as f32;
                    }
                }
            }
        }
        normalize_hog(total, hist);
    }

    #[inline]
    pub(crate) fn hog_block_dims(
        bsize: BLOCK_SIZE,
        mb_to_bottom_edge: i32,
        mb_to_right_edge: i32,
        ss_x: i32,
        ss_y: i32,
    ) -> (i32, i32) {
        let bh = block_size_high[bsize as usize] as i32;
        let bw = block_size_wide[bsize as usize] as i32;
        let rows = (if mb_to_bottom_edge >= 0 {
            bh
        } else {
            (mb_to_bottom_edge >> 3) + bh
        }) >> ss_y;
        let cols = (if mb_to_right_edge >= 0 {
            bw
        } else {
            (mb_to_right_edge >> 3) + bw
        }) >> ss_x;
        (rows, cols)
    }

    #[inline]
    pub(crate) fn scale_hog_for_subsampling(hist: &mut [f32; 32], ss_x: i32, ss_y: i32) {
        let factor = ((1 + ss_x) * (1 + ss_y)) as f32;
        for slot in hist.iter_mut() {
            *slot *= factor;
        }
    }

    #[inline]
    pub(crate) fn apply_hog_scores_to_skip_mask(
        scores: &[f32; 8],
        th: f32,
        directional_mode_skip_mask: &mut [u8; 13],
    ) {
        for uv_mode in (UV_V_PRED as usize)..=(UV_D67_PRED as usize) {
            if scores[uv_mode - UV_V_PRED as usize] <= th {
                directional_mode_skip_mask[uv_mode] = 1;
            }
        }
    }

    #[inline]
    pub(crate) fn intra_rd_variance_factor_from_avgs(
        speed: i32,
        mut eval_avg_log_vars: impl FnMut() -> (f64, f64),
    ) -> f64 {
        let threshold = 1.0f64 - 0.25f64 * speed as f64;
        if threshold <= 0.0f64 {
            return 1.0f64;
        }
        let (mut avg_log_src, mut avg_log_recon) = eval_avg_log_vars();
        avg_log_src += 0.000001f64;
        avg_log_recon += 0.000001f64;
        let mut variance_rd_factor = 1.0f64;
        if avg_log_src >= avg_log_recon {
            let var_diff = avg_log_src - avg_log_recon;
            if var_diff > 0.5f64 && avg_log_recon < threshold {
                variance_rd_factor = 1.0f64 + var_diff * 2.0f64 / avg_log_src;
            }
        } else {
            let var_diff = avg_log_recon - avg_log_src;
            if var_diff > 0.5f64 && avg_log_src < threshold {
                variance_rd_factor = 1.0f64 + var_diff / (2.0f64 * avg_log_src);
            }
        }
        if 3.0f64 < variance_rd_factor {
            3.0f64
        } else {
            variance_rd_factor
        }
    }

    #[inline]
    pub(crate) fn compute_avg_log_variance(
        sb_size: BLOCK_SIZE,
        bs: BLOCK_SIZE,
        mi_row: i32,
        mi_col: i32,
        mb_to_right_edge: i32,
        mb_to_bottom_edge: i32,
        mut eval_subblock: impl FnMut(i32, i32, usize) -> (f64, f64),
    ) -> (f64, f64) {
        let sb_w_mi = mi_size_wide[sb_size as usize] as i32;
        let sb_h_mi = mi_size_high[sb_size as usize] as i32;
        let mi_row_in_sb = mi_row & (sb_h_mi - 1);
        let mi_col_in_sb = mi_col & (sb_w_mi - 1);
        let right_overflow = if mb_to_right_edge < 0 {
            (-mb_to_right_edge) >> 3
        } else {
            0
        };
        let bottom_overflow = if mb_to_bottom_edge < 0 {
            (-mb_to_bottom_edge) >> 3
        } else {
            0
        };
        let bw = MI_SIZE * mi_size_wide[bs as usize] as i32 - right_overflow;
        let bh = MI_SIZE * mi_size_high[bs as usize] as i32 - bottom_overflow;
        let mut sum_src = 0.0f64;
        let mut sum_recon = 0.0f64;
        let mut i = 0;
        while i < bh {
            let r = mi_row_in_sb + (i >> MI_SIZE_LOG2);
            let mut j = 0;
            while j < bw {
                let c = mi_col_in_sb + (j >> MI_SIZE_LOG2);
                let mi_offset = (r * sb_w_mi + c) as usize;
                let (log_src, log_recon) = eval_subblock(i, j, mi_offset);
                sum_src += log_src;
                sum_recon += log_recon;
                j += MI_SIZE;
            }
            i += MI_SIZE;
        }
        let blocks = (bw * bh / 16) as f64;
        (sum_src / blocks, sum_recon / blocks)
    }

    #[inline]
    pub(crate) fn update_cached_4x4_log_var(
        info: &mut Block4x4VarInfo,
        mut calc_src_var: impl FnMut() -> i32,
    ) -> f64 {
        let mut src_var = info.var;
        let mut log_src_var = info.log_var;
        if src_var < 0 {
            src_var = calc_src_var();
            info.var = src_var;
            log_src_var = (src_var as f64 / 16.0f64).ln_1p();
            info.log_var = log_src_var;
        } else if log_src_var < 0.0f64 {
            log_src_var = (src_var as f64 / 16.0f64).ln_1p();
            info.log_var = log_src_var;
        }
        log_src_var
    }

    #[inline]
    pub(crate) fn count_colors_u8(
        src: &[u8],
        stride: usize,
        rows: usize,
        cols: usize,
        val_count: &mut [i32; 256],
    ) -> i32 {
        val_count.fill(0);
        for r in 0..rows {
            let row = &src[r * stride..][..cols];
            for &pix in row {
                val_count[usize::from(pix)] += 1;
            }
        }
        let mut n = 0i32;
        for &cnt in val_count.iter() {
            if cnt != 0 {
                n += 1;
            }
        }
        n
    }

    #[inline]
    pub(crate) fn count_colors_highbd(
        src: &[u16],
        stride: usize,
        rows: usize,
        cols: usize,
        bit_depth: i32,
        mut val_count: Option<&mut [i32]>,
        bin_val_count: &mut [i32; 256],
    ) -> (i32, Option<i32>) {
        c_assert!(
            bit_depth <= 12,
            c"bit_depth <= 12",
            c"upstream/aom/av1/encoder/intra_mode_search.c",
            342,
            c"av1_count_colors_highbd"
        );
        let max_bin_val = 1i32 << 8;
        let max_pix_val = 1usize << (bit_depth as usize);
        let shift = bit_depth - 8;
        bin_val_count.fill(0);
        if let Some(vc) = val_count.as_deref_mut() {
            vc[..max_pix_val].fill(0);
        }
        for r in 0..rows {
            let row = &src[r * stride..][..cols];
            for &pix in row {
                let this_val = i32::from(pix) >> shift;
                c_assert!(
                    this_val < max_bin_val,
                    c"this_val < max_bin_val",
                    c"upstream/aom/av1/encoder/intra_mode_search.c",
                    358,
                    c"av1_count_colors_highbd"
                );
                if this_val < max_bin_val {
                    bin_val_count[this_val as usize] += 1;
                    if let Some(vc) = val_count.as_deref_mut() {
                        vc[usize::from(pix)] += 1;
                    }
                }
            }
        }
        let mut num_bins = 0i32;
        for &cnt in bin_val_count.iter() {
            if cnt != 0 {
                num_bins += 1;
            }
        }
        let num_colors = val_count.map(|vc| {
            let mut n = 0i32;
            for &cnt in &vc[..max_pix_val] {
                if cnt != 0 {
                    n += 1;
                }
            }
            n
        });
        (num_bins, num_colors)
    }

    #[inline]
    pub(crate) fn count_colors_with_threshold(
        src: &[u8],
        stride: usize,
        rows: usize,
        cols: usize,
        num_colors_threshold: i32,
    ) -> (bool, i32) {
        let mut has_color = [false; 256];
        let mut num_colors = 0i32;
        for r in 0..rows {
            let row = &src[r * stride..][..cols];
            for &pix in row {
                let idx = usize::from(pix);
                if !has_color[idx] {
                    has_color[idx] = true;
                    num_colors += 1;
                    if num_colors > num_colors_threshold {
                        return (false, num_colors);
                    }
                }
            }
        }
        (true, num_colors)
    }

    #[inline]
    pub(crate) fn y_mode_and_delta_angle(
        mode_idx: i32,
        reorder_delta_angle_eval: i32,
    ) -> (PREDICTION_MODE, i8) {
        if mode_idx < INTRA_MODE_END as i32 {
            (INTRA_RD_SEARCH_MODE_ORDER[mode_idx as usize], 0)
        } else {
            let offset = mode_idx - INTRA_MODE_END as i32;
            let mode = (offset / (MAX_ANGLE_DELTA * 2) + V_PRED as i32) as PREDICTION_MODE;
            let delta_angle_eval_idx = offset % (MAX_ANGLE_DELTA * 2);
            let angle_delta = if reorder_delta_angle_eval != 0 {
                LUMA_DELTA_ANGLES_ORDER[delta_angle_eval_idx as usize]
            } else if delta_angle_eval_idx < 3 {
                (delta_angle_eval_idx - 3) as i8
            } else {
                (delta_angle_eval_idx - 2) as i8
            };
            (mode, angle_delta)
        }
    }

    #[inline]
    pub(crate) fn get_model_rd_index_for_pruning(
        top_intra_model_count_allowed: i32,
        adapt_top_model_rd_count_using_neighbors: i32,
        cur_mode: PREDICTION_MODE,
        left_mode: Option<PREDICTION_MODE>,
        above_mode: Option<PREDICTION_MODE>,
        qindex: i32,
    ) -> i32 {
        if adapt_top_model_rd_count_using_neighbors == 0 {
            return top_intra_model_count_allowed - 1;
        }
        let mut idx = top_intra_model_count_allowed - 1;
        let left_neq = left_mode.is_some_and(|m| m as i32 != cur_mode as i32);
        let above_neq = above_mode.is_some_and(|m| m as i32 != cur_mode as i32);
        if qindex <= 127 {
            if left_neq || above_neq {
                idx = (idx - 1).max(0);
            }
        } else if left_neq && above_neq {
            idx = (idx - 1).max(0);
        }
        idx
    }

    #[inline]
    pub(crate) fn prune_intra_y_mode(
        this_model_rd: i64,
        best_model_rd: &mut i64,
        top_intra_model_rd: &mut [i64],
        max_model_cnt_allowed: usize,
        model_rd_index_for_pruning: usize,
    ) -> bool {
        const THRESH_BEST: f64 = 1.50f64;
        const THRESH_TOP: f64 = 1.00f64;
        for i in 0..max_model_cnt_allowed {
            if this_model_rd < top_intra_model_rd[i] {
                for j in ((i + 1)..max_model_cnt_allowed).rev() {
                    top_intra_model_rd[j] = top_intra_model_rd[j - 1];
                }
                top_intra_model_rd[i] = this_model_rd;
                break;
            }
        }
        let top_val = top_intra_model_rd[model_rd_index_for_pruning];
        if top_val != i64::MAX && (this_model_rd as f64) > THRESH_TOP * (top_val as f64) {
            return true;
        }
        if this_model_rd != i64::MAX
            && (this_model_rd as f64) > THRESH_BEST * (*best_model_rd as f64)
        {
            return true;
        }
        if this_model_rd < *best_model_rd {
            *best_model_rd = this_model_rd;
        }
        false
    }

    #[inline]
    pub(crate) fn prune_luma_odd_delta_angles_using_rd_cost(
        mode: PREDICTION_MODE,
        luma_delta_angle: i32,
        intra_modes_rd_cost: &[i64; 9],
        best_rd: i64,
        prune_luma_odd_delta_angles_in_intra: i32,
    ) -> bool {
        if prune_luma_odd_delta_angles_in_intra == 0
            || av1_is_directional_mode(mode) == 0
            || (luma_delta_angle.abs() & 1) == 0
            || best_rd == i64::MAX
        {
            return false;
        }
        let rd_thresh = best_rd + (best_rd >> 3);
        intra_modes_rd_cost[(luma_delta_angle + MAX_ANGLE_DELTA) as usize] > rd_thresh
            && intra_modes_rd_cost[(luma_delta_angle + MAX_ANGLE_DELTA + 2) as usize] > rd_thresh
    }

    #[inline]
    pub(crate) fn cfl_idx_to_sign_and_alpha(cfl_idx: i32) -> (CFL_SIGN_TYPE, i32) {
        let cfl_linear_idx = cfl_idx - CFL_INDEX_ZERO;
        if cfl_linear_idx == 0 {
            (CFL_SIGN_ZERO as CFL_SIGN_TYPE, 0)
        } else {
            let sign = if cfl_linear_idx > 0 {
                CFL_SIGN_POS as CFL_SIGN_TYPE
            } else {
                CFL_SIGN_NEG as CFL_SIGN_TYPE
            };
            (sign, cfl_linear_idx.abs() - 1)
        }
    }

    #[inline]
    pub(crate) fn cfl_pick_plane_parameter(
        cfl_search_range: i32,
        mut eval_fast_cost: impl FnMut(i32) -> i64,
    ) -> i32 {
        c_assert!(
            cfl_search_range >= 1 && cfl_search_range <= (2 << 4) + 1,
            c"cfl_search_range >= 1 && cfl_search_range <= CFL_MAGS_SIZE",
            c"upstream/aom/av1/encoder/intra_mode_search.c",
            643,
            c"cfl_pick_plane_parameter"
        );
        if cfl_search_range == CFL_MAGS_SIZE {
            return CFL_INDEX_ZERO;
        }
        let mut est_best_cfl_idx = CFL_INDEX_ZERO;
        let start_cfl_idx = CFL_INDEX_ZERO;
        let mut best_cfl_cost = eval_fast_cost(start_cfl_idx);
        for &dir in &CFL_DIR_LS {
            for i in 1..CFL_MAGS_SIZE {
                let cfl_idx = start_cfl_idx + dir * i;
                if !(0..CFL_MAGS_SIZE).contains(&cfl_idx) {
                    break;
                }
                let cfl_cost = eval_fast_cost(cfl_idx);
                if cfl_cost >= best_cfl_cost {
                    break;
                }
                best_cfl_cost = cfl_cost;
                est_best_cfl_idx = cfl_idx;
            }
        }
        est_best_cfl_idx
    }

    #[inline]
    pub(crate) fn cfl_pick_plane_rd(
        cfl_search_range: i32,
        cfl_rd_arr: &mut [RD_STATS; 33],
        est_best_cfl_idx: i32,
        mut eval_rd: impl FnMut(i32, &mut RD_STATS),
    ) {
        c_assert!(
            cfl_search_range >= 1 && cfl_search_range <= (2 << 4) + 1,
            c"cfl_search_range >= 1 && cfl_search_range <= CFL_MAGS_SIZE",
            c"upstream/aom/av1/encoder/intra_mode_search.c",
            687,
            c"cfl_pick_plane_rd"
        );
        cfl_rd_arr.fill(rd_core::invalid_rd_stats());
        eval_rd(est_best_cfl_idx, &mut cfl_rd_arr[est_best_cfl_idx as usize]);
        if cfl_search_range == 1 {
            return;
        }
        for &dir in &CFL_DIR_LS {
            for i in 1..cfl_search_range {
                let cfl_idx = est_best_cfl_idx + dir * i;
                if !(0..CFL_MAGS_SIZE).contains(&cfl_idx) {
                    break;
                }
                eval_rd(cfl_idx, &mut cfl_rd_arr[cfl_idx as usize]);
            }
        }
    }

    #[inline]
    pub(crate) fn rd_cost_from_rate_dist(rdmult: i32, rate: i32, dist: i64) -> i64 {
        ((i64::from(rate) * i64::from(rdmult) + ((1 << 9) >> 1) as i64) >> 9)
            + dist * (1 << RDDIV_BITS) as i64
    }

    #[inline]
    pub(crate) fn cfl_select_best_joint_alpha(
        cfl_rd_arr_u: &[RD_STATS; 33],
        cfl_rd_arr_v: &[RD_STATS; 33],
        cfl_cost: &[[[i32; 16]; 2]; 8],
        rdmult: i32,
        ref_best_rd: i64,
    ) -> Option<(RD_STATS, u8, i8)> {
        let mut best_rd_stats = rd_core::invalid_rd_stats();
        let mut best_alpha_idx = 0u8;
        let mut best_alpha_signs = 0i8;
        for ui in 0..CFL_MAGS_SIZE {
            if cfl_rd_arr_u[ui as usize].rate == i32::MAX {
                continue;
            }
            let (cfl_sign_u, cfl_alpha_u) = cfl_idx_to_sign_and_alpha(ui);
            for vi in 0..CFL_MAGS_SIZE {
                if cfl_rd_arr_v[vi as usize].rate == i32::MAX {
                    continue;
                }
                let (cfl_sign_v, cfl_alpha_v) = cfl_idx_to_sign_and_alpha(vi);
                if cfl_sign_u as i32 == CFL_SIGN_ZERO as i32
                    && cfl_sign_v as i32 == CFL_SIGN_ZERO as i32
                {
                    continue;
                }
                let joint_sign = cfl_sign_u as i32 * CFL_SIGNS as i32 + cfl_sign_v as i32 - 1;
                let mut rd_stats = cfl_rd_arr_u[ui as usize];
                rd_core::merge_rd_stats(&mut rd_stats, &cfl_rd_arr_v[vi as usize]);
                if rd_stats.rate != i32::MAX {
                    rd_stats.rate +=
                        cfl_cost[joint_sign as usize][CFL_PRED_U as usize][cfl_alpha_u as usize];
                    rd_stats.rate +=
                        cfl_cost[joint_sign as usize][CFL_PRED_V as usize][cfl_alpha_v as usize];
                }
                rd_core::rd_cost_update(rdmult, &mut rd_stats);
                if rd_stats.rdcost < best_rd_stats.rdcost {
                    best_rd_stats = rd_stats;
                    best_alpha_idx = ((cfl_alpha_u << CFL_ALPHABET_SIZE_LOG2) + cfl_alpha_v) as u8;
                    best_alpha_signs = joint_sign as i8;
                }
            }
        }
        if best_rd_stats.rdcost >= ref_best_rd {
            None
        } else {
            Some((best_rd_stats, best_alpha_idx, best_alpha_signs))
        }
    }

    #[inline]
    pub(crate) fn cfl_range1_early_reject(
        est_best_cfl_idx_u: i32,
        est_best_cfl_idx_v: i32,
        cfl_cost: &[[[i32; 16]; 2]; 8],
        uv_cfl_mode_cost: i32,
        rdmult: i32,
        ref_best_rd: i64,
    ) -> bool {
        if est_best_cfl_idx_u == CFL_INDEX_ZERO && est_best_cfl_idx_v == CFL_INDEX_ZERO {
            return true;
        }
        let (cfl_sign_u, cfl_alpha_u) = cfl_idx_to_sign_and_alpha(est_best_cfl_idx_u);
        let (cfl_sign_v, cfl_alpha_v) = cfl_idx_to_sign_and_alpha(est_best_cfl_idx_v);
        let joint_sign = cfl_sign_u as i32 * CFL_SIGNS as i32 + cfl_sign_v as i32 - 1;
        let rate_overhead = cfl_cost[joint_sign as usize][CFL_PRED_U as usize]
            [cfl_alpha_u as usize]
            + cfl_cost[joint_sign as usize][CFL_PRED_V as usize][cfl_alpha_v as usize]
            + uv_cfl_mode_cost;
        rd_cost_from_rate_dist(rdmult, rate_overhead, 0) > ref_best_rd
    }

    #[inline]
    pub(crate) fn rd_pick_intra_angle_sbuv(
        mut best_rd: i64,
        mut eval_angle: impl FnMut(i8, i64, &mut i64, &mut i32) -> i64,
    ) -> (bool, i8) {
        let mut rd_cost = [i64::MAX; 10];
        let mut best_angle_delta = 0i32;
        let mut angle_delta = 0i32;
        while angle_delta <= MAX_ANGLE_DELTA {
            let mut i = 0i32;
            while i < 2 {
                let best_rd_in = if best_rd == i64::MAX {
                    i64::MAX
                } else {
                    best_rd + (best_rd >> if angle_delta == 0 { 3 } else { 5 })
                };
                let delta = ((1 - 2 * i) * angle_delta) as i8;
                let this_rd = eval_angle(delta, best_rd_in, &mut best_rd, &mut best_angle_delta);
                rd_cost[(2 * angle_delta + i) as usize] = this_rd;
                if angle_delta == 0 {
                    if this_rd == i64::MAX {
                        return (false, best_angle_delta as i8);
                    }
                    rd_cost[1] = this_rd;
                    break;
                }
                i += 1;
            }
            angle_delta += 2;
        }
        c_assert!(
            best_rd != i64::MAX,
            c"best_rd != INT64_MAX",
            c"upstream/aom/av1/encoder/intra_mode_search.c",
            564,
            c"rd_pick_intra_angle_sbuv"
        );
        angle_delta = 1;
        while angle_delta <= MAX_ANGLE_DELTA {
            for i in 0..2 {
                let rd_thresh = best_rd + (best_rd >> 5);
                let skip_search = rd_cost[(2 * (angle_delta + 1) + i) as usize] > rd_thresh
                    && rd_cost[(2 * (angle_delta - 1) + i) as usize] > rd_thresh;
                if !skip_search {
                    let delta = ((1 - 2 * i) * angle_delta) as i8;
                    let _ = eval_angle(delta, best_rd, &mut best_rd, &mut best_angle_delta);
                }
            }
            angle_delta += 2;
        }
        (true, best_angle_delta as i8)
    }

    pub(crate) struct IntraYModeSkipConfig {
        pub enable_diagonal_intra: bool,
        pub enable_directional_intra: bool,
        pub enable_smooth_intra: bool,
        pub enable_paeth_intra: bool,
        pub enable_angle_delta: bool,
        pub disable_smooth_intra: i32,
        pub prune_filter_intra_level: i32,
        pub intra_y_mode_mask: i32,
        pub use_angle_delta_for_bsize: bool,
        pub cached_mode: Option<PREDICTION_MODE>,
    }

    #[inline]
    pub(crate) fn should_skip_intra_y_mode(
        cfg: &IntraYModeSkipConfig,
        mode: PREDICTION_MODE,
        luma_delta_angle: i32,
        directional_mode_skip_mask: &[u8; 13],
    ) -> bool {
        if is_diagonal_mode(mode) && !cfg.enable_diagonal_intra {
            return true;
        }
        let is_dir = av1_is_directional_mode(mode) != 0;
        if is_dir && !cfg.enable_directional_intra {
            return true;
        }
        if (!cfg.enable_smooth_intra || cfg.disable_smooth_intra != 0)
            && (mode as i32 == SMOOTH_H_PRED as i32 || mode as i32 == SMOOTH_V_PRED as i32)
        {
            return true;
        }
        if !cfg.enable_smooth_intra && mode as i32 == SMOOTH_PRED as i32 {
            return true;
        }
        if cfg.disable_smooth_intra != 0
            && cfg.prune_filter_intra_level == 0
            && mode as i32 == SMOOTH_PRED as i32
        {
            return true;
        }
        if !cfg.enable_paeth_intra && mode as i32 == PAETH_PRED as i32 {
            return true;
        }
        if let Some(cached) = cfg.cached_mode {
            if mode as i32 != cached as i32 {
                return true;
            }
        }
        if is_dir && directional_mode_skip_mask[mode as usize] != 0 {
            return true;
        }
        if is_dir
            && !(cfg.use_angle_delta_for_bsize && cfg.enable_angle_delta)
            && luma_delta_angle != 0
        {
            return true;
        }
        if (cfg.intra_y_mode_mask & (1 << mode as i32)) == 0 {
            return true;
        }
        false
    }

    pub(crate) struct IntraUvModeSkipConfig {
        pub enable_diagonal_intra: bool,
        pub enable_directional_intra: bool,
        pub enable_smooth_intra: bool,
        pub enable_paeth_intra: bool,
        pub intra_uv_mode_mask: i32,
        pub prune_chroma_modes_using_luma_winner: i32,
        pub y_mode: PREDICTION_MODE,
    }

    #[inline]
    pub(crate) fn should_skip_intra_uv_mode(
        cfg: &IntraUvModeSkipConfig,
        uv_mode: UV_PREDICTION_MODE,
        mode_rate: i32,
        rdmult: i32,
        best_rd: i64,
    ) -> bool {
        if rd_cost_from_rate_dist(rdmult, mode_rate, 0) > best_rd {
            return true;
        }
        let intra_mode = get_uv_mode(uv_mode);
        if is_diagonal_mode(intra_mode) && !cfg.enable_diagonal_intra {
            return true;
        }
        if av1_is_directional_mode(intra_mode) != 0 && !cfg.enable_directional_intra {
            return true;
        }
        if (cfg.intra_uv_mode_mask & (1 << uv_mode as i32)) == 0 {
            return true;
        }
        if !cfg.enable_smooth_intra
            && uv_mode as i32 >= UV_SMOOTH_PRED as i32
            && uv_mode as i32 <= UV_SMOOTH_H_PRED as i32
        {
            return true;
        }
        if !cfg.enable_paeth_intra && uv_mode as i32 == UV_PAETH_PRED as i32 {
            return true;
        }
        c_assert!(
            (cfg.y_mode as i32) < INTRA_MODES as i32,
            c"mbmi->mode < INTRA_MODES",
            c"upstream/aom/av1/encoder/intra_mode_search.c",
            938,
            c"av1_rd_pick_intra_sbuv_mode"
        );
        if cfg.prune_chroma_modes_using_luma_winner != 0
            && (AV1_DERIVED_CHROMA_INTRA_MODE_USED_FLAG[cfg.y_mode as usize] as i32
                & (1 << uv_mode as i32))
                == 0
        {
            return true;
        }
        false
    }

    #[inline]
    pub(crate) fn should_skip_filter_intra_mode(
        prune_filter_intra_level: i32,
        best_mode_so_far: PREDICTION_MODE,
        fi_mode: FILTER_INTRA_MODE,
        cached_fi_mode: Option<FILTER_INTRA_MODE>,
    ) -> bool {
        if prune_filter_intra_level == 1
            && (AV1_DERIVED_FILTER_INTRA_MODE_USED_FLAG[best_mode_so_far as usize] as i32
                & (1 << fi_mode as i32))
                == 0
        {
            return true;
        }
        if let Some(cached) = cached_fi_mode {
            if fi_mode as i32 != cached as i32 {
                return true;
            }
        }
        false
    }

    #[inline]
    pub(crate) fn copy_uninit_bytes(dst: &mut [MaybeUninit<u8>], src: &[MaybeUninit<u8>]) {
        dst.copy_from_slice(src);
    }

    #[inline]
    pub(crate) fn copy_uv_palette_colors(dst: &mut [u16; 24], src: &[u16; 24]) {
        let start = PALETTE_MAX_SIZE as usize;
        let end = start + (2 * PALETTE_MAX_SIZE) as usize;
        dst[start..end].copy_from_slice(&src[start..end]);
    }

    #[inline]
    pub(crate) fn finalize_palette_mode_rate_rd(
        rd_stats_y_rate: i32,
        rd_stats_y_dist: i64,
        ref_frame_cost: u32,
        num_planes: i32,
        uv_rate_intra: i32,
        uv_rate_tokenonly: i32,
        uv_dist: i64,
        skip_y: bool,
        skip_uv: bool,
        skip_txfm_cost: [i32; 2],
        rdmult: i32,
    ) -> (i32, i64, i64, i32) {
        let mut skippable = skip_y;
        let mut distortion2 = rd_stats_y_dist;
        let mut rate2 = (rd_stats_y_rate as u32).wrapping_add(ref_frame_cost) as i32;
        if num_planes > 1 {
            skippable = skippable && skip_uv;
            distortion2 += uv_dist;
            rate2 += uv_rate_intra;
        }
        if skippable {
            rate2 -= rd_stats_y_rate;
            if num_planes > 1 {
                rate2 -= uv_rate_tokenonly;
            }
            rate2 += skip_txfm_cost[1];
        } else {
            rate2 += skip_txfm_cost[0];
        }
        let this_rd = rd_cost_from_rate_dist(rdmult, rate2, distortion2);
        (rate2, distortion2, this_rd, i32::from(skippable))
    }

    #[inline]
    pub(crate) fn finalize_palette_mode_luma_rate_rd(
        rd_stats_y_rate: i32,
        rd_stats_y_dist: i64,
        ref_frame_cost: u32,
        skip_txfm: u8,
        skip_txfm_cost: [i32; 2],
        rdmult: i32,
    ) -> (i32, i64) {
        let rate = if skip_txfm != 0 {
            ref_frame_cost.wrapping_add(skip_txfm_cost[1] as u32) as i32
        } else {
            ((rd_stats_y_rate as u32).wrapping_add(ref_frame_cost) as i32) + skip_txfm_cost[0]
        };
        let this_rd = rd_cost_from_rate_dist(rdmult, rate, rd_stats_y_dist);
        (rate, this_rd)
    }

    #[inline]
    pub(crate) fn model_intra_yrd_should_prune(
        this_model_rd: i64,
        best_model_rd: &mut i64,
    ) -> bool {
        if *best_model_rd != i64::MAX && this_model_rd > *best_model_rd + (*best_model_rd >> 2) {
            return true;
        }
        if this_model_rd < *best_model_rd {
            *best_model_rd = this_model_rd;
        }
        false
    }

    #[inline]
    pub(crate) fn intra_model_rd_loop(
        tx_size: TX_SIZE,
        max_blocks_wide: i32,
        max_blocks_high: i32,
        mut eval_txb: impl FnMut(i32, i32) -> i64,
    ) -> i64 {
        let stepr = tx_size_high_unit[tx_size as usize];
        let stepc = tx_size_wide_unit[tx_size as usize];
        let mut satd_cost = 0i64;
        let mut row = 0;
        while row < max_blocks_high {
            let mut col = 0;
            while col < max_blocks_wide {
                satd_cost += eval_txb(row, col);
                col += stepc;
            }
            row += stepr;
        }
        satd_cost
    }
}

// SAFETY: caller guarantees `intra_search_state` is valid for writes (it may
// point to uninitialized `IntraModeSearchState` storage).
#[inline]
pub(crate) unsafe extern "C-unwind" fn init_intra_mode_search_state(
    intra_search_state: *mut IntraModeSearchState,
) {
    intra_search_state.write(core_impl::initial_intra_mode_search_state());
}

// SAFETY: caller guarantees `x` is valid, `plane` is in `0..MAX_MB_PLANE`,
// `bsize`/`sb_size < BLOCK_SIZES_ALL`, and either the gradient cache covers
// initialized interior elements `(1..rows-1, 1..cols-1)` (outer border entries
// may remain uninitialized) or the source plane buffer covers `rows` x `cols`.
#[inline]
unsafe fn prune_intra_mode_with_hog_raw(
    x: *const MACROBLOCK,
    bsize: BLOCK_SIZE,
    sb_size: BLOCK_SIZE,
    th: f32,
    directional_mode_skip_mask: &mut [u8; 13],
    is_chroma: bool,
) {
    let plane = if is_chroma { AOM_PLANE_U } else { AOM_PLANE_Y } as usize;
    let xd = &raw const (*x).e_mbd;
    let pd = &raw const (*xd).plane[plane];
    let ss_x = (*pd).subsampling_x;
    let ss_y = (*pd).subsampling_y;
    let (rows, cols) = core_impl::hog_block_dims(
        bsize,
        (*xd).mb_to_bottom_edge,
        (*xd).mb_to_right_edge,
        ss_x,
        ss_y,
    );
    let mut hist = [0.0f32; 32];
    if (*x).is_sb_gradient_cached[plane] {
        let sb_width = (block_size_wide[sb_size as usize] as i32 >> ss_x) as usize;
        let mi_row_in_sb = (*xd).mi_row & (mi_size_high[sb_size as usize] as i32 - 1);
        let mi_col_in_sb = (*xd).mi_col & (mi_size_wide[sb_size as usize] as i32 - 1);
        let block_offset = (sb_width as i32) * (mi_row_in_sb << (MI_SIZE_LOG2 - ss_y))
            + (mi_col_in_sb << (MI_SIZE_LOG2 - ss_x));
        let grad_ptr = (*x)
            .pixel_gradient_info
            .offset((plane as i32 * MAX_SB_SQUARE) as isize)
            .offset(block_offset as isize);
        let rows_u = rows.max(0) as usize;
        let cols_u = cols.max(0) as usize;
        core_impl::generate_hog_using_gradient_cache(rows_u, cols_u, &mut hist, |r| {
            core::slice::from_raw_parts(grad_ptr.add(r * sb_width + 1), cols_u - 2)
        });
    } else {
        let src = (*x).plane[plane].src.buf;
        let stride = (*x).plane[plane].src.stride as usize;
        let rows_u = rows.max(0) as usize;
        let cols_u = cols.max(0) as usize;
        if is_cur_buf_hbd(xd) != 0 {
            let src16 = CONVERT_TO_SHORTPTR(src);
            let slice = if rows_u > 2 && cols_u > 2 {
                core::slice::from_raw_parts(src16, (rows_u - 1) * stride + cols_u)
            } else {
                &[]
            };
            core_impl::highbd_generate_hog(slice, stride, rows_u, cols_u, &mut hist);
        } else {
            let slice = if rows_u > 2 && cols_u > 2 {
                core::slice::from_raw_parts(src, (rows_u - 1) * stride + cols_u)
            } else {
                &[]
            };
            core_impl::lowbd_generate_hog(slice, stride, rows_u, cols_u, &mut hist);
        }
    }
    core_impl::scale_hog_for_subsampling(&mut hist, ss_x, ss_y);
    let mut scores = [0.0f32; 8];
    const NN_CFG_REF: &'static NN_CONFIG = &AV1_INTRA_HOG_MODEL_NNCONFIG;
    av1_nn_predict.expect("non-null function pointer")(
        hist.as_ptr(),
        NN_CFG_REF as *const NN_CONFIG,
        1,
        scores.as_mut_ptr(),
    );
    core_impl::apply_hog_scores_to_skip_mask(&scores, th, directional_mode_skip_mask);
}

// SAFETY: caller guarantees `cm` and `x` are valid, `(*x).e_mbd.mi[0]` is a
// valid intra `MB_MODE_INFO`, `plane` is in `0..MAX_MB_PLANE`, and plane
// buffers (`src`, `dst`, `src_diff`, `coeff`) cover `plane_bsize`.
#[inline]
unsafe fn intra_model_rd_raw(
    cm: *const AV1_COMMON,
    x: *mut MACROBLOCK,
    plane: i32,
    plane_bsize: BLOCK_SIZE,
    tx_size: TX_SIZE,
    use_hadamard: i32,
    do_border_pad: bool,
) -> i64 {
    let xd = &raw mut (*x).e_mbd;
    let bd_info = get_bit_depth_info(xd);
    c_assert!(
        is_inter_block(*(*xd).mi) == 0,
        c"!is_inter_block(xd->mi[0])",
        c"upstream/aom/av1/encoder/intra_mode_search_utils.h",
        629,
        c"intra_model_rd"
    );
    let txbw = tx_size_wide[tx_size as usize];
    let txbh = tx_size_high[tx_size as usize];
    let max_blocks_wide = max_block_wide(xd, plane_bsize, plane);
    let max_blocks_high = max_block_high(xd, plane_bsize, plane);
    let p = (*x).plane.as_mut_ptr().offset(plane as isize);
    let pd = (*xd).plane.as_mut_ptr().offset(plane as isize);
    let diff_stride = block_size_wide[plane_bsize as usize] as i32;
    let tx_2d = tx_size_2d[tx_size as usize];
    core_impl::intra_model_rd_loop(tx_size, max_blocks_wide, max_blocks_high, |row, col| {
        av1_predict_intra_block_facade(cm, xd, plane, col, row, tx_size);
        let src_off = (row as isize * (*p).src.stride as isize + col as isize) << 2;
        let dst_off = (row as isize * (*pd).dst.stride as isize + col as isize) << 2;
        av1_subtract_block(
            x,
            txbh,
            txbw,
            (*p).src_diff,
            diff_stride as isize,
            (*p).src.buf.offset(src_off),
            (*p).src.stride as isize,
            (*pd).dst.buf.offset(dst_off),
            (*pd).dst.stride as isize,
            plane,
            plane_bsize,
            col,
            row,
            DCT_DCT as TX_TYPE,
            do_border_pad,
        );
        av1_quick_txfm(
            use_hadamard,
            tx_size,
            bd_info,
            (*p).src_diff,
            diff_stride,
            (*p).coeff,
        );
        i64::from(aom_satd_c((*p).coeff, tx_2d))
    })
}

// SAFETY: caller guarantees `cpi`, `(*cpi).ppi`, `(*cpi).common.seq_params`,
// and `x` (including `src_var_info_of_4x4_sub_blocks`, `plane[0].src`, and
// `e_mbd.plane[0].dst`) are valid for reads/writes across `bs`.
#[inline]
unsafe fn intra_rd_variance_factor_raw(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    bs: BLOCK_SIZE,
) -> f64 {
    core_impl::intra_rd_variance_factor_from_avgs((*cpi).oxcf.speed, || {
        let xd = &raw const (*x).e_mbd;
        let sb_size = (*(*cpi).common.seq_params).sb_size;
        let is_hbd = is_cur_buf_hbd(xd);
        let vf = (*(*cpi).ppi).fn_ptr[BLOCK_4X4 as usize].vf;
        let src_buf = (*x).plane[0].src.buf;
        let src_stride = (*x).plane[0].src.stride;
        let dst_buf = (*xd).plane[0].dst.buf;
        let dst_stride = (*xd).plane[0].dst.stride;
        let var_info_base = (*x).src_var_info_of_4x4_sub_blocks;
        core_impl::compute_avg_log_variance(
            sb_size,
            bs,
            (*xd).mi_row,
            (*xd).mi_col,
            (*xd).mb_to_right_edge,
            (*xd).mb_to_bottom_edge,
            |i, j, mi_offset| {
                let info = &mut *var_info_base.add(mi_offset);
                let log_src = core_impl::update_cached_4x4_log_var(info, || {
                    av1_calc_normalized_variance(
                        vf,
                        src_buf.offset(i as isize * src_stride as isize + j as isize),
                        src_stride,
                        is_hbd,
                    )
                });
                let recon_var = av1_calc_normalized_variance(
                    vf,
                    dst_buf.offset(i as isize * dst_stride as isize + j as isize),
                    dst_stride,
                    is_hbd,
                );
                let log_recon = (recon_var as f64 / 16.0f64).ln_1p();
                (log_src, log_recon)
            },
        )
    })
}

// SAFETY: caller guarantees `vf` is a non-null RTCD variance function pointer
// and `buf` covers the block size of `vf` at `stride` (and is
// `CONVERT_TO_BYTEPTR`-encoded when `is_hbd != 0`). Static zero buffers are
// 32-byte aligned and 128 elements wide for SIMD loads at stride 0.
pub unsafe extern "C-unwind" fn av1_calc_normalized_variance(
    vf: aom_variance_fn_t,
    buf: *const u8,
    stride: i32,
    is_hbd: i32,
) -> i32 {
    let mut sse = 0u32;
    let zero_ptr = if is_hbd != 0 {
        ((core::ptr::addr_of!(HIGHBD_ALL_ZEROS.0).cast::<u16>() as usize) >> 1) as *const u8
    } else {
        core::ptr::addr_of!(ALL_ZEROS.0).cast::<u8>()
    };
    vf.expect("non-null function pointer")(buf, stride, zero_ptr, 0, &raw mut sse) as i32
}

// SAFETY: caller guarantees `src` points to `rows` readable rows of `cols` `u8`
// samples at `stride >= cols`, `val_count` points to 256 writable (possibly
// uninitialized) `i32` slots, and `num_colors` is valid for writes.
pub unsafe extern "C-unwind" fn av1_count_colors(
    src: *const u8,
    stride: i32,
    rows: i32,
    cols: i32,
    val_count: *mut i32,
    num_colors: *mut i32,
) {
    let rows_u = rows.max(0) as usize;
    let cols_u = cols.max(0) as usize;
    let stride_u = stride as usize;
    let slice = if rows_u > 0 && cols_u > 0 {
        core::slice::from_raw_parts(src, (rows_u - 1) * stride_u + cols_u)
    } else {
        &[]
    };
    val_count.write_bytes(0, 256);
    let counts = &mut *(val_count as *mut [i32; 256]);
    *num_colors = core_impl::count_colors_u8(slice, stride_u, rows_u, cols_u, counts);
}

// SAFETY: caller guarantees `src8` is a `CONVERT_TO_BYTEPTR`-encoded pointer
// covering `rows` rows of `cols` `u16` samples at `stride`, `bit_depth <= 12`,
// `bin_val_count` points to 256 writable (possibly uninitialized) `i32` slots,
// `num_color_bins` is valid for writes, and when `val_count` is non-null, it
// covers `1 << bit_depth` writable (possibly uninitialized) `i32` slots and
// `num_colors` is valid for writes.
pub unsafe extern "C-unwind" fn av1_count_colors_highbd(
    src8: *const u8,
    stride: i32,
    rows: i32,
    cols: i32,
    bit_depth: i32,
    val_count: *mut i32,
    bin_val_count: *mut i32,
    num_color_bins: *mut i32,
    num_colors: *mut i32,
) {
    let rows_u = rows.max(0) as usize;
    let cols_u = cols.max(0) as usize;
    let stride_u = stride as usize;
    let src16 = CONVERT_TO_SHORTPTR(src8);
    let slice = if rows_u > 0 && cols_u > 0 {
        core::slice::from_raw_parts(src16, (rows_u - 1) * stride_u + cols_u)
    } else {
        &[]
    };
    let max_pix_val = 1usize << (bit_depth as usize);
    let vc = if val_count.is_null() {
        None
    } else {
        val_count.write_bytes(0, max_pix_val);
        Some(core::slice::from_raw_parts_mut(val_count, max_pix_val))
    };
    bin_val_count.write_bytes(0, 256);
    let bin_counts = &mut *(bin_val_count as *mut [i32; 256]);
    let (bins, colors) =
        core_impl::count_colors_highbd(slice, stride_u, rows_u, cols_u, bit_depth, vc, bin_counts);
    *num_color_bins = bins;
    if let Some(n) = colors {
        *num_colors = n;
    }
}

// SAFETY: caller guarantees `src` covers `rows` readable rows of `cols` `u8`
// samples at `stride` and `num_colors` is valid for writes.
pub unsafe extern "C-unwind" fn av1_count_colors_with_threshold(
    src: *const u8,
    stride: i32,
    rows: i32,
    cols: i32,
    num_colors_threshold: i32,
    num_colors: *mut i32,
) -> bool {
    let rows_u = rows.max(0) as usize;
    let cols_u = cols.max(0) as usize;
    let stride_u = stride as usize;
    let slice = if rows_u > 0 && cols_u > 0 {
        core::slice::from_raw_parts(src, (rows_u - 1) * stride_u + cols_u)
    } else {
        &[]
    };
    let (within, count) = core_impl::count_colors_with_threshold(
        slice,
        stride_u,
        rows_u,
        cols_u,
        num_colors_threshold,
    );
    *num_colors = count;
    within
}

// SAFETY: caller guarantees `mbmi` is valid for writes and `mode_idx` is in
// `0..61`.
pub unsafe extern "C-unwind" fn set_y_mode_and_delta_angle(
    mode_idx: i32,
    mbmi: *mut MB_MODE_INFO,
    reorder_delta_angle_eval: i32,
) {
    let (mode, angle_delta) = core_impl::y_mode_and_delta_angle(mode_idx, reorder_delta_angle_eval);
    (*mbmi).mode = mode;
    (*mbmi).angle_delta[PLANE_TYPE_Y as usize] = angle_delta;
}

// SAFETY: caller guarantees `cpi`, `x`, `rate`, `rate_tokenonly`, `distortion`,
// and `skippable` are valid pointers, `(*x).e_mbd.mi[0]` is a valid intra
// `MB_MODE_INFO`, and plane/palette/CfL buffers meet intra search preconditions.
pub unsafe extern "C-unwind" fn av1_rd_pick_intra_sbuv_mode(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    rate: *mut i32,
    rate_tokenonly: *mut i32,
    distortion: *mut i64,
    skippable: *mut u8,
    bsize: BLOCK_SIZE,
    max_tx_size: TX_SIZE,
) -> i64 {
    let cm = &raw const (*cpi).common;
    let xd = &raw mut (*x).e_mbd;
    let mbmi = *(*xd).mi;
    c_assert!(
        is_inter_block(mbmi) == 0,
        c"!is_inter_block(mbmi)",
        c"upstream/aom/av1/encoder/intra_mode_search.c",
        871,
        c"av1_rd_pick_intra_sbuv_mode"
    );
    let mut best_mbmi = *mbmi;
    let mut best_rd = i64::MAX;
    let intra_mode_cfg = &raw const (*cpi).oxcf.intra_mode_cfg;
    (*mbmi).uv_mode = UV_DC_PRED as UV_PREDICTION_MODE;
    (*mbmi).palette_mode_info.palette_size[1] = 0;

    if !(*xd).is_chroma_ref {
        *rate = 0;
        *rate_tokenonly = 0;
        *distortion = 0;
        *skippable = 1;
        return i64::MAX;
    }
    (*xd).cfl.store_y = store_cfl_required_rdo(cm, x) as i32;
    if (*xd).cfl.store_y != 0 {
        av1_encode_intra_block_plane(
            cpi,
            x,
            (*mbmi).bsize,
            AOM_PLANE_Y,
            DRY_RUN_NORMAL as RUN_TYPE,
            (*cpi).optimize_seg_arr[(*mbmi).segment_id() as usize],
        );
        (*xd).cfl.store_y = 0;
    }

    let mut intra_search_state = core_impl::initial_intra_mode_search_state();
    let cfl_allowed = is_cfl_allowed(xd);
    let skip_cfg = core_impl::IntraUvModeSkipConfig {
        enable_diagonal_intra: (*intra_mode_cfg).enable_diagonal_intra,
        enable_directional_intra: (*intra_mode_cfg).enable_directional_intra,
        enable_smooth_intra: (*intra_mode_cfg).enable_smooth_intra,
        enable_paeth_intra: (*intra_mode_cfg).enable_paeth_intra,
        intra_uv_mode_mask: (*cpi).sf.intra_sf.intra_uv_mode_mask
            [txsize_sqr_up_map[max_tx_size as usize] as usize],
        prune_chroma_modes_using_luma_winner: (*cpi)
            .sf
            .intra_sf
            .prune_chroma_modes_using_luma_winner,
        y_mode: (*mbmi).mode,
    };

    for &uv_mode in &core_impl::UV_RD_SEARCH_MODE_ORDER {
        let mode_rate = (*x).mode_costs.intra_uv_mode_cost[cfl_allowed as usize]
            [(*mbmi).mode as usize][uv_mode as usize];
        if core_impl::should_skip_intra_uv_mode(&skip_cfg, uv_mode, mode_rate, (*x).rdmult, best_rd)
        {
            continue;
        }
        let intra_mode = get_uv_mode(uv_mode);
        let is_directional_mode = av1_is_directional_mode(intra_mode) != 0;
        (*mbmi).uv_mode = uv_mode;
        (*mbmi).angle_delta[PLANE_TYPE_UV as usize] = 0;
        let mut tokenonly_rd_stats = RD_STATS {
            rate: 0,
            zero_rate: 0,
            dist: 0,
            rdcost: 0,
            sse: 0,
            skip_txfm: 0,
        };

        let mode_ok = if uv_mode as i32 == UV_CFL_PRED as i32 {
            if cfl_allowed == 0 || !(*intra_mode_cfg).enable_cfl_intra {
                false
            } else {
                c_assert!(
                    !is_directional_mode,
                    c"!is_directional_mode",
                    c"upstream/aom/av1/encoder/intra_mode_search.c",
                    950,
                    c"av1_rd_pick_intra_sbuv_mode"
                );
                let uv_tx_size = av1_get_tx_size(AOM_PLANE_U, xd);
                let cfl_search_range = (*cpi).sf.intra_sf.cfl_search_range;
                c_assert!(
                    cfl_search_range >= 1 && cfl_search_range <= (2 << 4) + 1,
                    c"cfl_search_range >= 1 && cfl_search_range <= CFL_MAGS_SIZE",
                    c"upstream/aom/av1/encoder/intra_mode_search.c",
                    750,
                    c"cfl_rd_pick_alpha"
                );
                tokenonly_rd_stats = rd_core::invalid_rd_stats();
                (*xd).cfl.use_dc_pred_cache = true;
                let eval_cfl =
                    |plane: i32, cfl_idx: i32, fast: bool, stats: Option<&mut RD_STATS>| -> i64 {
                        let pd = &raw const (*xd).plane[plane as usize];
                        let plane_bsize = get_plane_block_size(
                            (*mbmi).bsize,
                            (*pd).subsampling_x,
                            (*pd).subsampling_y,
                        );
                        let cfl_plane = get_cfl_pred_type(plane) as i32;
                        let (cfl_sign, cfl_alpha) = core_impl::cfl_idx_to_sign_and_alpha(cfl_idx);
                        let dummy_sign = CFL_SIGN_NEG as i32;
                        let orig_signs = (*mbmi).cfl_alpha_signs;
                        let orig_idx = (*mbmi).cfl_alpha_idx;
                        (*mbmi).cfl_alpha_signs = if cfl_plane == CFL_PRED_U as i32 {
                            (cfl_sign as i32 * CFL_SIGNS as i32 + dummy_sign - 1) as i8
                        } else {
                            (dummy_sign * CFL_SIGNS as i32 + cfl_sign as i32 - 1) as i8
                        };
                        (*mbmi).cfl_alpha_idx =
                            ((cfl_alpha << CFL_ALPHABET_SIZE_LOG2) + cfl_alpha) as u8;
                        let cost = if fast {
                            intra_model_rd_raw(
                                cm,
                                x,
                                plane,
                                plane_bsize,
                                uv_tx_size,
                                0,
                                (*cpi).do_border_pad,
                            )
                        } else {
                            let st = stats.expect("non-fast CfL requires stats");
                            av1_init_rd_stats(st as *mut RD_STATS);
                            av1_txfm_rd_in_plane(
                                x,
                                cpi,
                                st as *mut RD_STATS,
                                i64::MAX,
                                0,
                                plane,
                                plane_bsize,
                                uv_tx_size,
                                FTXS_NONE as FAST_TX_SEARCH_MODE,
                            );
                            av1_rd_cost_update((*x).rdmult, st as *mut RD_STATS);
                            st.rdcost
                        };
                        (*mbmi).cfl_alpha_signs = orig_signs;
                        (*mbmi).cfl_alpha_idx = orig_idx;
                        cost
                    };
                let est_u = core_impl::cfl_pick_plane_parameter(cfl_search_range, |idx| {
                    eval_cfl(1, idx, true, None)
                });
                let est_v = core_impl::cfl_pick_plane_parameter(cfl_search_range, |idx| {
                    eval_cfl(2, idx, true, None)
                });
                let early_reject = cfl_search_range == 1
                    && core_impl::cfl_range1_early_reject(
                        est_u,
                        est_v,
                        &(*x).mode_costs.cfl_cost,
                        (*x).mode_costs.intra_uv_mode_cost[is_cfl_allowed(xd) as usize]
                            [(*mbmi).mode as usize][UV_CFL_PRED as usize],
                        (*x).rdmult,
                        best_rd,
                    );
                if early_reject {
                    (*mbmi).cfl_alpha_idx = 0;
                    (*mbmi).cfl_alpha_signs = 0;
                    clear_cfl_dc_pred_cache_flags(&raw mut (*xd).cfl);
                    false
                } else {
                    let mut cfl_rd_arr_u = [rd_core::invalid_rd_stats(); 33];
                    let mut cfl_rd_arr_v = [rd_core::invalid_rd_stats(); 33];
                    core_impl::cfl_pick_plane_rd(
                        cfl_search_range,
                        &mut cfl_rd_arr_u,
                        est_u,
                        |idx, st| {
                            let _ = eval_cfl(1, idx, false, Some(st));
                        },
                    );
                    core_impl::cfl_pick_plane_rd(
                        cfl_search_range,
                        &mut cfl_rd_arr_v,
                        est_v,
                        |idx, st| {
                            let _ = eval_cfl(2, idx, false, Some(st));
                        },
                    );
                    clear_cfl_dc_pred_cache_flags(&raw mut (*xd).cfl);
                    if let Some((stats, alpha_idx, alpha_signs)) =
                        core_impl::cfl_select_best_joint_alpha(
                            &cfl_rd_arr_u,
                            &cfl_rd_arr_v,
                            &(*x).mode_costs.cfl_cost,
                            (*x).rdmult,
                            best_rd,
                        )
                    {
                        tokenonly_rd_stats = stats;
                        (*mbmi).cfl_alpha_idx = alpha_idx;
                        (*mbmi).cfl_alpha_signs = alpha_signs;
                        true
                    } else {
                        tokenonly_rd_stats = rd_core::invalid_rd_stats();
                        (*mbmi).cfl_alpha_idx = 0;
                        (*mbmi).cfl_alpha_signs = 0;
                        false
                    }
                }
            }
        } else if is_directional_mode
            && av1_use_angle_delta((*mbmi).bsize) != 0
            && (*intra_mode_cfg).enable_angle_delta
        {
            let chroma_hog = (*cpi).sf.intra_sf.chroma_intra_pruning_with_hog;
            if chroma_hog != 0 && intra_search_state.dir_mode_skip_mask_ready == 0 {
                let is_intra_frame = (frame_is_intra_only(cm) != 0) as usize;
                let th = core_impl::CHROMA_HOG_THRESH[is_intra_frame][(chroma_hog - 1) as usize];
                prune_intra_mode_with_hog_raw(
                    x,
                    bsize,
                    (*(*cm).seq_params).sb_size,
                    th,
                    &mut intra_search_state.directional_mode_skip_mask,
                    true,
                );
                intra_search_state.dir_mode_skip_mask_ready = 1;
            }
            if intra_search_state.directional_mode_skip_mask[uv_mode as usize] != 0 {
                false
            } else {
                let rate_overhead = (*x).mode_costs.intra_uv_mode_cost[cfl_allowed as usize]
                    [(*mbmi).mode as usize][uv_mode as usize];
                tokenonly_rd_stats.rate = i32::MAX;
                tokenonly_rd_stats.skip_txfm = 0;
                tokenonly_rd_stats.dist = i64::MAX;
                let (ok, best_angle_delta) = core_impl::rd_pick_intra_angle_sbuv(
                    best_rd,
                    |delta, best_rd_in, cur_best_rd, cur_best_delta| {
                        (*mbmi).angle_delta[PLANE_TYPE_UV as usize] = delta;
                        let mut st = RD_STATS {
                            rate: 0,
                            zero_rate: 0,
                            dist: 0,
                            rdcost: 0,
                            sse: 0,
                            skip_txfm: 0,
                        };
                        if av1_txfm_uvrd(cpi, x, &raw mut st, bsize, best_rd_in) == 0 {
                            return i64::MAX;
                        }
                        let tr =
                            st.rate + intra_mode_info_cost_uv(cpi, x, mbmi, bsize, rate_overhead);
                        let trd = core_impl::rd_cost_from_rate_dist((*x).rdmult, tr, st.dist);
                        if trd < *cur_best_rd {
                            *cur_best_rd = trd;
                            *cur_best_delta = i32::from(delta);
                            tokenonly_rd_stats.rate = st.rate;
                            tokenonly_rd_stats.dist = st.dist;
                            tokenonly_rd_stats.skip_txfm = st.skip_txfm;
                        }
                        trd
                    },
                );
                if ok {
                    (*mbmi).angle_delta[PLANE_TYPE_UV as usize] = best_angle_delta;
                    tokenonly_rd_stats.rate != i32::MAX
                } else {
                    false
                }
            }
        } else if uv_mode as i32 == UV_SMOOTH_PRED as i32
            && (*cpi).sf.intra_sf.prune_smooth_intra_mode_for_chroma
            && {
                let mut prune = true;
                for p_idx in AOM_PLANE_U..av1_num_planes(cm) {
                    let var = av1_get_perpixel_variance_facade(
                        cpi,
                        xd,
                        &raw const (*x).plane[p_idx as usize].src,
                        bsize,
                        p_idx,
                    );
                    if var >= 20 {
                        prune = false;
                        break;
                    }
                }
                prune
            }
        {
            false
        } else {
            av1_txfm_uvrd(cpi, x, &raw mut tokenonly_rd_stats, bsize, best_rd) != 0
        };

        if mode_ok {
            let mode_cost = (*x).mode_costs.intra_uv_mode_cost[cfl_allowed as usize]
                [(*mbmi).mode as usize][uv_mode as usize];
            let this_rate =
                tokenonly_rd_stats.rate + intra_mode_info_cost_uv(cpi, x, mbmi, bsize, mode_cost);
            let this_rd =
                core_impl::rd_cost_from_rate_dist((*x).rdmult, this_rate, tokenonly_rd_stats.dist);
            if this_rd < best_rd {
                best_mbmi = *mbmi;
                best_rd = this_rd;
                *rate = this_rate;
                *rate_tokenonly = tokenonly_rd_stats.rate;
                *distortion = tokenonly_rd_stats.dist;
                *skippable = tokenonly_rd_stats.skip_txfm;
            }
        }
    }

    let try_palette = (*cpi).oxcf.tool_cfg.enable_palette
        && av1_allow_palette(
            (*cm).features.allow_screen_content_tools as i32,
            (*mbmi).bsize,
        ) != 0;
    if try_palette {
        let best_palette_color_map =
            (&raw mut (*(*x).palette_buffer).best_palette_color_map).cast::<u8>();
        av1_rd_pick_palette_intra_sbuv(
            cpi,
            x,
            (*x).mode_costs.intra_uv_mode_cost[cfl_allowed as usize][(*mbmi).mode as usize]
                [UV_DC_PRED as usize],
            best_palette_color_map,
            &raw mut best_mbmi,
            &raw mut best_rd,
            rate,
            rate_tokenonly,
            distortion,
            skippable,
        );
    }
    *mbmi = best_mbmi;
    c_assert!(
        best_rd < i64::MAX,
        c"best_rd < INT64_MAX",
        c"upstream/aom/av1/encoder/intra_mode_search.c",
        1027,
        c"av1_rd_pick_intra_sbuv_mode"
    );
    best_rd
}

// SAFETY: caller guarantees `intra_search_state`, `cpi`, `x`, `ctx`, and
// `this_rd_cost` are valid initialized pointers, and palette / tx_type_map
// buffers cover `bsize`.
pub unsafe extern "C-unwind" fn av1_search_palette_mode(
    intra_search_state: *mut IntraModeSearchState,
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    bsize: BLOCK_SIZE,
    ref_frame_cost: u32,
    ctx: *mut PICK_MODE_CONTEXT,
    this_rd_cost: *mut RD_STATS,
    best_rd: i64,
) -> i32 {
    let cm = &raw const (*cpi).common;
    let xd = &raw mut (*x).e_mbd;
    let mbmi = *(*xd).mi;
    let pmi = &raw mut (*mbmi).palette_mode_info;
    let num_planes = av1_num_planes(cm);
    let mut best_rd_palette = best_rd;
    let best_palette_color_map =
        (&raw mut (*(*x).palette_buffer).best_palette_color_map).cast::<u8>();
    let color_map = (*xd).plane[0].color_index_map;
    let mut best_mbmi_palette = *mbmi;
    let mut best_tx_type_map = [MaybeUninit::<u8>::uninit(); 1024];
    let dc_cost =
        (*x).mode_costs.mbmode_cost[size_group_lookup[bsize as usize] as usize][DC_PRED as usize];
    let rows = block_size_high[bsize as usize] as usize;
    let cols = block_size_wide[bsize as usize] as usize;

    (*mbmi).mode = DC_PRED as PREDICTION_MODE;
    (*mbmi).uv_mode = UV_DC_PRED as UV_PREDICTION_MODE;
    (*mbmi).ref_frame[0] = INTRA_FRAME as MV_REFERENCE_FRAME;
    (*mbmi).ref_frame[1] = NONE_FRAME as MV_REFERENCE_FRAME;
    (*pmi).palette_size = [0, 0];

    let mut rd_stats_y = rd_core::invalid_rd_stats();
    av1_rd_pick_palette_intra_sby(
        cpi,
        x,
        bsize,
        dc_cost,
        &raw mut best_mbmi_palette,
        best_palette_color_map,
        &raw mut best_rd_palette,
        &raw mut rd_stats_y.rate,
        core::ptr::null_mut(),
        &raw mut rd_stats_y.dist,
        &raw mut rd_stats_y.skip_txfm,
        core::ptr::null_mut(),
        ctx,
        best_tx_type_map.as_mut_ptr() as *mut u8,
    );
    if rd_stats_y.rate == i32::MAX || (*pmi).palette_size[0] == 0 {
        (*this_rd_cost).rdcost = i64::MAX;
        return 0;
    }
    let n_blk = (*ctx).num_4x4_blk as usize;
    core_impl::copy_uninit_bytes(
        core::slice::from_raw_parts_mut((*xd).tx_type_map as *mut MaybeUninit<u8>, n_blk),
        &best_tx_type_map[..n_blk],
    );
    let n_pels = rows * cols;
    core_impl::copy_uninit_bytes(
        core::slice::from_raw_parts_mut(color_map as *mut MaybeUninit<u8>, n_pels),
        core::slice::from_raw_parts(best_palette_color_map as *const MaybeUninit<u8>, n_pels),
    );
    if num_planes > 1 {
        if (*intra_search_state).rate_uv_intra == i32::MAX {
            let uv_tx = av1_get_tx_size(AOM_PLANE_U, xd);
            av1_rd_pick_intra_sbuv_mode(
                cpi,
                x,
                &raw mut (*intra_search_state).rate_uv_intra,
                &raw mut (*intra_search_state).rate_uv_tokenonly,
                &raw mut (*intra_search_state).dist_uvs,
                &raw mut (*intra_search_state).skip_uvs,
                bsize,
                uv_tx,
            );
            (*intra_search_state).mode_uv = (*mbmi).uv_mode;
            (*intra_search_state).pmi_uv = *pmi;
            (*intra_search_state).uv_angle_delta = (*mbmi).angle_delta[PLANE_TYPE_UV as usize];
        }
        (*mbmi).uv_mode = (*intra_search_state).mode_uv;
        (*pmi).palette_size[1] = (*intra_search_state).pmi_uv.palette_size[1];
        if (*pmi).palette_size[1] > 0 {
            core_impl::copy_uv_palette_colors(
                &mut (*pmi).palette_colors,
                &(*intra_search_state).pmi_uv.palette_colors,
            );
        }
        (*mbmi).angle_delta[PLANE_TYPE_UV as usize] = (*intra_search_state).uv_angle_delta;
    }
    let skip_ctx = av1_get_skip_txfm_context(xd) as usize;
    let (rate2, distortion2, this_rd, skippable) = core_impl::finalize_palette_mode_rate_rd(
        rd_stats_y.rate,
        rd_stats_y.dist,
        ref_frame_cost,
        num_planes,
        (*intra_search_state).rate_uv_intra,
        (*intra_search_state).rate_uv_tokenonly,
        (*intra_search_state).dist_uvs,
        rd_stats_y.skip_txfm != 0,
        (*intra_search_state).skip_uvs != 0,
        (*x).mode_costs.skip_txfm_cost[skip_ctx],
        (*x).rdmult,
    );
    (*this_rd_cost).rate = rate2;
    (*this_rd_cost).dist = distortion2;
    (*this_rd_cost).rdcost = this_rd;
    skippable
}

// SAFETY: caller guarantees `cpi`, `x`, `ctx`, and `this_rd_cost` are valid
// initialized pointers and palette / tx_type_map buffers cover `bsize`.
pub unsafe extern "C-unwind" fn av1_search_palette_mode_luma(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    bsize: BLOCK_SIZE,
    ref_frame_cost: u32,
    ctx: *mut PICK_MODE_CONTEXT,
    this_rd_cost: *mut RD_STATS,
    best_rd: i64,
) {
    let xd = &raw mut (*x).e_mbd;
    let mbmi = *(*xd).mi;
    let pmi = &raw mut (*mbmi).palette_mode_info;
    let mut best_rd_palette = best_rd;
    let best_palette_color_map =
        (&raw mut (*(*x).palette_buffer).best_palette_color_map).cast::<u8>();
    let color_map = (*xd).plane[0].color_index_map;
    let mut best_mbmi_palette = *mbmi;
    let mut best_tx_type_map = [MaybeUninit::<u8>::uninit(); 1024];
    let dc_cost =
        (*x).mode_costs.mbmode_cost[size_group_lookup[bsize as usize] as usize][DC_PRED as usize];
    let rows = block_size_high[bsize as usize] as usize;
    let cols = block_size_wide[bsize as usize] as usize;

    (*mbmi).mode = DC_PRED as PREDICTION_MODE;
    (*mbmi).uv_mode = UV_DC_PRED as UV_PREDICTION_MODE;
    (*mbmi).ref_frame[0] = INTRA_FRAME as MV_REFERENCE_FRAME;
    (*mbmi).ref_frame[1] = NONE_FRAME as MV_REFERENCE_FRAME;
    (*pmi).palette_size = [0, 0];

    let mut rd_stats_y = rd_core::invalid_rd_stats();
    av1_rd_pick_palette_intra_sby(
        cpi,
        x,
        bsize,
        dc_cost,
        &raw mut best_mbmi_palette,
        best_palette_color_map,
        &raw mut best_rd_palette,
        &raw mut rd_stats_y.rate,
        core::ptr::null_mut(),
        &raw mut rd_stats_y.dist,
        &raw mut rd_stats_y.skip_txfm,
        core::ptr::null_mut(),
        ctx,
        best_tx_type_map.as_mut_ptr() as *mut u8,
    );
    if rd_stats_y.rate == i32::MAX || (*pmi).palette_size[0] == 0 {
        (*this_rd_cost).rdcost = i64::MAX;
        return;
    }
    let n_blk = (*ctx).num_4x4_blk as usize;
    core_impl::copy_uninit_bytes(
        core::slice::from_raw_parts_mut((*xd).tx_type_map as *mut MaybeUninit<u8>, n_blk),
        &best_tx_type_map[..n_blk],
    );
    let n_pels = rows * cols;
    core_impl::copy_uninit_bytes(
        core::slice::from_raw_parts_mut(color_map as *mut MaybeUninit<u8>, n_pels),
        core::slice::from_raw_parts(best_palette_color_map as *const MaybeUninit<u8>, n_pels),
    );
    let skip_ctx = av1_get_skip_txfm_context(xd) as usize;
    let (rate, this_rd) = core_impl::finalize_palette_mode_luma_rate_rd(
        rd_stats_y.rate,
        rd_stats_y.dist,
        ref_frame_cost,
        rd_stats_y.skip_txfm,
        (*x).mode_costs.skip_txfm_cost[skip_ctx],
        (*x).rdmult,
    );
    (*this_rd_cost).rate = rate;
    (*this_rd_cost).dist = rd_stats_y.dist;
    (*this_rd_cost).rdcost = this_rd;
    (*this_rd_cost).skip_txfm = rd_stats_y.skip_txfm;
}

// SAFETY: caller guarantees `intra_search_state`, `cpi`, `x`, `ctx`,
// `rd_stats_y`, `mode_cost_y`, `rd_y`, `best_model_rd`, and
// `top_intra_model_rd` (covering `top_intra_model_count_allowed` entries) are
// valid pointers and `(*x).e_mbd.mi[0]` is a valid intra `MB_MODE_INFO`.
pub unsafe extern "C-unwind" fn av1_handle_intra_y_mode(
    intra_search_state: *mut IntraModeSearchState,
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    bsize: BLOCK_SIZE,
    ref_frame_cost: u32,
    ctx: *const PICK_MODE_CONTEXT,
    rd_stats_y: *mut RD_STATS,
    best_rd: i64,
    mode_cost_y: *mut i32,
    rd_y: *mut i64,
    best_model_rd: *mut i64,
    top_intra_model_rd: *mut i64,
) -> i32 {
    let cm = &raw const (*cpi).common;
    let intra_sf = &raw const (*cpi).sf.intra_sf;
    let xd = &raw mut (*x).e_mbd;
    let mbmi = *(*xd).mi;
    c_assert!(
        (*mbmi).ref_frame[0] as i32 == INTRA_FRAME as i32,
        c"mbmi->ref_frame[0] == INTRA_FRAME",
        c"upstream/aom/av1/encoder/intra_mode_search.c",
        1303,
        c"av1_handle_intra_y_mode"
    );
    let mode = (*mbmi).mode;
    let mode_cost = ((*x).mode_costs.mbmode_cost[size_group_lookup[bsize as usize] as usize]
        [mode as usize] as u32)
        .wrapping_add(ref_frame_cost) as i32;
    let skip_ctx = av1_get_skip_txfm_context(xd) as usize;
    let known_rate = mode_cost + (*x).mode_costs.skip_txfm_cost[skip_ctx][0];
    if core_impl::rd_cost_from_rate_dist((*x).rdmult, known_rate, 0) > best_rd {
        (*intra_search_state).skip_intra_modes = 1;
        return 0;
    }
    if av1_is_directional_mode(mode) != 0
        && av1_use_angle_delta(bsize) != 0
        && (*cpi).oxcf.intra_mode_cfg.enable_angle_delta
    {
        let hog_lvl = (*intra_sf).intra_pruning_with_hog;
        if hog_lvl != 0 && (*intra_search_state).dir_mode_skip_mask_ready == 0 {
            prune_intra_mode_with_hog_raw(
                x,
                bsize,
                (*(*cm).seq_params).sb_size,
                core_impl::LUMA_HOG_THRESH_INTER[(hog_lvl - 1) as usize],
                &mut (*intra_search_state).directional_mode_skip_mask,
                false,
            );
            (*intra_search_state).dir_mode_skip_mask_ready = 1;
        }
        if (*intra_search_state).directional_mode_skip_mask[mode as usize] != 0 {
            return 0;
        }
    }
    let tx_size = (TX_32X32 as i32).min(max_txsize_lookup[bsize as usize] as i32) as TX_SIZE;
    let this_model_rd = intra_model_rd_raw(cm, x, 0, bsize, tx_size, 1, (*cpi).do_border_pad);
    let max_cnt = (*intra_sf).top_intra_model_count_allowed;
    let left_mode = (*xd).left_available.then(|| (*(*xd).left_mbmi).mode);
    let above_mode = (*xd).up_available.then(|| (*(*xd).above_mbmi).mode);
    let prune_idx = core_impl::get_model_rd_index_for_pruning(
        max_cnt,
        (*intra_sf).adapt_top_model_rd_count_using_neighbors,
        mode,
        left_mode,
        above_mode,
        (*x).qindex,
    );
    let top_slice = core::slice::from_raw_parts_mut(top_intra_model_rd, max_cnt as usize);
    if core_impl::prune_intra_y_mode(
        this_model_rd,
        &mut *best_model_rd,
        top_slice,
        max_cnt as usize,
        prune_idx as usize,
    ) {
        return 0;
    }
    av1_init_rd_stats(rd_stats_y);
    av1_pick_uniform_tx_size_type_yrd(cpi, x, rd_stats_y, bsize, best_rd);
    if mode as i32 == DC_PRED as i32 && av1_filter_intra_allowed_bsize(cm, bsize) != 0 {
        let mut try_filter_intra = true;
        let mut best_rd_so_far = i64::MAX;
        if (*rd_stats_y).rate != i32::MAX {
            (*mbmi).filter_intra_mode_info.use_filter_intra = 0;
            let tmp_rate =
                (*rd_stats_y).rate + intra_mode_info_cost_y(cpi, x, mbmi, bsize, mode_cost, 0);
            best_rd_so_far =
                core_impl::rd_cost_from_rate_dist((*x).rdmult, tmp_rate, (*rd_stats_y).dist);
            try_filter_intra = best_rd_so_far / 2 <= best_rd;
        } else if (*intra_sf).skip_filter_intra_in_inter_frames >= 1 {
            try_filter_intra = false;
        }
        if try_filter_intra {
            let n_blk = (*ctx).num_4x4_blk as usize;
            let mut best_tx_size = (*mbmi).tx_size;
            let mut best_fi_mode = FILTER_DC_PRED as FILTER_INTRA_MODE;
            let mut filter_intra_selected = false;
            let mut best_tx_type_map = [MaybeUninit::<u8>::uninit(); 1024];
            core_impl::copy_uninit_bytes(
                &mut best_tx_type_map[..n_blk],
                core::slice::from_raw_parts((*xd).tx_type_map as *const MaybeUninit<u8>, n_blk),
            );
            (*mbmi).filter_intra_mode_info.use_filter_intra = 1;
            for fi_mode in (FILTER_DC_PRED as u8)..(FILTER_INTRA_MODES as u8) {
                (*mbmi).filter_intra_mode_info.filter_intra_mode = fi_mode;
                let mut rd_stats_y_fi = RD_STATS {
                    rate: 0,
                    zero_rate: 0,
                    dist: 0,
                    rdcost: 0,
                    sse: 0,
                    skip_txfm: 0,
                };
                av1_pick_uniform_tx_size_type_yrd(cpi, x, &raw mut rd_stats_y_fi, bsize, best_rd);
                if rd_stats_y_fi.rate == i32::MAX {
                    continue;
                }
                let this_rate_tmp =
                    rd_stats_y_fi.rate + intra_mode_info_cost_y(cpi, x, mbmi, bsize, mode_cost, 0);
                let this_rd_tmp = core_impl::rd_cost_from_rate_dist(
                    (*x).rdmult,
                    this_rate_tmp,
                    rd_stats_y_fi.dist,
                );
                if this_rd_tmp != i64::MAX && this_rd_tmp / 2 > best_rd {
                    break;
                }
                if this_rd_tmp < best_rd_so_far {
                    best_tx_size = (*mbmi).tx_size;
                    core_impl::copy_uninit_bytes(
                        &mut best_tx_type_map[..n_blk],
                        core::slice::from_raw_parts(
                            (*xd).tx_type_map as *const MaybeUninit<u8>,
                            n_blk,
                        ),
                    );
                    best_fi_mode = fi_mode;
                    *rd_stats_y = rd_stats_y_fi;
                    filter_intra_selected = true;
                    best_rd_so_far = this_rd_tmp;
                }
            }
            (*mbmi).tx_size = best_tx_size;
            core_impl::copy_uninit_bytes(
                core::slice::from_raw_parts_mut((*xd).tx_type_map as *mut MaybeUninit<u8>, n_blk),
                &best_tx_type_map[..n_blk],
            );
            if filter_intra_selected {
                (*mbmi).filter_intra_mode_info.use_filter_intra = 1;
                (*mbmi).filter_intra_mode_info.filter_intra_mode = best_fi_mode;
            } else {
                (*mbmi).filter_intra_mode_info.use_filter_intra = 0;
            }
        }
    }
    if (*rd_stats_y).rate == i32::MAX {
        return 0;
    }
    let mcost = intra_mode_info_cost_y(cpi, x, mbmi, bsize, mode_cost, 0);
    *mode_cost_y = mcost;
    let rate_y = if (*rd_stats_y).skip_txfm != 0 {
        (*x).mode_costs.skip_txfm_cost[skip_ctx][1]
    } else {
        (*rd_stats_y).rate
    };
    let rdy = core_impl::rd_cost_from_rate_dist((*x).rdmult, rate_y + mcost, (*rd_stats_y).dist);
    *rd_y = rdy;
    if best_rd < i64::MAX / 2 && rdy > best_rd + (best_rd >> 2) {
        (*intra_search_state).skip_intra_modes = 1;
        return 0;
    }
    1
}

// SAFETY: caller guarantees `intra_search_state`, `cpi`, `x`, `rd_stats`,
// `rd_stats_y`, and `rd_stats_uv` are valid pointers and `(*x).e_mbd.mi[0]` is
// a valid intra `MB_MODE_INFO`.
pub unsafe extern "C-unwind" fn av1_search_intra_uv_modes_in_interframe(
    intra_search_state: *mut IntraModeSearchState,
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    bsize: BLOCK_SIZE,
    rd_stats: *mut RD_STATS,
    rd_stats_y: *const RD_STATS,
    rd_stats_uv: *mut RD_STATS,
    best_rd: i64,
) -> i32 {
    let cm = &raw const (*cpi).common;
    let xd = &raw mut (*x).e_mbd;
    let mbmi = *(*xd).mi;
    c_assert!(
        (*mbmi).ref_frame[0] as i32 == INTRA_FRAME as i32,
        c"mbmi->ref_frame[0] == INTRA_FRAME",
        c"upstream/aom/av1/encoder/intra_mode_search.c",
        1393,
        c"av1_search_intra_uv_modes_in_interframe"
    );
    let pmi = &raw mut (*mbmi).palette_mode_info;
    let try_palette = (*cpi).oxcf.tool_cfg.enable_palette
        && av1_allow_palette(
            (*cm).features.allow_screen_content_tools as i32,
            (*mbmi).bsize,
        ) != 0;
    c_assert!(
        (*intra_search_state).rate_uv_intra == i32::MAX,
        c"intra_search_state->rate_uv_intra == INT_MAX",
        c"upstream/aom/av1/encoder/intra_mode_search.c",
        1401,
        c"av1_search_intra_uv_modes_in_interframe"
    );
    let uv_tx = av1_get_tx_size(AOM_PLANE_U, xd);
    av1_rd_pick_intra_sbuv_mode(
        cpi,
        x,
        &raw mut (*intra_search_state).rate_uv_intra,
        &raw mut (*intra_search_state).rate_uv_tokenonly,
        &raw mut (*intra_search_state).dist_uvs,
        &raw mut (*intra_search_state).skip_uvs,
        bsize,
        uv_tx,
    );
    (*intra_search_state).mode_uv = (*mbmi).uv_mode;
    if try_palette {
        (*intra_search_state).pmi_uv = *pmi;
    }
    (*intra_search_state).uv_angle_delta = (*mbmi).angle_delta[PLANE_TYPE_UV as usize];
    let uv_rd = core_impl::rd_cost_from_rate_dist(
        (*x).rdmult,
        (*intra_search_state).rate_uv_tokenonly,
        (*intra_search_state).dist_uvs,
    );
    if uv_rd > best_rd {
        (*intra_search_state).skip_intra_modes = 1;
        return 0;
    }
    (*rd_stats_uv).rate = (*intra_search_state).rate_uv_tokenonly;
    (*rd_stats_uv).dist = (*intra_search_state).dist_uvs;
    (*rd_stats_uv).skip_txfm = (*intra_search_state).skip_uvs;
    (*rd_stats).skip_txfm = u8::from((*rd_stats_y).skip_txfm != 0 && (*rd_stats_uv).skip_txfm != 0);
    (*mbmi).uv_mode = (*intra_search_state).mode_uv;
    if try_palette {
        (*pmi).palette_size[1] = (*intra_search_state).pmi_uv.palette_size[1];
        core_impl::copy_uv_palette_colors(
            &mut (*pmi).palette_colors,
            &(*intra_search_state).pmi_uv.palette_colors,
        );
    }
    (*mbmi).angle_delta[PLANE_TYPE_UV as usize] = (*intra_search_state).uv_angle_delta;
    1
}

// SAFETY: caller guarantees `cpi`, `x`, `rate`, `rate_tokenonly`, `distortion`,
// `skippable`, and `ctx` are valid pointers, `(*x).e_mbd.mi[0]` is a valid
// intra `MB_MODE_INFO`, and winner-mode / palette / tx_type_map buffers cover
// `bsize`.
pub unsafe extern "C-unwind" fn av1_rd_pick_intra_sby_mode(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    rate: *mut i32,
    rate_tokenonly: *mut i32,
    distortion: *mut i64,
    skippable: *mut u8,
    bsize: BLOCK_SIZE,
    mut best_rd: i64,
    ctx: *mut PICK_MODE_CONTEXT,
) -> i64 {
    let cm = &raw const (*cpi).common;
    let xd = &raw mut (*x).e_mbd;
    let mbmi = *(*xd).mi;
    c_assert!(
        is_inter_block(mbmi) == 0,
        c"!is_inter_block(mbmi)",
        c"upstream/aom/av1/encoder/intra_mode_search.c",
        1476,
        c"av1_rd_pick_intra_sby_mode"
    );
    let mut best_model_rd = i64::MAX;
    let mut directional_mode_skip_mask = [0u8; 13];
    let mut beat_best_rd = 0i32;
    let intra_mode_cfg = &raw const (*cpi).oxcf.intra_mode_cfg;
    let pmi = &raw mut (*mbmi).palette_mode_info;
    let try_palette = (*cpi).oxcf.tool_cfg.enable_palette
        && av1_allow_palette(
            (*cm).features.allow_screen_content_tools as i32,
            (*mbmi).bsize,
        ) != 0;
    let best_palette_color_map = if try_palette {
        (&raw mut (*(*x).palette_buffer).best_palette_color_map).cast::<u8>()
    } else {
        core::ptr::null_mut()
    };
    let a_mode = av1_above_block_mode((*xd).above_mbmi);
    let l_mode = av1_left_block_mode((*xd).left_mbmi);
    let above_ctx = intra_mode_context[a_mode as usize] as usize;
    let left_ctx = intra_mode_context[l_mode as usize] as usize;
    let bmode_costs = (*x).mode_costs.y_mode_costs[above_ctx][left_ctx];
    (*mbmi).angle_delta[PLANE_TYPE_Y as usize] = 0;

    let intra_sf = &raw const (*cpi).sf.intra_sf;
    let hog_lvl = (*intra_sf).intra_pruning_with_hog;
    if hog_lvl != 0 {
        prune_intra_mode_with_hog_raw(
            x,
            bsize,
            (*(*cm).seq_params).sb_size,
            core_impl::LUMA_HOG_THRESH_INTRA[(hog_lvl - 1) as usize],
            &mut directional_mode_skip_mask,
            false,
        );
    }
    (*mbmi).filter_intra_mode_info.use_filter_intra = 0;
    (*pmi).palette_size[0] = 0;
    set_mode_eval_params(cpi, x, MODE_EVAL as MODE_EVAL_TYPE);

    let mut best_mbmi = *mbmi;
    let multi_winner = (*cpi).sf.winner_mode_sf.multi_winner_mode_type;
    let max_winner_mode_count = winner_mode_count_allowed[multi_winner as usize];
    zero_winner_mode_stats(bsize, max_winner_mode_count, (*x).winner_mode_stats);
    (*x).winner_mode_count = 0;

    let mut top_intra_model_rd = [i64::MAX; 4];
    let mut intra_modes_rd_cost = [[i64::MAX; 9]; 13];
    let n_blk = (*ctx).num_4x4_blk as usize;
    let is_allintra = (*cpi).oxcf.mode as i32 == ALLINTRA as i32;
    let reorder_delta = (*intra_sf).prune_luma_odd_delta_angles_in_intra;
    let max_model_cnt = (*intra_sf).top_intra_model_count_allowed;
    let adapt_neighbors = (*intra_sf).adapt_top_model_rd_count_using_neighbors;
    let cached_mode = if (*x).use_mb_mode_cache != 0 {
        Some((*(*x).mb_mode_cache).mode)
    } else {
        None
    };
    let skip_cfg = core_impl::IntraYModeSkipConfig {
        enable_diagonal_intra: (*intra_mode_cfg).enable_diagonal_intra,
        enable_directional_intra: (*intra_mode_cfg).enable_directional_intra,
        enable_smooth_intra: (*intra_mode_cfg).enable_smooth_intra,
        enable_paeth_intra: (*intra_mode_cfg).enable_paeth_intra,
        enable_angle_delta: (*intra_mode_cfg).enable_angle_delta,
        disable_smooth_intra: (*intra_sf).disable_smooth_intra,
        prune_filter_intra_level: (*intra_sf).prune_filter_intra_level,
        intra_y_mode_mask: (*intra_sf).intra_y_mode_mask
            [max_txsize_lookup[bsize as usize] as usize],
        use_angle_delta_for_bsize: av1_use_angle_delta(bsize) != 0,
        cached_mode,
    };
    let tx_size_model = (TX_32X32 as i32).min(max_txsize_lookup[bsize as usize] as i32) as TX_SIZE;
    let left_mode = (*xd).left_available.then(|| (*(*xd).left_mbmi).mode);
    let above_mode = (*xd).up_available.then(|| (*(*xd).above_mbmi).mode);

    let mode_end = PAETH_PRED as i32 - DC_PRED as i32 + 1 + 6 * 8;
    for mode_idx in (INTRA_MODE_START as i32)..mode_end {
        let (mode, angle_delta) = core_impl::y_mode_and_delta_angle(mode_idx, reorder_delta);
        (*mbmi).mode = mode;
        (*mbmi).angle_delta[PLANE_TYPE_Y as usize] = angle_delta;
        let luma_delta_angle = i32::from(angle_delta);
        if core_impl::should_skip_intra_y_mode(
            &skip_cfg,
            mode,
            luma_delta_angle,
            &directional_mode_skip_mask,
        ) {
            continue;
        }
        if core_impl::prune_luma_odd_delta_angles_using_rd_cost(
            mode,
            luma_delta_angle,
            &intra_modes_rd_cost[mode as usize],
            best_rd,
            reorder_delta,
        ) {
            continue;
        }
        let this_model_rd =
            intra_model_rd_raw(cm, x, 0, bsize, tx_size_model, 1, (*cpi).do_border_pad);
        let prune_idx = core_impl::get_model_rd_index_for_pruning(
            max_model_cnt,
            adapt_neighbors,
            mode,
            left_mode,
            above_mode,
            (*x).qindex,
        );
        if core_impl::prune_intra_y_mode(
            this_model_rd,
            &mut best_model_rd,
            &mut top_intra_model_rd,
            max_model_cnt as usize,
            prune_idx as usize,
        ) {
            continue;
        }
        let mut this_rd_stats = RD_STATS {
            rate: 0,
            zero_rate: 0,
            dist: 0,
            rdcost: 0,
            sse: 0,
            skip_txfm: 0,
        };
        av1_pick_uniform_tx_size_type_yrd(cpi, x, &raw mut this_rd_stats, bsize, best_rd);
        let mut this_rate_tokenonly = this_rd_stats.rate;
        let this_distortion = this_rd_stats.dist;
        let s = this_rd_stats.skip_txfm;
        if this_rate_tokenonly == i32::MAX {
            continue;
        }
        if (*xd).lossless[(*mbmi).segment_id() as usize] == 0
            && block_signals_txsize((*mbmi).bsize) != 0
        {
            this_rate_tokenonly -= tx_size_cost(x, bsize, (*mbmi).tx_size);
        }
        let this_rate = this_rd_stats.rate
            + intra_mode_info_cost_y(cpi, x, mbmi, bsize, bmode_costs[mode as usize], 0);
        let mut this_rd =
            core_impl::rd_cost_from_rate_dist((*x).rdmult, this_rate, this_distortion);
        if is_allintra && this_rd != i64::MAX {
            this_rd = (this_rd as f64 * intra_rd_variance_factor_raw(cpi, x, bsize)) as i64;
        }
        intra_modes_rd_cost[mode as usize][(luma_delta_angle + MAX_ANGLE_DELTA + 1) as usize] =
            this_rd;
        store_winner_mode_stats(
            cpi,
            x,
            mbmi,
            core::ptr::null_mut(),
            core::ptr::null_mut(),
            core::ptr::null_mut(),
            0 as THR_MODES,
            core::ptr::null_mut(),
            bsize,
            this_rd,
            multi_winner as i32,
            1,
        );
        if this_rd < best_rd {
            best_mbmi = *mbmi;
            best_rd = this_rd;
            beat_best_rd = 1;
            *rate = this_rate;
            *rate_tokenonly = this_rate_tokenonly;
            *distortion = this_distortion;
            *skippable = s;
            core_impl::copy_uninit_bytes(
                core::slice::from_raw_parts_mut((*ctx).tx_type_map as *mut MaybeUninit<u8>, n_blk),
                core::slice::from_raw_parts((*xd).tx_type_map as *const MaybeUninit<u8>, n_blk),
            );
        }
    }

    if try_palette {
        av1_rd_pick_palette_intra_sby(
            cpi,
            x,
            bsize,
            bmode_costs[DC_PRED as usize],
            &raw mut best_mbmi,
            best_palette_color_map,
            &raw mut best_rd,
            rate,
            rate_tokenonly,
            distortion,
            skippable,
            &raw mut beat_best_rd,
            ctx,
            (*ctx).tx_type_map,
        );
    }

    if beat_best_rd != 0 && av1_filter_intra_allowed_bsize(cm, bsize) != 0 {
        let prune_fi_lvl = (*intra_sf).prune_filter_intra_level;
        if prune_fi_lvl != 2 {
            let mut fi_selected = false;
            let mut best_tx_size = TX_8X8 as TX_SIZE;
            let mut fi_info = FILTER_INTRA_MODE_INFO {
                filter_intra_mode: 0,
                use_filter_intra: 0,
            };
            let mut best_tx_type_map = [MaybeUninit::<u8>::uninit(); 1024];
            (*mbmi).filter_intra_mode_info.use_filter_intra = 1;
            (*mbmi).mode = DC_PRED as PREDICTION_MODE;
            (*mbmi).palette_mode_info.palette_size[0] = 0;
            let cache_allows = (*x).use_mb_mode_cache == 0
                || (*(*x).mb_mode_cache)
                    .filter_intra_mode_info
                    .use_filter_intra
                    != 0;
            if cache_allows {
                let cached_fi = if (*x).use_mb_mode_cache != 0 {
                    Some(
                        (*(*x).mb_mode_cache)
                            .filter_intra_mode_info
                            .filter_intra_mode,
                    )
                } else {
                    None
                };
                for fi_mode in 0..(FILTER_INTRA_MODES as u8) {
                    (*mbmi).filter_intra_mode_info.filter_intra_mode = fi_mode;
                    if core_impl::should_skip_filter_intra_mode(
                        prune_fi_lvl,
                        best_mbmi.mode,
                        fi_mode,
                        cached_fi,
                    ) {
                        continue;
                    }
                    let this_model_rd =
                        intra_model_rd_raw(cm, x, 0, bsize, tx_size_model, 1, (*cpi).do_border_pad);
                    if core_impl::model_intra_yrd_should_prune(this_model_rd, &mut best_model_rd) {
                        continue;
                    }
                    let mut tokenonly_rd_stats = RD_STATS {
                        rate: 0,
                        zero_rate: 0,
                        dist: 0,
                        rdcost: 0,
                        sse: 0,
                        skip_txfm: 0,
                    };
                    av1_pick_uniform_tx_size_type_yrd(
                        cpi,
                        x,
                        &raw mut tokenonly_rd_stats,
                        bsize,
                        best_rd,
                    );
                    if tokenonly_rd_stats.rate == i32::MAX {
                        continue;
                    }
                    let this_rate = tokenonly_rd_stats.rate
                        + intra_mode_info_cost_y(
                            cpi,
                            x,
                            mbmi,
                            bsize,
                            bmode_costs[DC_PRED as usize],
                            0,
                        );
                    let mut this_rd = core_impl::rd_cost_from_rate_dist(
                        (*x).rdmult,
                        this_rate,
                        tokenonly_rd_stats.dist,
                    );
                    if is_allintra && this_rd != i64::MAX {
                        this_rd =
                            (this_rd as f64 * intra_rd_variance_factor_raw(cpi, x, bsize)) as i64;
                    }
                    store_winner_mode_stats(
                        cpi,
                        x,
                        mbmi,
                        core::ptr::null_mut(),
                        core::ptr::null_mut(),
                        core::ptr::null_mut(),
                        0 as THR_MODES,
                        core::ptr::null_mut(),
                        bsize,
                        this_rd,
                        multi_winner as i32,
                        1,
                    );
                    if this_rd < best_rd {
                        best_rd = this_rd;
                        best_tx_size = (*mbmi).tx_size;
                        fi_info = (*mbmi).filter_intra_mode_info;
                        core_impl::copy_uninit_bytes(
                            &mut best_tx_type_map[..n_blk],
                            core::slice::from_raw_parts(
                                (*xd).tx_type_map as *const MaybeUninit<u8>,
                                n_blk,
                            ),
                        );
                        *rate = this_rate;
                        *rate_tokenonly = tokenonly_rd_stats.rate;
                        *distortion = tokenonly_rd_stats.dist;
                        *skippable = tokenonly_rd_stats.skip_txfm;
                        fi_selected = true;
                    }
                }
                if fi_selected {
                    (*mbmi).mode = DC_PRED as PREDICTION_MODE;
                    (*mbmi).tx_size = best_tx_size;
                    (*mbmi).filter_intra_mode_info = fi_info;
                    core_impl::copy_uninit_bytes(
                        core::slice::from_raw_parts_mut(
                            (*ctx).tx_type_map as *mut MaybeUninit<u8>,
                            n_blk,
                        ),
                        &best_tx_type_map[..n_blk],
                    );
                    best_mbmi = *mbmi;
                }
            }
        }
    }

    if beat_best_rd == 0 {
        return i64::MAX;
    }

    let eval_intra_block_yrd = |mbmi_ptr: *mut MB_MODE_INFO,
                                best_rd_ref: &mut i64,
                                best_mbmi_ref: &mut MB_MODE_INFO|
     -> bool {
        let mut rd_stats = RD_STATS {
            rate: 0,
            zero_rate: 0,
            dist: 0,
            rdcost: 0,
            sse: 0,
            skip_txfm: 0,
        };
        let ref_best_rd = if (*cpi).sf.tx_sf.use_rd_based_breakout_for_intra_tx_search {
            *best_rd_ref
        } else {
            i64::MAX
        };
        av1_pick_uniform_tx_size_type_yrd(cpi, x, &raw mut rd_stats, bsize, ref_best_rd);
        if rd_stats.rate == i32::MAX {
            return false;
        }
        let mut this_rate_tokenonly = rd_stats.rate;
        if (*xd).lossless[(*mbmi_ptr).segment_id() as usize] == 0
            && block_signals_txsize((*mbmi_ptr).bsize) != 0
        {
            this_rate_tokenonly -= tx_size_cost(x, bsize, (*mbmi_ptr).tx_size);
        }
        let this_rate = rd_stats.rate
            + intra_mode_info_cost_y(
                cpi,
                x,
                mbmi_ptr,
                bsize,
                bmode_costs[(*mbmi_ptr).mode as usize],
                0,
            );
        let this_rd = core_impl::rd_cost_from_rate_dist((*x).rdmult, this_rate, rd_stats.dist);
        if this_rd < *best_rd_ref {
            *best_mbmi_ref = *mbmi_ptr;
            *best_rd_ref = this_rd;
            *rate = this_rate;
            *rate_tokenonly = this_rate_tokenonly;
            *distortion = rd_stats.dist;
            *skippable = rd_stats.skip_txfm;
            core_impl::copy_uninit_bytes(
                core::slice::from_raw_parts_mut((*ctx).tx_type_map as *mut MaybeUninit<u8>, n_blk),
                core::slice::from_raw_parts((*xd).tx_type_map as *const MaybeUninit<u8>, n_blk),
            );
            true
        } else {
            false
        }
    };

    if multi_winner != 0 {
        let mut best_mode_idx = 0usize;
        let mut block_width = 0i32;
        let mut block_height = 0i32;
        let color_map_dst = (*xd).plane[PLANE_TYPE_Y as usize].color_index_map;
        av1_get_block_dimensions(
            bsize,
            AOM_PLANE_Y,
            xd,
            &raw mut block_width,
            &raw mut block_height,
            core::ptr::null_mut(),
            core::ptr::null_mut(),
        );
        let map_len = (block_width * block_height) as usize;
        for mode_idx_0 in 0..((*x).winner_mode_count as usize) {
            let slot = (*x).winner_mode_stats.add(mode_idx_0);
            *mbmi = (*slot).mbmi;
            if is_winner_mode_processing_enabled(cpi, x, mbmi, 0) != 0 {
                if (*mbmi).palette_mode_info.palette_size[0] > 0 {
                    let src_map = (&raw const (*slot).color_index_map) as *const MaybeUninit<u8>;
                    core_impl::copy_uninit_bytes(
                        core::slice::from_raw_parts_mut(
                            color_map_dst as *mut MaybeUninit<u8>,
                            map_len,
                        ),
                        core::slice::from_raw_parts(src_map, map_len),
                    );
                }
                set_mode_eval_params(cpi, x, WINNER_MODE_EVAL as MODE_EVAL_TYPE);
                if eval_intra_block_yrd(mbmi, &mut best_rd, &mut best_mbmi) {
                    best_mode_idx = mode_idx_0;
                }
            }
        }
        if best_mbmi.palette_mode_info.palette_size[0] > 0 {
            let slot = (*x).winner_mode_stats.add(best_mode_idx);
            let src_map = (&raw const (*slot).color_index_map) as *const MaybeUninit<u8>;
            core_impl::copy_uninit_bytes(
                core::slice::from_raw_parts_mut(color_map_dst as *mut MaybeUninit<u8>, map_len),
                core::slice::from_raw_parts(src_map, map_len),
            );
        }
    } else if is_winner_mode_processing_enabled(cpi, x, mbmi, 0) != 0 {
        set_mode_eval_params(cpi, x, WINNER_MODE_EVAL as MODE_EVAL_TYPE);
        *mbmi = best_mbmi;
        let _ = eval_intra_block_yrd(mbmi, &mut best_rd, &mut best_mbmi);
    }

    *mbmi = best_mbmi;
    core_impl::copy_uninit_bytes(
        core::slice::from_raw_parts_mut((*xd).tx_type_map as *mut MaybeUninit<u8>, n_blk),
        core::slice::from_raw_parts((*ctx).tx_type_map as *const MaybeUninit<u8>, n_blk),
    );
    best_rd
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hog_lowbd_highbd_and_cache_agree() {
        let rows = 8usize;
        let cols = 8usize;
        let stride = 8usize;
        let mut img8 = [0u8; 64];
        let mut img16 = [0u16; 64];
        for r in 0..rows {
            for c in 0..cols {
                let v = ((r * 13 + c * 7) % 251) as u8;
                img8[r * stride + c] = v;
                img16[r * stride + c] = u16::from(v);
            }
        }
        let mut hist8 = [0.0f32; 32];
        let mut hist16 = [0.0f32; 32];
        core_impl::lowbd_generate_hog(&img8, stride, rows, cols, &mut hist8);
        core_impl::highbd_generate_hog(&img16, stride, rows, cols, &mut hist16);
        assert_eq!(hist8, hist16);

        // Keep outer border uninitialized (matching `compute_gradient_info_sb_impl`)
        // to prove `-Zmiri-recursive-validation` never views uninit outer pixels.
        let mut cache = [MaybeUninit::<PixelLevelGradientInfo>::uninit(); 64];
        crate::fast_paths::compute_gradient_info_sb_u8(&img8, stride, cols, rows, &mut cache);
        let grad_ptr = cache.as_ptr().cast::<PixelLevelGradientInfo>();
        let mut hist_cached = [0.0f32; 32];
        // SAFETY: `compute_gradient_info_sb_u8` initialized interior elements
        // `(1..rows-1, 1..cols-1)` while outer border entries stay uninitialized.
        core_impl::generate_hog_using_gradient_cache(rows, cols, &mut hist_cached, |r| unsafe {
            core::slice::from_raw_parts(grad_ptr.add(r * stride + 1), cols - 2)
        });
        assert_eq!(hist8, hist_cached);

        let mut skip = [0u8; 13];
        let scores = [-2.0, 1.0, -0.5, 0.5, -1.0, 2.0, 0.0, -3.0];
        core_impl::apply_hog_scores_to_skip_mask(&scores, 0.0, &mut skip);
        assert_eq!(skip[V_PRED as usize], 1);
        assert_eq!(skip[H_PRED as usize], 0);
        assert_eq!(skip[DC_PRED as usize], 0);
    }

    #[test]
    fn color_counting_8bit_highbd_and_threshold() {
        let mut buf = [0u8; 32];
        buf[0..4].copy_from_slice(&[10, 20, 10, 30]);
        buf[8..12].copy_from_slice(&[20, 40, 40, 10]);
        // Pass uninitialized count/output buffers (matching `palette.rs` callers)
        // to verify `-Zmiri-recursive-validation` cleanly zeroes before borrowing.
        let mut counts = MaybeUninit::<[i32; 256]>::uninit();
        let mut n = MaybeUninit::<i32>::uninit();
        // SAFETY: `buf` has 2 rows of 4 bytes at stride 8; `counts` has 256 writable slots.
        unsafe {
            av1_count_colors(
                buf.as_ptr(),
                8,
                2,
                4,
                counts.as_mut_ptr().cast::<i32>(),
                n.as_mut_ptr(),
            );
            let counts = counts.assume_init_ref();
            assert_eq!(n.assume_init(), 4);
            assert_eq!(counts[10], 3);
            assert_eq!(counts[20], 2);
            assert_eq!(counts[30], 1);
            assert_eq!(counts[40], 2);
        }

        let mut n_thr = 0i32;
        // SAFETY: `buf` has 2 rows of 4 bytes at stride 8.
        let within =
            unsafe { av1_count_colors_with_threshold(buf.as_ptr(), 8, 2, 4, 3, &raw mut n_thr) };
        assert!(!within);
        assert_eq!(n_thr, 4);

        let img10 = [0u16, 4, 8, 12, 0, 5, 8, 12];
        let mut vc = vec![0i32; 1024];
        let mut bins = [0i32; 256];
        let (nbins, ncolors) =
            core_impl::count_colors_highbd(&img10, 4, 2, 4, 10, Some(&mut vc), &mut bins);
        assert_eq!(nbins, 4);
        assert_eq!(ncolors, Some(5));

        // Exercise `av1_count_colors_highbd` shim on uninitialized count buffers
        // (both with `val_count` non-null and null).
        let mut vc_uninit = Box::new(MaybeUninit::<[i32; 1024]>::uninit());
        let mut bins_uninit = MaybeUninit::<[i32; 256]>::uninit();
        let mut num_bins_out = MaybeUninit::<i32>::uninit();
        let mut num_colors_out = MaybeUninit::<i32>::uninit();
        let src8 = (img10.as_ptr().expose_provenance() >> 1) as *const u8;
        // SAFETY: `src8` encodes `img10` (2x4 stride 4, 10-bit); output buffers
        // have sufficient writable slots for `1 << 10` and `256` entries.
        unsafe {
            av1_count_colors_highbd(
                src8,
                4,
                2,
                4,
                10,
                vc_uninit.as_mut_ptr().cast::<i32>(),
                bins_uninit.as_mut_ptr().cast::<i32>(),
                num_bins_out.as_mut_ptr(),
                num_colors_out.as_mut_ptr(),
            );
            assert_eq!(num_bins_out.assume_init(), 4);
            assert_eq!(num_colors_out.assume_init(), 5);
            assert_eq!(vc_uninit.assume_init_ref()[0], 2);
            assert_eq!(vc_uninit.assume_init_ref()[5], 1);
            assert_eq!(bins_uninit.assume_init_ref()[1], 2);

            let mut bins_only = MaybeUninit::<[i32; 256]>::uninit();
            let mut num_bins_only = MaybeUninit::<i32>::uninit();
            av1_count_colors_highbd(
                src8,
                4,
                2,
                4,
                10,
                core::ptr::null_mut(),
                bins_only.as_mut_ptr().cast::<i32>(),
                num_bins_only.as_mut_ptr(),
                core::ptr::null_mut(),
            );
            assert_eq!(num_bins_only.assume_init(), 4);
            assert_eq!(bins_only.assume_init_ref()[0], 2);
        }
    }

    #[test]
    fn y_mode_angle_pruning_and_cfl_search() {
        assert_eq!(
            core_impl::y_mode_and_delta_angle(0, 0),
            (DC_PRED as PREDICTION_MODE, 0)
        );
        let (m0, a0) = core_impl::y_mode_and_delta_angle(13, 0);
        let (m1, a1) = core_impl::y_mode_and_delta_angle(13, 1);
        assert_eq!(m0, m1);
        assert_eq!(a0, -3);
        assert_eq!(a1, core_impl::LUMA_DELTA_ANGLES_ORDER[0]);

        let mut best_model = i64::MAX;
        let mut top = [i64::MAX; 4];
        assert!(!core_impl::prune_intra_y_mode(
            500,
            &mut best_model,
            &mut top,
            4,
            2
        ));
        assert!(!core_impl::prune_intra_y_mode(
            300,
            &mut best_model,
            &mut top,
            4,
            2
        ));
        assert_eq!(best_model, 300);
        assert_eq!(top[0], 300);
        assert_eq!(top[1], 500);
        assert!(core_impl::prune_intra_y_mode(
            600,
            &mut best_model,
            &mut top,
            4,
            2
        ));

        assert_eq!(
            core_impl::cfl_idx_to_sign_and_alpha(0),
            (CFL_SIGN_NEG as CFL_SIGN_TYPE, 15)
        );
        assert_eq!(
            core_impl::cfl_idx_to_sign_and_alpha(16),
            (CFL_SIGN_ZERO as CFL_SIGN_TYPE, 0)
        );
        assert_eq!(
            core_impl::cfl_idx_to_sign_and_alpha(17),
            (CFL_SIGN_POS as CFL_SIGN_TYPE, 0)
        );
        assert_eq!(
            core_impl::cfl_idx_to_sign_and_alpha(32),
            (CFL_SIGN_POS as CFL_SIGN_TYPE, 15)
        );

        let best_idx =
            core_impl::cfl_pick_plane_parameter(5, |idx| i64::from((idx - 20).abs() * 100));
        assert_eq!(best_idx, 20);

        let mut u_arr = [rd_core::invalid_rd_stats(); 33];
        let mut v_arr = [rd_core::invalid_rd_stats(); 33];
        core_impl::cfl_pick_plane_rd(1, &mut u_arr, 20, |idx, st| {
            *st = rd_core::init_rd_stats();
            st.rate = 10 + (idx - 20).abs();
            st.dist = 100;
            st.skip_txfm = 0;
            rd_core::rd_cost_update(1024, st);
        });
        core_impl::cfl_pick_plane_rd(1, &mut v_arr, 5, |idx, st| {
            *st = rd_core::init_rd_stats();
            st.rate = 12 + (idx - 5).abs();
            st.dist = 150;
            st.skip_txfm = 0;
            rd_core::rd_cost_update(1024, st);
        });
        let cfl_cost = [[[10i32; 16]; 2]; 8];
        let (stats, alpha_idx, alpha_signs) =
            core_impl::cfl_select_best_joint_alpha(&u_arr, &v_arr, &cfl_cost, 1024, i64::MAX)
                .expect("finds best joint CfL");
        assert_eq!(stats.rate, 42);
        assert_eq!(stats.dist, 250);
        // idx 20 -> POS(2), alpha 3; idx 5 -> NEG(1), alpha 10
        assert_eq!(alpha_idx, ((3 << 4) + 10) as u8);
        assert_eq!(alpha_signs, 6);
    }

    #[test]
    fn uv_angle_search_variance_factor_and_palette_rd() {
        let (ok, best_delta) =
            core_impl::rd_pick_intra_angle_sbuv(i64::MAX, |delta, _, cur_best, cur_d| {
                let cost = i64::from((i32::from(delta) - 2).abs() * 50 + 100);
                if cost < *cur_best {
                    *cur_best = cost;
                    *cur_d = i32::from(delta);
                }
                cost
            });
        assert!(ok);
        assert_eq!(best_delta, 2);

        assert_eq!(
            core_impl::intra_rd_variance_factor_from_avgs(5, || unreachable!()),
            1.0
        );
        assert_eq!(
            core_impl::intra_rd_variance_factor_from_avgs(6, || (2.5, 2.5)),
            1.0
        );

        let (r, d, rd, skip) = core_impl::finalize_palette_mode_rate_rd(
            100,
            200,
            50,
            3,
            80,
            60,
            150,
            false,
            false,
            [10, 5],
            512,
        );
        assert_eq!(r, 100 + 80 + 50 + 10);
        assert_eq!(d, 350);
        assert_eq!(skip, 0);
        assert_eq!(rd, core_impl::rd_cost_from_rate_dist(512, r, d));

        let (rl, rdl) =
            core_impl::finalize_palette_mode_luma_rate_rd(100, 200, 50, 0, [10, 5], 512);
        assert_eq!(rl, 160);
        assert_eq!(rdl, core_impl::rd_cost_from_rate_dist(512, 160, 200));
    }
}
