/*
 * Copyright (c) 2019, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

// Translated by hand from upstream/aom/av1/encoder/arm/av1_error_neon.c
// (ADR 0056).
use crate::simd::av1__encoder__arm__txfm_neon::{array_ref, load_s16x8, load_tran_low_s16q};
use crate::types::tran_low_t;
use core::arch::aarch64::*;

#[inline]
#[target_feature(enable = "neon")]
fn block_error_neon_impl(coeff: &[tran_low_t], dqcoeff: &[tran_low_t]) -> (i64, i64) {
    let mut err_u64 = vdupq_n_u64(0);
    let mut ssz_s64 = vdupq_n_s64(0);

    let (c_chunks, _) = coeff.as_chunks::<16>();
    let (d_chunks, _) = dqcoeff.as_chunks::<16>();
    for (c_chunk, d_chunk) in c_chunks.iter().zip(d_chunks.iter()) {
        let c0 = load_tran_low_s16q(array_ref(c_chunk, 0));
        let c1 = load_tran_low_s16q(array_ref(c_chunk, 8));
        let d0 = load_tran_low_s16q(array_ref(d_chunk, 0));
        let d1 = load_tran_low_s16q(array_ref(d_chunk, 8));

        let diff0 = vreinterpretq_u16_s16(vabdq_s16(c0, d0));
        let diff1 = vreinterpretq_u16_s16(vabdq_s16(c1, d1));

        // By operating on unsigned integers we can store up to 4 squared diff in a
        // 32-bit element before having to widen to 64 bits.
        let mut err = vmull_u16(vget_low_u16(diff0), vget_low_u16(diff0));
        err = vmlal_u16(err, vget_high_u16(diff0), vget_high_u16(diff0));
        err = vmlal_u16(err, vget_low_u16(diff1), vget_low_u16(diff1));
        err = vmlal_u16(err, vget_high_u16(diff1), vget_high_u16(diff1));
        err_u64 = vpadalq_u32(err_u64, err);

        // We can't do the same here as we're operating on signed integers, so we
        // can only accumulate 2 squares.
        let mut ssz0 = vmull_s16(vget_low_s16(c0), vget_low_s16(c0));
        ssz0 = vmlal_s16(ssz0, vget_high_s16(c0), vget_high_s16(c0));
        ssz_s64 = vpadalq_s32(ssz_s64, ssz0);

        let mut ssz1 = vmull_s16(vget_low_s16(c1), vget_low_s16(c1));
        ssz1 = vmlal_s16(ssz1, vget_high_s16(c1), vget_high_s16(c1));
        ssz_s64 = vpadalq_s32(ssz_s64, ssz1);
    }

    (vaddvq_u64(err_u64) as i64, vaddvq_s64(ssz_s64))
}

// SAFETY: caller guarantees `block_size >= 16` and `block_size % 16 == 0`,
// `coeff` and `dqcoeff` each point to `block_size` readable `tran_low_t`
// elements, and `ssz` is valid for writes.
pub unsafe extern "C-unwind" fn av1_block_error_neon(
    coeff: *const tran_low_t,
    dqcoeff: *const tran_low_t,
    block_size: isize,
    ssz: *mut i64,
) -> i64 {
    debug_assert!(block_size >= 16);
    debug_assert!(block_size % 16 == 0);
    let len = block_size as usize;
    let coeff_slice = core::slice::from_raw_parts(coeff, len);
    let dqcoeff_slice = core::slice::from_raw_parts(dqcoeff, len);
    let (err, ssz_val) = block_error_neon_impl(coeff_slice, dqcoeff_slice);
    *ssz = ssz_val;
    err
}

#[inline]
#[target_feature(enable = "neon")]
fn block_error_lp_neon_impl(coeff: &[i16], dqcoeff: &[i16]) -> i64 {
    let mut err_u64 = vdupq_n_u64(0);

    let (c_chunks, _) = coeff.as_chunks::<16>();
    let (d_chunks, _) = dqcoeff.as_chunks::<16>();
    for (c_chunk, d_chunk) in c_chunks.iter().zip(d_chunks.iter()) {
        let c0 = load_s16x8(array_ref(c_chunk, 0));
        let c1 = load_s16x8(array_ref(c_chunk, 8));
        let d0 = load_s16x8(array_ref(d_chunk, 0));
        let d1 = load_s16x8(array_ref(d_chunk, 8));

        let diff0 = vreinterpretq_u16_s16(vabdq_s16(c0, d0));
        let diff1 = vreinterpretq_u16_s16(vabdq_s16(c1, d1));

        // By operating on unsigned integers we can store up to 4 squared diff in a
        // 32-bit element before having to widen to 64 bits.
        let mut err = vmull_u16(vget_low_u16(diff0), vget_low_u16(diff0));
        err = vmlal_u16(err, vget_high_u16(diff0), vget_high_u16(diff0));
        err = vmlal_u16(err, vget_low_u16(diff1), vget_low_u16(diff1));
        err = vmlal_u16(err, vget_high_u16(diff1), vget_high_u16(diff1));
        err_u64 = vpadalq_u32(err_u64, err);
    }

    vaddvq_u64(err_u64) as i64
}

// SAFETY: caller guarantees `block_size >= 16` and `block_size % 16 == 0`, and
// `coeff` and `dqcoeff` each point to `block_size` readable `i16` elements.
pub unsafe extern "C-unwind" fn av1_block_error_lp_neon(
    coeff: *const i16,
    dqcoeff: *const i16,
    block_size: isize,
) -> i64 {
    debug_assert!(block_size >= 16);
    debug_assert!(block_size % 16 == 0);
    let len = block_size as usize;
    let coeff_slice = core::slice::from_raw_parts(coeff, len);
    let dqcoeff_slice = core::slice::from_raw_parts(dqcoeff, len);
    block_error_lp_neon_impl(coeff_slice, dqcoeff_slice)
}
