/*
 * Copyright (c) 2023, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

// Ported from upstream/aom/av1/encoder/nonrd_opt.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use core::ptr;
use core::slice;

use crate::aom_dsp::aom_convolve::aom_convolve_copy_c;
use crate::aom_dsp::aom_dsp_rtcd::{
    aom_fdct4x4, aom_hadamard_16x16, aom_hadamard_8x8, aom_hadamard_lp_16x16, aom_hadamard_lp_8x8,
    aom_hadamard_lp_8x8_dual, aom_highbd_subtract_block, aom_subtract_block,
};
use crate::aom_dsp::avg::{aom_satd_c, aom_satd_lp_c};
use crate::aom_dsp::fwd_txfm::aom_fdct4x4_lp_c;
use crate::av1::common::av1_common_int::{
    av1_num_planes, get_ref_scale_factors, max_block_high, max_block_wide,
};
use crate::av1::common::av1_rtcd::{
    av1_block_error_lp, av1_highbd_block_error, av1_quantize_fp, av1_quantize_lp,
};
use crate::av1::common::blockd::{get_plane_block_size, is_cur_buf_hbd};
use crate::av1::common::common_data::{
    block_size_high, block_size_wide, max_txsize_lookup, num_pels_log2_lookup, txsize_to_bsize,
};
use crate::av1::common::mvref_common::av1_find_mv_refs;
use crate::av1::common::reconinter::av1_count_overlappable_neighbors;
use crate::av1::common::reconintra::{
    av1_filter_intra_allowed_bsize, av1_is_directional_mode, av1_predict_intra_block,
    av1_predict_intra_block_facade, av1_use_angle_delta,
};
use crate::av1::common::scan::av1_scan_orders;
use crate::av1::encoder::encodemb::av1_foreach_transformed_block_in_plane;
use crate::av1::encoder::encodemv::av1_find_best_ref_mvs_from_stack;
use crate::av1::encoder::encoder::{get_ref_frame_yv12_buf, is_one_pass_rt_lag_params};
use crate::av1::encoder::rd::{
    av1_get_intra_cost_penalty, av1_get_scaled_ref_frame, av1_invalid_rd_stats,
    av1_model_rd_from_var_lapndz, av1_mv_pred, av1_setup_pred_block, mode_offset,
    rd_less_than_thresh,
};
use crate::av1::encoder::rdopt_utils::av1_copy_usable_ref_mv_stack_and_weight;
use crate::av1::encoder::types::*;
use crate::platform::c_assert;
use crate::types::*;

pub(crate) static b_width_log2_lookup: [u8; 16] = [0, 0, 1, 1, 1, 2, 2, 2, 3, 3, 3, 4, 4, 4, 5, 5];
pub(crate) static b_height_log2_lookup: [u8; 16] = [0, 1, 0, 1, 2, 1, 2, 3, 2, 3, 4, 3, 4, 5, 4, 5];
pub(crate) static intra_mode_list: [PREDICTION_MODE; 4] = [
    DC_PRED as PREDICTION_MODE,
    V_PRED as PREDICTION_MODE,
    H_PRED as PREDICTION_MODE,
    SMOOTH_PRED as PREDICTION_MODE,
];
pub(crate) static mode_idx: [[THR_MODES; 4]; 8] = [
    [
        THR_DC as THR_MODES,
        THR_V_PRED as THR_MODES,
        THR_H_PRED as THR_MODES,
        THR_SMOOTH as THR_MODES,
    ],
    [
        THR_NEARESTMV as THR_MODES,
        THR_NEARMV as THR_MODES,
        THR_GLOBALMV as THR_MODES,
        THR_NEWMV as THR_MODES,
    ],
    [
        THR_NEARESTL2 as THR_MODES,
        THR_NEARL2 as THR_MODES,
        THR_GLOBALL2 as THR_MODES,
        THR_NEWL2 as THR_MODES,
    ],
    [
        THR_NEARESTL3 as THR_MODES,
        THR_NEARL3 as THR_MODES,
        THR_GLOBALL3 as THR_MODES,
        THR_NEWL3 as THR_MODES,
    ],
    [
        THR_NEARESTG as THR_MODES,
        THR_NEARG as THR_MODES,
        THR_GLOBALG as THR_MODES,
        THR_NEWG as THR_MODES,
    ],
    [
        THR_NEARESTB as THR_MODES,
        THR_NEARB as THR_MODES,
        THR_GLOBALB as THR_MODES,
        THR_NEWB as THR_MODES,
    ],
    [
        THR_NEARESTA2 as THR_MODES,
        THR_NEARA2 as THR_MODES,
        THR_GLOBALA2 as THR_MODES,
        THR_NEWA2 as THR_MODES,
    ],
    [
        THR_NEARESTA as THR_MODES,
        THR_NEARA as THR_MODES,
        THR_GLOBALA as THR_MODES,
        THR_NEWA as THR_MODES,
    ],
];

static default_scan_8x8_transpose: crate::platform::Aligned16<[i16; 64]> =
    crate::platform::Aligned16([
        0, 8, 1, 2, 9, 16, 24, 17, 10, 3, 4, 11, 18, 25, 32, 40, 33, 26, 19, 12, 5, 6, 13, 20, 27,
        34, 41, 48, 56, 49, 42, 35, 28, 21, 14, 7, 15, 22, 29, 36, 43, 50, 57, 58, 51, 44, 37, 30,
        23, 31, 38, 45, 52, 59, 60, 53, 46, 39, 47, 54, 61, 62, 55, 63,
    ]);
static av1_default_iscan_8x8_transpose: crate::platform::Aligned16<[i16; 64]> =
    crate::platform::Aligned16([
        0, 2, 3, 9, 10, 20, 21, 35, 1, 4, 8, 11, 19, 22, 34, 36, 5, 7, 12, 18, 23, 33, 37, 48, 6,
        13, 17, 24, 32, 38, 47, 49, 14, 16, 25, 31, 39, 46, 50, 57, 15, 26, 30, 40, 45, 51, 56, 58,
        27, 29, 41, 44, 52, 55, 59, 62, 28, 42, 43, 53, 54, 60, 61, 63,
    ]);
static default_scan_lp_16x16_transpose: crate::platform::Aligned16<[i16; 256]> =
    crate::platform::Aligned16([
        0, 8, 2, 4, 10, 16, 24, 18, 12, 6, 64, 14, 20, 26, 32, 40, 34, 28, 22, 72, 66, 68, 74, 80,
        30, 36, 42, 48, 56, 50, 44, 38, 88, 82, 76, 70, 128, 78, 84, 90, 96, 46, 52, 58, 1, 9, 3,
        60, 54, 104, 98, 92, 86, 136, 130, 132, 138, 144, 94, 100, 106, 112, 62, 5, 11, 17, 25, 19,
        13, 7, 120, 114, 108, 102, 152, 146, 140, 134, 192, 142, 148, 154, 160, 110, 116, 122, 65,
        15, 21, 27, 33, 41, 35, 29, 23, 73, 67, 124, 118, 168, 162, 156, 150, 200, 194, 196, 202,
        208, 158, 164, 170, 176, 126, 69, 75, 81, 31, 37, 43, 49, 57, 51, 45, 39, 89, 83, 77, 71,
        184, 178, 172, 166, 216, 210, 204, 198, 206, 212, 218, 224, 174, 180, 186, 129, 79, 85, 91,
        97, 47, 53, 59, 61, 55, 105, 99, 93, 87, 137, 131, 188, 182, 232, 226, 220, 214, 222, 228,
        234, 240, 190, 133, 139, 145, 95, 101, 107, 113, 63, 121, 115, 109, 103, 153, 147, 141,
        135, 248, 242, 236, 230, 238, 244, 250, 193, 143, 149, 155, 161, 111, 117, 123, 125, 119,
        169, 163, 157, 151, 201, 195, 252, 246, 254, 197, 203, 209, 159, 165, 171, 177, 127, 185,
        179, 173, 167, 217, 211, 205, 199, 207, 213, 219, 225, 175, 181, 187, 189, 183, 233, 227,
        221, 215, 223, 229, 235, 241, 191, 249, 243, 237, 231, 239, 245, 251, 253, 247, 255,
    ]);
static default_scan_fp_16x16_transpose: crate::platform::Aligned16<[i16; 256]> =
    crate::platform::Aligned16([
        0, 4, 2, 8, 6, 16, 20, 18, 12, 10, 64, 14, 24, 22, 32, 36, 34, 28, 26, 68, 66, 72, 70, 80,
        30, 40, 38, 48, 52, 50, 44, 42, 84, 82, 76, 74, 128, 78, 88, 86, 96, 46, 56, 54, 1, 5, 3,
        60, 58, 100, 98, 92, 90, 132, 130, 136, 134, 144, 94, 104, 102, 112, 62, 9, 7, 17, 21, 19,
        13, 11, 116, 114, 108, 106, 148, 146, 140, 138, 192, 142, 152, 150, 160, 110, 120, 118, 65,
        15, 25, 23, 33, 37, 35, 29, 27, 69, 67, 124, 122, 164, 162, 156, 154, 196, 194, 200, 198,
        208, 158, 168, 166, 176, 126, 73, 71, 81, 31, 41, 39, 49, 53, 51, 45, 43, 85, 83, 77, 75,
        180, 178, 172, 170, 212, 210, 204, 202, 206, 216, 214, 224, 174, 184, 182, 129, 79, 89, 87,
        97, 47, 57, 55, 61, 59, 101, 99, 93, 91, 133, 131, 188, 186, 228, 226, 220, 218, 222, 232,
        230, 240, 190, 137, 135, 145, 95, 105, 103, 113, 63, 117, 115, 109, 107, 149, 147, 141,
        139, 244, 242, 236, 234, 238, 248, 246, 193, 143, 153, 151, 161, 111, 121, 119, 125, 123,
        165, 163, 157, 155, 197, 195, 252, 250, 254, 201, 199, 209, 159, 169, 167, 177, 127, 181,
        179, 173, 171, 213, 211, 205, 203, 207, 217, 215, 225, 175, 185, 183, 189, 187, 229, 227,
        221, 219, 223, 233, 231, 241, 191, 245, 243, 237, 235, 239, 249, 247, 253, 251, 255,
    ]);
static av1_default_iscan_lp_16x16_transpose: crate::platform::Aligned16<[i16; 256]> =
    crate::platform::Aligned16([
        0, 44, 2, 46, 3, 63, 9, 69, 1, 45, 4, 64, 8, 68, 11, 87, 5, 65, 7, 67, 12, 88, 18, 94, 6,
        66, 13, 89, 17, 93, 24, 116, 14, 90, 16, 92, 25, 117, 31, 123, 15, 91, 26, 118, 30, 122,
        41, 148, 27, 119, 29, 121, 42, 149, 48, 152, 28, 120, 43, 150, 47, 151, 62, 177, 10, 86,
        20, 96, 21, 113, 35, 127, 19, 95, 22, 114, 34, 126, 37, 144, 23, 115, 33, 125, 38, 145, 52,
        156, 32, 124, 39, 146, 51, 155, 58, 173, 40, 147, 50, 154, 59, 174, 73, 181, 49, 153, 60,
        175, 72, 180, 83, 198, 61, 176, 71, 179, 84, 199, 98, 202, 70, 178, 85, 200, 97, 201, 112,
        219, 36, 143, 54, 158, 55, 170, 77, 185, 53, 157, 56, 171, 76, 184, 79, 194, 57, 172, 75,
        183, 80, 195, 102, 206, 74, 182, 81, 196, 101, 205, 108, 215, 82, 197, 100, 204, 109, 216,
        131, 223, 99, 203, 110, 217, 130, 222, 140, 232, 111, 218, 129, 221, 141, 233, 160, 236,
        128, 220, 142, 234, 159, 235, 169, 245, 78, 193, 104, 208, 105, 212, 135, 227, 103, 207,
        106, 213, 134, 226, 136, 228, 107, 214, 133, 225, 137, 229, 164, 240, 132, 224, 138, 230,
        163, 239, 165, 241, 139, 231, 162, 238, 166, 242, 189, 249, 161, 237, 167, 243, 188, 248,
        190, 250, 168, 244, 187, 247, 191, 251, 210, 254, 186, 246, 192, 252, 209, 253, 211, 255,
    ]);
static av1_default_iscan_fp_16x16_transpose: crate::platform::Aligned16<[i16; 256]> =
    crate::platform::Aligned16([
        0, 44, 2, 46, 1, 45, 4, 64, 3, 63, 9, 69, 8, 68, 11, 87, 5, 65, 7, 67, 6, 66, 13, 89, 12,
        88, 18, 94, 17, 93, 24, 116, 14, 90, 16, 92, 15, 91, 26, 118, 25, 117, 31, 123, 30, 122,
        41, 148, 27, 119, 29, 121, 28, 120, 43, 150, 42, 149, 48, 152, 47, 151, 62, 177, 10, 86,
        20, 96, 19, 95, 22, 114, 21, 113, 35, 127, 34, 126, 37, 144, 23, 115, 33, 125, 32, 124, 39,
        146, 38, 145, 52, 156, 51, 155, 58, 173, 40, 147, 50, 154, 49, 153, 60, 175, 59, 174, 73,
        181, 72, 180, 83, 198, 61, 176, 71, 179, 70, 178, 85, 200, 84, 199, 98, 202, 97, 201, 112,
        219, 36, 143, 54, 158, 53, 157, 56, 171, 55, 170, 77, 185, 76, 184, 79, 194, 57, 172, 75,
        183, 74, 182, 81, 196, 80, 195, 102, 206, 101, 205, 108, 215, 82, 197, 100, 204, 99, 203,
        110, 217, 109, 216, 131, 223, 130, 222, 140, 232, 111, 218, 129, 221, 128, 220, 142, 234,
        141, 233, 160, 236, 159, 235, 169, 245, 78, 193, 104, 208, 103, 207, 106, 213, 105, 212,
        135, 227, 134, 226, 136, 228, 107, 214, 133, 225, 132, 224, 138, 230, 137, 229, 164, 240,
        163, 239, 165, 241, 139, 231, 162, 238, 161, 237, 167, 243, 166, 242, 189, 249, 188, 248,
        190, 250, 168, 244, 187, 247, 186, 246, 192, 252, 191, 251, 210, 254, 209, 253, 211, 255,
    ]);
static av1_fast_idtx_scan_4x4: crate::platform::Aligned16<[i16; 16]> =
    crate::platform::Aligned16([0, 1, 4, 8, 5, 2, 3, 6, 9, 12, 13, 10, 7, 11, 14, 15]);
static av1_fast_idtx_iscan_4x4: crate::platform::Aligned16<[i16; 16]> =
    crate::platform::Aligned16([0, 1, 5, 6, 2, 4, 7, 12, 3, 8, 11, 13, 9, 10, 14, 15]);
static av1_fast_idtx_scan_8x8: crate::platform::Aligned16<[i16; 64]> =
    crate::platform::Aligned16([
        0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27,
        20, 13, 6, 7, 14, 21, 28, 35, 42, 49, 56, 57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44, 51,
        58, 59, 52, 45, 38, 31, 39, 46, 53, 60, 61, 54, 47, 55, 62, 63,
    ]);
static av1_fast_idtx_iscan_8x8: crate::platform::Aligned16<[i16; 64]> =
    crate::platform::Aligned16([
        0, 1, 5, 6, 14, 15, 27, 28, 2, 4, 7, 13, 16, 26, 29, 42, 3, 8, 12, 17, 25, 30, 41, 43, 9,
        11, 18, 24, 31, 40, 44, 53, 10, 19, 23, 32, 39, 45, 52, 54, 20, 22, 33, 38, 46, 51, 55, 60,
        21, 34, 37, 47, 50, 56, 59, 61, 35, 36, 48, 49, 57, 58, 62, 63,
    ]);
static av1_fast_idtx_scan_16x16: crate::platform::Aligned16<[i16; 256]> =
    crate::platform::Aligned16([
        0, 1, 16, 32, 17, 2, 3, 18, 33, 48, 64, 49, 34, 19, 4, 5, 20, 35, 50, 65, 80, 96, 81, 66,
        51, 36, 21, 6, 7, 22, 37, 52, 67, 82, 97, 112, 128, 113, 98, 83, 68, 53, 38, 23, 8, 9, 24,
        39, 54, 69, 84, 99, 114, 129, 144, 160, 145, 130, 115, 100, 85, 70, 55, 40, 25, 10, 11, 26,
        41, 56, 71, 86, 101, 116, 131, 146, 161, 176, 192, 177, 162, 147, 132, 117, 102, 87, 72,
        57, 42, 27, 12, 13, 28, 43, 58, 73, 88, 103, 118, 133, 148, 163, 178, 193, 208, 224, 209,
        194, 179, 164, 149, 134, 119, 104, 89, 74, 59, 44, 29, 14, 15, 30, 45, 60, 75, 90, 105,
        120, 135, 150, 165, 180, 195, 210, 225, 240, 241, 226, 211, 196, 181, 166, 151, 136, 121,
        106, 91, 76, 61, 46, 31, 47, 62, 77, 92, 107, 122, 137, 152, 167, 182, 197, 212, 227, 242,
        243, 228, 213, 198, 183, 168, 153, 138, 123, 108, 93, 78, 63, 79, 94, 109, 124, 139, 154,
        169, 184, 199, 214, 229, 244, 245, 230, 215, 200, 185, 170, 155, 140, 125, 110, 95, 111,
        126, 141, 156, 171, 186, 201, 216, 231, 246, 247, 232, 217, 202, 187, 172, 157, 142, 127,
        143, 158, 173, 188, 203, 218, 233, 248, 249, 234, 219, 204, 189, 174, 159, 175, 190, 205,
        220, 235, 250, 251, 236, 221, 206, 191, 207, 222, 237, 252, 253, 238, 223, 239, 254, 255,
    ]);
static av1_fast_idtx_iscan_16x16: crate::platform::Aligned16<[i16; 256]> =
    crate::platform::Aligned16([
        0, 1, 5, 6, 14, 15, 27, 28, 44, 45, 65, 66, 90, 91, 119, 120, 2, 4, 7, 13, 16, 26, 29, 43,
        46, 64, 67, 89, 92, 118, 121, 150, 3, 8, 12, 17, 25, 30, 42, 47, 63, 68, 88, 93, 117, 122,
        149, 151, 9, 11, 18, 24, 31, 41, 48, 62, 69, 87, 94, 116, 123, 148, 152, 177, 10, 19, 23,
        32, 40, 49, 61, 70, 86, 95, 115, 124, 147, 153, 176, 178, 20, 22, 33, 39, 50, 60, 71, 85,
        96, 114, 125, 146, 154, 175, 179, 200, 21, 34, 38, 51, 59, 72, 84, 97, 113, 126, 145, 155,
        174, 180, 199, 201, 35, 37, 52, 58, 73, 83, 98, 112, 127, 144, 156, 173, 181, 198, 202,
        219, 36, 53, 57, 74, 82, 99, 111, 128, 143, 157, 172, 182, 197, 203, 218, 220, 54, 56, 75,
        81, 100, 110, 129, 142, 158, 171, 183, 196, 204, 217, 221, 234, 55, 76, 80, 101, 109, 130,
        141, 159, 170, 184, 195, 205, 216, 222, 233, 235, 77, 79, 102, 108, 131, 140, 160, 169,
        185, 194, 206, 215, 223, 232, 236, 245, 78, 103, 107, 132, 139, 161, 168, 186, 193, 207,
        214, 224, 231, 237, 244, 246, 104, 106, 133, 138, 162, 167, 187, 192, 208, 213, 225, 230,
        238, 243, 247, 252, 105, 134, 137, 163, 166, 188, 191, 209, 212, 226, 229, 239, 242, 248,
        251, 253, 135, 136, 164, 165, 189, 190, 210, 211, 227, 228, 240, 241, 249, 250, 254, 255,
    ]);

#[forbid(unsafe_code)]
mod core_impl {
    use super::{b_height_log2_lookup, b_width_log2_lookup, intra_mode_list};
    use crate::aom_ports::bitops::get_msb;
    use crate::av1::common::common_data::{
        block_size_high, block_size_wide, max_txsize_lookup, mi_size_high, mi_size_wide,
        tx_mode_to_biggest_tx_size,
    };
    use crate::av1::encoder::aq_cyclicrefresh::cyclic_refresh_segment_id_boosted;
    use crate::av1::encoder::types::*;
    use crate::platform::c_assert;
    use crate::types::*;

    #[inline(always)]
    pub(super) fn rdcost_from_rate_dist(rdmult: i32, rate: i32, dist: i64) -> i64 {
        ((rate as i64 * rdmult as i64 + (1 << 9 >> 1)) >> 9) + dist * (1 << RDDIV_BITS) as i64
    }

    #[inline(always)]
    pub(super) fn prune_palette_testing_inter(
        content: aom_tune_content,
        speed: i32,
        high_source_sad: i32,
        prune_palette_search_nonrd: i32,
        rc_compute_spatial_var_sc_kf: i32,
        frame_spatial_variance: u64,
        perc_spatial_flat_blocks: i32,
        percent_blocks_with_motion: i32,
        source_variance: u32,
    ) -> bool {
        content as u32 == AOM_CONTENT_SCREEN as u32
            && speed >= 11
            && high_source_sad != 0
            && (prune_palette_search_nonrd > 2
                || (rc_compute_spatial_var_sc_kf != 0
                    && frame_spatial_variance < 1200u64
                    && perc_spatial_flat_blocks < 5
                    && percent_blocks_with_motion > 98
                    && source_variance < 4000u32))
    }

    #[derive(Clone, Copy)]
    pub(super) struct YrdDims {
        pub(super) num_4x4_w: i32,
        pub(super) step: i32,
        pub(super) block_step: i32,
        pub(super) row_step: i32,
        pub(super) max_blocks_wide: i32,
        pub(super) max_blocks_high: i32,
        pub(super) bw: i32,
        pub(super) bh: i32,
        pub(super) is_tx_8x8_dual: bool,
    }

    #[inline(always)]
    pub(super) fn compute_yrd_dims(
        bsize: BLOCK_SIZE,
        tx_size: TX_SIZE,
        mb_to_right_edge: i32,
        mb_to_bottom_edge: i32,
        use_hbd: bool,
    ) -> YrdDims {
        let num_4x4_w = mi_size_wide[bsize as usize] as i32;
        let num_4x4_h = mi_size_high[bsize as usize] as i32;
        let step = 1 << ((tx_size as i32) << 1);
        let block_step = 1 << tx_size as i32;
        let row_step = (step * num_4x4_w) >> tx_size as i32;
        let max_blocks_wide = num_4x4_w
            + if mb_to_right_edge >= 0 {
                0
            } else {
                mb_to_right_edge >> 5
            };
        let max_blocks_high = num_4x4_h
            + if mb_to_bottom_edge >= 0 {
                0
            } else {
                mb_to_bottom_edge >> 5
            };
        let bw = 4 * num_4x4_w;
        let bh = 4 * num_4x4_h;
        let is_tx_8x8_dual = !use_hbd
            && tx_size as i32 == TX_8X8 as i32
            && block_size_wide[bsize as usize] as i32 >= 16
            && block_size_high[bsize as usize] as i32 >= 8;
        YrdDims {
            num_4x4_w,
            step,
            block_step,
            row_step,
            max_blocks_wide,
            max_blocks_high,
            bw,
            bh,
            is_tx_8x8_dual,
        }
    }

    #[inline(always)]
    pub(super) fn accumulate_yrd_block(
        skippable: &mut i32,
        eob_cost: &mut i32,
        rate: &mut i32,
        dist: &mut i64,
        ncoeffs: i32,
        coeff_rate: i32,
        block_err: i64,
    ) -> u8 {
        let is_txfm_skip = i32::from(ncoeffs == 0);
        *skippable &= is_txfm_skip;
        *eob_cost += get_msb((ncoeffs + 1) as u32);
        *rate += coeff_rate;
        *dist += block_err >> 2;
        is_txfm_skip as u8
    }

    #[inline(always)]
    pub(super) fn finalize_yrd(
        rate: &mut i32,
        dist: &mut i64,
        sse: &mut i64,
        skip_txfm: &mut u8,
        temp_skippable: i32,
        eob_cost: i32,
    ) {
        *skip_txfm = temp_skippable as u8;
        if *sse < i64::MAX {
            *sse = (*sse << 6) >> 2;
            if temp_skippable != 0 {
                *dist = *sse;
                return;
            }
        }
        *rate <<= 2 + AV1_PROB_COST_SHIFT;
        *rate += eob_cost << AV1_PROB_COST_SHIFT;
    }

    #[inline(always)]
    pub(super) fn scale_square_buf_vals(
        dst: &mut [i16],
        tx_width: usize,
        src: &[i16],
        src_stride: usize,
    ) {
        if tx_width == 4 || tx_width == 8 || tx_width == 16 {
            for idy in 0..tx_width {
                let dst_row = &mut dst[idy * tx_width..idy * tx_width + tx_width];
                let src_row = &src[idy * src_stride..idy * src_stride + tx_width];
                for idx in 0..tx_width {
                    dst_row[idx] = ((src_row[idx] as i32) * 8) as i16;
                }
            }
        } else {
            c_assert!(
                false,
                c"0",
                c"upstream/aom/av1/encoder/nonrd_opt.c",
                352,
                c"scale_square_buf_vals"
            );
        }
    }

    #[inline(always)]
    pub(super) fn finalize_model_rd_uv(
        rate: &mut i32,
        dist: &mut i64,
        skip_txfm: &mut u8,
        rdmult: i32,
        tot_sse: i64,
    ) {
        if *rate == 0 {
            *skip_txfm = 1;
        }
        if rdcost_from_rate_dist(rdmult, *rate, *dist)
            >= rdcost_from_rate_dist(rdmult, 0, tot_sse << 4)
        {
            *rate = 0;
            *dist = tot_sse << 4;
            *skip_txfm = 1;
        }
    }

    #[inline(always)]
    #[allow(clippy::too_many_arguments)]
    pub(super) fn is_prune_intra_mode(
        mode_index: usize,
        force_intra_check: bool,
        bsize: BLOCK_SIZE,
        segment_id: u8,
        source_sad_nonrd: SOURCE_SAD,
        color_sensitivity_u: u8,
        color_sensitivity_v: u8,
        intra_y_mode_bsize_mask: i32,
        prune_hv_pred_modes_using_src_sad: bool,
        frame_source_sad: u64,
        avg_source_sad: u64,
    ) -> bool {
        let this_mode = intra_mode_list[mode_index];
        if mode_index > 2 || !force_intra_check {
            if ((1 << this_mode as i32) & intra_y_mode_bsize_mask) == 0 {
                return true;
            }
            if this_mode as i32 == DC_PRED as i32 {
                return false;
            }
            if !prune_hv_pred_modes_using_src_sad {
                return false;
            }
            let has_color_sensitivity = color_sensitivity_u != 0 && color_sensitivity_v != 0;
            if has_color_sensitivity
                && (frame_source_sad as f64 > 1.1f64 * avg_source_sad as f64
                    || cyclic_refresh_segment_id_boosted(segment_id as i32) != 0
                    || source_sad_nonrd as u32 > kMedSad as u32)
            {
                return false;
            }
            return true;
        }
        false
    }

    #[inline(always)]
    pub(super) fn check_sad_prune(
        prune_mode_based_on_sad: bool,
        this_sad: u32,
        best_sad: &mut u32,
    ) -> bool {
        let sad_threshold = if *best_sad != u32::MAX {
            (*best_sad).wrapping_add(*best_sad >> 4)
        } else {
            u32::MAX
        };
        if prune_mode_based_on_sad && this_sad > sad_threshold {
            return true;
        }
        if this_sad < *best_sad {
            *best_sad = this_sad;
        }
        false
    }

    pub(super) struct IntraModeSearchInputs {
        pub(super) bsize: BLOCK_SIZE,
        pub(super) best_early_term: i32,
        pub(super) ref_cost_intra: u32,
        pub(super) is_screen_content: bool,
        pub(super) rdmult: i32,
        pub(super) intra_cost_penalty: i32,
        pub(super) check_intra_pred_nonrd: i32,
        pub(super) svc_spatial_layer_id: i32,
        pub(super) svc_temporal_layer_id: i32,
        pub(super) svc_layer_is_key_frame: i32,
        pub(super) use_svc: i32,
        pub(super) use_nonrd_altref_frame: i32,
        pub(super) nonrd_prune_ref_frame_search: i32,
        pub(super) source_metrics_sb_nonrd: i32,
        pub(super) skip_intra_pred: i32,
        pub(super) max_intra_bsize: BLOCK_SIZE,
        pub(super) best_rdcost: i64,
        pub(super) best_skip_txfm: u8,
        pub(super) best_ref_frame: MV_REFERENCE_FRAME,
        pub(super) best_mode: PREDICTION_MODE,
        pub(super) best_mode_initial_skip_flag: u8,
        pub(super) mv0_row: i16,
        pub(super) mv0_col: i16,
        pub(super) source_variance: u32,
        pub(super) source_sad_nonrd: SOURCE_SAD,
        pub(super) color_sensitivity_u: u8,
        pub(super) color_sensitivity_v: u8,
        pub(super) tx_mode_search_type: TX_MODE,
        pub(super) high_source_sad: i32,
    }

    pub(super) struct IntraModeSearchPlan {
        pub(super) intra_cost_penalty: i32,
        pub(super) force_intra_check: bool,
        pub(super) do_early_exit_rdthresh: bool,
        pub(super) intra_tx_size: TX_SIZE,
    }

    pub(super) fn plan_intra_mode_search(p: &IntraModeSearchInputs) -> Option<IntraModeSearchPlan> {
        let mut intra_cost_penalty = p.intra_cost_penalty;
        let mut inter_mode_thresh = rdcost_from_rate_dist(
            p.rdmult,
            p.ref_cost_intra.wrapping_add(intra_cost_penalty as u32) as i32,
            0,
        );
        let mut perform_intra_pred = p.check_intra_pred_nonrd;
        let mut force_intra_check = false;
        let mut best_early_term = p.best_early_term;

        if p.svc_spatial_layer_id > 0
            && p.best_ref_frame as i32 != GOLDEN_FRAME as i32
            && p.svc_temporal_layer_id > 0
            && p.svc_layer_is_key_frame == 0
        {
            perform_intra_pred = 0;
        }

        let mut do_early_exit_rdthresh = true;
        let mut spatial_var_thresh = 50u32;
        let mut motion_thresh = 32i32;
        if p.use_svc != 0 || (p.use_nonrd_altref_frame == 0 && p.nonrd_prune_ref_frame_search > 0) {
            spatial_var_thresh = 150;
            motion_thresh = 0;
        }

        if p.source_variance < spatial_var_thresh {
            if p.best_rdcost != i64::MAX
                && (p.best_ref_frame as i32 != LAST_FRAME as i32
                    || (p.mv0_row as i32).wrapping_abs() >= motion_thresh
                    || (p.mv0_col as i32).wrapping_abs() >= motion_thresh)
            {
                intra_cost_penalty >>= 2;
                inter_mode_thresh = rdcost_from_rate_dist(
                    p.rdmult,
                    p.ref_cost_intra.wrapping_add(intra_cost_penalty as u32) as i32,
                    0,
                );
                do_early_exit_rdthresh = false;
            }
            let half_var_thresh = 50u32.max(spatial_var_thresh >> 1);
            if (p.source_variance < half_var_thresh && p.source_sad_nonrd as u32 >= kHighSad as u32)
                || (p.is_screen_content
                    && p.source_variance < 50u32
                    && ((p.bsize as i32 >= BLOCK_32X32 as i32
                        && p.source_sad_nonrd as u32 != kZeroSad as u32)
                        || p.color_sensitivity_u == 1
                        || p.color_sensitivity_v == 1))
            {
                force_intra_check = true;
            }
            if p.bsize as i32 >= BLOCK_32X32 as i32 {
                best_early_term = 0;
            }
        } else if p.source_metrics_sb_nonrd != 0 && p.source_sad_nonrd as u32 <= kLowSad as u32 {
            perform_intra_pred = 0;
        }

        if p.best_skip_txfm != 0 && p.best_mode_initial_skip_flag != 0 {
            if p.skip_intra_pred == 1 && p.best_mode as i32 != NEWMV as i32 {
                perform_intra_pred = 0;
            } else if p.skip_intra_pred == 2 {
                perform_intra_pred = 0;
            }
        }

        if !(p.best_rdcost == i64::MAX
            || force_intra_check
            || (perform_intra_pred != 0
                && best_early_term == 0
                && p.bsize as i32 <= p.max_intra_bsize as i32))
        {
            return None;
        }

        let known_rd = if p.is_screen_content {
            (7i64 * inter_mode_thresh) >> 3
        } else {
            inter_mode_thresh
        };
        if known_rd > p.best_rdcost {
            return None;
        }

        let max_tx = (max_txsize_lookup[p.bsize as usize] as i32)
            .min(tx_mode_to_biggest_tx_size[p.tx_mode_search_type as usize] as i32)
            .min(TX_16X16 as i32);
        let intra_tx_size = if p.is_screen_content
            && p.high_source_sad != 0
            && p.source_variance > spatial_var_thresh
            && p.bsize as i32 <= BLOCK_16X16 as i32
        {
            TX_4X4 as TX_SIZE
        } else {
            max_tx as TX_SIZE
        };

        Some(IntraModeSearchPlan {
            intra_cost_penalty,
            force_intra_check,
            do_early_exit_rdthresh,
            intra_tx_size,
        })
    }

    #[inline(always)]
    pub(super) fn should_skip_screen_intra(
        is_screen_content: bool,
        source_metrics_sb_nonrd: i32,
        source_sad_nonrd: SOURCE_SAD,
        source_variance: u32,
        bsize: BLOCK_SIZE,
        this_mode: PREDICTION_MODE,
    ) -> bool {
        if !is_screen_content || source_metrics_sb_nonrd == 0 {
            return false;
        }
        if source_sad_nonrd as u32 == kZeroSad as u32
            && source_variance == 0
            && this_mode as i32 != DC_PRED as i32
        {
            return true;
        }
        bsize as i32 > BLOCK_32X32 as i32 && source_variance > 50
    }

    #[inline(always)]
    #[allow(clippy::too_many_arguments)]
    pub(super) fn adjust_screen_intra_rdcost(
        mut rdcost: i64,
        is_screen_content: bool,
        source_metrics_sb_nonrd: i32,
        high_source_sad: i32,
        source_variance: u32,
        source_sad_nonrd: SOURCE_SAD,
        color_sensitivity_u: u8,
        color_sensitivity_v: u8,
    ) -> i64 {
        if is_screen_content && source_metrics_sb_nonrd != 0 {
            if high_source_sad != 0
                && source_variance < 800
                && (color_sensitivity_u != 0 || color_sensitivity_v != 0)
            {
                rdcost = (7i64 * rdcost) >> 3;
            } else if high_source_sad == 0
                && source_variance > 0
                && source_sad_nonrd as u32 == kZeroSad as u32
                && color_sensitivity_u == 0
                && color_sensitivity_v == 0
            {
                rdcost = (3i64 * rdcost) >> 1;
            }
        }
        rdcost
    }

    #[inline(always)]
    pub(super) fn normalize_best_sad(best_sad: u32, bsize: BLOCK_SIZE) -> u32 {
        best_sad
            >> (b_width_log2_lookup[bsize as usize] as i32
                + b_height_log2_lookup[bsize as usize] as i32)
    }

    #[inline(always)]
    pub(super) fn should_run_mv_pred(
        is_rt_lag: bool,
        ref_is_scaled: bool,
        bsize: BLOCK_SIZE,
        skip_pred_mv: i32,
        force_skip_low_temp_var: i32,
        ref_frame: MV_REFERENCE_FRAME,
    ) -> bool {
        !is_rt_lag
            && !ref_is_scaled
            && bsize as i32 >= BLOCK_8X8 as i32
            && skip_pred_mv == 0
            && !(force_skip_low_temp_var != 0 && ref_frame as i32 != LAST_FRAME as i32)
    }

    #[inline(always)]
    pub(super) fn model_rd_flag(
        rc_mode: aom_rc_mode,
        bsize: BLOCK_SIZE,
        segment_id: u8,
        base_qindex: i32,
        use_highbitdepth: bool,
    ) -> i32 {
        i32::from(
            rc_mode as u32 == AOM_CBR as u32
                && bsize as i32 >= BLOCK_32X32 as i32
                && cyclic_refresh_segment_id_boosted(segment_id as i32) == 0
                && base_qindex != 0
                && !use_highbitdepth,
        )
    }
}

// SAFETY: caller guarantees `args` points to writable `estimate_block_intra_args` storage.
#[inline]
pub(crate) unsafe extern "C-unwind" fn init_estimate_block_intra_args(
    args: *mut estimate_block_intra_args,
    cpi: *mut AV1_COMP,
    x: *mut MACROBLOCK,
) {
    (&raw mut (*args).cpi).write(cpi);
    (&raw mut (*args).x).write(x);
    (&raw mut (*args).mode).write(DC_PRED as PREDICTION_MODE);
    (&raw mut (*args).skippable).write(1);
    (&raw mut (*args).rdc).write(ptr::null_mut());
    (&raw mut (*args).best_sad).write(u32::MAX);
    (&raw mut (*args).prune_mode_based_on_sad).write(false);
    (&raw mut (*args).prune_palette_sad).write(false);
}

// SAFETY: caller guarantees `p` points to at least `len` initialized `PRED_BUFFER` entries.
#[inline]
pub(crate) unsafe extern "C-unwind" fn get_pred_buffer(p: *mut PRED_BUFFER, len: i32) -> i32 {
    for buf_idx in 0..len as usize {
        let entry = p.add(buf_idx);
        if (&raw const (*entry).in_use).read() == 0 {
            (&raw mut (*entry).in_use).write(1);
            return buf_idx as i32;
        }
    }
    -1
}

// SAFETY: caller guarantees `cpi` points to a valid `AV1_COMP`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn prune_palette_testing_inter(
    cpi: *mut AV1_COMP,
    source_variance: u32,
) -> bool {
    core_impl::prune_palette_testing_inter(
        (&raw const (*cpi).oxcf.tune_cfg.content).read(),
        (&raw const (*cpi).oxcf.speed).read(),
        (&raw const (*cpi).rc.high_source_sad).read(),
        (&raw const (*cpi).sf.rt_sf.prune_palette_search_nonrd).read(),
        (&raw const (*cpi).sf.rt_sf.rc_compute_spatial_var_sc_kf).read(),
        (&raw const (*cpi).rc.frame_spatial_variance).read(),
        (&raw const (*cpi).rc.perc_spatial_flat_blocks).read(),
        (&raw const (*cpi).rc.percent_blocks_with_motion).read(),
        source_variance,
    )
}

// SAFETY: caller guarantees `x` points to a valid `MACROBLOCK` with valid luma `src`/`dst`/
// `src_diff`/`coeff`/quantization buffers matching `bsize`, and `this_rdc` and `skippable`
// point to valid writable targets.
pub unsafe extern "C-unwind" fn av1_block_yrd(
    x: *mut MACROBLOCK,
    this_rdc: *mut RD_STATS,
    skippable: *mut i32,
    bsize: BLOCK_SIZE,
    tx_size: TX_SIZE,
) {
    let xd = &raw mut (*x).e_mbd;
    let pd = &raw const (*xd).plane[AOM_PLANE_Y as usize];
    let p = &raw mut (*x).plane[AOM_PLANE_Y as usize];
    c_assert!(
        (bsize as i32) < BLOCK_SIZES_ALL as i32,
        c"bsize < BLOCK_SIZES_ALL",
        c"upstream/aom/av1/encoder/nonrd_opt.c",
        131,
        c"av1_block_yrd"
    );
    let use_hbd = is_cur_buf_hbd(xd) != 0;
    let dims = core_impl::compute_yrd_dims(
        bsize,
        tx_size,
        (&raw const (*xd).mb_to_right_edge).read(),
        (&raw const (*xd).mb_to_bottom_edge).read(),
        use_hbd,
    );
    let src_diff_base = (&raw const (*p).src_diff).read();
    let src_buf = (&raw const (*p).src.buf).read();
    let src_stride = (&raw const (*p).src.stride).read() as isize;
    let dst_buf = (&raw const (*pd).dst.buf).read();
    let dst_stride = (&raw const (*pd).dst.stride).read() as isize;

    if use_hbd {
        aom_highbd_subtract_block.expect("non-null function pointer")(
            dims.bh,
            dims.bw,
            src_diff_base,
            dims.bw as isize,
            src_buf,
            src_stride,
            dst_buf,
            dst_stride,
        );
    } else {
        aom_subtract_block.expect("non-null function pointer")(
            dims.bh,
            dims.bw,
            src_diff_base,
            dims.bw as isize,
            src_buf,
            src_stride,
            dst_buf,
            dst_stride,
        );
    }

    let mut temp_skippable = 1i32;
    let mut rate = 0i32;
    let mut dist = 0i64;
    let mut eob_cost = 0i32;

    if dims.is_tx_8x8_dual {
        let num_4x4 = dims.num_4x4_w.min(dims.max_blocks_wide);
        let coeff_lp = (&raw const (*p).coeff).read() as *mut i16;
        let hadamard_dual = aom_hadamard_lp_8x8_dual.expect("non-null function pointer");
        let mut blk = 0i32;
        let mut r = 0i32;
        while r < dims.max_blocks_high {
            let mut c = 0i32;
            while c < num_4x4 {
                hadamard_dual(
                    src_diff_base.offset(((r * dims.bw + c) << 2) as isize),
                    dims.bw as isize,
                    coeff_lp.offset((blk << 4) as isize),
                );
                blk += 2 * dims.step;
                c += 2 * dims.block_step;
            }
            r += dims.block_step;
        }
    }

    let scan_order = (&raw const av1_scan_orders)
        .cast::<[SCAN_ORDER; 16]>()
        .add(tx_size as usize)
        .cast::<SCAN_ORDER>()
        .add(DCT_DCT as usize);
    let mut dqcoeff_buf: crate::platform::Aligned64<[tran_low_t; 256]> =
        crate::platform::Aligned64([0; 256]);
    let mut qcoeff_buf: crate::platform::Aligned64<[tran_low_t; 256]> =
        crate::platform::Aligned64([0; 256]);
    let mut coeff_buf: crate::platform::Aligned64<[tran_low_t; 256]> =
        crate::platform::Aligned64([0; 256]);
    let mut eob = 0u16;
    let mut low_coeff = coeff_buf.0.as_mut_ptr() as *mut i16;
    let low_qcoeff = qcoeff_buf.0.as_mut_ptr() as *mut i16;
    let low_dqcoeff = dqcoeff_buf.0.as_mut_ptr() as *mut i16;
    let coeff = coeff_buf.0.as_mut_ptr();
    let qcoeff = qcoeff_buf.0.as_mut_ptr();
    let dqcoeff = dqcoeff_buf.0.as_mut_ptr();

    let zbin_qtx = (&raw const (*p).zbin_QTX).read();
    let round_fp_qtx = (&raw const (*p).round_fp_QTX).read();
    let quant_fp_qtx = (&raw const (*p).quant_fp_QTX).read();
    let quant_shift_qtx = (&raw const (*p).quant_shift_QTX).read();
    let dequant_qtx = (&raw const (*p).dequant_QTX).read();
    let p_coeff_lp = (&raw const (*p).coeff).read() as *mut i16;
    let bd = (&raw const (*xd).bd).read();

    let mut block = 0i32;
    let mut r = 0i32;
    while r < dims.max_blocks_high {
        let mut c = 0i32;
        let mut s = 0i32;
        while c < dims.max_blocks_wide {
            let src_diff = src_diff_base.offset(((r * dims.bw + c) << 2) as isize);
            match tx_size as i32 {
                2 => {
                    if use_hbd {
                        aom_hadamard_16x16.expect("non-null function pointer")(
                            src_diff,
                            dims.bw as isize,
                            coeff,
                        );
                        av1_quantize_fp.expect("non-null function pointer")(
                            coeff,
                            256,
                            zbin_qtx,
                            round_fp_qtx,
                            quant_fp_qtx,
                            quant_shift_qtx,
                            qcoeff,
                            dqcoeff,
                            dequant_qtx,
                            &raw mut eob,
                            (&raw const default_scan_fp_16x16_transpose.0).cast::<i16>(),
                            (&raw const av1_default_iscan_fp_16x16_transpose.0).cast::<i16>(),
                        );
                    } else {
                        aom_hadamard_lp_16x16.expect("non-null function pointer")(
                            src_diff,
                            dims.bw as isize,
                            low_coeff,
                        );
                        av1_quantize_lp.expect("non-null function pointer")(
                            low_coeff,
                            256,
                            round_fp_qtx,
                            quant_fp_qtx,
                            low_qcoeff,
                            low_dqcoeff,
                            dequant_qtx,
                            &raw mut eob,
                            (&raw const default_scan_lp_16x16_transpose.0).cast::<i16>(),
                            (&raw const av1_default_iscan_lp_16x16_transpose.0).cast::<i16>(),
                        );
                    }
                }
                1 => {
                    if use_hbd {
                        aom_hadamard_8x8.expect("non-null function pointer")(
                            src_diff,
                            dims.bw as isize,
                            coeff,
                        );
                        av1_quantize_fp.expect("non-null function pointer")(
                            coeff,
                            64,
                            zbin_qtx,
                            round_fp_qtx,
                            quant_fp_qtx,
                            quant_shift_qtx,
                            qcoeff,
                            dqcoeff,
                            dequant_qtx,
                            &raw mut eob,
                            (&raw const default_scan_8x8_transpose.0).cast::<i16>(),
                            (&raw const av1_default_iscan_8x8_transpose.0).cast::<i16>(),
                        );
                    } else {
                        if dims.is_tx_8x8_dual {
                            low_coeff = p_coeff_lp.offset(((block + s) << 4) as isize);
                        } else {
                            aom_hadamard_lp_8x8.expect("non-null function pointer")(
                                src_diff,
                                dims.bw as isize,
                                low_coeff,
                            );
                        }
                        av1_quantize_lp.expect("non-null function pointer")(
                            low_coeff,
                            64,
                            round_fp_qtx,
                            quant_fp_qtx,
                            low_qcoeff,
                            low_dqcoeff,
                            dequant_qtx,
                            &raw mut eob,
                            (&raw const default_scan_8x8_transpose.0).cast::<i16>(),
                            (&raw const av1_default_iscan_8x8_transpose.0).cast::<i16>(),
                        );
                    }
                }
                _ => {
                    c_assert!(
                        tx_size as i32 == TX_4X4 as i32,
                        c"tx_size == TX_4X4",
                        c"upstream/aom/av1/encoder/nonrd_opt.c",
                        250,
                        c"av1_block_yrd"
                    );
                    let scan = (&raw const (*scan_order).scan).read();
                    let iscan = (&raw const (*scan_order).iscan).read();
                    if use_hbd {
                        aom_fdct4x4.expect("non-null function pointer")(src_diff, coeff, dims.bw);
                        av1_quantize_fp.expect("non-null function pointer")(
                            coeff,
                            16,
                            zbin_qtx,
                            round_fp_qtx,
                            quant_fp_qtx,
                            quant_shift_qtx,
                            qcoeff,
                            dqcoeff,
                            dequant_qtx,
                            &raw mut eob,
                            scan,
                            iscan,
                        );
                    } else {
                        aom_fdct4x4_lp_c(src_diff, low_coeff, dims.bw);
                        av1_quantize_lp.expect("non-null function pointer")(
                            low_coeff,
                            16,
                            round_fp_qtx,
                            quant_fp_qtx,
                            low_qcoeff,
                            low_dqcoeff,
                            dequant_qtx,
                            &raw mut eob,
                            scan,
                            iscan,
                        );
                    }
                }
            }

            let ncoeffs = eob as i32;
            c_assert!(
                ncoeffs <= 1024,
                c"*eob <= 1024",
                c"upstream/aom/av1/encoder/nonrd_opt.c",
                297,
                c"av1_block_yrd"
            );
            let (coeff_rate, block_err) = if use_hbd {
                let mut dummy = 0i64;
                let cr = if ncoeffs == 1 {
                    qcoeff.read().wrapping_abs()
                } else if ncoeffs > 1 {
                    aom_satd_c(qcoeff, dims.step << 4)
                } else {
                    0
                };
                let be = av1_highbd_block_error.expect("non-null function pointer")(
                    coeff,
                    dqcoeff,
                    (dims.step << 4) as isize,
                    &raw mut dummy,
                    bd,
                );
                (cr, be)
            } else {
                let cr = if ncoeffs == 1 {
                    (low_qcoeff.read() as i32).wrapping_abs()
                } else if ncoeffs > 1 {
                    aom_satd_lp_c(low_qcoeff, dims.step << 4)
                } else {
                    0
                };
                let be = av1_block_error_lp.expect("non-null function pointer")(
                    low_coeff,
                    low_dqcoeff,
                    (dims.step << 4) as isize,
                );
                (cr, be)
            };
            let blk_skip_val = core_impl::accumulate_yrd_block(
                &mut temp_skippable,
                &mut eob_cost,
                &mut rate,
                &mut dist,
                ncoeffs,
                coeff_rate,
                block_err,
            );
            (&raw mut (*x).txfm_search_info.blk_skip[(r * dims.num_4x4_w + c) as usize])
                .write(blk_skip_val);

            c += dims.block_step;
            s += dims.step;
        }
        block += dims.row_step;
        r += dims.block_step;
    }

    let mut sse = (&raw const (*this_rdc).sse).read();
    let mut skip_txfm = 0u8;
    core_impl::finalize_yrd(
        &mut rate,
        &mut dist,
        &mut sse,
        &mut skip_txfm,
        temp_skippable,
        eob_cost,
    );
    skippable.write(temp_skippable);
    (&raw mut (*this_rdc).rate).write(rate);
    (&raw mut (*this_rdc).dist).write(dist);
    (&raw mut (*this_rdc).sse).write(sse);
    (&raw mut (*this_rdc).skip_txfm).write(skip_txfm);
}

// SAFETY: caller guarantees `x` points to a valid `MACROBLOCK`, `pred_buf` covers
// the luma block at `pred_stride`, and `this_rdc`/`skippable` are valid writable targets.
pub unsafe extern "C-unwind" fn av1_block_yrd_idtx(
    x: *mut MACROBLOCK,
    pred_buf: *const u8,
    pred_stride: i32,
    this_rdc: *mut RD_STATS,
    skippable: *mut i32,
    bsize: BLOCK_SIZE,
    tx_size: TX_SIZE,
) {
    let xd = &raw const (*x).e_mbd;
    let p = &raw mut (*x).plane[AOM_PLANE_Y as usize];
    c_assert!(
        (bsize as i32) < BLOCK_SIZES_ALL as i32,
        c"bsize < BLOCK_SIZES_ALL",
        c"upstream/aom/av1/encoder/nonrd_opt.c",
        385,
        c"av1_block_yrd_idtx"
    );
    let dims = core_impl::compute_yrd_dims(
        bsize,
        tx_size,
        (&raw const (*xd).mb_to_right_edge).read(),
        (&raw const (*xd).mb_to_bottom_edge).read(),
        false,
    );
    let (tx_wd, scan_ptr, iscan_ptr) = match tx_size as i32 {
        4 => {
            c_assert!(
                false,
                c"0",
                c"upstream/aom/av1/encoder/nonrd_opt.c",
                406,
                c"av1_block_yrd_idtx"
            );
            (0usize, ptr::null(), ptr::null())
        }
        3 => {
            c_assert!(
                false,
                c"0",
                c"upstream/aom/av1/encoder/nonrd_opt.c",
                409,
                c"av1_block_yrd_idtx"
            );
            (0usize, ptr::null(), ptr::null())
        }
        2 => (
            16usize,
            (&raw const av1_fast_idtx_scan_16x16.0).cast::<i16>(),
            (&raw const av1_fast_idtx_iscan_16x16.0).cast::<i16>(),
        ),
        1 => (
            8usize,
            (&raw const av1_fast_idtx_scan_8x8.0).cast::<i16>(),
            (&raw const av1_fast_idtx_iscan_8x8.0).cast::<i16>(),
        ),
        _ => {
            c_assert!(
                tx_size as i32 == TX_4X4 as i32,
                c"tx_size == TX_4X4",
                c"upstream/aom/av1/encoder/nonrd_opt.c",
                420,
                c"av1_block_yrd_idtx"
            );
            (
                4usize,
                (&raw const av1_fast_idtx_scan_4x4.0).cast::<i16>(),
                (&raw const av1_fast_idtx_iscan_4x4.0).cast::<i16>(),
            )
        }
    };
    c_assert!(
        !scan_ptr.is_null(),
        c"scan_order != NULL",
        c"upstream/aom/av1/encoder/nonrd_opt.c",
        425,
        c"av1_block_yrd_idtx"
    );

    let src_diff_base = (&raw const (*p).src_diff).read();
    aom_subtract_block.expect("non-null function pointer")(
        dims.bh,
        dims.bw,
        src_diff_base,
        dims.bw as isize,
        (&raw const (*p).src.buf).read(),
        (&raw const (*p).src.stride).read() as isize,
        pred_buf,
        pred_stride as isize,
    );

    let mut dqcoeff_buf: crate::platform::Aligned64<[tran_low_t; 256]> =
        crate::platform::Aligned64([0; 256]);
    let mut qcoeff_buf: crate::platform::Aligned64<[tran_low_t; 256]> =
        crate::platform::Aligned64([0; 256]);
    let mut coeff_buf: crate::platform::Aligned64<[tran_low_t; 256]> =
        crate::platform::Aligned64([0; 256]);
    let mut eob = 0u16;
    let low_coeff = coeff_buf.0.as_mut_ptr() as *mut i16;
    let low_qcoeff = qcoeff_buf.0.as_mut_ptr() as *mut i16;
    let low_dqcoeff = dqcoeff_buf.0.as_mut_ptr() as *mut i16;
    let round_fp_qtx = (&raw const (*p).round_fp_QTX).read();
    let quant_fp_qtx = (&raw const (*p).quant_fp_QTX).read();
    let dequant_qtx = (&raw const (*p).dequant_QTX).read();

    let diff_stride = dims.bw as usize;
    let total_diff = (dims.bh * dims.bw) as usize;
    let src_diff_slice = slice::from_raw_parts(src_diff_base, total_diff);

    let mut temp_skippable = 1i32;
    let mut rate = 0i32;
    let mut dist = 0i64;
    let mut eob_cost = 0i32;

    let mut r = 0i32;
    while r < dims.max_blocks_high {
        let mut c = 0i32;
        while c < dims.max_blocks_wide {
            let offset = ((r * dims.bw + c) << 2) as usize;
            let low_coeff_slice = slice::from_raw_parts_mut(low_coeff, tx_wd * tx_wd);
            core_impl::scale_square_buf_vals(
                low_coeff_slice,
                tx_wd,
                &src_diff_slice[offset..],
                diff_stride,
            );
            av1_quantize_lp.expect("non-null function pointer")(
                low_coeff,
                (tx_wd * tx_wd) as isize,
                round_fp_qtx,
                quant_fp_qtx,
                low_qcoeff,
                low_dqcoeff,
                dequant_qtx,
                &raw mut eob,
                scan_ptr,
                iscan_ptr,
            );
            let ncoeffs = eob as i32;
            c_assert!(
                ncoeffs <= 1024,
                c"*eob <= 1024",
                c"upstream/aom/av1/encoder/nonrd_opt.c",
                442,
                c"av1_block_yrd_idtx"
            );
            let coeff_rate = if ncoeffs == 1 {
                (low_qcoeff.read() as i32).wrapping_abs()
            } else if ncoeffs > 1 {
                aom_satd_lp_c(low_qcoeff, dims.step << 4)
            } else {
                0
            };
            let block_err = av1_block_error_lp.expect("non-null function pointer")(
                low_coeff,
                low_dqcoeff,
                (dims.step << 4) as isize,
            );
            let blk_skip_val = core_impl::accumulate_yrd_block(
                &mut temp_skippable,
                &mut eob_cost,
                &mut rate,
                &mut dist,
                ncoeffs,
                coeff_rate,
                block_err,
            );
            (&raw mut (*x).txfm_search_info.blk_skip[(r * dims.num_4x4_w + c) as usize])
                .write(blk_skip_val);
            c += dims.block_step;
        }
        r += dims.block_step;
    }

    let mut sse = (&raw const (*this_rdc).sse).read();
    let mut skip_txfm = 0u8;
    core_impl::finalize_yrd(
        &mut rate,
        &mut dist,
        &mut sse,
        &mut skip_txfm,
        temp_skippable,
        eob_cost,
    );
    skippable.write(temp_skippable);
    (&raw mut (*this_rdc).rate).write(rate);
    (&raw mut (*this_rdc).dist).write(dist);
    (&raw mut (*this_rdc).sse).write(sse);
    (&raw mut (*this_rdc).skip_txfm).write(skip_txfm);
}

// SAFETY: caller guarantees `cpi`, `x`, `xd`, and `this_rdc` point to valid structures,
// `start_plane..=stop_plane` are valid chroma plane indices (`1..=2`), and
// `cpi->ppi->fn_ptr[plane_bsize].vf` is initialized with valid plane buffers.
pub unsafe extern "C-unwind" fn av1_model_rd_for_sb_uv(
    cpi: *mut AV1_COMP,
    plane_bsize: BLOCK_SIZE,
    x: *mut MACROBLOCK,
    xd: *mut MACROBLOCKD,
    this_rdc: *mut RD_STATS,
    start_plane: i32,
    stop_plane: i32,
) -> i64 {
    let ppi = (&raw const (*cpi).ppi).read();
    let vf = (&raw const (*ppi).fn_ptr[plane_bsize as usize].vf)
        .read()
        .expect("non-null function pointer");
    let num_pels_log2 = num_pels_log2_lookup[plane_bsize as usize] as u32;
    let mut tot_sse = 0i64;
    let mut total_rate = 0i32;
    let mut total_dist = 0i64;
    let mut skip_txfm = 0u8;

    let mut plane = start_plane;
    while plane <= stop_plane {
        if (&raw const (*x).color_sensitivity[(plane - 1) as usize]).read() != 0 {
            let p = &raw const (*x).plane[plane as usize];
            let pd = &raw const (*xd).plane[plane as usize];
            let dequant = (&raw const (*p).dequant_QTX).read();
            let dc_quant = dequant.read() as u32;
            let ac_quant = dequant.add(1).read() as u32;
            let mut sse = 0u32;
            let var = vf(
                (&raw const (*p).src.buf).read(),
                (&raw const (*p).src.stride).read(),
                (&raw const (*pd).dst.buf).read(),
                (&raw const (*pd).dst.stride).read(),
                &raw mut sse,
            );
            c_assert!(
                sse >= var,
                c"sse >= var",
                c"upstream/aom/av1/encoder/nonrd_opt.c",
                490,
                c"av1_model_rd_for_sb_uv"
            );
            tot_sse += sse as i64;
            let mut rate = 0i32;
            let mut dist = 0i64;
            av1_model_rd_from_var_lapndz(
                sse.wrapping_sub(var) as i64,
                num_pels_log2,
                dc_quant >> 3,
                &raw mut rate,
                &raw mut dist,
            );
            total_rate += rate >> 1;
            total_dist += dist << 3;
            av1_model_rd_from_var_lapndz(
                var as i64,
                num_pels_log2,
                ac_quant >> 3,
                &raw mut rate,
                &raw mut dist,
            );
            total_rate += rate;
            total_dist += dist << 4;
        }
        plane += 1;
    }

    let rdmult = (&raw const (*x).rdmult).read();
    core_impl::finalize_model_rd_uv(
        &mut total_rate,
        &mut total_dist,
        &mut skip_txfm,
        rdmult,
        tot_sse,
    );
    (&raw mut (*this_rdc).rate).write(total_rate);
    (&raw mut (*this_rdc).dist).write(total_dist);
    (&raw mut (*this_rdc).skip_txfm).write(skip_txfm);
    tot_sse
}

// SAFETY: caller guarantees `arg` points to a valid `estimate_block_intra_args` with valid
// `cpi`, `x`, and `rdc` pointers, and `plane`/`row`/`col`/`plane_bsize`/`tx_size` lie within
// the active macroblock plane buffers.
pub unsafe extern "C-unwind" fn av1_estimate_block_intra(
    plane: i32,
    _block: i32,
    row: i32,
    col: i32,
    plane_bsize: BLOCK_SIZE,
    tx_size: TX_SIZE,
    arg: *mut core::ffi::c_void,
) {
    let args = arg as *mut estimate_block_intra_args;
    let cpi = (&raw const (*args).cpi).read();
    let cm = &raw mut (*cpi).common;
    let x = (&raw const (*args).x).read();
    let xd = &raw mut (*x).e_mbd;
    let p = &raw mut (*x).plane[plane as usize];
    let pd = &raw mut (*xd).plane[plane as usize];
    let bsize_tx = txsize_to_bsize[tx_size as usize];
    let src_buf_base = (&raw const (*p).src.buf).read();
    let dst_buf_base = (&raw const (*pd).dst.buf).read();
    let src_stride = (&raw const (*p).src.stride).read() as i64;
    let dst_stride = (&raw const (*pd).dst.stride).read() as i64;

    av1_predict_intra_block_facade(cm, xd, plane, col, row, tx_size);

    let prune_mode = (&raw const (*args).prune_mode_based_on_sad).read();
    let prune_pal = (&raw const (*args).prune_palette_sad).read();
    if prune_mode || prune_pal {
        let ppi = (&raw const (*cpi).ppi).read();
        let sdf = (&raw const (*ppi).fn_ptr[plane_bsize as usize].sdf)
            .read()
            .expect("non-null function pointer");
        let this_sad = sdf(
            src_buf_base,
            src_stride as i32,
            dst_buf_base,
            dst_stride as i32,
        );
        let mut best_sad = (&raw const (*args).best_sad).read();
        if core_impl::check_sad_prune(prune_mode, this_sad, &mut best_sad) {
            let rdc = (&raw const (*args).rdc).read();
            (&raw mut (*rdc).rate).write(i32::MAX);
            (&raw mut (*rdc).dist).write(i64::MAX);
            return;
        }
        (&raw mut (*args).best_sad).write(best_sad);
    }

    let mut this_rdc = RD_STATS {
        rate: 0,
        zero_rate: 0,
        dist: 0,
        rdcost: 0,
        sse: 0,
        skip_txfm: 0,
    };
    av1_invalid_rd_stats(&raw mut this_rdc);
    (&raw mut (*p).src.buf)
        .write(src_buf_base.offset((4i64 * (row as i64 * src_stride + col as i64)) as isize));
    (&raw mut (*pd).dst.buf)
        .write(dst_buf_base.offset((4i64 * (row as i64 * dst_stride + col as i64)) as isize));
    if plane == 0 {
        let capped_tx = if (tx_size as i32) < TX_16X16 as i32 {
            tx_size
        } else {
            TX_16X16 as TX_SIZE
        };
        av1_block_yrd(
            x,
            &raw mut this_rdc,
            &raw mut (*args).skippable,
            bsize_tx,
            capped_tx,
        );
    } else {
        av1_model_rd_for_sb_uv(cpi, bsize_tx, x, xd, &raw mut this_rdc, plane, plane);
    }
    (&raw mut (*p).src.buf).write(src_buf_base);
    (&raw mut (*pd).dst.buf).write(dst_buf_base);

    let rdc = (&raw const (*args).rdc).read();
    let cur_rate = (&raw const (*rdc).rate).read();
    let cur_dist = (&raw const (*rdc).dist).read();
    c_assert!(
        cur_rate != i32::MAX && cur_dist != i64::MAX,
        c"args->rdc->rate != INT_MAX && args->rdc->dist != INT64_MAX",
        c"upstream/aom/av1/encoder/nonrd_opt.c",
        666,
        c"av1_estimate_block_intra"
    );
    (&raw mut (*rdc).rate).write(cur_rate + this_rdc.rate);
    (&raw mut (*rdc).dist).write(cur_dist + this_rdc.dist);
}

// SAFETY: caller guarantees `cpi`, `x`, `orig_dst`, `tmp_buffers` (3 entries when
// `reuse_prediction != 0`), `this_mode_pred`, `best_rdc`, `best_pickmode`, and
// `best_sad_norm` point to valid initialized structures for the active block.
pub unsafe extern "C-unwind" fn av1_estimate_intra_mode(
    cpi: *mut AV1_COMP,
    x: *mut MACROBLOCK,
    bsize: BLOCK_SIZE,
    best_early_term: i32,
    ref_cost_intra: u32,
    reuse_prediction: i32,
    orig_dst: *mut buf_2d,
    tmp_buffers: *mut PRED_BUFFER,
    this_mode_pred: *mut *mut PRED_BUFFER,
    best_rdc: *mut RD_STATS,
    best_pickmode: *mut BEST_PICKMODE,
    best_sad_norm: *mut u32,
) {
    let cm = &raw mut (*cpi).common;
    let xd = &raw mut (*x).e_mbd;
    let mi = (*xd).mi.read();
    let segment_id = (*mi).segment_id();
    let is_screen_content =
        (&raw const (*cpi).oxcf.tune_cfg.content).read() as u32 == AOM_CONTENT_SCREEN as u32;
    let seq_params = (&raw const (*cm).seq_params).read();
    let intra_cost_penalty = av1_get_intra_cost_penalty(
        (&raw const (*cm).quant_params.base_qindex).read(),
        (&raw const (*cm).quant_params.y_dc_delta_q).read(),
        (&raw const (*seq_params).bit_depth).read(),
    );
    let ppi = (&raw const (*cpi).ppi).read();
    let svc_sl = (&raw const (*cpi).svc.spatial_layer_id).read();
    let svc_tl = (&raw const (*cpi).svc.temporal_layer_id).read();
    let best_ref = (&raw const (*best_pickmode).best_ref_frame).read();
    let svc_layer_is_key_frame =
        if svc_sl > 0 && best_ref as i32 != GOLDEN_FRAME as i32 && svc_tl > 0 {
            let lc_base = (&raw const (*cpi).svc.layer_context).read();
            (&raw const (*lc_base.offset(svc_tl as isize)).is_key_frame).read()
        } else {
            1
        };
    let source_variance = (&raw const (*x).source_variance).read();
    let source_sad_nonrd = (&raw const (*x).content_state_sb.source_sad_nonrd).read();
    let cs_u = (&raw const (*x).color_sensitivity[0]).read();
    let cs_v = (&raw const (*x).color_sensitivity[1]).read();
    let source_metrics_sb_nonrd = (&raw const (*cpi).sf.rt_sf.source_metrics_sb_nonrd).read();
    let high_source_sad = (&raw const (*cpi).rc.high_source_sad).read();
    let mv0 = (&raw const (*mi).mv[0].as_mv).read();

    let search_inputs = core_impl::IntraModeSearchInputs {
        bsize,
        best_early_term,
        ref_cost_intra,
        is_screen_content,
        rdmult: (&raw const (*x).rdmult).read(),
        intra_cost_penalty,
        check_intra_pred_nonrd: (&raw const (*cpi).sf.rt_sf.check_intra_pred_nonrd).read(),
        svc_spatial_layer_id: svc_sl,
        svc_temporal_layer_id: svc_tl,
        svc_layer_is_key_frame,
        use_svc: (&raw const (*ppi).use_svc).read(),
        use_nonrd_altref_frame: (&raw const (*cpi).sf.rt_sf.use_nonrd_altref_frame).read(),
        nonrd_prune_ref_frame_search: (&raw const (*cpi).sf.rt_sf.nonrd_prune_ref_frame_search)
            .read(),
        source_metrics_sb_nonrd,
        skip_intra_pred: (&raw const (*cpi).sf.rt_sf.skip_intra_pred).read(),
        max_intra_bsize: (&raw const (*cpi).sf.part_sf.max_intra_bsize).read(),
        best_rdcost: (&raw const (*best_rdc).rdcost).read(),
        best_skip_txfm: (&raw const (*best_rdc).skip_txfm).read(),
        best_ref_frame: best_ref,
        best_mode: (&raw const (*best_pickmode).best_mode).read(),
        best_mode_initial_skip_flag: (&raw const (*best_pickmode).best_mode_initial_skip_flag)
            .read(),
        mv0_row: mv0.row,
        mv0_col: mv0.col,
        source_variance,
        source_sad_nonrd,
        color_sensitivity_u: cs_u,
        color_sensitivity_v: cs_v,
        tx_mode_search_type: (&raw const (*x).txfm_search_params.tx_mode_search_type).read(),
        high_source_sad,
    };
    let Some(plan) = core_impl::plan_intra_mode_search(&search_inputs) else {
        return;
    };

    let mut args = estimate_block_intra_args {
        cpi: ptr::null_mut(),
        x: ptr::null_mut(),
        mode: 0,
        skippable: 0,
        rdc: ptr::null_mut(),
        best_sad: 0,
        prune_mode_based_on_sad: false,
        prune_palette_sad: false,
    };
    init_estimate_block_intra_args(&raw mut args, cpi, x);
    if prune_palette_testing_inter(cpi, source_variance) {
        args.prune_palette_sad = true;
    }

    let best_pred = (&raw const (*best_pickmode).best_pred).read();
    if reuse_prediction != 0 && !best_pred.is_null() {
        let bh = block_size_high[bsize as usize] as i32;
        let bw = block_size_wide[bsize as usize] as i32;
        if (&raw const (*best_pred).data).read() == (&raw const (*orig_dst).buf).read() {
            let new_pred = tmp_buffers.offset(get_pred_buffer(tmp_buffers, 3) as isize);
            this_mode_pred.write(new_pred);
            aom_convolve_copy_c(
                (&raw const (*best_pred).data).read(),
                (&raw const (*best_pred).stride).read() as isize,
                (&raw const (*new_pred).data).read(),
                (&raw const (*new_pred).stride).read() as isize,
                bw,
                bh,
            );
            (&raw mut (*best_pickmode).best_pred).write(new_pred);
        }
    }

    let pd_y = &raw mut (*xd).plane[AOM_PLANE_Y as usize];
    (&raw mut (*pd_y).dst).write(orig_dst.read());

    let intra_mask =
        (&raw const (*cpi).sf.rt_sf.intra_y_mode_bsize_mask_nrd[bsize as usize]).read();
    let prune_hv = (&raw const (*cpi).sf.rt_sf.prune_hv_pred_modes_using_src_sad).read();
    let frame_source_sad = (&raw const (*cpi).rc.frame_source_sad).read();
    let avg_source_sad = (&raw const (*cpi).rc.avg_source_sad).read();
    let sb_size = (&raw const (*seq_params).sb_size).read();
    let enable_edge_filter = (&raw const (*seq_params).enable_intra_edge_filter).read() as i32;
    let y_tx_size = max_txsize_lookup[bsize as usize];
    let y_plane_bsize = get_plane_block_size(
        bsize,
        (&raw const (*pd_y).subsampling_x).read(),
        (&raw const (*pd_y).subsampling_y).read(),
    );
    let y_max_blocks_wide = max_block_wide(xd, y_plane_bsize, 0);
    let y_max_blocks_high = max_block_high(xd, y_plane_bsize, 0);

    let mut this_rdc = RD_STATS {
        rate: 0,
        zero_rate: 0,
        dist: 0,
        rdcost: 0,
        sse: 0,
        skip_txfm: 0,
    };

    for midx in 0..RTC_INTRA_MODES as usize {
        let this_mode = intra_mode_list[midx];
        let mode_index = mode_idx[INTRA_FRAME as usize][mode_offset(this_mode) as usize];
        let mode_rd_thresh = (&raw const (*cpi).rd.threshes[segment_id as usize][bsize as usize]
            [mode_index as usize])
            .read() as i64;
        if core_impl::is_prune_intra_mode(
            midx,
            plan.force_intra_check,
            bsize,
            segment_id,
            source_sad_nonrd,
            cs_u,
            cs_v,
            intra_mask,
            prune_hv,
            frame_source_sad,
            avg_source_sad,
        ) {
            continue;
        }
        if core_impl::should_skip_screen_intra(
            is_screen_content,
            source_metrics_sb_nonrd,
            source_sad_nonrd,
            source_variance,
            bsize,
            this_mode,
        ) {
            continue;
        }
        let freq_fact =
            (&raw const (*x).thresh_freq_fact[bsize as usize][mode_index as usize]).read();
        if rd_less_than_thresh(
            (&raw const (*best_rdc).rdcost).read(),
            mode_rd_thresh,
            freq_fact,
        ) != 0
            && (plan.do_early_exit_rdthresh || this_mode as i32 == SMOOTH_PRED as i32)
        {
            continue;
        }

        let uv_bsize = get_plane_block_size(
            bsize,
            (&raw const (*xd).plane[AOM_PLANE_U as usize].subsampling_x).read(),
            (&raw const (*xd).plane[AOM_PLANE_U as usize].subsampling_y).read(),
        );
        (&raw mut (*mi).mode).write(this_mode);
        (&raw mut (*mi).ref_frame[0]).write(INTRA_FRAME as MV_REFERENCE_FRAME);
        (&raw mut (*mi).ref_frame[1]).write(NONE_FRAME as MV_REFERENCE_FRAME);
        av1_invalid_rd_stats(&raw mut this_rdc);
        args.mode = this_mode;
        args.skippable = 1;
        args.rdc = &raw mut this_rdc;
        (&raw mut (*mi).tx_size).write(plan.intra_tx_size);

        // Compute Y intra prediction across max_txsize_lookup blocks.
        let p_y = &raw mut (*x).plane[AOM_PLANE_Y as usize];
        let src_buf_base = (&raw const (*p_y).src.buf).read();
        let dst_buf_base = (&raw const (*pd_y).dst.buf).read();
        let src_stride = (&raw const (*p_y).src.stride).read();
        let dst_stride = (&raw const (*pd_y).dst.stride).read();
        let tx_step = 1 << y_tx_size as i32;
        let mut row = 0i32;
        while row < y_max_blocks_high {
            let mut col = 0i32;
            while col < y_max_blocks_wide {
                let src_off = 4i64 * (row as i64 * src_stride as i64 + col as i64);
                let dst_off = 4i64 * (row as i64 * dst_stride as i64 + col as i64);
                (&raw mut (*p_y).src.buf).write(src_buf_base.offset(src_off as isize));
                let cur_dst = dst_buf_base.offset(dst_off as isize);
                (&raw mut (*pd_y).dst.buf).write(cur_dst);
                av1_predict_intra_block(
                    xd,
                    sb_size,
                    enable_edge_filter,
                    block_size_wide[bsize as usize] as i32,
                    block_size_high[bsize as usize] as i32,
                    y_tx_size,
                    this_mode,
                    0,
                    0,
                    FILTER_INTRA_MODES as FILTER_INTRA_MODE,
                    cur_dst,
                    dst_stride,
                    cur_dst,
                    dst_stride,
                    0,
                    0,
                    0,
                );
                col += tx_step;
            }
            row += tx_step;
        }
        (&raw mut (*p_y).src.buf).write(src_buf_base);
        (&raw mut (*pd_y).dst.buf).write(dst_buf_base);

        av1_block_yrd(
            x,
            &raw mut this_rdc,
            &raw mut args.skippable,
            bsize,
            plan.intra_tx_size,
        );
        if cs_u != 0 {
            av1_foreach_transformed_block_in_plane(
                xd,
                uv_bsize,
                AOM_PLANE_U,
                Some(av1_estimate_block_intra),
                (&raw mut args).cast(),
            );
        }
        if cs_v != 0 {
            av1_foreach_transformed_block_in_plane(
                xd,
                uv_bsize,
                AOM_PLANE_V,
                Some(av1_estimate_block_intra),
                (&raw mut args).cast(),
            );
        }

        let mut mode_cost = 0i32;
        if av1_is_directional_mode(this_mode) != 0 && av1_use_angle_delta(bsize) != 0 {
            let angle_delta = (&raw const (*mi).angle_delta[PLANE_TYPE_Y as usize]).read() as i32;
            mode_cost += (&raw const (*x).mode_costs.angle_delta_cost
                [(this_mode as i32 - V_PRED as i32) as usize]
                [(MAX_ANGLE_DELTA + angle_delta) as usize])
                .read();
        }
        if this_mode as i32 == DC_PRED as i32 && av1_filter_intra_allowed_bsize(cm, bsize) != 0 {
            mode_cost += (&raw const (*x).mode_costs.filter_intra_cost[bsize as usize][0]).read();
        }
        this_rdc.rate = (this_rdc.rate as u32).wrapping_add(ref_cost_intra) as i32
            + plan.intra_cost_penalty
            + mode_cost;
        let raw_rdcost = core_impl::rdcost_from_rate_dist(
            (&raw const (*x).rdmult).read(),
            this_rdc.rate,
            this_rdc.dist,
        );
        this_rdc.rdcost = core_impl::adjust_screen_intra_rdcost(
            raw_rdcost,
            is_screen_content,
            source_metrics_sb_nonrd,
            high_source_sad,
            source_variance,
            source_sad_nonrd,
            cs_u,
            cs_v,
        );

        if this_rdc.rdcost < (&raw const (*best_rdc).rdcost).read() {
            best_rdc.write(this_rdc);
            (&raw mut (*best_pickmode).best_mode).write(this_mode);
            (&raw mut (*best_pickmode).best_tx_size).write(plan.intra_tx_size);
            (&raw mut (*best_pickmode).best_ref_frame).write(INTRA_FRAME as MV_REFERENCE_FRAME);
            (&raw mut (*best_pickmode).best_second_ref_frame)
                .write(NONE_FRAME as MV_REFERENCE_FRAME);
            (&raw mut (*best_pickmode).best_mode_skip_txfm).write(this_rdc.skip_txfm);
            (&raw mut (*mi).uv_mode).write(this_mode as UV_PREDICTION_MODE);
            (&raw mut (*mi).mv[0].as_int).write(INVALID_MV as u32);
            (&raw mut (*mi).mv[1].as_int).write(INVALID_MV as u32);
        }
    }

    (&raw mut (*mi).tx_size).write((&raw const (*best_pickmode).best_tx_size).read());
    best_sad_norm.write(core_impl::normalize_best_sad(args.best_sad, bsize));
}

// SAFETY: caller guarantees `cpi`, `x`, `frame_mv`, `yv12_mb`, and `use_scaled_ref_frame`
// point to valid structures and arrays indexed by `ref_frame` / prediction mode.
#[inline]
pub(crate) unsafe extern "C-unwind" fn find_predictors(
    cpi: *mut AV1_COMP,
    x: *mut MACROBLOCK,
    ref_frame: MV_REFERENCE_FRAME,
    frame_mv: *mut [int_mv; 8],
    yv12_mb: *mut [buf_2d; 3],
    bsize: BLOCK_SIZE,
    force_skip_low_temp_var: i32,
    skip_pred_mv: i32,
    use_scaled_ref_frame: *mut bool,
) {
    let cm = &raw mut (*cpi).common;
    let xd = &raw mut (*x).e_mbd;
    let mbmi = (*xd).mi.read();
    let mbmi_ext = &raw mut (*x).mbmi_ext;
    let ref_0 = get_ref_frame_yv12_buf(cm, ref_frame);
    let ref_is_scaled = (&raw const (*ref_0).c2rust_unnamed_2.c2rust_unnamed.y_crop_height).read()
        != (&raw const (*cm).height).read()
        || (&raw const (*ref_0).c2rust_unnamed_1.c2rust_unnamed.y_crop_width).read()
            != (&raw const (*cm).width).read();
    let scaled_ref = av1_get_scaled_ref_frame(cpi, ref_frame as i32);
    let yv12 = if ref_is_scaled && !scaled_ref.is_null() {
        scaled_ref
    } else {
        ref_0
    };
    let num_planes = av1_num_planes(cm);
    let rf = ref_frame as usize;
    (&raw mut (*x).pred_mv_sad[rf]).write(i32::MAX);
    (&raw mut (*x).pred_mv0_sad[rf]).write(i32::MAX);
    (&raw mut (*x).pred_mv1_sad[rf]).write(i32::MAX);
    (&raw mut (*frame_mv.add(NEWMV as usize))[rf].as_int).write(INVALID_MV as u32);
    c_assert!(
        !yv12.is_null(),
        c"yv12 != NULL",
        c"upstream/aom/av1/encoder/nonrd_opt.h",
        486,
        c"find_predictors"
    );
    if !yv12.is_null() {
        let sf = if !scaled_ref.is_null() {
            ptr::null_mut()
        } else {
            get_ref_scale_factors(cm, ref_frame) as *mut scale_factors
        };
        av1_setup_pred_block(
            xd,
            (&raw mut (*yv12_mb.add(rf))).cast::<buf_2d>(),
            yv12,
            sf,
            sf,
            num_planes,
        );
        av1_find_mv_refs(
            cm,
            xd,
            mbmi,
            ref_frame,
            (&raw mut (*mbmi_ext).ref_mv_count).cast::<u8>(),
            (&raw mut (*xd).ref_mv_stack).cast::<[CANDIDATE_MV; 8]>(),
            (&raw mut (*xd).weight).cast::<[u16; 8]>(),
            ptr::null_mut(),
            (&raw mut (*mbmi_ext).global_mvs).cast::<int_mv>(),
            (&raw mut (*mbmi_ext).mode_context).cast::<i16>(),
        );
        av1_copy_usable_ref_mv_stack_and_weight(xd, mbmi_ext, ref_frame);
        av1_find_best_ref_mvs_from_stack(
            (&raw const (*cm).features.allow_high_precision_mv).read() as i32,
            mbmi_ext,
            ref_frame,
            &raw mut (*frame_mv.add(NEARESTMV as usize))[rf],
            &raw mut (*frame_mv.add(NEARMV as usize))[rf],
            0,
        );
        let gmv = (&raw const (*mbmi_ext).global_mvs[rf]).read();
        (&raw mut (*frame_mv.add(GLOBALMV as usize))[rf]).write(gmv);
        if core_impl::should_run_mv_pred(
            is_one_pass_rt_lag_params(cpi) != 0,
            ref_is_scaled,
            bsize,
            skip_pred_mv,
            force_skip_low_temp_var,
            ref_frame,
        ) {
            av1_mv_pred(
                cpi,
                x,
                (&raw const (*yv12_mb.add(rf))[0].buf).read(),
                (&raw const (*yv12).c2rust_unnamed_3.c2rust_unnamed.y_stride).read(),
                ref_frame as i32,
                bsize,
            );
        }
    }
    if (&raw const (*cm).features.switchable_motion_mode).read() {
        av1_count_overlappable_neighbors(cm, xd);
    }
    (&raw mut (*mbmi).num_proj_ref).write(1u8);
    use_scaled_ref_frame.write(ref_is_scaled && !scaled_ref.is_null());
}

// SAFETY: caller guarantees `cpi` and `xd` point to valid structures and `xd->mi[0]`
// points to an initialized `MB_MODE_INFO`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn get_model_rd_flag(
    cpi: *const AV1_COMP,
    xd: *const MACROBLOCKD,
    bsize: BLOCK_SIZE,
) -> i32 {
    let mbmi = (*xd).mi.read();
    core_impl::model_rd_flag(
        (&raw const (*cpi).oxcf.rc_cfg.mode).read(),
        bsize,
        (*mbmi).segment_id(),
        (&raw const (*cpi).common.quant_params.base_qindex).read(),
        (&raw const (*cpi).oxcf.use_highbitdepth).read(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scale_square_and_yrd_finalize_math() {
        let mut src = [0i16; 32];
        for r in 0..4 {
            for c in 0..4 {
                src[r * 8 + c] = (r * 4 + c) as i16 - 5;
            }
        }
        let mut dst = [0i16; 16];
        core_impl::scale_square_buf_vals(&mut dst, 4, &src, 8);
        assert_eq!(dst[0], -40);
        assert_eq!(dst[5], 0);
        assert_eq!(dst[15], 80);

        let mut rate = 10;
        let mut dist = 200;
        let mut sse = 100;
        let mut skip = 0u8;
        core_impl::finalize_yrd(&mut rate, &mut dist, &mut sse, &mut skip, 1, 3);
        assert_eq!(skip, 1);
        assert_eq!(sse, 1600);
        assert_eq!(dist, 1600);
        assert_eq!(rate, 10);

        let mut rate2 = 5;
        let mut dist2 = 40;
        let mut sse2 = i64::MAX;
        let mut skip2 = 0u8;
        core_impl::finalize_yrd(&mut rate2, &mut dist2, &mut sse2, &mut skip2, 0, 2);
        assert_eq!(skip2, 0);
        assert_eq!(
            rate2,
            (5 << (2 + AV1_PROB_COST_SHIFT)) + (2 << AV1_PROB_COST_SHIFT)
        );
    }

    #[test]
    fn intra_pruning_and_model_rd_flag_logic() {
        assert_eq!(
            core_impl::model_rd_flag(
                AOM_CBR as aom_rc_mode,
                BLOCK_32X32 as BLOCK_SIZE,
                0,
                100,
                false
            ),
            1
        );
        assert_eq!(
            core_impl::model_rd_flag(
                AOM_CBR as aom_rc_mode,
                BLOCK_16X16 as BLOCK_SIZE,
                0,
                100,
                false
            ),
            0
        );
        assert_eq!(
            core_impl::model_rd_flag(
                AOM_CBR as aom_rc_mode,
                BLOCK_32X32 as BLOCK_SIZE,
                1,
                100,
                false
            ),
            0
        );
        assert!(core_impl::should_skip_screen_intra(
            true,
            1,
            kZeroSad as SOURCE_SAD,
            0,
            BLOCK_16X16 as BLOCK_SIZE,
            V_PRED as PREDICTION_MODE
        ));
        assert!(!core_impl::should_skip_screen_intra(
            true,
            1,
            kZeroSad as SOURCE_SAD,
            0,
            BLOCK_16X16 as BLOCK_SIZE,
            DC_PRED as PREDICTION_MODE
        ));
        let mut best_sad = 1000u32;
        assert!(!core_impl::check_sad_prune(true, 1050, &mut best_sad));
        assert!(core_impl::check_sad_prune(true, 1100, &mut best_sad));
        assert!(!core_impl::check_sad_prune(true, 800, &mut best_sad));
        assert_eq!(best_sad, 800);
    }
}
