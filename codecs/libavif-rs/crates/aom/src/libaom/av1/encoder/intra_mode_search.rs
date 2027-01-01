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
use core::slice;

use crate::aom_ports::mem::CONVERT_TO_SHORTPTR;
use crate::av1::common::blockd::{
    av1_allow_palette, block_signals_txsize, get_plane_block_size, get_uv_mode,
};
use crate::av1::common::common_data::{
    block_size_high, block_size_wide, intra_mode_context, max_txsize_lookup, mi_size_high,
    mi_size_wide, size_group_lookup, tx_size_2d, tx_size_high, tx_size_high_unit, tx_size_wide,
    tx_size_wide_unit, txsize_sqr_up_map,
};
use crate::av1::common::reconintra::{av1_is_directional_mode, av1_use_angle_delta};
use crate::av1::encoder::intra_mode_search_utils::get_hist_bin_idx;
use crate::av1::encoder::rd::core_impl as rd_core;
use crate::av1::encoder::rdopt_utils::winner_mode_count_allowed;
use crate::av1::encoder::types::*;
use crate::platform::Aligned32;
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
    use crate::platform::c_assert;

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

    #[inline(always)]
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

    #[inline]
    pub(crate) fn assert_not_inter_block(ok: bool, line: u32, func: &'static core::ffi::CStr) {
        c_assert!(
            ok,
            c"!is_inter_block(mbmi)",
            c"upstream/aom/av1/encoder/intra_mode_search.c",
            line,
            func
        );
    }

    #[inline]
    pub(crate) fn assert_intra_model_not_inter(ok: bool) {
        c_assert!(
            ok,
            c"!is_inter_block(xd->mi[0])",
            c"upstream/aom/av1/encoder/intra_mode_search_utils.h",
            629,
            c"intra_model_rd"
        );
    }

    #[inline]
    pub(crate) fn assert_intra_ref_frame(ok: bool, line: u32, func: &'static core::ffi::CStr) {
        c_assert!(
            ok,
            c"mbmi->ref_frame[0] == INTRA_FRAME",
            c"upstream/aom/av1/encoder/intra_mode_search.c",
            line,
            func
        );
    }

    pub(crate) struct SbuvParams {
        pub(crate) skip_cfg: IntraUvModeSkipConfig,
        pub(crate) cfl_allowed: i32,
        pub(crate) enable_cfl_intra: bool,
        pub(crate) cfl_search_range: i32,
        pub(crate) use_angle_delta: bool,
        pub(crate) chroma_hog: i32,
        pub(crate) is_intra_frame: usize,
        pub(crate) prune_smooth_chroma: bool,
        pub(crate) rdmult: i32,
        pub(crate) uv_mode_costs: [i32; 14],
        pub(crate) try_palette: bool,
    }

    pub(crate) enum SbuvOp<'a> {
        SetUvMode(UV_PREDICTION_MODE, i8),
        SetCflCache(bool),
        EvalCfl(i32, i32, bool, Option<&'a mut RD_STATS>),
        WithCflCost(&'a mut dyn FnMut(&[[[i32; 16]; 2]; 8])),
        SetCflAlpha(u8, i8),
        PruneHog(f32, &'a mut [u8; 13]),
        TxfmUvrd(i64),
        UvModeInfoCost(i32),
        SmoothChromaPrune,
        SaveBest,
        TryPalette(
            i32,
            &'a mut i64,
            &'a mut i32,
            &'a mut i32,
            &'a mut i64,
            &'a mut u8,
        ),
    }

    pub(crate) enum SbuvRes {
        Unit,
        I64(i64),
        I32(i32),
        Bool(bool),
        Uvrd(bool, RD_STATS),
    }

    #[inline(always)]
    pub(crate) fn rd_pick_intra_sbuv_mode_core(
        p: &SbuvParams,
        mut host: impl FnMut(SbuvOp<'_>) -> SbuvRes,
    ) -> (i64, i32, i32, i64, u8) {
        let mut best_rd = i64::MAX;
        let (mut rate, mut rate_tokenonly, mut distortion, mut skippable) = (0, 0, 0i64, 0u8);
        let mut state = initial_intra_mode_search_state();

        for &uv_mode in &UV_RD_SEARCH_MODE_ORDER {
            let mode_rate = p.uv_mode_costs[uv_mode as usize];
            if should_skip_intra_uv_mode(&p.skip_cfg, uv_mode, mode_rate, p.rdmult, best_rd) {
                continue;
            }
            let intra_mode = get_uv_mode(uv_mode);
            let is_dir = av1_is_directional_mode(intra_mode) != 0;
            host(SbuvOp::SetUvMode(uv_mode, 0));
            let mut tokenonly_rd_stats = RD_STATS {
                rate: 0,
                zero_rate: 0,
                dist: 0,
                rdcost: 0,
                sse: 0,
                skip_txfm: 0,
            };

            let mode_ok = if uv_mode as i32 == UV_CFL_PRED as i32 {
                if p.cfl_allowed == 0 || !p.enable_cfl_intra {
                    false
                } else {
                    c_assert!(
                        !is_dir,
                        c"!is_directional_mode",
                        c"upstream/aom/av1/encoder/intra_mode_search.c",
                        950,
                        c"av1_rd_pick_intra_sbuv_mode"
                    );
                    c_assert!(
                        p.cfl_search_range >= 1 && p.cfl_search_range <= (2 << 4) + 1,
                        c"cfl_search_range >= 1 && cfl_search_range <= CFL_MAGS_SIZE",
                        c"upstream/aom/av1/encoder/intra_mode_search.c",
                        750,
                        c"cfl_rd_pick_alpha"
                    );
                    tokenonly_rd_stats = rd_core::invalid_rd_stats();
                    host(SbuvOp::SetCflCache(true));
                    let est_u = cfl_pick_plane_parameter(p.cfl_search_range, |idx| {
                        let SbuvRes::I64(c) = host(SbuvOp::EvalCfl(1, idx, true, None)) else {
                            unreachable!();
                        };
                        c
                    });
                    let est_v = cfl_pick_plane_parameter(p.cfl_search_range, |idx| {
                        let SbuvRes::I64(c) = host(SbuvOp::EvalCfl(2, idx, true, None)) else {
                            unreachable!();
                        };
                        c
                    });
                    let mut early_reject = false;
                    if p.cfl_search_range == 1 {
                        host(SbuvOp::WithCflCost(&mut |cfl_cost| {
                            early_reject = cfl_range1_early_reject(
                                est_u,
                                est_v,
                                cfl_cost,
                                p.uv_mode_costs[UV_CFL_PRED as usize],
                                p.rdmult,
                                best_rd,
                            );
                        }));
                    }
                    if early_reject {
                        host(SbuvOp::SetCflAlpha(0, 0));
                        host(SbuvOp::SetCflCache(false));
                        false
                    } else {
                        let mut cfl_rd_arr_u = [rd_core::invalid_rd_stats(); 33];
                        let mut cfl_rd_arr_v = [rd_core::invalid_rd_stats(); 33];
                        cfl_pick_plane_rd(
                            p.cfl_search_range,
                            &mut cfl_rd_arr_u,
                            est_u,
                            |idx, st| {
                                host(SbuvOp::EvalCfl(1, idx, false, Some(st)));
                            },
                        );
                        cfl_pick_plane_rd(
                            p.cfl_search_range,
                            &mut cfl_rd_arr_v,
                            est_v,
                            |idx, st| {
                                host(SbuvOp::EvalCfl(2, idx, false, Some(st)));
                            },
                        );
                        host(SbuvOp::SetCflCache(false));
                        let mut best_joint = None;
                        host(SbuvOp::WithCflCost(&mut |cfl_cost| {
                            best_joint = cfl_select_best_joint_alpha(
                                &cfl_rd_arr_u,
                                &cfl_rd_arr_v,
                                cfl_cost,
                                p.rdmult,
                                best_rd,
                            );
                        }));
                        if let Some((stats, alpha_idx, alpha_signs)) = best_joint {
                            tokenonly_rd_stats = stats;
                            host(SbuvOp::SetCflAlpha(alpha_idx, alpha_signs));
                            true
                        } else {
                            tokenonly_rd_stats = rd_core::invalid_rd_stats();
                            host(SbuvOp::SetCflAlpha(0, 0));
                            false
                        }
                    }
                }
            } else if is_dir && p.use_angle_delta {
                if p.chroma_hog != 0 && state.dir_mode_skip_mask_ready == 0 {
                    let th = CHROMA_HOG_THRESH[p.is_intra_frame][(p.chroma_hog - 1) as usize];
                    host(SbuvOp::PruneHog(th, &mut state.directional_mode_skip_mask));
                    state.dir_mode_skip_mask_ready = 1;
                }
                if state.directional_mode_skip_mask[uv_mode as usize] != 0 {
                    false
                } else {
                    tokenonly_rd_stats.rate = i32::MAX;
                    tokenonly_rd_stats.skip_txfm = 0;
                    tokenonly_rd_stats.dist = i64::MAX;
                    let (ok, best_angle) = rd_pick_intra_angle_sbuv(
                        best_rd,
                        |delta, best_rd_in, cur_best_rd, cur_best_delta| {
                            host(SbuvOp::SetUvMode(uv_mode, delta));
                            let SbuvRes::Uvrd(ok, st) = host(SbuvOp::TxfmUvrd(best_rd_in)) else {
                                unreachable!();
                            };
                            if !ok {
                                return i64::MAX;
                            }
                            let SbuvRes::I32(icost) = host(SbuvOp::UvModeInfoCost(mode_rate))
                            else {
                                unreachable!();
                            };
                            let trd = rd_cost_from_rate_dist(p.rdmult, st.rate + icost, st.dist);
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
                        host(SbuvOp::SetUvMode(uv_mode, best_angle));
                        tokenonly_rd_stats.rate != i32::MAX
                    } else {
                        false
                    }
                }
            } else if uv_mode as i32 == UV_SMOOTH_PRED as i32 && p.prune_smooth_chroma && {
                let SbuvRes::Bool(pr) = host(SbuvOp::SmoothChromaPrune) else {
                    unreachable!();
                };
                pr
            } {
                false
            } else {
                let SbuvRes::Uvrd(ok, st) = host(SbuvOp::TxfmUvrd(best_rd)) else {
                    unreachable!();
                };
                tokenonly_rd_stats = st;
                ok
            };

            if mode_ok {
                let SbuvRes::I32(icost) = host(SbuvOp::UvModeInfoCost(mode_rate)) else {
                    unreachable!();
                };
                let this_rate = tokenonly_rd_stats.rate + icost;
                let this_rd = rd_cost_from_rate_dist(p.rdmult, this_rate, tokenonly_rd_stats.dist);
                if this_rd < best_rd {
                    host(SbuvOp::SaveBest);
                    best_rd = this_rd;
                    rate = this_rate;
                    rate_tokenonly = tokenonly_rd_stats.rate;
                    distortion = tokenonly_rd_stats.dist;
                    skippable = tokenonly_rd_stats.skip_txfm;
                }
            }
        }

        if p.try_palette {
            host(SbuvOp::TryPalette(
                p.uv_mode_costs[UV_DC_PRED as usize],
                &mut best_rd,
                &mut rate,
                &mut rate_tokenonly,
                &mut distortion,
                &mut skippable,
            ));
        }
        c_assert!(
            best_rd < i64::MAX,
            c"best_rd < INT64_MAX",
            c"upstream/aom/av1/encoder/intra_mode_search.c",
            1027,
            c"av1_rd_pick_intra_sbuv_mode"
        );
        (best_rd, rate, rate_tokenonly, distortion, skippable)
    }

    pub(crate) struct HandleYParams {
        pub(crate) mode: PREDICTION_MODE,
        pub(crate) mode_cost: i32,
        pub(crate) skip_txfm_cost: [i32; 2],
        pub(crate) rdmult: i32,
        pub(crate) best_rd: i64,
        pub(crate) use_hog: bool,
        pub(crate) hog_lvl: i32,
        pub(crate) max_cnt: i32,
        pub(crate) adapt_neighbors: i32,
        pub(crate) left_mode: Option<PREDICTION_MODE>,
        pub(crate) above_mode: Option<PREDICTION_MODE>,
        pub(crate) qindex: i32,
        pub(crate) allow_filter_intra: bool,
        pub(crate) skip_fi_in_inter: i32,
        pub(crate) n_blk: usize,
    }

    pub(crate) enum HandleYOp<'a> {
        PruneHog(f32, &'a mut [u8; 13]),
        ModelRd,
        PickTxYrd(&'a mut RD_STATS),
        ModeInfoCostY,
        SetFilterIntra(u8, u8),
        SaveTxMap(&'a mut [MaybeUninit<u8>]),
        RestoreTxMap(&'a [MaybeUninit<u8>]),
        GetTxSize,
        SetTxSize(TX_SIZE),
    }

    pub(crate) enum HandleYRes {
        Unit,
        I64(i64),
        I32(i32),
        Tx(TX_SIZE),
    }

    #[inline(always)]
    pub(crate) fn handle_intra_y_mode_core(
        p: &HandleYParams,
        state: &mut IntraModeSearchState,
        rd_stats_y: &mut RD_STATS,
        best_model_rd: &mut i64,
        top_intra_model_rd: &mut [i64],
        mut host: impl FnMut(HandleYOp<'_>) -> HandleYRes,
    ) -> Option<(i32, i64)> {
        if rd_cost_from_rate_dist(p.rdmult, p.mode_cost + p.skip_txfm_cost[0], 0) > p.best_rd {
            state.skip_intra_modes = 1;
            return None;
        }
        if p.use_hog {
            if p.hog_lvl != 0 && state.dir_mode_skip_mask_ready == 0 {
                host(HandleYOp::PruneHog(
                    LUMA_HOG_THRESH_INTER[(p.hog_lvl - 1) as usize],
                    &mut state.directional_mode_skip_mask,
                ));
                state.dir_mode_skip_mask_ready = 1;
            }
            if state.directional_mode_skip_mask[p.mode as usize] != 0 {
                return None;
            }
        }
        let HandleYRes::I64(this_model_rd) = host(HandleYOp::ModelRd) else {
            unreachable!();
        };
        let prune_idx = get_model_rd_index_for_pruning(
            p.max_cnt,
            p.adapt_neighbors,
            p.mode,
            p.left_mode,
            p.above_mode,
            p.qindex,
        );
        if prune_intra_y_mode(
            this_model_rd,
            best_model_rd,
            top_intra_model_rd,
            p.max_cnt as usize,
            prune_idx as usize,
        ) {
            return None;
        }
        *rd_stats_y = rd_core::init_rd_stats();
        host(HandleYOp::PickTxYrd(rd_stats_y));
        if p.mode as i32 == DC_PRED as i32 && p.allow_filter_intra {
            let mut try_fi = true;
            let mut best_rd_so_far = i64::MAX;
            if rd_stats_y.rate != i32::MAX {
                host(HandleYOp::SetFilterIntra(0, 0));
                let HandleYRes::I32(ic) = host(HandleYOp::ModeInfoCostY) else {
                    unreachable!();
                };
                best_rd_so_far =
                    rd_cost_from_rate_dist(p.rdmult, rd_stats_y.rate + ic, rd_stats_y.dist);
                try_fi = best_rd_so_far / 2 <= p.best_rd;
            } else if p.skip_fi_in_inter >= 1 {
                try_fi = false;
            }
            if try_fi {
                let HandleYRes::Tx(mut best_tx_size) = host(HandleYOp::GetTxSize) else {
                    unreachable!();
                };
                let mut best_fi_mode = FILTER_DC_PRED as FILTER_INTRA_MODE;
                let mut fi_sel = false;
                let mut best_tx_type_map = [MaybeUninit::<u8>::uninit(); 1024];
                host(HandleYOp::SaveTxMap(&mut best_tx_type_map[..p.n_blk]));
                for fi_mode in (FILTER_DC_PRED as u8)..(FILTER_INTRA_MODES as u8) {
                    host(HandleYOp::SetFilterIntra(1, fi_mode));
                    let mut fi_st = rd_core::init_rd_stats();
                    host(HandleYOp::PickTxYrd(&mut fi_st));
                    if fi_st.rate == i32::MAX {
                        continue;
                    }
                    let HandleYRes::I32(ic) = host(HandleYOp::ModeInfoCostY) else {
                        unreachable!();
                    };
                    let tmp_rd = rd_cost_from_rate_dist(p.rdmult, fi_st.rate + ic, fi_st.dist);
                    if tmp_rd != i64::MAX && tmp_rd / 2 > p.best_rd {
                        break;
                    }
                    if tmp_rd < best_rd_so_far {
                        let HandleYRes::Tx(txs) = host(HandleYOp::GetTxSize) else {
                            unreachable!();
                        };
                        best_tx_size = txs;
                        host(HandleYOp::SaveTxMap(&mut best_tx_type_map[..p.n_blk]));
                        best_fi_mode = fi_mode;
                        *rd_stats_y = fi_st;
                        fi_sel = true;
                        best_rd_so_far = tmp_rd;
                    }
                }
                host(HandleYOp::SetTxSize(best_tx_size));
                host(HandleYOp::RestoreTxMap(&best_tx_type_map[..p.n_blk]));
                if fi_sel {
                    host(HandleYOp::SetFilterIntra(1, best_fi_mode));
                } else {
                    host(HandleYOp::SetFilterIntra(0, best_fi_mode));
                }
            }
        }
        if rd_stats_y.rate == i32::MAX {
            return None;
        }
        let HandleYRes::I32(mcost) = host(HandleYOp::ModeInfoCostY) else {
            unreachable!();
        };
        let rate_y = if rd_stats_y.skip_txfm != 0 {
            p.skip_txfm_cost[1]
        } else {
            rd_stats_y.rate
        };
        let rdy = rd_cost_from_rate_dist(p.rdmult, rate_y + mcost, rd_stats_y.dist);
        if p.best_rd < i64::MAX / 2 && rdy > p.best_rd + (p.best_rd >> 2) {
            state.skip_intra_modes = 1;
            return None;
        }
        Some((mcost, rdy))
    }

    pub(crate) fn assert_interframe_uv_preconditions(is_intra: bool, rate_uv_max: bool) {
        assert_intra_ref_frame(is_intra, 1393, c"av1_search_intra_uv_modes_in_interframe");
        c_assert!(
            rate_uv_max,
            c"intra_search_state->rate_uv_intra == INT_MAX",
            c"upstream/aom/av1/encoder/intra_mode_search.c",
            1401,
            c"av1_search_intra_uv_modes_in_interframe"
        );
    }

    pub(crate) struct SbyParams {
        pub(crate) skip_cfg: IntraYModeSkipConfig,
        pub(crate) bmode_costs: [i32; 13],
        pub(crate) hog_lvl: i32,
        pub(crate) multi_winner: u8,
        pub(crate) use_rd_breakout_intra_tx: bool,
        pub(crate) n_blk: usize,
        pub(crate) is_allintra: bool,
        pub(crate) reorder_delta: i32,
        pub(crate) max_model_cnt: i32,
        pub(crate) adapt_neighbors: i32,
        pub(crate) left_mode: Option<PREDICTION_MODE>,
        pub(crate) above_mode: Option<PREDICTION_MODE>,
        pub(crate) qindex: i32,
        pub(crate) try_palette: bool,
        pub(crate) allow_filter_intra: bool,
        pub(crate) prune_fi_lvl: i32,
        pub(crate) cache_allows_fi: bool,
        pub(crate) cached_fi: Option<FILTER_INTRA_MODE>,
    }

    #[inline(always)]
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn extract_sby_params(
        imc: &IntraModeCfg,
        isf: &INTRA_MODE_SPEED_FEATURES,
        oxcf_mode: MODE,
        multi_winner: u8,
        use_rd_breakout_intra_tx: bool,
        bsize: BLOCK_SIZE,
        n_blk: usize,
        bmode_costs: [i32; 13],
        use_angle_delta: bool,
        try_palette: bool,
        allow_filter_intra: bool,
        qindex: i32,
        left_mode: Option<PREDICTION_MODE>,
        above_mode: Option<PREDICTION_MODE>,
        cached_mbmi: Option<&MB_MODE_INFO>,
    ) -> SbyParams {
        SbyParams {
            skip_cfg: IntraYModeSkipConfig {
                enable_diagonal_intra: imc.enable_diagonal_intra,
                enable_directional_intra: imc.enable_directional_intra,
                enable_smooth_intra: imc.enable_smooth_intra,
                enable_paeth_intra: imc.enable_paeth_intra,
                enable_angle_delta: imc.enable_angle_delta,
                disable_smooth_intra: isf.disable_smooth_intra,
                prune_filter_intra_level: isf.prune_filter_intra_level,
                intra_y_mode_mask: isf.intra_y_mode_mask
                    [max_txsize_lookup[bsize as usize] as usize],
                use_angle_delta_for_bsize: use_angle_delta,
                cached_mode: cached_mbmi.map(|m| m.mode),
            },
            bmode_costs,
            hog_lvl: isf.intra_pruning_with_hog,
            multi_winner,
            use_rd_breakout_intra_tx,
            n_blk,
            is_allintra: oxcf_mode as i32 == ALLINTRA as i32,
            reorder_delta: isf.prune_luma_odd_delta_angles_in_intra,
            max_model_cnt: isf.top_intra_model_count_allowed,
            adapt_neighbors: isf.adapt_top_model_rd_count_using_neighbors,
            left_mode,
            above_mode,
            qindex,
            try_palette,
            allow_filter_intra,
            prune_fi_lvl: isf.prune_filter_intra_level,
            cache_allows_fi: cached_mbmi
                .map_or(true, |m| m.filter_intra_mode_info.use_filter_intra != 0),
            cached_fi: cached_mbmi.map(|m| m.filter_intra_mode_info.filter_intra_mode),
        }
    }

    #[inline(always)]
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn extract_sbuv_params(
        imc: &IntraModeCfg,
        isf: &INTRA_MODE_SPEED_FEATURES,
        max_tx_size: TX_SIZE,
        y_mode: PREDICTION_MODE,
        cfl_allowed: u8,
        use_angle_delta: bool,
        is_intra_frame: bool,
        rdmult: i32,
        uv_mode_costs: [i32; 14],
        try_palette: bool,
    ) -> SbuvParams {
        SbuvParams {
            skip_cfg: IntraUvModeSkipConfig {
                enable_diagonal_intra: imc.enable_diagonal_intra,
                enable_directional_intra: imc.enable_directional_intra,
                enable_smooth_intra: imc.enable_smooth_intra,
                enable_paeth_intra: imc.enable_paeth_intra,
                intra_uv_mode_mask: isf.intra_uv_mode_mask
                    [txsize_sqr_up_map[max_tx_size as usize] as usize],
                prune_chroma_modes_using_luma_winner: isf.prune_chroma_modes_using_luma_winner,
                y_mode,
            },
            cfl_allowed: i32::from(cfl_allowed),
            enable_cfl_intra: imc.enable_cfl_intra,
            cfl_search_range: isf.cfl_search_range,
            use_angle_delta: use_angle_delta && imc.enable_angle_delta,
            chroma_hog: isf.chroma_intra_pruning_with_hog,
            is_intra_frame: usize::from(is_intra_frame),
            prune_smooth_chroma: isf.prune_smooth_intra_mode_for_chroma,
            rdmult,
            uv_mode_costs,
            try_palette,
        }
    }

    #[inline(always)]
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn extract_handle_y_params(
        isf: &INTRA_MODE_SPEED_FEATURES,
        mode: PREDICTION_MODE,
        mode_cost: i32,
        skip_txfm_cost: [i32; 2],
        rdmult: i32,
        best_rd: i64,
        use_hog: bool,
        left_mode: Option<PREDICTION_MODE>,
        above_mode: Option<PREDICTION_MODE>,
        qindex: i32,
        allow_filter_intra: bool,
        n_blk: usize,
    ) -> HandleYParams {
        HandleYParams {
            mode,
            mode_cost,
            skip_txfm_cost,
            rdmult,
            best_rd,
            use_hog,
            hog_lvl: isf.intra_pruning_with_hog,
            max_cnt: isf.top_intra_model_count_allowed,
            adapt_neighbors: isf.adapt_top_model_rd_count_using_neighbors,
            left_mode,
            above_mode,
            qindex,
            allow_filter_intra,
            skip_fi_in_inter: isf.skip_filter_intra_in_inter_frames,
            n_blk,
        }
    }

    #[inline]
    pub(crate) fn set_cfl_alpha_for_plane(
        mbmi: &mut MB_MODE_INFO,
        plane: i32,
        cfl_idx: i32,
    ) -> (i8, u8) {
        let (sign, alpha) = cfl_idx_to_sign_and_alpha(cfl_idx);
        let prev = (mbmi.cfl_alpha_signs, mbmi.cfl_alpha_idx);
        let ds = CFL_SIGN_NEG as i32;
        mbmi.cfl_alpha_signs =
            if crate::av1::common::cfl::get_cfl_pred_type(plane) as i32 == CFL_PRED_U as i32 {
                (sign as i32 * CFL_SIGNS as i32 + ds - 1) as i8
            } else {
                (ds * CFL_SIGNS as i32 + sign as i32 - 1) as i8
            };
        mbmi.cfl_alpha_idx = ((alpha << CFL_ALPHABET_SIZE_LOG2) + alpha) as u8;
        prev
    }

    #[inline]
    pub(crate) fn init_palette_mbmi(mbmi: &mut MB_MODE_INFO) {
        mbmi.mode = DC_PRED as _;
        mbmi.uv_mode = UV_DC_PRED as _;
        mbmi.ref_frame = [INTRA_FRAME as _, NONE_FRAME as _];
        mbmi.palette_mode_info.palette_size = [0, 0];
    }

    #[inline]
    pub(crate) fn finish_interframe_uv_search(
        state: &mut IntraModeSearchState,
        mbmi: &mut MB_MODE_INFO,
        rd_stats: &mut RD_STATS,
        rd_stats_y: &RD_STATS,
        rd_stats_uv: &mut RD_STATS,
        rdmult: i32,
        best_rd: i64,
        try_pal: bool,
    ) -> i32 {
        state.mode_uv = mbmi.uv_mode;
        state.uv_angle_delta = mbmi.angle_delta[PLANE_TYPE_UV as usize];
        if try_pal {
            state.pmi_uv = mbmi.palette_mode_info;
        }
        if rd_cost_from_rate_dist(rdmult, state.rate_uv_tokenonly, state.dist_uvs) > best_rd {
            state.skip_intra_modes = 1;
            return 0;
        }
        rd_stats_uv.rate = state.rate_uv_tokenonly;
        rd_stats_uv.dist = state.dist_uvs;
        rd_stats_uv.skip_txfm = state.skip_uvs;
        rd_stats.skip_txfm = u8::from(rd_stats_y.skip_txfm != 0 && rd_stats_uv.skip_txfm != 0);
        mbmi.uv_mode = state.mode_uv;
        mbmi.angle_delta[PLANE_TYPE_UV as usize] = state.uv_angle_delta;
        if try_pal {
            mbmi.palette_mode_info.palette_size[1] = state.pmi_uv.palette_size[1];
            copy_uv_palette_colors(
                &mut mbmi.palette_mode_info.palette_colors,
                &state.pmi_uv.palette_colors,
            );
        }
        1
    }

    #[inline(always)]
    pub(crate) fn finalize_yrd(
        st: &RD_STATS,
        tx_size_cost_val: i32,
        sub_txc: bool,
        lossless: bool,
        bsize: BLOCK_SIZE,
        mode_info_cost: i32,
        rdmult: i32,
        apply_vf: bool,
        var_factor: impl FnOnce() -> f64,
        tx_size: TX_SIZE,
        fii: FILTER_INTRA_MODE_INFO,
    ) -> SbyRes {
        if st.rate == i32::MAX {
            return SbyRes::Eval(false, 0, 0, 0, 0, i64::MAX, tx_size, fii);
        }
        let mut rtok = st.rate;
        if sub_txc && !lossless && block_signals_txsize(bsize) != 0 {
            rtok -= tx_size_cost_val;
        }
        let tr = st.rate + mode_info_cost;
        let mut trd = rd_cost_from_rate_dist(rdmult, tr, st.dist);
        if apply_vf && trd != i64::MAX {
            trd = (trd as f64 * var_factor()) as i64;
        }
        SbyRes::Eval(true, tr, rtok, st.dist, st.skip_txfm, trd, tx_size, fii)
    }

    #[inline]
    pub(crate) fn apply_palette_uv_state(state: &IntraModeSearchState, mbmi: &mut MB_MODE_INFO) {
        mbmi.uv_mode = state.mode_uv;
        mbmi.palette_mode_info.palette_size[1] = state.pmi_uv.palette_size[1];
        mbmi.angle_delta[PLANE_TYPE_UV as usize] = state.uv_angle_delta;
        if mbmi.palette_mode_info.palette_size[1] > 0 {
            copy_uv_palette_colors(
                &mut mbmi.palette_mode_info.palette_colors,
                &state.pmi_uv.palette_colors,
            );
        }
    }

    #[inline]
    pub(crate) fn hog_cache_offset(
        plane: usize,
        sb_size: BLOCK_SIZE,
        ss_x: i32,
        ss_y: i32,
        mi_row: i32,
        mi_col: i32,
    ) -> (usize, isize) {
        let sb_w = (block_size_wide[sb_size as usize] as i32 >> ss_x) as usize;
        let off = (sb_w as i32)
            * ((mi_row & (mi_size_high[sb_size as usize] as i32 - 1)) << (MI_SIZE_LOG2 - ss_y))
            + ((mi_col & (mi_size_wide[sb_size as usize] as i32 - 1)) << (MI_SIZE_LOG2 - ss_x));
        (sb_w, (plane as i32 * MAX_SB_SQUARE + off) as isize)
    }

    #[inline]
    pub(crate) fn model_rd_plane_offsets(
        row: i32,
        col: i32,
        src_stride: i32,
        dst_stride: i32,
    ) -> (isize, isize) {
        (
            (row as isize * src_stride as isize + col as isize) << 2,
            (row as isize * dst_stride as isize + col as isize) << 2,
        )
    }

    pub(crate) enum SbyOp<'a> {
        PruneHog(f32, &'a mut [u8; 13]),
        SetModeAngle(PREDICTION_MODE, i8),
        ModelRd,
        EvalYMode(i64, i32, bool),
        StoreWinner(i64),
        AcceptBest(i32, i32, i64, u8),
        TryPalette(&'a mut i64, &'a mut i32),
        BeginFilterIntra,
        SetFilterIntraMode(u8),
        EvalFilterIntra(i64, i32),
        SaveTxMap(&'a mut [MaybeUninit<u8>]),
        ApplyFilterIntra(TX_SIZE, FILTER_INTRA_MODE_INFO, &'a [MaybeUninit<u8>]),
        GetBestMode,
        WinnerCount,
        PrepWinnerSlot(usize),
        ApplyWinnerColorMap(usize),
        PrepSingleWinner,
        Finish,
    }

    pub(crate) enum SbyRes {
        Unit,
        Usize(usize),
        OptMode(Option<PREDICTION_MODE>),
        I64(i64),
        Mode(PREDICTION_MODE),
        Eval(
            bool,
            i32,
            i32,
            i64,
            u8,
            i64,
            TX_SIZE,
            FILTER_INTRA_MODE_INFO,
        ),
    }

    #[inline(always)]
    pub(crate) fn rd_pick_intra_sby_mode_core(
        p: &SbyParams,
        mut best_rd: i64,
        mut host: impl FnMut(SbyOp<'_>) -> SbyRes,
    ) -> i64 {
        let mut best_model_rd = i64::MAX;
        let mut dir_skip_mask = [0u8; 13];
        let mut beat_best_rd = 0i32;
        if p.hog_lvl != 0 {
            host(SbyOp::PruneHog(
                LUMA_HOG_THRESH_INTRA[(p.hog_lvl - 1) as usize],
                &mut dir_skip_mask,
            ));
        }
        let mut top_intra_model_rd = [i64::MAX; 4];
        let mut intra_modes_rd_cost = [[i64::MAX; 9]; 13];
        let mode_end = PAETH_PRED as i32 - DC_PRED as i32 + 1 + 6 * 8;

        for mode_idx in (INTRA_MODE_START as i32)..mode_end {
            let (mode, angle_delta) = y_mode_and_delta_angle(mode_idx, p.reorder_delta);
            // The original writes the mode before the checks below. Nothing
            // reads it before the next one, except after the last iteration.
            let last = mode_idx == mode_end - 1;
            if last {
                host(SbyOp::SetModeAngle(mode, angle_delta));
            }
            let luma_delta_angle = i32::from(angle_delta);
            if should_skip_intra_y_mode(&p.skip_cfg, mode, luma_delta_angle, &dir_skip_mask) {
                continue;
            }
            if prune_luma_odd_delta_angles_using_rd_cost(
                mode,
                luma_delta_angle,
                &intra_modes_rd_cost[mode as usize],
                best_rd,
                p.reorder_delta,
            ) {
                continue;
            }
            if !last {
                host(SbyOp::SetModeAngle(mode, angle_delta));
            }
            let SbyRes::I64(this_model_rd) = host(SbyOp::ModelRd) else {
                unreachable!();
            };
            let prune_idx = get_model_rd_index_for_pruning(
                p.max_model_cnt,
                p.adapt_neighbors,
                mode,
                p.left_mode,
                p.above_mode,
                p.qindex,
            );
            if prune_intra_y_mode(
                this_model_rd,
                &mut best_model_rd,
                &mut top_intra_model_rd,
                p.max_model_cnt as usize,
                prune_idx as usize,
            ) {
                continue;
            }
            let SbyRes::Eval(ok, this_rate, this_rate_tok, this_dist, sk, this_rd, _, _) = host(
                SbyOp::EvalYMode(best_rd, p.bmode_costs[mode as usize], p.is_allintra),
            ) else {
                unreachable!();
            };
            if !ok {
                continue;
            }
            intra_modes_rd_cost[mode as usize][(luma_delta_angle + MAX_ANGLE_DELTA + 1) as usize] =
                this_rd;
            host(SbyOp::StoreWinner(this_rd));
            if this_rd < best_rd {
                best_rd = this_rd;
                beat_best_rd = 1;
                host(SbyOp::AcceptBest(this_rate, this_rate_tok, this_dist, sk));
            }
        }

        if p.try_palette {
            host(SbyOp::TryPalette(&mut best_rd, &mut beat_best_rd));
        }

        if beat_best_rd != 0 && p.allow_filter_intra && p.prune_fi_lvl != 2 {
            let mut fi_sel = false;
            let mut best_tx_size = TX_8X8 as TX_SIZE;
            let mut fi_info = FILTER_INTRA_MODE_INFO {
                filter_intra_mode: 0,
                use_filter_intra: 0,
            };
            let mut best_tx_type_map = [MaybeUninit::<u8>::uninit(); 1024];
            host(SbyOp::BeginFilterIntra);
            if p.cache_allows_fi {
                let SbyRes::Mode(best_mode_so_far) = host(SbyOp::GetBestMode) else {
                    unreachable!();
                };
                for fi_mode in 0..(FILTER_INTRA_MODES as u8) {
                    host(SbyOp::SetFilterIntraMode(fi_mode));
                    if should_skip_filter_intra_mode(
                        p.prune_fi_lvl,
                        best_mode_so_far,
                        fi_mode,
                        p.cached_fi,
                    ) {
                        continue;
                    }
                    let SbyRes::I64(this_model_rd) = host(SbyOp::ModelRd) else {
                        unreachable!();
                    };
                    if model_intra_yrd_should_prune(this_model_rd, &mut best_model_rd) {
                        continue;
                    }
                    let SbyRes::Eval(
                        ok,
                        this_rate,
                        this_rate_tok,
                        this_dist,
                        sk,
                        this_rd,
                        txs,
                        fii,
                    ) = host(SbyOp::EvalFilterIntra(
                        best_rd,
                        p.bmode_costs[DC_PRED as usize],
                    ))
                    else {
                        unreachable!();
                    };
                    if !ok {
                        continue;
                    }
                    host(SbyOp::StoreWinner(this_rd));
                    if this_rd < best_rd {
                        best_rd = this_rd;
                        best_tx_size = txs;
                        fi_info = fii;
                        host(SbyOp::SaveTxMap(&mut best_tx_type_map[..p.n_blk]));
                        host(SbyOp::AcceptBest(this_rate, this_rate_tok, this_dist, sk));
                        fi_sel = true;
                    }
                }
                if fi_sel {
                    host(SbyOp::ApplyFilterIntra(
                        best_tx_size,
                        fi_info,
                        &best_tx_type_map[..p.n_blk],
                    ));
                }
            }
        }

        if beat_best_rd == 0 {
            return i64::MAX;
        }
        if p.multi_winner != 0 {
            let SbyRes::Usize(wcount) = host(SbyOp::WinnerCount) else {
                unreachable!();
            };
            let mut best_i = 0usize;
            for i in 0..wcount {
                let SbyRes::OptMode(Some(wmode)) = host(SbyOp::PrepWinnerSlot(i)) else {
                    continue;
                };
                let rbr = if p.use_rd_breakout_intra_tx {
                    best_rd
                } else {
                    i64::MAX
                };
                let SbyRes::Eval(ok, tr, rtok, d, sk, trd, _, _) =
                    host(SbyOp::EvalYMode(rbr, p.bmode_costs[wmode as usize], false))
                else {
                    unreachable!();
                };
                if ok && trd < best_rd {
                    best_rd = trd;
                    host(SbyOp::AcceptBest(tr, rtok, d, sk));
                    best_i = i;
                }
            }
            host(SbyOp::ApplyWinnerColorMap(best_i));
        } else if let SbyRes::OptMode(Some(wmode)) = host(SbyOp::PrepSingleWinner) {
            let rbr = if p.use_rd_breakout_intra_tx {
                best_rd
            } else {
                i64::MAX
            };
            let SbyRes::Eval(ok, tr, rtok, d, sk, trd, _, _) =
                host(SbyOp::EvalYMode(rbr, p.bmode_costs[wmode as usize], false))
            else {
                unreachable!();
            };
            if ok && trd < best_rd {
                best_rd = trd;
                host(SbyOp::AcceptBest(tr, rtok, d, sk));
            }
        }
        host(SbyOp::Finish);
        best_rd
    }
}

mod env {
    use core::mem::MaybeUninit;
    use core::ptr::{copy_nonoverlapping as cpy, null as np, null_mut as nm};
    use core::slice::{from_raw_parts as rp, from_raw_parts_mut as rpm};

    use super::search::IntraEnv;
    use super::*;
    use crate::aom_dsp::avg::aom_satd_c as satd_c;
    use crate::aom_ports::mem::CONVERT_TO_SHORTPTR as sp16;
    use crate::av1::common::av1_common_int::{
        av1_num_planes as npl, frame_is_intra_only as is_io, max_block_high as max_bh,
        max_block_wide as max_bw,
    };
    use crate::av1::common::av1_rtcd::av1_nn_predict as nn_pred;
    use crate::av1::common::blockd::{
        av1_above_block_mode as abv_m, av1_get_block_dimensions as blk_dim,
        av1_get_tx_size as get_tx, av1_left_block_mode as lft_m, get_bit_depth_info as bd_info,
        is_cur_buf_hbd as is_hbd, is_inter_block as is_inter,
    };
    use crate::av1::common::cfl::{
        clear_cfl_dc_pred_cache_flags as clr_cfl, is_cfl_allowed as cfl_ok,
    };
    use crate::av1::common::pred_common::av1_get_skip_txfm_context as sk_ctx;
    use crate::av1::common::reconintra::{
        av1_filter_intra_allowed_bsize as fi_ok, av1_predict_intra_block_facade as pred_in,
    };
    use crate::av1::encoder::block::zero_winner_mode_stats as zero_win;
    use crate::av1::encoder::encodeframe::av1_get_perpixel_variance_facade as pp_var;
    use crate::av1::encoder::encodemb::{
        av1_encode_intra_block_plane as enc_in, av1_subtract_block as sub_blk,
    };
    use crate::av1::encoder::hybrid_fwd_txfm::av1_quick_txfm as qtxfm;
    use crate::av1::encoder::intra_mode_search_utils::{
        intra_mode_info_cost_uv as uv_icost, intra_mode_info_cost_y as y_icost,
    };
    use crate::av1::encoder::palette::{
        av1_rd_pick_palette_intra_sbuv as pal_uv, av1_rd_pick_palette_intra_sby as pal_y,
    };
    use crate::av1::encoder::rd::{av1_init_rd_stats as init_rd, av1_rd_cost_update as rd_upd};
    use crate::av1::encoder::rdopt_utils::{
        is_winner_mode_processing_enabled as win_en, set_mode_eval_params as set_mep,
        store_cfl_required_rdo as cfl_req, store_winner_mode_stats as store_win,
    };
    use crate::av1::encoder::tx_search::{
        av1_pick_uniform_tx_size_type_yrd as pick_yrd, av1_txfm_rd_in_plane as txfm_pl,
        av1_txfm_uvrd as txfm_uv, tx_size_cost as tx_cost,
    };

    #[derive(Clone, Copy)]
    pub(super) struct Ptrs {
        pub(super) cpi: *const AV1_COMP,
        pub(super) x: *mut MACROBLOCK,
        pub(super) st: *mut IntraModeSearchState,
        pub(super) ctx: *mut PICK_MODE_CONTEXT,
        pub(super) ctxc: *const PICK_MODE_CONTEXT,
        pub(super) r: *mut i32,
        pub(super) rt: *mut i32,
        pub(super) d: *mut i64,
        pub(super) sk: *mut u8,
        pub(super) rds: *mut RD_STATS,
        pub(super) rds_y: *const RD_STATS,
        pub(super) rds_uv: *mut RD_STATS,
        pub(super) mcy: *mut i32,
        pub(super) rdy: *mut i64,
        pub(super) bmrd: *mut i64,
        pub(super) top: *mut i64,
    }

    impl Ptrs {
        pub(super) const NONE: Self = Self {
            cpi: np(),
            x: nm(),
            st: nm(),
            ctx: nm(),
            ctxc: np(),
            r: nm(),
            rt: nm(),
            d: nm(),
            sk: nm(),
            rds: nm(),
            rds_y: np(),
            rds_uv: nm(),
            mcy: nm(),
            rdy: nm(),
            bmrd: nm(),
            top: nm(),
        };
    }

    pub(super) type RdCb<'a> = &'a mut dyn FnMut(
        &AV1EncoderConfig,
        &SPEED_FEATURES,
        &FeatureFlags,
        &SequenceHeader,
        &MACROBLOCK,
        Option<&MB_MODE_INFO>,
        (i32, bool, bool, bool, u8, TX_SIZE, i32, i32, bool, usize),
        (Option<PREDICTION_MODE>, Option<PREDICTION_MODE>, u8, u8),
    );
    pub(super) type HyCb<'a> =
        &'a mut dyn FnMut(&mut IntraModeSearchState, &mut RD_STATS, &mut i64, &mut [i64]);
    pub(super) type IuvCb<'a> = &'a mut dyn FnMut(
        &mut IntraModeSearchState,
        &mut MB_MODE_INFO,
        &mut RD_STATS,
        &RD_STATS,
        &mut RD_STATS,
    );

    /// The accesses that are far more frequent than all operations. Their
    /// executor is small enough to be inlined at each of them.
    pub(super) enum Hot<'a> {
        /// `Op::Rd` without what must be computed first. The last argument tells
        /// whether the frame is stored with 16 bits.
        Blk(&'a mut dyn FnMut(&AV1EncoderConfig, &SequenceHeader, &MACROBLOCK, i32)),
        Mbmi(&'a mut dyn FnMut(&mut MB_MODE_INFO)),
    }

    pub(super) enum Op<'a> {
        /// With the modes of the neighbors, and with the chroma facts (CfL
        /// allowed and required, transform size), if asked for.
        Rd(bool, bool, RdCb<'a>),
        St(&'a mut dyn FnMut(&mut IntraModeSearchState)),
        Rds(&'a mut dyn FnMut(&mut RD_STATS)),
        Hy(usize, HyCb<'a>),
        Iuv(IuvCb<'a>),
        Out4(i32, i32, i64, u8),
        OutHy(i32, i64),
        HogC(isize, usize, usize, usize, &'a mut [f32; 32]),
        HogS(usize, usize, bool, &'a mut dyn FnMut(Result<&[u8], &[u16]>)),
        Nn(&'a [f32; 32], &'a mut [f32; 8]),
        StoreY(BLOCK_SIZE),
        CflCache(bool),
        CflRd(i32, BLOCK_SIZE, TX_SIZE, &'a mut RD_STATS),
        CflCost(&'a mut dyn FnMut(&[[[i32; 16]; 2]; 8])),
        UvRd(BLOCK_SIZE, i64, &'a mut RD_STATS),
        UvCost(BLOCK_SIZE, i32),
        PpVar(BLOCK_SIZE, i32),
        PalUv(
            i32,
            &'a mut MB_MODE_INFO,
            &'a mut i64,
            &'a mut i32,
            &'a mut i32,
            &'a mut i64,
            &'a mut u8,
        ),
        PalY(PalY<'a>),
        PalUvRun(BLOCK_SIZE, TX_SIZE),
        PickY(BLOCK_SIZE, i64, &'a mut RD_STATS),
        YCost(BLOCK_SIZE, i32),
        TxCost(BLOCK_SIZE, TX_SIZE),
        FiOk(BLOCK_SIZE),
        Var4(bool, i32, i32, i32),
        VarC(usize, &'a mut dyn FnMut(&mut Block4x4VarInfo)),
        SetMep(u32),
        WinInit(BLOCK_SIZE, usize),
        WinStore(BLOCK_SIZE, i64, i32),
        WinDim(BLOCK_SIZE),
        WinSlot(Option<usize>),
        /// Copies the first bytes of a map; an external one must have them.
        CopyMap(MapSrc<'a>, MapDst<'a>, usize),
    }

    pub(super) struct PalY<'a> {
        pub(super) bsize: BLOCK_SIZE,
        pub(super) dc_cost: i32,
        pub(super) use_map: bool,
        pub(super) best: &'a mut MB_MODE_INFO,
        pub(super) best_rd: &'a mut i64,
        /// Where the result goes instead of the arguments of the entry point.
        pub(super) out: Option<(&'a mut RD_STATS, &'a mut [MaybeUninit<u8>; 1024])>,
        pub(super) beat_best_rd: Option<&'a mut i32>,
    }

    pub(super) enum MapSrc<'a> {
        Ext(&'a [MaybeUninit<u8>]),
        TxType,
        CtxTxType,
        BestPalette,
        WinnerPalette(usize),
    }

    pub(super) enum MapDst<'a> {
        Ext(&'a mut [MaybeUninit<u8>]),
        TxType,
        CtxTxType,
        Palette,
    }

    pub(super) enum Res {
        Unit,
        Bool(bool),
        I32(i32),
        I64(i64),
        PairUsize(usize, usize),
    }

    // SAFETY: caller runs only the entry point that `p` was built for on the result,
    // and guarantees that
    // - `p` holds the pointers of the entry point in progress, valid for that
    //   entry point, and null where it has none;
    // - each operation uses none of the pointers that entry point lacks: `St`,
    //   `Hy`, `Iuv` and `PalUvRun` need `st`, `Rds`, `Hy` and `Iuv` the stats,
    //   `Hy` also `bmrd` and, for a count above 0, that many entries behind
    //   `top`, `Out4` and `OutHy` their outputs, `PalY` and `CopyMap` from or to
    //   `CtxTxType` the context `ctx`, and `PalY` without `out` also what `Out4`
    //   needs;
    // - block, plane and transform sizes, positions, offsets, winner indices and
    //   map lengths are those of the block in progress, whose mode info holds
    //   valid modes and sizes, and the operations come in the order of the
    //   original function, as each relies on the state the earlier ones left;
    // - a callback issues no operation, except that `VarC` may issue `Var4` and
    //   `Hy` any that uses neither `st` nor the stats.
    //
    // The lengths of the external maps of `CopyMap` are checked there instead.
    //
    // All shared `cpi`/`cm` accesses use disjoint field-level raw projections.
    #[inline(always)]
    pub(super) unsafe fn intra_env(
        p: &Ptrs,
    ) -> IntraEnv<
        impl Fn(Hot<'_>) + use<'_>,
        impl Fn(i32, BLOCK_SIZE, TX_SIZE, i32) -> i64 + use<'_>,
        impl Fn(Op<'_>) -> Res + use<'_>,
    > {
        IntraEnv::new(
            |h| {
                let (c, x) = (p.cpi, p.x);
                match h {
                    Hot::Blk(f) => {
                        let (hb, sp) = (is_hbd(&raw const (*x).e_mbd), (*c).common.seq_params);
                        f(&(*c).oxcf, &*sp, &*x, hb);
                    }
                    Hot::Mbmi(f) => f(&mut **(*x).e_mbd.mi),
                }
            },
            |pl, bs, tx, uh| model_rd(p, pl, bs, tx, uh),
            |o| exec_op(p, o),
        )
    }

    // SAFETY: as for `intra_env`. Runs the operations that are a single call, with
    // little to save and restore, and passes the others on.
    #[inline(never)]
    pub(super) unsafe fn exec_op(p: &Ptrs, op: Op<'_>) -> Res {
        use Op as O;
        use Res as R;
        let (c, x, mut out) = (p.cpi, p.x, R::Unit);
        match op {
            O::Out4(r, rt, d, sk) => (*p.r, *p.rt, *p.d, *p.sk) = (r, rt, d, sk),
            O::FiOk(bs) => out = R::Bool(fi_ok(&raw const (*c).common, bs) != 0),
            O::CflCache(on) => {
                let cf = &raw mut (*x).e_mbd.cfl;
                if on {
                    (*cf).use_dc_pred_cache = true;
                } else {
                    clr_cfl(cf);
                }
            }
            O::CflCost(f) => f(&(*x).mode_costs.cfl_cost),
            O::UvRd(bs, br, st) => out = R::Bool(txfm_uv(c, x, st, bs, br) != 0),
            O::UvCost(bs, mr) => out = R::I32(uv_icost(c, x, *(*x).e_mbd.mi, bs, mr)),
            O::PpVar(bs, pl) => {
                let (xd, sb) = (&raw mut (*x).e_mbd, &raw const (*x).plane[pl as usize].src);
                out = R::I32(pp_var(c, xd, sb, bs, pl) as i32);
            }
            O::PickY(bs, br, st) => pick_yrd(c, x, st, bs, br),
            O::YCost(bs, mc) => out = R::I32(y_icost(c, x, *(*x).e_mbd.mi, bs, mc, 0)),
            O::TxCost(bs, tx) => out = R::I32(tx_cost(x, bs, tx)),
            O::SetMep(m) => set_mep(c, x, m as _),
            O::WinStore(bs, rd, mw) => {
                let (m, f) = (*(*x).e_mbd.mi, store_win);
                f(c, x, m, nm(), nm(), nm(), 0 as _, nm(), bs, rd, mw, 1);
            }
            op => return exec_call(p, op),
        }
        out
    }

    // SAFETY: as for `intra_env`. The model RD cost of a plane, the most frequent
    // operation after the `Hot` ones, with plain arguments.
    #[inline(never)]
    unsafe fn model_rd(p: &Ptrs, pl: i32, bs: BLOCK_SIZE, tx: TX_SIZE, uh: i32) -> i64 {
        let (c, x) = (p.cpi, p.x);
        let (m, xd, pi) = (&raw const (*c).common, &raw mut (*x).e_mbd, pl as usize);
        let (xp, pd) = (&raw mut (*x).plane[pi], &raw const (*xd).plane[pi]);
        core_impl::assert_intra_model_not_inter(is_inter(*(*xd).mi) == 0);
        let (sd, cf, bi, bp) = ((*xp).src_diff, (*xp).coeff, bd_info(xd), (*c).do_border_pad);
        let (ss, ds, dw) = (
            (*xp).src.stride,
            (*pd).dst.stride,
            block_size_wide[bs as usize],
        );
        let (tw, th) = (tx_size_wide[tx as usize], tx_size_high[tx as usize]);
        let (w, h) = (max_bw(xd, bs, pl), max_bh(xd, bs, pl));
        core_impl::intra_model_rd_loop(tx, w, h, |r, k| {
            let (so, dst) = core_impl::model_rd_plane_offsets(r, k, ss, ds);
            let (sb, db) = ((*xp).src.buf.offset(so), (*pd).dst.buf.offset(dst));
            let (s1, s2, l) = (ss as isize, ds as isize, isize::from(dw));
            pred_in(m, xd, pl, k, r, tx);
            sub_blk(
                x,
                th,
                tw,
                sd,
                l,
                sb,
                s1,
                db,
                s2,
                pl,
                bs,
                k,
                r,
                DCT_DCT as _,
                bp,
            );
            qtxfm(uh, tx, bi, sd, i32::from(dw), cf);
            i64::from(satd_c(cf, tx_size_2d[tx as usize]))
        })
    }

    // SAFETY: as for `intra_env`. Runs the operations that `exec_op` passes on.
    #[inline(never)]
    unsafe fn exec_call(p: &Ptrs, op: Op<'_>) -> Res {
        use Op as O;
        use Res as R;
        let (c, x, mut out) = (p.cpi, p.x, R::Unit);
        match op {
            O::Rd(nc, uv, f) => {
                let (m, xd) = (&raw const (*c).common, &raw mut (*x).e_mbd);
                let (mb, mc) = (
                    *(*xd).mi,
                    ((*x).use_mb_mode_cache != 0).then(|| &*(*x).mb_mode_cache),
                );
                let nb = if p.ctxc.is_null() {
                    0
                } else {
                    (*p.ctxc).num_4x4_blk as usize
                };
                let (a, l) = if nc {
                    (abv_m((*xd).above_mbmi), lft_m((*xd).left_mbmi))
                } else {
                    (0, 0)
                };
                let la = (*xd).left_available.then(|| (*(*xd).left_mbmi).mode);
                let ua = (*xd).up_available.then(|| (*(*xd).above_mbmi).mode);
                let cfl = uv && (*xd).is_chroma_ref && cfl_req(m, x) != 0;
                let (k, t) = if uv {
                    (cfl_ok(xd), get_tx(AOM_PLANE_U, xd))
                } else {
                    (0, TX_4X4 as TX_SIZE)
                };
                let (h, sk) = (is_hbd(xd), sk_ctx(xd));
                let s = (
                    npl(m),
                    is_io(m) != 0,
                    (*c).do_border_pad,
                    is_inter(mb) == 0,
                    k,
                    t,
                    sk,
                    h,
                    cfl,
                    nb,
                );
                let (ox, sf, ft, sp) = (&(*c).oxcf, &(*c).sf, &(*m).features, &*(*m).seq_params);
                f(ox, sf, ft, sp, &*x, mc, s, (la, ua, a, l));
            }
            O::St(f) => f(&mut *p.st),
            O::Rds(f) => f(&mut *p.rds),
            O::Hy(n, f) => f(
                &mut *p.st,
                &mut *p.rds,
                &mut *p.bmrd,
                if n > 0 { rpm(p.top, n) } else { &mut [] },
            ),
            O::Iuv(f) => f(
                &mut *p.st,
                &mut **(*x).e_mbd.mi,
                &mut *p.rds,
                &*p.rds_y,
                &mut *p.rds_uv,
            ),
            O::OutHy(mc, rdy) => (*p.mcy, *p.rdy) = (mc, rdy),
            O::HogC(go, sw, ru, cu, h) => {
                let g = (*x).pixel_gradient_info.offset(go);
                core_impl::generate_hog_using_gradient_cache(ru, cu, h, |r| {
                    rp(g.add(r * sw + 1), cu - 2)
                });
            }
            O::HogS(pl, l, hb, f) => {
                let b = (*x).plane[pl].src.buf;
                f(if hb {
                    Err(if l > 0 { rp(sp16(b), l) } else { &[] })
                } else {
                    Ok(if l > 0 { rp(b, l) } else { &[] })
                });
            }
            O::Nn(h, sc) => {
                let (f, cfg) = (nn_pred.unwrap(), &AV1_INTRA_HOG_MODEL_NNCONFIG);
                f(h.as_ptr(), cfg, 1, sc.as_mut_ptr());
            }
            O::StoreY(bs) => {
                let xd = &raw mut (*x).e_mbd;
                let opt = (*c).optimize_seg_arr[(**(*xd).mi).segment_id() as usize];
                (*xd).cfl.store_y = 1;
                enc_in(c, x, bs, AOM_PLANE_Y, DRY_RUN_NORMAL as _, opt);
                (*xd).cfl.store_y = 0;
            }
            O::CflRd(pl, bs, tx, st) => {
                init_rd(st);
                txfm_pl(x, c, st, i64::MAX, 0, pl, bs, tx, FTXS_NONE as _);
                rd_upd((*x).rdmult, st);
                out = R::I64(st.rdcost);
            }
            O::PalUv(dc, bm, br, r, rt, d, sk) => {
                let m = (&raw mut (*(*x).palette_buffer).best_palette_color_map).cast();
                pal_uv(c, x, dc, m, bm, br, r, rt, d, sk);
            }
            O::PalY(a) => {
                let m = if a.use_map {
                    (&raw mut (*(*x).palette_buffer).best_palette_color_map).cast()
                } else {
                    nm()
                };
                let (r, rt, d, sk, tm) = if let Some((o, tm)) = a.out {
                    let o = &raw mut *o;
                    (
                        &raw mut (*o).rate,
                        nm(),
                        &raw mut (*o).dist,
                        &raw mut (*o).skip_txfm,
                        tm.as_mut_ptr().cast(),
                    )
                } else {
                    (p.r, p.rt, p.d, p.sk, (*p.ctx).tx_type_map)
                };
                let (beat, k, f) = (a.beat_best_rd.map_or(nm(), |b| &raw mut *b), p.ctx, pal_y);
                let (bs, dc, bm, br) = (a.bsize, a.dc_cost, a.best, a.best_rd);
                f(c, x, bs, dc, bm, m, br, r, rt, d, sk, beat, k, tm);
            }
            O::PalUvRun(bs, u) => {
                let (s, f) = (p.st, av1_rd_pick_intra_sbuv_mode);
                let (r, rt) = (&raw mut (*s).rate_uv_intra, &raw mut (*s).rate_uv_tokenonly);
                let (d, sk) = (&raw mut (*s).dist_uvs, &raw mut (*s).skip_uvs);
                f(c, x, r, rt, d, sk, bs, u);
            }
            O::Var4(sr, i, j, hb) => {
                let (vf, f) = (
                    (*(*c).ppi).fn_ptr[BLOCK_4X4 as usize].vf,
                    av1_calc_normalized_variance,
                );
                let (b, s) = if sr {
                    ((*x).plane[0].src.buf, (*x).plane[0].src.stride)
                } else {
                    ((*x).e_mbd.plane[0].dst.buf, (*x).e_mbd.plane[0].dst.stride)
                };
                out = R::I32(f(vf, b.offset(i as isize * s as isize + j as isize), s, hb));
            }
            O::VarC(off, f) => f(&mut *(*x).src_var_info_of_4x4_sub_blocks.add(off)),
            O::WinInit(bs, n) => {
                zero_win(bs, n as _, (*x).winner_mode_stats);
                (*x).winner_mode_count = 0;
            }
            O::WinDim(bs) => {
                let (mut w, mut h, xd) = (0, 0, &raw const (*x).e_mbd);
                blk_dim(bs, AOM_PLANE_Y, xd, &raw mut w, &raw mut h, nm(), nm());
                out = R::PairUsize((*x).winner_mode_count as usize, (w * h) as usize);
            }
            O::WinSlot(i) => {
                let mb = *(*x).e_mbd.mi;
                if let Some(k) = i {
                    *mb = (*(*x).winner_mode_stats.add(k)).mbmi;
                }
                out = R::Bool(win_en(c, x, mb, 0) != 0);
            }
            O::CopyMap(src, dst, n) => {
                let s: *const u8 = match src {
                    MapSrc::Ext(m) => {
                        check_map(n, m.len());
                        m.as_ptr().cast()
                    }
                    MapSrc::TxType => (*x).e_mbd.tx_type_map,
                    MapSrc::CtxTxType => (*p.ctx).tx_type_map,
                    MapSrc::BestPalette => {
                        (&raw const (*(*x).palette_buffer).best_palette_color_map).cast()
                    }
                    MapSrc::WinnerPalette(i) => {
                        (&raw const (*(*x).winner_mode_stats.add(i)).color_index_map).cast()
                    }
                };
                let d: *mut u8 = match dst {
                    MapDst::Ext(m) => {
                        check_map(n, m.len());
                        m.as_mut_ptr().cast()
                    }
                    MapDst::TxType => (*x).e_mbd.tx_type_map,
                    MapDst::CtxTxType => (*p.ctx).tx_type_map,
                    MapDst::Palette => (*x).e_mbd.plane[0].color_index_map,
                };
                cpy(s, d, n);
            }
            _ => unreachable!("`exec_op` handles it"),
        }
        out
    }

    #[inline(always)]
    fn check_map(n: usize, len: usize) {
        if n > len {
            fail("map too small");
        }
    }

    /// Refuses an entry point with a null argument.
    #[inline(always)]
    pub(super) fn reject_null(msg: &'static str, args: &[*const core::ffi::c_void]) {
        if args.iter().any(|a| a.is_null()) {
            fail(msg);
        }
    }

    #[cold]
    #[inline(never)]
    pub(super) fn fail(msg: &'static str) -> ! {
        panic!("intra_mode_search::env invariant violated: {msg}");
    }

    #[inline(always)]
    pub(super) fn checked_plane_len(
        rows: i32,
        cols: i32,
        stride: i32,
        elem_bytes: usize,
    ) -> (usize, usize, usize, usize) {
        let (r, c) = (rows.max(0) as usize, cols.max(0) as usize);
        if r == 0 || c == 0 {
            return (r, c, stride.max(0) as usize, 0);
        }
        if stride < 0 || stride < cols {
            fail("invalid plane stride");
        }
        let s = stride as usize;
        let span = (r - 1)
            .checked_mul(s)
            .and_then(|v| v.checked_add(c))
            .filter(|&v| {
                v.checked_mul(elem_bytes)
                    .is_some_and(|b| b <= i32::MAX as usize)
            })
            .unwrap_or_else(|| fail("plane span overflow"));
        (r, c, s, span)
    }
}

/// The intra searches in safe code. Everything they do to the encoder is an
/// operation that they hand to an executor their caller supplies.
#[forbid(unsafe_code)]
mod search {
    use core::mem::MaybeUninit;

    use super::env::{Hot, MapDst, MapSrc, Op, PalY, Res};
    use super::*;

    /// Orchestrates one entry point through executors that run its operations:
    /// `hot` the frequent accesses, `model` the model RD cost of a plane (plane,
    /// its block size, transform size, Hadamard), and `ex` everything else.
    pub(super) struct IntraEnv<H, M, F> {
        hot: H,
        model: M,
        ex: F,
    }

    impl<H, M, F> IntraEnv<H, M, F>
    where
        H: Fn(Hot<'_>),
        M: Fn(i32, BLOCK_SIZE, TX_SIZE, i32) -> i64,
        F: Fn(Op<'_>) -> Res,
    {
        #[inline(always)]
        pub(super) fn new(hot: H, model: M, ex: F) -> Self {
            Self { hot, model, ex }
        }

        #[inline(always)]
        fn exec(&self, op: Op<'_>) -> Res {
            (self.ex)(op)
        }

        #[inline(always)]
        fn read_mbmi(&self) -> MB_MODE_INFO {
            let mut out = None;
            (self.hot)(Hot::Mbmi(&mut |m| out = Some(*m)));
            out.unwrap()
        }

        fn prune_hog(&self, bsize: BLOCK_SIZE, th: f32, mask: &mut [u8; 13], is_chroma: bool) {
            let pl = if is_chroma { AOM_PLANE_U } else { AOM_PLANE_Y } as usize;
            let (
                mut sb_sz,
                mut ssx,
                mut ssy,
                mut bot,
                mut right,
                mut cached,
                mut mr,
                mut mc,
                mut st_i,
                mut hbd,
            ) = (BLOCK_64X64, 0, 0, 0, 0, false, 0, 0, 0, false);
            (self.hot)(Hot::Blk(&mut |_, sp, x, hb| {
                sb_sz = sp.sb_size;
                let (xd, pd) = (&x.e_mbd, &x.e_mbd.plane[pl]);
                (cached, ssx, ssy, bot, right, mr, mc, hbd, st_i) = (
                    x.is_sb_gradient_cached[pl],
                    pd.subsampling_x,
                    pd.subsampling_y,
                    xd.mb_to_bottom_edge,
                    xd.mb_to_right_edge,
                    xd.mi_row,
                    xd.mi_col,
                    hb != 0,
                    x.plane[pl].src.stride,
                );
            }));
            let (rows, cols) = core_impl::hog_block_dims(bsize, bot, right, ssx, ssy);
            let (ru, cu, mut hist) = (rows.max(0) as usize, cols.max(0) as usize, [0.0f32; 32]);
            if cached {
                let (sb_w, goff) = core_impl::hog_cache_offset(pl, sb_sz, ssx, ssy, mr, mc);
                self.exec(Op::HogC(goff, sb_w, ru, cu, &mut hist));
            } else {
                let st = st_i as usize;
                let len = if ru > 2 && cu > 2 {
                    (ru - 1) * st + cu
                } else {
                    0
                };
                self.exec(Op::HogS(pl, len, hbd, &mut |sl| match sl {
                    Ok(s8) => core_impl::lowbd_generate_hog(s8, st, ru, cu, &mut hist),
                    Err(s16) => core_impl::highbd_generate_hog(s16, st, ru, cu, &mut hist),
                }));
            }
            core_impl::scale_hog_for_subsampling(&mut hist, ssx, ssy);
            let mut scores = [0.0f32; 8];
            self.exec(Op::Nn(&hist, &mut scores));
            core_impl::apply_hog_scores_to_skip_mask(&scores, th, mask);
        }

        pub(super) fn run_sbuv(&self, bsize: BLOCK_SIZE, max_tx: TX_SIZE) -> i64 {
            let (mut ok_inter, mut is_cr, mut store_y, mut utx, mut params_opt) =
                (false, false, false, TX_4X4 as TX_SIZE, None);
            let mut best_mbmi = self.read_mbmi();
            let (ym, mbmi_bs) = (best_mbmi.mode, best_mbmi.bsize);
            self.exec(Op::Rd(false, true, &mut |ox, sf, feat, _, x, _, s, _| {
                (ok_inter, is_cr, store_y, utx) = (s.3, x.e_mbd.is_chroma_ref, s.8, s.5);
                let tp = ox.tool_cfg.enable_palette
                    && feat.allow_screen_content_tools
                    && av1_allow_palette(1, mbmi_bs) != 0;
                params_opt = Some(core_impl::extract_sbuv_params(
                    &ox.intra_mode_cfg,
                    &sf.intra_sf,
                    max_tx,
                    ym,
                    s.4,
                    av1_use_angle_delta(mbmi_bs) != 0,
                    s.1,
                    x.rdmult,
                    x.mode_costs.intra_uv_mode_cost[s.4 as usize][ym as usize],
                    tp,
                ));
            }));
            core_impl::assert_not_inter_block(ok_inter, 871, c"av1_rd_pick_intra_sbuv_mode");
            let mut cur = best_mbmi;
            (cur.uv_mode, cur.palette_mode_info.palette_size[1]) = (UV_DC_PRED as _, 0);
            (self.hot)(Hot::Mbmi(&mut |m| *m = cur));
            if !is_cr {
                self.exec(Op::Out4(0, 0, 0, 1));
                return i64::MAX;
            }
            if store_y {
                self.exec(Op::StoreY(mbmi_bs));
            }
            let params = params_opt.unwrap();
            let (best_rd, rv, rtv, dv, skv) =
                core_impl::rd_pick_intra_sbuv_mode_core(&params, |op| {
                    use core_impl::{SbuvOp, SbuvRes};
                    match op {
                        SbuvOp::SetUvMode(m, a) => {
                            (self.hot)(Hot::Mbmi(&mut |mb| {
                                (mb.uv_mode, mb.angle_delta[PLANE_TYPE_UV as usize]) = (m, a)
                            }));
                            SbuvRes::Unit
                        }
                        SbuvOp::SetCflCache(on) => {
                            self.exec(Op::CflCache(on));
                            SbuvRes::Unit
                        }
                        SbuvOp::EvalCfl(pl, ci, fast, stats) => {
                            let (mut ssx, mut ssy) = (0, 0);
                            (self.hot)(Hot::Blk(&mut |_, _, x, _| {
                                let pd = &x.e_mbd.plane[pl as usize];
                                (ssx, ssy) = (pd.subsampling_x, pd.subsampling_y);
                            }));
                            let (mut bs, mut prev) = (BLOCK_4X4, (0i8, 0u8));
                            (self.hot)(Hot::Mbmi(&mut |mb| {
                                bs = mb.bsize;
                                prev = core_impl::set_cfl_alpha_for_plane(mb, pl, ci);
                            }));
                            let pbs = get_plane_block_size(bs, ssx, ssy);
                            let cost = if fast {
                                (self.model)(pl, pbs, utx, 0)
                            } else {
                                let Res::I64(c) =
                                    self.exec(Op::CflRd(pl, pbs, utx, stats.unwrap()))
                                else {
                                    unreachable!()
                                };
                                c
                            };
                            (self.hot)(Hot::Mbmi(&mut |mb| {
                                (mb.cfl_alpha_signs, mb.cfl_alpha_idx) = prev
                            }));
                            SbuvRes::I64(cost)
                        }
                        SbuvOp::WithCflCost(cb) => {
                            self.exec(Op::CflCost(cb));
                            SbuvRes::Unit
                        }
                        SbuvOp::SetCflAlpha(idx, signs) => {
                            (self.hot)(Hot::Mbmi(&mut |mb| {
                                (mb.cfl_alpha_idx, mb.cfl_alpha_signs) = (idx, signs)
                            }));
                            SbuvRes::Unit
                        }
                        SbuvOp::PruneHog(th, mask) => {
                            self.prune_hog(bsize, th, mask, true);
                            SbuvRes::Unit
                        }
                        SbuvOp::TxfmUvrd(br) => {
                            let mut st = rd_core::init_rd_stats();
                            let Res::Bool(ok) = self.exec(Op::UvRd(bsize, br, &mut st)) else {
                                unreachable!()
                            };
                            SbuvRes::Uvrd(ok, st)
                        }
                        SbuvOp::UvModeInfoCost(mr) => {
                            let Res::I32(v) = self.exec(Op::UvCost(bsize, mr)) else {
                                unreachable!()
                            };
                            SbuvRes::I32(v)
                        }
                        SbuvOp::SmoothChromaPrune => {
                            let mut np = 0;
                            self.exec(Op::Rd(false, false, &mut |_, _, _, _, _, _, s, _| np = s.0));
                            let ok = (AOM_PLANE_U..np).all(|pi| {
                                let Res::I32(v) = self.exec(Op::PpVar(bsize, pi)) else {
                                    unreachable!()
                                };
                                (v as u32) < 20
                            });
                            SbuvRes::Bool(ok)
                        }
                        SbuvOp::SaveBest => {
                            best_mbmi = self.read_mbmi();
                            SbuvRes::Unit
                        }
                        SbuvOp::TryPalette(dc, br, r, rt, d, sk) => {
                            self.exec(Op::PalUv(dc, &mut best_mbmi, br, r, rt, d, sk));
                            SbuvRes::Unit
                        }
                    }
                });
            self.exec(Op::Out4(rv, rtv, dv, skv));
            (self.hot)(Hot::Mbmi(&mut |m| *m = best_mbmi));
            best_rd
        }

        fn pal_sby_common(&self, bsize: BLOCK_SIZE, best_rd: i64) -> Option<RD_STATS> {
            let mut bmp = self.read_mbmi();
            (self.hot)(Hot::Mbmi(&mut core_impl::init_palette_mbmi));
            let (mut dc, mut nb) = (0, 0usize);
            self.exec(Op::Rd(false, false, &mut |_, _, _, _, x, _, s, _| {
                dc = x.mode_costs.mbmode_cost[size_group_lookup[bsize as usize] as usize]
                    [DC_PRED as usize];
                nb = s.9;
            }));
            let (mut bttm, mut rdy, mut brp) = (
                [MaybeUninit::<u8>::uninit(); 1024],
                rd_core::invalid_rd_stats(),
                best_rd,
            );
            self.exec(Op::PalY(PalY {
                bsize,
                dc_cost: dc,
                use_map: true,
                best: &mut bmp,
                best_rd: &mut brp,
                out: Some((&mut rdy, &mut bttm)),
                beat_best_rd: None,
            }));
            let mut psize = 0usize;
            (self.hot)(Hot::Mbmi(&mut |m| {
                psize = usize::from(m.palette_mode_info.palette_size[0])
            }));
            if rdy.rate == i32::MAX || psize == 0 {
                self.exec(Op::Rds(&mut |r| r.rdcost = i64::MAX));
                return None;
            }
            let np =
                block_size_high[bsize as usize] as usize * block_size_wide[bsize as usize] as usize;
            self.exec(Op::CopyMap(MapSrc::Ext(&bttm), MapDst::TxType, nb));
            self.exec(Op::CopyMap(MapSrc::BestPalette, MapDst::Palette, np));
            Some(rdy)
        }

        pub(super) fn run_pal(&self, bsize: BLOCK_SIZE, rfc: u32, best_rd: i64) -> i32 {
            let Some(rdy) = self.pal_sby_common(bsize, best_rd) else {
                return 0;
            };
            let (mut np, mut utx) = (0, TX_4X4 as TX_SIZE);
            self.exec(Op::Rd(false, true, &mut |_, _, _, _, _, _, s, _| {
                (np, utx) = (s.0, s.5)
            }));
            if np > 1 {
                let mut need = false;
                self.exec(Op::St(&mut |s| need = s.rate_uv_intra == i32::MAX));
                if need {
                    self.exec(Op::PalUvRun(bsize, utx));
                    let mb = self.read_mbmi();
                    self.exec(Op::St(&mut |s| {
                        (s.mode_uv, s.pmi_uv, s.uv_angle_delta) = (
                            mb.uv_mode,
                            mb.palette_mode_info,
                            mb.angle_delta[PLANE_TYPE_UV as usize],
                        );
                    }));
                }
                let mut st_snap = None;
                self.exec(Op::St(&mut |s| st_snap = Some(*s)));
                let snap = st_snap.unwrap();
                (self.hot)(Hot::Mbmi(&mut |mb| {
                    core_impl::apply_palette_uv_state(&snap, mb)
                }));
            }
            let (mut ruv, mut ruv_tok, mut duv, mut skuv, mut rdm, mut skc) =
                (0, 0, 0, 0u8, 0, [0; 2]);
            self.exec(Op::St(&mut |s| {
                (ruv, ruv_tok, duv, skuv) =
                    (s.rate_uv_intra, s.rate_uv_tokenonly, s.dist_uvs, s.skip_uvs)
            }));
            self.exec(Op::Rd(false, false, &mut |_, _, _, _, x, _, s, _| {
                (rdm, skc) = (x.rdmult, x.mode_costs.skip_txfm_cost[s.6 as usize])
            }));
            let (r2, d2, rd, sk) = core_impl::finalize_palette_mode_rate_rd(
                rdy.rate,
                rdy.dist,
                rfc,
                np,
                ruv,
                ruv_tok,
                duv,
                rdy.skip_txfm != 0,
                skuv != 0,
                skc,
                rdm,
            );
            self.exec(Op::Rds(&mut |r| (r.rate, r.dist, r.rdcost) = (r2, d2, rd)));
            sk
        }

        pub(super) fn run_pal_luma(&self, bsize: BLOCK_SIZE, rfc: u32, best_rd: i64) {
            let Some(rdy) = self.pal_sby_common(bsize, best_rd) else {
                return;
            };
            let (mut rdm, mut skc) = (0, [0; 2]);
            self.exec(Op::Rd(false, false, &mut |_, _, _, _, x, _, s, _| {
                (rdm, skc) = (x.rdmult, x.mode_costs.skip_txfm_cost[s.6 as usize])
            }));
            let (r, rd) = core_impl::finalize_palette_mode_luma_rate_rd(
                rdy.rate,
                rdy.dist,
                rfc,
                rdy.skip_txfm,
                skc,
                rdm,
            );
            self.exec(Op::Rds(&mut |o| {
                (o.rate, o.dist, o.rdcost, o.skip_txfm) = (r, rdy.dist, rd, rdy.skip_txfm)
            }));
        }

        pub(super) fn run_handle_y(&self, bsize: BLOCK_SIZE, rfc: u32, best_rd: i64) -> i32 {
            let mb = self.read_mbmi();
            core_impl::assert_intra_ref_frame(
                mb.ref_frame[0] as i32 == INTRA_FRAME as i32,
                1303,
                c"av1_handle_intra_y_mode",
            );
            let tx_m = (TX_32X32 as i32).min(max_txsize_lookup[bsize as usize] as i32) as TX_SIZE;
            let Res::Bool(fi_allow) = self.exec(Op::FiOk(bsize)) else {
                unreachable!()
            };
            let (mut mc_val, mut params_opt, mut max_cnt) = (0, None, 0usize);
            self.exec(Op::Rd(false, false, &mut |ox, sf, _, _, x, _, s, n| {
                mc_val = (x.mode_costs.mbmode_cost[size_group_lookup[bsize as usize] as usize]
                    [mb.mode as usize] as u32)
                    .wrapping_add(rfc) as i32;
                let skc = x.mode_costs.skip_txfm_cost[s.6 as usize];
                max_cnt = sf.intra_sf.top_intra_model_count_allowed.max(0) as usize;
                let ad = av1_is_directional_mode(mb.mode) != 0
                    && av1_use_angle_delta(bsize) != 0
                    && ox.intra_mode_cfg.enable_angle_delta;
                params_opt = Some(core_impl::extract_handle_y_params(
                    &sf.intra_sf,
                    mb.mode,
                    mc_val,
                    skc,
                    x.rdmult,
                    best_rd,
                    ad,
                    n.0,
                    n.1,
                    x.qindex,
                    fi_allow,
                    s.9,
                ));
            }));
            let params = params_opt.unwrap();
            let mut res = None;
            self.exec(Op::Hy(max_cnt, &mut |state, rd_y, bmr, top_sl| {
                res =
                    core_impl::handle_intra_y_mode_core(&params, state, rd_y, bmr, top_sl, |op| {
                        use core_impl::{HandleYOp, HandleYRes};
                        match op {
                            HandleYOp::PruneHog(th, mask) => {
                                self.prune_hog(bsize, th, mask, false);
                                HandleYRes::Unit
                            }
                            HandleYOp::ModelRd => HandleYRes::I64((self.model)(0, bsize, tx_m, 1)),
                            HandleYOp::PickTxYrd(s) => {
                                self.exec(Op::PickY(bsize, best_rd, s));
                                HandleYRes::Unit
                            }
                            HandleYOp::ModeInfoCostY => {
                                let Res::I32(v) = self.exec(Op::YCost(bsize, mc_val)) else {
                                    unreachable!()
                                };
                                HandleYRes::I32(v)
                            }
                            HandleYOp::SetFilterIntra(u, fm) => {
                                (self.hot)(Hot::Mbmi(&mut |m| {
                                    m.filter_intra_mode_info.use_filter_intra = u;
                                    if u != 0 {
                                        m.filter_intra_mode_info.filter_intra_mode = fm;
                                    }
                                }));
                                HandleYRes::Unit
                            }
                            HandleYOp::SaveTxMap(dst) => {
                                let n = dst.len();
                                self.exec(Op::CopyMap(MapSrc::TxType, MapDst::Ext(dst), n));
                                HandleYRes::Unit
                            }
                            HandleYOp::RestoreTxMap(src) => {
                                self.exec(Op::CopyMap(MapSrc::Ext(src), MapDst::TxType, src.len()));
                                HandleYRes::Unit
                            }
                            HandleYOp::GetTxSize => HandleYRes::Tx(self.read_mbmi().tx_size),
                            HandleYOp::SetTxSize(t) => {
                                (self.hot)(Hot::Mbmi(&mut |m| m.tx_size = t));
                                HandleYRes::Unit
                            }
                        }
                    });
            }));
            if let Some((mc, rv)) = res {
                self.exec(Op::OutHy(mc, rv));
                1
            } else {
                0
            }
        }

        pub(super) fn run_inter_uv(&self, bsize: BLOCK_SIZE, best_rd: i64) -> i32 {
            let mb = self.read_mbmi();
            let mut ruv_max = false;
            self.exec(Op::St(&mut |s| ruv_max = s.rate_uv_intra == i32::MAX));
            core_impl::assert_interframe_uv_preconditions(
                mb.ref_frame[0] as i32 == INTRA_FRAME as i32,
                ruv_max,
            );
            let (mut tp, mut rdm, mut utx) = (false, 0, TX_4X4 as TX_SIZE);
            self.exec(Op::Rd(false, true, &mut |ox, _, feat, _, x, _, s, _| {
                tp = ox.tool_cfg.enable_palette
                    && av1_allow_palette(feat.allow_screen_content_tools as i32, mb.bsize) != 0;
                (rdm, utx) = (x.rdmult, s.5);
            }));
            self.exec(Op::PalUvRun(bsize, utx));
            let mut out = 0;
            self.exec(Op::Iuv(&mut |s, m, rd, ry, ruv| {
                out = core_impl::finish_interframe_uv_search(s, m, rd, ry, ruv, rdm, best_rd, tp);
            }));
            out
        }

        fn var_factor(&self, bsize: BLOCK_SIZE) -> f64 {
            let (mut speed, mut sb_sz, mut mr, mut mc, mut m_r, mut m_b, mut hbd) =
                (0, BLOCK_64X64, 0, 0, 0, 0, 0);
            (self.hot)(Hot::Blk(&mut |ox, sp, x, hb| {
                let xd = &x.e_mbd;
                (speed, sb_sz, mr, mc, m_r, m_b, hbd) = (
                    ox.speed,
                    sp.sb_size,
                    xd.mi_row,
                    xd.mi_col,
                    xd.mb_to_right_edge,
                    xd.mb_to_bottom_edge,
                    hb,
                );
            }));
            core_impl::intra_rd_variance_factor_from_avgs(speed, || {
                core_impl::compute_avg_log_variance(sb_sz, bsize, mr, mc, m_r, m_b, |i, j, off| {
                    let mut ls = 0.0;
                    self.exec(Op::VarC(off, &mut |info| {
                        ls = core_impl::update_cached_4x4_log_var(info, || {
                            let Res::I32(v) = self.exec(Op::Var4(true, i, j, hbd)) else {
                                unreachable!()
                            };
                            v
                        });
                    }));
                    let Res::I32(rv) = self.exec(Op::Var4(false, i, j, hbd)) else {
                        unreachable!()
                    };
                    (ls, (rv as f64 / 16.0).ln_1p())
                })
            })
        }

        fn eval_yrd(
            &self,
            bsize: BLOCK_SIZE,
            br: i64,
            mcost: i32,
            sub_txc: bool,
            apply_vf: bool,
        ) -> core_impl::SbyRes {
            let mut st = rd_core::init_rd_stats();
            self.exec(Op::PickY(bsize, br, &mut st));
            let ok = st.rate != i32::MAX;
            let (mut seg, mut mb_bs, mut txs, mut fii) = (
                0usize,
                BLOCK_4X4,
                TX_4X4 as TX_SIZE,
                FILTER_INTRA_MODE_INFO {
                    filter_intra_mode: 0,
                    use_filter_intra: 0,
                },
            );
            (self.hot)(Hot::Mbmi(&mut |m| {
                (seg, mb_bs, txs, fii) = (
                    m.segment_id() as usize,
                    m.bsize,
                    m.tx_size,
                    m.filter_intra_mode_info,
                );
            }));
            let (mut ll, mut rdm) = (false, 0);
            (self.hot)(Hot::Blk(&mut |_, _, x, _| {
                (rdm, ll) = (x.rdmult, x.e_mbd.lossless[seg] != 0);
            }));
            let txc = if ok && sub_txc && !ll && block_signals_txsize(mb_bs) != 0 {
                let Res::I32(v) = self.exec(Op::TxCost(bsize, txs)) else {
                    unreachable!()
                };
                v
            } else {
                0
            };
            let mic = if ok {
                let Res::I32(v) = self.exec(Op::YCost(bsize, mcost)) else {
                    unreachable!()
                };
                v
            } else {
                0
            };
            core_impl::finalize_yrd(
                &st,
                txc,
                sub_txc,
                ll,
                mb_bs,
                mic,
                rdm,
                apply_vf,
                || self.var_factor(bsize),
                txs,
                fii,
            )
        }

        pub(super) fn run_sby(&self, bsize: BLOCK_SIZE, best_rd: i64) -> i64 {
            (self.hot)(Hot::Mbmi(&mut |m| {
                (
                    m.angle_delta[PLANE_TYPE_Y as usize],
                    m.filter_intra_mode_info.use_filter_intra,
                    m.palette_mode_info.palette_size[0],
                ) = (0, 0, 0);
            }));
            let Res::Bool(fi_allow) = self.exec(Op::FiOk(bsize)) else {
                unreachable!()
            };
            let mut best_mbmi = self.read_mbmi();
            let (mut ok_inter, mut nb, mut mw, mut tp, mut dc_cost, mut params_opt) =
                (false, 0usize, 0u8, false, 0, None);
            self.exec(Op::Rd(
                true,
                false,
                &mut |ox, sf, feat, _, x, cache, s, n| {
                    let (ac, lc) = (
                        intra_mode_context[n.2 as usize] as usize,
                        intra_mode_context[n.3 as usize] as usize,
                    );
                    let bmc = x.mode_costs.y_mode_costs[ac][lc];
                    (ok_inter, nb, mw, dc_cost) = (
                        s.3,
                        s.9,
                        sf.winner_mode_sf.multi_winner_mode_type,
                        bmc[DC_PRED as usize],
                    );
                    tp = ox.tool_cfg.enable_palette
                        && av1_allow_palette(
                            feat.allow_screen_content_tools as i32,
                            best_mbmi.bsize,
                        ) != 0;
                    params_opt = Some(core_impl::extract_sby_params(
                        &ox.intra_mode_cfg,
                        &sf.intra_sf,
                        ox.mode,
                        mw,
                        sf.tx_sf.use_rd_based_breakout_for_intra_tx_search,
                        bsize,
                        nb,
                        bmc,
                        av1_use_angle_delta(bsize) != 0,
                        tp,
                        fi_allow,
                        x.qindex,
                        n.0,
                        n.1,
                        cache,
                    ));
                },
            ));
            self.exec(Op::SetMep(MODE_EVAL));
            self.exec(Op::WinInit(
                bsize,
                winner_mode_count_allowed[mw as usize] as usize,
            ));
            core_impl::assert_not_inter_block(ok_inter, 1476, c"av1_rd_pick_intra_sby_mode");
            let params = params_opt.unwrap();
            let tx_m = (TX_32X32 as i32).min(max_txsize_lookup[bsize as usize] as i32) as TX_SIZE;
            let mut win_mlen = 0usize;
            core_impl::rd_pick_intra_sby_mode_core(&params, best_rd, |op| {
                use core_impl::{SbyOp, SbyRes};
                match op {
                    SbyOp::PruneHog(th, mask) => {
                        self.prune_hog(bsize, th, mask, false);
                        SbyRes::Unit
                    }
                    SbyOp::SetModeAngle(m, a) => {
                        (self.hot)(Hot::Mbmi(&mut |mb| {
                            (mb.mode, mb.angle_delta[PLANE_TYPE_Y as usize]) = (m, a)
                        }));
                        SbyRes::Unit
                    }
                    SbyOp::ModelRd => SbyRes::I64((self.model)(0, bsize, tx_m, 1)),
                    SbyOp::EvalYMode(br, mc, vf) => self.eval_yrd(bsize, br, mc, true, vf),
                    SbyOp::StoreWinner(rd) => {
                        self.exec(Op::WinStore(bsize, rd, mw as i32));
                        SbyRes::Unit
                    }
                    SbyOp::AcceptBest(r, rt, d, sk) => {
                        self.exec(Op::Out4(r, rt, d, sk));
                        self.exec(Op::CopyMap(MapSrc::TxType, MapDst::CtxTxType, nb));
                        best_mbmi = self.read_mbmi();
                        SbyRes::Unit
                    }
                    SbyOp::TryPalette(br, beat) => {
                        self.exec(Op::PalY(PalY {
                            bsize,
                            dc_cost,
                            use_map: tp,
                            best: &mut best_mbmi,
                            best_rd: br,
                            out: None,
                            beat_best_rd: Some(beat),
                        }));
                        SbyRes::Unit
                    }
                    SbyOp::BeginFilterIntra => {
                        (self.hot)(Hot::Mbmi(&mut |mb| {
                            (
                                mb.filter_intra_mode_info.use_filter_intra,
                                mb.mode,
                                mb.palette_mode_info.palette_size[0],
                            ) = (1, DC_PRED as _, 0)
                        }));
                        SbyRes::Unit
                    }
                    SbyOp::SetFilterIntraMode(m) => {
                        (self.hot)(Hot::Mbmi(&mut |mb| {
                            mb.filter_intra_mode_info.filter_intra_mode = m
                        }));
                        SbyRes::Unit
                    }
                    SbyOp::EvalFilterIntra(br, mc) => {
                        self.eval_yrd(bsize, br, mc, false, params.is_allintra)
                    }
                    SbyOp::SaveTxMap(dst) => {
                        let n = dst.len();
                        self.exec(Op::CopyMap(MapSrc::TxType, MapDst::Ext(dst), n));
                        SbyRes::Unit
                    }
                    SbyOp::ApplyFilterIntra(txs, fii, map) => {
                        (self.hot)(Hot::Mbmi(&mut |mb| {
                            (mb.mode, mb.tx_size, mb.filter_intra_mode_info) =
                                (DC_PRED as _, txs, fii)
                        }));
                        self.exec(Op::CopyMap(MapSrc::Ext(map), MapDst::CtxTxType, map.len()));
                        best_mbmi = self.read_mbmi();
                        SbyRes::Unit
                    }
                    SbyOp::GetBestMode => SbyRes::Mode(best_mbmi.mode),
                    SbyOp::WinnerCount => {
                        let Res::PairUsize(cnt, ml) = self.exec(Op::WinDim(bsize)) else {
                            unreachable!()
                        };
                        win_mlen = ml;
                        SbyRes::Usize(cnt)
                    }
                    SbyOp::PrepWinnerSlot(i) => {
                        let Res::Bool(ok) = self.exec(Op::WinSlot(Some(i))) else {
                            unreachable!()
                        };
                        if ok {
                            let mb = self.read_mbmi();
                            if mb.palette_mode_info.palette_size[0] > 0 {
                                self.exec(Op::CopyMap(
                                    MapSrc::WinnerPalette(i),
                                    MapDst::Palette,
                                    win_mlen,
                                ));
                            }
                            self.exec(Op::SetMep(WINNER_MODE_EVAL));
                            SbyRes::OptMode(Some(mb.mode))
                        } else {
                            SbyRes::OptMode(None)
                        }
                    }
                    SbyOp::ApplyWinnerColorMap(i) => {
                        if best_mbmi.palette_mode_info.palette_size[0] > 0 {
                            self.exec(Op::CopyMap(
                                MapSrc::WinnerPalette(i),
                                MapDst::Palette,
                                win_mlen,
                            ));
                        }
                        SbyRes::Unit
                    }
                    SbyOp::PrepSingleWinner => {
                        let Res::Bool(ok) = self.exec(Op::WinSlot(None)) else {
                            unreachable!()
                        };
                        if ok {
                            self.exec(Op::SetMep(WINNER_MODE_EVAL));
                            (self.hot)(Hot::Mbmi(&mut |m| *m = best_mbmi));
                            SbyRes::OptMode(Some(best_mbmi.mode))
                        } else {
                            SbyRes::OptMode(None)
                        }
                    }
                    SbyOp::Finish => {
                        (self.hot)(Hot::Mbmi(&mut |m| *m = best_mbmi));
                        self.exec(Op::CopyMap(MapSrc::CtxTxType, MapDst::TxType, nb));
                        SbyRes::Unit
                    }
                }
            })
        }
    }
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
    let zp = if is_hbd != 0 {
        ((&raw const HIGHBD_ALL_ZEROS.0 as usize) >> 1) as *const u8
    } else {
        (&raw const ALL_ZEROS.0).cast()
    };
    vf.unwrap()(buf, stride, zp, 0, &raw mut sse) as i32
}

// SAFETY: caller guarantees `src` points to `rows` readable rows of `cols` `u8`
// samples at `stride >= cols`, `val_count` points to 256 writable (possibly
// uninitialized) `i32` slots, and `num_colors` is valid for writes.
pub unsafe extern "C-unwind" fn av1_count_colors(
    s: *const u8,
    st: i32,
    r: i32,
    c: i32,
    vc: *mut i32,
    nc: *mut i32,
) {
    let plane = env::checked_plane_len(r, c, st, 1);
    env::reject_null("null count_colors output", &[vc.cast(), nc.cast()]);
    let src = if plane.3 > 0 {
        env::reject_null("null count_colors src", &[s.cast()]);
        slice::from_raw_parts(s, plane.3)
    } else {
        &[]
    };
    vc.write_bytes(0, 256);
    *nc = core_impl::count_colors_u8(src, plane.2, plane.0, plane.1, &mut *vc.cast());
}

// SAFETY: caller guarantees `src8` is a `CONVERT_TO_BYTEPTR`-encoded pointer
// covering `rows` rows of `cols` `u16` samples at `stride`, `bit_depth <= 12`,
// `bin_val_count` points to 256 writable (possibly uninitialized) `i32` slots,
// `num_color_bins` is valid for writes, and when `val_count` is non-null, it
// covers `1 << bit_depth` writable (possibly uninitialized) `i32` slots and
// `num_colors` is valid for writes.
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C-unwind" fn av1_count_colors_highbd(
    s: *const u8,
    st: i32,
    r: i32,
    c: i32,
    bd: i32,
    vc: *mut i32,
    bvc: *mut i32,
    nb: *mut i32,
    nc: *mut i32,
) {
    if !(1..=12).contains(&bd) {
        env::fail("invalid highbd bit_depth");
    }
    env::reject_null("null highbd count output", &[bvc.cast(), nb.cast()]);
    let plane = env::checked_plane_len(r, c, st, 2);
    let src = if plane.3 > 0 {
        env::reject_null("null highbd src", &[s.cast()]);
        slice::from_raw_parts(CONVERT_TO_SHORTPTR(s), plane.3)
    } else {
        &[]
    };
    bvc.write_bytes(0, 256);
    let counts = (!vc.is_null()).then(|| {
        env::reject_null("null highbd count output", &[nc.cast()]);
        vc.write_bytes(0, 1 << bd);
        slice::from_raw_parts_mut(vc, 1 << bd)
    });
    let count = core_impl::count_colors_highbd;
    let (bins, colors) = count(src, plane.2, plane.0, plane.1, bd, counts, &mut *bvc.cast());
    *nb = bins;
    if let Some(k) = colors {
        *nc = k;
    }
}

// SAFETY: caller guarantees `src` covers `rows` readable rows of `cols` `u8`
// samples at `stride` and `num_colors` is valid for writes.
pub unsafe extern "C-unwind" fn av1_count_colors_with_threshold(
    s: *const u8,
    st: i32,
    r: i32,
    c: i32,
    th: i32,
    nc: *mut i32,
) -> bool {
    let plane = env::checked_plane_len(r, c, st, 1);
    env::reject_null("null threshold num_colors", &[nc.cast()]);
    let src = if plane.3 > 0 {
        env::reject_null("null threshold src", &[s.cast()]);
        slice::from_raw_parts(s, plane.3)
    } else {
        &[]
    };
    let (within, n) = core_impl::count_colors_with_threshold(src, plane.2, plane.0, plane.1, th);
    *nc = n;
    within
}

// SAFETY: caller guarantees `mbmi` is valid for writes and `mode_idx` is in
// `0..61`.
pub unsafe extern "C-unwind" fn set_y_mode_and_delta_angle(
    idx: i32,
    m: *mut MB_MODE_INFO,
    reord: i32,
) {
    ((*m).mode, (*m).angle_delta[PLANE_TYPE_Y as usize]) =
        core_impl::y_mode_and_delta_angle(idx, reord);
}

// SAFETY: caller guarantees `cpi`, `x`, `rate`, `rate_tokenonly`, `distortion`,
// and `skippable` are valid pointers, `(*x).e_mbd.mi[0]` is a valid intra
// `MB_MODE_INFO`, and plane/palette/CfL buffers meet intra search preconditions.
// `run_sbuv` issues the operations of the original in its order, for `bs`
// and what it reads from the encoder, none that needs a pointer missing from
// `p`, and none from a callback.
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C-unwind" fn av1_rd_pick_intra_sbuv_mode(
    c: *const AV1_COMP,
    x: *mut MACROBLOCK,
    r: *mut i32,
    rt: *mut i32,
    d: *mut i64,
    sk: *mut u8,
    bs: BLOCK_SIZE,
    tx: TX_SIZE,
) -> i64 {
    let p = env::Ptrs {
        cpi: c,
        x,
        r,
        rt,
        d,
        sk,
        ..env::Ptrs::NONE
    };
    env::reject_null(
        "null sbuv arg",
        &[c.cast(), x.cast(), r.cast(), rt.cast(), d.cast(), sk.cast()],
    );
    let env = env::intra_env(&p);
    env.run_sbuv(bs, tx)
}

// SAFETY: caller guarantees `intra_search_state`, `cpi`, `x`, `ctx`, and
// `this_rd_cost` are valid initialized pointers, and palette / tx_type_map
// buffers cover `bsize`.
// `run_pal` issues the operations of the original in its order, for `bs`
// and what it reads from the encoder, none that needs a pointer missing from
// `p`, and none from a callback.
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C-unwind" fn av1_search_palette_mode(
    s: *mut IntraModeSearchState,
    c: *const AV1_COMP,
    x: *mut MACROBLOCK,
    bs: BLOCK_SIZE,
    fc: u32,
    k: *mut PICK_MODE_CONTEXT,
    rd: *mut RD_STATS,
    br: i64,
) -> i32 {
    let p = env::Ptrs {
        st: s,
        cpi: c,
        x,
        ctx: k,
        ctxc: k,
        rds: rd,
        ..env::Ptrs::NONE
    };
    env::reject_null(
        "null pal arg",
        &[s.cast(), c.cast(), x.cast(), k.cast(), k.cast(), rd.cast()],
    );
    let env = env::intra_env(&p);
    env.run_pal(bs, fc, br)
}

// SAFETY: caller guarantees `cpi`, `x`, `ctx`, and `this_rd_cost` are valid
// initialized pointers and palette / tx_type_map buffers cover `bsize`.
// `run_pal_luma` issues the operations of the original in its order, for `bs`
// and what it reads from the encoder, none that needs a pointer missing from
// `p`, and none from a callback.
pub unsafe extern "C-unwind" fn av1_search_palette_mode_luma(
    c: *const AV1_COMP,
    x: *mut MACROBLOCK,
    bs: BLOCK_SIZE,
    fc: u32,
    k: *mut PICK_MODE_CONTEXT,
    rd: *mut RD_STATS,
    br: i64,
) {
    let p = env::Ptrs {
        cpi: c,
        x,
        ctx: k,
        ctxc: k,
        rds: rd,
        ..env::Ptrs::NONE
    };
    env::reject_null(
        "null pal_luma arg",
        &[c.cast(), x.cast(), k.cast(), k.cast(), rd.cast()],
    );
    env::intra_env(&p).run_pal_luma(bs, fc, br);
}

// SAFETY: caller guarantees `intra_search_state`, `cpi`, `x`, `ctx`,
// `rd_stats_y`, `mode_cost_y`, `rd_y`, `best_model_rd`, and
// `top_intra_model_rd` (covering `top_intra_model_count_allowed` entries) are
// valid pointers and `(*x).e_mbd.mi[0]` is a valid intra `MB_MODE_INFO`.
// `run_handle_y` issues the operations of the original in its order, for `bs`
// and what it reads from the encoder, none that needs a pointer missing from
// `p`, and from the callback of `Hy` none that uses `st` or the stats.
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C-unwind" fn av1_handle_intra_y_mode(
    s: *mut IntraModeSearchState,
    c: *const AV1_COMP,
    x: *mut MACROBLOCK,
    bs: BLOCK_SIZE,
    fc: u32,
    k: *const PICK_MODE_CONTEXT,
    ry: *mut RD_STATS,
    br: i64,
    mc: *mut i32,
    rd: *mut i64,
    bm: *mut i64,
    tp: *mut i64,
) -> i32 {
    let p = env::Ptrs {
        st: s,
        cpi: c,
        x,
        ctxc: k,
        rds: ry,
        mcy: mc,
        rdy: rd,
        bmrd: bm,
        top: tp,
        ..env::Ptrs::NONE
    };
    env::reject_null(
        "null handle_y arg",
        &[
            s.cast(),
            c.cast(),
            x.cast(),
            k.cast(),
            ry.cast(),
            mc.cast(),
            rd.cast(),
            bm.cast(),
            tp.cast(),
        ],
    );
    let env = env::intra_env(&p);
    env.run_handle_y(bs, fc, br)
}

// SAFETY: caller guarantees `intra_search_state`, `cpi`, `x`, `rd_stats`,
// `rd_stats_y`, and `rd_stats_uv` are valid pointers and `(*x).e_mbd.mi[0]` is
// a valid intra `MB_MODE_INFO`.
// `run_inter_uv` issues the operations of the original in its order, for `bs`
// and what it reads from the encoder, none that needs a pointer missing from
// `p`, and none from a callback.
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C-unwind" fn av1_search_intra_uv_modes_in_interframe(
    s: *mut IntraModeSearchState,
    c: *const AV1_COMP,
    x: *mut MACROBLOCK,
    bs: BLOCK_SIZE,
    rd: *mut RD_STATS,
    ry: *const RD_STATS,
    ruv: *mut RD_STATS,
    br: i64,
) -> i32 {
    let p = env::Ptrs {
        st: s,
        cpi: c,
        x,
        rds: rd,
        rds_y: ry,
        rds_uv: ruv,
        ..env::Ptrs::NONE
    };
    env::reject_null(
        "null inter_uv arg",
        &[
            s.cast(),
            c.cast(),
            x.cast(),
            rd.cast(),
            ry.cast(),
            ruv.cast(),
        ],
    );
    let env = env::intra_env(&p);
    env.run_inter_uv(bs, br)
}

// SAFETY: caller guarantees `cpi`, `x`, `rate`, `rate_tokenonly`, `distortion`,
// `skippable`, and `ctx` are valid pointers, `(*x).e_mbd.mi[0]` is a valid
// intra `MB_MODE_INFO`, and winner-mode / palette / tx_type_map buffers cover
// `bsize`.
// `run_sby` issues the operations of the original in its order, for `bs`
// and what it reads from the encoder, none that needs a pointer missing from
// `p`, and only `Var4` from a callback, that of `VarC`.
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C-unwind" fn av1_rd_pick_intra_sby_mode(
    c: *const AV1_COMP,
    x: *mut MACROBLOCK,
    r: *mut i32,
    rt: *mut i32,
    d: *mut i64,
    sk: *mut u8,
    bs: BLOCK_SIZE,
    br: i64,
    k: *mut PICK_MODE_CONTEXT,
) -> i64 {
    let p = env::Ptrs {
        cpi: c,
        x,
        r,
        rt,
        d,
        sk,
        ctx: k,
        ctxc: k,
        ..env::Ptrs::NONE
    };
    env::reject_null(
        "null sby arg",
        &[
            c.cast(),
            x.cast(),
            r.cast(),
            rt.cast(),
            d.cast(),
            sk.cast(),
            k.cast(),
            k.cast(),
        ],
    );
    let env = env::intra_env(&p);
    env.run_sby(bs, br)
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

    #[test]
    #[should_panic(expected = "null sbuv arg")]
    fn sbuv_rejects_null() {
        let null = core::ptr::null_mut();
        // SAFETY: null must be refused before it is read.
        unsafe {
            av1_rd_pick_intra_sbuv_mode(
                core::ptr::null(),
                core::ptr::null_mut(),
                null,
                null,
                core::ptr::null_mut(),
                core::ptr::null_mut(),
                BLOCK_8X8,
                TX_8X8 as TX_SIZE,
            );
        }
    }

    /// The original writes each luma mode before it decides to skip it, so that
    /// the last one stays behind even if the search runs none of them.
    #[test]
    fn sby_search_leaves_the_last_mode_behind() {
        let params = |intra_y_mode_mask| core_impl::SbyParams {
            skip_cfg: core_impl::IntraYModeSkipConfig {
                enable_diagonal_intra: true,
                enable_directional_intra: true,
                enable_smooth_intra: true,
                enable_paeth_intra: true,
                enable_angle_delta: true,
                disable_smooth_intra: 0,
                prune_filter_intra_level: 0,
                intra_y_mode_mask,
                use_angle_delta_for_bsize: true,
                cached_mode: None,
            },
            bmode_costs: [0; 13],
            hog_lvl: 0,
            multi_winner: 0,
            use_rd_breakout_intra_tx: false,
            n_blk: 1,
            is_allintra: false,
            reorder_delta: 0,
            max_model_cnt: 4,
            adapt_neighbors: 0,
            left_mode: None,
            above_mode: None,
            qindex: 0,
            try_palette: false,
            allow_filter_intra: false,
            prune_fi_lvl: 0,
            cache_allows_fi: false,
            cached_fi: None,
        };
        let last = (D67_PRED as PREDICTION_MODE, 3);
        for (mask, want_runs) in [(0, 0), (1 << DC_PRED as i32, 1)] {
            let (mut set, mut runs) = (None, 0);
            let rd = core_impl::rd_pick_intra_sby_mode_core(&params(mask), i64::MAX, |op| {
                match op {
                    core_impl::SbyOp::SetModeAngle(mode, angle) => set = Some((mode, angle)),
                    core_impl::SbyOp::ModelRd => {
                        runs += 1;
                        return core_impl::SbyRes::I64(1);
                    }
                    core_impl::SbyOp::EvalYMode(..) => {
                        let fi = FILTER_INTRA_MODE_INFO {
                            filter_intra_mode: 0,
                            use_filter_intra: 0,
                        };
                        return core_impl::SbyRes::Eval(false, 0, 0, 0, 0, 0, 0, fi);
                    }
                    _ => panic!("the search must end without a mode"),
                }
                core_impl::SbyRes::Unit
            });
            assert_eq!((set, runs, rd), (Some(last), want_runs, i64::MAX));
        }
    }

    /// An operation on 1000 bytes of a 4-byte map must panic, in release builds
    /// too, before it touches memory.
    #[test]
    #[should_panic(expected = "map too small")]
    fn exec_rejects_a_map_that_is_too_small() {
        let map = [MaybeUninit::new(1u8); 4];
        let op = env::Op::CopyMap(env::MapSrc::Ext(&map), env::MapDst::TxType, 1000);
        // SAFETY: the length must be refused before a pointer is read.
        unsafe { env::exec_op(&env::Ptrs::NONE, op) };
    }

    #[test]
    #[should_panic]
    fn color_count_rejects_rows_outside_the_plane() {
        core_impl::count_colors_u8(&[1; 4], 2, 1000, 2, &mut [0; 256]);
    }

    #[test]
    #[should_panic(expected = "invalid plane stride")]
    fn color_count_rejects_bad_stride() {
        let (buf, mut vc, mut nc) = ([0u8; 16], [0i32; 256], 0i32);
        // SAFETY: the stride must be refused before `buf` is read.
        unsafe { av1_count_colors(buf.as_ptr(), 2, 4, 4, vc.as_mut_ptr(), &raw mut nc) };
    }

    #[test]
    #[should_panic(expected = "invalid highbd bit_depth")]
    fn color_count_rejects_bad_highbd_bit_depth() {
        let (mut bvc, mut ncb) = ([0i32; 256], 0i32);
        let null = core::ptr::null_mut();
        // SAFETY: the bit depth must be refused before a shift or a read.
        unsafe {
            av1_count_colors_highbd(
                core::ptr::null(),
                0,
                0,
                0,
                16,
                null,
                bvc.as_mut_ptr(),
                &raw mut ncb,
                null,
            );
        }
    }

    #[test]
    #[should_panic(expected = "plane span overflow")]
    fn color_count_rejects_span_overflow() {
        let (buf, mut nc, m) = ([0u8; 4], 0i32, i32::MAX);
        // SAFETY: the span must be refused before `buf` is read.
        unsafe { av1_count_colors_with_threshold(buf.as_ptr(), m, m, m, 1, &raw mut nc) };
    }
}
