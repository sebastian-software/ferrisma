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

// Translated by hand from upstream/aom/av1/encoder/arm/av1_highbd_quantize_neon.c
// (ADR 0056). Intrinsic sequences, helper structure, and names follow the
// original; only the AOM_ARCH_AARCH64 branches are retained.
use crate::simd::av1__encoder__arm__quantize_neon::{get_max_eob, get_max_lane_eob};
use crate::simd::av1__encoder__arm__txfm_neon::{
    array_mut, array_ref, load_s16x4, load_s32x4, store_s32x4,
};
use crate::types::tran_low_t;
use core::arch::aarch64::*;
use core::mem::MaybeUninit;

#[inline]
#[target_feature(enable = "neon")]
fn quantize_4(
    coeff: &[tran_low_t; 4],
    qcoeff: &mut [MaybeUninit<tran_low_t>; 4],
    dqcoeff: &mut [MaybeUninit<tran_low_t>; 4],
    v_quant_s32: int32x4_t,
    v_dequant_s32: int32x4_t,
    v_round_s32: int32x4_t,
    log_scale: i32,
) -> uint16x4_t {
    let v_coeff = load_s32x4(coeff);
    let v_coeff_sign = vreinterpretq_s32_u32(vcltq_s32(v_coeff, vdupq_n_s32(0)));
    let v_log_scale = vdupq_n_s32(log_scale);
    let v_abs_coeff = vabsq_s32(v_coeff);
    // ((abs_coeff << (1 + log_scale)) >= dequant_ptr[rc01])
    let v_abs_coeff_scaled = vshlq_s32(v_abs_coeff, vdupq_n_s32(1 + log_scale));
    let v_mask = vcgeq_s32(v_abs_coeff_scaled, v_dequant_s32);
    // const int64_t tmp = vmask ? (int64_t)abs_coeff + log_scaled_round : 0
    let v_tmp = vandq_s32(vaddq_s32(v_abs_coeff, v_round_s32), vreinterpretq_s32_u32(v_mask));
    //  const int abs_qcoeff = (int)((tmp * quant) >> (16 - log_scale));
    let v_abs_qcoeff = vqdmulhq_s32(vshlq_s32(v_tmp, v_log_scale), v_quant_s32);
    //  qcoeff_ptr[rc] = (tran_low_t)((abs_qcoeff ^ coeff_sign) - coeff_sign);
    let v_qcoeff = vsubq_s32(veorq_s32(v_abs_qcoeff, v_coeff_sign), v_coeff_sign);
    // vshlq_s32 will shift right if shift value is negative.
    let v_abs_dqcoeff = vshlq_s32(vmulq_s32(v_abs_qcoeff, v_dequant_s32), vnegq_s32(v_log_scale));
    //  dqcoeff_ptr[rc] = (tran_low_t)((abs_dqcoeff ^ coeff_sign) - coeff_sign);
    let v_dqcoeff = vsubq_s32(veorq_s32(v_abs_dqcoeff, v_coeff_sign), v_coeff_sign);

    store_s32x4(qcoeff, v_qcoeff);
    store_s32x4(dqcoeff, v_dqcoeff);

    // Used to find eob.
    let nz_qcoeff_mask = vcgtq_s32(v_abs_qcoeff, vdupq_n_s32(0));
    vmovn_u32(nz_qcoeff_mask)
}

