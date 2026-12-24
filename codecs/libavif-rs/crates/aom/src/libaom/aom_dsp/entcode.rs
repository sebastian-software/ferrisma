/*
 * Copyright (c) 2001-2016, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

// Ported from upstream/aom/aom_dsp/entcode.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::types::*;

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_od_ec_tell_frac")]
pub extern "C-unwind" fn od_ec_tell_frac(nbits_total: u32, mut rng: u32) -> u32 {
    let mut nbits: u32 = 0;
    let mut l: i32 = 0;
    let mut i: i32 = 0;
    nbits = nbits_total << OD_BITRES;
    l = 0;
    i = OD_BITRES;
    loop {
        let fresh0 = i;
        i = i - 1;
        if !(fresh0 > 0) {
            break;
        }
        let mut b: i32 = 0;
        rng = rng.wrapping_mul(rng) >> 15;
        b = (rng >> 16) as i32;
        l = l << 1 | b;
        rng >>= b;
    }
    return nbits.wrapping_sub(l as u32);
}
