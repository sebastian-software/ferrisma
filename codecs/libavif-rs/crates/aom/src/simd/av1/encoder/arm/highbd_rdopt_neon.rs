/*
 * Copyright (c) 2023, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

// Translated by hand from upstream/aom/av1/encoder/arm/highbd_rdopt_neon.c
// (ADR 0056).
use crate::simd::av1__encoder__arm__txfm_neon::load_s32x4;
use crate::types::tran_low_t;
use core::arch::aarch64::*;

#[inline]
#[target_feature(enable = "neon")]
fn highbd_block_error_neon_impl(
    coeff: &[tran_low_t],
    dqcoeff: &[tran_low_t],
    bd: i32,
) -> (i64, i64) {
    let mut err_u64 = vdupq_n_u64(0);
    let mut ssz_s64 = vdupq_n_s64(0);

    let shift: i32 = 2 * (bd - 8);
    let rounding: i32 = (1 << shift) >> 1;

    let (c_chunks, _) = coeff.as_chunks::<4>();
    let (d_chunks, _) = dqcoeff.as_chunks::<4>();
    for (c_chunk, d_chunk) in c_chunks.iter().zip(d_chunks.iter()) {
        let c = load_s32x4(c_chunk);
        let d = load_s32x4(d_chunk);

        let diff = vreinterpretq_u32_s32(vabdq_s32(c, d));

        err_u64 = vmlal_u32(err_u64, vget_low_u32(diff), vget_low_u32(diff));
        err_u64 = vmlal_u32(err_u64, vget_high_u32(diff), vget_high_u32(diff));

        ssz_s64 = vmlal_s32(ssz_s64, vget_low_s32(c), vget_low_s32(c));
        ssz_s64 = vmlal_s32(ssz_s64, vget_high_s32(c), vget_high_s32(c));
    }

    let ssz_val = (vaddvq_s64(ssz_s64) + rounding as i64) >> shift;
    let err_val = ((vaddvq_u64(err_u64) as i64) + rounding as i64) >> shift;
    (err_val, ssz_val)
}

// SAFETY: caller guarantees `block_size >= 16` and `block_size % 16 == 0`,
// `coeff` and `dqcoeff` each point to `block_size` readable `tran_low_t`
// elements, and `ssz` is valid for writes.
pub unsafe extern "C-unwind" fn av1_highbd_block_error_neon(
    coeff: *const tran_low_t,
    dqcoeff: *const tran_low_t,
    block_size: isize,
    ssz: *mut i64,
    bd: i32,
) -> i64 {
    debug_assert!(block_size >= 16);
    debug_assert!(block_size % 16 == 0);
    let len = block_size as usize;
    let coeff_slice = core::slice::from_raw_parts(coeff, len);
    let dqcoeff_slice = core::slice::from_raw_parts(dqcoeff, len);
    let (err, ssz_val) = highbd_block_error_neon_impl(coeff_slice, dqcoeff_slice, bd);
    *ssz = ssz_val;
    err
}