#[inline]
#[allow(clippy::too_many_arguments)]
#[target_feature(enable = "neon")]
fn highbd_quantize_fp_neon_impl(
    coeff: &[tran_low_t],
    round: &[i16; 4],
    quant: &[i16; 4],
    qcoeff: &mut [MaybeUninit<tran_low_t>],
    dqcoeff: &mut [MaybeUninit<tran_low_t>],
    dequant: &[i16; 4],
    iscan: &[i16],
    log_scale: i32,
) -> u16 {
    let v_quant = load_s16x4(quant);
    let v_dequant = load_s16x4(dequant);
    let v_zero = vdup_n_s16(0);
    let v_round_select = vcgt_s16(vdup_n_s16(log_scale as i16), v_zero);
    let v_round_no_scale = load_s16x4(round);
    let v_round_log_scale = vqrdmulh_n_s16(v_round_no_scale, (1i32 << (15 - log_scale)) as i16);
    let v_round = vbsl_s16(v_round_select, v_round_log_scale, v_round_no_scale);
    let mut v_round_s32 = vaddl_s16(v_round, v_zero);
    let mut v_quant_s32 = vshlq_n_s32::<15>(vaddl_s16(v_quant, v_zero));
    let mut v_dequant_s32 = vaddl_s16(v_dequant, v_zero);
    let mut v_eobmax = vdupq_n_s16(-1);

    let (coeff_chunks, _) = coeff.as_chunks::<8>();
    let (qcoeff_chunks, _) = qcoeff.as_chunks_mut::<8>();
    let (dqcoeff_chunks, _) = dqcoeff.as_chunks_mut::<8>();
    let (iscan_chunks, _) = iscan.as_chunks::<8>();

    // DC and first 3 AC
    let mut v_mask_lo = quantize_4(
        array_ref(&coeff_chunks[0], 0),
        array_mut(&mut qcoeff_chunks[0], 0),
        array_mut(&mut dqcoeff_chunks[0], 0),
        v_quant_s32,
        v_dequant_s32,
        v_round_s32,
        log_scale,
    );

    // overwrite the DC constants with AC constants
    v_round_s32 = vdupq_lane_s32::<1>(vget_low_s32(v_round_s32));
    v_quant_s32 = vdupq_lane_s32::<1>(vget_low_s32(v_quant_s32));
    v_dequant_s32 = vdupq_lane_s32::<1>(vget_low_s32(v_dequant_s32));

    // 4 more AC
    let mut v_mask_hi = quantize_4(
        array_ref(&coeff_chunks[0], 4),
        array_mut(&mut qcoeff_chunks[0], 4),
        array_mut(&mut dqcoeff_chunks[0], 4),
        v_quant_s32,
        v_dequant_s32,
        v_round_s32,
        log_scale,
    );

    // Find the max lane eob for the first 8 coeffs.
    v_eobmax = get_max_lane_eob(&iscan_chunks[0], v_eobmax, vcombine_u16(v_mask_lo, v_mask_hi));

    for (((c8, q8), dq8), is8) in coeff_chunks[1..]
        .iter()
        .zip(qcoeff_chunks[1..].iter_mut())
        .zip(dqcoeff_chunks[1..].iter_mut())
        .zip(iscan_chunks[1..].iter())
    {
        v_mask_lo = quantize_4(
            array_ref(c8, 0),
            array_mut(q8, 0),
            array_mut(dq8, 0),
            v_quant_s32,
            v_dequant_s32,
            v_round_s32,
            log_scale,
        );
        v_mask_hi = quantize_4(
            array_ref(c8, 4),
            array_mut(q8, 4),
            array_mut(dq8, 4),
            v_quant_s32,
            v_dequant_s32,
            v_round_s32,
            log_scale,
        );
        // Find the max lane eob for 8 coeffs.
        v_eobmax = get_max_lane_eob(is8, v_eobmax, vcombine_u16(v_mask_lo, v_mask_hi));
    }

    get_max_eob(v_eobmax)
}

// SAFETY: caller guarantees `count >= 16` and `count % 8 == 0`, `coeff_ptr` and
// `iscan` point to `count` readable elements, `round_ptr`, `quant_ptr`, and
// `dequant_ptr` each point to at least 4 readable `i16` elements, `qcoeff_ptr`
// and `dqcoeff_ptr` each point to `count` writable (possibly uninitialized)
// `tran_low_t` elements not overlapping each other or any input buffer, and
// `eob_ptr` is valid for writes.
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C-unwind" fn av1_highbd_quantize_fp_neon(
    coeff_ptr: *const tran_low_t,
    count: isize,
    _zbin_ptr: *const i16,
    round_ptr: *const i16,
    quant_ptr: *const i16,
    _quant_shift_ptr: *const i16,
    qcoeff_ptr: *mut tran_low_t,
    dqcoeff_ptr: *mut tran_low_t,
    dequant_ptr: *const i16,
    eob_ptr: *mut u16,
    _scan: *const i16,
    iscan: *const i16,
    log_scale: i32,
) {
    debug_assert!(count >= 16 && count % 8 == 0);
    let n = count as usize;
    let coeff = core::slice::from_raw_parts(coeff_ptr, n);
    let round = &*round_ptr.cast::<[i16; 4]>();
    let quant = &*quant_ptr.cast::<[i16; 4]>();
    let dequant = &*dequant_ptr.cast::<[i16; 4]>();
    let iscan_slice = core::slice::from_raw_parts(iscan, n);
    let qcoeff = core::slice::from_raw_parts_mut(qcoeff_ptr.cast::<MaybeUninit<tran_low_t>>(), n);
    let dqcoeff = core::slice::from_raw_parts_mut(dqcoeff_ptr.cast::<MaybeUninit<tran_low_t>>(), n);
    *eob_ptr = highbd_quantize_fp_neon_impl(
        coeff,
        round,
        quant,
        qcoeff,
        dqcoeff,
        dequant,
        iscan_slice,
        log_scale,
    );
}
