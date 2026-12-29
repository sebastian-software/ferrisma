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

// Ported from upstream/aom/aom_dsp/recenter.h: the functions and tables that more than one module uses.

#![forbid(unsafe_code)]

#[inline]
pub(crate) extern "C-unwind" fn inv_recenter_finite_nonneg(n: u16, r: u16, v: u16) -> u16 {
    if (r as i32) << 1 <= n as i32 {
        return inv_recenter_nonneg(r, v);
    } else {
        return (n as i32 - 1 - inv_recenter_nonneg((n as i32 - 1 - r as i32) as u16, v) as i32)
            as u16;
    };
}

#[inline]
pub(crate) extern "C-unwind" fn inv_recenter_nonneg(r: u16, v: u16) -> u16 {
    if v as i32 > (r as i32) << 1 {
        return v;
    } else if v as i32 & 1 == 0 {
        return ((v as i32 >> 1) + r as i32) as u16;
    } else {
        return (r as i32 - (v as i32 + 1 >> 1)) as u16;
    };
}

#[inline]
pub(crate) extern "C-unwind" fn recenter_finite_nonneg(n: u16, r: u16, v: u16) -> u16 {
    if (r as i32) << 1 <= n as i32 {
        return recenter_nonneg(r, v);
    } else {
        return recenter_nonneg(
            (n as i32 - 1 - r as i32) as u16,
            (n as i32 - 1 - v as i32) as u16,
        );
    };
}

#[inline]
pub(crate) extern "C-unwind" fn recenter_nonneg(r: u16, v: u16) -> u16 {
    if v as i32 > (r as i32) << 1 {
        return v;
    } else if v as i32 >= r as i32 {
        return ((v as i32 - r as i32) << 1) as u16;
    } else {
        return (((r as i32 - v as i32) << 1) - 1) as u16;
    };
}
