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

use crate::types::*;

pub(crate) static default_warp_params: WarpedMotionParams = WarpedMotionParams {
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

pub(crate) static kZeroFullMv: FULLPEL_MV = fullpel_mv { row: 0, col: 0 };

pub(crate) static kZeroMv: MV = mv { row: 0, col: 0 };

#[forbid(unsafe_code)]
pub(crate) mod core {
    use crate::aom_dsp::aom_dsp_common::clamp;
    use crate::av1::common::common_data::{block_size_high, block_size_wide};
    use crate::platform::c_assert;
    use crate::types::*;

    #[inline]
    pub(crate) fn block_center_x(mi_col: i32, bs: BLOCK_SIZE) -> i32 {
        let bw = i32::from(block_size_wide[bs as usize]);
        mi_col * MI_SIZE + bw / 2 - 1
    }

    #[inline]
    pub(crate) fn block_center_y(mi_row: i32, bs: BLOCK_SIZE) -> i32 {
        let bh = i32::from(block_size_high[bs as usize]);
        mi_row * MI_SIZE + bh / 2 - 1
    }

    #[inline]
    pub(crate) fn clamp_fullmv(mv: &mut FULLPEL_MV, mv_limits: &FullMvLimits) {
        mv.col = clamp(i32::from(mv.col), mv_limits.col_min, mv_limits.col_max) as i16;
        mv.row = clamp(i32::from(mv.row), mv_limits.row_min, mv_limits.row_max) as i16;
    }

    #[inline]
    pub(crate) fn clamp_mv(mv: &mut MV, mv_limits: &SubpelMvLimits) {
        mv.col = clamp(i32::from(mv.col), mv_limits.col_min, mv_limits.col_max) as i16;
        mv.row = clamp(i32::from(mv.row), mv_limits.row_min, mv_limits.row_max) as i16;
    }

    #[inline]
    pub(crate) fn convert_to_trans_prec(allow_hp: i32, coor: i32) -> i32 {
        if allow_hp != 0 {
            if coor < 0 {
                -((-coor + ((1 << (16 - 3)) >> 1)) >> (16 - 3))
            } else {
                (coor + ((1 << (16 - 3)) >> 1)) >> (16 - 3)
            }
        } else {
            (if coor < 0 {
                -((-coor + ((1 << (16 - 2)) >> 1)) >> (16 - 2))
            } else {
                (coor + ((1 << (16 - 2)) >> 1)) >> (16 - 2)
            }) * 2
        }
    }

    #[inline]
    pub(crate) fn get_fullmv_from_mv(subpel_mv: &MV) -> FULLPEL_MV {
        FULLPEL_MV {
            row: ((i32::from(subpel_mv.row) + 3 + i32::from(subpel_mv.row >= 0)) >> 3) as i16,
            col: ((i32::from(subpel_mv.col) + 3 + i32::from(subpel_mv.col >= 0)) >> 3) as i16,
        }
    }

    #[inline]
    pub(crate) fn get_mv_from_fullmv(full_mv: &FULLPEL_MV) -> MV {
        MV {
            row: (i32::from(full_mv.row) * 8) as i16,
            col: (i32::from(full_mv.col) * 8) as i16,
        }
    }

    #[inline]
    pub(crate) fn integer_mv_precision(mv: &mut MV) {
        let row_mod = i32::from(mv.row) % 8;
        if row_mod != 0 {
            let mut row = i32::from(mv.row) - row_mod;
            if row_mod.abs() > 4 {
                if row_mod > 0 {
                    row += 8;
                } else {
                    row -= 8;
                }
            }
            mv.row = row as i16;
        }
        let col_mod = i32::from(mv.col) % 8;
        if col_mod != 0 {
            let mut col = i32::from(mv.col) - col_mod;
            if col_mod.abs() > 4 {
                if col_mod > 0 {
                    col += 8;
                } else {
                    col -= 8;
                }
            }
            mv.col = col as i16;
        }
    }

    #[inline]
    pub(crate) fn gm_get_motion_vector(
        gm: &WarpedMotionParams,
        allow_hp: i32,
        bsize: BLOCK_SIZE,
        mi_col: i32,
        mi_row: i32,
        is_integer: i32,
    ) -> int_mv {
        if gm.wmtype as i32 == IDENTITY as i32 {
            return int_mv { as_int: 0 };
        }
        let mat = &gm.wmmat;
        if gm.wmtype as i32 == TRANSLATION as i32 {
            let mut mv = MV {
                row: (mat[0] >> GM_TRANS_ONLY_PREC_DIFF) as i16,
                col: (mat[1] >> GM_TRANS_ONLY_PREC_DIFF) as i16,
            };
            c_assert!(
                (1 & (i32::from(mv.row) | i32::from(mv.col))) == 0 || allow_hp != 0,
                c"IMPLIES(1 & (res.as_mv.row | res.as_mv.col), allow_hp)",
                c"upstream/aom/av1/common/mv.h",
                268,
                c"gm_get_motion_vector"
            );
            if is_integer != 0 {
                integer_mv_precision(&mut mv);
            }
            return int_mv { as_mv: mv };
        }
        let x = block_center_x(mi_col, bsize);
        let y = block_center_y(mi_row, bsize);
        if gm.wmtype as i32 == ROTZOOM as i32 {
            c_assert!(
                mat[5] == mat[2],
                c"gm->wmmat[5] == gm->wmmat[2]",
                c"upstream/aom/av1/common/mv.h",
                279,
                c"gm_get_motion_vector"
            );
            c_assert!(
                mat[4] == -mat[3],
                c"gm->wmmat[4] == -gm->wmmat[3]",
                c"upstream/aom/av1/common/mv.h",
                280,
                c"gm_get_motion_vector"
            );
        }
        let xc = (mat[2] - (1 << WARPEDMODEL_PREC_BITS)) * x + mat[3] * y + mat[0];
        let yc = mat[4] * x + (mat[5] - (1 << WARPEDMODEL_PREC_BITS)) * y + mat[1];
        let mut mv = MV {
            row: convert_to_trans_prec(allow_hp, yc) as i16,
            col: convert_to_trans_prec(allow_hp, xc) as i16,
        };
        if is_integer != 0 {
            integer_mv_precision(&mut mv);
        }
        int_mv { as_mv: mv }
    }
}

#[inline]
pub(crate) extern "C-unwind" fn block_center_x(mi_col: i32, bs: BLOCK_SIZE) -> i32 {
    core::block_center_x(mi_col, bs)
}

#[inline]
pub(crate) extern "C-unwind" fn block_center_y(mi_row: i32, bs: BLOCK_SIZE) -> i32 {
    core::block_center_y(mi_row, bs)
}

// SAFETY: caller guarantees `mv` points to an initialized writable `FULLPEL_MV`
// and `mv_limits` points to an initialized readable `FullMvLimits`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn clamp_fullmv(
    mv: *mut FULLPEL_MV,
    mv_limits: *const FullMvLimits,
) {
    core::clamp_fullmv(&mut *mv, &*mv_limits);
}

