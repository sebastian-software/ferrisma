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

// Ported from upstream/aom/av1/encoder/cost.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use core::mem::MaybeUninit;

use crate::types::*;

pub static av1_prob_cost: [u16; 128] = [
    512, 506, 501, 495, 489, 484, 478, 473, 467, 462, 456, 451, 446, 441, 435, 430, 425, 420, 415,
    410, 405, 400, 395, 390, 385, 380, 375, 371, 366, 361, 356, 352, 347, 343, 338, 333, 329, 324,
    320, 316, 311, 307, 302, 298, 294, 289, 285, 281, 277, 273, 268, 264, 260, 256, 252, 248, 244,
    240, 236, 232, 228, 224, 220, 216, 212, 209, 205, 201, 197, 194, 190, 186, 182, 179, 175, 171,
    168, 164, 161, 157, 153, 150, 146, 143, 139, 136, 132, 129, 125, 122, 119, 115, 112, 109, 105,
    102, 99, 95, 92, 89, 86, 82, 79, 76, 73, 70, 66, 63, 60, 57, 54, 51, 48, 45, 42, 38, 35, 32,
    29, 26, 23, 20, 18, 15, 12, 9, 6, 3,
];

#[forbid(unsafe_code)]
pub(crate) mod core_impl {
    use core::mem::MaybeUninit;

    use crate::aom_dsp::aom_dsp_common::clamp;
    use crate::aom_ports::bitops::get_msb;
    use crate::av1::encoder::types::*;
    use crate::platform::c_assert;
    use crate::types::*;

    use super::av1_prob_cost;

    #[inline]
    pub(crate) fn get_prob(num: u32, den: u32) -> u8 {
        c_assert!(
            den != 0,
            c"den != 0",
            c"upstream/aom/aom_dsp/prob.h",
            101,
            c"get_prob"
        );
        let p = u64::from(num)
            .wrapping_mul(256)
            .wrapping_add(u64::from(den >> 1))
            .wrapping_div(u64::from(den)) as i32;
        let clipped_prob = p | ((255 - p) >> 23) | i32::from(p == 0);
        clipped_prob as u8
    }

    #[inline]
    pub(crate) fn cost_symbol(mut p15: aom_cdf_prob) -> i32 {
        p15 = clamp(i32::from(p15), 1, CDF_PROB_TOP - 1) as aom_cdf_prob;
        c_assert!(
            0 < i32::from(p15) && i32::from(p15) < (1 << 15),
            c"0 < p15 && p15 < CDF_PROB_TOP",
            c"upstream/aom/av1/encoder/cost.h",
            37,
            c"av1_cost_symbol"
        );
        let shift = CDF_PROB_BITS - 1 - get_msb(u32::from(p15));
        let prob = i32::from(get_prob(
            (i32::from(p15) << shift) as u32,
            CDF_PROB_TOP as u32,
        ));
        c_assert!(
            prob >= 128,
            c"prob >= 128",
            c"upstream/aom/av1/encoder/cost.h",
            40,
            c"av1_cost_symbol"
        );
        i32::from(av1_prob_cost[(prob - 128) as usize]) + shift * (1 << AV1_PROB_COST_SHIFT)
    }

    pub(crate) fn cost_tokens_from_cdf(
        costs: &mut [MaybeUninit<i32>],
        cdf: &[aom_cdf_prob],
        inv_map: Option<&[i32]>,
    ) {
        let mut prev_cdf: aom_cdf_prob = 0;
        for (i, &c) in cdf.iter().enumerate() {
            let mut p15 = (CDF_PROB_TOP - i32::from(c) - i32::from(prev_cdf)) as aom_cdf_prob;
            p15 = i32::from(p15).max(EC_MIN_PROB) as aom_cdf_prob;
            prev_cdf = (CDF_PROB_TOP - i32::from(c)) as aom_cdf_prob;
            let cost = cost_symbol(p15);
            if let Some(map) = inv_map {
                costs[map[i] as usize].write(cost);
            } else {
                costs[i].write(cost);
            }
            if i32::from(c) == CDF_PROB_TOP - (1 << 15) {
                break;
            }
        }
    }
}

