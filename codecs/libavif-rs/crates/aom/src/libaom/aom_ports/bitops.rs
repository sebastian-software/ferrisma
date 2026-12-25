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

// Ported from upstream/aom/aom_ports/bitops.h: the functions and tables that more than one module uses.

#![forbid(unsafe_code)]

use crate::platform::c_assert;

#[inline]
pub(crate) extern "C-unwind" fn aom_ceil_log2(n: i32) -> i32 {
    if n < 2 {
        return 0;
    }
    return get_msb((n - 1) as u32) + 1;
}

#[inline]
pub(crate) extern "C-unwind" fn get_msb(n: u32) -> i32 {
    c_assert!(
        n != 0 as u32,
        c"n != 0",
        c"upstream/aom/aom_ports/bitops.h",
        43,
        c"get_msb"
    );
    return 31 ^ n.leading_zeros() as i32;
}
