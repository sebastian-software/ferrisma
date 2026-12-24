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

// Ported from upstream/aom/av1/encoder/random.h: the functions and tables that more than one module uses.

#[inline]
pub(crate) unsafe extern "C-unwind" fn lcg_next(state: *mut u32) -> u32 {
    *state = (*state as u64)
        .wrapping_mul(1103515245 as u64)
        .wrapping_add(12345 as u64) as u32;
    return *state;
}

#[inline]
pub(crate) unsafe extern "C-unwind" fn lcg_rand16(state: *mut u32) -> u32 {
    return (lcg_next(state))
        .wrapping_div(65536 as u32)
        .wrapping_rem(32768 as u32);
}
