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
use crate::av1::common::common_data::{block_size_high, block_size_wide, txsize_to_bsize};
use crate::av1::common::mvref_common::av1_find_mv_refs;
use crate::av1::common::reconinter::av1_count_overlappable_neighbors;
use crate::av1::common::reconintra::{
    av1_filter_intra_allowed_bsize, av1_predict_intra_block, av1_predict_intra_block_facade,
};
use crate::av1::common::scan::av1_scan_orders;
use crate::av1::encoder::encodemb::av1_foreach_transformed_block_in_plane;
use crate::av1::encoder::encodemv::av1_find_best_ref_mvs_from_stack;
use crate::av1::encoder::encoder::{get_ref_frame_yv12_buf, is_one_pass_rt_lag_params};
use crate::av1::encoder::rd::{
    av1_get_intra_cost_penalty, av1_get_scaled_ref_frame, av1_mv_pred, av1_setup_pred_block,
};
use crate::av1::encoder::rdopt_utils::av1_copy_usable_ref_mv_stack_and_weight;
use crate::av1::encoder::types::*;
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
    use super::{
        av1_default_iscan_8x8_transpose, av1_default_iscan_fp_16x16_transpose,
        av1_default_iscan_lp_16x16_transpose, av1_fast_idtx_iscan_16x16, av1_fast_idtx_iscan_4x4,
        av1_fast_idtx_iscan_8x8, av1_fast_idtx_scan_16x16, av1_fast_idtx_scan_4x4,
        av1_fast_idtx_scan_8x8, b_height_log2_lookup, b_width_log2_lookup,
        default_scan_8x8_transpose, default_scan_fp_16x16_transpose,
        default_scan_lp_16x16_transpose, intra_mode_list, mode_idx,
    };
    use crate::aom_ports::bitops::get_msb;
    use crate::av1::common::blockd::get_plane_block_size;
    use crate::av1::common::common_data::{
        block_size_high, block_size_wide, max_txsize_lookup, mi_size_high, mi_size_wide,
        num_pels_log2_lookup, tx_mode_to_biggest_tx_size,
    };
    use crate::av1::common::reconintra::{av1_is_directional_mode, av1_use_angle_delta};
    use crate::av1::encoder::aq_cyclicrefresh::cyclic_refresh_segment_id_boosted;
    use crate::av1::encoder::rd::core_impl as rd_core;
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

    #[inline]
    pub(super) fn get_pred_buffer_safe(bufs: &mut [PRED_BUFFER]) -> i32 {
        for (i, b) in bufs.iter_mut().enumerate() {
            if b.in_use == 0 {
                b.in_use = 1;
                return i as i32;
            }
        }
        -1
    }

    pub(super) fn yrd_scan_tables(
        tx_size: TX_SIZE,
        use_hbd: bool,
    ) -> Option<(&'static [i16], &'static [i16])> {
        match tx_size as i32 {
            2 if use_hbd => Some((
                &default_scan_fp_16x16_transpose.0,
                &av1_default_iscan_fp_16x16_transpose.0,
            )),
            2 => Some((
                &default_scan_lp_16x16_transpose.0,
                &av1_default_iscan_lp_16x16_transpose.0,
            )),
            1 => Some((
                &default_scan_8x8_transpose.0,
                &av1_default_iscan_8x8_transpose.0,
            )),
            _ => None,
        }
    }

    pub(super) fn idtx_scan_tables(tx_wd: usize) -> (&'static [i16], &'static [i16]) {
        match tx_wd {
            16 => (&av1_fast_idtx_scan_16x16.0, &av1_fast_idtx_iscan_16x16.0),
            8 => (&av1_fast_idtx_scan_8x8.0, &av1_fast_idtx_iscan_8x8.0),
            _ => (&av1_fast_idtx_scan_4x4.0, &av1_fast_idtx_iscan_4x4.0),
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn block_yrd_safe(
        bsize: BLOCK_SIZE,
        tx_size: TX_SIZE,
        mb_to_right_edge: i32,
        mb_to_bottom_edge: i32,
        use_hbd: bool,
        blk_skip: &mut [u8],
        this_rdc: &mut RD_STATS,
        skippable: &mut i32,
        mut subtract: impl FnMut(i32, i32),
        mut hadamard_dual: impl FnMut(isize, isize, isize),
        mut eval_block: impl FnMut(
            isize,
            i32,
            isize,
            i32,
            Option<(&[i16], &[i16])>,
            &mut [tran_low_t; 256],
            &mut [tran_low_t; 256],
            &mut [tran_low_t; 256],
        ) -> (u16, i32, i64),
    ) {
        c_assert!(
            (bsize as i32) < BLOCK_SIZES_ALL as i32,
            c"bsize < BLOCK_SIZES_ALL",
            c"upstream/aom/av1/encoder/nonrd_opt.c",
            131,
            c"av1_block_yrd"
        );
        let dims = compute_yrd_dims(bsize, tx_size, mb_to_right_edge, mb_to_bottom_edge, use_hbd);
        subtract(dims.bh, dims.bw);

        if dims.is_tx_8x8_dual {
            let num_4x4 = dims.num_4x4_w.min(dims.max_blocks_wide);
            let mut blk = 0i32;
            let mut r = 0i32;
            while r < dims.max_blocks_high {
                let mut c = 0i32;
                while c < num_4x4 {
                    hadamard_dual(
                        ((r * dims.bw + c) << 2) as isize,
                        dims.bw as isize,
                        (blk << 4) as isize,
                    );
                    blk += 2 * dims.step;
                    c += 2 * dims.block_step;
                }
                r += dims.block_step;
            }
        }

        let mut dqcoeff_buf = crate::platform::Aligned64([0 as tran_low_t; 256]);
        let mut qcoeff_buf = crate::platform::Aligned64([0 as tran_low_t; 256]);
        let mut coeff_buf = crate::platform::Aligned64([0 as tran_low_t; 256]);
        let scan_pair = yrd_scan_tables(tx_size, use_hbd);

        let mut temp_skippable = 1i32;
        let mut rate = 0i32;
        let mut dist = 0i64;
        let mut eob_cost = 0i32;
        let mut block = 0i32;
        let mut r = 0i32;
        while r < dims.max_blocks_high {
            let mut c = 0i32;
            let mut s = 0i32;
            while c < dims.max_blocks_wide {
                if tx_size as i32 != 2 && tx_size as i32 != 1 {
                    c_assert!(
                        tx_size as i32 == TX_4X4 as i32,
                        c"tx_size == TX_4X4",
                        c"upstream/aom/av1/encoder/nonrd_opt.c",
                        250,
                        c"av1_block_yrd"
                    );
                }
                let (eob, coeff_rate, block_err) = eval_block(
                    ((r * dims.bw + c) << 2) as isize,
                    dims.bw,
                    if dims.is_tx_8x8_dual {
                        ((block + s) << 4) as isize
                    } else {
                        -1
                    },
                    dims.step << 4,
                    scan_pair,
                    &mut coeff_buf.0,
                    &mut qcoeff_buf.0,
                    &mut dqcoeff_buf.0,
                );
                let ncoeffs = eob as i32;
                c_assert!(
                    ncoeffs <= 1024,
                    c"*eob <= 1024",
                    c"upstream/aom/av1/encoder/nonrd_opt.c",
                    297,
                    c"av1_block_yrd"
                );
                blk_skip[(r * dims.num_4x4_w + c) as usize] = accumulate_yrd_block(
                    &mut temp_skippable,
                    &mut eob_cost,
                    &mut rate,
                    &mut dist,
                    ncoeffs,
                    coeff_rate,
                    block_err,
                );
                c += dims.block_step;
                s += dims.step;
            }
            block += dims.row_step;
            r += dims.block_step;
        }

        let mut sse = this_rdc.sse;
        let mut skip_txfm = 0u8;
        finalize_yrd(
            &mut rate,
            &mut dist,
            &mut sse,
            &mut skip_txfm,
            temp_skippable,
            eob_cost,
        );
        *skippable = temp_skippable;
        this_rdc.rate = rate;
        this_rdc.dist = dist;
        this_rdc.sse = sse;
        this_rdc.skip_txfm = skip_txfm;
    }

    pub(super) fn validate_idtx_dims(
        bsize: BLOCK_SIZE,
        tx_size: TX_SIZE,
        mb_to_right_edge: i32,
        mb_to_bottom_edge: i32,
    ) -> (YrdDims, usize) {
        c_assert!(
            (bsize as i32) < BLOCK_SIZES_ALL as i32,
            c"bsize < BLOCK_SIZES_ALL",
            c"upstream/aom/av1/encoder/nonrd_opt.c",
            385,
            c"av1_block_yrd_idtx"
        );
        let dims = compute_yrd_dims(bsize, tx_size, mb_to_right_edge, mb_to_bottom_edge, false);
        let tx_wd = match tx_size as i32 {
            4 => {
                c_assert!(
                    false,
                    c"0",
                    c"upstream/aom/av1/encoder/nonrd_opt.c",
                    406,
                    c"av1_block_yrd_idtx"
                );
                0
            }
            3 => {
                c_assert!(
                    false,
                    c"0",
                    c"upstream/aom/av1/encoder/nonrd_opt.c",
                    409,
                    c"av1_block_yrd_idtx"
                );
                0
            }
            2 => 16,
            1 => 8,
            _ => {
                c_assert!(
                    tx_size as i32 == TX_4X4 as i32,
                    c"tx_size == TX_4X4",
                    c"upstream/aom/av1/encoder/nonrd_opt.c",
                    420,
                    c"av1_block_yrd_idtx"
                );
                4
            }
        };
        c_assert!(
            tx_wd != 0,
            c"scan_order != NULL",
            c"upstream/aom/av1/encoder/nonrd_opt.c",
            425,
            c"av1_block_yrd_idtx"
        );
        (dims, tx_wd)
    }

    pub(super) fn yrd_nq(tx_size: TX_SIZE) -> isize {
        match tx_size as i32 {
            2 => 256,
            1 => 64,
            _ => 16,
        }
    }

    pub(super) fn yrd_coeff_rate(eob: u16, q0: i32, satd: impl FnOnce() -> i32) -> i32 {
        if eob == 1 {
            q0.wrapping_abs()
        } else if eob > 1 {
            satd()
        } else {
            0
        }
    }

    pub(super) fn block_yrd_idtx_safe(
        dims: YrdDims,
        tx_wd: usize,
        src_diff: &[i16],
        blk_skip: &mut [u8],
        this_rdc: &mut RD_STATS,
        skippable: &mut i32,
        mut quant_eval: impl FnMut(
            &[i16],
            i32,
            &[i16],
            &[i16],
            &mut [i16; 256],
            &mut [i16; 256],
        ) -> (u16, i64),
        mut satd_lp: impl FnMut(&[i16; 256], i32) -> i32,
    ) {
        let diff_stride = dims.bw as usize;
        let (scan, iscan) = idtx_scan_tables(tx_wd);
        let mut low_coeff_buf = crate::platform::Aligned64([0i16; 256]);
        let mut qcoeff_buf = crate::platform::Aligned64([0i16; 256]);
        let mut dqcoeff_buf = crate::platform::Aligned64([0i16; 256]);
        let mut temp_skippable = 1i32;
        let mut rate = 0i32;
        let mut dist = 0i64;
        let mut eob_cost = 0i32;
        let mut r = 0i32;
        while r < dims.max_blocks_high {
            let mut c = 0i32;
            while c < dims.max_blocks_wide {
                let offset = ((r * dims.bw + c) << 2) as usize;
                let lc = &mut low_coeff_buf.0[..tx_wd * tx_wd];
                scale_square_buf_vals(lc, tx_wd, &src_diff[offset..], diff_stride);
                let nel = dims.step << 4;
                let (eob, block_err) =
                    quant_eval(lc, nel, scan, iscan, &mut qcoeff_buf.0, &mut dqcoeff_buf.0);
                let coeff_rate = yrd_coeff_rate(eob, i32::from(qcoeff_buf.0[0]), || {
                    satd_lp(&qcoeff_buf.0, nel)
                });
                let ncoeffs = eob as i32;
                c_assert!(
                    ncoeffs <= 1024,
                    c"*eob <= 1024",
                    c"upstream/aom/av1/encoder/nonrd_opt.c",
                    442,
                    c"av1_block_yrd_idtx"
                );
                blk_skip[(r * dims.num_4x4_w + c) as usize] = accumulate_yrd_block(
                    &mut temp_skippable,
                    &mut eob_cost,
                    &mut rate,
                    &mut dist,
                    ncoeffs,
                    coeff_rate,
                    block_err,
                );
                c += dims.block_step;
            }
            r += dims.block_step;
        }
        let mut sse = this_rdc.sse;
        let mut skip_txfm = 0u8;
        finalize_yrd(
            &mut rate,
            &mut dist,
            &mut sse,
            &mut skip_txfm,
            temp_skippable,
            eob_cost,
        );
        *skippable = temp_skippable;
        this_rdc.rate = rate;
        this_rdc.dist = dist;
        this_rdc.sse = sse;
        this_rdc.skip_txfm = skip_txfm;
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn model_rd_for_sb_uv_safe(
        plane_bsize: BLOCK_SIZE,
        color_sensitivity: [u8; 2],
        rdmult: i32,
        start_plane: i32,
        stop_plane: i32,
        this_rdc: &mut RD_STATS,
        mut eval_plane: impl FnMut(i32) -> (u32, u32, u32, u32),
    ) -> i64 {
        let num_pels_log2 = num_pels_log2_lookup[plane_bsize as usize] as u32;
        let mut tot_sse = 0i64;
        let mut total_rate = 0i32;
        let mut total_dist = 0i64;
        let mut skip_txfm = 0u8;
        for plane in start_plane..=stop_plane {
            if color_sensitivity[(plane - 1) as usize] != 0 {
                let (var, sse, dc_quant, ac_quant) = eval_plane(plane);
                c_assert!(
                    sse >= var,
                    c"sse >= var",
                    c"upstream/aom/av1/encoder/nonrd_opt.c",
                    490,
                    c"av1_model_rd_for_sb_uv"
                );
                tot_sse += sse as i64;
                let (r_dc, d_dc) = rd_core::model_rd_from_var_lapndz(
                    sse.wrapping_sub(var) as i64,
                    num_pels_log2,
                    dc_quant >> 3,
                );
                total_rate += r_dc >> 1;
                total_dist += d_dc << 3;
                let (r_ac, d_ac) =
                    rd_core::model_rd_from_var_lapndz(var as i64, num_pels_log2, ac_quant >> 3);
                total_rate += r_ac;
                total_dist += d_ac << 4;
            }
        }
        finalize_model_rd_uv(
            &mut total_rate,
            &mut total_dist,
            &mut skip_txfm,
            rdmult,
            tot_sse,
        );
        this_rdc.rate = total_rate;
        this_rdc.dist = total_dist;
        this_rdc.skip_txfm = skip_txfm;
        tot_sse
    }

    pub(super) fn estimate_block_intra_safe(
        plane: i32,
        tx_size: TX_SIZE,
        prune_mode: bool,
        prune_pal: bool,
        best_sad: &mut u32,
        rdc: &mut RD_STATS,
        mut eval_sad: impl FnMut() -> u32,
        mut eval_rd: impl FnMut(TX_SIZE, &mut RD_STATS),
    ) {
        if prune_mode || prune_pal {
            let this_sad = eval_sad();
            if check_sad_prune(prune_mode, this_sad, best_sad) {
                rdc.rate = i32::MAX;
                rdc.dist = i64::MAX;
                return;
            }
        }
        let mut this_rdc = rd_core::invalid_rd_stats();
        let capped_tx = if plane == 0 && (tx_size as i32) >= TX_16X16 as i32 {
            TX_16X16 as TX_SIZE
        } else {
            tx_size
        };
        eval_rd(capped_tx, &mut this_rdc);
        c_assert!(
            rdc.rate != i32::MAX && rdc.dist != i64::MAX,
            c"args->rdc->rate != INT_MAX && args->rdc->dist != INT64_MAX",
            c"upstream/aom/av1/encoder/nonrd_opt.c",
            666,
            c"av1_estimate_block_intra"
        );
        rdc.rate += this_rdc.rate;
        rdc.dist += this_rdc.dist;
    }

    pub(super) fn make_intra_args(
        cpi: *mut AV1_COMP,
        x: *mut MACROBLOCK,
        prune_palette_sad: bool,
    ) -> estimate_block_intra_args {
        estimate_block_intra_args {
            cpi,
            x,
            mode: DC_PRED as PREDICTION_MODE,
            skippable: 1,
            rdc: core::ptr::null_mut(),
            best_sad: u32::MAX,
            prune_mode_based_on_sad: false,
            prune_palette_sad,
        }
    }

    #[inline]
    pub(super) fn classify_scaled_ref(
        r0_w: i32,
        r0_h: i32,
        cm_w: i32,
        cm_h: i32,
        has_scaled_ref: bool,
    ) -> (bool, bool) {
        let scaled = r0_h != cm_h || r0_w != cm_w;
        (scaled, scaled && has_scaled_ref)
    }

    pub(super) fn intra_mode_indices() -> [(usize, Option<usize>); 4] {
        let mut out = [(0usize, None); 4];
        for midx in 0..RTC_INTRA_MODES as usize {
            let tm = intra_mode_list[midx];
            let mi_i = mode_idx[INTRA_FRAME as usize][rd_core::mode_offset(tm) as usize] as usize;
            let dir =
                (av1_is_directional_mode(tm) != 0).then(|| (tm as i32 - V_PRED as i32) as usize);
            out[midx] = (mi_i, dir);
        }
        out
    }

    #[inline]
    pub(super) fn prune_palette_testing_inter_cfg(
        ox: &AV1EncoderConfig,
        rc: &RATE_CONTROL,
        rt: &REAL_TIME_SPEED_FEATURES,
        source_variance: u32,
    ) -> bool {
        prune_palette_testing_inter(
            ox.tune_cfg.content,
            ox.speed,
            rc.high_source_sad,
            rt.prune_palette_search_nonrd,
            rt.rc_compute_spatial_var_sc_kf,
            rc.frame_spatial_variance,
            rc.perc_spatial_flat_blocks,
            rc.percent_blocks_with_motion,
            source_variance,
        )
    }

    /// Rate-distortion thresholds and angle costs of the intra modes of real-time coding.
    #[inline]
    pub(super) fn intra_mode_costs(
        threshes: &[i32; MAX_MODES as usize],
        thresh_freq_fact: &[i32; MAX_MODES as usize],
        mc: &ModeCosts,
        angle_idx: usize,
    ) -> ([(i64, i32); 4], [i32; 4]) {
        let (mut thresh_freq, mut angle_costs) = ([(0i64, 0i32); 4], [0i32; 4]);
        for (midx, (mi_i, dir)) in intra_mode_indices().into_iter().enumerate() {
            thresh_freq[midx] = (i64::from(threshes[mi_i]), thresh_freq_fact[mi_i]);
            if let Some(di) = dir {
                angle_costs[midx] = mc.angle_delta_cost[di][angle_idx];
            }
        }
        (thresh_freq, angle_costs)
    }

    /// State of the block that the intra search reads besides the frame-level settings.
    pub(super) struct IntraBlockState {
        pub svc_spatial_layer_id: i32,
        pub svc_temporal_layer_id: i32,
        pub svc_layer_kf: i32,
        pub use_svc: i32,
        pub intra_cost_penalty: i32,
        pub filter_intra_allowed: bool,
        pub y_max_blocks_wide: i32,
        pub y_max_blocks_high: i32,
        pub rdmult: i32,
        pub source_variance: u32,
        pub source_sad_nonrd: SOURCE_SAD,
        pub color_sensitivity: [u8; 2],
        pub tx_mode_search_type: TX_MODE,
        pub uv_subsampling_x: i32,
        pub uv_subsampling_y: i32,
        pub segment_id: u8,
        pub mv0: MV,
        pub bsize: BLOCK_SIZE,
        pub best_early_term: i32,
        pub ref_cost_intra: u32,
    }

    #[inline]
    pub(super) fn intra_search_snapshot(
        tune_content: aom_tune_content,
        sf: &SPEED_FEATURES,
        rc: &RATE_CONTROL,
        best_rdc: &RD_STATS,
        best: &BEST_PICKMODE,
        filter_cost: i32,
        (thresh_freq, angle_costs): ([(i64, i32); 4], [i32; 4]),
        b: IntraBlockState,
    ) -> IntraSearchSnapshot {
        let rt = &sf.rt_sf;
        IntraSearchSnapshot {
            tune_content,
            check_intra_pred_nonrd: rt.check_intra_pred_nonrd,
            svc_spatial_layer_id: b.svc_spatial_layer_id,
            svc_temporal_layer_id: b.svc_temporal_layer_id,
            svc_layer_kf: b.svc_layer_kf,
            use_svc: b.use_svc,
            use_nonrd_altref_frame: rt.use_nonrd_altref_frame,
            nonrd_prune_ref_frame_search: rt.nonrd_prune_ref_frame_search,
            source_metrics_sb_nonrd: rt.source_metrics_sb_nonrd,
            skip_intra_pred: rt.skip_intra_pred,
            max_intra_bsize: sf.part_sf.max_intra_bsize,
            intra_y_mode_bsize_mask: rt.intra_y_mode_bsize_mask_nrd[b.bsize as usize],
            prune_hv: rt.prune_hv_pred_modes_using_src_sad,
            high_source_sad: rc.high_source_sad,
            frame_source_sad: rc.frame_source_sad,
            avg_source_sad: rc.avg_source_sad,
            intra_cost_penalty: b.intra_cost_penalty,
            filter_intra_allowed: b.filter_intra_allowed,
            y_max_blocks_wide: b.y_max_blocks_wide,
            y_max_blocks_high: b.y_max_blocks_high,
            rdmult: b.rdmult,
            source_variance: b.source_variance,
            source_sad_nonrd: b.source_sad_nonrd,
            color_sensitivity: b.color_sensitivity,
            tx_mode_search_type: b.tx_mode_search_type,
            uv_subsampling_x: b.uv_subsampling_x,
            uv_subsampling_y: b.uv_subsampling_y,
            segment_id: b.segment_id,
            mv0: b.mv0,
            best_rdcost: best_rdc.rdcost,
            best_skip_txfm: best_rdc.skip_txfm,
            best_ref_frame: best.best_ref_frame,
            best_mode: best.best_mode,
            best_mode_initial_skip_flag: best.best_mode_initial_skip_flag,
            filter_cost,
            thresh_freq,
            angle_costs,
            bsize: b.bsize,
            best_early_term: b.best_early_term,
            ref_cost_intra: b.ref_cost_intra,
        }
    }

    pub(super) struct IntraSearchSnapshot {
        pub tune_content: aom_tune_content,
        pub check_intra_pred_nonrd: i32,
        pub svc_spatial_layer_id: i32,
        pub svc_temporal_layer_id: i32,
        pub svc_layer_kf: i32,
        pub use_svc: i32,
        pub use_nonrd_altref_frame: i32,
        pub nonrd_prune_ref_frame_search: i32,
        pub source_metrics_sb_nonrd: i32,
        pub skip_intra_pred: i32,
        pub max_intra_bsize: BLOCK_SIZE,
        pub intra_y_mode_bsize_mask: i32,
        pub prune_hv: bool,
        pub high_source_sad: i32,
        pub frame_source_sad: u64,
        pub avg_source_sad: u64,
        pub intra_cost_penalty: i32,
        pub filter_intra_allowed: bool,
        pub y_max_blocks_wide: i32,
        pub y_max_blocks_high: i32,
        pub rdmult: i32,
        pub source_variance: u32,
        pub source_sad_nonrd: SOURCE_SAD,
        pub color_sensitivity: [u8; 2],
        pub tx_mode_search_type: TX_MODE,
        pub uv_subsampling_x: i32,
        pub uv_subsampling_y: i32,
        pub segment_id: u8,
        pub mv0: MV,
        pub best_rdcost: i64,
        pub best_skip_txfm: u8,
        pub best_ref_frame: MV_REFERENCE_FRAME,
        pub best_mode: PREDICTION_MODE,
        pub best_mode_initial_skip_flag: u8,
        pub filter_cost: i32,
        pub thresh_freq: [(i64, i32); 4],
        pub angle_costs: [i32; 4],
        pub bsize: BLOCK_SIZE,
        pub best_early_term: i32,
        pub ref_cost_intra: u32,
    }

    pub(super) struct IntraLoopMeta {
        pub bsize: BLOCK_SIZE,
        pub segment_id: u8,
        pub ref_cost_intra: u32,
        pub is_screen_content: bool,
        pub source_metrics_sb_nonrd: i32,
        pub high_source_sad: i32,
        pub source_variance: u32,
        pub source_sad_nonrd: SOURCE_SAD,
        pub cs_u: u8,
        pub cs_v: u8,
        pub intra_mask: i32,
        pub prune_hv: bool,
        pub frame_source_sad: u64,
        pub avg_source_sad: u64,
        pub rdmult: i32,
        pub y_tx_size: TX_SIZE,
        pub y_max_blocks_wide: i32,
        pub y_max_blocks_high: i32,
        pub uv_bsize: BLOCK_SIZE,
        pub thresh_freq: [(i64, i32); 4],
        pub mode_costs: [i32; 4],
    }

    pub(super) fn prepare_intra_search(
        s: &IntraSearchSnapshot,
    ) -> Option<(IntraModeSearchPlan, IntraLoopMeta)> {
        let is_screen_content = s.tune_content as u32 == AOM_CONTENT_SCREEN as u32;
        let plan = plan_intra_mode_search(&IntraModeSearchInputs {
            bsize: s.bsize,
            best_early_term: s.best_early_term,
            ref_cost_intra: s.ref_cost_intra,
            is_screen_content,
            rdmult: s.rdmult,
            intra_cost_penalty: s.intra_cost_penalty,
            check_intra_pred_nonrd: s.check_intra_pred_nonrd,
            svc_spatial_layer_id: s.svc_spatial_layer_id,
            svc_temporal_layer_id: s.svc_temporal_layer_id,
            svc_layer_is_key_frame: s.svc_layer_kf,
            use_svc: s.use_svc,
            use_nonrd_altref_frame: s.use_nonrd_altref_frame,
            nonrd_prune_ref_frame_search: s.nonrd_prune_ref_frame_search,
            source_metrics_sb_nonrd: s.source_metrics_sb_nonrd,
            skip_intra_pred: s.skip_intra_pred,
            max_intra_bsize: s.max_intra_bsize,
            best_rdcost: s.best_rdcost,
            best_skip_txfm: s.best_skip_txfm,
            best_ref_frame: s.best_ref_frame,
            best_mode: s.best_mode,
            best_mode_initial_skip_flag: s.best_mode_initial_skip_flag,
            mv0_row: s.mv0.row,
            mv0_col: s.mv0.col,
            source_variance: s.source_variance,
            source_sad_nonrd: s.source_sad_nonrd,
            color_sensitivity_u: s.color_sensitivity[0],
            color_sensitivity_v: s.color_sensitivity[1],
            tx_mode_search_type: s.tx_mode_search_type,
            high_source_sad: s.high_source_sad,
        })?;
        let uv_bsize = get_plane_block_size(s.bsize, s.uv_subsampling_x, s.uv_subsampling_y);
        let mut mode_costs = [0i32; 4];
        let use_angle = av1_use_angle_delta(s.bsize) != 0;
        for midx in 0..RTC_INTRA_MODES as usize {
            let tm = intra_mode_list[midx];
            let mut mc = 0i32;
            if av1_is_directional_mode(tm) != 0 && use_angle {
                mc += s.angle_costs[midx];
            }
            if tm as i32 == DC_PRED as i32 && s.filter_intra_allowed {
                mc += s.filter_cost;
            }
            mode_costs[midx] = mc;
        }
        Some((
            plan,
            IntraLoopMeta {
                bsize: s.bsize,
                segment_id: s.segment_id,
                ref_cost_intra: s.ref_cost_intra,
                is_screen_content,
                source_metrics_sb_nonrd: s.source_metrics_sb_nonrd,
                high_source_sad: s.high_source_sad,
                source_variance: s.source_variance,
                source_sad_nonrd: s.source_sad_nonrd,
                cs_u: s.color_sensitivity[0],
                cs_v: s.color_sensitivity[1],
                intra_mask: s.intra_y_mode_bsize_mask,
                prune_hv: s.prune_hv,
                frame_source_sad: s.frame_source_sad,
                avg_source_sad: s.avg_source_sad,
                rdmult: s.rdmult,
                y_tx_size: max_txsize_lookup[s.bsize as usize],
                y_max_blocks_wide: s.y_max_blocks_wide,
                y_max_blocks_high: s.y_max_blocks_high,
                uv_bsize,
                thresh_freq: s.thresh_freq,
                mode_costs,
            },
        ))
    }

    pub(super) fn estimate_intra_mode_loop_safe(
        plan: &IntraModeSearchPlan,
        m: &IntraLoopMeta,
        best_rdc: &mut RD_STATS,
        best_pm: &mut BEST_PICKMODE,
        mut predict_y_block: impl FnMut(PREDICTION_MODE, i32, i32, i32, i32),
        mut eval_mode_rd: impl FnMut(PREDICTION_MODE, &mut RD_STATS),
        mut update_mi_best: impl FnMut(PREDICTION_MODE),
    ) {
        let tx_step = 1 << m.y_tx_size as i32;
        let bw = block_size_wide[m.bsize as usize] as i32;
        let bh = block_size_high[m.bsize as usize] as i32;
        for midx in 0..RTC_INTRA_MODES as usize {
            let this_mode = intra_mode_list[midx];
            let (mode_rd_thresh, freq_fact) = m.thresh_freq[midx];
            if is_prune_intra_mode(
                midx,
                plan.force_intra_check,
                m.bsize,
                m.segment_id,
                m.source_sad_nonrd,
                m.cs_u,
                m.cs_v,
                m.intra_mask,
                m.prune_hv,
                m.frame_source_sad,
                m.avg_source_sad,
            ) {
                continue;
            }
            if should_skip_screen_intra(
                m.is_screen_content,
                m.source_metrics_sb_nonrd,
                m.source_sad_nonrd,
                m.source_variance,
                m.bsize,
                this_mode,
            ) {
                continue;
            }
            if rd_core::rd_less_than_thresh(best_rdc.rdcost, mode_rd_thresh, freq_fact) != 0
                && (plan.do_early_exit_rdthresh || this_mode as i32 == SMOOTH_PRED as i32)
            {
                continue;
            }
            let mut this_rdc = rd_core::invalid_rd_stats();
            let mut row = 0i32;
            while row < m.y_max_blocks_high {
                let mut col = 0i32;
                while col < m.y_max_blocks_wide {
                    predict_y_block(this_mode, row, col, bw, bh);
                    col += tx_step;
                }
                row += tx_step;
            }
            eval_mode_rd(this_mode, &mut this_rdc);
            this_rdc.rate = (this_rdc.rate as u32).wrapping_add(m.ref_cost_intra) as i32
                + plan.intra_cost_penalty
                + m.mode_costs[midx];
            let raw_rdcost = rdcost_from_rate_dist(m.rdmult, this_rdc.rate, this_rdc.dist);
            this_rdc.rdcost = adjust_screen_intra_rdcost(
                raw_rdcost,
                m.is_screen_content,
                m.source_metrics_sb_nonrd,
                m.high_source_sad,
                m.source_variance,
                m.source_sad_nonrd,
                m.cs_u,
                m.cs_v,
            );
            if this_rdc.rdcost < best_rdc.rdcost {
                *best_rdc = this_rdc;
                best_pm.best_mode = this_mode;
                best_pm.best_tx_size = plan.intra_tx_size;
                best_pm.best_ref_frame = INTRA_FRAME as MV_REFERENCE_FRAME;
                best_pm.best_second_ref_frame = NONE_FRAME as MV_REFERENCE_FRAME;
                best_pm.best_mode_skip_txfm = this_rdc.skip_txfm;
                update_mi_best(this_mode);
            }
        }
    }

    pub(super) fn assert_yv12_non_null(non_null: bool) {
        c_assert!(
            non_null,
            c"yv12 != NULL",
            c"upstream/aom/av1/encoder/nonrd_opt.h",
            486,
            c"find_predictors"
        );
    }
}

// SAFETY: caller guarantees `args` points to writable `estimate_block_intra_args` storage.
#[inline]
pub(crate) unsafe extern "C-unwind" fn init_estimate_block_intra_args(
    args: *mut estimate_block_intra_args,
    cpi: *mut AV1_COMP,
    x: *mut MACROBLOCK,
) {
    args.write(core_impl::make_intra_args(cpi, x, false));
}

// SAFETY: caller guarantees `p` points to at least `len` initialized `PRED_BUFFER` entries.
#[inline]
pub(crate) unsafe extern "C-unwind" fn get_pred_buffer(p: *mut PRED_BUFFER, len: i32) -> i32 {
    core_impl::get_pred_buffer_safe(slice::from_raw_parts_mut(p, len.max(0) as usize))
}

// SAFETY: caller guarantees `cpi` points to a valid `AV1_COMP`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn prune_palette_testing_inter(
    cpi: *mut AV1_COMP,
    sv: u32,
) -> bool {
    core_impl::prune_palette_testing_inter_cfg(&(*cpi).oxcf, &(*cpi).rc, &(*cpi).sf.rt_sf, sv)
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
    let (xd, py, pdy) = (
        &raw const (*x).e_mbd,
        &raw const (*x).plane[AOM_PLANE_Y as usize],
        &raw const (*x).e_mbd.plane[AOM_PLANE_Y as usize],
    );
    let (hbd, bd, nq) = (
        is_cur_buf_hbd(xd) != 0,
        (*xd).bd,
        core_impl::yrd_nq(tx_size),
    );
    let (sd0, clp, zb, rfp, qfp, qs, dq) = (
        (*py).src_diff,
        (*py).coeff as *mut i16,
        (*py).zbin_QTX,
        (*py).round_fp_QTX,
        (*py).quant_fp_QTX,
        (*py).quant_shift_QTX,
        (*py).dequant_QTX,
    );
    let (sb, ss, db, ds) = (
        (*py).src.buf,
        (*py).src.stride as isize,
        (*pdy).dst.buf,
        (*pdy).dst.stride as isize,
    );
    let so = (&raw const av1_scan_orders)
        .cast::<[SCAN_ORDER; 16]>()
        .add(tx_size as usize)
        .cast::<SCAN_ORDER>()
        .add(DCT_DCT as usize);
    core_impl::block_yrd_safe(
        bsize,
        tx_size,
        (*xd).mb_to_right_edge,
        (*xd).mb_to_bottom_edge,
        hbd,
        &mut (*x).txfm_search_info.blk_skip,
        &mut *this_rdc,
        &mut *skippable,
        |bh, bw| {
            (if hbd {
                *aom_highbd_subtract_block
            } else {
                *aom_subtract_block
            })
            .expect("non-null")(bh, bw, sd0, bw as isize, sb, ss, db, ds)
        },
        |so, bw, co| {
            aom_hadamard_lp_8x8_dual.expect("non-null")(sd0.offset(so), bw, clp.offset(co))
        },
        |soff, bw, doff, nel, sc_p, cb, qb, dqb| {
            let (sd, co, qc, dqc) = (
                sd0.offset(soff),
                cb.as_mut_ptr(),
                qb.as_mut_ptr(),
                dqb.as_mut_ptr(),
            );
            let (lc, lq, ldq) = (
                if doff >= 0 {
                    clp.offset(doff)
                } else {
                    co as *mut i16
                },
                qc as *mut i16,
                dqc as *mut i16,
            );
            let (sc, isc) = sc_p.map_or(((*so).scan, (*so).iscan), |(s, is)| {
                (s.as_ptr(), is.as_ptr())
            });
            match (tx_size as i32, hbd) {
                (2, true) => aom_hadamard_16x16.expect("non-null")(sd, bw as isize, co),
                (2, false) => aom_hadamard_lp_16x16.expect("non-null")(sd, bw as isize, lc),
                (1, true) => aom_hadamard_8x8.expect("non-null")(sd, bw as isize, co),
                (1, false) if doff < 0 => {
                    aom_hadamard_lp_8x8.expect("non-null")(sd, bw as isize, lc)
                }
                (1, false) => {}
                (_, true) => aom_fdct4x4.expect("non-null")(sd, co, bw),
                (_, false) => aom_fdct4x4_lp_c(sd, lc, bw),
            }
            let (mut eob, mut dm) = (0u16, 0i64);
            if hbd {
                av1_quantize_fp.expect("non-null")(
                    co,
                    nq,
                    zb,
                    rfp,
                    qfp,
                    qs,
                    qc,
                    dqc,
                    dq,
                    &raw mut eob,
                    sc,
                    isc,
                );
                (
                    eob,
                    core_impl::yrd_coeff_rate(eob, *qc, || aom_satd_c(qc, nel)),
                    av1_highbd_block_error.expect("non-null")(
                        co,
                        dqc,
                        nel as isize,
                        &raw mut dm,
                        bd,
                    ),
                )
            } else {
                av1_quantize_lp.expect("non-null")(
                    lc,
                    nq,
                    rfp,
                    qfp,
                    lq,
                    ldq,
                    dq,
                    &raw mut eob,
                    sc,
                    isc,
                );
                (
                    eob,
                    core_impl::yrd_coeff_rate(eob, i32::from(*lq), || aom_satd_lp_c(lq, nel)),
                    av1_block_error_lp.expect("non-null")(lc, ldq, nel as isize),
                )
            }
        },
    );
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
    let py = &raw const (*x).plane[AOM_PLANE_Y as usize];
    let (sd0, sb, ss, rfp, qfp, dq) = (
        (*py).src_diff,
        (*py).src.buf,
        (*py).src.stride as isize,
        (*py).round_fp_QTX,
        (*py).quant_fp_QTX,
        (*py).dequant_QTX,
    );
    let (dims, tw) = core_impl::validate_idtx_dims(
        bsize,
        tx_size,
        (*x).e_mbd.mb_to_right_edge,
        (*x).e_mbd.mb_to_bottom_edge,
    );
    aom_subtract_block.expect("non-null")(
        dims.bh,
        dims.bw,
        sd0,
        dims.bw as isize,
        sb,
        ss,
        pred_buf,
        pred_stride as isize,
    );
    let sd = slice::from_raw_parts(sd0, (dims.bh * dims.bw) as usize);
    core_impl::block_yrd_idtx_safe(
        dims,
        tw,
        sd,
        &mut (*x).txfm_search_info.blk_skip,
        &mut *this_rdc,
        &mut *skippable,
        |lc, nel, sc, isc, qb, dqb| {
            let mut eob = 0u16;
            av1_quantize_lp.expect("non-null")(
                lc.as_ptr(),
                lc.len() as isize,
                rfp,
                qfp,
                qb.as_mut_ptr(),
                dqb.as_mut_ptr(),
                dq,
                &raw mut eob,
                sc.as_ptr(),
                isc.as_ptr(),
            );
            (
                eob,
                av1_block_error_lp.expect("non-null")(lc.as_ptr(), dqb.as_ptr(), nel as isize),
            )
        },
        |qb, nel| aom_satd_lp_c(qb.as_ptr(), nel),
    );
}

// SAFETY: caller guarantees `cpi`, `x`, `xd`, and `this_rdc` point to valid structures,
// `start_plane..=stop_plane` are valid chroma plane indices (`1..=2`), and
// `cpi->ppi->fn_ptr[plane_bsize].vf` is initialized with valid plane buffers.
pub unsafe extern "C-unwind" fn av1_model_rd_for_sb_uv(
    cpi: *mut AV1_COMP,
    pbs: BLOCK_SIZE,
    x: *mut MACROBLOCK,
    xd: *mut MACROBLOCKD,
    this_rdc: *mut RD_STATS,
    sp: i32,
    ep: i32,
) -> i64 {
    let vf = (*(*cpi).ppi).fn_ptr[pbs as usize].vf.expect("non-null");
    core_impl::model_rd_for_sb_uv_safe(
        pbs,
        (*x).color_sensitivity,
        (*x).rdmult,
        sp,
        ep,
        &mut *this_rdc,
        |pl| {
            let (p, pd, mut sse) = (
                &raw const (*x).plane[pl as usize],
                &raw const (*xd).plane[pl as usize],
                0u32,
            );
            let (dq, var) = (
                (*p).dequant_QTX,
                vf(
                    (*p).src.buf,
                    (*p).src.stride,
                    (*pd).dst.buf,
                    (*pd).dst.stride,
                    &raw mut sse,
                ),
            );
            (var, sse, dq.read() as u32, dq.add(1).read() as u32)
        },
    )
}

// SAFETY: caller guarantees `arg` points to a valid `estimate_block_intra_args` with valid
// `cpi`, `x`, and `rdc` pointers, and `plane`/`row`/`col`/`plane_bsize`/`tx_size` lie within
// the active macroblock plane buffers.
pub unsafe extern "C-unwind" fn av1_estimate_block_intra(
    plane: i32,
    _block: i32,
    row: i32,
    col: i32,
    pbs: BLOCK_SIZE,
    tx_size: TX_SIZE,
    arg: *mut core::ffi::c_void,
) {
    let a = arg as *mut estimate_block_intra_args;
    let (cpi, x) = ((*a).cpi, (*a).x);
    let (cm, xd) = (&raw mut (*cpi).common, &raw mut (*x).e_mbd);
    let (p, pd) = (
        &raw mut (*x).plane[plane as usize],
        &raw mut (*xd).plane[plane as usize],
    );
    let (sb, db, ss, ds) = (
        (*p).src.buf,
        (*pd).dst.buf,
        (*p).src.stride as i64,
        (*pd).dst.stride as i64,
    );
    av1_predict_intra_block_facade(cm, xd, plane, col, row, tx_size);
    let (btx, mut bsad) = (txsize_to_bsize[tx_size as usize], (*a).best_sad);
    core_impl::estimate_block_intra_safe(
        plane,
        tx_size,
        (*a).prune_mode_based_on_sad,
        (*a).prune_palette_sad,
        &mut bsad,
        &mut *(*a).rdc,
        || (*(*cpi).ppi).fn_ptr[pbs as usize].sdf.expect("non-null")(sb, ss as i32, db, ds as i32),
        |ctx, rdc| {
            ((*p).src.buf, (*pd).dst.buf) = (
                sb.offset((4 * (row as i64 * ss + col as i64)) as isize),
                db.offset((4 * (row as i64 * ds + col as i64)) as isize),
            );
            if plane == 0 {
                av1_block_yrd(x, rdc, &raw mut (*a).skippable, btx, ctx);
            } else {
                av1_model_rd_for_sb_uv(cpi, btx, x, xd, rdc, plane, plane);
            }
            ((*p).src.buf, (*pd).dst.buf) = (sb, db);
        },
    );
    (*a).best_sad = bsad;
}

// SAFETY: caller guarantees `cpi`, `x`, `orig_dst`, `tmp_buffers` (3 entries when
// `reuse_prediction != 0`), `this_mode_pred`, `best_rdc`, `best_pickmode`, and
// `best_sad_norm` point to valid initialized structures for the active block.
pub unsafe extern "C-unwind" fn av1_estimate_intra_mode(
    cpi: *mut AV1_COMP,
    x: *mut MACROBLOCK,
    bs: BLOCK_SIZE,
    et: i32,
    rci: u32,
    reuse: i32,
    orig: *mut buf_2d,
    tmps: *mut PRED_BUFFER,
    tmp_out: *mut *mut PRED_BUFFER,
    brdc: *mut RD_STATS,
    bpm: *mut BEST_PICKMODE,
    bsn: *mut u32,
) {
    let (cm, xd) = (&raw mut (*cpi).common, &raw mut (*x).e_mbd);
    let (mi, seq) = ((*xd).mi.read(), (*cm).seq_params);
    let (slid, tlid) = ((*cpi).svc.spatial_layer_id, (*cpi).svc.temporal_layer_id);
    let lkf = if slid > 0 && (*bpm).best_ref_frame as i32 != GOLDEN_FRAME as i32 && tlid > 0 {
        (*(*cpi).svc.layer_context.offset(tlid as isize)).is_key_frame
    } else {
        1
    };
    let ypb = get_plane_block_size(
        bs,
        (*xd).plane[0].subsampling_x,
        (*xd).plane[0].subsampling_y,
    );
    let icp = av1_get_intra_cost_penalty(
        (*cm).quant_params.base_qindex,
        (*cm).quant_params.y_dc_delta_q,
        (*seq).bit_depth,
    );
    let (seg_id, angle_idx) = (
        (*mi).segment_id(),
        (MAX_ANGLE_DELTA + i32::from((*mi).angle_delta[0])) as usize,
    );
    let costs = core_impl::intra_mode_costs(
        &(*cpi).rd.threshes[seg_id as usize][bs as usize],
        &(*x).thresh_freq_fact[bs as usize],
        &(*x).mode_costs,
        angle_idx,
    );
    let snap = core_impl::intra_search_snapshot(
        (*cpi).oxcf.tune_cfg.content,
        &(*cpi).sf,
        &(*cpi).rc,
        &*brdc,
        &*bpm,
        (*x).mode_costs.filter_intra_cost[bs as usize][0],
        costs,
        core_impl::IntraBlockState {
            svc_spatial_layer_id: slid,
            svc_temporal_layer_id: tlid,
            svc_layer_kf: lkf,
            use_svc: (*(*cpi).ppi).use_svc,
            intra_cost_penalty: icp,
            filter_intra_allowed: av1_filter_intra_allowed_bsize(cm, bs) != 0,
            y_max_blocks_wide: max_block_wide(xd, ypb, 0),
            y_max_blocks_high: max_block_high(xd, ypb, 0),
            rdmult: (*x).rdmult,
            source_variance: (*x).source_variance,
            source_sad_nonrd: (*x).content_state_sb.source_sad_nonrd,
            color_sensitivity: (*x).color_sensitivity,
            tx_mode_search_type: (*x).txfm_search_params.tx_mode_search_type,
            uv_subsampling_x: (*xd).plane[AOM_PLANE_U as usize].subsampling_x,
            uv_subsampling_y: (*xd).plane[AOM_PLANE_U as usize].subsampling_y,
            segment_id: seg_id,
            mv0: (*mi).mv[0].as_mv,
            bsize: bs,
            best_early_term: et,
            ref_cost_intra: rci,
        },
    );
    let Some((plan, m)) = core_impl::prepare_intra_search(&snap) else {
        return;
    };
    let mut args =
        core_impl::make_intra_args(cpi, x, prune_palette_testing_inter(cpi, m.source_variance));
    let bp = (*bpm).best_pred;
    if reuse != 0 && !bp.is_null() && (*bp).data == (*orig).buf {
        let np = tmps.offset(get_pred_buffer(tmps, 3) as isize);
        (*tmp_out, (*bpm).best_pred) = (np, np);
        aom_convolve_copy_c(
            (*bp).data,
            (*bp).stride as isize,
            (*np).data,
            (*np).stride as isize,
            block_size_wide[bs as usize] as i32,
            block_size_high[bs as usize] as i32,
        );
    }
    let (p_y, pd_y, sb_sz, ef) = (
        &raw mut (*x).plane[0],
        &raw mut (*xd).plane[0],
        (*seq).sb_size,
        (*seq).enable_intra_edge_filter as i32,
    );
    (*pd_y).dst = *orig;
    let (sb, db, ss, ds) = (
        (*p_y).src.buf,
        (*pd_y).dst.buf,
        (*p_y).src.stride,
        (*pd_y).dst.stride,
    );
    core_impl::estimate_intra_mode_loop_safe(
        &plan,
        &m,
        &mut *brdc,
        &mut *bpm,
        |mode, r, c, bw, bh| {
            let cd = db.offset((4 * (r as i64 * ds as i64 + c as i64)) as isize);
            ((*p_y).src.buf, (*pd_y).dst.buf) = (
                sb.offset((4 * (r as i64 * ss as i64 + c as i64)) as isize),
                cd,
            );
            av1_predict_intra_block(
                xd,
                sb_sz,
                ef,
                bw,
                bh,
                m.y_tx_size,
                mode,
                0,
                0,
                FILTER_INTRA_MODES as FILTER_INTRA_MODE,
                cd,
                ds,
                cd,
                ds,
                0,
                0,
                0,
            );
        },
        |mode, rdc| {
            ((*p_y).src.buf, (*pd_y).dst.buf, (*mi).mode, (*mi).tx_size) =
                (sb, db, mode, plan.intra_tx_size);
            (
                (*mi).ref_frame[0],
                (*mi).ref_frame[1],
                args.mode,
                args.skippable,
                args.rdc,
            ) = (
                INTRA_FRAME as MV_REFERENCE_FRAME,
                NONE_FRAME as MV_REFERENCE_FRAME,
                mode,
                1,
                &raw mut *rdc,
            );
            av1_block_yrd(x, args.rdc, &raw mut args.skippable, bs, plan.intra_tx_size);
            for (pl, cs) in [(AOM_PLANE_U, m.cs_u), (AOM_PLANE_V, m.cs_v)] {
                if cs != 0 {
                    av1_foreach_transformed_block_in_plane(
                        xd,
                        m.uv_bsize,
                        pl,
                        Some(av1_estimate_block_intra),
                        (&raw mut args).cast(),
                    );
                }
            }
        },
        |mode| {
            ((*mi).uv_mode, (*mi).mv[0].as_int, (*mi).mv[1].as_int) = (
                mode as UV_PREDICTION_MODE,
                INVALID_MV as u32,
                INVALID_MV as u32,
            )
        },
    );
    ((*mi).tx_size, *bsn) = (
        (*bpm).best_tx_size,
        core_impl::normalize_best_sad(args.best_sad, bs),
    );
}

// SAFETY: caller guarantees `cpi`, `x`, `frame_mv`, `yv12_mb`, and `use_scaled_ref_frame`
// point to valid structures and arrays indexed by `ref_frame` / prediction mode.
#[inline]
pub(crate) unsafe extern "C-unwind" fn find_predictors(
    cpi: *mut AV1_COMP,
    x: *mut MACROBLOCK,
    rf: MV_REFERENCE_FRAME,
    fmv: *mut [int_mv; 8],
    ymb: *mut [buf_2d; 3],
    bs: BLOCK_SIZE,
    fsltv: i32,
    spmv: i32,
    usrf: *mut bool,
) {
    let (cm, xd, rfi) = (&raw mut (*cpi).common, &raw mut (*x).e_mbd, rf as usize);
    let (mbmi, ext, r0, sr) = (
        (*xd).mi.read(),
        &raw mut (*x).mbmi_ext,
        get_ref_frame_yv12_buf(cm, rf),
        av1_get_scaled_ref_frame(cpi, rf as i32),
    );
    (
        (*x).pred_mv_sad[rfi],
        (*x).pred_mv0_sad[rfi],
        (*x).pred_mv1_sad[rfi],
        (*fmv.add(NEWMV as usize))[rfi].as_int,
        (*mbmi).num_proj_ref,
    ) = (i32::MAX, i32::MAX, i32::MAX, INVALID_MV as u32, 1);
    let (scaled, use_sr) = core_impl::classify_scaled_ref(
        (*r0).c2rust_unnamed_1.c2rust_unnamed.y_crop_width,
        (*r0).c2rust_unnamed_2.c2rust_unnamed.y_crop_height,
        (*cm).width,
        (*cm).height,
        !sr.is_null(),
    );
    let yv12 = if use_sr { sr } else { r0 };
    core_impl::assert_yv12_non_null(!yv12.is_null());
    if !yv12.is_null() {
        let sf = if !sr.is_null() {
            ptr::null_mut()
        } else {
            get_ref_scale_factors(cm, rf) as *mut scale_factors
        };
        av1_setup_pred_block(
            xd,
            (&raw mut (*ymb.add(rfi))).cast(),
            yv12,
            sf,
            sf,
            av1_num_planes(cm),
        );
        av1_find_mv_refs(
            cm,
            xd,
            mbmi,
            rf,
            (&raw mut (*ext).ref_mv_count).cast(),
            (&raw mut (*xd).ref_mv_stack).cast(),
            (&raw mut (*xd).weight).cast(),
            ptr::null_mut(),
            (&raw mut (*ext).global_mvs).cast(),
            (&raw mut (*ext).mode_context).cast(),
        );
        av1_copy_usable_ref_mv_stack_and_weight(xd, ext, rf);
        av1_find_best_ref_mvs_from_stack(
            (*cm).features.allow_high_precision_mv as i32,
            ext,
            rf,
            &raw mut (*fmv.add(NEARESTMV as usize))[rfi],
            &raw mut (*fmv.add(NEARMV as usize))[rfi],
            0,
        );
        (*fmv.add(GLOBALMV as usize))[rfi] = (*ext).global_mvs[rfi];
        if core_impl::should_run_mv_pred(
            is_one_pass_rt_lag_params(cpi) != 0,
            scaled,
            bs,
            spmv,
            fsltv,
            rf,
        ) {
            av1_mv_pred(
                cpi,
                x,
                (*ymb.add(rfi))[0].buf,
                (*yv12).c2rust_unnamed_3.c2rust_unnamed.y_stride,
                rf as i32,
                bs,
            );
        }
    }
    if (*cm).features.switchable_motion_mode {
        av1_count_overlappable_neighbors(cm, xd);
    }
    *usrf = use_sr;
}

// SAFETY: caller guarantees `cpi` and `xd` point to valid structures and `xd->mi[0]`
// points to an initialized `MB_MODE_INFO`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn get_model_rd_flag(
    cpi: *const AV1_COMP,
    xd: *const MACROBLOCKD,
    bs: BLOCK_SIZE,
) -> i32 {
    core_impl::model_rd_flag(
        (*cpi).oxcf.rc_cfg.mode,
        bs,
        (**(*xd).mi).segment_id(),
        (*cpi).common.quant_params.base_qindex,
        (*cpi).oxcf.use_highbitdepth,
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
