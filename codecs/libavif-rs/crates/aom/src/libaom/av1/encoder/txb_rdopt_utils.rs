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

#[forbid(unsafe_code)]
pub(crate) mod core_impl {
    use crate::types::*;

    #[inline]
    pub(crate) fn get_dqv(dequant_val: i16, iq_weight: Option<qm_val_t>) -> i32 {
        let mut dqv = i32::from(dequant_val);
        if let Some(iq) = iq_weight {
            dqv = (i32::from(iq) * dqv + (1 << (AOM_QM_BITS - 1))) >> AOM_QM_BITS;
        }
        dqv
    }

    #[inline]
    pub(crate) fn get_dqv_at(
        dequant: &[i16; 2],
        coeff_idx: usize,
        iqmatrix: Option<&[qm_val_t]>,
    ) -> i32 {
        get_dqv(
            dequant[usize::from(coeff_idx != 0)],
            iqmatrix.map(|m| m[coeff_idx]),
        )
    }
}

// SAFETY: caller guarantees `dequant` points to readable DC/AC dequant entries
// covering index `usize::from(coeff_idx != 0)` and, when `iqmatrix` is non-null,
// `iqmatrix` points to a readable `qm_val_t` at index `coeff_idx`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn get_dqv(
    dequant: *const i16,
    coeff_idx: i32,
    iqmatrix: *const qm_val_t,
) -> i32 {
    let dequant_val = *dequant.add(usize::from(coeff_idx != 0));
    let iq_weight = (!iqmatrix.is_null()).then(|| *iqmatrix.offset(coeff_idx as isize));
    core_impl::get_dqv(dequant_val, iq_weight)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn get_dqv_without_and_with_iqmatrix() {
        let dequant = [24i16, 40i16];
        let iq: [qm_val_t; 4] = [32, 16, 48, 64];
        assert_eq!(core_impl::get_dqv_at(&dequant, 0, None), 24);
        assert_eq!(core_impl::get_dqv_at(&dequant, 3, None), 40);
        // (iq * dqv + (1 << (AOM_QM_BITS - 1))) >> AOM_QM_BITS with AOM_QM_BITS = 5
        assert_eq!(core_impl::get_dqv_at(&dequant, 0, Some(&iq)), 24);
        assert_eq!(core_impl::get_dqv_at(&dequant, 1, Some(&iq)), 20);
        assert_eq!(core_impl::get_dqv_at(&dequant, 2, Some(&iq)), 60);

        // SAFETY: `dequant` has 2 elements and `iq` has 4 elements; indices 0 and 2 are in bounds.
        unsafe {
            assert_eq!(get_dqv(dequant.as_ptr(), 0, core::ptr::null()), 24);
            assert_eq!(get_dqv(dequant.as_ptr(), 2, iq.as_ptr()), 60);
        }
    }
}
