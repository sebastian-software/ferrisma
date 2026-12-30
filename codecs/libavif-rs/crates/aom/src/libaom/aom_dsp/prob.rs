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

// Ported from upstream/aom/aom_dsp/prob.h: the functions and tables that more than one module uses.

use crate::platform::c_assert;
use crate::types::*;

/// Updates an AV1 CDF table (`cdf[0..nsymbs]` probabilities and `cdf[nsymbs]`
/// adaptation counter) in place after observing symbol `val`.
#[inline]
pub(crate) fn update_cdf_slice(cdf: &mut [aom_cdf_prob], val: i8, nsymbs: usize) {
    c_assert!(
        nsymbs < 17,
        c"nsymbs < 17",
        c"upstream/aom/aom_dsp/prob.h",
        111,
        c"update_cdf"
    );
    let count = cdf[nsymbs] as i32;
    let rate = 4 + (count >> 4) + i32::from(nsymbs > 3);
    let val_idx = val as i32;
    let limit = nsymbs.saturating_sub(1).max(1);
    for (i, slot) in cdf[..limit].iter_mut().enumerate() {
        let prob = *slot as i32;
        if (i as i32) < val_idx {
            *slot = (prob + ((CDF_PROB_TOP - prob) >> rate)) as aom_cdf_prob;
        } else {
            *slot = (prob - (prob >> rate)) as aom_cdf_prob;
        }
    }
    cdf[nsymbs] = (cdf[nsymbs] as i32 + i32::from(count < 32)) as aom_cdf_prob;
}

// SAFETY: caller guarantees `cdf` points to at least `nsymbs + 1` writable
// `aom_cdf_prob` entries (the AV1 `CDF_SIZE(nsymbs)` layout) with `1 <= nsymbs < 17`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn update_cdf(cdf: *mut aom_cdf_prob, val: i8, nsymbs: i32) {
    let n = nsymbs as usize;
    let slice = core::slice::from_raw_parts_mut(cdf, n + 1);
    update_cdf_slice(slice, val, n);
}
