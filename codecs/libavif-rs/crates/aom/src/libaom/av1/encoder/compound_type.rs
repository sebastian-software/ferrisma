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

// Ported from upstream/aom/av1/encoder/compound_type.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::aom_dsp::aom_dsp_rtcd::{
    aom_highbd_sse, aom_highbd_subtract_block, aom_sse, aom_subtract_block, aom_sum_squares_i16,
};
use crate::aom_dsp::variance::{aom_highbd_sse_odd_size, aom_sse_odd_size};
use crate::av1::common::common_data::av1_ss_size_lookup;
use crate::av1::common::reconinter::{
    av1_build_compound_diffwtd_mask_c, av1_build_compound_diffwtd_mask_highbd_c,
    av1_build_intra_predictors_for_interintra, av1_combine_interintra,
    av1_dist_wtd_comp_weight_assign, av1_get_contiguous_soft_mask, av1_wedge_params_lookup,
};
use crate::av1::encoder::motion_search_facade::{
    av1_compound_single_motion_search, av1_interinter_compound_motion_search,
};
use crate::av1::encoder::rd::{av1_model_rd_curvfit, av1_model_rd_from_var_lapndz};
use crate::av1::encoder::reconinter_enc::{
    av1_build_inter_predictors_for_planes_single_buf, av1_build_wedge_inter_predictor_from_buf,
    av1_enc_build_inter_predictor,
};
use crate::av1::encoder::tx_search::av1_estimate_txfm_yrd;
use crate::av1::encoder::types::*;
use crate::av1::encoder::wedge_utils::{
    av1_wedge_compute_delta_squares_c, av1_wedge_sign_from_residuals_c,
    av1_wedge_sse_from_residuals_c,
};
use crate::platform::libm::log2;
use crate::types::*;
use libc::{abs, memcpy, memset};

pub type pick_interinter_mask_type = Option<
    unsafe extern "C-unwind" fn(
        *const AV1_COMP,
        *mut MACROBLOCK,
        BLOCK_SIZE,
        *const u8,
        *const u8,
        *const i16,
        *const i16,
        *mut u64,
    ) -> i64,
