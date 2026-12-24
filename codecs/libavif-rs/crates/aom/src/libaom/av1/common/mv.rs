/*
 * Copyright (c) 2022, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

// Ported from upstream/aom/av1/common/mv.h: the functions and tables that more than one module uses.

use crate::aom_dsp::aom_dsp_common::clamp;
use crate::av1::common::common_data::{block_size_high, block_size_wide};
use crate::types::*;
use libc::abs;

pub(crate) static default_warp_params: WarpedMotionParams = {
    let init = WarpedMotionParams {
        wmmat: [
            0,
            0,
            1 << WARPEDMODEL_PREC_BITS,
            0,
            0,
            1 << WARPEDMODEL_PREC_BITS,
        ],
        alpha: 0,
        beta: 0,
        gamma: 0,
        delta: 0,
        wmtype: IDENTITY as i32 as TransformationType,
        invalid: 0,
    };
    init
};

pub(crate) static kZeroFullMv: FULLPEL_MV = {
    let init = fullpel_mv { row: 0, col: 0 };
    init
};

pub(crate) static kZeroMv: MV = {
    let init = mv { row: 0, col: 0 };
    init
};

#[inline]
pub(crate) extern "C-unwind" fn block_center_x(mi_col: i32, bs: BLOCK_SIZE) -> i32 {
    let bw: i32 = block_size_wide[bs as usize] as i32;
    return mi_col * MI_SIZE + bw / 2 - 1;
}

#[inline]
pub(crate) extern "C-unwind" fn block_center_y(mi_row: i32, bs: BLOCK_SIZE) -> i32 {
    let bh: i32 = block_size_high[bs as usize] as i32;
    return mi_row * MI_SIZE + bh / 2 - 1;
}

#[inline]
pub(crate) unsafe extern "C-unwind" fn clamp_fullmv(
    mv: *mut FULLPEL_MV,
    mv_limits: *const FullMvLimits,
) {
    (*mv).col = clamp((*mv).col as i32, (*mv_limits).col_min, (*mv_limits).col_max) as i16;
    (*mv).row = clamp((*mv).row as i32, (*mv_limits).row_min, (*mv_limits).row_max) as i16;
}

#[inline]
pub(crate) unsafe extern "C-unwind" fn clamp_mv(mv: *mut MV, mv_limits: *const SubpelMvLimits) {
    (*mv).col = clamp((*mv).col as i32, (*mv_limits).col_min, (*mv_limits).col_max) as i16;
    (*mv).row = clamp((*mv).row as i32, (*mv_limits).row_min, (*mv_limits).row_max) as i16;
}

#[inline]
pub(crate) unsafe extern "C-unwind" fn convert_fullmv_to_mv(mv: *mut int_mv) {
    (*mv).as_mv = get_mv_from_fullmv(&raw mut (*mv).as_fullmv);
}

#[inline]
pub(crate) extern "C-unwind" fn convert_to_trans_prec(allow_hp: i32, coor: i32) -> i32 {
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
pub(crate) unsafe extern "C-unwind" fn get_fullmv_from_mv(subpel_mv: *const MV) -> FULLPEL_MV {
    let full_mv: FULLPEL_MV = {
        let init = fullpel_mv {
            row: ((*subpel_mv).row as i32 + 3 + ((*subpel_mv).row as i32 >= 0) as i32 >> 3) as i16,
            col: ((*subpel_mv).col as i32 + 3 + ((*subpel_mv).col as i32 >= 0) as i32 >> 3) as i16,
        };
        init
    };
    return full_mv;
}

#[inline]
pub(crate) unsafe extern "C-unwind" fn get_mv_from_fullmv(full_mv: *const FULLPEL_MV) -> MV {
    let subpel_mv: MV = {
        let init = mv {
            row: ((*full_mv).row as i32 * 8) as i16,
            col: ((*full_mv).col as i32 * 8) as i16,
        };
        init
    };
    return subpel_mv;
}

#[inline]
pub(crate) unsafe extern "C-unwind" fn gm_get_motion_vector(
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
pub(crate) unsafe extern "C-unwind" fn integer_mv_precision(mv: *mut MV) {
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
