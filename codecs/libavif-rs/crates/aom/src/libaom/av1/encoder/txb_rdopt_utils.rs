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

// Ported from upstream/aom/av1/encoder/txb_rdopt_utils.h: the functions and tables that more than one module uses.

use crate::types::*;

#[inline]
pub(crate) unsafe extern "C-unwind" fn get_dqv(
    dequant: *const i16,
    coeff_idx: i32,
    iqmatrix: *const qm_val_t,
) -> i32 {
    let mut dqv: i32 = *dequant.offset((coeff_idx != 0) as i32 as isize) as i32;
    if !iqmatrix.is_null() {
        dqv = *iqmatrix.offset(coeff_idx as isize) as i32 * dqv + (1 << AOM_QM_BITS - 1)
            >> AOM_QM_BITS;
    }
    return dqv;
}