>;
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
static block_size_wide: [u8; 22] = [
    4, 4, 8, 8, 8, 16, 16, 16, 32, 32, 32, 64, 64, 64, 128, 128, 4, 16, 8, 32, 16, 64,
];
static block_size_high: [u8; 22] = [
    4, 8, 4, 8, 16, 8, 16, 32, 16, 32, 64, 32, 64, 128, 64, 128, 16, 4, 32, 8, 64, 16,
];
static size_group_lookup: [u8; 22] = [
    0, 0, 0, 1, 1, 1, 2, 2, 2, 3, 3, 3, 3, 3, 3, 3, 0, 0, 1, 1, 2, 2,
];
static num_pels_log2_lookup: [u8; 22] = [
    4, 5, 5, 6, 7, 7, 8, 9, 9, 10, 11, 11, 12, 13, 13, 14, 6, 6, 8, 8, 10, 10,
];
static max_txsize_rect_lookup: [TX_SIZE; 22] = [
    TX_4X4 as i32 as TX_SIZE,
    TX_4X8 as i32 as TX_SIZE,
    TX_8X4 as i32 as TX_SIZE,
    TX_8X8 as i32 as TX_SIZE,
    TX_8X16 as i32 as TX_SIZE,
    TX_16X8 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
    TX_16X32 as i32 as TX_SIZE,
    TX_32X16 as i32 as TX_SIZE,
    TX_32X32 as i32 as TX_SIZE,
    TX_32X64 as i32 as TX_SIZE,
    TX_64X32 as i32 as TX_SIZE,
    TX_64X64 as i32 as TX_SIZE,
    TX_64X64 as i32 as TX_SIZE,
    TX_64X64 as i32 as TX_SIZE,
    TX_64X64 as i32 as TX_SIZE,
    TX_4X16 as i32 as TX_SIZE,
    TX_16X4 as i32 as TX_SIZE,
    TX_8X32 as i32 as TX_SIZE,
    TX_32X8 as i32 as TX_SIZE,
    TX_16X64 as i32 as TX_SIZE,
    TX_64X16 as i32 as TX_SIZE,
];
#[inline]
extern "C-unwind" fn is_comp_ref_allowed(bsize: BLOCK_SIZE) -> i32 {
    return ((if (block_size_wide[bsize as usize] as i32) < block_size_high[bsize as usize] as i32 {
        block_size_wide[bsize as usize] as i32
    } else {
        block_size_high[bsize as usize] as i32
    }) >= 8) as i32;
}
#[inline]
extern "C-unwind" fn have_newmv_in_inter_mode(mode: PREDICTION_MODE) -> i32 {
    return (mode as i32 == NEWMV as i32
        || mode as i32 == NEW_NEWMV as i32
        || mode as i32 == NEAREST_NEWMV as i32
        || mode as i32 == NEW_NEARESTMV as i32
        || mode as i32 == NEAR_NEWMV as i32
        || mode as i32 == NEW_NEARMV as i32) as i32;
}
#[inline]
unsafe extern "C-unwind" fn has_second_ref(mbmi: *const MB_MODE_INFO) -> i32 {
    return ((*mbmi).ref_frame[1] as i32 > INTRA_FRAME as i32) as i32;
}
#[inline]
unsafe extern "C-unwind" fn comp_ref0(ref_idx: i32) -> MV_REFERENCE_FRAME {
    static lut: [MV_REFERENCE_FRAME; 9] = [
        LAST_FRAME as i32 as MV_REFERENCE_FRAME,
        LAST_FRAME as i32 as MV_REFERENCE_FRAME,
        LAST_FRAME as i32 as MV_REFERENCE_FRAME,
        BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
        LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
        LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
        LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
        BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
        ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
    ];
    if cfg!(debug_assertions) as i32 != 0
        && !((::core::mem::size_of::<[MV_REFERENCE_FRAME; 9]>() as usize)
            .wrapping_div(::core::mem::size_of::<MV_REFERENCE_FRAME>() as usize)
            as i32
            == TOTAL_UNIDIR_COMP_REFS as i32)
    {
        crate::platform::ferrisma_assert_fail(
            b"NELEMENTS(lut) == TOTAL_UNIDIR_COMP_REFS\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
            397 as u32,
            (::core::mem::transmute::<[u8; 10], [core::ffi::c_char; 10]>(*b"comp_ref0\0")).as_ptr(),
        );
    } else {
    };
    return lut[ref_idx as usize];
}
#[inline]
unsafe extern "C-unwind" fn comp_ref1(ref_idx: i32) -> MV_REFERENCE_FRAME {
    static lut: [MV_REFERENCE_FRAME; 9] = [
        LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
        LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
        GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
        ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
        LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
        GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
        GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
        ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
        ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
    ];
    if cfg!(debug_assertions) as i32 != 0
        && !((::core::mem::size_of::<[MV_REFERENCE_FRAME; 9]>() as usize)
            .wrapping_div(::core::mem::size_of::<MV_REFERENCE_FRAME>() as usize)
            as i32
            == TOTAL_UNIDIR_COMP_REFS as i32)
    {
        crate::platform::ferrisma_assert_fail(
            b"NELEMENTS(lut) == TOTAL_UNIDIR_COMP_REFS\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
            413 as u32,
            (::core::mem::transmute::<[u8; 10], [core::ffi::c_char; 10]>(*b"comp_ref1\0")).as_ptr(),
        );
    } else {
    };
    return lut[ref_idx as usize];
}
#[inline]
unsafe extern "C-unwind" fn is_global_mv_block(
    mbmi: *const MB_MODE_INFO,
    type_0: TransformationType,
) -> i32 {
    let mode: PREDICTION_MODE = (*mbmi).mode;
    let bsize: BLOCK_SIZE = (*mbmi).bsize;
    let block_size_allowed: i32 =
        ((if (block_size_wide[bsize as usize] as i32) < block_size_high[bsize as usize] as i32 {
            block_size_wide[bsize as usize] as i32
        } else {
            block_size_high[bsize as usize] as i32
        }) >= 8) as i32;
    return ((mode as i32 == GLOBALMV as i32 || mode as i32 == GLOBAL_GLOBALMV as i32)
        && type_0 as i32 > TRANSLATION as i32
        && block_size_allowed != 0) as i32;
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
unsafe extern "C-unwind" fn get_buf_by_bd(xd: *const MACROBLOCKD, buf16: *mut u8) -> *mut u8 {
    return if (*(*xd).cur_buf).flags & YV12_FLAG_HIGHBITDEPTH != 0 {
        (buf16 as usize >> 1) as *mut u8
    } else {
        buf16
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
unsafe extern "C-unwind" fn av1_num_planes(cm: *const AV1_COMMON) -> i32 {
    return if (*(*cm).seq_params).monochrome as i32 != 0 {
        1
    } else {
        MAX_MB_PLANE
    };
}
#[inline]
unsafe extern "C-unwind" fn get_relative_dist(oh: *const OrderHintInfo, a: i32, b: i32) -> i32 {
    if (*oh).enable_order_hint == 0 {
        return 0;
    }
    let bits: i32 = (*oh).order_hint_bits_minus_1 + 1;
    if cfg!(debug_assertions) as i32 != 0 && !(bits >= 1) {
        crate::platform::ferrisma_assert_fail(
            b"bits >= 1\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/mvref_common.h\0" as *const u8 as *const core::ffi::c_char,
            42 as u32,
            (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(*b"get_relative_dist\0"))
                .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(a >= 0 && a < 1 << bits) {
        crate::platform::ferrisma_assert_fail(
            b"a >= 0 && a < (1 << bits)\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/mvref_common.h\0" as *const u8 as *const core::ffi::c_char,
            43 as u32,
            (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(*b"get_relative_dist\0"))
                .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(b >= 0 && b < 1 << bits) {
        crate::platform::ferrisma_assert_fail(
            b"b >= 0 && b < (1 << bits)\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/mvref_common.h\0" as *const u8 as *const core::ffi::c_char,
            44 as u32,
            (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(*b"get_relative_dist\0"))
                .as_ptr(),
        );
    } else {
    };
    let mut diff: i32 = a - b;
    let m: i32 = 1 << bits - 1;
    diff = (diff & m - 1) - (diff & m);
    return diff;
}
#[inline]
unsafe extern "C-unwind" fn get_uni_comp_ref_idx(rf: *const MV_REFERENCE_FRAME) -> i8 {
    if *rf.offset(1) as i32 <= INTRA_FRAME as i32 {
        return -1 as i8;
    }
    if (*rf.offset(0) as i32) < BWDREF_FRAME as i32 && *rf.offset(1) as i32 >= BWDREF_FRAME as i32 {
        return -1 as i8;
    }
    let mut ref_idx: i8 = 0 as i8;
    while (ref_idx as i32) < TOTAL_UNIDIR_COMP_REFS as i32 {
        if *rf.offset(0) as i32 == comp_ref0(ref_idx as i32) as i32
            && *rf.offset(1) as i32 == comp_ref1(ref_idx as i32) as i32
        {
            return ref_idx;
        }
        ref_idx += 1;
    }
    return -1 as i8;
}
#[inline]
unsafe extern "C-unwind" fn av1_ref_frame_type(rf: *const MV_REFERENCE_FRAME) -> i8 {
    if *rf.offset(1) as i32 > INTRA_FRAME as i32 {
        let uni_comp_ref_idx: i8 = get_uni_comp_ref_idx(rf) as i8;
        if uni_comp_ref_idx as i32 >= 0 {
            if cfg!(debug_assertions) as i32 != 0
                && !((REF_FRAMES as i32
                    + FWD_REFS as i32 * BWD_REFS as i32
                    + uni_comp_ref_idx as i32)
                    < REF_FRAMES as i32
                        + (FWD_REFS as i32 * BWD_REFS as i32 + TOTAL_UNIDIR_COMP_REFS as i32))
            {
                crate::platform::ferrisma_assert_fail(
                    b"(REF_FRAMES + FWD_REFS * BWD_REFS + uni_comp_ref_idx) < MODE_CTX_REF_FRAMES\0"
                        as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/common/mvref_common.h\0" as *const u8
                        as *const core::ffi::c_char,
                    118 as u32,
                    (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(
                        *b"av1_ref_frame_type\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            return (REF_FRAMES as i32 + FWD_REFS as i32 * BWD_REFS as i32 + uni_comp_ref_idx as i32)
                as i8;
        } else {
            return (REF_FRAMES as i32
                + (*rf.offset(0) as i32 - LAST_FRAME as i32)
                + (*rf.offset(1) as i32 - BWDREF_FRAME as i32) * FWD_REFS as i32)
                as i8;
        }
    }
    return *rf.offset(0);
}
#[inline]
unsafe extern "C-unwind" fn get_comp_index_context(
    cm: *const AV1_COMMON,
    xd: *const MACROBLOCKD,
) -> i32 {
    let mbmi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    let bck_buf: *const RefCntBuffer = get_ref_frame_buf(cm, (*mbmi).ref_frame[0]);
    let fwd_buf: *const RefCntBuffer = get_ref_frame_buf(cm, (*mbmi).ref_frame[1]);
    let mut bck_frame_index: i32 = 0;
    let mut fwd_frame_index: i32 = 0;
    let cur_frame_index: i32 = (*(*cm).cur_frame).order_hint as i32;
    if !bck_buf.is_null() {
        bck_frame_index = (*bck_buf).order_hint as i32;
    }
    if !fwd_buf.is_null() {
        fwd_frame_index = (*fwd_buf).order_hint as i32;
    }
    let fwd: i32 = abs(get_relative_dist(
        &raw mut (*(*cm).seq_params).order_hint_info,
        fwd_frame_index,
        cur_frame_index,
    ));
    let bck: i32 = abs(get_relative_dist(
        &raw mut (*(*cm).seq_params).order_hint_info,
        cur_frame_index,
        bck_frame_index,
    ));
    let above_mi: *const MB_MODE_INFO = (*xd).above_mbmi;
    let left_mi: *const MB_MODE_INFO = (*xd).left_mbmi;
    let mut above_ctx: i32 = 0;
    let mut left_ctx: i32 = 0;
    let offset: i32 = (fwd == bck) as i32;
    if !above_mi.is_null() {
        if has_second_ref(above_mi) != 0 {
            above_ctx = (*above_mi).compound_idx() as i32;
        } else if (*above_mi).ref_frame[0] as i32 == ALTREF_FRAME as i32 {
            above_ctx = 1;
        }
    }
    if !left_mi.is_null() {
        if has_second_ref(left_mi) != 0 {
            left_ctx = (*left_mi).compound_idx() as i32;
        } else if (*left_mi).ref_frame[0] as i32 == ALTREF_FRAME as i32 {
            left_ctx = 1;
        }
    }
    return above_ctx + left_ctx + 3 * offset;
}
#[inline]
unsafe extern "C-unwind" fn get_comp_group_idx_context(xd: *const MACROBLOCKD) -> i32 {
    let above_mi: *const MB_MODE_INFO = (*xd).above_mbmi;
    let left_mi: *const MB_MODE_INFO = (*xd).left_mbmi;
    let mut above_ctx: i32 = 0;
    let mut left_ctx: i32 = 0;
    if !above_mi.is_null() {
        if has_second_ref(above_mi) != 0 {
            above_ctx = (*above_mi).comp_group_idx() as i32;
        } else if (*above_mi).ref_frame[0] as i32 == ALTREF_FRAME as i32 {
            above_ctx = 3;
        }
    }
    if !left_mi.is_null() {
        if has_second_ref(left_mi) != 0 {
            left_ctx = (*left_mi).comp_group_idx() as i32;
        } else if (*left_mi).ref_frame[0] as i32 == ALTREF_FRAME as i32 {
            left_ctx = 3;
        }
    }
    return if 5 < above_ctx + left_ctx {
        5
    } else {
        above_ctx + left_ctx
    };
}
#[inline]
unsafe extern "C-unwind" fn av1_get_skip_txfm_context(xd: *const MACROBLOCKD) -> i32 {
    let above_mi: *const MB_MODE_INFO = (*xd).above_mbmi;
    let left_mi: *const MB_MODE_INFO = (*xd).left_mbmi;
    let above_skip_txfm: i32 = if !above_mi.is_null() {
        (*above_mi).skip_txfm as i32
    } else {
        0
    };
    let left_skip_txfm: i32 = if !left_mi.is_null() {
        (*left_mi).skip_txfm as i32
    } else {
        0
    };
    return above_skip_txfm + left_skip_txfm;
}
#[inline]
unsafe extern "C-unwind" fn restore_dst_buf(
    xd: *mut MACROBLOCKD,
    dst: BUFFER_SET,
    num_planes: i32,
) {
    let mut i: i32 = 0;
    while i < num_planes {
        (*xd).plane[i as usize].dst.buf = dst.plane[i as usize];
        (*xd).plane[i as usize].dst.stride = dst.stride[i as usize];
        i += 1;
    }
}
#[inline]
extern "C-unwind" fn get_rd_thresh_from_best_rd(
    ref_best_rd: i64,
    mul_factor: i32,
    div_factor: i32,
) -> i64 {
    let mut rd_thresh: i64 = ref_best_rd;
    if div_factor != 0 {
        rd_thresh = if ref_best_rd < div_factor as i64 * (i64::MAX as i64 / mul_factor as i64) {
            ref_best_rd / div_factor as i64 * mul_factor as i64
        } else {
            i64::MAX as i64
        };
    }
    return rd_thresh;
}
#[inline]
unsafe extern "C-unwind" fn get_visible_dimensions(
    x: *const MACROBLOCK,
    plane: i32,
    plane_bsize: BLOCK_SIZE,
    blk_col: i32,
    blk_row: i32,
    cols: i32,
    rows: i32,
    clip_dims: bool,
    visible_cols: *mut i32,
    visible_rows: *mut i32,
) -> i32 {
    if (*x).pix_to_bottom_edge >= 0 && (*x).pix_to_right_edge >= 0 || !clip_dims {
        if !visible_cols.is_null() && !visible_rows.is_null() {
            *visible_rows = rows;
            *visible_cols = cols;
        }
        return 0;
    }
    let xd: *const MACROBLOCKD = &(*x).e_mbd;
    let pd: *const macroblockd_plane =
        &*((*xd).plane).as_ptr().offset(plane as isize) as *const macroblockd_plane;
    let mut valid_cols: i32 = 0;
    let mut valid_rows: i32 = 0;
    if (*x).pix_to_bottom_edge >= 0 {
        valid_rows = rows;
    } else {
        let block_height: i32 = block_size_high[plane_bsize as usize] as i32;
        let block_rows: i32 = -(-(*x).pix_to_bottom_edge + (1 << (*pd).subsampling_y >> 1)
            >> (*pd).subsampling_y)
            + block_height;
        valid_rows = clamp(block_rows - (blk_row << MI_SIZE_LOG2), 0, rows);
    }
    if (*x).pix_to_right_edge >= 0 {
        valid_cols = cols;
    } else {
        let block_width: i32 = block_size_wide[plane_bsize as usize] as i32;
        let block_cols: i32 = -(-(*x).pix_to_right_edge + (1 << (*pd).subsampling_x >> 1)
            >> (*pd).subsampling_x)
            + block_width;
        valid_cols = clamp(block_cols - (blk_col << MI_SIZE_LOG2), 0, cols);
    }
    if !visible_cols.is_null() && !visible_rows.is_null() {
        *visible_cols = valid_cols;
        *visible_rows = valid_rows;
    }
    return (valid_cols < cols || valid_rows < rows) as i32;
}
#[inline]
unsafe extern "C-unwind" fn check_txfm_eval(
    x: *mut MACROBLOCK,
    bsize: BLOCK_SIZE,
    best_skip_rd: i64,
    skip_rd: i64,
    level: i32,
    is_luma_only: i32,
) -> i32 {
    let mut eval_txfm: i32 = 1;
    let scale: [i32; 6] = [i32::MAX, 4, 3, 2, 2, 1];
    let qslope: i32 = 2 * (is_luma_only == 0) as i32;
    let level_to_qindex_map: [i32; 6] = [0, 0, 0, 80, 100, 140];
    let mut aggr_factor: i32 = 4;
    if cfg!(debug_assertions) as i32 != 0 && !(level <= 5) {
        crate::platform::ferrisma_assert_fail(
            b"level <= MAX_TX_RD_GATE_LEVEL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/rdopt_utils.h\0" as *const u8 as *const core::ffi::c_char,
            420 as u32,
            (::core::mem::transmute::<[u8; 16], [core::ffi::c_char; 16]>(*b"check_txfm_eval\0"))
                .as_ptr(),
        );
    } else {
    };
    let pred_qindex_thresh: i32 = level_to_qindex_map[level as usize];
    if is_luma_only == 0 && level <= 2 {
        aggr_factor = 4
            * (if 1 > (255 - (*x).qindex) * qslope + (1 << 8 >> 1) >> 8 {
                1
            } else {
                (255 - (*x).qindex) * qslope + (1 << 8 >> 1) >> 8
            });
    }
    if best_skip_rd
        > ((*x).source_variance << num_pels_log2_lookup[bsize as usize] as i32 + RDDIV_BITS) as i64
        && (*x).qindex >= pred_qindex_thresh
    {
        aggr_factor *= scale[level as usize];
    } else if level <= 1 && is_luma_only == 0 {
        aggr_factor = (aggr_factor >> 2) * 6;
    }
    let luma_mul: [i32; 6] = [i32::MAX, 32, 29, 17, 17, 17];
    let mul_factor: i32 = if is_luma_only != 0 {
        luma_mul[level as usize]
    } else {
        16
    };
    let rd_thresh: i64 = if best_skip_rd == i64::MAX as i64 {
        best_skip_rd
    } else {
        best_skip_rd * aggr_factor as i64 * mul_factor as i64 >> 6
    };
    if skip_rd > rd_thresh {
        eval_txfm = 0;
    }
    return eval_txfm;
}
#[inline]
unsafe extern "C-unwind" fn get_txfm_rd_gate_level(
    is_masked_compound_enabled: i32,
    txfm_rd_gate_level: *const i32,
    bsize: BLOCK_SIZE,
    tx_search_case: TX_SEARCH_CASE,
    eval_motion_mode: i32,
) -> i32 {
    if cfg!(debug_assertions) as i32 != 0 && !((tx_search_case as i32) < TX_SEARCH_CASES as i32) {
        crate::platform::ferrisma_assert_fail(
            b"tx_search_case < TX_SEARCH_CASES\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/rdopt_utils.h\0" as *const u8 as *const core::ffi::c_char,
            891 as u32,
            (::core::mem::transmute::<[u8; 23], [core::ffi::c_char; 23]>(
                *b"get_txfm_rd_gate_level\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if tx_search_case as i32 == TX_SEARCH_MOTION_MODE as i32
        && eval_motion_mode == 0
        && num_pels_log2_lookup[bsize as usize] as i32 > 8
    {
        return *txfm_rd_gate_level.offset(TX_SEARCH_MOTION_MODE as i32 as isize);
    } else if tx_search_case as i32 == TX_SEARCH_COMP_TYPE_MODE as i32
        && is_masked_compound_enabled != 0
    {
        return *txfm_rd_gate_level.offset(TX_SEARCH_COMP_TYPE_MODE as i32 as isize);
    }
    return *txfm_rd_gate_level.offset(TX_SEARCH_DEFAULT as i32 as isize);
}
#[inline]
unsafe extern "C-unwind" fn is_interinter_compound_used(
    type_0: COMPOUND_TYPE,
    sb_type: BLOCK_SIZE,
) -> i32 {
    let comp_allowed: i32 = is_comp_ref_allowed(sb_type) as i32;
    match type_0 as i32 {
        0 | 1 | 3 => return comp_allowed,
        2 => {
            return (comp_allowed != 0 && av1_wedge_params_lookup[sb_type as usize].wedge_types > 0)
                as i32;
        }
        _ => {
            if cfg!(debug_assertions) as i32 != 0 && 0 == 0 {
                crate::platform::ferrisma_assert_fail(
                    b"0\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/common/reconinter.h\0" as *const u8
                        as *const core::ffi::c_char,
                    313 as u32,
                    (::core::mem::transmute::<[u8; 28], [core::ffi::c_char; 28]>(
                        *b"is_interinter_compound_used\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            return 0;
        }
    };
}
#[inline]
unsafe extern "C-unwind" fn get_wedge_types_lookup(sb_type: BLOCK_SIZE) -> i32 {
    return av1_wedge_params_lookup[sb_type as usize].wedge_types;
}
#[inline]
unsafe extern "C-unwind" fn av1_is_wedge_used(sb_type: BLOCK_SIZE) -> i32 {
    return (av1_wedge_params_lookup[sb_type as usize].wedge_types > 0) as i32;
}
unsafe extern "C-unwind" fn calculate_sse(
    xd: *mut MACROBLOCKD,
    p: *const macroblock_plane,
    pd: *mut macroblockd_plane,
    bw: i32,
    bh: i32,
) -> i64 {
    let mut sse: i64 = 0 as i64;
    let shift: i32 = (*xd).bd - 8;
    if is_cur_buf_hbd(xd) != 0 {
        sse = aom_highbd_sse.expect("non-null function pointer")(
            (*p).src.buf,
            (*p).src.stride,
            (*pd).dst.buf,
            (*pd).dst.stride,
            bw,
            bh,
        );
    } else {
        sse = aom_sse.expect("non-null function pointer")(
            (*p).src.buf,
            (*p).src.stride,
            (*pd).dst.buf,
            (*pd).dst.stride,
            bw,
            bh,
        );
    }
    sse = sse + (1 << shift * 2 >> 1) as i64 >> shift * 2;
    return sse;
}
unsafe extern "C-unwind" fn pixel_dist_visible_only(
    cpi: *const AV1_COMP,
    x: *const MACROBLOCK,
    src: *const u8,
    src_stride: i32,
    dst: *const u8,
    dst_stride: i32,
    tx_bsize: BLOCK_SIZE,
    txb_rows: i32,
    txb_cols: i32,
    visible_rows: i32,
    visible_cols: i32,
) -> u32 {
    if visible_rows == 0 || visible_cols == 0 {
        return 0 as u32;
    }
    let mut sse: u32 = 0;
    if txb_rows == visible_rows && txb_cols == visible_cols {
        ((*(*cpi).ppi).fn_ptr[tx_bsize as usize].vf).expect("non-null function pointer")(
            src,
            src_stride,
            dst,
            dst_stride,
            &raw mut sse,
        );
        return sse;
    }
    let xd: *const MACROBLOCKD = &(*x).e_mbd;
    if is_cur_buf_hbd(xd) != 0 {
        let mut sse64: u64 = 0;
        if visible_rows % 4 == 0 && visible_cols % 4 == 0 {
            sse64 = aom_highbd_sse.expect("non-null function pointer")(
                src,
                src_stride,
                dst,
                dst_stride,
                visible_cols,
                visible_rows,
            ) as u64;
        } else {
            sse64 = aom_highbd_sse_odd_size(
                src,
                src_stride,
                dst,
                dst_stride,
                visible_cols,
                visible_rows,
            );
        }
        return (sse64.wrapping_add((1 << ((*xd).bd - 8) * 2 >> 1) as u64) >> ((*xd).bd - 8) * 2)
            as u32;
    }
    if visible_rows % 4 == 0 && visible_cols % 4 == 0 {
        sse = aom_sse.expect("non-null function pointer")(
            src,
            src_stride,
            dst,
            dst_stride,
            visible_cols,
            visible_rows,
        ) as u32;
    } else {
        sse = aom_sse_odd_size(src, src_stride, dst, dst_stride, visible_cols, visible_rows) as u32;
    }
    return sse;
}
#[inline]
unsafe extern "C-unwind" fn compute_sse_plane(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    xd: *mut MACROBLOCKD,
    plane: i32,
    bsize: BLOCK_SIZE,
) -> i64 {
    let pd: *mut macroblockd_plane =
        &raw mut *((*xd).plane).as_mut_ptr().offset(plane as isize) as *mut macroblockd_plane;
    let plane_bsize: BLOCK_SIZE =
        get_plane_block_size(bsize, (*pd).subsampling_x, (*pd).subsampling_y) as BLOCK_SIZE;
    let mut bw: i32 = 0;
    let mut bh: i32 = 0;
    let p: *const macroblock_plane =
        &raw mut *((*x).plane).as_mut_ptr().offset(plane as isize) as *mut macroblock_plane;
    let block_width: i32 = block_size_wide[plane_bsize as usize] as i32;
    let block_height: i32 = block_size_high[plane_bsize as usize] as i32;
    get_visible_dimensions(
        x,
        plane,
        plane_bsize,
        0,
        0,
        block_width,
        block_height,
        1 != 0,
        &raw mut bw,
        &raw mut bh,
    );
    let sse: i64 = pixel_dist_visible_only(
        cpi,
        x,
        (*p).src.buf,
        (*p).src.stride,
        (*pd).dst.buf,
        (*pd).dst.stride,
        plane_bsize,
        block_height,
        block_width,
        bh,
        bw,
    ) as i64;
    return sse;
}
#[inline]
unsafe extern "C-unwind" fn model_rd_from_sse(
    cpi: *const AV1_COMP,
    x: *const MACROBLOCK,
    plane_bsize: BLOCK_SIZE,
    plane: i32,
    sse: i64,
    num_samples: i32,
    rate: *mut i32,
    dist: *mut i64,
) {
    let xd: *const MACROBLOCKD = &(*x).e_mbd;
    let p: *const macroblock_plane =
        &*((*x).plane).as_ptr().offset(plane as isize) as *const macroblock_plane;
    let dequant_shift: i32 = if is_cur_buf_hbd(xd) != 0 {
        (*xd).bd - 5
    } else {
        3
    };
    if (*cpi).sf.rd_sf.simple_model_rd_from_var != 0 {
        let square_error: i64 = sse;
        let quantizer: i32 = *((*p).dequant_QTX).offset(1) as i32 >> dequant_shift;
        if quantizer < 120 {
            *rate = (if (square_error * (280 - quantizer) as i64 >> 16 - 9) < 2147483647 as i64 {
                square_error * (280 - quantizer) as i64 >> 16 - 9
            } else {
                2147483647 as i64
            }) as i32;
        } else {
            *rate = 0;
        }
        if cfg!(debug_assertions) as i32 != 0 && !(*rate >= 0) {
            crate::platform::ferrisma_assert_fail(
                b"*rate >= 0\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/model_rd.h\0" as *const u8 as *const core::ffi::c_char,
                150 as u32,
                (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(
                    *b"model_rd_from_sse\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        *dist = square_error * quantizer as i64 >> 8;
    } else {
        av1_model_rd_from_var_lapndz(
            sse,
            num_pels_log2_lookup[plane_bsize as usize] as u32,
            (*((*p).dequant_QTX).offset(1) as i32 >> dequant_shift) as u32,
            rate,
            dist,
        );
    }
    *dist <<= 4;
}
#[inline]
unsafe extern "C-unwind" fn model_rd_with_curvfit(
    cpi: *const AV1_COMP,
    x: *const MACROBLOCK,
    plane_bsize: BLOCK_SIZE,
    plane: i32,
    sse: i64,
    num_samples: i32,
    rate: *mut i32,
    dist: *mut i64,
) {
    let xd: *const MACROBLOCKD = &(*x).e_mbd;
    let p: *const macroblock_plane =
        &*((*x).plane).as_ptr().offset(plane as isize) as *const macroblock_plane;
    let dequant_shift: i32 = if is_cur_buf_hbd(xd) != 0 {
        (*xd).bd - 5
    } else {
        3
    };
    let qstep: i32 = if *((*p).dequant_QTX).offset(1) as i32 >> dequant_shift > 1 {
        *((*p).dequant_QTX).offset(1) as i32 >> dequant_shift
    } else {
        1
    };
    if sse == 0 as i64 {
        if !rate.is_null() {
            *rate = 0;
        }
        if !dist.is_null() {
            *dist = 0 as i64;
        }
        return;
    }
    let sse_norm: f64 = sse as f64 / num_samples as f64;
    let qstepsqr: f64 = qstep as f64 * qstep as f64;
    let xqr: f64 = log2(sse_norm / qstepsqr) as f64;
    let mut rate_dist_f: [f64; 2] = [0.; 2];
    av1_model_rd_curvfit(plane_bsize, sse_norm, xqr, rate_dist_f.as_mut_ptr());
    let dist_f: f64 = rate_dist_f[1] * sse_norm;
    let mut rate_i: i32 = ((if 0.0f64 > rate_dist_f[0] * num_samples as f64 {
        0.0f64
    } else {
        rate_dist_f[0] * num_samples as f64
    }) + 0.5f64) as i32;
    let mut dist_i: i64 = ((if 0.0f64 > dist_f * num_samples as f64 {
        0.0f64
    } else {
        dist_f * num_samples as f64
    }) + 0.5f64) as i64;
    if rate_i == 0 {
        dist_i = sse << 4;
    } else if (rate_i as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64 >> 9)
        + dist_i * (1 << RDDIV_BITS) as i64
        >= (0 as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64 >> 9)
            + (sse << 4) * (1 << RDDIV_BITS) as i64
    {
        rate_i = 0;
        dist_i = sse << 4;
    }
    if !rate.is_null() {
        *rate = rate_i;
    }
    if !dist.is_null() {
        *dist = dist_i;
    }
}
#[inline]
unsafe extern "C-unwind" fn model_rd_for_sb(
    cpi: *const AV1_COMP,
    bsize: BLOCK_SIZE,
    x: *mut MACROBLOCK,
    xd: *mut MACROBLOCKD,
    plane_from: i32,
    plane_to: i32,
    out_rate_sum: *mut i32,
    out_dist_sum: *mut i64,
    skip_txfm_sb: *mut u8,
    skip_sse_sb: *mut i64,
    plane_rate: *mut i32,
    plane_sse: *mut i64,
    plane_dist: *mut i64,
) {
    let mut plane: i32 = 0;
    let ref_0: i32 = (**((*xd).mi).offset(0)).ref_frame[0] as i32;
    let mut rate_sum: i64 = 0 as i64;
    let mut dist_sum: i64 = 0 as i64;
    let mut total_sse: i64 = 0 as i64;
    if cfg!(debug_assertions) as i32 != 0 && !((bsize as i32) < BLOCK_SIZES_ALL as i32) {
        crate::platform::ferrisma_assert_fail(
            b"bsize < BLOCK_SIZES_ALL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/model_rd.h\0" as *const u8 as *const core::ffi::c_char,
            219 as u32,
            (::core::mem::transmute::<[u8; 16], [core::ffi::c_char; 16]>(*b"model_rd_for_sb\0"))
                .as_ptr(),
        );
    } else {
    };
    plane = plane_from;
    while plane <= plane_to {
        if plane != 0 && !(*xd).is_chroma_ref {
            break;
        }
        let p: *mut macroblock_plane =
            &raw mut *((*x).plane).as_mut_ptr().offset(plane as isize) as *mut macroblock_plane;
        let pd: *mut macroblockd_plane =
            &raw mut *((*xd).plane).as_mut_ptr().offset(plane as isize) as *mut macroblockd_plane;
        let plane_bsize: BLOCK_SIZE =
            get_plane_block_size(bsize, (*pd).subsampling_x, (*pd).subsampling_y) as BLOCK_SIZE;
        if cfg!(debug_assertions) as i32 != 0 && !((plane_bsize as i32) < BLOCK_SIZES_ALL as i32) {
            crate::platform::ferrisma_assert_fail(
                b"plane_bsize < BLOCK_SIZES_ALL\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/model_rd.h\0" as *const u8 as *const core::ffi::c_char,
                227 as u32,
                (::core::mem::transmute::<[u8; 16], [core::ffi::c_char; 16]>(
                    *b"model_rd_for_sb\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        let bw: i32 = block_size_wide[plane_bsize as usize] as i32;
        let bh: i32 = block_size_high[plane_bsize as usize] as i32;
        let mut sse: i64 = 0;
        let mut rate: i32 = 0;
        let mut dist: i64 = 0;
        sse = calculate_sse(xd, p, pd, bw, bh);
        model_rd_from_sse(
            cpi,
            x,
            plane_bsize,
            plane,
            sse,
            bw * bh,
            &raw mut rate,
            &raw mut dist,
        );
        if plane == 0 {
            (*x).pred_sse[ref_0 as usize] = (if sse
                < (2147483647 as u32)
                    .wrapping_mul(2 as u32)
                    .wrapping_add(1 as u32) as i64
            {
                sse
            } else {
                (2147483647 as u32)
                    .wrapping_mul(2 as u32)
                    .wrapping_add(1 as u32) as i64
            }) as u32;
        }
        total_sse += sse;
        rate_sum += rate as i64;
        dist_sum += dist;
        if !plane_rate.is_null() {
            *plane_rate.offset(plane as isize) = rate;
        }
        if !plane_sse.is_null() {
            *plane_sse.offset(plane as isize) = sse;
        }
        if !plane_dist.is_null() {
            *plane_dist.offset(plane as isize) = dist;
        }
        if cfg!(debug_assertions) as i32 != 0 && !(rate_sum >= 0 as i64) {
            crate::platform::ferrisma_assert_fail(
                b"rate_sum >= 0\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/model_rd.h\0" as *const u8 as *const core::ffi::c_char,
                246 as u32,
                (::core::mem::transmute::<[u8; 16], [core::ffi::c_char; 16]>(
                    *b"model_rd_for_sb\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        plane += 1;
    }
    if !skip_txfm_sb.is_null() {
        *skip_txfm_sb = (total_sse == 0 as i64) as i32 as u8;
    }
    if !skip_sse_sb.is_null() {
        *skip_sse_sb = total_sse << 4;
    }
    rate_sum = if rate_sum < 2147483647 as i64 {
        rate_sum
    } else {
        2147483647 as i64
    };
    *out_rate_sum = rate_sum as i32;
    *out_dist_sum = dist_sum;
}
#[inline]
unsafe extern "C-unwind" fn model_rd_for_sb_with_curvfit(
    cpi: *const AV1_COMP,
    bsize: BLOCK_SIZE,
    x: *mut MACROBLOCK,
    xd: *mut MACROBLOCKD,
    plane_from: i32,
    plane_to: i32,
    out_rate_sum: *mut i32,
    out_dist_sum: *mut i64,
    skip_txfm_sb: *mut u8,
    skip_sse_sb: *mut i64,
    plane_rate: *mut i32,
    plane_sse: *mut i64,
    plane_dist: *mut i64,
) {
    let ref_0: i32 = (**((*xd).mi).offset(0)).ref_frame[0] as i32;
    let mut rate_sum: i64 = 0 as i64;
    let mut dist_sum: i64 = 0 as i64;
    let mut total_sse: i64 = 0 as i64;
    let mut plane: i32 = plane_from;
    while plane <= plane_to {
        if plane != 0 && !(*xd).is_chroma_ref {
            break;
        }
        let pd: *mut macroblockd_plane =
            &raw mut *((*xd).plane).as_mut_ptr().offset(plane as isize) as *mut macroblockd_plane;
        let plane_bsize: BLOCK_SIZE =
            get_plane_block_size(bsize, (*pd).subsampling_x, (*pd).subsampling_y) as BLOCK_SIZE;
        let mut dist: i64 = 0;
        let mut sse: i64 = 0;
        let mut rate: i32 = 0;
        let mut bw: i32 = 0;
        let mut bh: i32 = 0;
        let p: *const macroblock_plane =
            &raw mut *((*x).plane).as_mut_ptr().offset(plane as isize) as *mut macroblock_plane;
        let block_width: i32 = block_size_wide[plane_bsize as usize] as i32;
        let block_height: i32 = block_size_high[plane_bsize as usize] as i32;
        get_visible_dimensions(
            x,
            plane,
            plane_bsize,
            0,
            0,
            block_width,
            block_height,
            1 != 0,
            &raw mut bw,
            &raw mut bh,
        );
        sse = pixel_dist_visible_only(
            cpi,
            x,
            (*p).src.buf,
            (*p).src.stride,
            (*pd).dst.buf,
            (*pd).dst.stride,
            plane_bsize,
            block_height,
            block_width,
            bh,
            bw,
        ) as i64;
        model_rd_with_curvfit(
            cpi,
            x,
            plane_bsize,
            plane,
            sse,
            bw * bh,
            &raw mut rate,
            &raw mut dist,
        );
        if plane == 0 {
            (*x).pred_sse[ref_0 as usize] = (if sse
                < (2147483647 as u32)
                    .wrapping_mul(2 as u32)
                    .wrapping_add(1 as u32) as i64
            {
                sse
            } else {
                (2147483647 as u32)
                    .wrapping_mul(2 as u32)
                    .wrapping_add(1 as u32) as i64
            }) as u32;
        }
        total_sse += sse;
        rate_sum += rate as i64;
        dist_sum += dist;
        if !plane_rate.is_null() {
            *plane_rate.offset(plane as isize) = rate;
        }
        if !plane_sse.is_null() {
            *plane_sse.offset(plane as isize) = sse;
        }
        if !plane_dist.is_null() {
            *plane_dist.offset(plane as isize) = dist;
        }
        plane += 1;
    }
    if !skip_txfm_sb.is_null() {
        *skip_txfm_sb = (rate_sum == 0 as i64) as i32 as u8;
    }
    if !skip_sse_sb.is_null() {
        *skip_sse_sb = total_sse << 4;
    }
    *out_rate_sum = rate_sum as i32;
    *out_dist_sum = dist_sum;
}
static model_rd_sb_fn: [model_rd_for_sb_type; 2] =
    [Some(model_rd_for_sb), Some(model_rd_for_sb_with_curvfit)];
static model_rd_sse_fn: [model_rd_from_sse_type; 2] =
    [Some(model_rd_from_sse), Some(model_rd_with_curvfit)];
static num_comp_mode_skip_cand: [i32; 3] = [5, 4, 2];
#[inline]
unsafe extern "C-unwind" fn is_comp_rd_match(
    cpi: *const AV1_COMP,
    x: *const MACROBLOCK,
    st: *const COMP_RD_STATS,
    mi: *const MB_MODE_INFO,
    comp_rate: *mut i32,
    comp_dist: *mut i64,
    comp_model_rate: *mut i32,
    comp_model_dist: *mut i64,
    comp_rs2: *mut i32,
) -> i32 {
    if (*st).filter.as_int != (*mi).interp_filters.as_int {
        return 0;
    }
    let xd: *const MACROBLOCKD = &(*x).e_mbd;
    let mut i: i32 = 0;
    while i < 2 {
        if (*st).ref_frames[i as usize] as i32 != (*mi).ref_frame[i as usize] as i32
            || (*st).mv[i as usize].as_int != (*mi).mv[i as usize].as_int
        {
            return 0;
        }
        let wm: *const WarpedMotionParams = &*((*xd).global_motion)
            .offset(*((*mi).ref_frame).as_ptr().offset(i as isize) as isize)
            as *const WarpedMotionParams;
        if is_global_mv_block(mi, (*wm).wmtype) != (*st).is_global[i as usize] {
            return 0;
        }
        i += 1;
    }
    let mut reuse_data: [i32; 4] = [1, 1, 0, 0];
    if have_newmv_in_inter_mode((*mi).mode) == 0 && have_newmv_in_inter_mode((*st).mode) == 0
        || (*cpi).sf.inter_sf.disable_interinter_wedge_newmv_search != 0
    {
        reuse_data[COMPOUND_WEDGE as i32 as usize] = 1;
    }
    if (*cpi).sf.inter_sf.enable_fast_compound_mode_search != 0
        || have_newmv_in_inter_mode((*mi).mode) == 0 && have_newmv_in_inter_mode((*st).mode) == 0
    {
        reuse_data[COMPOUND_DIFFWTD as i32 as usize] = 1;
    }
    let mut comp_type: i32 = COMPOUND_AVERAGE as i32;
    while comp_type < COMPOUND_TYPES as i32 {
        if reuse_data[comp_type as usize] != 0 {
            *comp_rate.offset(comp_type as isize) = (*st).rate[comp_type as usize];
            *comp_dist.offset(comp_type as isize) = (*st).dist[comp_type as usize];
            *comp_model_rate.offset(comp_type as isize) = (*st).model_rate[comp_type as usize];
            *comp_model_dist.offset(comp_type as isize) = (*st).model_dist[comp_type as usize];
            *comp_rs2.offset(comp_type as isize) = (*st).comp_rs2[comp_type as usize];
        }
        comp_type += 1;
    }
    return 1;
}
#[inline]
unsafe extern "C-unwind" fn find_comp_rd_in_stats(
    cpi: *const AV1_COMP,
    x: *const MACROBLOCK,
    mbmi: *const MB_MODE_INFO,
    comp_rate: *mut i32,
    comp_dist: *mut i64,
    comp_model_rate: *mut i32,
    comp_model_dist: *mut i64,
    comp_rs2: *mut i32,
    match_index: *mut i32,
) -> i32 {
    let mut j: i32 = 0;
    while j < (*x).comp_rd_stats_idx {
        if is_comp_rd_match(
            cpi,
            x,
            &*((*x).comp_rd_stats).as_ptr().offset(j as isize),
            mbmi,
            comp_rate,
            comp_dist,
            comp_model_rate,
            comp_model_dist,
            comp_rs2,
        ) != 0
        {
            *match_index = j;
            return 1;
        }
        j += 1;
    }
    return 0;
}
#[inline]
unsafe extern "C-unwind" fn enable_wedge_search(
    x: *mut MACROBLOCK,
    disable_wedge_var_thresh: u32,
) -> bool {
    return (*x).source_variance > disable_wedge_var_thresh;
}
#[inline]
unsafe extern "C-unwind" fn enable_wedge_interinter_search(
    x: *mut MACROBLOCK,
    cpi: *const AV1_COMP,
) -> bool {
    return enable_wedge_search(x, (*cpi).sf.inter_sf.disable_interinter_wedge_var_thresh) as i32
        != 0
        && (*cpi).oxcf.comp_type_cfg.enable_interinter_wedge as i32 != 0;
}
#[inline]
unsafe extern "C-unwind" fn enable_wedge_interintra_search(
    x: *mut MACROBLOCK,
    cpi: *const AV1_COMP,
) -> bool {
    return enable_wedge_search(x, (*cpi).sf.inter_sf.disable_interintra_wedge_var_thresh) as i32
        != 0
        && (*cpi).oxcf.comp_type_cfg.enable_interintra_wedge as i32 != 0;
}
unsafe extern "C-unwind" fn estimate_wedge_sign(
    cpi: *const AV1_COMP,
    x: *const MACROBLOCK,
    bsize: BLOCK_SIZE,
    mut pred0: *const u8,
    stride0: i32,
    mut pred1: *const u8,
    stride1: i32,
) -> i8 {
    static split_qtr: [BLOCK_SIZE; 22] = [
        BLOCK_INVALID,
        BLOCK_INVALID,
        BLOCK_INVALID,
        BLOCK_4X4,
        BLOCK_4X8,
        BLOCK_8X4,
        BLOCK_8X8,
        BLOCK_8X16,
        BLOCK_16X8,
        BLOCK_16X16,
        BLOCK_16X32,
        BLOCK_32X16,
        BLOCK_32X32,
        BLOCK_32X64,
        BLOCK_64X32,
        BLOCK_64X64,
        BLOCK_INVALID,
        BLOCK_INVALID,
        BLOCK_4X16,
        BLOCK_16X4,
        BLOCK_8X32,
        BLOCK_32X8,
    ];
    let p: *const macroblock_plane = &*((*x).plane).as_ptr().offset(0) as *const macroblock_plane;
    let src: *const u8 = (*p).src.buf;
    let src_stride: i32 = (*p).src.stride;
    let bw: i32 = block_size_wide[bsize as usize] as i32;
    let bh: i32 = block_size_high[bsize as usize] as i32;
    let bw_by2: i32 = bw >> 1;
    let bh_by2: i32 = bh >> 1;
    let mut esq: [[u32; 2]; 2] = [[0; 2]; 2];
    let mut tl: i64 = 0;
    let mut br: i64 = 0;
    let f_index: BLOCK_SIZE = split_qtr[bsize as usize];
    if cfg!(debug_assertions) as i32 != 0 && !(f_index as i32 != BLOCK_INVALID as i32) {
        crate::platform::ferrisma_assert_fail(
            b"f_index != BLOCK_INVALID\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/compound_type.c\0" as *const u8 as *const core::ffi::c_char,
            159 as u32,
            (::core::mem::transmute::<[u8; 20], [core::ffi::c_char; 20]>(
                *b"estimate_wedge_sign\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if is_cur_buf_hbd(&(*x).e_mbd) != 0 {
        pred0 = (pred0 as usize >> 1) as *mut u8;
        pred1 = (pred1 as usize >> 1) as *mut u8;
    }
    ((*(*cpi).ppi).fn_ptr[f_index as usize].vf).expect("non-null function pointer")(
        src,
        src_stride,
        pred0,
        stride0,
        &raw mut *(*esq.as_mut_ptr().offset(0)).as_mut_ptr().offset(0),
    );
    ((*(*cpi).ppi).fn_ptr[f_index as usize].vf).expect("non-null function pointer")(
        src.offset((bh_by2 * src_stride) as isize)
            .offset(bw_by2 as isize),
        src_stride,
        pred0
            .offset((bh_by2 * stride0) as isize)
            .offset(bw_by2 as isize),
        stride0,
        &raw mut *(*esq.as_mut_ptr().offset(0)).as_mut_ptr().offset(1),
    );
    ((*(*cpi).ppi).fn_ptr[f_index as usize].vf).expect("non-null function pointer")(
        src,
        src_stride,
        pred1,
        stride1,
        &raw mut *(*esq.as_mut_ptr().offset(1)).as_mut_ptr().offset(0),
    );
    ((*(*cpi).ppi).fn_ptr[f_index as usize].vf).expect("non-null function pointer")(
        src.offset((bh_by2 * src_stride) as isize)
            .offset(bw_by2 as isize),
        src_stride,
        pred1
            .offset((bh_by2 * stride1) as isize)
            .offset(bw_by2 as isize),
        stride0,
        &raw mut *(*esq.as_mut_ptr().offset(1)).as_mut_ptr().offset(1),
    );
    tl = esq[0][0] as i64 - esq[1][0] as i64;
    br = esq[1][1] as i64 - esq[0][1] as i64;
    return (tl + br > 0 as i64) as i32 as i8;
}
unsafe extern "C-unwind" fn pick_wedge(
    cpi: *const AV1_COMP,
    x: *const MACROBLOCK,
    bsize: BLOCK_SIZE,
    p0: *const u8,
    residual1: *const i16,
    diff10: *const i16,
    best_wedge_sign: *mut i8,
    best_wedge_index: *mut i8,
    best_sse: *mut u64,
) -> i64 {
    let xd: *const MACROBLOCKD = &(*x).e_mbd;
    let src: *const buf_2d = &(*((*x).plane).as_ptr().offset(0)).src;
    let bw: i32 = block_size_wide[bsize as usize] as i32;
    let bh: i32 = block_size_high[bsize as usize] as i32;
    let N: i32 = bw * bh;
    if cfg!(debug_assertions) as i32 != 0 && !(N >= 64) {
        crate::platform::ferrisma_assert_fail(
            b"N >= 64\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/compound_type.c\0" as *const u8 as *const core::ffi::c_char,
            200 as u32,
            (::core::mem::transmute::<[u8; 11], [core::ffi::c_char; 11]>(*b"pick_wedge\0"))
                .as_ptr(),
        );
    } else {
    };
    let mut rate: i32 = 0;
    let mut dist: i64 = 0;
    let mut rd: i64 = 0;
    let mut best_rd: i64 = i64::MAX as i64;
    let mut wedge_index: i8 = 0;
    let mut wedge_sign: i8 = 0;
    let wedge_types: i8 = get_wedge_types_lookup(bsize) as i8;
    let mut mask: *const u8 = 0 as *const u8;
    let mut sse: u64 = 0;
    let hbd: i32 = is_cur_buf_hbd(xd) as i32;
    let bd_round: i32 = if hbd != 0 { ((*xd).bd - 8) * 2 } else { 0 };
    let mut residual0: crate::platform::Aligned32<[i16; 16384]> =
        crate::platform::Aligned32([0; 16384]);
    if hbd != 0 {
        aom_highbd_subtract_block.expect("non-null function pointer")(
            bh,
            bw,
            residual0.0.as_mut_ptr(),
            bw as isize,
            (*src).buf,
            (*src).stride as isize,
            (p0 as usize >> 1) as *mut u8,
            bw as isize,
        );
    } else {
        aom_subtract_block.expect("non-null function pointer")(
            bh,
            bw,
            residual0.0.as_mut_ptr(),
            bw as isize,
            (*src).buf,
            (*src).stride as isize,
            p0,
            bw as isize,
        );
    }
    let sign_limit: i64 = (aom_sum_squares_i16.expect("non-null function pointer")(
        residual0.0.as_mut_ptr(),
        N as u32,
    ) as i64
        - aom_sum_squares_i16.expect("non-null function pointer")(residual1, N as u32) as i64)
        * (1 << WEDGE_WEIGHT_BITS) as i64
        / 2 as i64;
    let ds: *mut i16 = residual0.0.as_mut_ptr();
    av1_wedge_compute_delta_squares_c(ds, residual0.0.as_mut_ptr(), residual1, N);
    wedge_index = 0 as i8;
    while (wedge_index as i32) < wedge_types as i32 {
        mask = av1_get_contiguous_soft_mask(wedge_index, 0 as i8, bsize);
        wedge_sign = av1_wedge_sign_from_residuals_c(ds, mask, N, sign_limit);
        mask = av1_get_contiguous_soft_mask(wedge_index, wedge_sign, bsize);
        sse = av1_wedge_sse_from_residuals_c(residual1, diff10, mask, N);
        sse = sse.wrapping_add((1 << bd_round >> 1) as u64) >> bd_round;
        (model_rd_sse_fn[MODELRD_TYPE_MASKED_COMPOUND as usize])
            .expect("non-null function pointer")(
            cpi,
            x,
            bsize,
            0,
            sse as i64,
            N,
            &raw mut rate,
            &raw mut dist,
        );
        rate += (*x).mode_costs.wedge_idx_cost[bsize as usize][wedge_index as usize];
        rd = (rate as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64 >> 9)
            + dist * (1 << RDDIV_BITS) as i64;
        if rd < best_rd {
            *best_wedge_index = wedge_index;
            *best_wedge_sign = wedge_sign;
            best_rd = rd;
            *best_sse = sse;
        }
        wedge_index += 1;
    }
    return best_rd
        - (((*x).mode_costs.wedge_idx_cost[bsize as usize][*best_wedge_index as usize] as i64
            * (*x).rdmult as i64
            + (1 << 9 >> 1) as i64
            >> 9)
            + (0 * (1 << RDDIV_BITS)) as i64);
}
unsafe extern "C-unwind" fn pick_wedge_fixed_sign(
    cpi: *const AV1_COMP,
    x: *const MACROBLOCK,
    bsize: BLOCK_SIZE,
    residual1: *const i16,
    diff10: *const i16,
    wedge_sign: i8,
    best_wedge_index: *mut i8,
    best_sse: *mut u64,
) -> i64 {
    let xd: *const MACROBLOCKD = &(*x).e_mbd;
    let bw: i32 = block_size_wide[bsize as usize] as i32;
    let bh: i32 = block_size_high[bsize as usize] as i32;
    let N: i32 = bw * bh;
    if cfg!(debug_assertions) as i32 != 0 && !(N >= 64) {
        crate::platform::ferrisma_assert_fail(
            b"N >= 64\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/compound_type.c\0" as *const u8 as *const core::ffi::c_char,
            271 as u32,
            (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                *b"pick_wedge_fixed_sign\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let mut rate: i32 = 0;
    let mut dist: i64 = 0;
    let mut rd: i64 = 0;
    let mut best_rd: i64 = i64::MAX as i64;
    let mut wedge_index: i8 = 0;
    let wedge_types: i8 = get_wedge_types_lookup(bsize) as i8;
    let mut mask: *const u8 = 0 as *const u8;
    let mut sse: u64 = 0;
    let hbd: i32 = is_cur_buf_hbd(xd) as i32;
    let bd_round: i32 = if hbd != 0 { ((*xd).bd - 8) * 2 } else { 0 };
    wedge_index = 0 as i8;
    while (wedge_index as i32) < wedge_types as i32 {
        mask = av1_get_contiguous_soft_mask(wedge_index, wedge_sign, bsize);
        sse = av1_wedge_sse_from_residuals_c(residual1, diff10, mask, N);
        sse = sse.wrapping_add((1 << bd_round >> 1) as u64) >> bd_round;
        (model_rd_sse_fn[MODELRD_TYPE_MASKED_COMPOUND as usize])
            .expect("non-null function pointer")(
            cpi,
            x,
            bsize,
            0,
            sse as i64,
            N,
            &raw mut rate,
            &raw mut dist,
        );
        rate += (*x).mode_costs.wedge_idx_cost[bsize as usize][wedge_index as usize];
        rd = (rate as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64 >> 9)
            + dist * (1 << RDDIV_BITS) as i64;
        if rd < best_rd {
            *best_wedge_index = wedge_index;
            best_rd = rd;
            *best_sse = sse;
        }
        wedge_index += 1;
    }
    return best_rd
        - (((*x).mode_costs.wedge_idx_cost[bsize as usize][*best_wedge_index as usize] as i64
            * (*x).rdmult as i64
            + (1 << 9 >> 1) as i64
            >> 9)
            + (0 * (1 << RDDIV_BITS)) as i64);
}
unsafe extern "C-unwind" fn pick_interinter_wedge(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    bsize: BLOCK_SIZE,
    p0: *const u8,
    p1: *const u8,
    residual1: *const i16,
    diff10: *const i16,
    best_sse: *mut u64,
) -> i64 {
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let mbmi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    let bw: i32 = block_size_wide[bsize as usize] as i32;
    let mut rd: i64 = 0;
    let mut wedge_index: i8 = -1 as i8;
    let mut wedge_sign: i8 = 0 as i8;
    if cfg!(debug_assertions) as i32 != 0
        && is_interinter_compound_used(COMPOUND_WEDGE as i32 as COMPOUND_TYPE, bsize) == 0
    {
        crate::platform::ferrisma_assert_fail(
            b"is_interinter_compound_used(COMPOUND_WEDGE, bsize)\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/compound_type.c\0" as *const u8 as *const core::ffi::c_char,
            315 as u32,
            (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                *b"pick_interinter_wedge\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && (*(*cpi).common.seq_params).enable_masked_compound == 0
    {
        crate::platform::ferrisma_assert_fail(
            b"cpi->common.seq_params->enable_masked_compound\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/compound_type.c\0" as *const u8 as *const core::ffi::c_char,
            316 as u32,
            (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                *b"pick_interinter_wedge\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if (*cpi).sf.inter_sf.fast_wedge_sign_estimate != 0 {
        wedge_sign = estimate_wedge_sign(cpi, x, bsize, p0, bw, p1, bw);
        rd = pick_wedge_fixed_sign(
            cpi,
            x,
            bsize,
            residual1,
            diff10,
            wedge_sign,
            &raw mut wedge_index,
            best_sse,
        );
    } else {
        rd = pick_wedge(
            cpi,
            x,
            bsize,
            p0,
            residual1,
            diff10,
            &raw mut wedge_sign,
            &raw mut wedge_index,
            best_sse,
        );
    }
    (*mbmi).interinter_comp.wedge_sign = wedge_sign;
    (*mbmi).interinter_comp.wedge_index = wedge_index;
    return rd;
}
unsafe extern "C-unwind" fn pick_interinter_seg(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    bsize: BLOCK_SIZE,
    p0: *const u8,
    p1: *const u8,
    residual1: *const i16,
    diff10: *const i16,
    best_sse: *mut u64,
) -> i64 {
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let mbmi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    let bw: i32 = block_size_wide[bsize as usize] as i32;
    let bh: i32 = block_size_high[bsize as usize] as i32;
    let N: i32 = 1 << num_pels_log2_lookup[bsize as usize] as i32;
    let mut rate: i32 = 0;
    let mut dist: i64 = 0;
    let mut cur_mask_type: DIFFWTD_MASK_TYPE = 0;
    let mut best_rd: i64 = i64::MAX as i64;
    let mut best_mask_type: DIFFWTD_MASK_TYPE = 0 as DIFFWTD_MASK_TYPE;
    let hbd: i32 = is_cur_buf_hbd(xd) as i32;
    let bd_round: i32 = if hbd != 0 { ((*xd).bd - 8) * 2 } else { 0 };
    let mut seg_mask: crate::platform::Aligned16<[u8; 32768]> =
        crate::platform::Aligned16([0; 32768]);
    let tmp_mask: [*mut u8; 2] = [(*xd).seg_mask, seg_mask.0.as_mut_ptr()];
    cur_mask_type = 0 as DIFFWTD_MASK_TYPE;
    while (cur_mask_type as i32) < DIFFWTD_MASK_TYPES as i32 {
        if hbd != 0 {
            av1_build_compound_diffwtd_mask_highbd_c(
                tmp_mask[cur_mask_type as usize],
                cur_mask_type,
                (p0 as usize >> 1) as *mut u8,
                bw,
                (p1 as usize >> 1) as *mut u8,
                bw,
                bh,
                bw,
                (*xd).bd,
            );
        } else {
            av1_build_compound_diffwtd_mask_c(
                tmp_mask[cur_mask_type as usize],
                cur_mask_type,
                p0,
                bw,
                p1,
                bw,
                bh,
                bw,
            );
        }
        let mut sse: u64 =
            av1_wedge_sse_from_residuals_c(residual1, diff10, tmp_mask[cur_mask_type as usize], N);
        sse = sse.wrapping_add((1 << bd_round >> 1) as u64) >> bd_round;
        (model_rd_sse_fn[MODELRD_TYPE_MASKED_COMPOUND as usize])
            .expect("non-null function pointer")(
            cpi,
            x,
            bsize,
            0,
            sse as i64,
            N,
            &raw mut rate,
            &raw mut dist,
        );
        let rd0: i64 = (rate as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64 >> 9)
            + dist * (1 << RDDIV_BITS) as i64;
        if rd0 < best_rd {
            best_mask_type = cur_mask_type;
            best_rd = rd0;
            *best_sse = sse;
        }
        cur_mask_type = cur_mask_type.wrapping_add(1);
    }
    (*mbmi).interinter_comp.mask_type = best_mask_type;
    if best_mask_type as i32 == DIFFWTD_38_INV as i32 {
        memcpy(
            (*xd).seg_mask as *mut core::ffi::c_void,
            seg_mask.0.as_mut_ptr() as *const core::ffi::c_void,
            (N * 2) as usize,
        );
    }
    return best_rd;
}
unsafe extern "C-unwind" fn pick_interintra_wedge(
    cpi: *const AV1_COMP,
    x: *const MACROBLOCK,
    bsize: BLOCK_SIZE,
    p0: *const u8,
    p1: *const u8,
) -> i64 {
    let xd: *const MACROBLOCKD = &(*x).e_mbd;
    let mbmi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    if cfg!(debug_assertions) as i32 != 0 && av1_is_wedge_used(bsize) == 0 {
        crate::platform::ferrisma_assert_fail(
            b"av1_is_wedge_used(bsize)\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/compound_type.c\0" as *const u8 as *const core::ffi::c_char,
            399 as u32,
            (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                *b"pick_interintra_wedge\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0
        && (*(*cpi).common.seq_params).enable_interintra_compound == 0
    {
        crate::platform::ferrisma_assert_fail(
            b"cpi->common.seq_params->enable_interintra_compound\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/compound_type.c\0" as *const u8 as *const core::ffi::c_char,
            400 as u32,
            (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                *b"pick_interintra_wedge\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let src: *const buf_2d = &(*((*x).plane).as_ptr().offset(0)).src;
    let bw: i32 = block_size_wide[bsize as usize] as i32;
    let bh: i32 = block_size_high[bsize as usize] as i32;
    let mut residual1: crate::platform::Aligned32<[i16; 16384]> =
        crate::platform::Aligned32([0; 16384]);
    let mut diff10: crate::platform::Aligned32<[i16; 16384]> =
        crate::platform::Aligned32([0; 16384]);
    if is_cur_buf_hbd(xd) != 0 {
        aom_highbd_subtract_block.expect("non-null function pointer")(
            bh,
            bw,
            residual1.0.as_mut_ptr(),
            bw as isize,
            (*src).buf,
            (*src).stride as isize,
            (p1 as usize >> 1) as *mut u8,
            bw as isize,
        );
        aom_highbd_subtract_block.expect("non-null function pointer")(
            bh,
            bw,
            diff10.0.as_mut_ptr(),
            bw as isize,
            (p1 as usize >> 1) as *mut u8,
            bw as isize,
            (p0 as usize >> 1) as *mut u8,
            bw as isize,
        );
    } else {
        aom_subtract_block.expect("non-null function pointer")(
            bh,
            bw,
            residual1.0.as_mut_ptr(),
            bw as isize,
            (*src).buf,
            (*src).stride as isize,
            p1,
            bw as isize,
        );
        aom_subtract_block.expect("non-null function pointer")(
            bh,
            bw,
            diff10.0.as_mut_ptr(),
            bw as isize,
            p1,
            bw as isize,
            p0,
            bw as isize,
        );
    }
    let mut wedge_index: i8 = -1 as i8;
    let mut sse: u64 = 0;
    let rd: i64 = pick_wedge_fixed_sign(
        cpi,
        x,
        bsize,
        residual1.0.as_mut_ptr(),
        diff10.0.as_mut_ptr(),
        0 as i8,
        &raw mut wedge_index,
        &raw mut sse,
    );
    (*mbmi).interintra_wedge_index = wedge_index;
    return rd;
}
#[inline]
unsafe extern "C-unwind" fn get_inter_predictors_masked_compound(
    x: *mut MACROBLOCK,
    bsize: BLOCK_SIZE,
    preds0: *mut *mut u8,
    preds1: *mut *mut u8,
    residual1: *mut i16,
    diff10: *mut i16,
    strides: *mut i32,
) {
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let bw: i32 = block_size_wide[bsize as usize] as i32;
    let bh: i32 = block_size_high[bsize as usize] as i32;
    av1_build_inter_predictors_for_planes_single_buf(
        xd,
        bsize,
        0,
        0,
        0,
        preds0 as *mut *mut u8,
        strides as *mut i32,
    );
    av1_build_inter_predictors_for_planes_single_buf(
        xd,
        bsize,
        0,
        0,
        1,
        preds1 as *mut *mut u8,
        strides as *mut i32,
    );
    let src: *const buf_2d = &raw mut (*((*x).plane).as_mut_ptr().offset(0)).src;
    if is_cur_buf_hbd(xd) != 0 {
        aom_highbd_subtract_block.expect("non-null function pointer")(
            bh,
            bw,
            residual1,
            bw as isize,
            (*src).buf,
            (*src).stride as isize,
            (*preds1 as usize >> 1) as *mut u8,
            bw as isize,
        );
        aom_highbd_subtract_block.expect("non-null function pointer")(
            bh,
            bw,
            diff10,
            bw as isize,
            (*preds1 as usize >> 1) as *mut u8,
            bw as isize,
            (*preds0 as usize >> 1) as *mut u8,
            bw as isize,
        );
    } else {
        aom_subtract_block.expect("non-null function pointer")(
            bh,
            bw,
            residual1,
            bw as isize,
            (*src).buf,
            (*src).stride as isize,
            *preds1,
            bw as isize,
        );
        aom_subtract_block.expect("non-null function pointer")(
            bh,
            bw,
            diff10,
            bw as isize,
            *preds1,
            bw as isize,
            *preds0,
            bw as isize,
        );
    };
}
#[inline]
unsafe extern "C-unwind" fn compute_best_interintra_mode(
    cpi: *const AV1_COMP,
    mbmi: *mut MB_MODE_INFO,
    xd: *mut MACROBLOCKD,
    x: *mut MACROBLOCK,
    interintra_mode_cost: *const i32,
    orig_dst: *const BUFFER_SET,
    intrapred: *mut u8,
    tmp_buf: *const u8,
    best_interintra_mode: *mut INTERINTRA_MODE,
    best_interintra_rd: *mut i64,
    interintra_mode: INTERINTRA_MODE,
    bsize: BLOCK_SIZE,
) {
    let cm: *const AV1_COMMON = &(*cpi).common;
    let mut rate: i32 = 0;
    let mut skip_txfm_sb: u8 = 0;
    let mut dist: i64 = 0;
    let mut skip_sse_sb: i64 = 0;
    let bw: i32 = block_size_wide[bsize as usize] as i32;
    (*mbmi).interintra_mode = interintra_mode;
    let rmode: i32 = *interintra_mode_cost.offset(interintra_mode as isize);
    av1_build_intra_predictors_for_interintra(cm, xd, bsize, 0, orig_dst, intrapred, bw);
    av1_combine_interintra(xd, bsize, 0, tmp_buf, bw, intrapred, bw);
    (model_rd_sb_fn[MODELRD_TYPE_INTERINTRA as usize]).expect("non-null function pointer")(
        cpi,
        bsize,
        x,
        xd,
        0,
        0,
        &raw mut rate,
        &raw mut dist,
        &raw mut skip_txfm_sb,
        &raw mut skip_sse_sb,
        0 as *mut i32,
        0 as *mut i64,
        0 as *mut i64,
    );
    let rd: i64 = ((rate + rmode) as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64 >> 9)
        + dist * (1 << RDDIV_BITS) as i64;
    if rd < *best_interintra_rd {
        *best_interintra_rd = rd;
        *best_interintra_mode = (*mbmi).interintra_mode;
    }
}
unsafe extern "C-unwind" fn estimate_yrd_for_sb(
    cpi: *const AV1_COMP,
    bs: BLOCK_SIZE,
    x: *mut MACROBLOCK,
    ref_best_rd: i64,
    rd_stats: *mut RD_STATS,
) -> i64 {
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    if ref_best_rd < 0 as i64 {
        return i64::MAX as i64;
    }
    let rd: i64 = av1_estimate_txfm_yrd(
        cpi,
        x,
        rd_stats,
        ref_best_rd,
        bs,
        max_txsize_rect_lookup[bs as usize],
    ) as i64;
    if rd != i64::MAX as i64 {
        let skip_ctx: i32 = av1_get_skip_txfm_context(xd) as i32;
        if (*rd_stats).skip_txfm != 0 {
            let s1: i32 = (*x).mode_costs.skip_txfm_cost[skip_ctx as usize][1];
            (*rd_stats).rate = s1;
        } else {
            let s0: i32 = (*x).mode_costs.skip_txfm_cost[skip_ctx as usize][0];
            (*rd_stats).rate += s0;
        }
    }
    return rd;
}
#[inline]
unsafe extern "C-unwind" fn compute_rd_thresh(
    x: *mut MACROBLOCK,
    total_mode_rate: i32,
    ref_best_rd: i64,
) -> i64 {
    let rd_thresh: i64 = get_rd_thresh_from_best_rd(
        ref_best_rd,
        1 << INTER_INTRA_RD_THRESH_SHIFT,
        INTER_INTRA_RD_THRESH_SCALE,
    ) as i64;
    let mode_rd: i64 = (total_mode_rate as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64 >> 9)
        + (0 * (1 << RDDIV_BITS)) as i64;
    return rd_thresh - mode_rd;
}
#[inline]
unsafe extern "C-unwind" fn compute_best_wedge_interintra(
    cpi: *const AV1_COMP,
    mbmi: *mut MB_MODE_INFO,
    xd: *mut MACROBLOCKD,
    x: *mut MACROBLOCK,
    interintra_mode_cost: *const i32,
    orig_dst: *const BUFFER_SET,
    intrapred_: *mut u8,
    tmp_buf_: *mut u8,
    best_mode: *mut i32,
    best_wedge_index: *mut i32,
    bsize: BLOCK_SIZE,
) -> i64 {
    let cm: *const AV1_COMMON = &(*cpi).common;
    let bw: i32 = block_size_wide[bsize as usize] as i32;
    let mut best_interintra_rd_wedge: i64 = i64::MAX as i64;
    let mut best_total_rd: i64 = i64::MAX as i64;
    let intrapred: *mut u8 = get_buf_by_bd(xd, intrapred_);
    let mut mode: INTERINTRA_MODE = 0 as INTERINTRA_MODE;
    while (mode as i32) < INTERINTRA_MODES as i32 {
        (*mbmi).interintra_mode = mode;
        av1_build_intra_predictors_for_interintra(cm, xd, bsize, 0, orig_dst, intrapred, bw);
        let rd: i64 = pick_interintra_wedge(cpi, x, bsize, intrapred_, tmp_buf_);
        let rate_overhead: i32 = *interintra_mode_cost.offset(mode as isize)
            + (*x).mode_costs.wedge_idx_cost[bsize as usize]
                [(*mbmi).interintra_wedge_index as usize];
        let total_rd: i64 = rd
            + ((rate_overhead as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64 >> 9)
                + (0 * (1 << RDDIV_BITS)) as i64);
        if total_rd < best_total_rd {
            best_total_rd = total_rd;
            best_interintra_rd_wedge = rd;
            *best_mode = (*mbmi).interintra_mode as i32;
            *best_wedge_index = (*mbmi).interintra_wedge_index as i32;
        }
        mode = mode.wrapping_add(1);
    }
    return best_interintra_rd_wedge;
}
unsafe extern "C-unwind" fn handle_smooth_inter_intra_mode(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    bsize: BLOCK_SIZE,
    mbmi: *mut MB_MODE_INFO,
    ref_best_rd: i64,
    rate_mv: *mut i32,
    best_interintra_mode: *mut INTERINTRA_MODE,
    best_rd: *mut i64,
    best_mode_rate: *mut i32,
    orig_dst: *const BUFFER_SET,
    tmp_buf: *mut u8,
    intrapred: *mut u8,
    args: *mut HandleInterModeArgs,
) -> i32 {
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let mode_costs: *const ModeCosts = &raw mut (*x).mode_costs;
    let interintra_mode_cost: *const i32 =
        ((*mode_costs).interintra_mode_cost[size_group_lookup[bsize as usize] as usize]).as_ptr();
    let cm: *const AV1_COMMON = &(*cpi).common;
    let bw: i32 = block_size_wide[bsize as usize] as i32;
    (*mbmi).set_use_wedge_interintra(0 as u8 as u8);
    if (*cpi).sf.inter_sf.reuse_inter_intra_mode == 0
        || *best_interintra_mode as i32 == INTERINTRA_MODES as i32
    {
        let mut best_interintra_rd: i64 = i64::MAX as i64;
        let mut cur_mode: INTERINTRA_MODE = 0 as INTERINTRA_MODE;
        while (cur_mode as i32) < INTERINTRA_MODES as i32 {
            if !((!(*cpi).oxcf.intra_mode_cfg.enable_smooth_intra
                || (*cpi).sf.intra_sf.disable_smooth_intra != 0)
                && cur_mode as i32 == II_SMOOTH_PRED as i32)
            {
                compute_best_interintra_mode(
                    cpi,
                    mbmi,
                    xd,
                    x,
                    interintra_mode_cost,
                    orig_dst,
                    intrapred,
                    tmp_buf,
                    best_interintra_mode,
                    &raw mut best_interintra_rd,
                    cur_mode,
                    bsize,
                );
            }
            cur_mode = cur_mode.wrapping_add(1);
        }
        *((*args).inter_intra_mode).offset((*mbmi).ref_frame[0] as isize) = *best_interintra_mode;
    }
    if cfg!(debug_assertions) as i32 != 0
        && !((*cpi).oxcf.comp_type_cfg.enable_smooth_interintra
            || *best_interintra_mode as i32 != II_SMOOTH_PRED as i32)
    {
        crate::platform::ferrisma_assert_fail(
            b"IMPLIES(!cpi->oxcf.comp_type_cfg.enable_smooth_interintra, *best_interintra_mode != II_SMOOTH_PRED)\0"
                as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/compound_type.c\0" as *const u8
                as *const core::ffi::c_char,
            578 as u32,
            (::core::mem::transmute::<
                [u8; 31],
                [core::ffi::c_char; 31],
            >(*b"handle_smooth_inter_intra_mode\0"))
                .as_ptr(),
        );
    } else {
    };
    let interintra_mode_reuse: bool = (*cpi).sf.inter_sf.reuse_inter_intra_mode != 0
        || *best_interintra_mode as i32 != INTERINTRA_MODES as i32;
    if interintra_mode_reuse as i32 != 0
        || *best_interintra_mode as i32 != INTERINTRA_MODES as i32 - 1
    {
        (*mbmi).interintra_mode = *best_interintra_mode;
        av1_build_intra_predictors_for_interintra(cm, xd, bsize, 0, orig_dst, intrapred, bw);
        av1_combine_interintra(xd, bsize, 0, tmp_buf, bw, intrapred, bw);
    }
    let mut rd_stats: RD_STATS = RD_STATS {
        rate: 0,
        zero_rate: 0,
        dist: 0,
        rdcost: 0,
        sse: 0,
        skip_txfm: 0,
    };
    let is_wedge_used: i32 = av1_is_wedge_used(bsize) as i32;
    let rmode: i32 = *interintra_mode_cost.offset(*best_interintra_mode as isize)
        + (if is_wedge_used != 0 {
            (*mode_costs).wedge_interintra_cost[bsize as usize][0]
        } else {
            0
        });
    let total_mode_rate: i32 = rmode + *rate_mv;
    let rd_thresh: i64 = compute_rd_thresh(x, total_mode_rate, ref_best_rd) as i64;
    let mut rd: i64 = estimate_yrd_for_sb(cpi, bsize, x, rd_thresh, &raw mut rd_stats);
    if rd != i64::MAX as i64 {
        rd = ((total_mode_rate + rd_stats.rate) as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64
            >> 9)
            + rd_stats.dist * (1 << RDDIV_BITS) as i64;
    } else {
        return IGNORE_MODE;
    }
    *best_rd = rd;
    *best_mode_rate = rmode;
    if ref_best_rd < i64::MAX as i64
        && (*best_rd >> INTER_INTRA_RD_THRESH_SHIFT) * INTER_INTRA_RD_THRESH_SCALE as i64
            > ref_best_rd
    {
        return IGNORE_MODE;
    }
    return 0;
}
unsafe extern "C-unwind" fn handle_wedge_inter_intra_mode(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    bsize: BLOCK_SIZE,
    mbmi: *mut MB_MODE_INFO,
    rate_mv: *mut i32,
    best_interintra_mode: *mut INTERINTRA_MODE,
    best_rd: *mut i64,
    orig_dst: *const BUFFER_SET,
    tmp_buf_: *mut u8,
    tmp_buf: *mut u8,
    intrapred_: *mut u8,
    intrapred: *mut u8,
    args: *mut HandleInterModeArgs,
    tmp_rate_mv: *mut i32,
    rate_overhead: *mut i32,
    tmp_mv: *mut int_mv,
    best_rd_no_wedge: i64,
) -> i32 {
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let mode_costs: *const ModeCosts = &raw mut (*x).mode_costs;
    let interintra_mode_cost: *const i32 =
        ((*mode_costs).interintra_mode_cost[size_group_lookup[bsize as usize] as usize]).as_ptr();
    let cm: *const AV1_COMMON = &(*cpi).common;
    let bw: i32 = block_size_wide[bsize as usize] as i32;
    let try_smooth_interintra: i32 = (*cpi).oxcf.comp_type_cfg.enable_smooth_interintra as i32;
    (*mbmi).set_use_wedge_interintra(1 as u8 as u8);
    if (*cpi).sf.inter_sf.fast_interintra_wedge_search == 0 {
        let mut best_mode: i32 = 0;
        let mut best_wedge_index: i32 = 0;
        *best_rd = compute_best_wedge_interintra(
            cpi,
            mbmi,
            xd,
            x,
            interintra_mode_cost,
            orig_dst,
            intrapred_,
            tmp_buf_,
            &raw mut best_mode,
            &raw mut best_wedge_index,
            bsize,
        );
        (*mbmi).interintra_mode = best_mode as INTERINTRA_MODE;
        (*mbmi).interintra_wedge_index = best_wedge_index as i8;
        if best_mode != INTERINTRA_MODES as i32 - 1 {
            av1_build_intra_predictors_for_interintra(cm, xd, bsize, 0, orig_dst, intrapred, bw);
        }
    } else if try_smooth_interintra == 0 {
        if *best_interintra_mode as i32 == INTERINTRA_MODES as i32 {
            (*mbmi).interintra_mode = (INTERINTRA_MODES as i32 - 1) as INTERINTRA_MODE;
            *best_interintra_mode = (INTERINTRA_MODES as i32 - 1) as INTERINTRA_MODE;
            av1_build_intra_predictors_for_interintra(cm, xd, bsize, 0, orig_dst, intrapred, bw);
            *best_rd = pick_interintra_wedge(cpi, x, bsize, intrapred_, tmp_buf_);
            let mut cur_mode: INTERINTRA_MODE = 0 as INTERINTRA_MODE;
            while (cur_mode as i32) < INTERINTRA_MODES as i32 {
                compute_best_interintra_mode(
                    cpi,
                    mbmi,
                    xd,
                    x,
                    interintra_mode_cost,
                    orig_dst,
                    intrapred,
                    tmp_buf,
                    best_interintra_mode,
                    best_rd,
                    cur_mode,
                    bsize,
                );
                cur_mode = cur_mode.wrapping_add(1);
            }
            *((*args).inter_intra_mode).offset((*mbmi).ref_frame[0] as isize) =
                *best_interintra_mode;
            (*mbmi).interintra_mode = *best_interintra_mode;
            if *best_interintra_mode as i32 != INTERINTRA_MODES as i32 - 1 {
                av1_build_intra_predictors_for_interintra(
                    cm, xd, bsize, 0, orig_dst, intrapred, bw,
                );
            }
        } else {
            (*mbmi).interintra_mode = *best_interintra_mode;
            av1_build_intra_predictors_for_interintra(cm, xd, bsize, 0, orig_dst, intrapred, bw);
            *best_rd = pick_interintra_wedge(cpi, x, bsize, intrapred_, tmp_buf_);
        }
    } else {
        *best_rd = pick_interintra_wedge(cpi, x, bsize, intrapred_, tmp_buf_);
    }
    *rate_overhead = *interintra_mode_cost.offset((*mbmi).interintra_mode as isize)
        + (*mode_costs).wedge_idx_cost[bsize as usize][(*mbmi).interintra_wedge_index as usize]
        + (*mode_costs).wedge_interintra_cost[bsize as usize][1];
    *best_rd += ((*rate_overhead + *rate_mv) as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64
        >> 9)
        + (0 * (1 << RDDIV_BITS)) as i64;
    let mut rd: i64 = i64::MAX as i64;
    let mv0: int_mv = (*mbmi).mv[0];
    if have_newmv_in_inter_mode((*mbmi).mode) != 0 {
        let mut rate_sum: i32 = 0;
        let mut skip_txfm_sb: u8 = 0;
        let mut dist_sum: i64 = 0;
        let mut skip_sse_sb: i64 = 0;
        let mask: *const u8 =
            av1_get_contiguous_soft_mask((*mbmi).interintra_wedge_index, 1 as i8, bsize);
        av1_compound_single_motion_search(
            cpi,
            x,
            bsize,
            &raw mut (*tmp_mv).as_mv,
            intrapred,
            mask,
            bw,
            tmp_rate_mv,
            0,
        );
        if (*mbmi).mv[0].as_int != (*tmp_mv).as_int {
            (*mbmi).mv[0].as_int = (*tmp_mv).as_int;
            (*mbmi).ref_frame[1] = NONE_FRAME as i32 as MV_REFERENCE_FRAME;
            let mi_row: i32 = (*xd).mi_row;
            let mi_col: i32 = (*xd).mi_col;
            av1_enc_build_inter_predictor(
                cm,
                xd,
                mi_row,
                mi_col,
                orig_dst,
                bsize,
                AOM_PLANE_Y,
                AOM_PLANE_Y,
            );
            (*mbmi).ref_frame[1] = INTRA_FRAME as i32 as MV_REFERENCE_FRAME;
            av1_combine_interintra(
                xd,
                bsize,
                0,
                (*xd).plane[AOM_PLANE_Y as usize].dst.buf,
                (*xd).plane[AOM_PLANE_Y as usize].dst.stride,
                intrapred,
                bw,
            );
            (model_rd_sb_fn[MODELRD_TYPE_MASKED_COMPOUND as usize])
                .expect("non-null function pointer")(
                cpi,
                bsize,
                x,
                xd,
                0,
                0,
                &raw mut rate_sum,
                &raw mut dist_sum,
                &raw mut skip_txfm_sb,
                &raw mut skip_sse_sb,
                0 as *mut i32,
                0 as *mut i64,
                0 as *mut i64,
            );
            rd = ((*tmp_rate_mv + *rate_overhead + rate_sum) as i64 * (*x).rdmult as i64
                + (1 << 9 >> 1) as i64
                >> 9)
                + dist_sum * (1 << RDDIV_BITS) as i64;
        }
    }
    if rd >= *best_rd {
        (*tmp_mv).as_int = mv0.as_int;
        *tmp_rate_mv = *rate_mv;
        av1_combine_interintra(xd, bsize, 0, tmp_buf, bw, intrapred, bw);
    }
    let mut rd_stats: RD_STATS = RD_STATS {
        rate: 0,
        zero_rate: 0,
        dist: 0,
        rdcost: 0,
        sse: 0,
        skip_txfm: 0,
    };
    let mode_rd: i64 =
        ((*rate_overhead + *tmp_rate_mv) as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64 >> 9)
            + (0 * (1 << RDDIV_BITS)) as i64;
    let tmp_rd_thresh: i64 = best_rd_no_wedge - mode_rd;
    rd = estimate_yrd_for_sb(cpi, bsize, x, tmp_rd_thresh, &raw mut rd_stats);
    if rd != i64::MAX as i64 {
        rd = ((*rate_overhead + *tmp_rate_mv + rd_stats.rate) as i64 * (*x).rdmult as i64
            + (1 << 9 >> 1) as i64
            >> 9)
            + rd_stats.dist * (1 << RDDIV_BITS) as i64;
    } else if *best_rd == i64::MAX as i64 {
        return IGNORE_MODE;
    }
    *best_rd = rd;
    return 0;
}
#[inline]
unsafe extern "C-unwind" fn push_comp_avg_est_rd(
    top_comp_avg_est_rd: *mut i64,
    tmp_rd: i64,
    skip_cmp_using_top_cmp_avg_est_rd_lvl: i32,
) {
    if skip_cmp_using_top_cmp_avg_est_rd_lvl == 0 {
        return;
    }
    if cfg!(debug_assertions) as i32 != 0 && !(skip_cmp_using_top_cmp_avg_est_rd_lvl <= 3) {
        crate::platform::ferrisma_assert_fail(
            b"skip_cmp_using_top_cmp_avg_est_rd_lvl <= 3\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/compound_type.c\0" as *const u8 as *const core::ffi::c_char,
            742 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"push_comp_avg_est_rd\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let num_top_cand: i32 =
        num_comp_mode_skip_cand[(skip_cmp_using_top_cmp_avg_est_rd_lvl - 1) as usize];
    if cfg!(debug_assertions) as i32 != 0 && !(num_top_cand <= 5) {
        crate::platform::ferrisma_assert_fail(
            b"num_top_cand <= TOP_COMP_AVG_EST_RD_COUNT\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/compound_type.c\0" as *const u8 as *const core::ffi::c_char,
            746 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"push_comp_avg_est_rd\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let mut i: i32 = 0;
    while i < num_top_cand {
        if tmp_rd < *top_comp_avg_est_rd.offset(i as isize) {
            let mut j: i32 = num_top_cand - 1;
            while j > i {
                *top_comp_avg_est_rd.offset(j as isize) =
                    *top_comp_avg_est_rd.offset((j - 1) as isize);
                j -= 1;
            }
            *top_comp_avg_est_rd.offset(i as isize) = tmp_rd;
            break;
        } else {
            i += 1;
        }
    }
}
#[inline]
unsafe extern "C-unwind" fn prune_comp_eval_using_comp_avg_est_rd(
    top_comp_avg_est_rd: *const i64,
    tmp_rd: i64,
    ref_best_rd: i64,
    skip_cmp_using_top_cmp_avg_est_rd_lvl: i32,
) -> bool {
    if skip_cmp_using_top_cmp_avg_est_rd_lvl == 0 {
        return 0 != 0;
    }
    if cfg!(debug_assertions) as i32 != 0 && !(skip_cmp_using_top_cmp_avg_est_rd_lvl <= 3) {
        crate::platform::ferrisma_assert_fail(
            b"skip_cmp_using_top_cmp_avg_est_rd_lvl <= 3\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/compound_type.c\0" as *const u8 as *const core::ffi::c_char,
            766 as u32,
            (::core::mem::transmute::<[u8; 38], [core::ffi::c_char; 38]>(
                *b"prune_comp_eval_using_comp_avg_est_rd\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let num_top_cand: i32 =
        num_comp_mode_skip_cand[(skip_cmp_using_top_cmp_avg_est_rd_lvl - 1) as usize];
    if cfg!(debug_assertions) as i32 != 0 && !(num_top_cand <= 5) {
        crate::platform::ferrisma_assert_fail(
            b"num_top_cand <= TOP_COMP_AVG_EST_RD_COUNT\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/compound_type.c\0" as *const u8 as *const core::ffi::c_char,
            770 as u32,
            (::core::mem::transmute::<[u8; 38], [core::ffi::c_char; 38]>(
                *b"prune_comp_eval_using_comp_avg_est_rd\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if *top_comp_avg_est_rd.offset((num_top_cand - 1) as isize) == i64::MAX as i64
        || ref_best_rd == i64::MAX as i64
    {
        return 0 != 0;
    }
    if tmp_rd > *top_comp_avg_est_rd.offset((num_top_cand - 1) as isize) {
        return 1 != 0;
    }
    return 0 != 0;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_handle_inter_intra_mode"
)]
pub unsafe extern "C-unwind" fn av1_handle_inter_intra_mode(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    bsize: BLOCK_SIZE,
    mbmi: *mut MB_MODE_INFO,
    args: *mut HandleInterModeArgs,
    ref_best_rd: i64,
    rate_mv: *mut i32,
    tmp_rate2: *mut i32,
    orig_dst: *const BUFFER_SET,
) -> i32 {
    let try_smooth_interintra: i32 = (*cpi).oxcf.comp_type_cfg.enable_smooth_interintra as i32;
    let is_wedge_used: i32 = av1_is_wedge_used(bsize) as i32;
    let try_wedge_interintra: i32 =
        (is_wedge_used != 0 && enable_wedge_interintra_search(x, cpi) as i32 != 0) as i32;
    let cm: *const AV1_COMMON = &(*cpi).common;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let bw: i32 = block_size_wide[bsize as usize] as i32;
    let mut tmp_buf_: crate::platform::Aligned16<[u8; 2048]> =
        crate::platform::Aligned16([0; 2048]);
    let mut intrapred_: crate::platform::Aligned16<[u8; 2048]> =
        crate::platform::Aligned16([0; 2048]);
    let tmp_buf: *mut u8 = get_buf_by_bd(xd, tmp_buf_.0.as_mut_ptr());
    let intrapred: *mut u8 = get_buf_by_bd(xd, intrapred_.0.as_mut_ptr());
    let mi_row: i32 = (*xd).mi_row;
    let mi_col: i32 = (*xd).mi_col;
    (*mbmi).ref_frame[1] = NONE_FRAME as i32 as MV_REFERENCE_FRAME;
    (*xd).plane[0].dst.buf = tmp_buf;
    (*xd).plane[0].dst.stride = bw;
    av1_enc_build_inter_predictor(
        cm,
        xd,
        mi_row,
        mi_col,
        0 as *const BUFFER_SET,
        bsize,
        AOM_PLANE_Y,
        AOM_PLANE_Y,
    );
    let num_planes: i32 = av1_num_planes(cm) as i32;
    restore_dst_buf(xd, *orig_dst, num_planes);
    (*mbmi).ref_frame[1] = INTRA_FRAME as i32 as MV_REFERENCE_FRAME;
    let mut best_interintra_mode: INTERINTRA_MODE =
        *((*args).inter_intra_mode).offset((*mbmi).ref_frame[0] as isize);
    let mut best_interintra_rd_nowedge: i64 = i64::MAX as i64;
    let mut best_mode_rate: i32 = i32::MAX;
    if try_smooth_interintra != 0 {
        let ret: i32 = handle_smooth_inter_intra_mode(
            cpi,
            x,
            bsize,
            mbmi,
            ref_best_rd,
            rate_mv,
            &raw mut best_interintra_mode,
            &raw mut best_interintra_rd_nowedge,
            &raw mut best_mode_rate,
            orig_dst,
            tmp_buf,
            intrapred,
            args,
        );
        if ret == IGNORE_MODE {
            return IGNORE_MODE;
        }
    }
    let mut best_interintra_rd_wedge: i64 = i64::MAX as i64;
    let mv0: int_mv = (*mbmi).mv[0];
    let mut tmp_mv: int_mv = mv0;
    let mut tmp_rate_mv: i32 = 0;
    let mut rate_overhead: i32 = 0;
    if try_wedge_interintra != 0 {
        let ret_0: i32 = handle_wedge_inter_intra_mode(
            cpi,
            x,
            bsize,
            mbmi,
            rate_mv,
            &raw mut best_interintra_mode,
            &raw mut best_interintra_rd_wedge,
            orig_dst,
            tmp_buf_.0.as_mut_ptr(),
            tmp_buf,
            intrapred_.0.as_mut_ptr(),
            intrapred,
            args,
            &raw mut tmp_rate_mv,
            &raw mut rate_overhead,
            &raw mut tmp_mv,
            best_interintra_rd_nowedge,
        );
        if ret_0 == IGNORE_MODE {
            return IGNORE_MODE;
        }
    }
    if best_interintra_rd_nowedge == i64::MAX as i64 && best_interintra_rd_wedge == i64::MAX as i64
    {
        return IGNORE_MODE;
    }
    if best_interintra_rd_wedge < best_interintra_rd_nowedge {
        (*mbmi).mv[0].as_int = tmp_mv.as_int;
        *tmp_rate2 += tmp_rate_mv - *rate_mv;
        *rate_mv = tmp_rate_mv;
        best_mode_rate = rate_overhead;
    } else if try_smooth_interintra != 0 && try_wedge_interintra != 0 {
        (*mbmi).set_use_wedge_interintra(0 as u8 as u8);
        (*mbmi).interintra_mode = best_interintra_mode;
        (*mbmi).mv[0].as_int = mv0.as_int;
        av1_enc_build_inter_predictor(
            cm,
            xd,
            mi_row,
            mi_col,
            orig_dst,
            bsize,
            AOM_PLANE_Y,
            AOM_PLANE_Y,
        );
    }
    *tmp_rate2 += best_mode_rate;
    if num_planes > 1 {
        av1_enc_build_inter_predictor(
            cm,
            xd,
            mi_row,
            mi_col,
            orig_dst,
            bsize,
            AOM_PLANE_U,
            num_planes - 1,
        );
    }
    return 0;
}
#[inline]
unsafe extern "C-unwind" fn compute_valid_comp_types(
    x: *mut MACROBLOCK,
    cpi: *const AV1_COMP,
    bsize: BLOCK_SIZE,
    masked_compound_used: i32,
    mode_search_mask: i32,
    valid_comp_types: *mut COMPOUND_TYPE,
) -> i32 {
    let cm: *const AV1_COMMON = &(*cpi).common;
    let mut valid_type_count: i32 = 0;
    let mut comp_type: i32 = 0;
    let mut valid_check: i32 = 0;
    let mut enable_masked_type: [i8; 2] = [0 as i8, 0 as i8];
    let try_average_comp: i32 = mode_search_mask & 1 << COMPOUND_AVERAGE as i32;
    let try_distwtd_comp: i32 = (mode_search_mask & 1 << COMPOUND_DISTWTD as i32 != 0
        && (*(*cm).seq_params).order_hint_info.enable_dist_wtd_comp == 1
        && (*cpi).sf.inter_sf.use_dist_wtd_comp_flag as i32 != DIST_WTD_COMP_DISABLED as i32)
        as i32;
    comp_type = COMPOUND_AVERAGE as i32;
    while comp_type <= COMPOUND_DISTWTD as i32 {
        valid_check = if comp_type == COMPOUND_AVERAGE as i32 {
            try_average_comp
        } else {
            try_distwtd_comp
        };
        if valid_check != 0 && is_interinter_compound_used(comp_type as COMPOUND_TYPE, bsize) != 0 {
            let fresh0 = valid_type_count;
            valid_type_count = valid_type_count + 1;
            *valid_comp_types.offset(fresh0 as isize) = comp_type as COMPOUND_TYPE;
        }
        comp_type += 1;
    }
    if masked_compound_used != 0 {
        enable_masked_type[0] = enable_wedge_interinter_search(x, cpi) as i8;
        enable_masked_type[1] = (*cpi).oxcf.comp_type_cfg.enable_diff_wtd_comp as i8;
        comp_type = COMPOUND_WEDGE as i32;
        while comp_type <= COMPOUND_DIFFWTD as i32 {
            if mode_search_mask & 1 << comp_type != 0
                && is_interinter_compound_used(comp_type as COMPOUND_TYPE, bsize) != 0
                && enable_masked_type[(comp_type - COMPOUND_WEDGE as i32) as usize] as i32 != 0
            {
                let fresh1 = valid_type_count;
                valid_type_count = valid_type_count + 1;
                *valid_comp_types.offset(fresh1 as isize) = comp_type as COMPOUND_TYPE;
            }
            comp_type += 1;
        }
    }
    return valid_type_count;
}
#[inline]
unsafe extern "C-unwind" fn calc_masked_type_cost(
    mode_costs: *const ModeCosts,
    bsize: BLOCK_SIZE,
    comp_group_idx_ctx: i32,
    comp_index_ctx: i32,
    masked_compound_used: i32,
    masked_type_cost: *mut i32,
) {
    memset(
        masked_type_cost as *mut core::ffi::c_void,
        0,
        (COMPOUND_TYPES as i32 as usize).wrapping_mul(::core::mem::size_of::<i32>() as usize),
    );
    if masked_compound_used != 0 {
        *masked_type_cost.offset(COMPOUND_AVERAGE as i32 as isize) +=
            (*mode_costs).comp_group_idx_cost[comp_group_idx_ctx as usize][0];
        *masked_type_cost.offset(COMPOUND_DISTWTD as i32 as isize) +=
            *masked_type_cost.offset(COMPOUND_AVERAGE as i32 as isize);
        *masked_type_cost.offset(COMPOUND_WEDGE as i32 as isize) +=
            (*mode_costs).comp_group_idx_cost[comp_group_idx_ctx as usize][1];
        *masked_type_cost.offset(COMPOUND_DIFFWTD as i32 as isize) +=
            *masked_type_cost.offset(COMPOUND_WEDGE as i32 as isize);
    }
    *masked_type_cost.offset(COMPOUND_AVERAGE as i32 as isize) +=
        (*mode_costs).comp_idx_cost[comp_index_ctx as usize][1];
    *masked_type_cost.offset(COMPOUND_DISTWTD as i32 as isize) +=
        (*mode_costs).comp_idx_cost[comp_index_ctx as usize][0];
    *masked_type_cost.offset(COMPOUND_WEDGE as i32 as isize) +=
        (*mode_costs).compound_type_cost[bsize as usize][0];
    *masked_type_cost.offset(COMPOUND_DIFFWTD as i32 as isize) +=
        (*mode_costs).compound_type_cost[bsize as usize][1];
}
#[inline]
unsafe extern "C-unwind" fn update_mbmi_for_compound_type(
    mbmi: *mut MB_MODE_INFO,
    cur_type: COMPOUND_TYPE,
) {
    (*mbmi).interinter_comp.type_0 = cur_type;
    (*mbmi).set_comp_group_idx((cur_type as i32 >= COMPOUND_WEDGE as i32) as i32 as u8 as u8);
    (*mbmi).set_compound_idx((cur_type as i32 != COMPOUND_DISTWTD as i32) as i32 as u8 as u8);
}
#[inline]
unsafe extern "C-unwind" fn populate_reuse_comp_type_data(
    x: *const MACROBLOCK,
    mbmi: *mut MB_MODE_INFO,
    best_type_stats: *mut BEST_COMP_TYPE_STATS,
    cur_mv: *mut int_mv,
    comp_rate: *mut i32,
    comp_dist: *mut i64,
    comp_rs2: *mut i32,
    rate_mv: *mut i32,
    rd: *mut i64,
    match_index: i32,
) -> i32 {
    let winner_comp_type: i32 = (*x).comp_rd_stats[match_index as usize]
        .interinter_comp
        .type_0 as i32;
    if *comp_rate.offset(winner_comp_type as isize) == i32::MAX as i32 {
        return (*best_type_stats).best_compmode_interinter_cost;
    }
    update_mbmi_for_compound_type(mbmi, winner_comp_type as COMPOUND_TYPE);
    (*mbmi).interinter_comp = (*x).comp_rd_stats[match_index as usize].interinter_comp;
    *rd = ((*comp_rs2.offset(winner_comp_type as isize)
        + *rate_mv
        + *comp_rate.offset(winner_comp_type as isize)) as i64
        * (*x).rdmult as i64
        + (1 << 9 >> 1) as i64
        >> 9)
        + *comp_dist.offset(winner_comp_type as isize) * (1 << RDDIV_BITS) as i64;
    (*mbmi).mv[0].as_int = (*cur_mv.offset(0)).as_int;
    (*mbmi).mv[1].as_int = (*cur_mv.offset(1)).as_int;
    return *comp_rs2.offset(winner_comp_type as isize);
}
#[inline]
unsafe extern "C-unwind" fn update_best_info(
    mbmi: *const MB_MODE_INFO,
    rd: *mut i64,
    best_type_stats: *mut BEST_COMP_TYPE_STATS,
    best_rd_cur: i64,
    comp_model_rd_cur: i64,
    rs2: i32,
) {
    *rd = best_rd_cur;
    (*best_type_stats).comp_best_model_rd = comp_model_rd_cur;
    (*best_type_stats).best_compound_data = (*mbmi).interinter_comp;
    (*best_type_stats).best_compmode_interinter_cost = rs2;
}
#[inline]
unsafe extern "C-unwind" fn update_mask_best_mv(
    mbmi: *const MB_MODE_INFO,
    best_mv: *mut int_mv,
    best_tmp_rate_mv: *mut i32,
    tmp_rate_mv: i32,
) {
    *best_tmp_rate_mv = tmp_rate_mv;
    (*best_mv.offset(0)).as_int = (*mbmi).mv[0].as_int;
    (*best_mv.offset(1)).as_int = (*mbmi).mv[1].as_int;
}
#[inline]
unsafe extern "C-unwind" fn save_comp_rd_search_stat(
    x: *mut MACROBLOCK,
    mbmi: *const MB_MODE_INFO,
    comp_rate: *const i32,
    comp_dist: *const i64,
    comp_model_rate: *const i32,
    comp_model_dist: *const i64,
    cur_mv: *const int_mv,
    comp_rs2: *const i32,
) {
    let offset: i32 = (*x).comp_rd_stats_idx;
    if offset < MAX_COMP_RD_STATS {
        let rd_stats: *mut COMP_RD_STATS =
            ((*x).comp_rd_stats).as_mut_ptr().offset(offset as isize);
        memcpy(
            ((*rd_stats).rate).as_mut_ptr() as *mut core::ffi::c_void,
            comp_rate as *const core::ffi::c_void,
            ::core::mem::size_of::<[i32; 4]>() as usize,
        );
        memcpy(
            ((*rd_stats).dist).as_mut_ptr() as *mut core::ffi::c_void,
            comp_dist as *const core::ffi::c_void,
            ::core::mem::size_of::<[i64; 4]>() as usize,
        );
        memcpy(
            ((*rd_stats).model_rate).as_mut_ptr() as *mut core::ffi::c_void,
            comp_model_rate as *const core::ffi::c_void,
            ::core::mem::size_of::<[i32; 4]>() as usize,
        );
        memcpy(
            ((*rd_stats).model_dist).as_mut_ptr() as *mut core::ffi::c_void,
            comp_model_dist as *const core::ffi::c_void,
            ::core::mem::size_of::<[i64; 4]>() as usize,
        );
        memcpy(
            ((*rd_stats).comp_rs2).as_mut_ptr() as *mut core::ffi::c_void,
            comp_rs2 as *const core::ffi::c_void,
            ::core::mem::size_of::<[i32; 4]>() as usize,
        );
        memcpy(
            ((*rd_stats).mv).as_mut_ptr() as *mut core::ffi::c_void,
            cur_mv as *const core::ffi::c_void,
            ::core::mem::size_of::<[int_mv; 2]>() as usize,
        );
        memcpy(
            ((*rd_stats).ref_frames).as_mut_ptr() as *mut core::ffi::c_void,
            ((*mbmi).ref_frame).as_ptr() as *const core::ffi::c_void,
            ::core::mem::size_of::<[MV_REFERENCE_FRAME; 2]>() as usize,
        );
        (*rd_stats).mode = (*mbmi).mode;
        (*rd_stats).filter = (*mbmi).interp_filters;
        (*rd_stats).ref_mv_idx = (*mbmi).ref_mv_idx() as i32;
        let xd: *const MACROBLOCKD = &raw mut (*x).e_mbd;
        let mut i: i32 = 0;
        while i < 2 {
            let wm: *const WarpedMotionParams = &*((*xd).global_motion)
                .offset(*((*mbmi).ref_frame).as_ptr().offset(i as isize) as isize)
                as *const WarpedMotionParams;
            (*rd_stats).is_global[i as usize] = is_global_mv_block(mbmi, (*wm).wmtype);
            i += 1;
        }
        (*rd_stats).interinter_comp = (*mbmi).interinter_comp;
        (*x).comp_rd_stats_idx += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn get_interinter_compound_mask_rate(
    mode_costs: *const ModeCosts,
    mbmi: *const MB_MODE_INFO,
) -> i32 {
    let compound_type: COMPOUND_TYPE = (*mbmi).interinter_comp.type_0;
    if compound_type as i32 == COMPOUND_WEDGE as i32 {
        return if av1_is_wedge_used((*mbmi).bsize) != 0 {
            1 * (1 << AV1_PROB_COST_SHIFT)
                + (*mode_costs).wedge_idx_cost[(*mbmi).bsize as usize]
                    [(*mbmi).interinter_comp.wedge_index as usize]
        } else {
            0
        };
    } else {
        if cfg!(debug_assertions) as i32 != 0 && !(compound_type as i32 == COMPOUND_DIFFWTD as i32)
        {
            crate::platform::ferrisma_assert_fail(
                b"compound_type == COMPOUND_DIFFWTD\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/compound_type.c\0" as *const u8
                    as *const core::ffi::c_char,
                1037 as u32,
                (::core::mem::transmute::<[u8; 34], [core::ffi::c_char; 34]>(
                    *b"get_interinter_compound_mask_rate\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        return 1 * (1 << AV1_PROB_COST_SHIFT);
    };
}
#[inline]
unsafe extern "C-unwind" fn backup_stats(
    cur_type: COMPOUND_TYPE,
    comp_rate: *mut i32,
    comp_dist: *mut i64,
    comp_model_rate: *mut i32,
    comp_model_dist: *mut i64,
    rate_sum: i32,
    dist_sum: i64,
    rd_stats: *mut RD_STATS,
    comp_rs2: *mut i32,
    rs2: i32,
) {
    *comp_rate.offset(cur_type as isize) = (*rd_stats).rate as i32;
    *comp_dist.offset(cur_type as isize) = (*rd_stats).dist;
    *comp_model_rate.offset(cur_type as isize) = rate_sum as i32;
    *comp_model_dist.offset(cur_type as isize) = dist_sum;
    *comp_rs2.offset(cur_type as isize) = rs2;
}
#[inline]
extern "C-unwind" fn save_mask_search_results(this_mode: PREDICTION_MODE, reuse_level: i32) -> i32 {
    if reuse_level != 0 || this_mode as i32 == NEW_NEWMV as i32 {
        return 1;
    } else {
        return 0;
    };
}
#[inline]
unsafe extern "C-unwind" fn prune_mode_by_skip_rd(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    xd: *mut MACROBLOCKD,
    bsize: BLOCK_SIZE,
    ref_skip_rd: i64,
    mode_rate: i32,
) -> i32 {
    let mut eval_txfm: i32 = 1;
    let txfm_rd_gate_level: i32 = get_txfm_rd_gate_level(
        (*(*cpi).common.seq_params).enable_masked_compound as i32,
        ((*cpi).sf.inter_sf.txfm_rd_gate_level).as_ptr(),
        bsize,
        TX_SEARCH_COMP_TYPE_MODE as i32 as TX_SEARCH_CASE,
        0,
    ) as i32;
    if txfm_rd_gate_level != 0 {
        let sse_y: i64 = compute_sse_plane(cpi, x, xd, PLANE_TYPE_Y as i32, bsize);
        let skip_rd: i64 = (mode_rate as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64 >> 9)
            + (sse_y << 4) * (1 << RDDIV_BITS) as i64;
        eval_txfm = check_txfm_eval(x, bsize, ref_skip_rd, skip_rd, txfm_rd_gate_level, 1);
    }
    return eval_txfm;
}
unsafe extern "C-unwind" fn masked_compound_type_rd(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    cur_mv: *const int_mv,
    bsize: BLOCK_SIZE,
    this_mode: PREDICTION_MODE,
    rs2: *mut i32,
    rate_mv: i32,
    ctx: *const BUFFER_SET,
    out_rate_mv: *mut i32,
    preds0: *mut *mut u8,
    preds1: *mut *mut u8,
    residual1: *mut i16,
    diff10: *mut i16,
    strides: *mut i32,
    mode_rate: i32,
    rd_thresh: i64,
    calc_pred_masked_compound: *mut i32,
    comp_rate: *mut i32,
    comp_dist: *mut i64,
    comp_model_rate: *mut i32,
    comp_model_dist: *mut i64,
    comp_best_model_rd: i64,
    comp_model_rd_cur: *mut i64,
    comp_rs2: *mut i32,
    ref_skip_rd: i64,
) -> i64 {
    let cm: *const AV1_COMMON = &(*cpi).common;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let mbmi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    let mut best_rd_cur: i64 = i64::MAX as i64;
    let mut rd: i64 = i64::MAX as i64;
    let compound_type: COMPOUND_TYPE = (*mbmi).interinter_comp.type_0;
    if cfg!(debug_assertions) as i32 != 0
        && !(compound_type as i32 == COMPOUND_WEDGE as i32
            || compound_type as i32 == COMPOUND_DIFFWTD as i32)
    {
        crate::platform::ferrisma_assert_fail(
            b"compound_type == COMPOUND_WEDGE || compound_type == COMPOUND_DIFFWTD\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/compound_type.c\0" as *const u8 as *const core::ffi::c_char,
            1098 as u32,
            (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                *b"masked_compound_type_rd\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let mut rate_sum: i32 = 0;
    let mut tmp_skip_txfm_sb: u8 = 0;
    let mut dist_sum: i64 = 0;
    let mut tmp_skip_sse_sb: i64 = 0;
    let pick_interinter_mask: [pick_interinter_mask_type; 2] =
        [Some(pick_interinter_wedge), Some(pick_interinter_seg)];
    if *calc_pred_masked_compound != 0 {
        get_inter_predictors_masked_compound(x, bsize, preds0, preds1, residual1, diff10, strides);
        *calc_pred_masked_compound = 0;
    }
    let mut cur_sse: u64 = u64::MAX as u64;
    best_rd_cur = (pick_interinter_mask[(compound_type as i32 - COMPOUND_WEDGE as i32) as usize])
        .expect("non-null function pointer")(
        cpi,
        x,
        bsize,
        *preds0,
        *preds1,
        residual1,
        diff10,
        &raw mut cur_sse,
    );
    *rs2 += get_interinter_compound_mask_rate(&raw mut (*x).mode_costs, mbmi);
    best_rd_cur += ((*rs2 + rate_mv) as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64 >> 9)
        + (0 * (1 << RDDIV_BITS)) as i64;
    if cfg!(debug_assertions) as i32 != 0 && !(cur_sse != 18446744073709551615 as u64) {
        crate::platform::ferrisma_assert_fail(
            b"cur_sse != UINT64_MAX\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/compound_type.c\0" as *const u8 as *const core::ffi::c_char,
            1121 as u32,
            (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                *b"masked_compound_type_rd\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let skip_rd_cur: i64 = (((*rs2 + rate_mv) as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64
        >> 9) as u64)
        .wrapping_add((cur_sse << 4 as i32).wrapping_mul((1 << RDDIV_BITS) as u64))
        as i64;
    let mode_rd: i64 = ((*rs2 + mode_rate) as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64 >> 9)
        + (0 * (1 << RDDIV_BITS)) as i64;
    if mode_rd > rd_thresh {
        *comp_model_rd_cur = i64::MAX as i64;
        return i64::MAX as i64;
    }
    let txfm_rd_gate_level: i32 = get_txfm_rd_gate_level(
        (*(*cm).seq_params).enable_masked_compound as i32,
        ((*cpi).sf.inter_sf.txfm_rd_gate_level).as_ptr(),
        bsize,
        TX_SEARCH_COMP_TYPE_MODE as i32 as TX_SEARCH_CASE,
        0,
    ) as i32;
    if txfm_rd_gate_level != 0 {
        let eval_txfm: i32 =
            check_txfm_eval(x, bsize, ref_skip_rd, skip_rd_cur, txfm_rd_gate_level, 1);
        if eval_txfm == 0 {
            *comp_model_rd_cur = i64::MAX as i64;
            return i64::MAX as i64;
        }
    }
    if *comp_rate.offset(compound_type as isize) == i32::MAX as i32 {
        let wedge_newmv_search: i32 = (have_newmv_in_inter_mode(this_mode) != 0
            && compound_type as i32 == COMPOUND_WEDGE as i32
            && (*cpi).sf.inter_sf.disable_interinter_wedge_newmv_search == 0)
            as i32;
        if wedge_newmv_search != 0 {
            *out_rate_mv = av1_interinter_compound_motion_search(cpi, x, cur_mv, bsize, this_mode);
            let mi_row: i32 = (*xd).mi_row;
            let mi_col: i32 = (*xd).mi_col;
            av1_enc_build_inter_predictor(
                cm,
                xd,
                mi_row,
                mi_col,
                ctx,
                bsize,
                AOM_PLANE_Y,
                AOM_PLANE_Y,
            );
        } else {
            *out_rate_mv = rate_mv;
            av1_build_wedge_inter_predictor_from_buf(
                xd,
                bsize,
                0,
                0,
                preds0 as *mut *mut u8,
                strides as *mut i32,
                preds1 as *mut *mut u8,
                strides as *mut i32,
            );
        }
        (model_rd_sb_fn[MODELRD_TYPE_MASKED_COMPOUND as usize]).expect("non-null function pointer")(
            cpi,
            bsize,
            x,
            xd,
            0,
            0,
            &raw mut rate_sum,
            &raw mut dist_sum,
            &raw mut tmp_skip_txfm_sb,
            &raw mut tmp_skip_sse_sb,
            0 as *mut i32,
            0 as *mut i64,
            0 as *mut i64,
        );
        rd = ((*rs2 + *out_rate_mv + rate_sum) as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64
            >> 9)
            + dist_sum * (1 << RDDIV_BITS) as i64;
        *comp_model_rd_cur = rd;
        if wedge_newmv_search != 0 {
            if rd >= best_rd_cur {
                (*mbmi).mv[0].as_int = (*cur_mv.offset(0)).as_int;
                (*mbmi).mv[1].as_int = (*cur_mv.offset(1)).as_int;
                *out_rate_mv = rate_mv;
                av1_build_wedge_inter_predictor_from_buf(
                    xd,
                    bsize,
                    0,
                    0,
                    preds0 as *mut *mut u8,
                    strides as *mut i32,
                    preds1 as *mut *mut u8,
                    strides as *mut i32,
                );
                *comp_model_rd_cur = best_rd_cur;
            }
        }
        if (*cpi).sf.inter_sf.prune_comp_type_by_model_rd != 0
            && *comp_model_rd_cur > comp_best_model_rd
            && comp_best_model_rd != i64::MAX as i64
        {
            *comp_model_rd_cur = i64::MAX as i64;
            return i64::MAX as i64;
        }
        let mut rd_stats: RD_STATS = RD_STATS {
            rate: 0,
            zero_rate: 0,
            dist: 0,
            rdcost: 0,
            sse: 0,
            skip_txfm: 0,
        };
        let tmp_mode_rd: i64 =
            ((*rs2 + *out_rate_mv) as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64 >> 9)
                + (0 * (1 << RDDIV_BITS)) as i64;
        let tmp_rd_thresh: i64 = rd_thresh - tmp_mode_rd;
        rd = estimate_yrd_for_sb(cpi, bsize, x, tmp_rd_thresh, &raw mut rd_stats);
        if rd != i64::MAX as i64 {
            rd = ((*rs2 + *out_rate_mv + rd_stats.rate) as i64 * (*x).rdmult as i64
                + (1 << 9 >> 1) as i64
                >> 9)
                + rd_stats.dist * (1 << RDDIV_BITS) as i64;
            backup_stats(
                compound_type,
                comp_rate,
                comp_dist,
                comp_model_rate,
                comp_model_dist,
                rate_sum,
                dist_sum,
                &raw mut rd_stats,
                comp_rs2,
                *rs2,
            );
        }
    } else {
        if cfg!(debug_assertions) as i32 != 0
            && !(*comp_dist.offset(compound_type as isize) != 9223372036854775807 as i64)
        {
            crate::platform::ferrisma_assert_fail(
                b"comp_dist[compound_type] != INT64_MAX\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/compound_type.c\0" as *const u8
                    as *const core::ffi::c_char,
                1208 as u32,
                (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                    *b"masked_compound_type_rd\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        if cfg!(debug_assertions) as i32 != 0
            && !(!(have_newmv_in_inter_mode(this_mode) != 0
                && compound_type as i32 == COMPOUND_WEDGE as i32)
                || (*cpi).sf.inter_sf.disable_interinter_wedge_newmv_search != 0)
        {
            crate::platform::ferrisma_assert_fail(
                b"IMPLIES((have_newmv_in_inter_mode(this_mode) && (compound_type == COMPOUND_WEDGE)), cpi->sf.inter_sf.disable_interinter_wedge_newmv_search)\0"
                    as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/compound_type.c\0" as *const u8
                    as *const core::ffi::c_char,
                1213 as u32,
                (::core::mem::transmute::<
                    [u8; 24],
                    [core::ffi::c_char; 24],
                >(*b"masked_compound_type_rd\0"))
                    .as_ptr(),
            );
        } else {
        };
        if cfg!(debug_assertions) as i32 != 0
            && !((*mbmi).mv[0].as_int == (*cur_mv.offset(0)).as_int)
        {
            crate::platform::ferrisma_assert_fail(
                b"mbmi->mv[0].as_int == cur_mv[0].as_int\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/compound_type.c\0" as *const u8
                    as *const core::ffi::c_char,
                1214 as u32,
                (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                    *b"masked_compound_type_rd\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        if cfg!(debug_assertions) as i32 != 0
            && !((*mbmi).mv[1].as_int == (*cur_mv.offset(1)).as_int)
        {
            crate::platform::ferrisma_assert_fail(
                b"mbmi->mv[1].as_int == cur_mv[1].as_int\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/compound_type.c\0" as *const u8
                    as *const core::ffi::c_char,
                1215 as u32,
                (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                    *b"masked_compound_type_rd\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        *out_rate_mv = rate_mv;
        rd = ((*rs2 + *out_rate_mv + *comp_rate.offset(compound_type as isize)) as i64
            * (*x).rdmult as i64
            + (1 << 9 >> 1) as i64
            >> 9)
            + *comp_dist.offset(compound_type as isize) * (1 << RDDIV_BITS) as i64;
        *comp_model_rd_cur =
            ((*rs2 + *out_rate_mv + *comp_model_rate.offset(compound_type as isize)) as i64
                * (*x).rdmult as i64
                + (1 << 9 >> 1) as i64
                >> 9)
                + *comp_model_dist.offset(compound_type as isize) * (1 << RDDIV_BITS) as i64;
    }
    return rd;
}
static comp_type_rd_threshold_mul: [i32; 3] = [1, 11, 12];
static comp_type_rd_threshold_div: [i32; 3] = [3, 16, 16];
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_compound_type_rd")]
pub unsafe extern "C-unwind" fn av1_compound_type_rd(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    args: *mut HandleInterModeArgs,
    bsize: BLOCK_SIZE,
    cur_mv: *mut int_mv,
    mode_search_mask: i32,
    masked_compound_used: i32,
    orig_dst: *const BUFFER_SET,
    tmp_dst: *const BUFFER_SET,
    buffers: *const CompoundTypeRdBuffers,
    rate_mv: *mut i32,
    rd: *mut i64,
    rd_stats: *mut RD_STATS,
    mut ref_best_rd: i64,
    ref_skip_rd: i64,
    is_luma_interp_done: *mut i32,
    rd_thresh: i64,
) -> i32 {
    let cm: *const AV1_COMMON = &(*cpi).common;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let mbmi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    let this_mode: PREDICTION_MODE = (*mbmi).mode;
    let ref_frame: i32 = av1_ref_frame_type(((*mbmi).ref_frame).as_mut_ptr()) as i32;
    let bw: i32 = block_size_wide[bsize as usize] as i32;
    let mut rs2: i32 = 0;
    let mut best_mv: [int_mv; 2] = [int_mv { as_int: 0 }; 2];
    let mut best_tmp_rate_mv: i32 = *rate_mv;
    let mut best_type_stats: BEST_COMP_TYPE_STATS = BEST_COMP_TYPE_STATS {
        best_compound_data: INTERINTER_COMPOUND_DATA {
            seg_mask: 0 as *mut u8,
            wedge_index: 0,
            wedge_sign: 0,
            mask_type: 0,
            type_0: 0,
        },
        comp_best_model_rd: 0,
        best_compmode_interinter_cost: 0,
    };
    best_type_stats.best_compound_data.type_0 = COMPOUND_AVERAGE as i32 as COMPOUND_TYPE;
    best_type_stats.best_compmode_interinter_cost = 0;
    best_type_stats.comp_best_model_rd = i64::MAX as i64;
    let mut preds0: [*mut u8; 1] = [(*buffers).pred0];
    let mut preds1: [*mut u8; 1] = [(*buffers).pred1];
    let mut strides: [i32; 1] = [bw];
    let mut tmp_rate_mv: i32 = 0;
    let mut cur_type: COMPOUND_TYPE = 0;
    let mut masked_type_cost: [i32; 4] = [0; 4];
    let mut calc_pred_masked_compound: i32 = 1;
    let mut comp_dist: [i64; 4] = [i64::MAX, i64::MAX, i64::MAX, i64::MAX];
    let mut comp_rate: [i32; 4] = [i32::MAX, i32::MAX, i32::MAX, i32::MAX];
    let mut comp_rs2: [i32; 4] = [i32::MAX, i32::MAX, i32::MAX, i32::MAX];
    let mut comp_model_rate: [i32; 4] = [i32::MAX, i32::MAX, i32::MAX, i32::MAX];
    let mut comp_model_dist: [i64; 4] = [i64::MAX, i64::MAX, i64::MAX, i64::MAX];
    let mut match_index: i32 = 0;
    let match_found: i32 = find_comp_rd_in_stats(
        cpi,
        x,
        mbmi,
        comp_rate.as_mut_ptr(),
        comp_dist.as_mut_ptr(),
        comp_model_rate.as_mut_ptr(),
        comp_model_dist.as_mut_ptr(),
        comp_rs2.as_mut_ptr(),
        &raw mut match_index,
    ) as i32;
    best_mv[0].as_int = (*cur_mv.offset(0)).as_int;
    best_mv[1].as_int = (*cur_mv.offset(1)).as_int;
    *rd = i64::MAX as i64;
    let mut valid_comp_types: [COMPOUND_TYPE; 4] = [
        COMPOUND_AVERAGE as i32 as COMPOUND_TYPE,
        COMPOUND_DISTWTD as i32 as COMPOUND_TYPE,
        COMPOUND_WEDGE as i32 as COMPOUND_TYPE,
        COMPOUND_DIFFWTD as i32 as COMPOUND_TYPE,
    ];
    let mut valid_type_count: i32 = 0;
    valid_type_count = compute_valid_comp_types(
        x,
        cpi,
        bsize,
        masked_compound_used,
        mode_search_mask,
        valid_comp_types.as_mut_ptr(),
    );
    let comp_group_idx_ctx: i32 = get_comp_group_idx_context(xd) as i32;
    let comp_index_ctx: i32 = get_comp_index_context(cm, xd) as i32;
    calc_masked_type_cost(
        &raw mut (*x).mode_costs,
        bsize,
        comp_group_idx_ctx,
        comp_index_ctx,
        masked_compound_used,
        masked_type_cost.as_mut_ptr(),
    );
    let mut comp_model_rd_cur: i64 = i64::MAX as i64;
    let mut best_rd_cur: i64 = ref_best_rd;
    let mi_row: i32 = (*xd).mi_row;
    let mi_col: i32 = (*xd).mi_col;
    if match_found != 0 && (*cpi).sf.inter_sf.reuse_compound_type_decision != 0 {
        return populate_reuse_comp_type_data(
            x,
            mbmi,
            &raw mut best_type_stats,
            cur_mv,
            comp_rate.as_mut_ptr(),
            comp_dist.as_mut_ptr(),
            comp_rs2.as_mut_ptr(),
            rate_mv,
            rd,
            match_index,
        );
    }
    if valid_comp_types[0] as i32 != COMPOUND_AVERAGE as i32 {
        restore_dst_buf(xd, *tmp_dst, 1);
    }
    let mut current_block_202: u64;
    let mut i: i32 = 0;
    while i < valid_type_count {
        cur_type = valid_comp_types[i as usize];
        if (*args).cmp_mode[ref_frame as usize] == COMPOUND_AVERAGE as i32 {
            if cur_type as i32 == COMPOUND_WEDGE as i32 {
                current_block_202 = 0;
            } else {
                current_block_202 = 1;
            }
        } else {
            current_block_202 = 1;
        }
        match current_block_202 {
            1 => {
                comp_model_rd_cur = i64::MAX as i64;
                tmp_rate_mv = *rate_mv;
                best_rd_cur = i64::MAX as i64;
                ref_best_rd = if ref_best_rd < *rd { ref_best_rd } else { *rd };
                update_mbmi_for_compound_type(mbmi, cur_type);
                rs2 = masked_type_cost[cur_type as usize];
                let mut mode_rd: i64 = ((rs2 + (*rd_stats).rate) as i64 * (*x).rdmult as i64
                    + (1 << 9 >> 1) as i64
                    >> 9)
                    + (0 * (1 << RDDIV_BITS)) as i64;
                if !(mode_rd >= ref_best_rd) {
                    let enable_fast_compound_mode_search: i32 =
                        (*cpi).sf.inter_sf.enable_fast_compound_mode_search;
                    let skip_mv_refinement_for_avg_distwtd: bool = enable_fast_compound_mode_search
                        == 3
                        || enable_fast_compound_mode_search == 2
                            && this_mode as i32 != NEW_NEWMV as i32;
                    if (cur_type as i32) < COMPOUND_WEDGE as i32 {
                        if skip_mv_refinement_for_avg_distwtd {
                            let mut rate_sum: i32 = 0;
                            let mut tmp_skip_txfm_sb: u8 = 0;
                            let mut dist_sum: i64 = 0;
                            let mut tmp_skip_sse_sb: i64 = 0;
                            if comp_rate[cur_type as usize] == i32::MAX as i32 {
                                av1_enc_build_inter_predictor(
                                    cm,
                                    xd,
                                    mi_row,
                                    mi_col,
                                    orig_dst,
                                    bsize,
                                    AOM_PLANE_Y,
                                    AOM_PLANE_Y,
                                );
                                if cur_type as i32 == COMPOUND_AVERAGE as i32 {
                                    *is_luma_interp_done = 1;
                                }
                                let mut est_rd_stats: RD_STATS = RD_STATS {
                                    rate: 0,
                                    zero_rate: 0,
                                    dist: 0,
                                    rdcost: 0,
                                    sse: 0,
                                    skip_txfm: 0,
                                };
                                let tmp_rd_thresh: i64 =
                                    (if *rd < rd_thresh { *rd } else { rd_thresh }) - mode_rd;
                                let mut est_rd: i64 = i64::MAX as i64;
                                let eval_txfm: i32 = prune_mode_by_skip_rd(
                                    cpi,
                                    x,
                                    xd,
                                    bsize,
                                    ref_skip_rd,
                                    rs2 + *rate_mv,
                                );
                                if eval_txfm != 0 {
                                    est_rd = estimate_yrd_for_sb(
                                        cpi,
                                        bsize,
                                        x,
                                        tmp_rd_thresh,
                                        &raw mut est_rd_stats,
                                    );
                                }
                                if est_rd != i64::MAX as i64 {
                                    best_rd_cur = ((rs2 + *rate_mv + est_rd_stats.rate) as i64
                                        * (*x).rdmult as i64
                                        + (1 << 9 >> 1) as i64
                                        >> 9)
                                        + est_rd_stats.dist * (1 << RDDIV_BITS) as i64;
                                    (model_rd_sb_fn[MODELRD_TYPE_MASKED_COMPOUND as usize])
                                        .expect("non-null function pointer")(
                                        cpi,
                                        bsize,
                                        x,
                                        xd,
                                        0,
                                        0,
                                        &raw mut rate_sum,
                                        &raw mut dist_sum,
                                        &raw mut tmp_skip_txfm_sb,
                                        &raw mut tmp_skip_sse_sb,
                                        0 as *mut i32,
                                        0 as *mut i64,
                                        0 as *mut i64,
                                    );
                                    comp_model_rd_cur = ((rs2 + *rate_mv + rate_sum) as i64
                                        * (*x).rdmult as i64
                                        + (1 << 9 >> 1) as i64
                                        >> 9)
                                        + dist_sum * (1 << RDDIV_BITS) as i64;
                                    backup_stats(
                                        cur_type,
                                        comp_rate.as_mut_ptr(),
                                        comp_dist.as_mut_ptr(),
                                        comp_model_rate.as_mut_ptr(),
                                        comp_model_dist.as_mut_ptr(),
                                        rate_sum,
                                        dist_sum,
                                        &raw mut est_rd_stats,
                                        comp_rs2.as_mut_ptr(),
                                        rs2,
                                    );
                                }
                            } else {
                                if cfg!(debug_assertions) as i32 != 0
                                    && !(comp_dist[cur_type as usize] != 9223372036854775807 as i64)
                                {
                                    crate::platform::ferrisma_assert_fail(
                                        b"comp_dist[cur_type] != INT64_MAX\0" as *const u8
                                            as *const core::ffi::c_char,
                                        b"upstream/aom/av1/encoder/compound_type.c\0" as *const u8
                                            as *const core::ffi::c_char,
                                        1381 as u32,
                                        (::core::mem::transmute::<
                                            [u8; 21],
                                            [core::ffi::c_char; 21],
                                        >(*b"av1_compound_type_rd\0"))
                                            .as_ptr(),
                                    );
                                } else {
                                };
                                best_rd_cur =
                                    ((rs2 as i32 + *rate_mv + comp_rate[cur_type as usize]) as i64
                                        * (*x).rdmult as i64
                                        + (1 << 9 >> 1) as i64
                                        >> 9)
                                        + comp_dist[cur_type as usize] * (1 << RDDIV_BITS) as i64;
                                comp_model_rd_cur = ((rs2 as i32
                                    + *rate_mv
                                    + comp_model_rate[cur_type as usize])
                                    as i64
                                    * (*x).rdmult as i64
                                    + (1 << 9 >> 1) as i64
                                    >> 9)
                                    + comp_model_dist[cur_type as usize] * (1 << RDDIV_BITS) as i64;
                            }
                        } else {
                            tmp_rate_mv = *rate_mv;
                            if have_newmv_in_inter_mode(this_mode) != 0 {
                                let mut inter_pred_params: InterPredParams = InterPredParams {
                                    mode: TRANSLATION_PRED,
                                    comp_mode: UNIFORM_SINGLE,
                                    warp_params: WarpedMotionParams {
                                        wmmat: [0; 6],
                                        alpha: 0,
                                        beta: 0,
                                        gamma: 0,
                                        delta: 0,
                                        wmtype: 0,
                                        invalid: 0,
                                    },
                                    conv_params: ConvolveParams {
                                        do_average: 0,
                                        dst: 0 as *mut CONV_BUF_TYPE,
                                        dst_stride: 0,
                                        round_0: 0,
                                        round_1: 0,
                                        plane: 0,
                                        is_compound: 0,
                                        use_dist_wtd_comp_avg: 0,
                                        fwd_offset: 0,
                                        bck_offset: 0,
                                    },
                                    interp_filter_params: [0 as *const InterpFilterParams; 2],
                                    block_width: 0,
                                    block_height: 0,
                                    pix_row: 0,
                                    pix_col: 0,
                                    ref_frame_buf: buf_2d {
                                        buf: 0 as *mut u8,
                                        buf0: 0 as *mut u8,
                                        width: 0,
                                        height: 0,
                                        stride: 0,
                                    },
                                    subsampling_x: 0,
                                    subsampling_y: 0,
                                    scale_factors: 0 as *const scale_factors,
                                    bit_depth: 0,
                                    use_hbd_buf: 0,
                                    mask_comp: INTERINTER_COMPOUND_DATA {
                                        seg_mask: 0 as *mut u8,
                                        wedge_index: 0,
                                        wedge_sign: 0,
                                        mask_type: 0,
                                        type_0: 0,
                                    },
                                    sb_type: BLOCK_4X4,
                                    is_intrabc: 0,
                                    top: 0,
                                    left: 0,
                                };
                                av1_dist_wtd_comp_weight_assign(
                                    &(*cpi).common,
                                    mbmi,
                                    &raw mut inter_pred_params.conv_params.fwd_offset,
                                    &raw mut inter_pred_params.conv_params.bck_offset,
                                    &raw mut inter_pred_params.conv_params.use_dist_wtd_comp_avg,
                                    1,
                                );
                                let mask_value: i32 = inter_pred_params.conv_params.fwd_offset * 4;
                                memset(
                                    (*xd).seg_mask as *mut core::ffi::c_void,
                                    mask_value,
                                    (::core::mem::size_of::<u8>() as usize)
                                        .wrapping_mul(2 as usize)
                                        .wrapping_mul(MAX_SB_SQUARE as usize),
                                );
                                tmp_rate_mv = av1_interinter_compound_motion_search(
                                    cpi, x, cur_mv, bsize, this_mode,
                                );
                            }
                            av1_enc_build_inter_predictor(
                                cm,
                                xd,
                                mi_row,
                                mi_col,
                                orig_dst,
                                bsize,
                                AOM_PLANE_Y,
                                AOM_PLANE_Y,
                            );
                            if cur_type as i32 == COMPOUND_AVERAGE as i32 {
                                *is_luma_interp_done = 1;
                            }
                            let eval_txfm_0: i32 = prune_mode_by_skip_rd(
                                cpi,
                                x,
                                xd,
                                bsize,
                                ref_skip_rd,
                                rs2 + *rate_mv,
                            );
                            let mut est_rd_0: i64 = i64::MAX as i64;
                            let mut est_rd_stats_0: RD_STATS = RD_STATS {
                                rate: 0,
                                zero_rate: 0,
                                dist: 0,
                                rdcost: 0,
                                sse: 0,
                                skip_txfm: 0,
                            };
                            if eval_txfm_0 != 0 {
                                est_rd_0 = estimate_yrd_for_sb(
                                    cpi,
                                    bsize,
                                    x,
                                    i64::MAX as i64,
                                    &raw mut est_rd_stats_0,
                                );
                            }
                            if est_rd_0 != i64::MAX as i64 {
                                best_rd_cur = ((rs2 + tmp_rate_mv + est_rd_stats_0.rate) as i64
                                    * (*x).rdmult as i64
                                    + (1 << 9 >> 1) as i64
                                    >> 9)
                                    + est_rd_stats_0.dist * (1 << RDDIV_BITS) as i64;
                                let mut rate_sum_0: i32 = 0;
                                let mut tmp_skip_txfm_sb_0: u8 = 0;
                                let mut dist_sum_0: i64 = 0;
                                let mut tmp_skip_sse_sb_0: i64 = 0;
                                (model_rd_sb_fn[MODELRD_TYPE_MASKED_COMPOUND as usize])
                                    .expect("non-null function pointer")(
                                    cpi,
                                    bsize,
                                    x,
                                    xd,
                                    0,
                                    0,
                                    &raw mut rate_sum_0,
                                    &raw mut dist_sum_0,
                                    &raw mut tmp_skip_txfm_sb_0,
                                    &raw mut tmp_skip_sse_sb_0,
                                    0 as *mut i32,
                                    0 as *mut i64,
                                    0 as *mut i64,
                                );
                                comp_model_rd_cur = ((rs2 + tmp_rate_mv + rate_sum_0) as i64
                                    * (*x).rdmult as i64
                                    + (1 << 9 >> 1) as i64
                                    >> 9)
                                    + dist_sum_0 * (1 << RDDIV_BITS) as i64;
                                backup_stats(
                                    cur_type,
                                    comp_rate.as_mut_ptr(),
                                    comp_dist.as_mut_ptr(),
                                    comp_model_rate.as_mut_ptr(),
                                    comp_model_dist.as_mut_ptr(),
                                    rate_sum_0,
                                    dist_sum_0,
                                    &raw mut est_rd_stats_0,
                                    comp_rs2.as_mut_ptr(),
                                    rs2,
                                );
                            }
                        }
                        if cur_type as i32 == COMPOUND_AVERAGE as i32 {
                            restore_dst_buf(xd, *tmp_dst, 1);
                        }
                        current_block_202 = 2;
                    } else if (*cpi).sf.inter_sf.enable_comp_wedge_search_using_model_rd == 0
                        && cur_type as i32 == COMPOUND_WEDGE as i32
                    {
                        let mut best_mask_index: i32 = 0;
                        let mut best_wedge_sign: i32 = 0;
                        let mut tmp_mv: [int_mv; 2] = [(*mbmi).mv[0], (*mbmi).mv[1]];
                        let mut best_rs2: i32 = 0;
                        let mut best_rate_mv: i32 = *rate_mv;
                        let mut wedge_mask_size: i32 = get_wedge_types_lookup(bsize);
                        let need_mask_search: i32 = ((*args).wedge_index == -1) as i32;
                        let wedge_newmv_search: i32 = (have_newmv_in_inter_mode(this_mode) != 0
                            && (*cpi).sf.inter_sf.disable_interinter_wedge_newmv_search == 0)
                            as i32;
                        if need_mask_search != 0 && wedge_newmv_search == 0
                            || (*cpi).sf.inter_sf.skip_interinter_wedge_search_based_on_mse != 0
                        {
                            av1_build_inter_predictors_for_planes_single_buf(
                                xd,
                                bsize,
                                0,
                                0,
                                0,
                                preds0.as_mut_ptr(),
                                strides.as_mut_ptr(),
                            );
                            av1_build_inter_predictors_for_planes_single_buf(
                                xd,
                                bsize,
                                0,
                                0,
                                1,
                                preds1.as_mut_ptr(),
                                strides.as_mut_ptr(),
                            );
                            if (*cpi).sf.inter_sf.skip_interinter_wedge_search_based_on_mse != 0 {
                                let mut sse: u32 = 0;
                                if is_cur_buf_hbd(xd) != 0 {
                                    ((*(*cpi).ppi).fn_ptr[bsize as usize].vf)
                                        .expect("non-null function pointer")(
                                        (*preds0.as_mut_ptr() as usize >> 1) as *mut u8,
                                        *strides.as_mut_ptr(),
                                        (*preds1.as_mut_ptr() as usize >> 1) as *mut u8,
                                        *strides.as_mut_ptr(),
                                        &raw mut sse,
                                    );
                                } else {
                                    ((*(*cpi).ppi).fn_ptr[bsize as usize].vf)
                                        .expect("non-null function pointer")(
                                        *preds0.as_mut_ptr(),
                                        *strides.as_mut_ptr(),
                                        *preds1.as_mut_ptr(),
                                        *strides.as_mut_ptr(),
                                        &raw mut sse,
                                    );
                                }
                                let mse: u32 = sse.wrapping_add(
                                    (1 << num_pels_log2_lookup[bsize as usize] as i32 >> 1) as u32,
                                ) >> num_pels_log2_lookup[bsize as usize] as i32;
                                if mse < 512 as u32 {
                                    current_block_202 = 0;
                                } else {
                                    current_block_202 = 3;
                                }
                            } else {
                                current_block_202 = 3;
                            }
                        } else {
                            current_block_202 = 3;
                        }
                        match current_block_202 {
                            0 => {}
                            _ => {
                                let mut wedge_mask: i32 = 0;
                                while wedge_mask < wedge_mask_size && need_mask_search != 0 {
                                    let mut wedge_sign: i32 = 0;
                                    while wedge_sign < 2 {
                                        tmp_rate_mv = *rate_mv;
                                        (*mbmi).interinter_comp.wedge_index = wedge_mask as i8;
                                        (*mbmi).interinter_comp.wedge_sign = wedge_sign as i8;
                                        rs2 = masked_type_cost[cur_type as usize];
                                        rs2 += get_interinter_compound_mask_rate(
                                            &raw mut (*x).mode_costs,
                                            mbmi,
                                        );
                                        mode_rd = ((rs2 + (*rd_stats).rate) as i64
                                            * (*x).rdmult as i64
                                            + (1 << 9 >> 1) as i64
                                            >> 9)
                                            + (0 * (1 << RDDIV_BITS)) as i64;
                                        if !(mode_rd >= ref_best_rd / 2 as i64) {
                                            if wedge_newmv_search != 0 {
                                                tmp_rate_mv = av1_interinter_compound_motion_search(
                                                    cpi, x, cur_mv, bsize, this_mode,
                                                );
                                                av1_enc_build_inter_predictor(
                                                    cm,
                                                    xd,
                                                    mi_row,
                                                    mi_col,
                                                    orig_dst,
                                                    bsize,
                                                    AOM_PLANE_Y,
                                                    AOM_PLANE_Y,
                                                );
                                            } else {
                                                av1_build_wedge_inter_predictor_from_buf(
                                                    xd,
                                                    bsize,
                                                    0,
                                                    0,
                                                    preds0.as_mut_ptr(),
                                                    strides.as_mut_ptr(),
                                                    preds1.as_mut_ptr(),
                                                    strides.as_mut_ptr(),
                                                );
                                            }
                                            let mut est_rd_stats_1: RD_STATS = RD_STATS {
                                                rate: 0,
                                                zero_rate: 0,
                                                dist: 0,
                                                rdcost: 0,
                                                sse: 0,
                                                skip_txfm: 0,
                                            };
                                            let mut this_rd_cur: i64 = i64::MAX as i64;
                                            let eval_txfm_1: i32 = prune_mode_by_skip_rd(
                                                cpi,
                                                x,
                                                xd,
                                                bsize,
                                                ref_skip_rd,
                                                rs2 + *rate_mv,
                                            );
                                            if eval_txfm_1 != 0 {
                                                this_rd_cur = estimate_yrd_for_sb(
                                                    cpi,
                                                    bsize,
                                                    x,
                                                    if best_rd_cur < ref_best_rd {
                                                        best_rd_cur
                                                    } else {
                                                        ref_best_rd
                                                    },
                                                    &raw mut est_rd_stats_1,
                                                );
                                            }
                                            if this_rd_cur < i64::MAX as i64 {
                                                this_rd_cur =
                                                    ((rs2 + tmp_rate_mv + est_rd_stats_1.rate)
                                                        as i64
                                                        * (*x).rdmult as i64
                                                        + (1 << 9 >> 1) as i64
                                                        >> 9)
                                                        + est_rd_stats_1.dist
                                                            * (1 << RDDIV_BITS) as i64;
                                            }
                                            if this_rd_cur < best_rd_cur {
                                                best_mask_index = wedge_mask;
                                                best_wedge_sign = wedge_sign;
                                                best_rd_cur = this_rd_cur;
                                                tmp_mv[0] = (*mbmi).mv[0];
                                                tmp_mv[1] = (*mbmi).mv[1];
                                                best_rate_mv = tmp_rate_mv;
                                                best_rs2 = rs2;
                                            }
                                        }
                                        wedge_sign += 1;
                                    }
                                    if (*cpi).sf.inter_sf.enable_fast_wedge_mask_search != 0 {
                                        let idx_before_asym_oblique: i32 = 7;
                                        let last_oblique_sym_idx: i32 = 3;
                                        if wedge_mask == idx_before_asym_oblique {
                                            if best_mask_index > last_oblique_sym_idx {
                                                break;
                                            }
                                            let asym_mask_idx: [i32; 4] = [7, 11, 13, 9];
                                            wedge_mask = asym_mask_idx[best_mask_index as usize];
                                            wedge_mask_size = wedge_mask + 3;
                                        }
                                    }
                                    wedge_mask += 1;
                                }
                                if need_mask_search != 0 {
                                    if save_mask_search_results(
                                        this_mode,
                                        (*cpi).sf.inter_sf.reuse_mask_search_results,
                                    ) != 0
                                    {
                                        (*args).wedge_index = best_mask_index;
                                        (*args).wedge_sign = best_wedge_sign;
                                    }
                                } else {
                                    (*mbmi).interinter_comp.wedge_index = (*args).wedge_index as i8;
                                    (*mbmi).interinter_comp.wedge_sign = (*args).wedge_sign as i8;
                                    rs2 = masked_type_cost[cur_type as usize];
                                    rs2 += get_interinter_compound_mask_rate(
                                        &raw mut (*x).mode_costs,
                                        mbmi,
                                    );
                                    if wedge_newmv_search != 0 {
                                        tmp_rate_mv = av1_interinter_compound_motion_search(
                                            cpi, x, cur_mv, bsize, this_mode,
                                        );
                                    }
                                    best_mask_index = (*args).wedge_index;
                                    best_wedge_sign = (*args).wedge_sign;
                                    tmp_mv[0] = (*mbmi).mv[0];
                                    tmp_mv[1] = (*mbmi).mv[1];
                                    best_rate_mv = tmp_rate_mv;
                                    best_rs2 = masked_type_cost[cur_type as usize];
                                    best_rs2 += get_interinter_compound_mask_rate(
                                        &raw mut (*x).mode_costs,
                                        mbmi,
                                    );
                                    av1_enc_build_inter_predictor(
                                        cm,
                                        xd,
                                        mi_row,
                                        mi_col,
                                        orig_dst,
                                        bsize,
                                        AOM_PLANE_Y,
                                        AOM_PLANE_Y,
                                    );
                                    let eval_txfm_2: i32 = prune_mode_by_skip_rd(
                                        cpi,
                                        x,
                                        xd,
                                        bsize,
                                        ref_skip_rd,
                                        best_rs2 + *rate_mv,
                                    );
                                    if eval_txfm_2 != 0 {
                                        let mut est_rd_stats_2: RD_STATS = RD_STATS {
                                            rate: 0,
                                            zero_rate: 0,
                                            dist: 0,
                                            rdcost: 0,
                                            sse: 0,
                                            skip_txfm: 0,
                                        };
                                        estimate_yrd_for_sb(
                                            cpi,
                                            bsize,
                                            x,
                                            i64::MAX as i64,
                                            &raw mut est_rd_stats_2,
                                        );
                                        best_rd_cur =
                                            ((best_rs2 + tmp_rate_mv + est_rd_stats_2.rate) as i64
                                                * (*x).rdmult as i64
                                                + (1 << 9 >> 1) as i64
                                                >> 9)
                                                + est_rd_stats_2.dist * (1 << RDDIV_BITS) as i64;
                                    }
                                }
                                (*mbmi).interinter_comp.wedge_index = best_mask_index as i8;
                                (*mbmi).interinter_comp.wedge_sign = best_wedge_sign as i8;
                                (*mbmi).mv[0] = tmp_mv[0];
                                (*mbmi).mv[1] = tmp_mv[1];
                                tmp_rate_mv = best_rate_mv;
                                rs2 = best_rs2;
                                current_block_202 = 2;
                            }
                        }
                    } else {
                        if enable_fast_compound_mode_search == 0
                            && cur_type as i32 == COMPOUND_DIFFWTD as i32
                        {
                            let mut tmp_mv_0: [int_mv; 2] = [int_mv { as_int: 0 }; 2];
                            let mut best_mask_index_0: i32 = 0;
                            rs2 +=
                                get_interinter_compound_mask_rate(&raw mut (*x).mode_costs, mbmi);
                            let need_mask_search_0: i32 = ((*args).diffwtd_index == -1) as i32;
                            let mut mask_index: i32 = 0;
                            while mask_index < 2 && need_mask_search_0 != 0 {
                                tmp_rate_mv = *rate_mv;
                                (*mbmi).interinter_comp.mask_type = mask_index as DIFFWTD_MASK_TYPE;
                                if have_newmv_in_inter_mode(this_mode) != 0 {
                                    let mask_value_0: i32 = if mask_index == 0 { 38 } else { 26 };
                                    memset(
                                        (*xd).seg_mask as *mut core::ffi::c_void,
                                        mask_value_0,
                                        (::core::mem::size_of::<u8>() as usize)
                                            .wrapping_mul(2 as usize)
                                            .wrapping_mul(MAX_SB_SQUARE as usize),
                                    );
                                    tmp_rate_mv = av1_interinter_compound_motion_search(
                                        cpi, x, cur_mv, bsize, this_mode,
                                    );
                                }
                                av1_enc_build_inter_predictor(
                                    cm,
                                    xd,
                                    mi_row,
                                    mi_col,
                                    orig_dst,
                                    bsize,
                                    AOM_PLANE_Y,
                                    AOM_PLANE_Y,
                                );
                                let mut est_rd_stats_3: RD_STATS = RD_STATS {
                                    rate: 0,
                                    zero_rate: 0,
                                    dist: 0,
                                    rdcost: 0,
                                    sse: 0,
                                    skip_txfm: 0,
                                };
                                let mut this_rd_cur_0: i64 = i64::MAX as i64;
                                let eval_txfm_3: i32 = prune_mode_by_skip_rd(
                                    cpi,
                                    x,
                                    xd,
                                    bsize,
                                    ref_skip_rd,
                                    rs2 + *rate_mv,
                                );
                                if eval_txfm_3 != 0 {
                                    this_rd_cur_0 = estimate_yrd_for_sb(
                                        cpi,
                                        bsize,
                                        x,
                                        ref_best_rd,
                                        &raw mut est_rd_stats_3,
                                    );
                                }
                                if this_rd_cur_0 < i64::MAX as i64 {
                                    this_rd_cur_0 = ((rs2 + tmp_rate_mv + est_rd_stats_3.rate)
                                        as i64
                                        * (*x).rdmult as i64
                                        + (1 << 9 >> 1) as i64
                                        >> 9)
                                        + est_rd_stats_3.dist * (1 << RDDIV_BITS) as i64;
                                }
                                if this_rd_cur_0 < best_rd_cur {
                                    best_rd_cur = this_rd_cur_0;
                                    best_mask_index_0 = (*mbmi).interinter_comp.mask_type as i32;
                                    tmp_mv_0[0] = (*mbmi).mv[0];
                                    tmp_mv_0[1] = (*mbmi).mv[1];
                                }
                                mask_index += 1;
                            }
                            if need_mask_search_0 != 0 {
                                if save_mask_search_results(this_mode, 0) != 0 {
                                    (*args).diffwtd_index = best_mask_index_0;
                                }
                            } else {
                                (*mbmi).interinter_comp.mask_type =
                                    (*args).diffwtd_index as DIFFWTD_MASK_TYPE;
                                rs2 = masked_type_cost[cur_type as usize];
                                rs2 += get_interinter_compound_mask_rate(
                                    &raw mut (*x).mode_costs,
                                    mbmi,
                                );
                                let mask_value_1: i32 =
                                    if (*mbmi).interinter_comp.mask_type as i32 == 0 {
                                        38
                                    } else {
                                        26
                                    };
                                memset(
                                    (*xd).seg_mask as *mut core::ffi::c_void,
                                    mask_value_1,
                                    (::core::mem::size_of::<u8>() as usize)
                                        .wrapping_mul(2 as usize)
                                        .wrapping_mul(MAX_SB_SQUARE as usize),
                                );
                                if have_newmv_in_inter_mode(this_mode) != 0 {
                                    tmp_rate_mv = av1_interinter_compound_motion_search(
                                        cpi, x, cur_mv, bsize, this_mode,
                                    );
                                }
                                best_mask_index_0 = (*mbmi).interinter_comp.mask_type as i32;
                                tmp_mv_0[0] = (*mbmi).mv[0];
                                tmp_mv_0[1] = (*mbmi).mv[1];
                                av1_enc_build_inter_predictor(
                                    cm,
                                    xd,
                                    mi_row,
                                    mi_col,
                                    orig_dst,
                                    bsize,
                                    AOM_PLANE_Y,
                                    AOM_PLANE_Y,
                                );
                                let mut est_rd_stats_4: RD_STATS = RD_STATS {
                                    rate: 0,
                                    zero_rate: 0,
                                    dist: 0,
                                    rdcost: 0,
                                    sse: 0,
                                    skip_txfm: 0,
                                };
                                let mut this_rd_cur_1: i64 = i64::MAX as i64;
                                let eval_txfm_4: i32 = prune_mode_by_skip_rd(
                                    cpi,
                                    x,
                                    xd,
                                    bsize,
                                    ref_skip_rd,
                                    rs2 + *rate_mv,
                                );
                                if eval_txfm_4 != 0 {
                                    this_rd_cur_1 = estimate_yrd_for_sb(
                                        cpi,
                                        bsize,
                                        x,
                                        ref_best_rd,
                                        &raw mut est_rd_stats_4,
                                    );
                                }
                                if this_rd_cur_1 < i64::MAX as i64 {
                                    best_rd_cur = ((rs2 + tmp_rate_mv + est_rd_stats_4.rate)
                                        as i64
                                        * (*x).rdmult as i64
                                        + (1 << 9 >> 1) as i64
                                        >> 9)
                                        + est_rd_stats_4.dist * (1 << RDDIV_BITS) as i64;
                                }
                            }
                            (*mbmi).interinter_comp.mask_type =
                                best_mask_index_0 as DIFFWTD_MASK_TYPE;
                            (*mbmi).mv[0] = tmp_mv_0[0];
                            (*mbmi).mv[1] = tmp_mv_0[1];
                        } else {
                            let mut eval_masked_comp_type: bool = 1 != 0;
                            if *rd != i64::MAX as i64 && cur_type as i32 == COMPOUND_DIFFWTD as i32
                            {
                                let max_comp_type_rd_threshold_mul: i32 =
                                    comp_type_rd_threshold_mul
                                        [(*cpi).sf.inter_sf.prune_comp_type_by_comp_avg as usize];
                                let max_comp_type_rd_threshold_div: i32 =
                                    comp_type_rd_threshold_div
                                        [(*cpi).sf.inter_sf.prune_comp_type_by_comp_avg as usize];
                                let approx_rd: i64 = *rd / max_comp_type_rd_threshold_div as i64
                                    * max_comp_type_rd_threshold_mul as i64;
                                if approx_rd >= ref_best_rd {
                                    eval_masked_comp_type = 0 != 0;
                                }
                            }
                            if eval_masked_comp_type {
                                let tmp_rd_thresh_0: i64 =
                                    if *rd < rd_thresh { *rd } else { rd_thresh };
                                best_rd_cur = masked_compound_type_rd(
                                    cpi,
                                    x,
                                    cur_mv,
                                    bsize,
                                    this_mode,
                                    &raw mut rs2,
                                    *rate_mv,
                                    orig_dst,
                                    &raw mut tmp_rate_mv,
                                    preds0.as_mut_ptr(),
                                    preds1.as_mut_ptr(),
                                    (*buffers).residual1,
                                    (*buffers).diff10,
                                    strides.as_mut_ptr(),
                                    (*rd_stats).rate,
                                    tmp_rd_thresh_0,
                                    &raw mut calc_pred_masked_compound,
                                    comp_rate.as_mut_ptr(),
                                    comp_dist.as_mut_ptr(),
                                    comp_model_rate.as_mut_ptr(),
                                    comp_model_dist.as_mut_ptr(),
                                    best_type_stats.comp_best_model_rd,
                                    &raw mut comp_model_rd_cur,
                                    comp_rs2.as_mut_ptr(),
                                    ref_skip_rd,
                                );
                            }
                        }
                        current_block_202 = 2;
                    }
                    match current_block_202 {
                        0 => {}
                        _ => {
                            if best_rd_cur < *rd {
                                update_best_info(
                                    mbmi,
                                    rd,
                                    &raw mut best_type_stats,
                                    best_rd_cur,
                                    comp_model_rd_cur,
                                    rs2,
                                );
                                if have_newmv_in_inter_mode(this_mode) != 0 {
                                    update_mask_best_mv(
                                        mbmi,
                                        best_mv.as_mut_ptr(),
                                        &raw mut best_tmp_rate_mv,
                                        tmp_rate_mv,
                                    );
                                }
                            }
                            if cur_type as i32 == COMPOUND_AVERAGE as i32 {
                                let skip_cmp_using_top_cmp_avg_est_rd_lvl: i32 =
                                    (*cpi).sf.inter_sf.skip_cmp_using_top_cmp_avg_est_rd_lvl;
                                push_comp_avg_est_rd(
                                    ((*x).top_comp_avg_est_rd).as_mut_ptr(),
                                    best_rd_cur,
                                    skip_cmp_using_top_cmp_avg_est_rd_lvl,
                                );
                                if prune_comp_eval_using_comp_avg_est_rd(
                                    ((*x).top_comp_avg_est_rd).as_mut_ptr(),
                                    best_rd_cur,
                                    ref_best_rd,
                                    skip_cmp_using_top_cmp_avg_est_rd_lvl,
                                ) {
                                    *rd = i64::MAX as i64;
                                    restore_dst_buf(xd, *orig_dst, 1);
                                    return 0;
                                }
                            }
                            (*mbmi).mv[0].as_int = (*cur_mv.offset(0)).as_int;
                            (*mbmi).mv[1].as_int = (*cur_mv.offset(1)).as_int;
                        }
                    }
                }
            }
            _ => {}
        }
        i += 1;
    }
    (*mbmi).set_comp_group_idx(
        (if (best_type_stats.best_compound_data.type_0 as i32) < COMPOUND_WEDGE as i32 {
            0
        } else {
            1
        }) as u8 as u8,
    );
    (*mbmi).set_compound_idx(
        !(best_type_stats.best_compound_data.type_0 as i32 == COMPOUND_DISTWTD as i32) as i32 as u8
            as u8,
    );
    (*mbmi).interinter_comp = best_type_stats.best_compound_data;
    if have_newmv_in_inter_mode(this_mode) != 0 {
        (*mbmi).mv[0].as_int = best_mv[0].as_int;
        (*mbmi).mv[1].as_int = best_mv[1].as_int;
        (*rd_stats).rate += best_tmp_rate_mv - *rate_mv;
        *rate_mv = best_tmp_rate_mv;
    }
    if this_mode as i32 == NEW_NEWMV as i32 {
        (*args).cmp_mode[ref_frame as usize] = (*mbmi).interinter_comp.type_0 as i32;
    }
    restore_dst_buf(xd, *orig_dst, 1);
    if match_found == 0 {
        save_comp_rd_search_stat(
            x,
            mbmi,
            comp_rate.as_mut_ptr(),
            comp_dist.as_mut_ptr(),
            comp_model_rate.as_mut_ptr(),
            comp_model_dist.as_mut_ptr(),
            cur_mv,
            comp_rs2.as_mut_ptr(),
        );
    }
    return best_type_stats.best_compmode_interinter_cost;
}