// SAFETY: caller guarantees `mv` points to an initialized writable `MV` and
// `mv_limits` points to an initialized readable `SubpelMvLimits`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn clamp_mv(mv: *mut MV, mv_limits: *const SubpelMvLimits) {
    core::clamp_mv(&mut *mv, &*mv_limits);
}

// SAFETY: caller guarantees `mv` points to a valid writable `int_mv` whose
// `as_fullmv` field is initialized.
#[inline]
pub(crate) unsafe extern "C-unwind" fn convert_fullmv_to_mv(mv: *mut int_mv) {
    let full = (*mv).as_fullmv;
    (*mv).as_mv = core::get_mv_from_fullmv(&full);
}

// SAFETY: caller guarantees `subpel_mv` points to an initialized readable `MV`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn get_fullmv_from_mv(subpel_mv: *const MV) -> FULLPEL_MV {
    core::get_fullmv_from_mv(&*subpel_mv)
}

// SAFETY: caller guarantees `full_mv` points to an initialized readable `FULLPEL_MV`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn get_mv_from_fullmv(full_mv: *const FULLPEL_MV) -> MV {
    core::get_mv_from_fullmv(&*full_mv)
}

// SAFETY: caller guarantees `gm` points to an initialized readable `WarpedMotionParams`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn gm_get_motion_vector(
    gm: *const WarpedMotionParams,
    allow_hp: i32,
    bsize: BLOCK_SIZE,
    mi_col: i32,
    mi_row: i32,
    is_integer: i32,
) -> int_mv {
    core::gm_get_motion_vector(&*gm, allow_hp, bsize, mi_col, mi_row, is_integer)
}