#[inline]
pub(crate) extern "C-unwind" fn av1_cost_symbol(p15: aom_cdf_prob) -> i32 {
    core_impl::cost_symbol(p15)
}

// SAFETY: caller guarantees `cdf` points to a valid AV1 CDF array terminated by
// `CDF_PROB_TOP - (1 << 15)` (0), `inv_map` when non-null points to at least as
// many readable non-negative indices, and `costs` points to enough writable
// (possibly uninitialized) `i32` slots to cover every written index without
// aliasing `cdf` or `inv_map`.
pub unsafe extern "C-unwind" fn av1_cost_tokens_from_cdf(
    costs: *mut i32,
    cdf: *const aom_cdf_prob,
    inv_map: *const i32,
) {
    let mut len = 0usize;
    loop {
        let v = *cdf.add(len);
        len += 1;
        if i32::from(v) == CDF_PROB_TOP - (1 << 15) {
            break;
        }
    }
    let cdf_slice = core::slice::from_raw_parts(cdf, len);
    let inv_map_slice = (!inv_map.is_null()).then(|| core::slice::from_raw_parts(inv_map, len));
    let costs_len = match inv_map_slice {
        Some(map) => map.iter().map(|&idx| idx as usize + 1).max().unwrap_or(0),
        None => len,
    };
    let costs_slice = core::slice::from_raw_parts_mut(costs.cast::<MaybeUninit<i32>>(), costs_len);
    core_impl::cost_tokens_from_cdf(costs_slice, cdf_slice, inv_map_slice);
}

#[cfg(test)]
mod tests {
    use core::mem::MaybeUninit;

    use super::*;

    #[test]
    fn get_prob_and_cost_symbol_match_expected_bounds() {
        assert_eq!(core_impl::get_prob(0, 100), 1);
        assert_eq!(core_impl::get_prob(50, 100), 128);
        assert_eq!(core_impl::get_prob(100, 100), 255);
        // p15 = 16384 (probability 0.5) => 1 bit => 1 << AV1_PROB_COST_SHIFT
        assert_eq!(av1_cost_symbol(16384), 512);
        // Clamped endpoints stay well-defined and monotonic.
        assert!(av1_cost_symbol(0) == av1_cost_symbol(1));
        assert!(av1_cost_symbol(32768) == av1_cost_symbol(32767));
        assert!(av1_cost_symbol(1000) > av1_cost_symbol(20000));
    }

    #[test]
    fn cost_tokens_from_cdf_handles_direct_and_mapped_outputs() {
        // 3-symbol AV1 inverse CDF: symbols have probabilities 16384, 8192, 8192.
        let cdf: [aom_cdf_prob; 3] = [16384, 8192, 0];
        let mut costs = [MaybeUninit::<i32>::uninit(); 3];
        core_impl::cost_tokens_from_cdf(&mut costs, &cdf, None);
        // SAFETY: all 3 elements were initialized by `cost_tokens_from_cdf`.
        let out = unsafe {
            [
                costs[0].assume_init(),
                costs[1].assume_init(),
                costs[2].assume_init(),
            ]
        };
        assert_eq!(out[0], av1_cost_symbol(16384));
        assert_eq!(out[1], av1_cost_symbol(8192));
        assert_eq!(out[2], av1_cost_symbol(8192));

        // Same CDF through the C-ABI shim with an inverse permutation map on uninit storage.
        let inv_map = [2i32, 0, 1];
        let mut mapped = [MaybeUninit::<i32>::uninit(); 3];
        // SAFETY: `cdf` is 0-terminated, `inv_map` has 3 valid indices in 0..3, and `mapped` has 3 slots.
        unsafe {
            av1_cost_tokens_from_cdf(
                mapped.as_mut_ptr().cast::<i32>(),
                cdf.as_ptr(),
                inv_map.as_ptr(),
            );
            assert_eq!(mapped[2].assume_init(), out[0]);
            assert_eq!(mapped[0].assume_init(), out[1]);
            assert_eq!(mapped[1].assume_init(), out[2]);
        }
    }
}
