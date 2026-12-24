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

use crate::aom_dsp::aom_convolve::aom_convolve_copy_c;
use crate::aom_dsp::aom_dsp_rtcd::{
    aom_hadamard_16x16, aom_hadamard_8x8, aom_hadamard_lp_16x16, aom_hadamard_lp_8x8,
    aom_hadamard_lp_8x8_dual, aom_highbd_subtract_block, aom_subtract_block,
};
use crate::aom_dsp::avg::{aom_satd_c, aom_satd_lp_c};
use crate::aom_dsp::fwd_txfm::{aom_fdct4x4_c, aom_fdct4x4_lp_c};
use crate::av1::common::av1_rtcd::{
    av1_block_error_lp, av1_highbd_block_error, av1_quantize_fp, av1_quantize_lp,
};
use crate::av1::common::common_data::av1_ss_size_lookup;
use crate::av1::common::reconintra::{av1_predict_intra_block, av1_predict_intra_block_facade};
use crate::av1::common::scan::av1_scan_orders;
use crate::av1::encoder::encodemb::av1_foreach_transformed_block_in_plane;
use crate::av1::encoder::rd::{av1_get_intra_cost_penalty, av1_model_rd_from_var_lapndz};
use crate::av1::encoder::types::*;
use crate::types::*;
use libc::abs;

