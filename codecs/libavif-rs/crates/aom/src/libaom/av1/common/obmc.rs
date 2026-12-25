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

// Ported from upstream/aom/av1/common/obmc.h: the functions and tables that more than one module uses.

use crate::av1::common::av1_common_int::av1_num_planes;
use crate::av1::common::blockd::is_neighbor_overlappable;
use crate::av1::common::common_data::{mi_size_high, mi_size_wide};
use crate::types::*;

#[inline]
pub(crate) unsafe extern "C-unwind" fn foreach_overlappable_nb_above(
    cm: *const AV1_COMMON,
    xd: *mut MACROBLOCKD,
    nb_max: i32,
    fun: overlappable_nb_visitor_t,
    fun_ctxt: *mut core::ffi::c_void,
) {
    if !(*xd).up_available {
        return;
    }
    let num_planes: i32 = av1_num_planes(cm) as i32;
    let mut nb_count: i32 = 0;
    let mi_col: i32 = (*xd).mi_col;
    let prev_row_mi: *mut *mut MB_MODE_INFO = ((*xd).mi)
        .offset(-(mi_col as isize))
        .offset(-((1 * (*xd).mi_stride) as isize));
    let end_col: i32 = if (mi_col + (*xd).width as i32) < (*cm).mi_params.mi_cols {
        mi_col + (*xd).width as i32
    } else {
        (*cm).mi_params.mi_cols
    };
    let mut mi_step: u8 = 0;
    let mut above_mi_col: i32 = mi_col;
    while above_mi_col < end_col && nb_count < nb_max {
        let mut above_mi: *mut *mut MB_MODE_INFO = prev_row_mi.offset(above_mi_col as isize);
        mi_step = (if (mi_size_wide[(**above_mi.offset(0)).bsize as usize] as i32)
            < mi_size_wide[BLOCK_64X64 as i32 as usize] as i32
        {
            mi_size_wide[(**above_mi.offset(0)).bsize as usize] as i32
        } else {
            mi_size_wide[BLOCK_64X64 as i32 as usize] as i32
        }) as u8;
        if mi_step as i32 == 1 {
            above_mi_col &= !(1);
            above_mi = prev_row_mi.offset(above_mi_col as isize).offset(1);
            mi_step = 2 as u8;
        }
        if is_neighbor_overlappable(*above_mi) != 0 {
            nb_count += 1;
            fun.expect("non-null function pointer")(
                xd,
                0,
                above_mi_col - mi_col,
                (if ((*xd).width as i32) < mi_step as i32 {
                    (*xd).width as i32
                } else {
                    mi_step as i32
                }) as u8,
                0,
                *above_mi,
                fun_ctxt,
                num_planes,
            );
        }
        above_mi_col += mi_step as i32;
    }
}

#[inline]
pub(crate) unsafe extern "C-unwind" fn foreach_overlappable_nb_left(
    cm: *const AV1_COMMON,
    xd: *mut MACROBLOCKD,
    nb_max: i32,
    fun: overlappable_nb_visitor_t,
    fun_ctxt: *mut core::ffi::c_void,
) {
    if !(*xd).left_available {
        return;
    }
    let num_planes: i32 = av1_num_planes(cm) as i32;
    let mut nb_count: i32 = 0;
    let mi_row: i32 = (*xd).mi_row;
    let prev_col_mi: *mut *mut MB_MODE_INFO = ((*xd).mi)
        .offset(-(1 as isize))
        .offset(-((mi_row * (*xd).mi_stride) as isize));
    let end_row: i32 = if (mi_row + (*xd).height as i32) < (*cm).mi_params.mi_rows {
        mi_row + (*xd).height as i32
    } else {
        (*cm).mi_params.mi_rows
    };
    let mut mi_step: u8 = 0;
    let mut left_mi_row: i32 = mi_row;
    while left_mi_row < end_row && nb_count < nb_max {
        let mut left_mi: *mut *mut MB_MODE_INFO =
            prev_col_mi.offset((left_mi_row * (*xd).mi_stride) as isize);
        mi_step = (if (mi_size_high[(**left_mi.offset(0)).bsize as usize] as i32)
            < mi_size_high[BLOCK_64X64 as i32 as usize] as i32
        {
            mi_size_high[(**left_mi.offset(0)).bsize as usize] as i32
        } else {
            mi_size_high[BLOCK_64X64 as i32 as usize] as i32
        }) as u8;
        if mi_step as i32 == 1 {
            left_mi_row &= !(1);
            left_mi = prev_col_mi.offset(((left_mi_row + 1) * (*xd).mi_stride) as isize);
            mi_step = 2 as u8;
        }
        if is_neighbor_overlappable(*left_mi) != 0 {
            nb_count += 1;
            fun.expect("non-null function pointer")(
                xd,
                left_mi_row - mi_row,
                0,
                (if ((*xd).height as i32) < mi_step as i32 {
                    (*xd).height as i32
                } else {
                    mi_step as i32
                }) as u8,
                1,
                *left_mi,
                fun_ctxt,
                num_planes,
            );
        }
        left_mi_row += mi_step as i32;
    }
}