// SAFETY: caller guarantees `mv` points to an initialized writable `MV`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn integer_mv_precision(mv: *mut MV) {
    core::integer_mv_precision(&mut *mv);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn block_centers_and_mv_conversions() {
        assert_eq!(block_center_x(0, BLOCK_8X8), 3);
        assert_eq!(block_center_y(2, BLOCK_16X16), 2 * MI_SIZE + 8 - 1);

        let full = FULLPEL_MV { row: -5, col: 12 };
        let sub = core::get_mv_from_fullmv(&full);
        assert_eq!((sub.row, sub.col), (-40, 96));

        let back = core::get_fullmv_from_mv(&sub);
        assert_eq!((back.row, back.col), (-5, 12));

        // Symmetric rounding toward zero on exact half-pel ties (+4 -> +1, -4 -> -1, +3 -> 0, -3 -> 0).
        let pos_tie = core::get_fullmv_from_mv(&MV { row: 4, col: 3 });
        assert_eq!((pos_tie.row, pos_tie.col), (1, 0));
        let neg_tie = core::get_fullmv_from_mv(&MV { row: -4, col: -3 });
        assert_eq!((neg_tie.row, neg_tie.col), (-1, 0));

        // Exercise raw-pointer shim under Miri.
        let mut imv = int_mv { as_fullmv: full };
        // SAFETY: `imv` is initialized via `as_fullmv`.
        unsafe {
            convert_fullmv_to_mv(&raw mut imv);
            assert_eq!((imv.as_mv.row, imv.as_mv.col), (-40, 96));
        }
    }

    #[test]
    fn clamp_and_integer_mv_precision_round_trip() {
        let mut f = FULLPEL_MV {
            row: 500,
            col: -500,
        };
        let flim = FullMvLimits {
            col_min: -100,
            col_max: 120,
            row_min: -80,
            row_max: 90,
        };
        // SAFETY: stack-local initialized structs.
        unsafe { clamp_fullmv(&raw mut f, &raw const flim) };
        assert_eq!((f.row, f.col), (90, -100));

        let mut s = MV { row: 13, col: -13 };
        // SAFETY: stack-local initialized `MV`.
        unsafe { integer_mv_precision(&raw mut s) };
        // 13 % 8 = 5 (>4) -> 16; -13 % 8 = -5 (abs > 4) -> -16.
        assert_eq!((s.row, s.col), (16, -16));

        let mut s2 = MV { row: 12, col: -12 };
        core::integer_mv_precision(&mut s2);
        // 12 % 8 = 4 (not >4) -> 8; -12 % 8 = -4 -> -8.
        assert_eq!((s2.row, s2.col), (8, -8));

        let slim = SubpelMvLimits {
            col_min: -4,
            col_max: 4,
            row_min: -6,
            row_max: 6,
        };
        // SAFETY: stack-local initialized structs.
        unsafe { clamp_mv(&raw mut s2, &raw const slim) };
        assert_eq!((s2.row, s2.col), (6, -4));
    }

    #[test]
    fn gm_get_motion_vector_modes() {
        // IDENTITY -> zero MV.
        // SAFETY: `default_warp_params` is a static `WarpedMotionParams`.
        let id = unsafe {
            gm_get_motion_vector(&raw const default_warp_params, 1, BLOCK_16X16, 4, 4, 0)
        };
        // SAFETY: `as_int` is initialized.
        assert_eq!(unsafe { id.as_int }, 0);

        // TRANSLATION mode.
        let mut gm = default_warp_params;
        gm.wmtype = TRANSLATION as TransformationType;
        gm.wmmat[0] = 24 << GM_TRANS_ONLY_PREC_DIFF;
        gm.wmmat[1] = -14 << GM_TRANS_ONLY_PREC_DIFF;
        let tr = core::gm_get_motion_vector(&gm, 1, BLOCK_16X16, 0, 0, 0);
        // SAFETY: initialized via `as_mv`.
        assert_eq!(unsafe { (tr.as_mv.row, tr.as_mv.col) }, (24, -14));
        let tr_int = core::gm_get_motion_vector(&gm, 1, BLOCK_16X16, 0, 0, 1);
        // SAFETY: initialized via `as_mv`.
        assert_eq!(unsafe { (tr_int.as_mv.row, tr_int.as_mv.col) }, (24, -16));

        // ROTZOOM mode with slight scale/rotation.
        let mut rz = default_warp_params;
        rz.wmtype = ROTZOOM as TransformationType;
        rz.wmmat[0] = 4 << 13;
        rz.wmmat[1] = -2 << 13;
        rz.wmmat[2] = (1 << WARPEDMODEL_PREC_BITS) + 64;
        rz.wmmat[3] = 32;
        rz.wmmat[4] = -32;
        rz.wmmat[5] = rz.wmmat[2];
        let hp = core::gm_get_motion_vector(&rz, 1, BLOCK_16X16, 2, 3, 0);
        let lp = core::gm_get_motion_vector(&rz, 0, BLOCK_16X16, 2, 3, 0);
        // Low-precision MV must be even.
        // SAFETY: initialized via `as_mv`.
        unsafe {
            assert_eq!(lp.as_mv.row & 1, 0);
            assert_eq!(lp.as_mv.col & 1, 0);
            assert!((hp.as_mv.row - lp.as_mv.row).abs() <= 1);
            assert!((hp.as_mv.col - lp.as_mv.col).abs() <= 1);
        }
    }
}