static mi_size_wide: [u8; 22] = [
    1, 1, 2, 2, 2, 4, 4, 4, 8, 8, 8, 16, 16, 16, 32, 32, 1, 4, 2, 8, 4, 16,
];
static mi_size_high: [u8; 22] = [
    1, 2, 1, 2, 4, 2, 4, 8, 4, 8, 16, 8, 16, 32, 16, 32, 4, 1, 8, 2, 16, 4,
];
static block_size_wide: [u8; 22] = [
    4, 4, 8, 8, 8, 16, 16, 16, 32, 32, 32, 64, 64, 64, 128, 128, 4, 16, 8, 32, 16, 64,
];
static block_size_high: [u8; 22] = [
    4, 8, 4, 8, 16, 8, 16, 32, 16, 32, 64, 32, 64, 128, 64, 128, 16, 4, 32, 8, 64, 16,
];
static num_pels_log2_lookup: [u8; 22] = [
    4, 5, 5, 6, 7, 7, 8, 9, 9, 10, 11, 11, 12, 13, 13, 14, 6, 6, 8, 8, 10, 10,
];
static max_txsize_lookup: [TX_SIZE; 22] = [
    TX_4X4 as i32 as TX_SIZE,
    TX_4X4 as i32 as TX_SIZE,
    TX_4X4 as i32 as TX_SIZE,
    TX_8X8 as i32 as TX_SIZE,
    TX_8X8 as i32 as TX_SIZE,
    TX_8X8 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
    TX_32X32 as i32 as TX_SIZE,
    TX_32X32 as i32 as TX_SIZE,
    TX_32X32 as i32 as TX_SIZE,
    TX_64X64 as i32 as TX_SIZE,
    TX_64X64 as i32 as TX_SIZE,
    TX_64X64 as i32 as TX_SIZE,
    TX_64X64 as i32 as TX_SIZE,
    TX_4X4 as i32 as TX_SIZE,
    TX_4X4 as i32 as TX_SIZE,
    TX_8X8 as i32 as TX_SIZE,
    TX_8X8 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
];
static txsize_to_bsize: [BLOCK_SIZE; 19] = [
    BLOCK_4X4,
    BLOCK_8X8,
    BLOCK_16X16,
    BLOCK_32X32,
    BLOCK_64X64,
    BLOCK_4X8,
    BLOCK_8X4,
    BLOCK_8X16,
    BLOCK_16X8,
    BLOCK_16X32,
    BLOCK_32X16,
    BLOCK_32X64,
    BLOCK_64X32,
    BLOCK_4X16,
    BLOCK_16X4,
    BLOCK_8X32,
    BLOCK_32X8,
    BLOCK_16X64,
    BLOCK_64X16,
];
static tx_mode_to_biggest_tx_size: [TX_SIZE; 3] = [
    TX_4X4 as i32 as TX_SIZE,
    TX_64X64 as i32 as TX_SIZE,
    TX_64X64 as i32 as TX_SIZE,
];
#[inline]
unsafe extern "C-unwind" fn get_msb(n: u32) -> i32 {
    if cfg!(debug_assertions) as i32 != 0 && !(n != 0 as u32) {
        crate::platform::ferrisma_assert_fail(
            b"n != 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_ports/bitops.h\0" as *const u8 as *const core::ffi::c_char,
            43 as u32,
            (::core::mem::transmute::<[u8; 8], [core::ffi::c_char; 8]>(*b"get_msb\0")).as_ptr(),
        );
    } else {
    };
    return 31 ^ n.leading_zeros() as i32;
}
#[inline]
unsafe extern "C-unwind" fn is_cur_buf_hbd(xd: *const MACROBLOCKD) -> i32 {
    return if (*(*xd).cur_buf).flags & YV12_FLAG_HIGHBITDEPTH != 0 {
        1
    } else {
        0
    };
}
#[inline]
unsafe extern "C-unwind" fn get_plane_block_size(
    bsize: BLOCK_SIZE,
    subsampling_x: i32,
    subsampling_y: i32,
) -> BLOCK_SIZE {
    if cfg!(debug_assertions) as i32 != 0 && !((bsize as i32) < BLOCK_SIZES_ALL as i32) {
        crate::platform::ferrisma_assert_fail(
            b"bsize < BLOCK_SIZES_ALL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
            1194 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"get_plane_block_size\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(subsampling_x >= 0 && subsampling_x < 2) {
        crate::platform::ferrisma_assert_fail(
            b"subsampling_x >= 0 && subsampling_x < 2\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
            1195 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"get_plane_block_size\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(subsampling_y >= 0 && subsampling_y < 2) {
        crate::platform::ferrisma_assert_fail(
            b"subsampling_y >= 0 && subsampling_y < 2\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
            1196 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"get_plane_block_size\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    return av1_ss_size_lookup[bsize as usize][subsampling_x as usize][subsampling_y as usize];
}
#[inline]
unsafe extern "C-unwind" fn max_block_wide(
    xd: *const MACROBLOCKD,
    bsize: BLOCK_SIZE,
    plane: i32,
) -> i32 {
    if cfg!(debug_assertions) as i32 != 0 && !((bsize as i32) < BLOCK_SIZES_ALL as i32) {
        crate::platform::ferrisma_assert_fail(
            b"bsize < BLOCK_SIZES_ALL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/av1_common_int.h\0" as *const u8 as *const core::ffi::c_char,
            1569 as u32,
            (::core::mem::transmute::<[u8; 15], [core::ffi::c_char; 15]>(*b"max_block_wide\0"))
                .as_ptr(),
        );
    } else {
    };
    let mut max_blocks_wide: i32 = block_size_wide[bsize as usize] as i32;
    if (*xd).mb_to_right_edge < 0 {
        let pd: *const macroblockd_plane =
            &*((*xd).plane).as_ptr().offset(plane as isize) as *const macroblockd_plane;
        max_blocks_wide += (*xd).mb_to_right_edge >> 3 + (*pd).subsampling_x;
    }
    return max_blocks_wide >> MI_SIZE_LOG2;
}
#[inline]
unsafe extern "C-unwind" fn max_block_high(
    xd: *const MACROBLOCKD,
    bsize: BLOCK_SIZE,
    plane: i32,
) -> i32 {
    let mut max_blocks_high: i32 = block_size_high[bsize as usize] as i32;
    if (*xd).mb_to_bottom_edge < 0 {
        let pd: *const macroblockd_plane =
            &*((*xd).plane).as_ptr().offset(plane as isize) as *const macroblockd_plane;
        max_blocks_high += (*xd).mb_to_bottom_edge >> 3 + (*pd).subsampling_y;
    }
    return max_blocks_high >> MI_SIZE_LOG2;
}
#[inline]
extern "C-unwind" fn av1_is_directional_mode(mode: PREDICTION_MODE) -> i32 {
    return (mode as i32 >= V_PRED as i32 && mode as i32 <= D67_PRED as i32) as i32;
}
#[inline]
extern "C-unwind" fn av1_use_angle_delta(bsize: BLOCK_SIZE) -> i32 {
    return (bsize as i32 >= BLOCK_8X8 as i32) as i32;
}
#[inline]
unsafe extern "C-unwind" fn av1_filter_intra_allowed_bsize(
    cm: *const AV1_COMMON,
    bs: BLOCK_SIZE,
) -> i32 {
    if (*(*cm).seq_params).enable_filter_intra == 0 || bs as i32 == BLOCK_INVALID as i32 {
        return 0;
    }
    return (block_size_wide[bs as usize] as i32 <= 32 && block_size_high[bs as usize] as i32 <= 32)
        as i32;
}
#[inline]
extern "C-unwind" fn cyclic_refresh_segment_id_boosted(segment_id: i32) -> i32 {
    return (segment_id == CR_SEGMENT_ID_BOOST1 || segment_id == CR_SEGMENT_ID_BOOST2) as i32;
}
#[inline]
unsafe extern "C-unwind" fn mode_offset(mode: PREDICTION_MODE) -> i32 {
    if mode as i32 >= NEARESTMV as i32 {
        return mode as i32 - NEARESTMV as i32;
    } else {
        match mode as i32 {
            0 => return 0,
            1 => return 1,
            2 => return 2,
            9 => return 3,
            _ => {
                if cfg!(debug_assertions) as i32 != 0 && 0 == 0 {
                    crate::platform::ferrisma_assert_fail(
                        b"0\0" as *const u8 as *const core::ffi::c_char,
                        b"upstream/aom/av1/encoder/rd.h\0" as *const u8 as *const core::ffi::c_char,
                        87 as u32,
                        (::core::mem::transmute::<[u8; 12], [core::ffi::c_char; 12]>(
                            *b"mode_offset\0",
                        ))
                        .as_ptr(),
                    );
                } else {
                };
                return -1;
            }
        }
    };
}
#[inline]
unsafe extern "C-unwind" fn av1_invalid_rd_stats(rd_stats: *mut RD_STATS) {
    (*rd_stats).rate = i32::MAX;
    (*rd_stats).dist = i64::MAX as i64;
    (*rd_stats).rdcost = i64::MAX as i64;
    (*rd_stats).sse = i64::MAX as i64;
    (*rd_stats).skip_txfm = 0 as u8;
    (*rd_stats).zero_rate = 0;
}
#[inline]
extern "C-unwind" fn rd_less_than_thresh(best_rd: i64, thresh: i64, thresh_fact: i32) -> i32 {
    return (best_rd < thresh * thresh_fact as i64 >> 5 || thresh == i32::MAX as i64) as i32;
}
static b_width_log2_lookup: [u8; 16] = [0, 0, 1, 1, 1, 2, 2, 2, 3, 3, 3, 4, 4, 4, 5, 5];
static b_height_log2_lookup: [u8; 16] = [0, 1, 0, 1, 2, 1, 2, 3, 2, 3, 4, 3, 4, 5, 4, 5];
static intra_mode_list: [PREDICTION_MODE; 4] = [
    DC_PRED as i32 as PREDICTION_MODE,
    V_PRED as i32 as PREDICTION_MODE,
    H_PRED as i32 as PREDICTION_MODE,
    SMOOTH_PRED as i32 as PREDICTION_MODE,
];
static mode_idx: [[THR_MODES; 4]; 8] = [
    [
        THR_DC as i32 as THR_MODES,
        THR_V_PRED as i32 as THR_MODES,
        THR_H_PRED as i32 as THR_MODES,
        THR_SMOOTH as i32 as THR_MODES,
    ],
    [
        THR_NEARESTMV as i32 as THR_MODES,
        THR_NEARMV as i32 as THR_MODES,
        THR_GLOBALMV as i32 as THR_MODES,
        THR_NEWMV as i32 as THR_MODES,
    ],
    [
        THR_NEARESTL2 as i32 as THR_MODES,
        THR_NEARL2 as i32 as THR_MODES,
        THR_GLOBALL2 as i32 as THR_MODES,
        THR_NEWL2 as i32 as THR_MODES,
    ],
    [
        THR_NEARESTL3 as i32 as THR_MODES,
        THR_NEARL3 as i32 as THR_MODES,
        THR_GLOBALL3 as i32 as THR_MODES,
        THR_NEWL3 as i32 as THR_MODES,
    ],
    [
        THR_NEARESTG as i32 as THR_MODES,
        THR_NEARG as i32 as THR_MODES,
        THR_GLOBALG as i32 as THR_MODES,
        THR_NEWG as i32 as THR_MODES,
    ],
    [
        THR_NEARESTB as i32 as THR_MODES,
        THR_NEARB as i32 as THR_MODES,
        THR_GLOBALB as i32 as THR_MODES,
        THR_NEWB as i32 as THR_MODES,
    ],
    [
        THR_NEARESTA2 as i32 as THR_MODES,
        THR_NEARA2 as i32 as THR_MODES,
        THR_GLOBALA2 as i32 as THR_MODES,
        THR_NEWA2 as i32 as THR_MODES,
    ],
    [
        THR_NEARESTA as i32 as THR_MODES,
        THR_NEARA as i32 as THR_MODES,
        THR_GLOBALA as i32 as THR_MODES,
        THR_NEWA as i32 as THR_MODES,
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
static mut av1_fast_idtx_scan_order_4x4: SCAN_ORDER = {
    let init = SCAN_ORDER {
        scan: core::ptr::addr_of!(av1_fast_idtx_scan_4x4.0).cast::<i16>(),
        iscan: core::ptr::addr_of!(av1_fast_idtx_iscan_4x4.0).cast::<i16>(),
    };
    init
};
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
static mut av1_fast_idtx_scan_order_8x8: SCAN_ORDER = {
    let init = SCAN_ORDER {
        scan: core::ptr::addr_of!(av1_fast_idtx_scan_8x8.0).cast::<i16>(),
        iscan: core::ptr::addr_of!(av1_fast_idtx_iscan_8x8.0).cast::<i16>(),
    };
    init
};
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
#[inline]
unsafe extern "C-unwind" fn init_estimate_block_intra_args(
    args: *mut estimate_block_intra_args,
    cpi: *mut AV1_COMP,
    x: *mut MACROBLOCK,
) {
    (*args).cpi = cpi;
    (*args).x = x;
    (*args).mode = DC_PRED as i32 as PREDICTION_MODE;
    (*args).skippable = 1;
    (*args).rdc = 0 as *mut RD_STATS;
    (*args).best_sad = u32::MAX;
    (*args).prune_mode_based_on_sad = 0 != 0;
    (*args).prune_palette_sad = 0 != 0;
}
#[inline]
unsafe extern "C-unwind" fn get_pred_buffer(p: *mut PRED_BUFFER, len: i32) -> i32 {
    let mut buf_idx: i32 = 0;
    while buf_idx < len {
        if (*p.offset(buf_idx as isize)).in_use == 0 {
            (*p.offset(buf_idx as isize)).in_use = 1;
            return buf_idx;
        }
        buf_idx += 1;
    }
    return -1;
}
#[inline]
unsafe extern "C-unwind" fn prune_palette_testing_inter(
    cpi: *mut AV1_COMP,
    source_variance: u32,
) -> bool {
    return (*cpi).oxcf.tune_cfg.content as u32 == AOM_CONTENT_SCREEN as i32 as u32
        && (*cpi).oxcf.speed >= 11
        && (*cpi).rc.high_source_sad != 0
        && ((*cpi).sf.rt_sf.prune_palette_search_nonrd > 2
            || (*cpi).sf.rt_sf.rc_compute_spatial_var_sc_kf != 0
                && (*cpi).rc.frame_spatial_variance < 1200 as u64
                && (*cpi).rc.perc_spatial_flat_blocks < 5
                && (*cpi).rc.percent_blocks_with_motion > 98
                && source_variance < 4000 as u32);
}
static mut av1_fast_idtx_scan_order_16x16: SCAN_ORDER = {
    let init = SCAN_ORDER {
        scan: core::ptr::addr_of!(av1_fast_idtx_scan_16x16.0).cast::<i16>(),
        iscan: core::ptr::addr_of!(av1_fast_idtx_iscan_16x16.0).cast::<i16>(),
    };
    init
};
#[inline(always)]
unsafe extern "C-unwind" fn update_yrd_loop_vars(
    x: *mut MACROBLOCK,
    skippable: *mut i32,
    step: i32,
    ncoeffs: i32,
    low_coeff: *mut i16,
    low_qcoeff: *mut i16,
    low_dqcoeff: *mut i16,
    this_rdc: *mut RD_STATS,
    eob_cost: *mut i32,
    tx_blk_id: i32,
) {
    let is_txfm_skip: i32 = (ncoeffs == 0) as i32;
    *skippable &= is_txfm_skip;
    (*x).txfm_search_info.blk_skip[tx_blk_id as usize] = is_txfm_skip as u8;
    *eob_cost += get_msb((ncoeffs + 1) as u32);
    if ncoeffs == 1 {
        (*this_rdc).rate += abs(*low_qcoeff.offset(0) as i32);
    } else if ncoeffs > 1 {
        (*this_rdc).rate += aom_satd_lp_c(low_qcoeff, step << 4);
    }
    (*this_rdc).dist += av1_block_error_lp.expect("non-null function pointer")(
        low_coeff,
        low_dqcoeff,
        (step << 4) as isize,
    ) >> 2;
}
#[inline]
unsafe extern "C-unwind" fn aom_process_hadamard_lp_8x16(
    x: *mut MACROBLOCK,
    max_blocks_high: i32,
    max_blocks_wide: i32,
    num_4x4_w: i32,
    step: i32,
    block_step: i32,
) {
    let p: *mut macroblock_plane =
        &raw mut *((*x).plane).as_mut_ptr().offset(AOM_PLANE_Y as isize) as *mut macroblock_plane;
    let bw: i32 = 4 * num_4x4_w;
    let num_4x4: i32 = if num_4x4_w < max_blocks_wide {
        num_4x4_w
    } else {
        max_blocks_wide
    };
    let mut block: i32 = 0;
    let mut r: i32 = 0;
    while r < max_blocks_high {
        let mut c: i32 = 0;
        while c < num_4x4 {
            let src_diff: *const i16 =
                &raw mut *((*p).src_diff).offset((r * bw + c << 2) as isize) as *mut i16;
            let low_coeff: *mut i16 = ((*p).coeff as *mut i16).offset((block << 4) as isize);
            aom_hadamard_lp_8x8_dual.expect("non-null function pointer")(
                src_diff,
                bw as isize,
                low_coeff,
            );
            block += 2 * step;
            c += 2 * block_step;
        }
        r += block_step;
    }
}
#[inline(always)]
unsafe extern "C-unwind" fn update_yrd_loop_vars_hbd(
    x: *mut MACROBLOCK,
    skippable: *mut i32,
    step: i32,
    ncoeffs: i32,
    coeff: *mut tran_low_t,
    qcoeff: *mut tran_low_t,
    dqcoeff: *mut tran_low_t,
    this_rdc: *mut RD_STATS,
    eob_cost: *mut i32,
    tx_blk_id: i32,
) {
    let xd: *const MACROBLOCKD = &raw mut (*x).e_mbd;
    let is_txfm_skip: i32 = (ncoeffs == 0) as i32;
    *skippable &= is_txfm_skip;
    (*x).txfm_search_info.blk_skip[tx_blk_id as usize] = is_txfm_skip as u8;
    *eob_cost += get_msb((ncoeffs + 1) as u32);
    let mut dummy: i64 = 0;
    if ncoeffs == 1 {
        (*this_rdc).rate += abs(*qcoeff.offset(0));
    } else if ncoeffs > 1 {
        (*this_rdc).rate += aom_satd_c(qcoeff, step << 4);
    }
    (*this_rdc).dist += av1_highbd_block_error.expect("non-null function pointer")(
        coeff,
        dqcoeff,
        (step << 4) as isize,
        &raw mut dummy,
        (*xd).bd,
    ) >> 2;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_block_yrd")]
pub unsafe extern "C-unwind" fn av1_block_yrd(
    x: *mut MACROBLOCK,
    this_rdc: *mut RD_STATS,
    skippable: *mut i32,
    bsize: BLOCK_SIZE,
    tx_size: TX_SIZE,
) {
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let pd: *const macroblockd_plane =
        &raw mut *((*xd).plane).as_mut_ptr().offset(AOM_PLANE_Y as isize) as *mut macroblockd_plane;
    let p: *mut macroblock_plane =
        &raw mut *((*x).plane).as_mut_ptr().offset(AOM_PLANE_Y as isize) as *mut macroblock_plane;
    if cfg!(debug_assertions) as i32 != 0 && !((bsize as i32) < BLOCK_SIZES_ALL as i32) {
        crate::platform::ferrisma_assert_fail(
            b"bsize < BLOCK_SIZES_ALL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/nonrd_opt.c\0" as *const u8 as *const core::ffi::c_char,
            131 as u32,
            (::core::mem::transmute::<[u8; 14], [core::ffi::c_char; 14]>(*b"av1_block_yrd\0"))
                .as_ptr(),
        );
    } else {
    };
    let num_4x4_w: i32 = mi_size_wide[bsize as usize] as i32;
    let num_4x4_h: i32 = mi_size_high[bsize as usize] as i32;
    let step: i32 = 1 << ((tx_size as i32) << 1);
    let block_step: i32 = 1 << tx_size as i32;
    let row_step: i32 = step * num_4x4_w >> tx_size as i32;
    let mut block: i32 = 0;
    let max_blocks_wide: i32 = num_4x4_w
        + (if (*xd).mb_to_right_edge >= 0 {
            0
        } else {
            (*xd).mb_to_right_edge >> 5
        });
    let max_blocks_high: i32 = num_4x4_h
        + (if (*xd).mb_to_bottom_edge >= 0 {
            0
        } else {
            (*xd).mb_to_bottom_edge >> 5
        });
    let mut eob_cost: i32 = 0;
    let bw: i32 = 4 * num_4x4_w;
    let bh: i32 = 4 * num_4x4_h;
    let use_hbd: i32 = is_cur_buf_hbd(xd) as i32;
    let num_blk_skip_w: i32 = num_4x4_w;
    if use_hbd != 0 {
        aom_highbd_subtract_block.expect("non-null function pointer")(
            bh,
            bw,
            (*p).src_diff,
            bw as isize,
            (*p).src.buf,
            (*p).src.stride as isize,
            (*pd).dst.buf,
            (*pd).dst.stride as isize,
        );
    } else {
        aom_subtract_block.expect("non-null function pointer")(
            bh,
            bw,
            (*p).src_diff,
            bw as isize,
            (*p).src.buf,
            (*p).src.stride as isize,
            (*pd).dst.buf,
            (*pd).dst.stride as isize,
        );
    }
    let mut temp_skippable: i32 = 1;
    (*this_rdc).dist = 0 as i64;
    (*this_rdc).rate = 0;
    let mut is_tx_8x8_dual_applicable: i32 = (tx_size as i32 == TX_8X8 as i32
        && block_size_wide[bsize as usize] as i32 >= 16
        && block_size_high[bsize as usize] as i32 >= 8)
        as i32;
    if use_hbd != 0 {
        is_tx_8x8_dual_applicable = 0;
    }
    if is_tx_8x8_dual_applicable != 0 {
        aom_process_hadamard_lp_8x16(
            x,
            max_blocks_high,
            max_blocks_wide,
            num_4x4_w,
            step,
            block_step,
        );
    }
    let scan_order: *const SCAN_ORDER = &*(*(&raw const av1_scan_orders)
        .cast::<[SCAN_ORDER; 16]>()
        .offset(tx_size as isize))
    .as_ptr()
    .offset(DCT_DCT as i32 as isize) as *const SCAN_ORDER;
    let mut dqcoeff_buf: crate::platform::Aligned64<[tran_low_t; 256]> =
        crate::platform::Aligned64([0; 256]);
    let mut qcoeff_buf: crate::platform::Aligned64<[tran_low_t; 256]> =
        crate::platform::Aligned64([0; 256]);
    let mut coeff_buf: crate::platform::Aligned64<[tran_low_t; 256]> =
        crate::platform::Aligned64([0; 256]);
    let mut eob: [u16; 1] = [0; 1];
    let mut low_coeff: *mut i16 = coeff_buf.0.as_mut_ptr() as *mut i16;
    let low_qcoeff: *mut i16 = qcoeff_buf.0.as_mut_ptr() as *mut i16;
    let low_dqcoeff: *mut i16 = dqcoeff_buf.0.as_mut_ptr() as *mut i16;
    let diff_stride: i32 = bw;
    let coeff: *mut tran_low_t = coeff_buf.0.as_mut_ptr();
    let qcoeff: *mut tran_low_t = qcoeff_buf.0.as_mut_ptr();
    let dqcoeff: *mut tran_low_t = dqcoeff_buf.0.as_mut_ptr();
    let mut r: i32 = 0;
    while r < max_blocks_high {
        let mut c: i32 = 0;
        let mut s: i32 = 0;
        while c < max_blocks_wide {
            let src_diff: *const i16 =
                &raw mut *((*p).src_diff).offset((r * diff_stride + c << 2) as isize) as *mut i16;
            match tx_size as i32 {
                2 => {
                    if use_hbd != 0 {
                        aom_hadamard_16x16.expect("non-null function pointer")(
                            src_diff,
                            diff_stride as isize,
                            coeff,
                        );
                        av1_quantize_fp.expect("non-null function pointer")(
                            coeff,
                            (16 * 16) as isize,
                            (*p).zbin_QTX,
                            (*p).round_fp_QTX,
                            (*p).quant_fp_QTX,
                            (*p).quant_shift_QTX,
                            qcoeff,
                            dqcoeff,
                            (*p).dequant_QTX,
                            eob.as_mut_ptr(),
                            core::ptr::addr_of!(default_scan_fp_16x16_transpose.0).cast::<i16>(),
                            core::ptr::addr_of!(av1_default_iscan_fp_16x16_transpose.0)
                                .cast::<i16>(),
                        );
                    } else {
                        aom_hadamard_lp_16x16.expect("non-null function pointer")(
                            src_diff,
                            diff_stride as isize,
                            low_coeff,
                        );
                        av1_quantize_lp.expect("non-null function pointer")(
                            low_coeff,
                            (16 * 16) as isize,
                            (*p).round_fp_QTX,
                            (*p).quant_fp_QTX,
                            low_qcoeff,
                            low_dqcoeff,
                            (*p).dequant_QTX,
                            eob.as_mut_ptr(),
                            core::ptr::addr_of!(default_scan_lp_16x16_transpose.0).cast::<i16>(),
                            core::ptr::addr_of!(av1_default_iscan_lp_16x16_transpose.0)
                                .cast::<i16>(),
                        );
                    }
                }
                1 => {
                    if use_hbd != 0 {
                        aom_hadamard_8x8.expect("non-null function pointer")(
                            src_diff,
                            diff_stride as isize,
                            coeff,
                        );
                        av1_quantize_fp.expect("non-null function pointer")(
                            coeff,
                            (8 * 8) as isize,
                            (*p).zbin_QTX,
                            (*p).round_fp_QTX,
                            (*p).quant_fp_QTX,
                            (*p).quant_shift_QTX,
                            qcoeff,
                            dqcoeff,
                            (*p).dequant_QTX,
                            eob.as_mut_ptr(),
                            core::ptr::addr_of!(default_scan_8x8_transpose.0).cast::<i16>(),
                            core::ptr::addr_of!(av1_default_iscan_8x8_transpose.0).cast::<i16>(),
                        );
                    } else {
                        if is_tx_8x8_dual_applicable != 0 {
                            let block_offset: i32 = block + s << 4;
                            low_coeff = ((*p).coeff as *mut i16).offset(block_offset as isize);
                        } else {
                            aom_hadamard_lp_8x8.expect("non-null function pointer")(
                                src_diff,
                                diff_stride as isize,
                                low_coeff,
                            );
                        }
                        av1_quantize_lp.expect("non-null function pointer")(
                            low_coeff,
                            (8 * 8) as isize,
                            (*p).round_fp_QTX,
                            (*p).quant_fp_QTX,
                            low_qcoeff,
                            low_dqcoeff,
                            (*p).dequant_QTX,
                            eob.as_mut_ptr(),
                            core::ptr::addr_of!(default_scan_8x8_transpose.0).cast::<i16>(),
                            core::ptr::addr_of!(av1_default_iscan_8x8_transpose.0).cast::<i16>(),
                        );
                    }
                }
                _ => {
                    if cfg!(debug_assertions) as i32 != 0 && !(tx_size as i32 == TX_4X4 as i32) {
                        crate::platform::ferrisma_assert_fail(
                            b"tx_size == TX_4X4\0" as *const u8 as *const core::ffi::c_char,
                            b"upstream/aom/av1/encoder/nonrd_opt.c\0" as *const u8
                                as *const core::ffi::c_char,
                            250 as u32,
                            (::core::mem::transmute::<[u8; 14], [core::ffi::c_char; 14]>(
                                *b"av1_block_yrd\0",
                            ))
                            .as_ptr(),
                        );
                    } else {
                    };
                    if use_hbd != 0 {
                        aom_fdct4x4_c(src_diff, coeff, diff_stride);
                        av1_quantize_fp.expect("non-null function pointer")(
                            coeff,
                            (4 * 4) as isize,
                            (*p).zbin_QTX,
                            (*p).round_fp_QTX,
                            (*p).quant_fp_QTX,
                            (*p).quant_shift_QTX,
                            qcoeff,
                            dqcoeff,
                            (*p).dequant_QTX,
                            eob.as_mut_ptr(),
                            (*scan_order).scan,
                            (*scan_order).iscan,
                        );
                    } else {
                        aom_fdct4x4_lp_c(src_diff, low_coeff, diff_stride);
                        av1_quantize_lp.expect("non-null function pointer")(
                            low_coeff,
                            (4 * 4) as isize,
                            (*p).round_fp_QTX,
                            (*p).quant_fp_QTX,
                            low_qcoeff,
                            low_dqcoeff,
                            (*p).dequant_QTX,
                            eob.as_mut_ptr(),
                            (*scan_order).scan,
                            (*scan_order).iscan,
                        );
                    }
                }
            }
            if cfg!(debug_assertions) as i32 != 0 && !(*eob.as_mut_ptr() as i32 <= 1024) {
                crate::platform::ferrisma_assert_fail(
                    b"*eob <= 1024\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/nonrd_opt.c\0" as *const u8
                        as *const core::ffi::c_char,
                    297 as u32,
                    (::core::mem::transmute::<[u8; 14], [core::ffi::c_char; 14]>(
                        *b"av1_block_yrd\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            if use_hbd != 0 {
                update_yrd_loop_vars_hbd(
                    x,
                    &raw mut temp_skippable,
                    step,
                    *eob.as_mut_ptr() as i32,
                    coeff,
                    qcoeff,
                    dqcoeff,
                    this_rdc,
                    &raw mut eob_cost,
                    r * num_blk_skip_w + c,
                );
            } else {
                update_yrd_loop_vars(
                    x,
                    &raw mut temp_skippable,
                    step,
                    *eob.as_mut_ptr() as i32,
                    low_coeff,
                    low_qcoeff,
                    low_dqcoeff,
                    this_rdc,
                    &raw mut eob_cost,
                    r * num_blk_skip_w + c,
                );
            }
            c += block_step;
            s += step;
        }
        block += row_step;
        r += block_step;
    }
    *skippable = temp_skippable;
    (*this_rdc).skip_txfm = *skippable as u8;
    if (*this_rdc).sse < i64::MAX as i64 {
        (*this_rdc).sse = (*this_rdc).sse << 6 >> 2;
        if temp_skippable != 0 {
            (*this_rdc).dist = 0 as i64;
            (*this_rdc).dist = (*this_rdc).sse;
            return;
        }
    }
    (*this_rdc).rate <<= 2 + AV1_PROB_COST_SHIFT;
    (*this_rdc).rate += eob_cost << AV1_PROB_COST_SHIFT;
}
#[inline]
unsafe extern "C-unwind" fn scale_square_buf_vals(
    dst: *mut i16,
    tx_width: i32,
    src: *const i16,
    src_stride: i32,
) {
    if tx_width == 4 {
        let mut idy: i32 = 0;
        while idy < tx_width {
            let mut idx: i32 = 0;
            while idx < tx_width {
                *dst.offset((idy * tx_width + idx) as isize) =
                    (*src.offset((idy * src_stride + idx) as isize) as i32 * 8) as i16;
                idx += 1;
            }
            idy += 1;
        }
    } else if tx_width == 8 {
        let mut idy_0: i32 = 0;
        while idy_0 < tx_width {
            let mut idx_0: i32 = 0;
            while idx_0 < tx_width {
                *dst.offset((idy_0 * tx_width + idx_0) as isize) =
                    (*src.offset((idy_0 * src_stride + idx_0) as isize) as i32 * 8) as i16;
                idx_0 += 1;
            }
            idy_0 += 1;
        }
    } else if tx_width == 16 {
        let mut idy_1: i32 = 0;
        while idy_1 < tx_width {
            let mut idx_1: i32 = 0;
            while idx_1 < tx_width {
                *dst.offset((idy_1 * tx_width + idx_1) as isize) =
                    (*src.offset((idy_1 * src_stride + idx_1) as isize) as i32 * 8) as i16;
                idx_1 += 1;
            }
            idy_1 += 1;
        }
    } else {
        if cfg!(debug_assertions) as i32 != 0 && 0 == 0 {
            crate::platform::ferrisma_assert_fail(
                b"0\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/nonrd_opt.c\0" as *const u8 as *const core::ffi::c_char,
                352 as u32,
                (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                    *b"scale_square_buf_vals\0",
                ))
                .as_ptr(),
            );
        } else {
        };
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_block_yrd_idtx")]
pub unsafe extern "C-unwind" fn av1_block_yrd_idtx(
    x: *mut MACROBLOCK,
    pred_buf: *const u8,
    pred_stride: i32,
    this_rdc: *mut RD_STATS,
    skippable: *mut i32,
    bsize: BLOCK_SIZE,
    tx_size: TX_SIZE,
) {
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let p: *mut macroblock_plane =
        &raw mut *((*x).plane).as_mut_ptr().offset(AOM_PLANE_Y as isize) as *mut macroblock_plane;
    if cfg!(debug_assertions) as i32 != 0 && !((bsize as i32) < BLOCK_SIZES_ALL as i32) {
        crate::platform::ferrisma_assert_fail(
            b"bsize < BLOCK_SIZES_ALL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/nonrd_opt.c\0" as *const u8 as *const core::ffi::c_char,
            385 as u32,
            (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(*b"av1_block_yrd_idtx\0"))
                .as_ptr(),
        );
    } else {
    };
    let num_4x4_w: i32 = mi_size_wide[bsize as usize] as i32;
    let num_4x4_h: i32 = mi_size_high[bsize as usize] as i32;
    let step: i32 = 1 << ((tx_size as i32) << 1);
    let block_step: i32 = 1 << tx_size as i32;
    let max_blocks_wide: i32 = num_4x4_w
        + (if (*xd).mb_to_right_edge >= 0 {
            0
        } else {
            (*xd).mb_to_right_edge >> 5
        });
    let max_blocks_high: i32 = num_4x4_h
        + (if (*xd).mb_to_bottom_edge >= 0 {
            0
        } else {
            (*xd).mb_to_bottom_edge >> 5
        });
    let mut eob_cost: i32 = 0;
    let bw: i32 = 4 * num_4x4_w;
    let bh: i32 = 4 * num_4x4_h;
    let num_blk_skip_w: i32 = num_4x4_w;
    let mut temp_skippable: i32 = 1;
    let mut tx_wd: i32 = 0;
    let mut scan_order: *const SCAN_ORDER = 0 as *const SCAN_ORDER;
    match tx_size as i32 {
        4 => {
            if cfg!(debug_assertions) as i32 != 0 && 0 == 0 {
                crate::platform::ferrisma_assert_fail(
                    b"0\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/nonrd_opt.c\0" as *const u8
                        as *const core::ffi::c_char,
                    406 as u32,
                    (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(
                        *b"av1_block_yrd_idtx\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
        }
        3 => {
            if cfg!(debug_assertions) as i32 != 0 && 0 == 0 {
                crate::platform::ferrisma_assert_fail(
                    b"0\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/nonrd_opt.c\0" as *const u8
                        as *const core::ffi::c_char,
                    409 as u32,
                    (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(
                        *b"av1_block_yrd_idtx\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
        }
        2 => {
            scan_order = &raw const av1_fast_idtx_scan_order_16x16;
            tx_wd = 16;
        }
        1 => {
            scan_order = &raw const av1_fast_idtx_scan_order_8x8;
            tx_wd = 8;
        }
        _ => {
            if cfg!(debug_assertions) as i32 != 0 && !(tx_size as i32 == TX_4X4 as i32) {
                crate::platform::ferrisma_assert_fail(
                    b"tx_size == TX_4X4\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/nonrd_opt.c\0" as *const u8
                        as *const core::ffi::c_char,
                    420 as u32,
                    (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(
                        *b"av1_block_yrd_idtx\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            scan_order = &raw const av1_fast_idtx_scan_order_4x4;
            tx_wd = 4;
        }
    }
    if cfg!(debug_assertions) as i32 != 0 && scan_order.is_null() {
        crate::platform::ferrisma_assert_fail(
            b"scan_order != NULL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/nonrd_opt.c\0" as *const u8 as *const core::ffi::c_char,
            425 as u32,
            (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(*b"av1_block_yrd_idtx\0"))
                .as_ptr(),
        );
    } else {
    };
    (*this_rdc).dist = 0 as i64;
    (*this_rdc).rate = 0;
    aom_subtract_block.expect("non-null function pointer")(
        bh,
        bw,
        (*p).src_diff,
        bw as isize,
        (*p).src.buf,
        (*p).src.stride as isize,
        pred_buf,
        pred_stride as isize,
    );
    let mut dqcoeff_buf: crate::platform::Aligned64<[tran_low_t; 256]> =
        crate::platform::Aligned64([0; 256]);
    let mut qcoeff_buf: crate::platform::Aligned64<[tran_low_t; 256]> =
        crate::platform::Aligned64([0; 256]);
    let mut coeff_buf: crate::platform::Aligned64<[tran_low_t; 256]> =
        crate::platform::Aligned64([0; 256]);
    let mut eob: [u16; 1] = [0; 1];
    let low_coeff: *mut i16 = coeff_buf.0.as_mut_ptr() as *mut i16;
    let low_qcoeff: *mut i16 = qcoeff_buf.0.as_mut_ptr() as *mut i16;
    let low_dqcoeff: *mut i16 = dqcoeff_buf.0.as_mut_ptr() as *mut i16;
    let diff_stride: i32 = bw;
    let mut r: i32 = 0;
    while r < max_blocks_high {
        let mut c: i32 = 0;
        while c < max_blocks_wide {
            let src_diff: *const i16 =
                &raw mut *((*p).src_diff).offset((r * diff_stride + c << 2) as isize) as *mut i16;
            scale_square_buf_vals(low_coeff, tx_wd, src_diff, diff_stride);
            av1_quantize_lp.expect("non-null function pointer")(
                low_coeff,
                (tx_wd * tx_wd) as isize,
                (*p).round_fp_QTX,
                (*p).quant_fp_QTX,
                low_qcoeff,
                low_dqcoeff,
                (*p).dequant_QTX,
                eob.as_mut_ptr(),
                (*scan_order).scan,
                (*scan_order).iscan,
            );
            if cfg!(debug_assertions) as i32 != 0 && !(*eob.as_mut_ptr() as i32 <= 1024) {
                crate::platform::ferrisma_assert_fail(
                    b"*eob <= 1024\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/nonrd_opt.c\0" as *const u8
                        as *const core::ffi::c_char,
                    442 as u32,
                    (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(
                        *b"av1_block_yrd_idtx\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            update_yrd_loop_vars(
                x,
                &raw mut temp_skippable,
                step,
                *eob.as_mut_ptr() as i32,
                low_coeff,
                low_qcoeff,
                low_dqcoeff,
                this_rdc,
                &raw mut eob_cost,
                r * num_blk_skip_w + c,
            );
            c += block_step;
        }
        r += block_step;
    }
    *skippable = temp_skippable;
    (*this_rdc).skip_txfm = *skippable as u8;
    if (*this_rdc).sse < i64::MAX as i64 {
        (*this_rdc).sse = (*this_rdc).sse << 6 >> 2;
        if temp_skippable != 0 {
            (*this_rdc).dist = 0 as i64;
            (*this_rdc).dist = (*this_rdc).sse;
            return;
        }
    }
    (*this_rdc).rate <<= 2 + AV1_PROB_COST_SHIFT;
    (*this_rdc).rate += eob_cost << AV1_PROB_COST_SHIFT;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_model_rd_for_sb_uv"
)]
pub unsafe extern "C-unwind" fn av1_model_rd_for_sb_uv(
    cpi: *mut AV1_COMP,
    plane_bsize: BLOCK_SIZE,
    x: *mut MACROBLOCK,
    xd: *mut MACROBLOCKD,
    this_rdc: *mut RD_STATS,
    start_plane: i32,
    stop_plane: i32,
) -> i64 {
    let mut sse: u32 = 0;
    let mut rate: i32 = 0;
    let mut dist: i64 = 0;
    let mut plane: i32 = 0;
    let mut tot_sse: i64 = 0 as i64;
    (*this_rdc).rate = 0;
    (*this_rdc).dist = 0 as i64;
    (*this_rdc).skip_txfm = 0 as u8;
    plane = start_plane;
    while plane <= stop_plane {
        let p: *mut macroblock_plane =
            &raw mut *((*x).plane).as_mut_ptr().offset(plane as isize) as *mut macroblock_plane;
        let pd: *mut macroblockd_plane =
            &raw mut *((*xd).plane).as_mut_ptr().offset(plane as isize) as *mut macroblockd_plane;
        let dc_quant: u32 = *((*p).dequant_QTX).offset(0) as u32;
        let ac_quant: u32 = *((*p).dequant_QTX).offset(1) as u32;
        let bs: BLOCK_SIZE = plane_bsize;
        let mut var: u32 = 0;
        if !((*x).color_sensitivity[(plane - 1) as usize] == 0) {
            var = ((*(*cpi).ppi).fn_ptr[bs as usize].vf).expect("non-null function pointer")(
                (*p).src.buf,
                (*p).src.stride,
                (*pd).dst.buf,
                (*pd).dst.stride,
                &raw mut sse,
            );
            if cfg!(debug_assertions) as i32 != 0 && !(sse >= var) {
                crate::platform::ferrisma_assert_fail(
                    b"sse >= var\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/nonrd_opt.c\0" as *const u8
                        as *const core::ffi::c_char,
                    490 as u32,
                    (::core::mem::transmute::<[u8; 23], [core::ffi::c_char; 23]>(
                        *b"av1_model_rd_for_sb_uv\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            tot_sse += sse as i64;
            av1_model_rd_from_var_lapndz(
                sse.wrapping_sub(var) as i64,
                num_pels_log2_lookup[bs as usize] as u32,
                dc_quant as u32 >> 3,
                &raw mut rate,
                &raw mut dist,
            );
            (*this_rdc).rate += rate >> 1;
            (*this_rdc).dist += dist << 3;
            av1_model_rd_from_var_lapndz(
                var as i64,
                num_pels_log2_lookup[bs as usize] as u32,
                ac_quant as u32 >> 3,
                &raw mut rate,
                &raw mut dist,
            );
            (*this_rdc).rate += rate;
            (*this_rdc).dist += dist << 4;
        }
        plane += 1;
    }
    if (*this_rdc).rate == 0 {
        (*this_rdc).skip_txfm = 1 as u8;
    }
    if ((*this_rdc).rate as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64 >> 9)
        + (*this_rdc).dist * (1 << RDDIV_BITS) as i64
        >= (0 as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64 >> 9)
            + (tot_sse << 4) * (1 << RDDIV_BITS) as i64
    {
        (*this_rdc).rate = 0;
        (*this_rdc).dist = tot_sse << 4;
        (*this_rdc).skip_txfm = 1 as u8;
    }
    return tot_sse;
}
unsafe extern "C-unwind" fn compute_intra_yprediction(
    cm: *const AV1_COMMON,
    mode: PREDICTION_MODE,
    bsize: BLOCK_SIZE,
    x: *mut MACROBLOCK,
    xd: *mut MACROBLOCKD,
) {
    let seq_params: *const SequenceHeader = (*cm).seq_params;
    let pd: *mut macroblockd_plane =
        &raw mut *((*xd).plane).as_mut_ptr().offset(AOM_PLANE_Y as isize) as *mut macroblockd_plane;
    let p: *mut macroblock_plane =
        &raw mut *((*x).plane).as_mut_ptr().offset(AOM_PLANE_Y as isize) as *mut macroblock_plane;
    let src_buf_base: *mut u8 = (*p).src.buf;
    let dst_buf_base: *mut u8 = (*pd).dst.buf;
    let src_stride: i32 = (*p).src.stride;
    let dst_stride: i32 = (*pd).dst.stride;
    let plane: i32 = 0;
    let mut row: i32 = 0;
    let mut col: i32 = 0;
    let tx_size: TX_SIZE = max_txsize_lookup[bsize as usize];
    let plane_bsize: BLOCK_SIZE =
        get_plane_block_size(bsize, (*pd).subsampling_x, (*pd).subsampling_y) as BLOCK_SIZE;
    let max_blocks_wide: i32 = max_block_wide(xd, plane_bsize, plane) as i32;
    let max_blocks_high: i32 = max_block_high(xd, plane_bsize, plane) as i32;
    row = 0;
    while row < max_blocks_high {
        col = 0;
        while col < max_blocks_wide {
            (*p).src.buf = &raw mut *src_buf_base
                .offset((4 as i64 * (row as i64 * src_stride as i64 + col as i64)) as isize)
                as *mut u8;
            (*pd).dst.buf = &raw mut *dst_buf_base
                .offset((4 as i64 * (row as i64 * dst_stride as i64 + col as i64)) as isize)
                as *mut u8;
            av1_predict_intra_block(
                xd,
                (*seq_params).sb_size,
                (*seq_params).enable_intra_edge_filter as i32,
                block_size_wide[bsize as usize] as i32,
                block_size_high[bsize as usize] as i32,
                tx_size,
                mode,
                0,
                0,
                FILTER_INTRA_MODES as i32 as FILTER_INTRA_MODE,
                (*pd).dst.buf,
                dst_stride,
                (*pd).dst.buf,
                dst_stride,
                0,
                0,
                plane,
            );
            col += 1 << tx_size as i32;
        }
        row += 1 << tx_size as i32;
    }
    (*p).src.buf = src_buf_base;
    (*pd).dst.buf = dst_buf_base;
}
#[inline]
unsafe extern "C-unwind" fn is_prune_intra_mode(
    cpi: *mut AV1_COMP,
    mode_index: i32,
    force_intra_check: i32,
    bsize: BLOCK_SIZE,
    segment_id: u8,
    source_sad_nonrd: SOURCE_SAD,
    color_sensitivity: *mut u8,
) -> bool {
    let this_mode: PREDICTION_MODE = intra_mode_list[mode_index as usize];
    if mode_index > 2 || force_intra_check == 0 {
        if 1 << this_mode as i32 & (*cpi).sf.rt_sf.intra_y_mode_bsize_mask_nrd[bsize as usize] == 0
        {
            return 1 != 0;
        }
        if this_mode as i32 == DC_PRED as i32 {
            return 0 != 0;
        }
        if !(*cpi).sf.rt_sf.prune_hv_pred_modes_using_src_sad {
            return 0 != 0;
        }
        let has_color_sensitivity: bool = *color_sensitivity.offset((1 - 1) as isize) as i32 != 0
            && *color_sensitivity.offset((2 - 1) as isize) as i32 != 0;
        if has_color_sensitivity as i32 != 0
            && ((*cpi).rc.frame_source_sad as f64 > 1.1f64 * (*cpi).rc.avg_source_sad as f64
                || cyclic_refresh_segment_id_boosted(segment_id as i32) != 0
                || source_sad_nonrd as u32 > kMedSad as i32 as u32)
        {
            return 0 != 0;
        }
        return 1 != 0;
    }
    return 0 != 0;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_estimate_block_intra"
)]
pub unsafe extern "C-unwind" fn av1_estimate_block_intra(
    plane: i32,
    block: i32,
    row: i32,
    col: i32,
    plane_bsize: BLOCK_SIZE,
    tx_size: TX_SIZE,
    arg: *mut core::ffi::c_void,
) {
    let args: *mut estimate_block_intra_args = arg as *mut estimate_block_intra_args;
    let cpi: *mut AV1_COMP = (*args).cpi;
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let x: *mut MACROBLOCK = (*args).x;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let p: *mut macroblock_plane =
        &raw mut *((*x).plane).as_mut_ptr().offset(plane as isize) as *mut macroblock_plane;
    let pd: *mut macroblockd_plane =
        &raw mut *((*xd).plane).as_mut_ptr().offset(plane as isize) as *mut macroblockd_plane;
    let bsize_tx: BLOCK_SIZE = txsize_to_bsize[tx_size as usize];
    let src_buf_base: *mut u8 = (*p).src.buf;
    let dst_buf_base: *mut u8 = (*pd).dst.buf;
    let src_stride: i64 = (*p).src.stride as i64;
    let dst_stride: i64 = (*pd).dst.stride as i64;
    av1_predict_intra_block_facade(cm, xd, plane, col, row, tx_size);
    if (*args).prune_mode_based_on_sad as i32 != 0 || (*args).prune_palette_sad as i32 != 0 {
        let this_sad: u32 = ((*(*cpi).ppi).fn_ptr[plane_bsize as usize].sdf)
            .expect("non-null function pointer")(
            (*p).src.buf,
            (*p).src.stride,
            (*pd).dst.buf,
            (*pd).dst.stride,
        );
        let sad_threshold: u32 = if (*args).best_sad != u32::MAX {
            ((*args).best_sad).wrapping_add((*args).best_sad >> 4)
        } else {
            u32::MAX
        };
        if (*args).prune_mode_based_on_sad as i32 != 0 && this_sad > sad_threshold {
            (*(*args).rdc).rate = i32::MAX;
            (*(*args).rdc).dist = i64::MAX as i64;
            return;
        }
        if this_sad < (*args).best_sad {
            (*args).best_sad = this_sad;
        }
    }
    let mut this_rdc: RD_STATS = RD_STATS {
        rate: 0,
        zero_rate: 0,
        dist: 0,
        rdcost: 0,
        sse: 0,
        skip_txfm: 0,
    };
    av1_invalid_rd_stats(&raw mut this_rdc);
    (*p).src.buf = &raw mut *src_buf_base
        .offset((4 as i64 * (row as i64 * src_stride + col as i64)) as isize)
        as *mut u8;
    (*pd).dst.buf = &raw mut *dst_buf_base
        .offset((4 as i64 * (row as i64 * dst_stride + col as i64)) as isize)
        as *mut u8;
    if plane == 0 {
        av1_block_yrd(
            x,
            &raw mut this_rdc,
            &raw mut (*args).skippable,
            bsize_tx,
            (if (tx_size as i32) < TX_16X16 as i32 {
                tx_size as i32
            } else {
                TX_16X16 as i32
            }) as TX_SIZE,
        );
    } else {
        av1_model_rd_for_sb_uv(cpi, bsize_tx, x, xd, &raw mut this_rdc, plane, plane);
    }
    (*p).src.buf = src_buf_base;
    (*pd).dst.buf = dst_buf_base;
    if cfg!(debug_assertions) as i32 != 0
        && !((*(*args).rdc).rate != 2147483647 && (*(*args).rdc).dist != 9223372036854775807 as i64)
    {
        crate::platform::ferrisma_assert_fail(
            b"args->rdc->rate != INT_MAX && args->rdc->dist != INT64_MAX\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/nonrd_opt.c\0" as *const u8 as *const core::ffi::c_char,
            666 as u32,
            (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                *b"av1_estimate_block_intra\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    (*(*args).rdc).rate += this_rdc.rate;
    (*(*args).rdc).dist += this_rdc.dist;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_estimate_intra_mode"
)]
pub unsafe extern "C-unwind" fn av1_estimate_intra_mode(
    cpi: *mut AV1_COMP,
    x: *mut MACROBLOCK,
    bsize: BLOCK_SIZE,
    mut best_early_term: i32,
    ref_cost_intra: u32,
    reuse_prediction: i32,
    orig_dst: *mut buf_2d,
    tmp_buffers: *mut PRED_BUFFER,
    this_mode_pred: *mut *mut PRED_BUFFER,
    best_rdc: *mut RD_STATS,
    best_pickmode: *mut BEST_PICKMODE,
    best_sad_norm: *mut u32,
) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let mi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    let txfm_params: *const TxfmSearchParams = &raw mut (*x).txfm_search_params;
    let segment_id: u8 = (*mi).segment_id() as u8;
    let rd_threshes: *const i32 =
        ((*cpi).rd.threshes[segment_id as usize][bsize as usize]).as_mut_ptr();
    let rd_thresh_freq_fact: *const i32 = ((*x).thresh_freq_fact[bsize as usize]).as_mut_ptr();
    let is_screen_content: bool =
        (*cpi).oxcf.tune_cfg.content as u32 == AOM_CONTENT_SCREEN as i32 as u32;
    let pd: *mut macroblockd_plane =
        &raw mut *((*xd).plane).as_mut_ptr().offset(AOM_PLANE_Y as isize) as *mut macroblockd_plane;
    let rt_sf: *const REAL_TIME_SPEED_FEATURES = &raw mut (*cpi).sf.rt_sf;
    let quant_params: *const CommonQuantParams = &raw mut (*cm).quant_params;
    let mut this_rdc: RD_STATS = RD_STATS {
        rate: 0,
        zero_rate: 0,
        dist: 0,
        rdcost: 0,
        sse: 0,
        skip_txfm: 0,
    };
    let mut intra_cost_penalty: i32 = av1_get_intra_cost_penalty(
        (*quant_params).base_qindex,
        (*quant_params).y_dc_delta_q,
        (*(*cm).seq_params).bit_depth,
    );
    let mut inter_mode_thresh: i64 =
        (ref_cost_intra.wrapping_add(intra_cost_penalty as u32) as i64 * (*x).rdmult as i64
            + (1 << 9 >> 1) as i64
            >> 9)
            + (0 * (1 << RDDIV_BITS)) as i64;
    let mut perform_intra_pred: i32 = (*rt_sf).check_intra_pred_nonrd;
    let mut force_intra_check: i32 = 0;
    if (*cpi).svc.spatial_layer_id > 0
        && (*best_pickmode).best_ref_frame as i32 != GOLDEN_FRAME as i32
        && (*cpi).svc.temporal_layer_id > 0
        && (*((*cpi).svc.layer_context).offset((*cpi).svc.temporal_layer_id as isize)).is_key_frame
            == 0
    {
        perform_intra_pred = 0;
    }
    let mut do_early_exit_rdthresh: i32 = 1;
    let mut spatial_var_thresh: u32 = 50 as u32;
    let mut motion_thresh: i32 = 32;
    if (*(*cpi).ppi).use_svc != 0
        || (*rt_sf).use_nonrd_altref_frame == 0 && (*rt_sf).nonrd_prune_ref_frame_search > 0
    {
        spatial_var_thresh = 150 as u32;
        motion_thresh = 0;
    }
    if ((*x).source_variance as u32) < spatial_var_thresh {
        if (*best_rdc).rdcost != i64::MAX as i64
            && ((*best_pickmode).best_ref_frame as i32 != LAST_FRAME as i32
                || abs((*mi).mv[0].as_mv.row as i32) >= motion_thresh
                || abs((*mi).mv[0].as_mv.col as i32) >= motion_thresh)
        {
            intra_cost_penalty = intra_cost_penalty >> 2;
            inter_mode_thresh = (ref_cost_intra.wrapping_add(intra_cost_penalty as u32) as i64
                * (*x).rdmult as i64
                + (1 << 9 >> 1) as i64
                >> 9)
                + (0 * (1 << RDDIV_BITS)) as i64;
            do_early_exit_rdthresh = 0;
        }
        if ((*x).source_variance as u32)
            < (if 50 as u32 > spatial_var_thresh >> 1 {
                50 as u32
            } else {
                spatial_var_thresh >> 1
            })
            && (*x).content_state_sb.source_sad_nonrd as u32 >= kHighSad as i32 as u32
            || is_screen_content as i32 != 0
                && (*x).source_variance < 50 as u32
                && (bsize as i32 >= BLOCK_32X32 as i32
                    && (*x).content_state_sb.source_sad_nonrd as u32 != kZeroSad as i32 as u32
                    || (*x).color_sensitivity[(1 - 1) as usize] as i32 == 1
                    || (*x).color_sensitivity[(2 - 1) as usize] as i32 == 1)
        {
            force_intra_check = 1;
        }
        if bsize as i32 >= BLOCK_32X32 as i32 {
            best_early_term = 0;
        }
    } else if (*rt_sf).source_metrics_sb_nonrd != 0
        && (*x).content_state_sb.source_sad_nonrd as u32 <= kLowSad as i32 as u32
    {
        perform_intra_pred = 0;
    }
    if (*best_rdc).skip_txfm as i32 != 0 && (*best_pickmode).best_mode_initial_skip_flag as i32 != 0
    {
        if (*rt_sf).skip_intra_pred == 1 && (*best_pickmode).best_mode as i32 != NEWMV as i32 {
            perform_intra_pred = 0;
        } else if (*rt_sf).skip_intra_pred == 2 {
            perform_intra_pred = 0;
        }
    }
    if !((*best_rdc).rdcost == i64::MAX as i64
        || force_intra_check != 0
        || perform_intra_pred != 0
            && best_early_term == 0
            && bsize as i32 <= (*cpi).sf.part_sf.max_intra_bsize as i32)
    {
        return;
    }
    let known_rd: i64 = if is_screen_content as i32 != 0 {
        7 as i64 * inter_mode_thresh >> 3
    } else {
        inter_mode_thresh
    };
    if known_rd > (*best_rdc).rdcost {
        return;
    }
    let mut args: estimate_block_intra_args = estimate_block_intra_args {
        cpi: 0 as *mut AV1_COMP,
        x: 0 as *mut MACROBLOCK,
        mode: 0,
        skippable: 0,
        rdc: 0 as *mut RD_STATS,
        best_sad: 0,
        prune_mode_based_on_sad: false,
        prune_palette_sad: false,
    };
    init_estimate_block_intra_args(&raw mut args, cpi, x);
    if prune_palette_testing_inter(cpi, (*x).source_variance) {
        args.prune_palette_sad = 1 != 0;
    }
    let mut intra_tx_size: TX_SIZE = (if (if (max_txsize_lookup[bsize as usize] as i32)
        < tx_mode_to_biggest_tx_size[(*txfm_params).tx_mode_search_type as usize] as i32
    {
        max_txsize_lookup[bsize as usize] as i32
    } else {
        tx_mode_to_biggest_tx_size[(*txfm_params).tx_mode_search_type as usize] as i32
    }) < TX_16X16 as i32
    {
        if (max_txsize_lookup[bsize as usize] as i32)
            < tx_mode_to_biggest_tx_size[(*txfm_params).tx_mode_search_type as usize] as i32
        {
            max_txsize_lookup[bsize as usize] as i32
        } else {
            tx_mode_to_biggest_tx_size[(*txfm_params).tx_mode_search_type as usize] as i32
        }
    } else {
        TX_16X16 as i32
    }) as TX_SIZE;
    if is_screen_content as i32 != 0
        && (*cpi).rc.high_source_sad != 0
        && (*x).source_variance as u32 > spatial_var_thresh
        && bsize as i32 <= BLOCK_16X16 as i32
    {
        intra_tx_size = TX_4X4 as i32 as TX_SIZE;
    }
    let best_pred: *mut PRED_BUFFER = (*best_pickmode).best_pred;
    if reuse_prediction != 0 && !best_pred.is_null() {
        let bh: i32 = block_size_high[bsize as usize] as i32;
        let bw: i32 = block_size_wide[bsize as usize] as i32;
        if (*best_pred).data == (*orig_dst).buf {
            *this_mode_pred = &raw mut *tmp_buffers.offset((get_pred_buffer
                as unsafe extern "C-unwind" fn(*mut PRED_BUFFER, i32) -> i32)(
                tmp_buffers, 3
            ) as isize) as *mut PRED_BUFFER;
            aom_convolve_copy_c(
                (*best_pred).data,
                (*best_pred).stride as isize,
                (**this_mode_pred).data,
                (**this_mode_pred).stride as isize,
                bw,
                bh,
            );
            (*best_pickmode).best_pred = *this_mode_pred;
        }
    }
    (*pd).dst = *orig_dst;
    let mut current_block_86: u64;
    let mut midx: i32 = 0;
    while midx < RTC_INTRA_MODES {
        let this_mode: PREDICTION_MODE = intra_mode_list[midx as usize];
        let mode_index: THR_MODES =
            mode_idx[INTRA_FRAME as i32 as usize][mode_offset(this_mode) as usize];
        let mode_rd_thresh: i64 = *rd_threshes.offset(mode_index as isize) as i64;
        if !is_prune_intra_mode(
            cpi,
            midx,
            force_intra_check,
            bsize,
            segment_id as u8,
            (*x).content_state_sb.source_sad_nonrd,
            ((*x).color_sensitivity).as_mut_ptr(),
        ) {
            if is_screen_content as i32 != 0 && (*rt_sf).source_metrics_sb_nonrd != 0 {
                if (*x).content_state_sb.source_sad_nonrd as u32 == kZeroSad as i32 as u32
                    && (*x).source_variance == 0 as u32
                    && this_mode as i32 != DC_PRED as i32
                {
                    current_block_86 = 0;
                } else if bsize as i32 > BLOCK_32X32 as i32 && (*x).source_variance > 50 as u32 {
                    current_block_86 = 0;
                } else {
                    current_block_86 = 1;
                }
            } else {
                current_block_86 = 1;
            }
            match current_block_86 {
                0 => {}
                _ => {
                    if !(rd_less_than_thresh(
                        (*best_rdc).rdcost,
                        mode_rd_thresh,
                        *rd_thresh_freq_fact.offset(mode_index as isize),
                    ) != 0
                        && (do_early_exit_rdthresh != 0 || this_mode as i32 == SMOOTH_PRED as i32))
                    {
                        let uv_bsize: BLOCK_SIZE = get_plane_block_size(
                            bsize,
                            (*xd).plane[AOM_PLANE_U as usize].subsampling_x,
                            (*xd).plane[AOM_PLANE_U as usize].subsampling_y,
                        ) as BLOCK_SIZE;
                        (*mi).mode = this_mode;
                        (*mi).ref_frame[0] = INTRA_FRAME as i32 as MV_REFERENCE_FRAME;
                        (*mi).ref_frame[1] = NONE_FRAME as i32 as MV_REFERENCE_FRAME;
                        av1_invalid_rd_stats(&raw mut this_rdc);
                        args.mode = this_mode;
                        args.skippable = 1;
                        args.rdc = &raw mut this_rdc;
                        (*mi).tx_size = intra_tx_size;
                        compute_intra_yprediction(cm, this_mode, bsize, x, xd);
                        av1_block_yrd(
                            x,
                            &raw mut this_rdc,
                            &raw mut args.skippable,
                            bsize,
                            (*mi).tx_size,
                        );
                        if (*x).color_sensitivity[(1 - 1) as usize] != 0 {
                            av1_foreach_transformed_block_in_plane(
                                xd,
                                uv_bsize,
                                AOM_PLANE_U,
                                Some(av1_estimate_block_intra),
                                &raw mut args as *mut estimate_block_intra_args
                                    as *mut core::ffi::c_void,
                            );
                        }
                        if (*x).color_sensitivity[(2 - 1) as usize] != 0 {
                            av1_foreach_transformed_block_in_plane(
                                xd,
                                uv_bsize,
                                AOM_PLANE_V,
                                Some(av1_estimate_block_intra),
                                &raw mut args as *mut estimate_block_intra_args
                                    as *mut core::ffi::c_void,
                            );
                        }
                        let mut mode_cost: i32 = 0;
                        if av1_is_directional_mode(this_mode) != 0
                            && av1_use_angle_delta(bsize) != 0
                        {
                            mode_cost += (*x).mode_costs.angle_delta_cost
                                [(this_mode as i32 - V_PRED as i32) as usize]
                                [(MAX_ANGLE_DELTA
                                    + (*mi).angle_delta[PLANE_TYPE_Y as i32 as usize] as i32)
                                    as usize];
                        }
                        if this_mode as i32 == DC_PRED as i32
                            && av1_filter_intra_allowed_bsize(cm, bsize) != 0
                        {
                            mode_cost += (*x).mode_costs.filter_intra_cost[bsize as usize][0];
                        }
                        this_rdc.rate =
                            (this_rdc.rate as u32).wrapping_add(ref_cost_intra) as i32 as i32;
                        this_rdc.rate += intra_cost_penalty;
                        this_rdc.rate += mode_cost;
                        this_rdc.rdcost =
                            (this_rdc.rate as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64 >> 9)
                                + this_rdc.dist * (1 << RDDIV_BITS) as i64;
                        if is_screen_content as i32 != 0 && (*rt_sf).source_metrics_sb_nonrd != 0 {
                            if (*cpi).rc.high_source_sad != 0
                                && (*x).source_variance < 800 as u32
                                && ((*x).color_sensitivity[(1 - 1) as usize] as i32 != 0
                                    || (*x).color_sensitivity[(2 - 1) as usize] as i32 != 0)
                            {
                                this_rdc.rdcost = 7 as i64 * this_rdc.rdcost >> 3;
                            } else if (*cpi).rc.high_source_sad == 0
                                && (*x).source_variance > 0 as u32
                                && (*x).content_state_sb.source_sad_nonrd as u32
                                    == kZeroSad as i32 as u32
                                && (*x).color_sensitivity[(1 - 1) as usize] as i32 == 0
                                && (*x).color_sensitivity[(2 - 1) as usize] as i32 == 0
                            {
                                this_rdc.rdcost = 3 as i64 * this_rdc.rdcost >> 1;
                            }
                        }
                        if this_rdc.rdcost < (*best_rdc).rdcost {
                            *best_rdc = this_rdc;
                            (*best_pickmode).best_mode = this_mode;
                            (*best_pickmode).best_tx_size = (*mi).tx_size;
                            (*best_pickmode).best_ref_frame =
                                INTRA_FRAME as i32 as MV_REFERENCE_FRAME;
                            (*best_pickmode).best_second_ref_frame =
                                NONE as i32 as MV_REFERENCE_FRAME;
                            (*best_pickmode).best_mode_skip_txfm = this_rdc.skip_txfm;
                            (*mi).uv_mode = this_mode as UV_PREDICTION_MODE;
                            (*mi).mv[0].as_int = INVALID_MV as u32;
                            (*mi).mv[1].as_int = INVALID_MV as u32;
                        }
                    }
                }
            }
        }
        midx += 1;
    }
    (*mi).tx_size = (*best_pickmode).best_tx_size;
    *best_sad_norm = args.best_sad
        >> b_width_log2_lookup[bsize as usize] as i32 + b_height_log2_lookup[bsize as usize] as i32;
}
