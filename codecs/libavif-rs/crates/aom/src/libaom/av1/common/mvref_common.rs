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

// Ported from upstream/aom/av1/common/mvref_common.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::aom::aom_codec::aom_internal_error;
use crate::platform::libm::qsort;
use crate::types::*;
use libc::{abs, memcpy, memset};

#[derive(Copy, Clone)]
#[repr(C)]
pub struct REF_FRAME_INFO {
    pub map_idx: i32,
    pub buf: *mut RefCntBuffer,
    pub sort_idx: i32,
}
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
#[inline]
extern "C-unwind" fn block_center_x(mi_col: i32, bs: BLOCK_SIZE) -> i32 {
    let bw: i32 = block_size_wide[bs as usize] as i32;
    return mi_col * MI_SIZE + bw / 2 - 1;
}
#[inline]
extern "C-unwind" fn block_center_y(mi_row: i32, bs: BLOCK_SIZE) -> i32 {
    let bh: i32 = block_size_high[bs as usize] as i32;
    return mi_row * MI_SIZE + bh / 2 - 1;
}
#[inline]
extern "C-unwind" fn convert_to_trans_prec(allow_hp: i32, coor: i32) -> i32 {
    if allow_hp != 0 {
        return if coor < 0 {
            -(-coor + (1 << 16 - 3 >> 1) >> 16 - 3)
        } else {
            coor + (1 << 16 - 3 >> 1) >> 16 - 3
        };
    } else {
        return (if coor < 0 {
            -(-coor + (1 << 16 - 2 >> 1) >> 16 - 2)
        } else {
            coor + (1 << 16 - 2 >> 1) >> 16 - 2
        }) * 2;
    };
}
#[inline]
unsafe extern "C-unwind" fn integer_mv_precision(mv: *mut MV) {
    let mut mod_0: i32 = (*mv).row as i32 % 8;
    if mod_0 != 0 {
        (*mv).row = ((*mv).row as i32 - mod_0) as i16;
        if abs(mod_0) > 4 {
            if mod_0 > 0 {
                (*mv).row = ((*mv).row as i32 + 8) as i16;
            } else {
                (*mv).row = ((*mv).row as i32 - 8) as i16;
            }
        }
    }
    mod_0 = (*mv).col as i32 % 8;
    if mod_0 != 0 {
        (*mv).col = ((*mv).col as i32 - mod_0) as i16;
        if abs(mod_0) > 4 {
            if mod_0 > 0 {
                (*mv).col = ((*mv).col as i32 + 8) as i16;
            } else {
                (*mv).col = ((*mv).col as i32 - 8) as i16;
            }
        }
    }
}
#[inline]
unsafe extern "C-unwind" fn gm_get_motion_vector(
    gm: *const WarpedMotionParams,
    allow_hp: i32,
    bsize: BLOCK_SIZE,
    mi_col: i32,
    mi_row: i32,
    is_integer: i32,
) -> int_mv {
    let mut res: int_mv = int_mv { as_int: 0 };
    if (*gm).wmtype as i32 == IDENTITY as i32 {
        res.as_int = 0 as u32;
        return res;
    }
    let mat: *const i32 = ((*gm).wmmat).as_ptr();
    let mut x: i32 = 0;
    let mut y: i32 = 0;
    let mut tx: i32 = 0;
    let mut ty: i32 = 0;
    if (*gm).wmtype as i32 == TRANSLATION as i32 {
        res.as_mv.row = ((*gm).wmmat[0] >> GM_TRANS_ONLY_PREC_DIFF) as i16;
        res.as_mv.col = ((*gm).wmmat[1] >> GM_TRANS_ONLY_PREC_DIFF) as i16;
        if cfg!(debug_assertions) as i32 != 0
            && !(1 & (res.as_mv.row as i32 | res.as_mv.col as i32) == 0 || allow_hp != 0)
        {
            crate::platform::ferrisma_assert_fail(
                b"IMPLIES(1 & (res.as_mv.row | res.as_mv.col), allow_hp)\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/common/mv.h\0" as *const u8 as *const core::ffi::c_char,
                268 as u32,
                (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                    *b"gm_get_motion_vector\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        if is_integer != 0 {
            integer_mv_precision(&raw mut res.as_mv);
        }
        return res;
    }
    x = block_center_x(mi_col, bsize);
    y = block_center_y(mi_row, bsize);
    if (*gm).wmtype as i32 == ROTZOOM as i32 {
        if cfg!(debug_assertions) as i32 != 0 && !((*gm).wmmat[5] == (*gm).wmmat[2]) {
            crate::platform::ferrisma_assert_fail(
                b"gm->wmmat[5] == gm->wmmat[2]\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/mv.h\0" as *const u8 as *const core::ffi::c_char,
                279 as u32,
                (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                    *b"gm_get_motion_vector\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        if cfg!(debug_assertions) as i32 != 0 && !((*gm).wmmat[4] == -(*gm).wmmat[3]) {
            crate::platform::ferrisma_assert_fail(
                b"gm->wmmat[4] == -gm->wmmat[3]\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/mv.h\0" as *const u8 as *const core::ffi::c_char,
                280 as u32,
                (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                    *b"gm_get_motion_vector\0",
                ))
                .as_ptr(),
            );
        } else {
        };
    }
    let xc: i32 =
        (*mat.offset(2) - (1 << WARPEDMODEL_PREC_BITS)) * x + *mat.offset(3) * y + *mat.offset(0);
    let yc: i32 =
        *mat.offset(4) * x + (*mat.offset(5) - (1 << WARPEDMODEL_PREC_BITS)) * y + *mat.offset(1);
    tx = convert_to_trans_prec(allow_hp, xc);
    ty = convert_to_trans_prec(allow_hp, yc);
    res.as_mv.row = ty as i16;
    res.as_mv.col = tx as i16;
    if is_integer != 0 {
        integer_mv_precision(&raw mut res.as_mv);
    }
    return res;
}
#[inline]
unsafe extern "C-unwind" fn clamp_mv(mv: *mut MV, mv_limits: *const SubpelMvLimits) {
    (*mv).col = clamp((*mv).col as i32, (*mv_limits).col_min, (*mv_limits).col_max) as i16;
    (*mv).row = clamp((*mv).row as i32, (*mv_limits).row_min, (*mv_limits).row_max) as i16;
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
unsafe extern "C-unwind" fn is_intrabc_block(mbmi: *const MB_MODE_INFO) -> i32 {
    return (*mbmi).use_intrabc() as i32;
}
#[inline]
unsafe extern "C-unwind" fn is_inter_block(mbmi: *const MB_MODE_INFO) -> i32 {
    return (is_intrabc_block(mbmi) != 0 || (*mbmi).ref_frame[0] as i32 > INTRA_FRAME as i32)
        as i32;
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
unsafe extern "C-unwind" fn clamp_mv_ref(mv: *mut MV, bw: i32, bh: i32, xd: *const MACROBLOCKD) {
    let mv_limits: SubpelMvLimits = {
        let init = SubpelMvLimits {
            col_min: (*xd).mb_to_left_edge - bw * 8 - MV_BORDER,
            col_max: (*xd).mb_to_right_edge + bw * 8 + MV_BORDER,
            row_min: (*xd).mb_to_top_edge - bh * 8 - MV_BORDER,
            row_max: (*xd).mb_to_bottom_edge + bh * 8 + MV_BORDER,
        };
        init
    };
    clamp_mv(mv, &mv_limits);
}
#[inline]
unsafe extern "C-unwind" fn get_block_mv(candidate: *const MB_MODE_INFO, which_mv: i32) -> int_mv {
    return (*candidate).mv[which_mv as usize];
}
#[inline]
unsafe extern "C-unwind" fn is_inside(
    tile: *const TileInfo,
    mi_col: i32,
    mi_row: i32,
    mi_pos: *const POSITION,
) -> i32 {
    return !(mi_row + (*mi_pos).row < (*tile).mi_row_start
        || mi_col + (*mi_pos).col < (*tile).mi_col_start
        || mi_row + (*mi_pos).row >= (*tile).mi_row_end
        || mi_col + (*mi_pos).col >= (*tile).mi_col_end) as i32;
}
#[inline]
unsafe extern "C-unwind" fn find_valid_row_offset(
    tile: *const TileInfo,
    mi_row: i32,
    row_offset: i32,
) -> i32 {
    return clamp(
        row_offset,
        (*tile).mi_row_start - mi_row,
        (*tile).mi_row_end - mi_row - 1,
    );
}
#[inline]
unsafe extern "C-unwind" fn find_valid_col_offset(
    tile: *const TileInfo,
    mi_col: i32,
    col_offset: i32,
) -> i32 {
    return clamp(
        col_offset,
        (*tile).mi_col_start - mi_col,
        (*tile).mi_col_end - mi_col - 1,
    );
}
#[inline]
unsafe extern "C-unwind" fn lower_mv_precision(mv: *mut MV, allow_hp: i32, is_integer: i32) {
    if is_integer != 0 {
        integer_mv_precision(mv);
    } else if allow_hp == 0 {
        if (*mv).row as i32 & 1 != 0 {
            (*mv).row = ((*mv).row as i32 + if (*mv).row as i32 > 0 { -1 } else { 1 }) as i16;
        }
        if (*mv).col as i32 & 1 != 0 {
            (*mv).col = ((*mv).col as i32 + if (*mv).col as i32 > 0 { -1 } else { 1 }) as i16;
        }
    }
}
static mut ref_frame_map: [[MV_REFERENCE_FRAME; 2]; 21] = [
    [
        LAST_FRAME as i32 as MV_REFERENCE_FRAME,
        BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
    ],
    [
        LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
        BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
    ],
    [
        LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
        BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
    ],
    [
        GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
        BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
    ],
    [
        LAST_FRAME as i32 as MV_REFERENCE_FRAME,
        ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
    ],
    [
        LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
        ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
    ],
    [
        LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
        ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
    ],
    [
        GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
        ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
    ],
    [
        LAST_FRAME as i32 as MV_REFERENCE_FRAME,
        ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
    ],
    [
        LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
        ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
    ],
    [
        LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
        ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
    ],
    [
        GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
        ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
    ],
    [
        LAST_FRAME as i32 as MV_REFERENCE_FRAME,
        LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
    ],
    [
        LAST_FRAME as i32 as MV_REFERENCE_FRAME,
        LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
    ],
    [
        LAST_FRAME as i32 as MV_REFERENCE_FRAME,
        GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
    ],
    [
        BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
        ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
    ],
    [
        LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
        LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
    ],
    [
        LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
        GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
    ],
    [
        LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
        GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
    ],
    [
        BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
        ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
    ],
    [
        ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
        ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
    ],
];
#[inline]
unsafe extern "C-unwind" fn av1_set_ref_frame(
    rf: *mut MV_REFERENCE_FRAME,
    ref_frame_type: MV_REFERENCE_FRAME,
) {
    if ref_frame_type as i32 >= REF_FRAMES as i32 {
        *rf.offset(0) = ref_frame_map[(ref_frame_type as i32 - REF_FRAMES as i32) as usize][0];
        *rf.offset(1) = ref_frame_map[(ref_frame_type as i32 - REF_FRAMES as i32) as usize][1];
    } else {
        if cfg!(debug_assertions) as i32 != 0 && !(ref_frame_type as i32 > NONE_FRAME as i32) {
            crate::platform::ferrisma_assert_fail(
                b"ref_frame_type > NONE_FRAME\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/mvref_common.h\0" as *const u8
                    as *const core::ffi::c_char,
                158 as u32,
                (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(
                    *b"av1_set_ref_frame\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        *rf.offset(0) = ref_frame_type;
        *rf.offset(1) = NONE_FRAME as i32 as MV_REFERENCE_FRAME;
    };
}
static div_mult: [i32; 32] = [
    0, 16384, 8192, 5461, 4096, 3276, 2730, 2340, 2048, 1820, 1638, 1489, 1365, 1260, 1170, 1092,
    1024, 963, 910, 862, 819, 780, 744, 712, 682, 655, 630, 606, 585, 564, 546, 528,
];
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_get_mv_projection")]
pub unsafe extern "C-unwind" fn av1_get_mv_projection(
    output: *mut MV,
    ref_0: MV,
    mut num: i32,
    mut den: i32,
) {
    den = if den < (1 << 5) - 1 {
        den
    } else {
        (1 << 5) - 1
    };
    num = if num > 0 {
        if num < (1 << 5) - 1 {
            num
        } else {
            (1 << 5) - 1
        }
    } else if num > -((1 << 5) - 1) {
        num
    } else {
        -((1 << 5) - 1)
    };
    let mv_row: i32 = if ref_0.row as i32 * num * div_mult[den as usize] < 0 {
        -(-(ref_0.row as i32 * num * div_mult[den as usize]) + (1 << 14 >> 1) >> 14)
    } else {
        ref_0.row as i32 * num * div_mult[den as usize] + (1 << 14 >> 1) >> 14
    };
    let mv_col: i32 = if ref_0.col as i32 * num * div_mult[den as usize] < 0 {
        -(-(ref_0.col as i32 * num * div_mult[den as usize]) + (1 << 14 >> 1) >> 14)
    } else {
        ref_0.col as i32 * num * div_mult[den as usize] + (1 << 14 >> 1) >> 14
    };
    let clamp_max: i32 = MV_UPP - 1;
    let clamp_min: i32 = MV_LOW + 1;
    (*output).row = clamp(mv_row, clamp_min, clamp_max) as i16;
    (*output).col = clamp(mv_col, clamp_min, clamp_max) as i16;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_copy_frame_mvs")]
pub unsafe extern "C-unwind" fn av1_copy_frame_mvs(
    cm: *const AV1_COMMON,
    mi: *const MB_MODE_INFO,
    mi_row: i32,
    mi_col: i32,
    mut x_mis: i32,
    mut y_mis: i32,
) {
    let frame_mvs_stride: i32 = (*cm).mi_params.mi_cols + (1 << 1 >> 1) >> 1;
    let mut frame_mvs: *mut MV_REF = ((*(*cm).cur_frame).mvs)
        .offset(((mi_row >> 1) * frame_mvs_stride) as isize)
        .offset((mi_col >> 1) as isize);
    x_mis = x_mis + (1 << 1 >> 1) >> 1;
    y_mis = y_mis + (1 << 1 >> 1) >> 1;
    let mut w: i32 = 0;
    let mut h: i32 = 0;
    h = 0;
    while h < y_mis {
        let mut mv: *mut MV_REF = frame_mvs;
        w = 0;
        while w < x_mis {
            (*mv).ref_frame = NONE_FRAME as i32 as MV_REFERENCE_FRAME;
            (*mv).mv.as_int = 0 as u32;
            let mut idx: i32 = 0;
            while idx < 2 {
                let ref_frame: MV_REFERENCE_FRAME = (*mi).ref_frame[idx as usize];
                if ref_frame as i32 > INTRA_FRAME as i32 {
                    let ref_idx: i8 = (*cm).ref_frame_side[ref_frame as usize];
                    if !(ref_idx != 0) {
                        if !(abs((*mi).mv[idx as usize].as_mv.row as i32) > REFMVS_LIMIT
                            || abs((*mi).mv[idx as usize].as_mv.col as i32) > REFMVS_LIMIT)
                        {
                            (*mv).ref_frame = ref_frame;
                            (*mv).mv.as_int = (*mi).mv[idx as usize].as_int;
                        }
                    }
                }
                idx += 1;
            }
            mv = mv.offset(1);
            w += 1;
        }
        frame_mvs = frame_mvs.offset(frame_mvs_stride as isize);
        h += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn add_ref_mv_candidate(
    candidate: *const MB_MODE_INFO,
    rf: *const MV_REFERENCE_FRAME,
    refmv_count: *mut u8,
    ref_match_count: *mut u8,
    newmv_count: *mut u8,
    ref_mv_stack: *mut CANDIDATE_MV,
    ref_mv_weight: *mut u16,
    gm_mv_candidates: *mut int_mv,
    gm_params: *const WarpedMotionParams,
    weight: u16,
) {
    if is_inter_block(candidate) == 0 {
        return;
    }
    if cfg!(debug_assertions) as i32 != 0 && !(weight as i32 % 2 == 0) {
        crate::platform::ferrisma_assert_fail(
            b"weight % 2 == 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/mvref_common.c\0" as *const u8 as *const core::ffi::c_char,
            82 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"add_ref_mv_candidate\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let mut index: i32 = 0;
    let mut ref_0: i32 = 0;
    if *rf.offset(1) as i32 == NONE_FRAME as i32 {
        ref_0 = 0;
        while ref_0 < 2 {
            if (*candidate).ref_frame[ref_0 as usize] as i32 == *rf.offset(0) as i32 {
                let is_gm_block: i32 = is_global_mv_block(
                    candidate,
                    (*gm_params.offset(*rf.offset(0) as isize)).wmtype,
                ) as i32;
                let this_refmv: int_mv = if is_gm_block != 0 {
                    *gm_mv_candidates.offset(0)
                } else {
                    get_block_mv(candidate, ref_0) as int_mv
                };
                index = 0;
                while index < *refmv_count as i32 {
                    if (*ref_mv_stack.offset(index as isize)).this_mv.as_int == this_refmv.as_int {
                        let fresh13 = &raw mut *ref_mv_weight.offset(index as isize);
                        *fresh13 = (*fresh13 as i32 + weight as i32) as u16;
                        break;
                    } else {
                        index += 1;
                    }
                }
                if index == *refmv_count as i32 && (*refmv_count as i32) < MAX_REF_MV_STACK_SIZE {
                    (*ref_mv_stack.offset(index as isize)).this_mv = this_refmv;
                    *ref_mv_weight.offset(index as isize) = weight;
                    *refmv_count = (*refmv_count).wrapping_add(1);
                }
                if have_newmv_in_inter_mode((*candidate).mode) != 0 {
                    *newmv_count = (*newmv_count).wrapping_add(1);
                }
                *ref_match_count = (*ref_match_count).wrapping_add(1);
            }
            ref_0 += 1;
        }
    } else if (*candidate).ref_frame[0] as i32 == *rf.offset(0) as i32
        && (*candidate).ref_frame[1] as i32 == *rf.offset(1) as i32
    {
        let mut this_refmv_0: [int_mv; 2] = [int_mv { as_int: 0 }; 2];
        ref_0 = 0;
        while ref_0 < 2 {
            if is_global_mv_block(
                candidate,
                (*gm_params.offset(*rf.offset(ref_0 as isize) as isize)).wmtype,
            ) != 0
            {
                this_refmv_0[ref_0 as usize] = *gm_mv_candidates.offset(ref_0 as isize);
            } else {
                this_refmv_0[ref_0 as usize] = get_block_mv(candidate, ref_0);
            }
            ref_0 += 1;
        }
        index = 0;
        while index < *refmv_count as i32 {
            if (*ref_mv_stack.offset(index as isize)).this_mv.as_int == this_refmv_0[0].as_int
                && (*ref_mv_stack.offset(index as isize)).comp_mv.as_int == this_refmv_0[1].as_int
            {
                let fresh14 = &raw mut *ref_mv_weight.offset(index as isize);
                *fresh14 = (*fresh14 as i32 + weight as i32) as u16;
                break;
            } else {
                index += 1;
            }
        }
        if index == *refmv_count as i32 && (*refmv_count as i32) < MAX_REF_MV_STACK_SIZE {
            (*ref_mv_stack.offset(index as isize)).this_mv = this_refmv_0[0];
            (*ref_mv_stack.offset(index as isize)).comp_mv = this_refmv_0[1];
            *ref_mv_weight.offset(index as isize) = weight;
            *refmv_count = (*refmv_count).wrapping_add(1);
        }
        if have_newmv_in_inter_mode((*candidate).mode) != 0 {
            *newmv_count = (*newmv_count).wrapping_add(1);
        }
        *ref_match_count = (*ref_match_count).wrapping_add(1);
    }
}
#[inline]
unsafe extern "C-unwind" fn scan_row_mbmi(
    cm: *const AV1_COMMON,
    xd: *const MACROBLOCKD,
    mi_col: i32,
    rf: *const MV_REFERENCE_FRAME,
    row_offset: i32,
    ref_mv_stack: *mut CANDIDATE_MV,
    ref_mv_weight: *mut u16,
    refmv_count: *mut u8,
    ref_match_count: *mut u8,
    newmv_count: *mut u8,
    gm_mv_candidates: *mut int_mv,
    max_row_offset: i32,
    processed_rows: *mut i32,
) {
    let mut end_mi: i32 = if ((*xd).width as i32) < (*cm).mi_params.mi_cols - mi_col {
        (*xd).width as i32
    } else {
        (*cm).mi_params.mi_cols - mi_col
    };
    end_mi = if end_mi < mi_size_wide[BLOCK_64X64 as i32 as usize] as i32 {
        end_mi
    } else {
        mi_size_wide[BLOCK_64X64 as i32 as usize] as i32
    };
    let width_8x8: i32 = mi_size_wide[BLOCK_8X8 as i32 as usize] as i32;
    let width_16x16: i32 = mi_size_wide[BLOCK_16X16 as i32 as usize] as i32;
    let mut col_offset: i32 = 0;
    if abs(row_offset) > 1 {
        col_offset = 1;
        if mi_col & 0x1 != 0 && ((*xd).width as i32) < width_8x8 {
            col_offset -= 1;
        }
    }
    let use_step_16: i32 = ((*xd).width as i32 >= 16) as i32;
    let candidate_mi0: *mut *mut MB_MODE_INFO =
        ((*xd).mi).offset((row_offset * (*xd).mi_stride) as isize);
    let mut i: i32 = 0;
    while i < end_mi {
        let candidate: *const MB_MODE_INFO = *candidate_mi0.offset((col_offset + i) as isize);
        let candidate_bsize: i32 = (*candidate).bsize as i32;
        let n4_w: i32 = mi_size_wide[candidate_bsize as usize] as i32;
        let mut len: i32 = if ((*xd).width as i32) < n4_w {
            (*xd).width as i32
        } else {
            n4_w
        };
        if use_step_16 != 0 {
            len = if width_16x16 > len { width_16x16 } else { len };
        } else if abs(row_offset) > 1 {
            len = if len > width_8x8 { len } else { width_8x8 };
        }
        let mut weight: u16 = 2 as u16;
        if (*xd).width as i32 >= width_8x8 && (*xd).width as i32 <= n4_w {
            let inc: u16 = (if (-max_row_offset + row_offset + 1)
                < mi_size_high[candidate_bsize as usize] as i32
            {
                -max_row_offset + row_offset + 1
            } else {
                mi_size_high[candidate_bsize as usize] as i32
            }) as u16;
            weight = (if weight as i32 > inc as i32 {
                weight as i32
            } else {
                inc as i32
            }) as u16;
            *processed_rows = inc as i32 - row_offset - 1;
        }
        add_ref_mv_candidate(
            candidate,
            rf,
            refmv_count,
            ref_match_count,
            newmv_count,
            ref_mv_stack,
            ref_mv_weight,
            gm_mv_candidates,
            ((*cm).global_motion).as_ptr(),
            (len * weight as i32) as u16,
        );
        i += len;
    }
}
#[inline]
unsafe extern "C-unwind" fn scan_col_mbmi(
    cm: *const AV1_COMMON,
    xd: *const MACROBLOCKD,
    mi_row: i32,
    rf: *const MV_REFERENCE_FRAME,
    col_offset: i32,
    ref_mv_stack: *mut CANDIDATE_MV,
    ref_mv_weight: *mut u16,
    refmv_count: *mut u8,
    ref_match_count: *mut u8,
    newmv_count: *mut u8,
    gm_mv_candidates: *mut int_mv,
    max_col_offset: i32,
    processed_cols: *mut i32,
) {
    let mut end_mi: i32 = if ((*xd).height as i32) < (*cm).mi_params.mi_rows - mi_row {
        (*xd).height as i32
    } else {
        (*cm).mi_params.mi_rows - mi_row
    };
    end_mi = if end_mi < mi_size_high[BLOCK_64X64 as i32 as usize] as i32 {
        end_mi
    } else {
        mi_size_high[BLOCK_64X64 as i32 as usize] as i32
    };
    let n8_h_8: i32 = mi_size_high[BLOCK_8X8 as i32 as usize] as i32;
    let n8_h_16: i32 = mi_size_high[BLOCK_16X16 as i32 as usize] as i32;
    let mut i: i32 = 0;
    let mut row_offset: i32 = 0;
    if abs(col_offset) > 1 {
        row_offset = 1;
        if mi_row & 0x1 != 0 && ((*xd).height as i32) < n8_h_8 {
            row_offset -= 1;
        }
    }
    let use_step_16: i32 = ((*xd).height as i32 >= 16) as i32;
    i = 0;
    while i < end_mi {
        let candidate: *const MB_MODE_INFO =
            *((*xd).mi).offset(((row_offset + i) * (*xd).mi_stride + col_offset) as isize);
        let candidate_bsize: i32 = (*candidate).bsize as i32;
        let n4_h: i32 = mi_size_high[candidate_bsize as usize] as i32;
        let mut len: i32 = if ((*xd).height as i32) < n4_h {
            (*xd).height as i32
        } else {
            n4_h
        };
        if use_step_16 != 0 {
            len = if n8_h_16 > len { n8_h_16 } else { len };
        } else if abs(col_offset) > 1 {
            len = if len > n8_h_8 { len } else { n8_h_8 };
        }
        let mut weight: i32 = 2;
        if (*xd).height as i32 >= n8_h_8 && (*xd).height as i32 <= n4_h {
            let inc: i32 = if (-max_col_offset + col_offset + 1)
                < mi_size_wide[candidate_bsize as usize] as i32
            {
                -max_col_offset + col_offset + 1
            } else {
                mi_size_wide[candidate_bsize as usize] as i32
            };
            weight = if weight > inc { weight } else { inc };
            *processed_cols = inc - col_offset - 1;
        }
        add_ref_mv_candidate(
            candidate,
            rf,
            refmv_count,
            ref_match_count,
            newmv_count,
            ref_mv_stack,
            ref_mv_weight,
            gm_mv_candidates,
            ((*cm).global_motion).as_ptr(),
            (len * weight) as u16,
        );
        i += len;
    }
}
#[inline]
unsafe extern "C-unwind" fn scan_blk_mbmi(
    cm: *const AV1_COMMON,
    xd: *const MACROBLOCKD,
    mi_row: i32,
    mi_col: i32,
    rf: *const MV_REFERENCE_FRAME,
    row_offset: i32,
    col_offset: i32,
    ref_mv_stack: *mut CANDIDATE_MV,
    ref_mv_weight: *mut u16,
    ref_match_count: *mut u8,
    newmv_count: *mut u8,
    gm_mv_candidates: *mut int_mv,
    refmv_count: *mut u8,
) {
    let tile: *const TileInfo = &(*xd).tile;
    let mut mi_pos: POSITION = position { row: 0, col: 0 };
    mi_pos.row = row_offset;
    mi_pos.col = col_offset;
    if is_inside(tile, mi_col, mi_row, &raw mut mi_pos) != 0 {
        let candidate: *const MB_MODE_INFO =
            *((*xd).mi).offset((mi_pos.row * (*xd).mi_stride + mi_pos.col) as isize);
        let len: i32 = mi_size_wide[BLOCK_8X8 as i32 as usize] as i32;
        add_ref_mv_candidate(
            candidate,
            rf,
            refmv_count,
            ref_match_count,
            newmv_count,
            ref_mv_stack,
            ref_mv_weight,
            gm_mv_candidates,
            ((*cm).global_motion).as_ptr(),
            (2 * len) as u16,
        );
    }
}
unsafe extern "C-unwind" fn has_top_right(
    cm: *const AV1_COMMON,
    xd: *const MACROBLOCKD,
    mi_row: i32,
    mi_col: i32,
    mut bs: i32,
) -> i32 {
    let sb_mi_size: i32 = mi_size_wide[(*(*cm).seq_params).sb_size as usize] as i32;
    let mask_row: i32 = mi_row & sb_mi_size - 1;
    let mask_col: i32 = mi_col & sb_mi_size - 1;
    if bs > mi_size_wide[BLOCK_64X64 as i32 as usize] as i32 {
        return 0;
    }
    let mut has_tr: i32 = !(mask_row & bs != 0 && mask_col & bs != 0) as i32;
    if cfg!(debug_assertions) as i32 != 0 && !(bs > 0 && bs & bs - 1 == 0) {
        crate::platform::ferrisma_assert_fail(
            b"bs > 0 && !(bs & (bs - 1))\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/mvref_common.c\0" as *const u8 as *const core::ffi::c_char,
            276 as u32,
            (::core::mem::transmute::<[u8; 14], [core::ffi::c_char; 14]>(*b"has_top_right\0"))
                .as_ptr(),
        );
    } else {
    };
    while bs < sb_mi_size {
        if !(mask_col & bs != 0) {
            break;
        }
        if mask_col & 2 * bs != 0 && mask_row & 2 * bs != 0 {
            has_tr = 0;
            break;
        } else {
            bs <<= 1;
        }
    }
    if ((*xd).width as i32) < (*xd).height as i32 {
        if !(*xd).is_last_vertical_rect {
            has_tr = 1;
        }
    }
    if (*xd).width as i32 > (*xd).height as i32 {
        if !(*xd).is_first_horizontal_rect {
            has_tr = 0;
        }
    }
    if (**((*xd).mi).offset(0)).partition as i32 == PARTITION_VERT_A as i32 {
        if (*xd).width as i32 == (*xd).height as i32 {
            if mask_row & bs != 0 {
                has_tr = 0;
            }
        }
    }
    return has_tr;
}
extern "C-unwind" fn check_sb_border(
    mi_row: i32,
    mi_col: i32,
    row_offset: i32,
    col_offset: i32,
) -> i32 {
    let sb_mi_size: i32 = mi_size_wide[BLOCK_64X64 as i32 as usize] as i32;
    let row: i32 = mi_row & sb_mi_size - 1;
    let col: i32 = mi_col & sb_mi_size - 1;
    if row + row_offset < 0
        || row + row_offset >= sb_mi_size
        || col + col_offset < 0
        || col + col_offset >= sb_mi_size
    {
        return 0;
    }
    return 1;
}
unsafe extern "C-unwind" fn add_tpl_ref_mv(
    cm: *const AV1_COMMON,
    xd: *const MACROBLOCKD,
    mi_row: i32,
    mi_col: i32,
    ref_frame: MV_REFERENCE_FRAME,
    blk_row: i32,
    blk_col: i32,
    gm_mv_candidates: *mut int_mv,
    refmv_count: *mut u8,
    ref_mv_stack: *mut CANDIDATE_MV,
    ref_mv_weight: *mut u16,
    mode_context: *mut i16,
) -> i32 {
    let mut mi_pos: POSITION = position { row: 0, col: 0 };
    mi_pos.row = if mi_row & 0x1 != 0 {
        blk_row
    } else {
        blk_row + 1
    };
    mi_pos.col = if mi_col & 0x1 != 0 {
        blk_col
    } else {
        blk_col + 1
    };
    if is_inside(&(*xd).tile, mi_col, mi_row, &raw mut mi_pos) == 0 {
        return 0;
    }
    let prev_frame_mvs: *const TPL_MV_REF = ((*cm).tpl_mvs)
        .offset(((mi_row + mi_pos.row >> 1) * ((*cm).mi_params.mi_stride >> 1)) as isize)
        .offset((mi_col + mi_pos.col >> 1) as isize);
    if (*prev_frame_mvs).mfmv0.as_int == INVALID_MV as u32 {
        return 0;
    }
    let mut rf: [MV_REFERENCE_FRAME; 2] = [0; 2];
    av1_set_ref_frame(rf.as_mut_ptr(), ref_frame);
    let weight_unit: u16 = 1 as u16;
    let cur_frame_index: i32 = (*(*cm).cur_frame).order_hint as i32;
    let buf_0: *const RefCntBuffer = get_ref_frame_buf(cm, rf[0]);
    let frame0_index: i32 = (*buf_0).order_hint as i32;
    let cur_offset_0: i32 = get_relative_dist(
        &raw mut (*(*cm).seq_params).order_hint_info,
        cur_frame_index,
        frame0_index,
    ) as i32;
    let mut idx: i32 = 0;
    let allow_high_precision_mv: i32 = (*cm).features.allow_high_precision_mv as i32;
    let force_integer_mv: i32 = (*cm).features.cur_frame_force_integer_mv as i32;
    let mut this_refmv: int_mv = int_mv { as_int: 0 };
    av1_get_mv_projection(
        &raw mut this_refmv.as_mv,
        (*prev_frame_mvs).mfmv0.as_mv,
        cur_offset_0,
        (*prev_frame_mvs).ref_frame_offset as i32,
    );
    lower_mv_precision(
        &raw mut this_refmv.as_mv,
        allow_high_precision_mv,
        force_integer_mv,
    );
    if rf[1] as i32 == NONE_FRAME as i32 {
        if blk_row == 0 && blk_col == 0 {
            if abs(this_refmv.as_mv.row as i32 - (*gm_mv_candidates.offset(0)).as_mv.row as i32)
                >= 16
                || abs(this_refmv.as_mv.col as i32 - (*gm_mv_candidates.offset(0)).as_mv.col as i32)
                    >= 16
            {
                let fresh15 = &raw mut *mode_context.offset(ref_frame as isize);
                *fresh15 = (*fresh15 as i32 | 1 << GLOBALMV_OFFSET) as i16;
            }
        }
        idx = 0;
        while idx < *refmv_count as i32 {
            if this_refmv.as_int == (*ref_mv_stack.offset(idx as isize)).this_mv.as_int {
                break;
            }
            idx += 1;
        }
        if idx < *refmv_count as i32 {
            let fresh16 = &raw mut *ref_mv_weight.offset(idx as isize);
            *fresh16 = (*fresh16 as i32 + 2 * weight_unit as i32) as u16;
        }
        if idx == *refmv_count as i32 && (*refmv_count as i32) < MAX_REF_MV_STACK_SIZE {
            (*ref_mv_stack.offset(idx as isize)).this_mv.as_int = this_refmv.as_int;
            *ref_mv_weight.offset(idx as isize) = (2 * weight_unit as i32) as u16;
            *refmv_count = (*refmv_count).wrapping_add(1);
        }
    } else {
        let buf_1: *const RefCntBuffer = get_ref_frame_buf(cm, rf[1]);
        let frame1_index: i32 = (*buf_1).order_hint as i32;
        let cur_offset_1: i32 = get_relative_dist(
            &raw mut (*(*cm).seq_params).order_hint_info,
            cur_frame_index,
            frame1_index,
        ) as i32;
        let mut comp_refmv: int_mv = int_mv { as_int: 0 };
        av1_get_mv_projection(
            &raw mut comp_refmv.as_mv,
            (*prev_frame_mvs).mfmv0.as_mv,
            cur_offset_1,
            (*prev_frame_mvs).ref_frame_offset as i32,
        );
        lower_mv_precision(
            &raw mut comp_refmv.as_mv,
            allow_high_precision_mv,
            force_integer_mv,
        );
        if blk_row == 0 && blk_col == 0 {
            if abs(this_refmv.as_mv.row as i32 - (*gm_mv_candidates.offset(0)).as_mv.row as i32)
                >= 16
                || abs(this_refmv.as_mv.col as i32 - (*gm_mv_candidates.offset(0)).as_mv.col as i32)
                    >= 16
                || abs(comp_refmv.as_mv.row as i32 - (*gm_mv_candidates.offset(1)).as_mv.row as i32)
                    >= 16
                || abs(comp_refmv.as_mv.col as i32 - (*gm_mv_candidates.offset(1)).as_mv.col as i32)
                    >= 16
            {
                let fresh17 = &raw mut *mode_context.offset(ref_frame as isize);
                *fresh17 = (*fresh17 as i32 | 1 << GLOBALMV_OFFSET) as i16;
            }
        }
        idx = 0;
        while idx < *refmv_count as i32 {
            if this_refmv.as_int == (*ref_mv_stack.offset(idx as isize)).this_mv.as_int
                && comp_refmv.as_int == (*ref_mv_stack.offset(idx as isize)).comp_mv.as_int
            {
                break;
            }
            idx += 1;
        }
        if idx < *refmv_count as i32 {
            let fresh18 = &raw mut *ref_mv_weight.offset(idx as isize);
            *fresh18 = (*fresh18 as i32 + 2 * weight_unit as i32) as u16;
        }
        if idx == *refmv_count as i32 && (*refmv_count as i32) < MAX_REF_MV_STACK_SIZE {
            (*ref_mv_stack.offset(idx as isize)).this_mv.as_int = this_refmv.as_int;
            (*ref_mv_stack.offset(idx as isize)).comp_mv.as_int = comp_refmv.as_int;
            *ref_mv_weight.offset(idx as isize) = (2 * weight_unit as i32) as u16;
            *refmv_count = (*refmv_count).wrapping_add(1);
        }
    }
    return 1;
}
#[inline]
unsafe extern "C-unwind" fn process_compound_ref_mv_candidate(
    candidate: *const MB_MODE_INFO,
    cm: *const AV1_COMMON,
    rf: *const MV_REFERENCE_FRAME,
    ref_id: *mut [int_mv; 2],
    ref_id_count: *mut i32,
    ref_diff: *mut [int_mv; 2],
    ref_diff_count: *mut i32,
) {
    let mut rf_idx: i32 = 0;
    while rf_idx < 2 {
        let can_rf: MV_REFERENCE_FRAME = (*candidate).ref_frame[rf_idx as usize];
        let mut cmp_idx: i32 = 0;
        while cmp_idx < 2 {
            if can_rf as i32 == *rf.offset(cmp_idx as isize) as i32
                && *ref_id_count.offset(cmp_idx as isize) < 2
            {
                (*ref_id.offset(cmp_idx as isize))
                    [*ref_id_count.offset(cmp_idx as isize) as usize] =
                    (*candidate).mv[rf_idx as usize];
                let fresh11 = &raw mut *ref_id_count.offset(cmp_idx as isize);
                *fresh11 += 1;
            } else if can_rf as i32 > INTRA_FRAME as i32
                && *ref_diff_count.offset(cmp_idx as isize) < 2
            {
                let mut this_mv: int_mv = (*candidate).mv[rf_idx as usize];
                if (*cm).ref_frame_sign_bias[can_rf as usize]
                    != (*cm).ref_frame_sign_bias[*rf.offset(cmp_idx as isize) as usize]
                {
                    this_mv.as_mv.row = -(this_mv.as_mv.row as i32) as i16;
                    this_mv.as_mv.col = -(this_mv.as_mv.col as i32) as i16;
                }
                (*ref_diff.offset(cmp_idx as isize))
                    [*ref_diff_count.offset(cmp_idx as isize) as usize] = this_mv;
                let fresh12 = &raw mut *ref_diff_count.offset(cmp_idx as isize);
                *fresh12 += 1;
            }
            cmp_idx += 1;
        }
        rf_idx += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn process_single_ref_mv_candidate(
    candidate: *const MB_MODE_INFO,
    cm: *const AV1_COMMON,
    ref_frame: MV_REFERENCE_FRAME,
    refmv_count: *mut u8,
    ref_mv_stack: *mut CANDIDATE_MV,
    ref_mv_weight: *mut u16,
) {
    let mut rf_idx: i32 = 0;
    while rf_idx < 2 {
        if (*candidate).ref_frame[rf_idx as usize] as i32 > INTRA_FRAME as i32 {
            let mut this_mv: int_mv = (*candidate).mv[rf_idx as usize];
            if (*cm).ref_frame_sign_bias[(*candidate).ref_frame[rf_idx as usize] as usize]
                != (*cm).ref_frame_sign_bias[ref_frame as usize]
            {
                this_mv.as_mv.row = -(this_mv.as_mv.row as i32) as i16;
                this_mv.as_mv.col = -(this_mv.as_mv.col as i32) as i16;
            }
            let mut stack_idx: i32 = 0;
            stack_idx = 0;
            while stack_idx < *refmv_count as i32 {
                let stack_mv: int_mv = (*ref_mv_stack.offset(stack_idx as isize)).this_mv;
                if this_mv.as_int == stack_mv.as_int {
                    break;
                }
                stack_idx += 1;
            }
            if stack_idx == *refmv_count as i32 {
                (*ref_mv_stack.offset(stack_idx as isize)).this_mv = this_mv;
                *ref_mv_weight.offset(stack_idx as isize) = 2 as u16;
                *refmv_count = (*refmv_count).wrapping_add(1);
            }
        }
        rf_idx += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn setup_ref_mv_list(
    cm: *const AV1_COMMON,
    xd: *const MACROBLOCKD,
    ref_frame: MV_REFERENCE_FRAME,
    refmv_count: *mut u8,
    ref_mv_stack: *mut CANDIDATE_MV,
    ref_mv_weight: *mut u16,
    mv_ref_list: *mut int_mv,
    gm_mv_candidates: *mut int_mv,
    mi_row: i32,
    mi_col: i32,
    mode_context: *mut i16,
) {
    let bs: i32 = if (*xd).width as i32 > (*xd).height as i32 {
        (*xd).width as i32
    } else {
        (*xd).height as i32
    };
    let has_tr: i32 = has_top_right(cm, xd, mi_row, mi_col, bs) as i32;
    let mut rf: [MV_REFERENCE_FRAME; 2] = [0; 2];
    let tile: *const TileInfo = &(*xd).tile;
    let mut max_row_offset: i32 = 0;
    let mut max_col_offset: i32 = 0;
    let row_adj: i32 = (((*xd).height as i32) < mi_size_high[BLOCK_8X8 as i32 as usize] as i32
        && mi_row & 0x1 != 0) as i32;
    let col_adj: i32 = (((*xd).width as i32) < mi_size_wide[BLOCK_8X8 as i32 as usize] as i32
        && mi_col & 0x1 != 0) as i32;
    let mut processed_rows: i32 = 0;
    let mut processed_cols: i32 = 0;
    av1_set_ref_frame(rf.as_mut_ptr(), ref_frame);
    *mode_context.offset(ref_frame as isize) = 0 as i16;
    *refmv_count = 0 as u8;
    if (*xd).up_available {
        max_row_offset = -(MVREF_ROW_COLS << 1) + row_adj;
        if ((*xd).height as i32) < mi_size_high[BLOCK_8X8 as i32 as usize] as i32 {
            max_row_offset = -(2 << 1) + row_adj;
        }
        max_row_offset = find_valid_row_offset(tile, mi_row, max_row_offset);
    }
    if (*xd).left_available {
        max_col_offset = -(MVREF_ROW_COLS << 1) + col_adj;
        if ((*xd).width as i32) < mi_size_wide[BLOCK_8X8 as i32 as usize] as i32 {
            max_col_offset = -(2 << 1) + col_adj;
        }
        max_col_offset = find_valid_col_offset(tile, mi_col, max_col_offset);
    }
    let mut col_match_count: u8 = 0 as u8;
    let mut row_match_count: u8 = 0 as u8;
    let mut newmv_count: u8 = 0 as u8;
    if abs(max_row_offset) >= 1 {
        scan_row_mbmi(
            cm,
            xd,
            mi_col,
            rf.as_mut_ptr() as *const MV_REFERENCE_FRAME,
            -1,
            ref_mv_stack as *mut CANDIDATE_MV,
            ref_mv_weight as *mut u16,
            refmv_count,
            &raw mut row_match_count,
            &raw mut newmv_count,
            gm_mv_candidates,
            max_row_offset,
            &raw mut processed_rows,
        );
    }
    if abs(max_col_offset) >= 1 {
        scan_col_mbmi(
            cm,
            xd,
            mi_row,
            rf.as_mut_ptr() as *const MV_REFERENCE_FRAME,
            -1,
            ref_mv_stack as *mut CANDIDATE_MV,
            ref_mv_weight as *mut u16,
            refmv_count,
            &raw mut col_match_count,
            &raw mut newmv_count,
            gm_mv_candidates,
            max_col_offset,
            &raw mut processed_cols,
        );
    }
    if has_tr != 0 {
        scan_blk_mbmi(
            cm,
            xd,
            mi_row,
            mi_col,
            rf.as_mut_ptr() as *const MV_REFERENCE_FRAME,
            -1,
            (*xd).width as i32,
            ref_mv_stack as *mut CANDIDATE_MV,
            ref_mv_weight as *mut u16,
            &raw mut row_match_count,
            &raw mut newmv_count,
            gm_mv_candidates,
            refmv_count,
        );
    }
    let nearest_match: u8 =
        ((row_match_count as i32 > 0) as i32 + (col_match_count as i32 > 0) as i32) as u8;
    let nearest_refmv_count: u8 = *refmv_count;
    let mut idx: i32 = 0;
    while idx < nearest_refmv_count as i32 {
        let fresh0 = &raw mut *ref_mv_weight.offset(idx as isize);
        *fresh0 = (*fresh0 as i32 + REF_CAT_LEVEL) as u16;
        idx += 1;
    }
    if (*cm).features.allow_ref_frame_mvs {
        let mut is_available: i32 = 0;
        let voffset: i32 = if mi_size_high[BLOCK_8X8 as i32 as usize] as i32 > (*xd).height as i32 {
            mi_size_high[BLOCK_8X8 as i32 as usize] as i32
        } else {
            (*xd).height as i32
        };
        let hoffset: i32 = if mi_size_wide[BLOCK_8X8 as i32 as usize] as i32 > (*xd).width as i32 {
            mi_size_wide[BLOCK_8X8 as i32 as usize] as i32
        } else {
            (*xd).width as i32
        };
        let blk_row_end: i32 =
            if ((*xd).height as i32) < mi_size_high[BLOCK_64X64 as i32 as usize] as i32 {
                (*xd).height as i32
            } else {
                mi_size_high[BLOCK_64X64 as i32 as usize] as i32
            };
        let blk_col_end: i32 =
            if ((*xd).width as i32) < mi_size_wide[BLOCK_64X64 as i32 as usize] as i32 {
                (*xd).width as i32
            } else {
                mi_size_wide[BLOCK_64X64 as i32 as usize] as i32
            };
        let tpl_sample_pos: [[i32; 2]; 3] =
            [[voffset, -2], [voffset, hoffset], [voffset - 2, hoffset]];
        let allow_extension: i32 = ((*xd).height as i32
            >= mi_size_high[BLOCK_8X8 as i32 as usize] as i32
            && ((*xd).height as i32) < mi_size_high[BLOCK_64X64 as i32 as usize] as i32
            && (*xd).width as i32 >= mi_size_wide[BLOCK_8X8 as i32 as usize] as i32
            && ((*xd).width as i32) < mi_size_wide[BLOCK_64X64 as i32 as usize] as i32)
            as i32;
        let step_h: i32 = if (*xd).height as i32 >= mi_size_high[BLOCK_64X64 as i32 as usize] as i32
        {
            mi_size_high[BLOCK_16X16 as i32 as usize] as i32
        } else {
            mi_size_high[BLOCK_8X8 as i32 as usize] as i32
        };
        let step_w: i32 = if (*xd).width as i32 >= mi_size_wide[BLOCK_64X64 as i32 as usize] as i32
        {
            mi_size_wide[BLOCK_16X16 as i32 as usize] as i32
        } else {
            mi_size_wide[BLOCK_8X8 as i32 as usize] as i32
        };
        let mut blk_row: i32 = 0;
        while blk_row < blk_row_end {
            let mut blk_col: i32 = 0;
            while blk_col < blk_col_end {
                let ret: i32 = add_tpl_ref_mv(
                    cm,
                    xd,
                    mi_row,
                    mi_col,
                    ref_frame,
                    blk_row,
                    blk_col,
                    gm_mv_candidates,
                    refmv_count,
                    ref_mv_stack,
                    ref_mv_weight,
                    mode_context,
                );
                if blk_row == 0 && blk_col == 0 {
                    is_available = ret;
                }
                blk_col += step_w;
            }
            blk_row += step_h;
        }
        if is_available == 0 {
            let fresh1 = &raw mut *mode_context.offset(ref_frame as isize);
            *fresh1 = (*fresh1 as i32 | 1 << GLOBALMV_OFFSET) as i16;
        }
        let mut i: i32 = 0;
        while i < 3 && allow_extension != 0 {
            let blk_row_0: i32 = tpl_sample_pos[i as usize][0];
            let blk_col_0: i32 = tpl_sample_pos[i as usize][1];
            if !(check_sb_border(mi_row, mi_col, blk_row_0, blk_col_0) == 0) {
                add_tpl_ref_mv(
                    cm,
                    xd,
                    mi_row,
                    mi_col,
                    ref_frame,
                    blk_row_0,
                    blk_col_0,
                    gm_mv_candidates,
                    refmv_count,
                    ref_mv_stack,
                    ref_mv_weight,
                    mode_context,
                );
            }
            i += 1;
        }
    }
    let mut dummy_newmv_count: u8 = 0 as u8;
    scan_blk_mbmi(
        cm,
        xd,
        mi_row,
        mi_col,
        rf.as_mut_ptr() as *const MV_REFERENCE_FRAME,
        -1,
        -1,
        ref_mv_stack as *mut CANDIDATE_MV,
        ref_mv_weight as *mut u16,
        &raw mut row_match_count,
        &raw mut dummy_newmv_count,
        gm_mv_candidates,
        refmv_count,
    );
    let mut idx_0: i32 = 2;
    while idx_0 <= MVREF_ROW_COLS {
        let row_offset: i32 = -(idx_0 << 1) + 1 + row_adj;
        let col_offset: i32 = -(idx_0 << 1) + 1 + col_adj;
        if abs(row_offset) <= abs(max_row_offset) && abs(row_offset) > processed_rows {
            scan_row_mbmi(
                cm,
                xd,
                mi_col,
                rf.as_mut_ptr() as *const MV_REFERENCE_FRAME,
                row_offset,
                ref_mv_stack as *mut CANDIDATE_MV,
                ref_mv_weight as *mut u16,
                refmv_count,
                &raw mut row_match_count,
                &raw mut dummy_newmv_count,
                gm_mv_candidates,
                max_row_offset,
                &raw mut processed_rows,
            );
        }
        if abs(col_offset) <= abs(max_col_offset) && abs(col_offset) > processed_cols {
            scan_col_mbmi(
                cm,
                xd,
                mi_row,
                rf.as_mut_ptr() as *const MV_REFERENCE_FRAME,
                col_offset,
                ref_mv_stack as *mut CANDIDATE_MV,
                ref_mv_weight as *mut u16,
                refmv_count,
                &raw mut col_match_count,
                &raw mut dummy_newmv_count,
                gm_mv_candidates,
                max_col_offset,
                &raw mut processed_cols,
            );
        }
        idx_0 += 1;
    }
    let ref_match_count: u8 =
        ((row_match_count as i32 > 0) as i32 + (col_match_count as i32 > 0) as i32) as u8;
    match nearest_match as i32 {
        0 => {
            if ref_match_count as i32 >= 1 {
                let fresh2 = &raw mut *mode_context.offset(ref_frame as isize);
                *fresh2 = (*fresh2 as i32 | 1) as i16;
            }
            if ref_match_count as i32 == 1 {
                let fresh3 = &raw mut *mode_context.offset(ref_frame as isize);
                *fresh3 = (*fresh3 as i32 | 1 << REFMV_OFFSET) as i16;
            } else if ref_match_count as i32 >= 2 {
                let fresh4 = &raw mut *mode_context.offset(ref_frame as isize);
                *fresh4 = (*fresh4 as i32 | 2 << REFMV_OFFSET) as i16;
            }
        }
        1 => {
            let fresh5 = &raw mut *mode_context.offset(ref_frame as isize);
            *fresh5 = (*fresh5 as i32 | if newmv_count as i32 > 0 { 2 } else { 3 }) as i16;
            if ref_match_count as i32 == 1 {
                let fresh6 = &raw mut *mode_context.offset(ref_frame as isize);
                *fresh6 = (*fresh6 as i32 | 3 << REFMV_OFFSET) as i16;
            } else if ref_match_count as i32 >= 2 {
                let fresh7 = &raw mut *mode_context.offset(ref_frame as isize);
                *fresh7 = (*fresh7 as i32 | 4 << REFMV_OFFSET) as i16;
            }
        }
        2 | _ => {
            if newmv_count as i32 >= 1 {
                let fresh8 = &raw mut *mode_context.offset(ref_frame as isize);
                *fresh8 = (*fresh8 as i32 | 4) as i16;
            } else {
                let fresh9 = &raw mut *mode_context.offset(ref_frame as isize);
                *fresh9 = (*fresh9 as i32 | 5) as i16;
            }
            let fresh10 = &raw mut *mode_context.offset(ref_frame as isize);
            *fresh10 = (*fresh10 as i32 | 5 << REFMV_OFFSET) as i16;
        }
    }
    let mut len: i32 = nearest_refmv_count as i32;
    while len > 0 {
        let mut nr_len: i32 = 0;
        let mut idx_1: i32 = 1;
        while idx_1 < len {
            if (*ref_mv_weight.offset((idx_1 - 1) as isize) as i32)
                < *ref_mv_weight.offset(idx_1 as isize) as i32
            {
                let tmp_mv: CANDIDATE_MV = *ref_mv_stack.offset((idx_1 - 1) as isize);
                let tmp_ref_mv_weight: u16 = *ref_mv_weight.offset((idx_1 - 1) as isize);
                *ref_mv_stack.offset((idx_1 - 1) as isize) = *ref_mv_stack.offset(idx_1 as isize);
                *ref_mv_stack.offset(idx_1 as isize) = tmp_mv;
                *ref_mv_weight.offset((idx_1 - 1) as isize) = *ref_mv_weight.offset(idx_1 as isize);
                *ref_mv_weight.offset(idx_1 as isize) = tmp_ref_mv_weight;
                nr_len = idx_1;
            }
            idx_1 += 1;
        }
        len = nr_len;
    }
    len = *refmv_count as i32;
    while len > nearest_refmv_count as i32 {
        let mut nr_len_0: i32 = nearest_refmv_count as i32;
        let mut idx_2: i32 = nearest_refmv_count as i32 + 1;
        while idx_2 < len {
            if (*ref_mv_weight.offset((idx_2 - 1) as isize) as i32)
                < *ref_mv_weight.offset(idx_2 as isize) as i32
            {
                let tmp_mv_0: CANDIDATE_MV = *ref_mv_stack.offset((idx_2 - 1) as isize);
                let tmp_ref_mv_weight_0: u16 = *ref_mv_weight.offset((idx_2 - 1) as isize);
                *ref_mv_stack.offset((idx_2 - 1) as isize) = *ref_mv_stack.offset(idx_2 as isize);
                *ref_mv_stack.offset(idx_2 as isize) = tmp_mv_0;
                *ref_mv_weight.offset((idx_2 - 1) as isize) = *ref_mv_weight.offset(idx_2 as isize);
                *ref_mv_weight.offset(idx_2 as isize) = tmp_ref_mv_weight_0;
                nr_len_0 = idx_2;
            }
            idx_2 += 1;
        }
        len = nr_len_0;
    }
    let mut mi_width: i32 =
        if (mi_size_wide[BLOCK_64X64 as i32 as usize] as i32) < (*xd).width as i32 {
            mi_size_wide[BLOCK_64X64 as i32 as usize] as i32
        } else {
            (*xd).width as i32
        };
    mi_width = if mi_width < (*cm).mi_params.mi_cols - mi_col {
        mi_width
    } else {
        (*cm).mi_params.mi_cols - mi_col
    };
    let mut mi_height: i32 =
        if (mi_size_high[BLOCK_64X64 as i32 as usize] as i32) < (*xd).height as i32 {
            mi_size_high[BLOCK_64X64 as i32 as usize] as i32
        } else {
            (*xd).height as i32
        };
    mi_height = if mi_height < (*cm).mi_params.mi_rows - mi_row {
        mi_height
    } else {
        (*cm).mi_params.mi_rows - mi_row
    };
    let mi_size: i32 = if mi_width < mi_height {
        mi_width
    } else {
        mi_height
    };
    if rf[1] as i32 > NONE_FRAME as i32 {
        if (*refmv_count as i32) < MAX_MV_REF_CANDIDATES {
            let mut ref_id: [[int_mv; 2]; 2] = [[int_mv { as_int: 0 }; 2]; 2];
            let mut ref_diff: [[int_mv; 2]; 2] = [[int_mv { as_int: 0 }; 2]; 2];
            let mut ref_id_count: [i32; 2] = [0; 2];
            let mut ref_diff_count: [i32; 2] = [0; 2];
            let mut idx_3: i32 = 0;
            while abs(max_row_offset) >= 1 && idx_3 < mi_size {
                let candidate: *const MB_MODE_INFO =
                    *((*xd).mi).offset((-(*xd).mi_stride + idx_3) as isize);
                process_compound_ref_mv_candidate(
                    candidate,
                    cm,
                    rf.as_mut_ptr(),
                    ref_id.as_mut_ptr(),
                    ref_id_count.as_mut_ptr(),
                    ref_diff.as_mut_ptr(),
                    ref_diff_count.as_mut_ptr(),
                );
                idx_3 += mi_size_wide[(*candidate).bsize as usize] as i32;
            }
            let mut idx_4: i32 = 0;
            while abs(max_col_offset) >= 1 && idx_4 < mi_size {
                let candidate_0: *const MB_MODE_INFO =
                    *((*xd).mi).offset((idx_4 * (*xd).mi_stride - 1) as isize);
                process_compound_ref_mv_candidate(
                    candidate_0,
                    cm,
                    rf.as_mut_ptr(),
                    ref_id.as_mut_ptr(),
                    ref_id_count.as_mut_ptr(),
                    ref_diff.as_mut_ptr(),
                    ref_diff_count.as_mut_ptr(),
                );
                idx_4 += mi_size_high[(*candidate_0).bsize as usize] as i32;
            }
            let mut comp_list: [[int_mv; 2]; 2] = [[int_mv { as_int: 0 }; 2]; 2];
            let mut idx_5: i32 = 0;
            while idx_5 < 2 {
                let mut comp_idx: i32 = 0;
                let mut list_idx: i32 = 0;
                while list_idx < ref_id_count[idx_5 as usize] && comp_idx < MAX_MV_REF_CANDIDATES {
                    comp_list[comp_idx as usize][idx_5 as usize] =
                        ref_id[idx_5 as usize][list_idx as usize];
                    list_idx += 1;
                    comp_idx += 1;
                }
                let mut list_idx_0: i32 = 0;
                while list_idx_0 < ref_diff_count[idx_5 as usize]
                    && comp_idx < MAX_MV_REF_CANDIDATES
                {
                    comp_list[comp_idx as usize][idx_5 as usize] =
                        ref_diff[idx_5 as usize][list_idx_0 as usize];
                    list_idx_0 += 1;
                    comp_idx += 1;
                }
                while comp_idx < MAX_MV_REF_CANDIDATES {
                    comp_list[comp_idx as usize][idx_5 as usize] =
                        *gm_mv_candidates.offset(idx_5 as isize);
                    comp_idx += 1;
                }
                idx_5 += 1;
            }
            if *refmv_count != 0 {
                if cfg!(debug_assertions) as i32 != 0 && !(*refmv_count as i32 == 1) {
                    crate::platform::ferrisma_assert_fail(
                        b"*refmv_count == 1\0" as *const u8 as *const core::ffi::c_char,
                        b"upstream/aom/av1/common/mvref_common.c\0" as *const u8
                            as *const core::ffi::c_char,
                        724 as u32,
                        (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(
                            *b"setup_ref_mv_list\0",
                        ))
                        .as_ptr(),
                    );
                } else {
                };
                if comp_list[0][0].as_int == (*ref_mv_stack.offset(0)).this_mv.as_int
                    && comp_list[0][1].as_int == (*ref_mv_stack.offset(0)).comp_mv.as_int
                {
                    (*ref_mv_stack.offset(*refmv_count as isize)).this_mv = comp_list[1][0];
                    (*ref_mv_stack.offset(*refmv_count as isize)).comp_mv = comp_list[1][1];
                } else {
                    (*ref_mv_stack.offset(*refmv_count as isize)).this_mv = comp_list[0][0];
                    (*ref_mv_stack.offset(*refmv_count as isize)).comp_mv = comp_list[0][1];
                }
                *ref_mv_weight.offset(*refmv_count as isize) = 2 as u16;
                *refmv_count = (*refmv_count).wrapping_add(1);
            } else {
                let mut idx_6: i32 = 0;
                while idx_6 < MAX_MV_REF_CANDIDATES {
                    (*ref_mv_stack.offset(*refmv_count as isize)).this_mv =
                        comp_list[idx_6 as usize][0];
                    (*ref_mv_stack.offset(*refmv_count as isize)).comp_mv =
                        comp_list[idx_6 as usize][1];
                    *ref_mv_weight.offset(*refmv_count as isize) = 2 as u16;
                    *refmv_count = (*refmv_count).wrapping_add(1);
                    idx_6 += 1;
                }
            }
        }
        if cfg!(debug_assertions) as i32 != 0 && !(*refmv_count as i32 >= 2) {
            crate::platform::ferrisma_assert_fail(
                b"*refmv_count >= 2\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/mvref_common.c\0" as *const u8
                    as *const core::ffi::c_char,
                745 as u32,
                (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(
                    *b"setup_ref_mv_list\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        let mut idx_7: i32 = 0;
        while idx_7 < *refmv_count as i32 {
            clamp_mv_ref(
                &raw mut (*ref_mv_stack.offset(idx_7 as isize)).this_mv.as_mv,
                ((*xd).width as i32) << MI_SIZE_LOG2,
                ((*xd).height as i32) << MI_SIZE_LOG2,
                xd,
            );
            clamp_mv_ref(
                &raw mut (*ref_mv_stack.offset(idx_7 as isize)).comp_mv.as_mv,
                ((*xd).width as i32) << MI_SIZE_LOG2,
                ((*xd).height as i32) << MI_SIZE_LOG2,
                xd,
            );
            idx_7 += 1;
        }
    } else {
        let mut idx_8: i32 = 0;
        while abs(max_row_offset) >= 1
            && idx_8 < mi_size
            && (*refmv_count as i32) < MAX_MV_REF_CANDIDATES
        {
            let candidate_1: *const MB_MODE_INFO =
                *((*xd).mi).offset((-(*xd).mi_stride + idx_8) as isize);
            process_single_ref_mv_candidate(
                candidate_1,
                cm,
                ref_frame,
                refmv_count,
                ref_mv_stack,
                ref_mv_weight,
            );
            idx_8 += mi_size_wide[(*candidate_1).bsize as usize] as i32;
        }
        let mut idx_9: i32 = 0;
        while abs(max_col_offset) >= 1
            && idx_9 < mi_size
            && (*refmv_count as i32) < MAX_MV_REF_CANDIDATES
        {
            let candidate_2: *const MB_MODE_INFO =
                *((*xd).mi).offset((idx_9 * (*xd).mi_stride - 1) as isize);
            process_single_ref_mv_candidate(
                candidate_2,
                cm,
                ref_frame,
                refmv_count,
                ref_mv_stack,
                ref_mv_weight,
            );
            idx_9 += mi_size_high[(*candidate_2).bsize as usize] as i32;
        }
        let mut idx_10: i32 = 0;
        while idx_10 < *refmv_count as i32 {
            clamp_mv_ref(
                &raw mut (*ref_mv_stack.offset(idx_10 as isize)).this_mv.as_mv,
                ((*xd).width as i32) << MI_SIZE_LOG2,
                ((*xd).height as i32) << MI_SIZE_LOG2,
                xd,
            );
            idx_10 += 1;
        }
        if !mv_ref_list.is_null() {
            let mut idx_11: i32 = *refmv_count as i32;
            while idx_11 < MAX_MV_REF_CANDIDATES {
                (*mv_ref_list.offset(idx_11 as isize)).as_int =
                    (*gm_mv_candidates.offset(0)).as_int;
                idx_11 += 1;
            }
            let mut idx_12: i32 = 0;
            while idx_12
                < (if 2 < *refmv_count as i32 {
                    2
                } else {
                    *refmv_count as i32
                })
            {
                (*mv_ref_list.offset(idx_12 as isize)).as_int =
                    (*ref_mv_stack.offset(idx_12 as isize)).this_mv.as_int;
                idx_12 += 1;
            }
        }
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_find_mv_refs")]
pub unsafe extern "C-unwind" fn av1_find_mv_refs(
    cm: *const AV1_COMMON,
    xd: *const MACROBLOCKD,
    mi: *mut MB_MODE_INFO,
    ref_frame: MV_REFERENCE_FRAME,
    ref_mv_count: *mut u8,
    ref_mv_stack: *mut [CANDIDATE_MV; 8],
    ref_mv_weight: *mut [u16; 8],
    mv_ref_list: *mut [int_mv; 2],
    global_mvs: *mut int_mv,
    mode_context: *mut i16,
) {
    let mi_row: i32 = (*xd).mi_row;
    let mi_col: i32 = (*xd).mi_col;
    let mut gm_mv: [int_mv; 2] = [int_mv { as_int: 0 }; 2];
    if ref_frame as i32 == INTRA_FRAME as i32 {
        gm_mv[1].as_int = 0 as u32;
        gm_mv[0].as_int = gm_mv[1].as_int;
        if !global_mvs.is_null() {
            (*global_mvs.offset(ref_frame as isize)).as_int = INVALID_MV as u32;
        }
    } else {
        let bsize: BLOCK_SIZE = (*mi).bsize;
        let allow_high_precision_mv: i32 = (*cm).features.allow_high_precision_mv as i32;
        let force_integer_mv: i32 = (*cm).features.cur_frame_force_integer_mv as i32;
        if (ref_frame as i32) < REF_FRAMES as i32 {
            gm_mv[0] = gm_get_motion_vector(
                &*((*cm).global_motion).as_ptr().offset(ref_frame as isize),
                allow_high_precision_mv,
                bsize,
                mi_col,
                mi_row,
                force_integer_mv,
            );
            gm_mv[1].as_int = 0 as u32;
            if !global_mvs.is_null() {
                *global_mvs.offset(ref_frame as isize) = gm_mv[0];
            }
        } else {
            let mut rf: [MV_REFERENCE_FRAME; 2] = [0; 2];
            av1_set_ref_frame(rf.as_mut_ptr(), ref_frame);
            gm_mv[0] = gm_get_motion_vector(
                &*((*cm).global_motion)
                    .as_ptr()
                    .offset(*rf.as_mut_ptr().offset(0) as isize),
                allow_high_precision_mv,
                bsize,
                mi_col,
                mi_row,
                force_integer_mv,
            );
            gm_mv[1] = gm_get_motion_vector(
                &*((*cm).global_motion)
                    .as_ptr()
                    .offset(*rf.as_mut_ptr().offset(1) as isize),
                allow_high_precision_mv,
                bsize,
                mi_col,
                mi_row,
                force_integer_mv,
            );
        }
    }
    setup_ref_mv_list(
        cm,
        xd,
        ref_frame,
        &raw mut *ref_mv_count.offset(ref_frame as isize),
        (*ref_mv_stack.offset(ref_frame as isize)).as_mut_ptr(),
        (*ref_mv_weight.offset(ref_frame as isize)).as_mut_ptr(),
        if !mv_ref_list.is_null() {
            (*mv_ref_list.offset(ref_frame as isize)).as_mut_ptr()
        } else {
            0 as *mut int_mv
        },
        gm_mv.as_mut_ptr(),
        mi_row,
        mi_col,
        mode_context,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_find_best_ref_mvs")]
pub unsafe extern "C-unwind" fn av1_find_best_ref_mvs(
    allow_hp: i32,
    mvlist: *mut int_mv,
    nearest_mv: *mut int_mv,
    near_mv: *mut int_mv,
    is_integer: i32,
) {
    let mut i: i32 = 0;
    i = 0;
    while i < MAX_MV_REF_CANDIDATES {
        lower_mv_precision(
            &raw mut (*mvlist.offset(i as isize)).as_mv,
            allow_hp,
            is_integer,
        );
        i += 1;
    }
    *nearest_mv = *mvlist.offset(0);
    *near_mv = *mvlist.offset(1);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_setup_frame_buf_refs"
)]
pub unsafe extern "C-unwind" fn av1_setup_frame_buf_refs(cm: *mut AV1_COMMON) {
    (*(*cm).cur_frame).order_hint = (*cm).current_frame.order_hint;
    (*(*cm).cur_frame).display_order_hint = (*cm).current_frame.display_order_hint;
    (*(*cm).cur_frame).pyramid_level = (*cm).current_frame.pyramid_level;
    (*(*cm).cur_frame).base_qindex = (*cm).quant_params.base_qindex;
    (*(*cm).cur_frame).filter_level[0] = -1;
    (*(*cm).cur_frame).filter_level[1] = -1;
    let mut ref_frame: MV_REFERENCE_FRAME = 0;
    ref_frame = LAST_FRAME as i32 as MV_REFERENCE_FRAME;
    while ref_frame as i32 <= ALTREF_FRAME as i32 {
        let buf: *const RefCntBuffer = get_ref_frame_buf(cm, ref_frame);
        if !buf.is_null() {
            (*(*cm).cur_frame).ref_order_hints[(ref_frame as i32 - LAST_FRAME as i32) as usize] =
                (*buf).order_hint;
            (*(*cm).cur_frame).ref_display_order_hint
                [(ref_frame as i32 - LAST_FRAME as i32) as usize] = (*buf).display_order_hint;
        }
        ref_frame += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_setup_frame_sign_bias"
)]
pub unsafe extern "C-unwind" fn av1_setup_frame_sign_bias(cm: *mut AV1_COMMON) {
    let mut ref_frame: MV_REFERENCE_FRAME = 0;
    ref_frame = LAST_FRAME as i32 as MV_REFERENCE_FRAME;
    while ref_frame as i32 <= ALTREF_FRAME as i32 {
        let buf: *const RefCntBuffer = get_ref_frame_buf(cm, ref_frame);
        if (*(*cm).seq_params).order_hint_info.enable_order_hint != 0 && !buf.is_null() {
            let ref_order_hint: i32 = (*buf).order_hint as i32;
            (*cm).ref_frame_sign_bias[ref_frame as usize] = if get_relative_dist(
                &raw mut (*(*cm).seq_params).order_hint_info,
                ref_order_hint,
                (*cm).current_frame.order_hint as i32,
            ) <= 0
            {
                0
            } else {
                1
            };
        } else {
            (*cm).ref_frame_sign_bias[ref_frame as usize] = 0;
        }
        ref_frame += 1;
    }
}
pub const MAX_OFFSET_WIDTH: i32 = 64;
pub const MAX_OFFSET_HEIGHT: i32 = 0;
unsafe extern "C-unwind" fn get_block_position(
    cm: *mut AV1_COMMON,
    mi_r: *mut i32,
    mi_c: *mut i32,
    blk_row: i32,
    blk_col: i32,
    mv: MV,
    sign_bias: i32,
) -> i32 {
    let base_blk_row: i32 = (blk_row >> 3) << 3;
    let base_blk_col: i32 = (blk_col >> 3) << 3;
    let row_offset: i32 = if mv.row as i32 >= 0 {
        mv.row as i32 >> 4 + MI_SIZE_LOG2
    } else {
        -(-(mv.row as i32) >> 4 + MI_SIZE_LOG2)
    };
    let col_offset: i32 = if mv.col as i32 >= 0 {
        mv.col as i32 >> 4 + MI_SIZE_LOG2
    } else {
        -(-(mv.col as i32) >> 4 + MI_SIZE_LOG2)
    };
    let row: i32 = if sign_bias == 1 {
        blk_row - row_offset
    } else {
        blk_row + row_offset
    };
    let col: i32 = if sign_bias == 1 {
        blk_col - col_offset
    } else {
        blk_col + col_offset
    };
    if row < 0
        || row >= (*cm).mi_params.mi_rows >> 1
        || col < 0
        || col >= (*cm).mi_params.mi_cols >> 1
    {
        return 0;
    }
    if row < base_blk_row - (MAX_OFFSET_HEIGHT >> 3)
        || row >= base_blk_row + 8 + (MAX_OFFSET_HEIGHT >> 3)
        || col < base_blk_col - (MAX_OFFSET_WIDTH >> 3)
        || col >= base_blk_col + 8 + (MAX_OFFSET_WIDTH >> 3)
    {
        return 0;
    }
    *mi_r = row;
    *mi_c = col;
    return 1;
}
unsafe extern "C-unwind" fn motion_field_projection(
    cm: *mut AV1_COMMON,
    start_frame: MV_REFERENCE_FRAME,
    dir: i32,
) -> i32 {
    let tpl_mvs_base: *mut TPL_MV_REF = (*cm).tpl_mvs;
    let mut ref_offset: [i32; 8] = [0; 8];
    let start_frame_buf: *const RefCntBuffer = get_ref_frame_buf(cm, start_frame);
    if start_frame_buf.is_null() {
        return 0;
    }
    if (*start_frame_buf).frame_type as i32 == KEY_FRAME as i32
        || (*start_frame_buf).frame_type as i32 == INTRA_ONLY_FRAME as i32
    {
        return 0;
    }
    if (*start_frame_buf).mi_rows != (*cm).mi_params.mi_rows
        || (*start_frame_buf).mi_cols != (*cm).mi_params.mi_cols
    {
        return 0;
    }
    let start_frame_order_hint: i32 = (*start_frame_buf).order_hint as i32;
    let ref_order_hints: *const u32 =
        &*((*start_frame_buf).ref_order_hints).as_ptr().offset(0) as *const u32;
    let cur_order_hint: i32 = (*(*cm).cur_frame).order_hint as i32;
    let mut start_to_current_frame_offset: i32 = get_relative_dist(
        &raw mut (*(*cm).seq_params).order_hint_info,
        start_frame_order_hint,
        cur_order_hint,
    );
    let mut rf: MV_REFERENCE_FRAME = LAST_FRAME as i32 as MV_REFERENCE_FRAME;
    while rf as i32 <= INTER_REFS_PER_FRAME as i32 {
        ref_offset[rf as usize] = get_relative_dist(
            &raw mut (*(*cm).seq_params).order_hint_info,
            start_frame_order_hint,
            *ref_order_hints.offset((rf as i32 - LAST_FRAME as i32) as isize) as i32,
        );
        rf += 1;
    }
    if dir == 2 {
        start_to_current_frame_offset = -start_to_current_frame_offset;
    }
    let mv_ref_base: *mut MV_REF = (*start_frame_buf).mvs;
    let mvs_rows: i32 = (*cm).mi_params.mi_rows + 1 >> 1;
    let mvs_cols: i32 = (*cm).mi_params.mi_cols + 1 >> 1;
    let mut blk_row: i32 = 0;
    while blk_row < mvs_rows {
        let mut blk_col: i32 = 0;
        while blk_col < mvs_cols {
            let mv_ref: *mut MV_REF = &raw mut *mv_ref_base
                .offset((blk_row * mvs_cols + blk_col) as isize)
                as *mut MV_REF;
            let fwd_mv: MV = (*mv_ref).mv.as_mv;
            if (*mv_ref).ref_frame as i32 > INTRA_FRAME as i32 {
                let mut this_mv: int_mv = int_mv { as_int: 0 };
                let mut mi_r: i32 = 0;
                let mut mi_c: i32 = 0;
                let ref_frame_offset: i32 = ref_offset[(*mv_ref).ref_frame as usize];
                let mut pos_valid: i32 = (abs(ref_frame_offset) <= MAX_FRAME_DISTANCE
                    && ref_frame_offset > 0
                    && abs(start_to_current_frame_offset) <= MAX_FRAME_DISTANCE)
                    as i32;
                if pos_valid != 0 {
                    av1_get_mv_projection(
                        &raw mut this_mv.as_mv,
                        fwd_mv,
                        start_to_current_frame_offset,
                        ref_frame_offset,
                    );
                    pos_valid = get_block_position(
                        cm,
                        &raw mut mi_r,
                        &raw mut mi_c,
                        blk_row,
                        blk_col,
                        this_mv.as_mv,
                        dir >> 1,
                    );
                }
                if pos_valid != 0 {
                    let mi_offset: i32 = mi_r * ((*cm).mi_params.mi_stride >> 1) + mi_c;
                    (*tpl_mvs_base.offset(mi_offset as isize)).mfmv0.as_mv.row = fwd_mv.row;
                    (*tpl_mvs_base.offset(mi_offset as isize)).mfmv0.as_mv.col = fwd_mv.col;
                    (*tpl_mvs_base.offset(mi_offset as isize)).ref_frame_offset =
                        ref_frame_offset as u8;
                }
            }
            blk_col += 1;
        }
        blk_row += 1;
    }
    return 1;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_calculate_ref_frame_side"
)]
pub unsafe extern "C-unwind" fn av1_calculate_ref_frame_side(cm: *mut AV1_COMMON) {
    let order_hint_info: *const OrderHintInfo = &raw mut (*(*cm).seq_params).order_hint_info;
    memset(
        ((*cm).ref_frame_side).as_mut_ptr() as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<[i8; 8]>() as usize,
    );
    if (*order_hint_info).enable_order_hint == 0 {
        return;
    }
    let cur_order_hint: i32 = (*(*cm).cur_frame).order_hint as i32;
    let mut ref_frame: i32 = LAST_FRAME as i32;
    while ref_frame <= ALTREF_FRAME as i32 {
        let buf: *const RefCntBuffer = get_ref_frame_buf(cm, ref_frame as MV_REFERENCE_FRAME);
        let mut order_hint: i32 = 0;
        if !buf.is_null() {
            order_hint = (*buf).order_hint as i32;
        }
        if get_relative_dist(order_hint_info, order_hint, cur_order_hint) > 0 {
            (*cm).ref_frame_side[ref_frame as usize] = 1 as i8;
        } else if order_hint == cur_order_hint {
            (*cm).ref_frame_side[ref_frame as usize] = -1 as i8;
        }
        ref_frame += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_setup_motion_field"
)]
pub unsafe extern "C-unwind" fn av1_setup_motion_field(cm: *mut AV1_COMMON) {
    let order_hint_info: *const OrderHintInfo = &raw mut (*(*cm).seq_params).order_hint_info;
    if (*order_hint_info).enable_order_hint == 0 {
        return;
    }
    let tpl_mvs_base: *mut TPL_MV_REF = (*cm).tpl_mvs;
    let size: i32 =
        ((*cm).mi_params.mi_rows + MAX_MIB_SIZE >> 1) * ((*cm).mi_params.mi_stride >> 1);
    let mut idx: i32 = 0;
    while idx < size {
        (*tpl_mvs_base.offset(idx as isize)).mfmv0.as_int = INVALID_MV as u32;
        (*tpl_mvs_base.offset(idx as isize)).ref_frame_offset = 0 as u8;
        idx += 1;
    }
    let cur_order_hint: i32 = (*(*cm).cur_frame).order_hint as i32;
    let mut ref_buf: [*const RefCntBuffer; 7] = [0 as *const RefCntBuffer; 7];
    let mut ref_order_hint: [i32; 7] = [0; 7];
    let mut ref_frame: i32 = LAST_FRAME as i32;
    while ref_frame <= ALTREF_FRAME as i32 {
        let ref_idx: i32 = ref_frame - LAST_FRAME as i32 as i32;
        let buf: *const RefCntBuffer = get_ref_frame_buf(cm, ref_frame as MV_REFERENCE_FRAME);
        let mut order_hint: i32 = 0;
        if !buf.is_null() {
            order_hint = (*buf).order_hint as i32;
        }
        ref_buf[ref_idx as usize] = buf;
        ref_order_hint[ref_idx as usize] = order_hint;
        ref_frame += 1;
    }
    let mut ref_stamp: i32 = MFMV_STACK_SIZE - 1;
    if !(ref_buf[(LAST_FRAME as i32 - LAST_FRAME as i32) as usize]).is_null() {
        let alt_of_lst_order_hint: i32 =
            (*ref_buf[(LAST_FRAME as i32 - LAST_FRAME as i32) as usize]).ref_order_hints
                [(ALTREF_FRAME as i32 - LAST_FRAME as i32) as usize] as i32;
        let is_lst_overlay: i32 = (alt_of_lst_order_hint
            == ref_order_hint[(GOLDEN_FRAME as i32 - LAST_FRAME as i32) as usize])
            as i32;
        if is_lst_overlay == 0 {
            motion_field_projection(cm, LAST_FRAME as i32 as MV_REFERENCE_FRAME, 2);
        }
        ref_stamp -= 1;
    }
    if get_relative_dist(
        order_hint_info,
        ref_order_hint[(BWDREF_FRAME as i32 - LAST_FRAME as i32) as usize],
        cur_order_hint,
    ) > 0
    {
        if motion_field_projection(cm, BWDREF_FRAME as i32 as MV_REFERENCE_FRAME, 0) != 0 {
            ref_stamp -= 1;
        }
    }
    if get_relative_dist(
        order_hint_info,
        ref_order_hint[(ALTREF2_FRAME as i32 - LAST_FRAME as i32) as usize],
        cur_order_hint,
    ) > 0
    {
        if motion_field_projection(cm, ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME, 0) != 0 {
            ref_stamp -= 1;
        }
    }
    if get_relative_dist(
        order_hint_info,
        ref_order_hint[(ALTREF_FRAME as i32 - LAST_FRAME as i32) as usize],
        cur_order_hint,
    ) > 0
        && ref_stamp >= 0
    {
        if motion_field_projection(cm, ALTREF_FRAME as i32 as MV_REFERENCE_FRAME, 0) != 0 {
            ref_stamp -= 1;
        }
    }
    if ref_stamp >= 0 {
        motion_field_projection(cm, LAST2_FRAME as i32 as MV_REFERENCE_FRAME, 2);
    }
}
#[inline]
unsafe extern "C-unwind" fn record_samples(
    mbmi: *const MB_MODE_INFO,
    pts: *mut i32,
    pts_inref: *mut i32,
    row_offset: i32,
    sign_r: i32,
    col_offset: i32,
    sign_c: i32,
) {
    let bw: i32 = block_size_wide[(*mbmi).bsize as usize] as i32;
    let bh: i32 = block_size_high[(*mbmi).bsize as usize] as i32;
    let x: i32 = col_offset * MI_SIZE + sign_c * bw / 2 - 1;
    let y: i32 = row_offset * MI_SIZE + sign_r * bh / 2 - 1;
    *pts.offset(0) = x * 8;
    *pts.offset(1) = y * 8;
    *pts_inref.offset(0) = *pts.offset(0) + (*mbmi).mv[0].as_mv.col as i32;
    *pts_inref.offset(1) = *pts.offset(1) + (*mbmi).mv[0].as_mv.row as i32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_selectSamples")]
pub unsafe extern "C-unwind" fn av1_selectSamples(
    mv: *mut MV,
    pts: *mut i32,
    pts_inref: *mut i32,
    len: i32,
    bsize: BLOCK_SIZE,
) -> u8 {
    let bw: i32 = block_size_wide[bsize as usize] as i32;
    let bh: i32 = block_size_high[bsize as usize] as i32;
    let thresh: i32 = clamp(if bw > bh { bw } else { bh }, 16, 112) as i32;
    let mut ret: u8 = 0 as u8;
    if cfg!(debug_assertions) as i32 != 0 && !(len <= 1 << 3) {
        crate::platform::ferrisma_assert_fail(
            b"len <= LEAST_SQUARES_SAMPLES_MAX\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/mvref_common.c\0" as *const u8 as *const core::ffi::c_char,
            1098 as u32,
            (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(*b"av1_selectSamples\0"))
                .as_ptr(),
        );
    } else {
    };
    let mut i: i32 = 0;
    while i < len {
        let diff: i32 = abs(*pts_inref.offset((2 * i) as isize)
            - *pts.offset((2 * i) as isize)
            - (*mv).col as i32) as i32
            + abs(*pts_inref.offset((2 * i + 1) as isize)
                - *pts.offset((2 * i + 1) as isize)
                - (*mv).row as i32) as i32;
        if !(diff > thresh) {
            if ret as i32 != i {
                memcpy(
                    pts.offset((2 * ret as i32) as isize) as *mut core::ffi::c_void,
                    pts.offset((2 * i) as isize) as *const core::ffi::c_void,
                    (2 as usize).wrapping_mul(::core::mem::size_of::<i32>() as usize),
                );
                memcpy(
                    pts_inref.offset((2 * ret as i32) as isize) as *mut core::ffi::c_void,
                    pts_inref.offset((2 * i) as isize) as *const core::ffi::c_void,
                    (2 as usize).wrapping_mul(::core::mem::size_of::<i32>() as usize),
                );
            }
            ret = ret.wrapping_add(1);
        }
        i += 1;
    }
    return (if ret as i32 > 1 { ret as i32 } else { 1 }) as u8;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_findSamples")]
pub unsafe extern "C-unwind" fn av1_findSamples(
    cm: *const AV1_COMMON,
    xd: *mut MACROBLOCKD,
    mut pts: *mut i32,
    mut pts_inref: *mut i32,
) -> u8 {
    let mbmi0: *const MB_MODE_INFO = *((*xd).mi).offset(0);
    let ref_frame: i32 = (*mbmi0).ref_frame[0] as i32;
    let up_available: i32 = (*xd).up_available as i32;
    let left_available: i32 = (*xd).left_available as i32;
    let mut np: u8 = 0 as u8;
    let mut do_tl: i32 = 1;
    let mut do_tr: i32 = 1;
    let mi_stride: i32 = (*xd).mi_stride;
    let mi_row: i32 = (*xd).mi_row;
    let mi_col: i32 = (*xd).mi_col;
    if up_available != 0 {
        let mi_row_offset: i32 = -1;
        let mut mbmi: *const MB_MODE_INFO =
            *((*xd).mi).offset((mi_row_offset * mi_stride) as isize);
        let mut superblock_width: u8 = mi_size_wide[(*mbmi).bsize as usize];
        if (*xd).width as i32 <= superblock_width as i32 {
            let col_offset: i32 = -mi_col % superblock_width as i32;
            if col_offset < 0 {
                do_tl = 0;
            }
            if col_offset + superblock_width as i32 > (*xd).width as i32 {
                do_tr = 0;
            }
            if (*mbmi).ref_frame[0] as i32 == ref_frame
                && (*mbmi).ref_frame[1] as i32 == NONE_FRAME as i32
            {
                record_samples(mbmi, pts, pts_inref, 0, -1, col_offset, 1);
                pts = pts.offset(2);
                pts_inref = pts_inref.offset(2);
                np = np.wrapping_add(1);
                if np as i32 >= LEAST_SQUARES_SAMPLES_MAX {
                    return LEAST_SQUARES_SAMPLES_MAX as u8;
                }
            }
        } else {
            let mut i: i32 = 0;
            while i
                < (if ((*xd).width as i32) < (*cm).mi_params.mi_cols - mi_col {
                    (*xd).width as i32
                } else {
                    (*cm).mi_params.mi_cols - mi_col
                })
            {
                mbmi = *((*xd).mi).offset((i + mi_row_offset * mi_stride) as isize);
                superblock_width = mi_size_wide[(*mbmi).bsize as usize];
                if (*mbmi).ref_frame[0] as i32 == ref_frame
                    && (*mbmi).ref_frame[1] as i32 == NONE_FRAME as i32
                {
                    record_samples(mbmi, pts, pts_inref, 0, -1, i, 1);
                    pts = pts.offset(2);
                    pts_inref = pts_inref.offset(2);
                    np = np.wrapping_add(1);
                    if np as i32 >= LEAST_SQUARES_SAMPLES_MAX {
                        return LEAST_SQUARES_SAMPLES_MAX as u8;
                    }
                }
                i += superblock_width as i32;
            }
        }
    }
    if cfg!(debug_assertions) as i32 != 0 && !(np as i32 <= 1 << 3) {
        crate::platform::ferrisma_assert_fail(
            b"np <= LEAST_SQUARES_SAMPLES_MAX\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/mvref_common.c\0" as *const u8 as *const core::ffi::c_char,
            1168 as u32,
            (::core::mem::transmute::<[u8; 16], [core::ffi::c_char; 16]>(*b"av1_findSamples\0"))
                .as_ptr(),
        );
    } else {
    };
    if left_available != 0 {
        let mi_col_offset: i32 = -1;
        let mut mbmi_0: *const MB_MODE_INFO = *((*xd).mi).offset(mi_col_offset as isize);
        let mut superblock_height: u8 = mi_size_high[(*mbmi_0).bsize as usize];
        if (*xd).height as i32 <= superblock_height as i32 {
            let row_offset: i32 = -mi_row % superblock_height as i32;
            if row_offset < 0 {
                do_tl = 0;
            }
            if (*mbmi_0).ref_frame[0] as i32 == ref_frame
                && (*mbmi_0).ref_frame[1] as i32 == NONE_FRAME as i32
            {
                record_samples(mbmi_0, pts, pts_inref, row_offset, 1, 0, -1);
                pts = pts.offset(2);
                pts_inref = pts_inref.offset(2);
                np = np.wrapping_add(1);
                if np as i32 >= LEAST_SQUARES_SAMPLES_MAX {
                    return LEAST_SQUARES_SAMPLES_MAX as u8;
                }
            }
        } else {
            let mut i_0: i32 = 0;
            while i_0
                < (if ((*xd).height as i32) < (*cm).mi_params.mi_rows - mi_row {
                    (*xd).height as i32
                } else {
                    (*cm).mi_params.mi_rows - mi_row
                })
            {
                mbmi_0 = *((*xd).mi).offset((mi_col_offset + i_0 * mi_stride) as isize);
                superblock_height = mi_size_high[(*mbmi_0).bsize as usize];
                if (*mbmi_0).ref_frame[0] as i32 == ref_frame
                    && (*mbmi_0).ref_frame[1] as i32 == NONE_FRAME as i32
                {
                    record_samples(mbmi_0, pts, pts_inref, i_0, 1, 0, -1);
                    pts = pts.offset(2);
                    pts_inref = pts_inref.offset(2);
                    np = np.wrapping_add(1);
                    if np as i32 >= LEAST_SQUARES_SAMPLES_MAX {
                        return LEAST_SQUARES_SAMPLES_MAX as u8;
                    }
                }
                i_0 += superblock_height as i32;
            }
        }
    }
    if cfg!(debug_assertions) as i32 != 0 && !(np as i32 <= 1 << 3) {
        crate::platform::ferrisma_assert_fail(
            b"np <= LEAST_SQUARES_SAMPLES_MAX\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/mvref_common.c\0" as *const u8 as *const core::ffi::c_char,
            1207 as u32,
            (::core::mem::transmute::<[u8; 16], [core::ffi::c_char; 16]>(*b"av1_findSamples\0"))
                .as_ptr(),
        );
    } else {
    };
    if do_tl != 0 && left_available != 0 && up_available != 0 {
        let mi_row_offset_0: i32 = -1;
        let mi_col_offset_0: i32 = -1;
        let mbmi_1: *mut MB_MODE_INFO =
            *((*xd).mi).offset((mi_col_offset_0 + mi_row_offset_0 * mi_stride) as isize);
        if (*mbmi_1).ref_frame[0] as i32 == ref_frame
            && (*mbmi_1).ref_frame[1] as i32 == NONE_FRAME as i32
        {
            record_samples(mbmi_1, pts, pts_inref, 0, -1, 0, -1);
            pts = pts.offset(2);
            pts_inref = pts_inref.offset(2);
            np = np.wrapping_add(1);
            if np as i32 >= LEAST_SQUARES_SAMPLES_MAX {
                return LEAST_SQUARES_SAMPLES_MAX as u8;
            }
        }
    }
    if cfg!(debug_assertions) as i32 != 0 && !(np as i32 <= 1 << 3) {
        crate::platform::ferrisma_assert_fail(
            b"np <= LEAST_SQUARES_SAMPLES_MAX\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/mvref_common.c\0" as *const u8 as *const core::ffi::c_char,
            1222 as u32,
            (::core::mem::transmute::<[u8; 16], [core::ffi::c_char; 16]>(*b"av1_findSamples\0"))
                .as_ptr(),
        );
    } else {
    };
    if do_tr != 0
        && has_top_right(
            cm,
            xd,
            mi_row,
            mi_col,
            if (*xd).width as i32 > (*xd).height as i32 {
                (*xd).width as i32
            } else {
                (*xd).height as i32
            },
        ) != 0
    {
        let trb_pos: POSITION = {
            let init = position {
                row: -1,
                col: (*xd).width as i32,
            };
            init
        };
        let tile: *const TileInfo = &raw mut (*xd).tile;
        if is_inside(tile, mi_col, mi_row, &trb_pos) != 0 {
            let mi_row_offset_1: i32 = -1;
            let mi_col_offset_1: i32 = (*xd).width as i32;
            let mbmi_2: *const MB_MODE_INFO =
                *((*xd).mi).offset((mi_col_offset_1 + mi_row_offset_1 * mi_stride) as isize);
            if (*mbmi_2).ref_frame[0] as i32 == ref_frame
                && (*mbmi_2).ref_frame[1] as i32 == NONE_FRAME as i32
            {
                record_samples(mbmi_2, pts, pts_inref, 0, -1, (*xd).width as i32, 1);
                np = np.wrapping_add(1);
                if np as i32 >= LEAST_SQUARES_SAMPLES_MAX {
                    return LEAST_SQUARES_SAMPLES_MAX as u8;
                }
            }
        }
    }
    if cfg!(debug_assertions) as i32 != 0 && !(np as i32 <= 1 << 3) {
        crate::platform::ferrisma_assert_fail(
            b"np <= LEAST_SQUARES_SAMPLES_MAX\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/mvref_common.c\0" as *const u8 as *const core::ffi::c_char,
            1241 as u32,
            (::core::mem::transmute::<[u8; 16], [core::ffi::c_char; 16]>(*b"av1_findSamples\0"))
                .as_ptr(),
        );
    } else {
    };
    return np;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_setup_skip_mode_allowed"
)]
pub unsafe extern "C-unwind" fn av1_setup_skip_mode_allowed(cm: *mut AV1_COMMON) {
    let order_hint_info: *const OrderHintInfo = &raw mut (*(*cm).seq_params).order_hint_info;
    let skip_mode_info: *mut SkipModeInfo = &raw mut (*cm).current_frame.skip_mode_info;
    (*skip_mode_info).skip_mode_allowed = 0;
    (*skip_mode_info).ref_frame_idx_0 = INVALID_IDX;
    (*skip_mode_info).ref_frame_idx_1 = INVALID_IDX;
    if (*order_hint_info).enable_order_hint == 0
        || frame_is_intra_only(cm) != 0
        || (*cm).current_frame.reference_mode as i32 == SINGLE_REFERENCE as i32
    {
        return;
    }
    let cur_order_hint: i32 = (*cm).current_frame.order_hint as i32;
    let mut ref_order_hints: [i32; 2] = [-1, i32::MAX];
    let mut ref_idx: [i32; 2] = [INVALID_IDX, INVALID_IDX];
    let mut i: i32 = 0;
    while i < INTER_REFS_PER_FRAME as i32 {
        let buf: *const RefCntBuffer =
            get_ref_frame_buf(cm, (LAST_FRAME as i32 + i) as MV_REFERENCE_FRAME);
        if !buf.is_null() {
            let ref_order_hint: i32 = (*buf).order_hint as i32;
            if get_relative_dist(order_hint_info, ref_order_hint, cur_order_hint) < 0 {
                if ref_order_hints[0] == -1
                    || get_relative_dist(order_hint_info, ref_order_hint, ref_order_hints[0]) > 0
                {
                    ref_order_hints[0] = ref_order_hint;
                    ref_idx[0] = i;
                }
            } else if get_relative_dist(order_hint_info, ref_order_hint, cur_order_hint) > 0 {
                if ref_order_hints[1] == i32::MAX
                    || get_relative_dist(order_hint_info, ref_order_hint, ref_order_hints[1]) < 0
                {
                    ref_order_hints[1] = ref_order_hint;
                    ref_idx[1] = i;
                }
            }
        }
        i += 1;
    }
    if ref_idx[0] != INVALID_IDX && ref_idx[1] != INVALID_IDX {
        (*skip_mode_info).skip_mode_allowed = 1;
        (*skip_mode_info).ref_frame_idx_0 = if ref_idx[0] < ref_idx[1] {
            ref_idx[0]
        } else {
            ref_idx[1]
        };
        (*skip_mode_info).ref_frame_idx_1 = if ref_idx[0] > ref_idx[1] {
            ref_idx[0]
        } else {
            ref_idx[1]
        };
    } else if ref_idx[0] != INVALID_IDX && ref_idx[1] == INVALID_IDX {
        ref_order_hints[1] = -1;
        let mut i_0: i32 = 0;
        while i_0 < INTER_REFS_PER_FRAME as i32 {
            let buf_0: *const RefCntBuffer =
                get_ref_frame_buf(cm, (LAST_FRAME as i32 + i_0) as MV_REFERENCE_FRAME);
            if !buf_0.is_null() {
                let ref_order_hint_0: i32 = (*buf_0).order_hint as i32;
                if ref_order_hints[0] != -1
                    && get_relative_dist(order_hint_info, ref_order_hint_0, ref_order_hints[0]) < 0
                    && (ref_order_hints[1] == -1
                        || get_relative_dist(order_hint_info, ref_order_hint_0, ref_order_hints[1])
                            > 0)
                {
                    ref_order_hints[1] = ref_order_hint_0;
                    ref_idx[1] = i_0;
                }
            }
            i_0 += 1;
        }
        if ref_order_hints[1] != -1 {
            (*skip_mode_info).skip_mode_allowed = 1;
            (*skip_mode_info).ref_frame_idx_0 = if ref_idx[0] < ref_idx[1] {
                ref_idx[0]
            } else {
                ref_idx[1]
            };
            (*skip_mode_info).ref_frame_idx_1 = if ref_idx[0] > ref_idx[1] {
                ref_idx[0]
            } else {
                ref_idx[1]
            };
        }
    }
}
unsafe extern "C-unwind" fn compare_ref_frame_info(
    arg_a: *const core::ffi::c_void,
    arg_b: *const core::ffi::c_void,
) -> i32 {
    let info_a: *const REF_FRAME_INFO = arg_a as *mut REF_FRAME_INFO;
    let info_b: *const REF_FRAME_INFO = arg_b as *mut REF_FRAME_INFO;
    let sort_idx_diff: i32 = (*info_a).sort_idx - (*info_b).sort_idx;
    if sort_idx_diff != 0 {
        return sort_idx_diff;
    }
    return (*info_a).map_idx - (*info_b).map_idx;
}
#[inline]
unsafe extern "C-unwind" fn set_ref_frame_info(
    remapped_ref_idx: *mut i32,
    frame_idx: i32,
    ref_info: *mut REF_FRAME_INFO,
) {
    if cfg!(debug_assertions) as i32 != 0
        && !(frame_idx >= 0 && frame_idx < INTER_REFS_PER_FRAME as i32)
    {
        crate::platform::ferrisma_assert_fail(
            b"frame_idx >= 0 && frame_idx < INTER_REFS_PER_FRAME\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/common/mvref_common.c\0" as *const u8 as *const core::ffi::c_char,
            1341 as u32,
            (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(*b"set_ref_frame_info\0"))
                .as_ptr(),
        );
    } else {
    };
    *remapped_ref_idx.offset(frame_idx as isize) = (*ref_info).map_idx;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_set_frame_refs")]
pub unsafe extern "C-unwind" fn av1_set_frame_refs(
    cm: *mut AV1_COMMON,
    remapped_ref_idx: *mut i32,
    lst_map_idx: i32,
    gld_map_idx: i32,
) {
    let mut lst_frame_sort_idx: i32 = -1;
    let mut gld_frame_sort_idx: i32 = -1;
    if cfg!(debug_assertions) as i32 != 0
        && (*(*cm).seq_params).order_hint_info.enable_order_hint == 0
    {
        crate::platform::ferrisma_assert_fail(
            b"cm->seq_params->order_hint_info.enable_order_hint\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/common/mvref_common.c\0" as *const u8 as *const core::ffi::c_char,
            1351 as u32,
            (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(*b"av1_set_frame_refs\0"))
                .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0
        && !((*(*cm).seq_params).order_hint_info.order_hint_bits_minus_1 >= 0)
    {
        crate::platform::ferrisma_assert_fail(
            b"cm->seq_params->order_hint_info.order_hint_bits_minus_1 >= 0\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/common/mvref_common.c\0" as *const u8 as *const core::ffi::c_char,
            1352 as u32,
            (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(*b"av1_set_frame_refs\0"))
                .as_ptr(),
        );
    } else {
    };
    let cur_order_hint: i32 = (*cm).current_frame.order_hint as i32;
    let cur_frame_sort_idx: i32 = 1 << (*(*cm).seq_params).order_hint_info.order_hint_bits_minus_1;
    let mut ref_frame_info: [REF_FRAME_INFO; 8] = [REF_FRAME_INFO {
        map_idx: 0,
        buf: 0 as *mut RefCntBuffer,
        sort_idx: 0,
    }; 8];
    let mut ref_flag_list: [i32; 7] = [0, 0, 0, 0, 0, 0, 0];
    let mut i: i32 = 0;
    while i < REF_FRAMES as i32 {
        let map_idx: i32 = i;
        ref_frame_info[i as usize].map_idx = map_idx;
        ref_frame_info[i as usize].sort_idx = -1;
        let buf: *mut RefCntBuffer = (*cm).ref_frame_map[map_idx as usize];
        ref_frame_info[i as usize].buf = buf;
        if !buf.is_null() {
            if cfg!(debug_assertions) as i32 != 0 && !((*buf).ref_count > 0) {
                crate::platform::ferrisma_assert_fail(
                    b"buf->ref_count > 0\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/common/mvref_common.c\0" as *const u8
                        as *const core::ffi::c_char,
                    1371 as u32,
                    (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(
                        *b"av1_set_frame_refs\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            let offset: i32 = (*buf).order_hint as i32;
            ref_frame_info[i as usize].sort_idx = if offset == -1 {
                -1
            } else {
                cur_frame_sort_idx
                    + get_relative_dist(
                        &raw mut (*(*cm).seq_params).order_hint_info,
                        offset,
                        cur_order_hint,
                    )
            };
            if cfg!(debug_assertions) as i32 != 0 && !(ref_frame_info[i as usize].sort_idx >= -1) {
                crate::platform::ferrisma_assert_fail(
                    b"ref_frame_info[i].sort_idx >= -1\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/common/mvref_common.c\0" as *const u8
                        as *const core::ffi::c_char,
                    1379 as u32,
                    (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(
                        *b"av1_set_frame_refs\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            if map_idx == lst_map_idx {
                lst_frame_sort_idx = ref_frame_info[i as usize].sort_idx;
            }
            if map_idx == gld_map_idx {
                gld_frame_sort_idx = ref_frame_info[i as usize].sort_idx;
            }
        }
        i += 1;
    }
    if lst_frame_sort_idx == -1 || lst_frame_sort_idx >= cur_frame_sort_idx {
        aom_internal_error(
            (*cm).error,
            AOM_CODEC_CORRUPT_FRAME,
            b"Inter frame requests a look-ahead frame as LAST\0" as *const u8
                as *const core::ffi::c_char,
        );
    }
    if gld_frame_sort_idx == -1 || gld_frame_sort_idx >= cur_frame_sort_idx {
        aom_internal_error(
            (*cm).error,
            AOM_CODEC_CORRUPT_FRAME,
            b"Inter frame requests a look-ahead frame as GOLDEN\0" as *const u8
                as *const core::ffi::c_char,
        );
    }
    qsort(
        ref_frame_info.as_mut_ptr() as *mut core::ffi::c_void,
        REF_FRAMES as i32 as usize,
        ::core::mem::size_of::<REF_FRAME_INFO>() as usize,
        Some(compare_ref_frame_info),
    );
    let mut fwd_start_idx: i32 = 0;
    let mut fwd_end_idx: i32 = REF_FRAMES as i32 - 1;
    let mut i_0: i32 = 0;
    while i_0 < REF_FRAMES as i32 {
        if ref_frame_info[i_0 as usize].sort_idx == -1 {
            fwd_start_idx += 1;
        } else if ref_frame_info[i_0 as usize].sort_idx >= cur_frame_sort_idx {
            fwd_end_idx = i_0 - 1;
            break;
        }
        i_0 += 1;
    }
    let mut bwd_start_idx: i32 = fwd_end_idx + 1;
    let mut bwd_end_idx: i32 = REF_FRAMES as i32 - 1;
    if bwd_start_idx <= bwd_end_idx {
        set_ref_frame_info(
            remapped_ref_idx,
            ALTREF_FRAME as i32 - LAST_FRAME as i32,
            &raw mut *ref_frame_info.as_mut_ptr().offset(bwd_end_idx as isize),
        );
        ref_flag_list[(ALTREF_FRAME as i32 - LAST_FRAME as i32) as usize] = 1;
        bwd_end_idx -= 1;
    }
    if bwd_start_idx <= bwd_end_idx {
        set_ref_frame_info(
            remapped_ref_idx,
            BWDREF_FRAME as i32 - LAST_FRAME as i32,
            &raw mut *ref_frame_info.as_mut_ptr().offset(bwd_start_idx as isize),
        );
        ref_flag_list[(BWDREF_FRAME as i32 - LAST_FRAME as i32) as usize] = 1;
        bwd_start_idx += 1;
    }
    if bwd_start_idx <= bwd_end_idx {
        set_ref_frame_info(
            remapped_ref_idx,
            ALTREF2_FRAME as i32 - LAST_FRAME as i32,
            &raw mut *ref_frame_info.as_mut_ptr().offset(bwd_start_idx as isize),
        );
        ref_flag_list[(ALTREF2_FRAME as i32 - LAST_FRAME as i32) as usize] = 1;
    }
    let mut i_1: i32 = fwd_start_idx;
    while i_1 <= fwd_end_idx {
        if ref_frame_info[i_1 as usize].map_idx == lst_map_idx {
            set_ref_frame_info(
                remapped_ref_idx,
                LAST_FRAME as i32 - LAST_FRAME as i32,
                &raw mut *ref_frame_info.as_mut_ptr().offset(i_1 as isize),
            );
            ref_flag_list[(LAST_FRAME as i32 - LAST_FRAME as i32) as usize] = 1;
        }
        if ref_frame_info[i_1 as usize].map_idx == gld_map_idx {
            set_ref_frame_info(
                remapped_ref_idx,
                GOLDEN_FRAME as i32 - LAST_FRAME as i32,
                &raw mut *ref_frame_info.as_mut_ptr().offset(i_1 as isize),
            );
            ref_flag_list[(GOLDEN_FRAME as i32 - LAST_FRAME as i32) as usize] = 1;
        }
        i_1 += 1;
    }
    if cfg!(debug_assertions) as i32 != 0
        && !(ref_flag_list[(LAST_FRAME as i32 - LAST_FRAME as i32) as usize] == 1
            && ref_flag_list[(GOLDEN_FRAME as i32 - LAST_FRAME as i32) as usize] == 1)
    {
        crate::platform::ferrisma_assert_fail(
            b"ref_flag_list[LAST_FRAME - LAST_FRAME] == 1 && ref_flag_list[GOLDEN_FRAME - LAST_FRAME] == 1\0"
                as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/mvref_common.c\0" as *const u8
                as *const core::ffi::c_char,
            1464 as u32,
            (::core::mem::transmute::<
                [u8; 19],
                [core::ffi::c_char; 19],
            >(*b"av1_set_frame_refs\0"))
                .as_ptr(),
        );
    } else {
    };
    static ref_frame_list: [MV_REFERENCE_FRAME; 5] = [
        LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
        LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
        BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
        ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
        ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
    ];
    let mut ref_idx: i32 = 0;
    ref_idx = 0;
    while ref_idx < INTER_REFS_PER_FRAME as i32 - 2 {
        let ref_frame: MV_REFERENCE_FRAME = ref_frame_list[ref_idx as usize];
        if !(ref_flag_list[(ref_frame as i32 - LAST_FRAME as i32) as usize] == 1) {
            while fwd_start_idx <= fwd_end_idx
                && (ref_frame_info[fwd_end_idx as usize].map_idx == lst_map_idx
                    || ref_frame_info[fwd_end_idx as usize].map_idx == gld_map_idx)
            {
                fwd_end_idx -= 1;
            }
            if fwd_start_idx > fwd_end_idx {
                break;
            }
            set_ref_frame_info(
                remapped_ref_idx,
                ref_frame as i32 - LAST_FRAME as i32,
                &raw mut *ref_frame_info.as_mut_ptr().offset(fwd_end_idx as isize),
            );
            ref_flag_list[(ref_frame as i32 - LAST_FRAME as i32) as usize] = 1;
            fwd_end_idx -= 1;
        }
        ref_idx += 1;
    }
    while ref_idx < INTER_REFS_PER_FRAME as i32 - 2 {
        let ref_frame_0: MV_REFERENCE_FRAME = ref_frame_list[ref_idx as usize];
        if !(ref_flag_list[(ref_frame_0 as i32 - LAST_FRAME as i32) as usize] == 1) {
            set_ref_frame_info(
                remapped_ref_idx,
                ref_frame_0 as i32 - LAST_FRAME as i32,
                &raw mut *ref_frame_info.as_mut_ptr().offset(fwd_start_idx as isize),
            );
            ref_flag_list[(ref_frame_0 as i32 - LAST_FRAME as i32) as usize] = 1;
        }
        ref_idx += 1;
    }
    let mut i_2: i32 = 0;
    while i_2 < INTER_REFS_PER_FRAME as i32 {
        if cfg!(debug_assertions) as i32 != 0 && !(ref_flag_list[i_2 as usize] == 1) {
            crate::platform::ferrisma_assert_fail(
                b"ref_flag_list[i] == 1\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/mvref_common.c\0" as *const u8
                    as *const core::ffi::c_char,
                1508 as u32,
                (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(
                    *b"av1_set_frame_refs\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        i_2 += 1;
    }
}
