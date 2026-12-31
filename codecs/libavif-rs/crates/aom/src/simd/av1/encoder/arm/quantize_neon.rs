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

// Translated by hand from upstream/aom/av1/encoder/arm/quantize_neon.c
// (ADR 0056). Intrinsic sequences, helper structure, and names follow the
// original; only the AOM_ARCH_AARCH64 branches are retained. C locals that the
// original leaves uninitialized start zeroed here.
#![allow(clippy::too_many_arguments)]

use crate::simd::av1__encoder__arm__txfm_neon::{
    array_mut, array_ref, load_s16x8, load_tran_low_s16q, load_u8x8,
    store_s16q_to_tran_low_uninit, store_s16x8,
};
use crate::types::{qm_val_t, tran_low_t};
use core::arch::aarch64::*;
use core::mem::MaybeUninit;

// aom_dsp/aom_dsp_common.h
const AOM_QM_BITS: i32 = 5;

// aom_ports/mem.h
macro_rules! ROUND_POWER_OF_TWO {
    ($value:expr, $n:expr) => {
        (($value) + ((1 << ($n)) >> 1)) >> ($n)
    };
}

#[inline]
#[target_feature(enable = "neon")]
pub(crate) fn get_max_eob(v_eobmax: int16x8_t) -> u16 {
    let max_val: i16 = vmaxvq_s16(v_eobmax);
    (max_val as u16).wrapping_add(1)
}

#[inline]
#[target_feature(enable = "neon")]
pub(crate) fn get_max_lane_eob(
    iscan: &[i16; 8],
    v_eobmax: int16x8_t,
    v_mask: uint16x8_t,
) -> int16x8_t {
    let v_iscan: int16x8_t = load_s16x8(iscan);
    let v_nz_iscan: int16x8_t = vbslq_s16(v_mask, v_iscan, vdupq_n_s16(-1));
    vmaxq_s16(v_eobmax, v_nz_iscan)
}

#[inline]
#[target_feature(enable = "neon")]
fn quantize_fp_8(
    coeff: &[tran_low_t; 8],
    qcoeff: &mut [MaybeUninit<tran_low_t>; 8],
    dqcoeff: &mut [MaybeUninit<tran_low_t>; 8],
    v_quant: int16x8_t,
    v_dequant: int16x8_t,
    v_round: int16x8_t,
    v_zero: int16x8_t,
) -> uint16x8_t {
    let v_coeff: int16x8_t = load_tran_low_s16q(coeff);
    let v_coeff_sign: int16x8_t = vshrq_n_s16::<15>(v_coeff);
    let v_abs: int16x8_t = vabsq_s16(v_coeff);
    let v_tmp: int16x8_t = vqaddq_s16(v_abs, v_round);
    let v_tmp2: int16x8_t = vshrq_n_s16::<1>(vqdmulhq_s16(v_tmp, v_quant));
    let v_nz_mask: uint16x8_t = vcgtq_s16(v_tmp2, v_zero);
    let v_qcoeff_a: int16x8_t = veorq_s16(v_tmp2, v_coeff_sign);
    let v_qcoeff: int16x8_t = vsubq_s16(v_qcoeff_a, v_coeff_sign);
    let v_dqcoeff: int16x8_t = vmulq_s16(v_qcoeff, v_dequant);
    store_s16q_to_tran_low_uninit(qcoeff, v_qcoeff);
    store_s16q_to_tran_low_uninit(dqcoeff, v_dqcoeff);
    v_nz_mask
}

#[inline]
#[target_feature(enable = "neon")]
fn quantize_fp_neon_impl(
    coeff: &[tran_low_t],
    round: &[i16; 8],
    quant: &[i16; 8],
    qcoeff: &mut [MaybeUninit<tran_low_t>],
    dqcoeff: &mut [MaybeUninit<tran_low_t>],
    dequant: &[i16; 8],
    iscan: &[i16],
) -> u16 {
    let v_zero: int16x8_t = vdupq_n_s16(0);
    let mut v_quant: int16x8_t = load_s16x8(quant);
    let mut v_dequant: int16x8_t = load_s16x8(dequant);
    let mut v_round: int16x8_t = load_s16x8(round);
    let mut v_eobmax_76543210: int16x8_t = vdupq_n_s16(-1);

    let (coeff_chunks, _) = coeff.as_chunks::<8>();
    let (qcoeff_chunks, _) = qcoeff.as_chunks_mut::<8>();
    let (dqcoeff_chunks, _) = dqcoeff.as_chunks_mut::<8>();
    let (iscan_chunks, _) = iscan.as_chunks::<8>();

    // process dc and the first seven ac coeffs
    let mut v_nz_mask = quantize_fp_8(
        &coeff_chunks[0],
        &mut qcoeff_chunks[0],
        &mut dqcoeff_chunks[0],
        v_quant,
        v_dequant,
        v_round,
        v_zero,
    );
    v_eobmax_76543210 = get_max_lane_eob(&iscan_chunks[0], v_eobmax_76543210, v_nz_mask);
    // overwrite the dc constants with ac constants
    v_quant = vdupq_lane_s16::<1>(vget_low_s16(v_quant));
    v_dequant = vdupq_lane_s16::<1>(vget_low_s16(v_dequant));
    v_round = vdupq_lane_s16::<1>(vget_low_s16(v_round));

    // now process the rest of the ac coeffs
    for (((c8, q8), dq8), is8) in coeff_chunks[1..]
        .iter()
        .zip(qcoeff_chunks[1..].iter_mut())
        .zip(dqcoeff_chunks[1..].iter_mut())
        .zip(iscan_chunks[1..].iter())
    {
        v_nz_mask = quantize_fp_8(c8, q8, dq8, v_quant, v_dequant, v_round, v_zero);
        v_eobmax_76543210 = get_max_lane_eob(is8, v_eobmax_76543210, v_nz_mask);
    }
    get_max_eob(v_eobmax_76543210)
}

// SAFETY: caller guarantees `count >= 16` and `count % 8 == 0`, `coeff_ptr` and
// `iscan` point to `count` readable elements, `round_ptr`, `quant_ptr`, and
// `dequant_ptr` each point to at least 8 readable `i16` elements, `qcoeff_ptr`
// and `dqcoeff_ptr` each point to `count` writable (possibly uninitialized)
// non-aliasing `tran_low_t` elements, and `eob_ptr` is valid for writes.
pub unsafe extern "C-unwind" fn av1_quantize_fp_neon(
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
) {
    debug_assert!(count >= 16 && count % 8 == 0);
    let n = count as usize;
    let coeff = core::slice::from_raw_parts(coeff_ptr, n);
    let round = &*round_ptr.cast::<[i16; 8]>();
    let quant = &*quant_ptr.cast::<[i16; 8]>();
    let dequant = &*dequant_ptr.cast::<[i16; 8]>();
    let iscan_slice = core::slice::from_raw_parts(iscan, n);
    let qcoeff = core::slice::from_raw_parts_mut(qcoeff_ptr.cast::<MaybeUninit<tran_low_t>>(), n);
    let dqcoeff = core::slice::from_raw_parts_mut(dqcoeff_ptr.cast::<MaybeUninit<tran_low_t>>(), n);
    *eob_ptr = quantize_fp_neon_impl(coeff, round, quant, qcoeff, dqcoeff, dequant, iscan_slice);
}

#[inline]
#[target_feature(enable = "neon")]
fn quantize_lp_8(
    coeff: &[i16; 8],
    qcoeff: &mut [MaybeUninit<i16>; 8],
    dqcoeff: &mut [MaybeUninit<i16>; 8],
    v_quant: int16x8_t,
    v_dequant: int16x8_t,
    v_round: int16x8_t,
    v_zero: int16x8_t,
) -> uint16x8_t {
    let v_coeff: int16x8_t = load_s16x8(coeff);
    let v_coeff_sign: int16x8_t = vshrq_n_s16::<15>(v_coeff);
    let v_abs: int16x8_t = vabsq_s16(v_coeff);
    let v_tmp: int16x8_t = vqaddq_s16(v_abs, v_round);
    let v_tmp2: int16x8_t = vshrq_n_s16::<1>(vqdmulhq_s16(v_tmp, v_quant));
    let v_nz_mask: uint16x8_t = vcgtq_s16(v_tmp2, v_zero);
    let v_qcoeff_a: int16x8_t = veorq_s16(v_tmp2, v_coeff_sign);
    let v_qcoeff: int16x8_t = vsubq_s16(v_qcoeff_a, v_coeff_sign);
    let v_dqcoeff: int16x8_t = vmulq_s16(v_qcoeff, v_dequant);
    store_s16x8(qcoeff, v_qcoeff);
    store_s16x8(dqcoeff, v_dqcoeff);
    v_nz_mask
}

#[inline]
#[target_feature(enable = "neon")]
fn quantize_lp_neon_impl(
    coeff: &[i16],
    round: &[i16; 8],
    quant: &[i16; 8],
    qcoeff: &mut [MaybeUninit<i16>],
    dqcoeff: &mut [MaybeUninit<i16>],
    dequant: &[i16; 8],
    iscan: &[i16],
) -> u16 {
    let v_zero: int16x8_t = vdupq_n_s16(0);
    let mut v_quant: int16x8_t = load_s16x8(quant);
    let mut v_dequant: int16x8_t = load_s16x8(dequant);
    let mut v_round: int16x8_t = load_s16x8(round);
    let mut v_eobmax_76543210: int16x8_t = vdupq_n_s16(-1);

    let (coeff_chunks, _) = coeff.as_chunks::<8>();
    let (qcoeff_chunks, _) = qcoeff.as_chunks_mut::<8>();
    let (dqcoeff_chunks, _) = dqcoeff.as_chunks_mut::<8>();
    let (iscan_chunks, _) = iscan.as_chunks::<8>();

    // process dc and the first seven ac coeffs
    let mut v_nz_mask = quantize_lp_8(
        &coeff_chunks[0],
        &mut qcoeff_chunks[0],
        &mut dqcoeff_chunks[0],
        v_quant,
        v_dequant,
        v_round,
        v_zero,
    );
    v_eobmax_76543210 = get_max_lane_eob(&iscan_chunks[0], v_eobmax_76543210, v_nz_mask);
    // overwrite the dc constants with ac constants
    v_quant = vdupq_lane_s16::<1>(vget_low_s16(v_quant));
    v_dequant = vdupq_lane_s16::<1>(vget_low_s16(v_dequant));
    v_round = vdupq_lane_s16::<1>(vget_low_s16(v_round));

    // now process the rest of the ac coeffs
    for (((c8, q8), dq8), is8) in coeff_chunks[1..]
        .iter()
        .zip(qcoeff_chunks[1..].iter_mut())
        .zip(dqcoeff_chunks[1..].iter_mut())
        .zip(iscan_chunks[1..].iter())
    {
        v_nz_mask = quantize_lp_8(c8, q8, dq8, v_quant, v_dequant, v_round, v_zero);
        v_eobmax_76543210 = get_max_lane_eob(is8, v_eobmax_76543210, v_nz_mask);
    }
    get_max_eob(v_eobmax_76543210)
}

// SAFETY: caller guarantees `n_coeffs >= 16` and `n_coeffs % 8 == 0`,
// `coeff_ptr` and `iscan` point to `n_coeffs` readable `i16` elements,
// `round_ptr`, `quant_ptr`, and `dequant_ptr` each point to at least 8 readable
// `i16` elements, `qcoeff_ptr` and `dqcoeff_ptr` each point to `n_coeffs`
// writable (possibly uninitialized) non-aliasing `i16` elements, and `eob_ptr`
// is valid for writes.
pub unsafe extern "C-unwind" fn av1_quantize_lp_neon(
    coeff_ptr: *const i16,
    n_coeffs: isize,
    round_ptr: *const i16,
    quant_ptr: *const i16,
    qcoeff_ptr: *mut i16,
    dqcoeff_ptr: *mut i16,
    dequant_ptr: *const i16,
    eob_ptr: *mut u16,
    _scan: *const i16,
    iscan: *const i16,
) {
    debug_assert!(n_coeffs >= 16 && n_coeffs % 8 == 0);
    let n = n_coeffs as usize;
    let coeff = core::slice::from_raw_parts(coeff_ptr, n);
    let round = &*round_ptr.cast::<[i16; 8]>();
    let quant = &*quant_ptr.cast::<[i16; 8]>();
    let dequant = &*dequant_ptr.cast::<[i16; 8]>();
    let iscan_slice = core::slice::from_raw_parts(iscan, n);
    let qcoeff = core::slice::from_raw_parts_mut(qcoeff_ptr.cast::<MaybeUninit<i16>>(), n);
    let dqcoeff = core::slice::from_raw_parts_mut(dqcoeff_ptr.cast::<MaybeUninit<i16>>(), n);
    *eob_ptr = quantize_lp_neon_impl(coeff, round, quant, qcoeff, dqcoeff, dequant, iscan_slice);
}

#[inline]
#[target_feature(enable = "neon")]
fn quantize_fp_logscale_8(
    coeff: &[tran_low_t; 8],
    qcoeff: &mut [MaybeUninit<tran_low_t>; 8],
    dqcoeff: &mut [MaybeUninit<tran_low_t>; 8],
    v_quant: int16x8_t,
    v_dequant: int16x8_t,
    v_round: int16x8_t,
    v_zero: int16x8_t,
    log_scale: i32,
) -> uint16x8_t {
    let v_log_scale_minus_1: int16x8_t = vdupq_n_s16((log_scale - 1) as i16);
    let v_neg_log_scale_plus_1: int16x8_t = vdupq_n_s16((-(1 + log_scale)) as i16);
    let v_coeff: int16x8_t = load_tran_low_s16q(coeff);
    let v_coeff_sign: int16x8_t = vshrq_n_s16::<15>(v_coeff);
    let v_abs_coeff: int16x8_t = vabsq_s16(v_coeff);
    let v_mask: uint16x8_t = vcgeq_s16(v_abs_coeff, vshlq_s16(v_dequant, v_neg_log_scale_plus_1));
    // const int64_t tmp = vmask ? (int64_t)abs_coeff + log_scaled_round : 0
    let v_tmp: int16x8_t =
        vandq_s16(vqaddq_s16(v_abs_coeff, v_round), vreinterpretq_s16_u16(v_mask));
    let v_tmp2: int16x8_t = vqdmulhq_s16(vshlq_s16(v_tmp, v_log_scale_minus_1), v_quant);
    let v_nz_mask: uint16x8_t = vcgtq_s16(v_tmp2, v_zero);
    let v_qcoeff: int16x8_t = vsubq_s16(veorq_s16(v_tmp2, v_coeff_sign), v_coeff_sign);
    // Multiplying by dequant here will use all 16 bits. Cast to unsigned before
    // shifting right. (vshlq_s16 will shift right if shift value is negative)
    let v_abs_dqcoeff: uint16x8_t = vshlq_u16(
        vreinterpretq_u16_s16(vmulq_s16(v_tmp2, v_dequant)),
        vdupq_n_s16((-log_scale) as i16),
    );
    let v_dqcoeff: int16x8_t =
        vsubq_s16(veorq_s16(vreinterpretq_s16_u16(v_abs_dqcoeff), v_coeff_sign), v_coeff_sign);
    store_s16q_to_tran_low_uninit(qcoeff, v_qcoeff);
    store_s16q_to_tran_low_uninit(dqcoeff, v_dqcoeff);
    v_nz_mask
}

#[inline]
#[target_feature(enable = "neon")]
fn quantize_fp_logscale2_8(
    coeff: &[tran_low_t; 8],
    qcoeff: &mut [MaybeUninit<tran_low_t>; 8],
    dqcoeff: &mut [MaybeUninit<tran_low_t>; 8],
    v_quant: int16x8_t,
    v_dequant: int16x8_t,
    v_round: int16x8_t,
    v_zero: int16x8_t,
) -> uint16x8_t {
    let v_coeff: int16x8_t = load_tran_low_s16q(coeff);
    let v_coeff_sign: int16x8_t = vshrq_n_s16::<15>(v_coeff);
    let v_abs_coeff: int16x8_t = vabsq_s16(v_coeff);
    let v_mask: uint16x8_t = vcgeq_u16(
        vshlq_n_u16::<1>(vreinterpretq_u16_s16(v_abs_coeff)),
        vshrq_n_u16::<2>(vreinterpretq_u16_s16(v_dequant)),
    );
    // abs_coeff = vmask ? (int64_t)abs_coeff + log_scaled_round : 0
    let v_tmp: int16x8_t =
        vandq_s16(vqaddq_s16(v_abs_coeff, v_round), vreinterpretq_s16_u16(v_mask));
    // tmp32 = (int)((abs_coeff * quant_ptr[rc != 0]) >> (16 - log_scale));
    let v_tmp2: int16x8_t = vorrq_s16(
        vshlq_n_s16::<1>(vqdmulhq_s16(v_tmp, v_quant)),
        vreinterpretq_s16_u16(vshrq_n_u16::<14>(vreinterpretq_u16_s16(vmulq_s16(v_tmp, v_quant)))),
    );
    let v_nz_mask: uint16x8_t = vcgtq_s16(v_tmp2, v_zero);
    let v_qcoeff: int16x8_t = vsubq_s16(veorq_s16(v_tmp2, v_coeff_sign), v_coeff_sign);
    // const tran_low_t abs_dqcoeff = (tmp32 * dequant_ptr[rc != 0]) >> log_scale;
    let v_abs_dqcoeff: int16x8_t = vorrq_s16(
        vshlq_n_s16::<13>(vqdmulhq_s16(v_tmp2, v_dequant)),
        vreinterpretq_s16_u16(vshrq_n_u16::<2>(vreinterpretq_u16_s16(vmulq_s16(
            v_tmp2, v_dequant,
        )))),
    );
    let v_dqcoeff: int16x8_t = vsubq_s16(veorq_s16(v_abs_dqcoeff, v_coeff_sign), v_coeff_sign);
    store_s16q_to_tran_low_uninit(qcoeff, v_qcoeff);
    store_s16q_to_tran_low_uninit(dqcoeff, v_dqcoeff);
    v_nz_mask
}

#[inline]
#[target_feature(enable = "neon")]
fn quantize_fp_no_qmatrix_neon(
    coeff: &[tran_low_t],
    round: &[i16; 8],
    quant: &[i16; 8],
    qcoeff: &mut [MaybeUninit<tran_low_t>],
    dqcoeff: &mut [MaybeUninit<tran_low_t>],
    dequant: &[i16; 8],
    iscan: &[i16],
    log_scale: i32,
) -> u16 {
    let n_coeffs = coeff.len();
    let v_zero: int16x8_t = vdupq_n_s16(0);
    let mut v_quant: int16x8_t = load_s16x8(quant);
    let mut v_dequant: int16x8_t = load_s16x8(dequant);
    let v_round_no_scale: int16x8_t = load_s16x8(round);
    let mut v_round: int16x8_t =
        vqrdmulhq_n_s16(v_round_no_scale, (1i32 << (15 - log_scale)) as i16);
    let mut v_eobmax_76543210: int16x8_t = vdupq_n_s16(-1);
    let mut non_zero_count: usize = n_coeffs;

    debug_assert!(n_coeffs > 16);
    // Pre-scan pass
    let v_dequant_scaled: int16x8_t = vshlq_s16(v_dequant, vdupq_n_s16((-(1 + log_scale)) as i16));
    let v_zbin_s16: int16x8_t = vdupq_lane_s16::<1>(vget_low_s16(v_dequant_scaled));
    let (coeff_16, _) = coeff.as_chunks::<16>();
    for c16 in coeff_16.iter().rev() {
        let v_coeff_a: int16x8_t = load_tran_low_s16q(array_ref(c16, 8));
        let v_coeff_b: int16x8_t = load_tran_low_s16q(array_ref(c16, 0));
        let v_abs_coeff_a: int16x8_t = vabsq_s16(v_coeff_a);
        let v_abs_coeff_b: int16x8_t = vabsq_s16(v_coeff_b);
        let v_mask_a: uint16x8_t = vcgeq_s16(v_abs_coeff_a, v_zbin_s16);
        let v_mask_b: uint16x8_t = vcgeq_s16(v_abs_coeff_b, v_zbin_s16);
        // If the coefficient is in the base ZBIN range, then discard.
        if vaddlvq_u16(v_mask_a).wrapping_add(vaddlvq_u16(v_mask_b)) == 0 {
            non_zero_count -= 16;
        } else {
            break;
        }
    }

    qcoeff[non_zero_count..n_coeffs].fill(MaybeUninit::new(0));
    dqcoeff[non_zero_count..n_coeffs].fill(MaybeUninit::new(0));

    let (coeff_chunks, _) = coeff.as_chunks::<8>();
    let (qcoeff_chunks, _) = qcoeff.as_chunks_mut::<8>();
    let (dqcoeff_chunks, _) = dqcoeff.as_chunks_mut::<8>();
    let (iscan_chunks, _) = iscan.as_chunks::<8>();

    // process dc and the first seven ac coeffs
    let mut v_nz_mask: uint16x8_t = if log_scale == 2 {
        quantize_fp_logscale2_8(
            &coeff_chunks[0],
            &mut qcoeff_chunks[0],
            &mut dqcoeff_chunks[0],
            v_quant,
            v_dequant,
            v_round,
            v_zero,
        )
    } else {
        quantize_fp_logscale_8(
            &coeff_chunks[0],
            &mut qcoeff_chunks[0],
            &mut dqcoeff_chunks[0],
            v_quant,
            v_dequant,
            v_round,
            v_zero,
            log_scale,
        )
    };
    v_eobmax_76543210 = get_max_lane_eob(&iscan_chunks[0], v_eobmax_76543210, v_nz_mask);
    // overwrite the dc constants with ac constants
    v_quant = vdupq_lane_s16::<1>(vget_low_s16(v_quant));
    v_dequant = vdupq_lane_s16::<1>(vget_low_s16(v_dequant));
    v_round = vdupq_lane_s16::<1>(vget_low_s16(v_round));

    let nz_chunks = non_zero_count / 8;
    if nz_chunks > 1 {
        for (((c8, q8), dq8), is8) in coeff_chunks[1..nz_chunks]
            .iter()
            .zip(qcoeff_chunks[1..nz_chunks].iter_mut())
            .zip(dqcoeff_chunks[1..nz_chunks].iter_mut())
            .zip(iscan_chunks[1..nz_chunks].iter())
        {
            v_nz_mask = if log_scale == 2 {
                quantize_fp_logscale2_8(c8, q8, dq8, v_quant, v_dequant, v_round, v_zero)
            } else {
                quantize_fp_logscale_8(c8, q8, dq8, v_quant, v_dequant, v_round, v_zero, log_scale)
            };
            v_eobmax_76543210 = get_max_lane_eob(is8, v_eobmax_76543210, v_nz_mask);
        }
    }
    get_max_eob(v_eobmax_76543210)
}

// SAFETY: caller guarantees `n_coeffs > 16` and `n_coeffs % 16 == 0`,
// `coeff_ptr` and `iscan` point to `n_coeffs` readable elements, `round_ptr`,
// `quant_ptr`, and `dequant_ptr` each point to at least 8 readable `i16`
// elements, `qcoeff_ptr` and `dqcoeff_ptr` each point to `n_coeffs` writable
// (possibly uninitialized) non-aliasing `tran_low_t` elements, and `eob_ptr`
// is valid for writes.
pub unsafe extern "C-unwind" fn av1_quantize_fp_32x32_neon(
    coeff_ptr: *const tran_low_t,
    n_coeffs: isize,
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
) {
    let n = n_coeffs as usize;
    let coeff = core::slice::from_raw_parts(coeff_ptr, n);
    let round = &*round_ptr.cast::<[i16; 8]>();
    let quant = &*quant_ptr.cast::<[i16; 8]>();
    let dequant = &*dequant_ptr.cast::<[i16; 8]>();
    let iscan_slice = core::slice::from_raw_parts(iscan, n);
    let qcoeff = core::slice::from_raw_parts_mut(qcoeff_ptr.cast::<MaybeUninit<tran_low_t>>(), n);
    let dqcoeff = core::slice::from_raw_parts_mut(dqcoeff_ptr.cast::<MaybeUninit<tran_low_t>>(), n);
    *eob_ptr = quantize_fp_no_qmatrix_neon(
        coeff,
        round,
        quant,
        qcoeff,
        dqcoeff,
        dequant,
        iscan_slice,
        1,
    );
}

// SAFETY: caller guarantees `n_coeffs > 16` and `n_coeffs % 16 == 0`,
// `coeff_ptr` and `iscan` point to `n_coeffs` readable elements, `round_ptr`,
// `quant_ptr`, and `dequant_ptr` each point to at least 8 readable `i16`
// elements, `qcoeff_ptr` and `dqcoeff_ptr` each point to `n_coeffs` writable
// (possibly uninitialized) non-aliasing `tran_low_t` elements, and `eob_ptr`
// is valid for writes.
pub unsafe extern "C-unwind" fn av1_quantize_fp_64x64_neon(
    coeff_ptr: *const tran_low_t,
    n_coeffs: isize,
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
) {
    let n = n_coeffs as usize;
    let coeff = core::slice::from_raw_parts(coeff_ptr, n);
    let round = &*round_ptr.cast::<[i16; 8]>();
    let quant = &*quant_ptr.cast::<[i16; 8]>();
    let dequant = &*dequant_ptr.cast::<[i16; 8]>();
    let iscan_slice = core::slice::from_raw_parts(iscan, n);
    let qcoeff = core::slice::from_raw_parts_mut(qcoeff_ptr.cast::<MaybeUninit<tran_low_t>>(), n);
    let dqcoeff = core::slice::from_raw_parts_mut(dqcoeff_ptr.cast::<MaybeUninit<tran_low_t>>(), n);
    *eob_ptr = quantize_fp_no_qmatrix_neon(
        coeff,
        round,
        quant,
        qcoeff,
        dqcoeff,
        dequant,
        iscan_slice,
        2,
    );
}

#[inline]
#[target_feature(enable = "neon")]
fn quantize_b_logscale0_8(
    coeff: int16x8_t,
    abs: int16x8_t,
    cond: uint16x8_t,
    round: int16x8_t,
    dequant: int16x8_t,
    quant: int16x8_t,
    quant_shift: int16x8_t,
    qcoeff_out: &mut [MaybeUninit<tran_low_t>; 8],
    dqcoeff_out: &mut [MaybeUninit<tran_low_t>; 8],
) -> uint16x8_t {
    let zero: int16x8_t = vdupq_n_s16(0);

    let coeff_sign: int16x8_t = vreinterpretq_s16_u16(vcltq_s16(coeff, zero));

    let mut tmp: int16x8_t = vqaddq_s16(abs, round);
    tmp = vsraq_n_s16::<1>(tmp, vqdmulhq_s16(tmp, quant));
    tmp = vqdmulhq_s16(tmp, quant_shift);

    let mut qcoeff: int16x8_t = vsubq_s16(veorq_s16(tmp, coeff_sign), coeff_sign);
    qcoeff = vbslq_s16(cond, qcoeff, zero);
    store_s16q_to_tran_low_uninit(qcoeff_out, qcoeff);

    let mut dqcoeff: int16x8_t = vmulq_s16(tmp, dequant);
    dqcoeff = vsubq_s16(veorq_s16(dqcoeff, coeff_sign), coeff_sign);
    dqcoeff = vbslq_s16(cond, dqcoeff, zero);
    store_s16q_to_tran_low_uninit(dqcoeff_out, dqcoeff);

    let tmp_mask: uint16x8_t = vcgtq_s16(tmp, zero);
    vandq_u16(tmp_mask, cond)
}

#[inline]
#[target_feature(enable = "neon")]
fn quantize_b_neon_impl(
    coeff: &[tran_low_t],
    zbin: &[i16],
    round: &[i16],
    quant: &[i16],
    quant_shift: &[i16],
    qcoeff: &mut [MaybeUninit<tran_low_t>],
    dqcoeff: &mut [MaybeUninit<tran_low_t>],
    dequant: &[i16],
    iscan: &[i16],
) -> u16 {
    let mut v_eobmax_76543210: int16x8_t = vdupq_n_s16(-1);

    let v_zbins: int16x8_t = vdupq_n_s16(zbin[1]);
    let v_round: int16x8_t = vdupq_n_s16(round[1]);
    let v_dequant: int16x8_t = vdupq_n_s16(dequant[1]);
    let v_quant: int16x8_t = vdupq_n_s16(quant[1]);
    // Shift by 1 in order to save one shift in the kernel function.
    let v_quant_shift: int16x8_t = vdupq_n_s16(quant_shift[1] >> 1);

    let v_zbins0: int16x8_t = vsetq_lane_s16::<0>(zbin[0], v_zbins);
    let mut v_coeff: int16x8_t = load_tran_low_s16q(array_ref(coeff, 0));
    let mut v_abs: int16x8_t = vabsq_s16(v_coeff);
    let mut v_cond: uint16x8_t = vcgeq_s16(v_abs, v_zbins0);

    let mut nz_check: u64 = vget_lane_u64::<0>(vreinterpret_u64_u8(vmovn_u16(v_cond)));
    if nz_check != 0 {
        let v_round0: int16x8_t = vsetq_lane_s16::<0>(round[0], v_round);
        let v_quant0: int16x8_t = vsetq_lane_s16::<0>(quant[0], v_quant);
        let v_dequant0: int16x8_t = vsetq_lane_s16::<0>(dequant[0], v_dequant);
        // Shift by 1 in order to save one shift in the kernel function.
        let v_quant_shift0: int16x8_t = vsetq_lane_s16::<0>(quant_shift[0] >> 1, v_quant_shift);

        let v_nz_mask: uint16x8_t = quantize_b_logscale0_8(
            v_coeff,
            v_abs,
            v_cond,
            v_round0,
            v_dequant0,
            v_quant0,
            v_quant_shift0,
            array_mut(qcoeff, 0),
            array_mut(dqcoeff, 0),
        );

        let v_iscan: int16x8_t = load_s16x8(array_ref(iscan, 0));
        let v_eobmax: int16x8_t = vmaxq_s16(v_iscan, v_eobmax_76543210);
        v_eobmax_76543210 = vbslq_s16(v_nz_mask, v_eobmax, v_eobmax_76543210);
    } else {
        store_s16q_to_tran_low_uninit(array_mut(qcoeff, 0), vdupq_n_s16(0));
        store_s16q_to_tran_low_uninit(array_mut(dqcoeff, 0), vdupq_n_s16(0));
    }

    for i in (8..coeff.len()).step_by(8) {
        v_coeff = load_tran_low_s16q(array_ref(coeff, i));
        v_abs = vabsq_s16(v_coeff);
        v_cond = vcgeq_s16(v_abs, v_zbins);

        nz_check = vget_lane_u64::<0>(vreinterpret_u64_u8(vmovn_u16(v_cond)));
        if nz_check != 0 {
            let v_nz_mask: uint16x8_t = quantize_b_logscale0_8(
                v_coeff,
                v_abs,
                v_cond,
                v_round,
                v_dequant,
                v_quant,
                v_quant_shift,
                array_mut(qcoeff, i),
                array_mut(dqcoeff, i),
            );

            let v_iscan: int16x8_t = load_s16x8(array_ref(iscan, i));
            let v_eobmax: int16x8_t = vmaxq_s16(v_iscan, v_eobmax_76543210);
            v_eobmax_76543210 = vbslq_s16(v_nz_mask, v_eobmax, v_eobmax_76543210);
        } else {
            store_s16q_to_tran_low_uninit(array_mut(qcoeff, i), vdupq_n_s16(0));
            store_s16q_to_tran_low_uninit(array_mut(dqcoeff, i), vdupq_n_s16(0));
        }
    }
    get_max_eob(v_eobmax_76543210)
}

// SAFETY: caller guarantees `n_coeffs >= 8` and `n_coeffs % 8 == 0`,
// `coeff_ptr` and `iscan` point to `n_coeffs` readable elements, `zbin_ptr`,
// `round_ptr`, `quant_ptr`, `quant_shift_ptr`, and `dequant_ptr` each point to
// at least 2 readable `i16` elements, `qcoeff_ptr` and `dqcoeff_ptr` each point
// to `n_coeffs` writable (possibly uninitialized) non-aliasing `tran_low_t`
// elements, and `eob_ptr` is valid for writes.
pub unsafe extern "C-unwind" fn aom_quantize_b_neon(
    coeff_ptr: *const tran_low_t,
    n_coeffs: isize,
    zbin_ptr: *const i16,
    round_ptr: *const i16,
    quant_ptr: *const i16,
    quant_shift_ptr: *const i16,
    qcoeff_ptr: *mut tran_low_t,
    dqcoeff_ptr: *mut tran_low_t,
    dequant_ptr: *const i16,
    eob_ptr: *mut u16,
    _scan: *const i16,
    iscan: *const i16,
) {
    let n = n_coeffs as usize;
    let coeff = core::slice::from_raw_parts(coeff_ptr, n);
    let zbin = core::slice::from_raw_parts(zbin_ptr, 2);
    let round = core::slice::from_raw_parts(round_ptr, 2);
    let quant = core::slice::from_raw_parts(quant_ptr, 2);
    let quant_shift = core::slice::from_raw_parts(quant_shift_ptr, 2);
    let dequant = core::slice::from_raw_parts(dequant_ptr, 2);
    let iscan_slice = core::slice::from_raw_parts(iscan, n);
    let qcoeff = core::slice::from_raw_parts_mut(qcoeff_ptr.cast::<MaybeUninit<tran_low_t>>(), n);
    let dqcoeff = core::slice::from_raw_parts_mut(dqcoeff_ptr.cast::<MaybeUninit<tran_low_t>>(), n);
    *eob_ptr = quantize_b_neon_impl(
        coeff,
        zbin,
        round,
        quant,
        quant_shift,
        qcoeff,
        dqcoeff,
        dequant,
        iscan_slice,
    );
}

macro_rules! QM_MULL_SHIFT {
    ($x0:expr, $x1:expr) => {
        vreinterpretq_s16_u16(vorrq_u16(
            vreinterpretq_u16_s16(vshlq_n_s16::<{ 15 - AOM_QM_BITS }>(vqdmulhq_s16(
                $x0,
                vreinterpretq_s16_u16($x1),
            ))),
            vshrq_n_u16::<AOM_QM_BITS>(vmulq_u16(vreinterpretq_u16_s16($x0), $x1)),
        ))
    };
}

#[inline]
#[target_feature(enable = "neon")]
fn aom_quantize_b_helper_16x16_neon(
    coeff: &[tran_low_t],
    zbin: &[i16],
    round: &[i16],
    quant: &[i16],
    quant_shift: &[i16],
    qcoeff: &mut [MaybeUninit<tran_low_t>],
    dqcoeff: &mut [MaybeUninit<tran_low_t>],
    dequant: &[i16],
    iscan: &[i16],
    qm: Option<&[qm_val_t]>,
    iqm: Option<&[qm_val_t]>,
) -> u16 {
    let mut vwt: uint16x8_t = vdupq_n_u16(0);
    let zbins: [i32; 2] = [zbin[0] as i32, zbin[1] as i32];

    qcoeff.fill(MaybeUninit::new(0));
    dqcoeff.fill(MaybeUninit::new(0));

    let zero: int16x8_t = vdupq_n_s16(0);
    let mut v_eobmax_76543210: int16x8_t = vreinterpretq_s16_u16(vceqq_s16(zero, zero));

    let mut vzbins: int16x8_t = vdupq_n_s16(zbins[1] as i16);
    let mut vround: int16x8_t = vdupq_n_s16(round[1]);
    let mut vdequant: int16x8_t = vdupq_n_s16(dequant[1]);
    let mut vquant: int16x8_t = vdupq_n_s16(quant[1]);
    let mut vquant_shift: int16x8_t = vdupq_n_s16(quant_shift[1]);

    let mut v_coeff: int16x8_t = load_tran_low_s16q(array_ref(coeff, 0));
    let mut v_coeff_sign: int16x8_t = vshrq_n_s16::<15>(v_coeff);
    let mut v_abs: int16x8_t = vabsq_s16(v_coeff);
    vzbins = vsetq_lane_s16::<0>(zbins[0] as i16, vzbins);
    let mut vcond: uint16x8_t = if let Some(qm_slice) = qm {
        vwt = vmovl_u8(load_u8x8(array_ref(qm_slice, 0)));
        vcgeq_s16(QM_MULL_SHIFT!(v_abs, vwt), vzbins)
    } else {
        vcgeq_s16(v_abs, vzbins)
    };
    let mut nz_check: u64 = vget_lane_u64::<0>(vreinterpret_u64_u8(vmovn_u16(vcond)));
    if nz_check != 0 {
        vround = vsetq_lane_s16::<0>(round[0], vround);
        vquant = vsetq_lane_s16::<0>(quant[0], vquant);
        vdequant = vsetq_lane_s16::<0>(dequant[0], vdequant);
        vquant_shift = vsetq_lane_s16::<0>(quant_shift[0], vquant_shift);

        let vtmp: int16x8_t = vqaddq_s16(v_abs, vround);

        let mut vtmp2: int16x8_t = if qm.is_none() {
            vsraq_n_s16::<1>(vtmp, vqdmulhq_s16(vtmp, vquant))
        } else {
            let t = QM_MULL_SHIFT!(vtmp, vwt);
            vaddq_s16(t, vtmp)
        };

        vtmp2 = vshrq_n_s16::<1>(vqdmulhq_s16(vtmp2, vquant_shift));
        let mut vdest: int16x8_t = vsubq_s16(veorq_s16(vtmp2, v_coeff_sign), v_coeff_sign);
        let mut coeff_nz_mask: int16x8_t = vbslq_s16(vcond, vdest, zero);
        store_s16q_to_tran_low_uninit(array_mut(qcoeff, 0), coeff_nz_mask);

        if let Some(iqm_slice) = iqm {
            let viwt = vmovl_u8(load_u8x8(array_ref(iqm_slice, 0)));
            vdequant = QM_MULL_SHIFT!(vdequant, viwt);
        }
        let v_deq_abs: int16x8_t = vmulq_s16(vtmp2, vdequant);
        vdest = vsubq_s16(veorq_s16(v_deq_abs, v_coeff_sign), v_coeff_sign);
        coeff_nz_mask = vbslq_s16(vcond, vdest, zero);
        store_s16q_to_tran_low_uninit(array_mut(dqcoeff, 0), coeff_nz_mask);

        vround = vsetq_lane_s16::<0>(round[1], vround);
        vquant = vsetq_lane_s16::<0>(quant[1], vquant);
        vdequant = vsetq_lane_s16::<0>(dequant[1], vdequant);
        vquant_shift = vsetq_lane_s16::<0>(quant_shift[1], vquant_shift);

        let vtmp_mask: uint16x8_t = vcgtq_s16(vtmp2, zero);
        let v_nz_mask: uint16x8_t = vandq_u16(vtmp_mask, vcond);
        let v_iscan: int16x8_t = load_s16x8(array_ref(iscan, 0));
        vcond = vandq_u16(v_nz_mask, vcgtq_s16(v_iscan, v_eobmax_76543210));
        v_eobmax_76543210 = vbslq_s16(vcond, v_iscan, v_eobmax_76543210);
    }
    vzbins = vsetq_lane_s16::<0>(zbins[1] as i16, vzbins);

    for i in (8..coeff.len()).step_by(8) {
        v_coeff = load_tran_low_s16q(array_ref(coeff, i));
        v_coeff_sign = vshrq_n_s16::<15>(v_coeff);
        v_abs = vabsq_s16(v_coeff);

        vcond = if let Some(qm_slice) = qm {
            vwt = vmovl_u8(load_u8x8(array_ref(qm_slice, i)));
            vcgeq_s16(QM_MULL_SHIFT!(v_abs, vwt), vzbins)
        } else {
            vcgeq_s16(v_abs, vzbins)
        };
        nz_check = vget_lane_u64::<0>(vreinterpret_u64_u8(vmovn_u16(vcond)));
        if nz_check != 0 {
            let vtmp: int16x8_t = vqaddq_s16(v_abs, vround);

            let mut vtmp2: int16x8_t = if qm.is_none() {
                vsraq_n_s16::<1>(vtmp, vqdmulhq_s16(vtmp, vquant))
            } else {
                let t = QM_MULL_SHIFT!(vtmp, vwt);
                vaddq_s16(t, vtmp)
            };

            vtmp2 = vshrq_n_s16::<1>(vqdmulhq_s16(vtmp2, vquant_shift));
            let mut vdest: int16x8_t = vsubq_s16(veorq_s16(vtmp2, v_coeff_sign), v_coeff_sign);
            let mut coeff_nz_mask: int16x8_t = vbslq_s16(vcond, vdest, zero);
            store_s16q_to_tran_low_uninit(array_mut(qcoeff, i), coeff_nz_mask);

            if let Some(iqm_slice) = iqm {
                let viwt = vmovl_u8(load_u8x8(array_ref(iqm_slice, i)));
                vdequant = QM_MULL_SHIFT!(vdequant, viwt);
            }
            let v_deq_abs: int16x8_t = vmulq_s16(vtmp2, vdequant);
            vdest = vsubq_s16(veorq_s16(v_deq_abs, v_coeff_sign), v_coeff_sign);
            coeff_nz_mask = vbslq_s16(vcond, vdest, zero);
            store_s16q_to_tran_low_uninit(array_mut(dqcoeff, i), coeff_nz_mask);

            let vtmp_mask: uint16x8_t = vcgtq_s16(vtmp2, zero);
            let v_nz_mask: uint16x8_t = vandq_u16(vtmp_mask, vcond);
            let v_iscan: int16x8_t = load_s16x8(array_ref(iscan, i));
            vcond = vandq_u16(v_nz_mask, vcgtq_s16(v_iscan, v_eobmax_76543210));
            v_eobmax_76543210 = vbslq_s16(vcond, v_iscan, v_eobmax_76543210);
        }
    }
    get_max_eob(v_eobmax_76543210)
}

#[inline]
#[target_feature(enable = "neon")]
fn aom_quantize_b_helper_32x32_neon(
    coeff: &[tran_low_t],
    zbin: &[i16],
    round: &[i16],
    quant: &[i16],
    quant_shift: &[i16],
    qcoeff: &mut [MaybeUninit<tran_low_t>],
    dqcoeff: &mut [MaybeUninit<tran_low_t>],
    dequant: &[i16],
    iscan: &[i16],
    qm: Option<&[qm_val_t]>,
    iqm: Option<&[qm_val_t]>,
) -> u16 {
    let mut vwt: uint16x8_t = vdupq_n_u16(0);
    let log_scale: i32 = 1;
    let zbins: [i32; 2] = [
        ROUND_POWER_OF_TWO!(zbin[0] as i32, log_scale),
        ROUND_POWER_OF_TWO!(zbin[1] as i32, log_scale),
    ];

    qcoeff.fill(MaybeUninit::new(0));
    dqcoeff.fill(MaybeUninit::new(0));

    let zero: int16x8_t = vdupq_n_s16(0);
    let mut v_eobmax_76543210: int16x8_t = vreinterpretq_s16_u16(vceqq_s16(zero, zero));
    let v_log_scale: int16x8_t = v_eobmax_76543210;

    let mut vzbins: int16x8_t = vdupq_n_s16(zbins[1] as i16);
    let mut vround: int16x8_t =
        vdupq_n_s16(ROUND_POWER_OF_TWO!(round[1] as i32, log_scale) as i16);
    let mut vdequant: int16x8_t = vdupq_n_s16(dequant[1]);
    let mut vquant: int16x8_t = vdupq_n_s16(quant[1]);
    let mut vquant_shift: int16x8_t = vdupq_n_s16(quant_shift[1]);

    let mut v_coeff: int16x8_t = load_tran_low_s16q(array_ref(coeff, 0));
    let mut v_coeff_sign: int16x8_t = vshrq_n_s16::<15>(v_coeff);
    let mut v_abs: int16x8_t = vabsq_s16(v_coeff);
    vzbins = vsetq_lane_s16::<0>(zbins[0] as i16, vzbins);
    let mut vcond: uint16x8_t = if let Some(qm_slice) = qm {
        vwt = vmovl_u8(load_u8x8(array_ref(qm_slice, 0)));
        vcgeq_s16(QM_MULL_SHIFT!(v_abs, vwt), vzbins)
    } else {
        vcgeq_s16(v_abs, vzbins)
    };
    let mut nz_check: u64 = vget_lane_u64::<0>(vreinterpret_u64_u8(vmovn_u16(vcond)));
    if nz_check != 0 {
        vround = vsetq_lane_s16::<0>(ROUND_POWER_OF_TWO!(round[0] as i32, log_scale) as i16, vround);
        vquant = vsetq_lane_s16::<0>(quant[0], vquant);
        vdequant = vsetq_lane_s16::<0>(dequant[0], vdequant);
        vquant_shift = vsetq_lane_s16::<0>(quant_shift[0], vquant_shift);

        let vtmp: int16x8_t = vqaddq_s16(v_abs, vround);

        let mut vtmp2: int16x8_t = if qm.is_none() {
            vsraq_n_s16::<1>(vtmp, vqdmulhq_s16(vtmp, vquant))
        } else {
            let t = QM_MULL_SHIFT!(vtmp, vwt);
            vaddq_s16(t, vtmp)
        };

        vtmp2 = vqdmulhq_s16(vtmp2, vquant_shift);
        let mut vdest: int16x8_t = vsubq_s16(veorq_s16(vtmp2, v_coeff_sign), v_coeff_sign);
        let mut coeff_nz_mask: int16x8_t = vbslq_s16(vcond, vdest, zero);
        store_s16q_to_tran_low_uninit(array_mut(qcoeff, 0), coeff_nz_mask);

        if let Some(iqm_slice) = iqm {
            let viwt = vmovl_u8(load_u8x8(array_ref(iqm_slice, 0)));
            vdequant = QM_MULL_SHIFT!(vdequant, viwt);
        }
        let v_deq_abs: int16x8_t = vreinterpretq_s16_u16(vshlq_u16(
            vreinterpretq_u16_s16(vmulq_s16(vtmp2, vdequant)),
            v_log_scale,
        ));
        vdest = vsubq_s16(veorq_s16(v_deq_abs, v_coeff_sign), v_coeff_sign);
        coeff_nz_mask = vbslq_s16(vcond, vdest, zero);
        store_s16q_to_tran_low_uninit(array_mut(dqcoeff, 0), coeff_nz_mask);

        vzbins = vsetq_lane_s16::<0>(zbins[1] as i16, vzbins);
        vround = vsetq_lane_s16::<0>(ROUND_POWER_OF_TWO!(round[1] as i32, log_scale) as i16, vround);
        vquant = vsetq_lane_s16::<0>(quant[1], vquant);
        vdequant = vsetq_lane_s16::<0>(dequant[1], vdequant);
        vquant_shift = vsetq_lane_s16::<0>(quant_shift[1], vquant_shift);

        let vtmp_mask: uint16x8_t = vcgtq_s16(vtmp2, zero);
        let v_nz_mask: uint16x8_t = vandq_u16(vtmp_mask, vcond);
        let v_iscan: int16x8_t = load_s16x8(array_ref(iscan, 0));
        vcond = vandq_u16(v_nz_mask, vcgtq_s16(v_iscan, v_eobmax_76543210));
        v_eobmax_76543210 = vbslq_s16(vcond, v_iscan, v_eobmax_76543210);
    }
    vzbins = vsetq_lane_s16::<0>(zbins[1] as i16, vzbins);

    for i in (8..coeff.len()).step_by(8) {
        v_coeff = load_tran_low_s16q(array_ref(coeff, i));
        v_coeff_sign = vshrq_n_s16::<15>(v_coeff);
        v_abs = vabsq_s16(v_coeff);

        vcond = if let Some(qm_slice) = qm {
            vwt = vmovl_u8(load_u8x8(array_ref(qm_slice, i)));
            vcgeq_s16(QM_MULL_SHIFT!(v_abs, vwt), vzbins)
        } else {
            vcgeq_s16(v_abs, vzbins)
        };
        nz_check = vget_lane_u64::<0>(vreinterpret_u64_u8(vmovn_u16(vcond)));
        if nz_check != 0 {
            let vtmp: int16x8_t = vqaddq_s16(v_abs, vround);

            let mut vtmp2: int16x8_t = if qm.is_none() {
                vsraq_n_s16::<1>(vtmp, vqdmulhq_s16(vtmp, vquant))
            } else {
                let t = QM_MULL_SHIFT!(vtmp, vwt);
                vaddq_s16(t, vtmp)
            };
            vtmp2 = vqdmulhq_s16(vtmp2, vquant_shift);

            let mut vdest: int16x8_t = vsubq_s16(veorq_s16(vtmp2, v_coeff_sign), v_coeff_sign);
            let mut coeff_nz_mask: int16x8_t = vbslq_s16(vcond, vdest, zero);
            store_s16q_to_tran_low_uninit(array_mut(qcoeff, i), coeff_nz_mask);

            if let Some(iqm_slice) = iqm {
                let viwt = vmovl_u8(load_u8x8(array_ref(iqm_slice, i)));
                vdequant = QM_MULL_SHIFT!(vdequant, viwt);
            }
            let v_deq_abs: int16x8_t = vreinterpretq_s16_u16(vshlq_u16(
                vreinterpretq_u16_s16(vmulq_s16(vtmp2, vdequant)),
                v_log_scale,
            ));
            vdest = vsubq_s16(veorq_s16(v_deq_abs, v_coeff_sign), v_coeff_sign);
            coeff_nz_mask = vbslq_s16(vcond, vdest, zero);
            store_s16q_to_tran_low_uninit(array_mut(dqcoeff, i), coeff_nz_mask);

            let vtmp_mask: uint16x8_t = vcgtq_s16(vtmp2, zero);
            let v_nz_mask: uint16x8_t = vandq_u16(vtmp_mask, vcond);
            let v_iscan: int16x8_t = load_s16x8(array_ref(iscan, i));
            vcond = vandq_u16(v_nz_mask, vcgtq_s16(v_iscan, v_eobmax_76543210));
            v_eobmax_76543210 = vbslq_s16(vcond, v_iscan, v_eobmax_76543210);
        }
    }
    get_max_eob(v_eobmax_76543210)
}

#[inline]
#[target_feature(enable = "neon")]
fn aom_quantize_b_helper_64x64_neon(
    coeff: &[tran_low_t],
    zbin: &[i16],
    round: &[i16],
    quant: &[i16],
    quant_shift: &[i16],
    qcoeff: &mut [MaybeUninit<tran_low_t>],
    dqcoeff: &mut [MaybeUninit<tran_low_t>],
    dequant: &[i16],
    iscan: &[i16],
    qm: Option<&[qm_val_t]>,
    iqm: Option<&[qm_val_t]>,
) -> u16 {
    let mut vwt: uint16x8_t = vdupq_n_u16(0);
    let log_scale: i32 = 2;
    let v_log_scale: int16x8_t = vreinterpretq_s16_s64(vdupq_n_s64(0xFFFEFFFEFFFEFFFEu64 as i64));

    let zbins: [i32; 2] = [
        ROUND_POWER_OF_TWO!(zbin[0] as i32, log_scale),
        ROUND_POWER_OF_TWO!(zbin[1] as i32, log_scale),
    ];

    qcoeff.fill(MaybeUninit::new(0));
    dqcoeff.fill(MaybeUninit::new(0));

    let zero: int16x8_t = vdupq_n_s16(0);
    let mut v_eobmax_76543210: int16x8_t = vreinterpretq_s16_u16(vceqq_s16(zero, zero));
    let v_ones: int16x8_t = vnegq_s16(v_eobmax_76543210);

    let mut vzbins: int16x8_t = vdupq_n_s16(zbins[1] as i16);
    let mut vround: int16x8_t =
        vdupq_n_s16(ROUND_POWER_OF_TWO!(round[1] as i32, log_scale) as i16);
    let mut vdequant: int16x8_t = vdupq_n_s16(dequant[1]);
    let mut vquant: int16x8_t = vdupq_n_s16(quant[1]);
    let mut vquant_shift: int16x8_t = vdupq_n_s16(quant_shift[1]);

    let mut v_coeff: int16x8_t = load_tran_low_s16q(array_ref(coeff, 0));
    let mut v_coeff_sign: int16x8_t = vshrq_n_s16::<15>(v_coeff);
    let mut v_abs: int16x8_t = vabsq_s16(v_coeff);
    vzbins = vsetq_lane_s16::<0>(zbins[0] as i16, vzbins);
    let mut vcond: uint16x8_t = if let Some(qm_slice) = qm {
        vwt = vmovl_u8(load_u8x8(array_ref(qm_slice, 0)));
        vcgeq_s16(QM_MULL_SHIFT!(v_abs, vwt), vzbins)
    } else {
        vcgeq_s16(v_abs, vzbins)
    };
    let mut nz_check: u64 = vget_lane_u64::<0>(vreinterpret_u64_u8(vmovn_u16(vcond)));
    if nz_check != 0 {
        vround = vsetq_lane_s16::<0>(ROUND_POWER_OF_TWO!(round[0] as i32, log_scale) as i16, vround);
        vquant = vsetq_lane_s16::<0>(quant[0], vquant);
        vdequant = vsetq_lane_s16::<0>(dequant[0], vdequant);
        vquant_shift = vsetq_lane_s16::<0>(quant_shift[0], vquant_shift);
        let vtmp: int16x8_t = vqaddq_s16(v_abs, vround);

        let mut vtmp2: int16x8_t = if qm.is_none() {
            vsraq_n_s16::<1>(vtmp, vqdmulhq_s16(vtmp, vquant))
        } else {
            let t = QM_MULL_SHIFT!(vtmp, vwt);
            vaddq_s16(t, vtmp)
        };

        let ones: int16x8_t = vandq_s16(vshrq_n_s16::<14>(vmulq_s16(vtmp2, vquant_shift)), v_ones);
        vtmp2 = vaddq_s16(vshlq_s16(vqdmulhq_s16(vtmp2, vquant_shift), v_ones), ones);
        let mut vdest: int16x8_t = vsubq_s16(veorq_s16(vtmp2, v_coeff_sign), v_coeff_sign);
        let mut coeff_nz_mask: int16x8_t = vbslq_s16(vcond, vdest, zero);
        store_s16q_to_tran_low_uninit(array_mut(qcoeff, 0), coeff_nz_mask);

        if let Some(iqm_slice) = iqm {
            let viwt = vmovl_u8(load_u8x8(array_ref(iqm_slice, 0)));
            vdequant = QM_MULL_SHIFT!(vdequant, viwt);
        }
        let mut v_deq_abs: int16x8_t = vreinterpretq_s16_u16(vshlq_u16(
            vreinterpretq_u16_s16(vmulq_s16(vtmp2, vdequant)),
            v_log_scale,
        ));
        v_deq_abs = vorrq_s16(vshlq_n_s16::<13>(vqdmulhq_s16(vtmp2, vdequant)), v_deq_abs);
        vdest = vsubq_s16(veorq_s16(v_deq_abs, v_coeff_sign), v_coeff_sign);
        coeff_nz_mask = vbslq_s16(vcond, vdest, zero);
        store_s16q_to_tran_low_uninit(array_mut(dqcoeff, 0), coeff_nz_mask);

        vround = vsetq_lane_s16::<0>(ROUND_POWER_OF_TWO!(round[1] as i32, log_scale) as i16, vround);
        vquant = vsetq_lane_s16::<0>(quant[1], vquant);
        vdequant = vsetq_lane_s16::<0>(dequant[1], vdequant);
        vquant_shift = vsetq_lane_s16::<0>(quant_shift[1], vquant_shift);

        let vtmp_mask: uint16x8_t = vcgtq_s16(vtmp2, zero);
        let v_nz_mask: uint16x8_t = vandq_u16(vtmp_mask, vcond);
        let v_iscan: int16x8_t = load_s16x8(array_ref(iscan, 0));
        vcond = vandq_u16(v_nz_mask, vcgtq_s16(v_iscan, v_eobmax_76543210));
        v_eobmax_76543210 = vbslq_s16(vcond, v_iscan, v_eobmax_76543210);
    }
    vzbins = vsetq_lane_s16::<0>(zbins[1] as i16, vzbins);

    for i in (8..coeff.len()).step_by(8) {
        v_coeff = load_tran_low_s16q(array_ref(coeff, i));
        v_coeff_sign = vshrq_n_s16::<15>(v_coeff);
        v_abs = vabsq_s16(v_coeff);

        vcond = if let Some(qm_slice) = qm {
            vwt = vmovl_u8(load_u8x8(array_ref(qm_slice, i)));
            vcgeq_s16(QM_MULL_SHIFT!(v_abs, vwt), vzbins)
        } else {
            vcgeq_s16(v_abs, vzbins)
        };
        nz_check = vget_lane_u64::<0>(vreinterpret_u64_u8(vmovn_u16(vcond)));
        if nz_check != 0 {
            let vtmp: int16x8_t = vqaddq_s16(v_abs, vround);

            let mut vtmp2: int16x8_t = if qm.is_none() {
                vsraq_n_s16::<1>(vtmp, vqdmulhq_s16(vtmp, vquant))
            } else {
                let t = QM_MULL_SHIFT!(vtmp, vwt);
                vaddq_s16(t, vtmp)
            };

            let ones: int16x8_t =
                vandq_s16(vshrq_n_s16::<14>(vmulq_s16(vtmp2, vquant_shift)), v_ones);
            vtmp2 = vaddq_s16(vshlq_s16(vqdmulhq_s16(vtmp2, vquant_shift), v_ones), ones);
            let mut vdest: int16x8_t = vsubq_s16(veorq_s16(vtmp2, v_coeff_sign), v_coeff_sign);
            let mut coeff_nz_mask: int16x8_t = vbslq_s16(vcond, vdest, zero);
            store_s16q_to_tran_low_uninit(array_mut(qcoeff, i), coeff_nz_mask);

            if let Some(iqm_slice) = iqm {
                let viwt = vmovl_u8(load_u8x8(array_ref(iqm_slice, i)));
                vdequant = QM_MULL_SHIFT!(vdequant, viwt);
            }
            let mut v_deq_abs: int16x8_t = vreinterpretq_s16_u16(vshlq_u16(
                vreinterpretq_u16_s16(vmulq_s16(vtmp2, vdequant)),
                v_log_scale,
            ));
            v_deq_abs = vorrq_s16(vshlq_n_s16::<13>(vqdmulhq_s16(vtmp2, vdequant)), v_deq_abs);
            vdest = vsubq_s16(veorq_s16(v_deq_abs, v_coeff_sign), v_coeff_sign);
            coeff_nz_mask = vbslq_s16(vcond, vdest, zero);
            store_s16q_to_tran_low_uninit(array_mut(dqcoeff, i), coeff_nz_mask);

            let vtmp_mask: uint16x8_t = vcgtq_s16(vtmp2, zero);
            let v_nz_mask: uint16x8_t = vandq_u16(vtmp_mask, vcond);
            let v_iscan: int16x8_t = load_s16x8(array_ref(iscan, i));
            vcond = vandq_u16(v_nz_mask, vcgtq_s16(v_iscan, v_eobmax_76543210));
            v_eobmax_76543210 = vbslq_s16(vcond, v_iscan, v_eobmax_76543210);
        }
    }
    get_max_eob(v_eobmax_76543210)
}

// SAFETY: caller guarantees `n_coeffs >= 8` and `n_coeffs % 8 == 0`,
// `coeff_ptr` and `iscan` point to `n_coeffs` readable elements, `zbin_ptr`,
// `round_ptr`, `quant_ptr`, `quant_shift_ptr`, and `dequant_ptr` each point to
// at least 2 readable `i16` elements, `qm_ptr` and `iqm_ptr` are either null or
// point to `n_coeffs` readable `qm_val_t` elements, `qcoeff_ptr` and
// `dqcoeff_ptr` each point to `n_coeffs` writable (possibly uninitialized)
// non-aliasing `tran_low_t` elements, and `eob_ptr` is valid for writes.
pub unsafe extern "C-unwind" fn aom_quantize_b_helper_neon(
    coeff_ptr: *const tran_low_t,
    n_coeffs: isize,
    zbin_ptr: *const i16,
    round_ptr: *const i16,
    quant_ptr: *const i16,
    quant_shift_ptr: *const i16,
    qcoeff_ptr: *mut tran_low_t,
    dqcoeff_ptr: *mut tran_low_t,
    dequant_ptr: *const i16,
    eob_ptr: *mut u16,
    _scan: *const i16,
    iscan: *const i16,
    qm_ptr: *const qm_val_t,
    iqm_ptr: *const qm_val_t,
    log_scale: i32,
) {
    if !(0..=2).contains(&log_scale) {
        return;
    }
    let n = n_coeffs as usize;
    let coeff = core::slice::from_raw_parts(coeff_ptr, n);
    let zbin = core::slice::from_raw_parts(zbin_ptr, 2);
    let round = core::slice::from_raw_parts(round_ptr, 2);
    let quant = core::slice::from_raw_parts(quant_ptr, 2);
    let quant_shift = core::slice::from_raw_parts(quant_shift_ptr, 2);
    let dequant = core::slice::from_raw_parts(dequant_ptr, 2);
    let iscan_slice = core::slice::from_raw_parts(iscan, n);
    let qm = (!qm_ptr.is_null()).then(|| core::slice::from_raw_parts(qm_ptr, n));
    let iqm = (!iqm_ptr.is_null()).then(|| core::slice::from_raw_parts(iqm_ptr, n));
    let qcoeff = core::slice::from_raw_parts_mut(qcoeff_ptr.cast::<MaybeUninit<tran_low_t>>(), n);
    let dqcoeff = core::slice::from_raw_parts_mut(dqcoeff_ptr.cast::<MaybeUninit<tran_low_t>>(), n);
    *eob_ptr = match log_scale {
        0 => aom_quantize_b_helper_16x16_neon(
            coeff,
            zbin,
            round,
            quant,
            quant_shift,
            qcoeff,
            dqcoeff,
            dequant,
            iscan_slice,
            qm,
            iqm,
        ),
        1 => aom_quantize_b_helper_32x32_neon(
            coeff,
            zbin,
            round,
            quant,
            quant_shift,
            qcoeff,
            dqcoeff,
            dequant,
            iscan_slice,
            qm,
            iqm,
        ),
        2 => aom_quantize_b_helper_64x64_neon(
            coeff,
            zbin,
            round,
            quant,
            quant_shift,
            qcoeff,
            dqcoeff,
            dequant,
            iscan_slice,
            qm,
            iqm,
        ),
        _ => unreachable!(),
    };
}

#[inline]
#[target_feature(enable = "neon")]
fn quantize_b_logscale1_8(
    coeff: int16x8_t,
    abs: int16x8_t,
    cond: uint16x8_t,
    round: int16x8_t,
    dequant: int16x8_t,
    quant: int16x8_t,
    quant_shift: int16x8_t,
    qcoeff_out: &mut [MaybeUninit<tran_low_t>; 8],
    dqcoeff_out: &mut [MaybeUninit<tran_low_t>; 8],
) -> uint16x8_t {
    let zero: int16x8_t = vdupq_n_s16(0);

    let coeff_sign: int16x8_t = vreinterpretq_s16_u16(vcltq_s16(coeff, zero));

    let mut tmp: int16x8_t = vqaddq_s16(abs, round);
    tmp = vsraq_n_s16::<1>(tmp, vqdmulhq_s16(tmp, quant));
    tmp = vqdmulhq_s16(tmp, quant_shift);

    let mut qcoeff: int16x8_t = vsubq_s16(veorq_s16(tmp, coeff_sign), coeff_sign);
    qcoeff = vbslq_s16(cond, qcoeff, zero);
    store_s16q_to_tran_low_uninit(qcoeff_out, qcoeff);

    // Shift by log_scale = 1.
    let mut dqcoeff: int16x8_t = vreinterpretq_s16_u16(vhaddq_u16(
        vreinterpretq_u16_s16(vmulq_s16(tmp, dequant)),
        vdupq_n_u16(0),
    ));
    dqcoeff = vsubq_s16(veorq_s16(dqcoeff, coeff_sign), coeff_sign);
    dqcoeff = vbslq_s16(cond, dqcoeff, zero);
    store_s16q_to_tran_low_uninit(dqcoeff_out, dqcoeff);

    let tmp_mask: uint16x8_t = vcgtq_s16(tmp, zero);
    vandq_u16(tmp_mask, cond)
}

#[inline]
#[target_feature(enable = "neon")]
fn quantize_b_32x32_neon_impl(
    coeff: &[tran_low_t],
    zbin: &[i16],
    round: &[i16],
    quant: &[i16],
    quant_shift: &[i16],
    qcoeff: &mut [MaybeUninit<tran_low_t>],
    dqcoeff: &mut [MaybeUninit<tran_low_t>],
    dequant: &[i16],
    iscan: &[i16],
) -> u16 {
    let log_scale: i32 = 1;
    let zbins: [i32; 2] = [
        ROUND_POWER_OF_TWO!(zbin[0] as i32, log_scale),
        ROUND_POWER_OF_TWO!(zbin[1] as i32, log_scale),
    ];
    let rounds: [i32; 2] = [
        ROUND_POWER_OF_TWO!(round[0] as i32, log_scale),
        ROUND_POWER_OF_TWO!(round[1] as i32, log_scale),
    ];

    let mut v_eobmax_76543210: int16x8_t = vdupq_n_s16(-1);

    let v_zbins: int16x8_t = vdupq_n_s16(zbins[1] as i16);
    let v_round: int16x8_t = vdupq_n_s16(rounds[1] as i16);
    let v_dequant: int16x8_t = vdupq_n_s16(dequant[1]);
    let v_quant: int16x8_t = vdupq_n_s16(quant[1]);
    let v_quant_shift: int16x8_t = vdupq_n_s16(quant_shift[1]);

    let v_zbins0: int16x8_t = vsetq_lane_s16::<0>(zbins[0] as i16, v_zbins);
    let mut v_coeff: int16x8_t = load_tran_low_s16q(array_ref(coeff, 0));
    let mut v_abs: int16x8_t = vabsq_s16(v_coeff);
    let mut v_cond: uint16x8_t = vcgeq_s16(v_abs, v_zbins0);

    let mut nz_check: u64 = vget_lane_u64::<0>(vreinterpret_u64_u8(vmovn_u16(v_cond)));
    if nz_check != 0 {
        let v_round0: int16x8_t = vsetq_lane_s16::<0>(rounds[0] as i16, v_round);
        let v_quant0: int16x8_t = vsetq_lane_s16::<0>(quant[0], v_quant);
        let v_dequant0: int16x8_t = vsetq_lane_s16::<0>(dequant[0], v_dequant);
        let v_quant_shift0: int16x8_t = vsetq_lane_s16::<0>(quant_shift[0], v_quant_shift);

        let v_nz_mask: uint16x8_t = quantize_b_logscale1_8(
            v_coeff,
            v_abs,
            v_cond,
            v_round0,
            v_dequant0,
            v_quant0,
            v_quant_shift0,
            array_mut(qcoeff, 0),
            array_mut(dqcoeff, 0),
        );

        let v_iscan: int16x8_t = load_s16x8(array_ref(iscan, 0));
        let v_eobmax: int16x8_t = vmaxq_s16(v_iscan, v_eobmax_76543210);
        v_eobmax_76543210 = vbslq_s16(v_nz_mask, v_eobmax, v_eobmax_76543210);
    } else {
        store_s16q_to_tran_low_uninit(array_mut(qcoeff, 0), vdupq_n_s16(0));
        store_s16q_to_tran_low_uninit(array_mut(dqcoeff, 0), vdupq_n_s16(0));
    }

    for i in (8..coeff.len()).step_by(8) {
        v_coeff = load_tran_low_s16q(array_ref(coeff, i));
        v_abs = vabsq_s16(v_coeff);
        v_cond = vcgeq_s16(v_abs, v_zbins);

        nz_check = vget_lane_u64::<0>(vreinterpret_u64_u8(vmovn_u16(v_cond)));
        if nz_check != 0 {
            let v_nz_mask: uint16x8_t = quantize_b_logscale1_8(
                v_coeff,
                v_abs,
                v_cond,
                v_round,
                v_dequant,
                v_quant,
                v_quant_shift,
                array_mut(qcoeff, i),
                array_mut(dqcoeff, i),
            );

            let v_iscan: int16x8_t = load_s16x8(array_ref(iscan, i));
            let v_eobmax: int16x8_t = vmaxq_s16(v_iscan, v_eobmax_76543210);
            v_eobmax_76543210 = vbslq_s16(v_nz_mask, v_eobmax, v_eobmax_76543210);
        } else {
            store_s16q_to_tran_low_uninit(array_mut(qcoeff, i), vdupq_n_s16(0));
            store_s16q_to_tran_low_uninit(array_mut(dqcoeff, i), vdupq_n_s16(0));
        }
    }
    get_max_eob(v_eobmax_76543210)
}

// SAFETY: caller guarantees `n_coeffs >= 8` and `n_coeffs % 8 == 0`,
// `coeff_ptr` and `iscan` point to `n_coeffs` readable elements, `zbin_ptr`,
// `round_ptr`, `quant_ptr`, `quant_shift_ptr`, and `dequant_ptr` each point to
// at least 2 readable `i16` elements, `qcoeff_ptr` and `dqcoeff_ptr` each point
// to `n_coeffs` writable (possibly uninitialized) non-aliasing `tran_low_t`
// elements, and `eob_ptr` is valid for writes.
pub unsafe extern "C-unwind" fn aom_quantize_b_32x32_neon(
    coeff_ptr: *const tran_low_t,
    n_coeffs: isize,
    zbin_ptr: *const i16,
    round_ptr: *const i16,
    quant_ptr: *const i16,
    quant_shift_ptr: *const i16,
    qcoeff_ptr: *mut tran_low_t,
    dqcoeff_ptr: *mut tran_low_t,
    dequant_ptr: *const i16,
    eob_ptr: *mut u16,
    _scan: *const i16,
    iscan: *const i16,
) {
    let n = n_coeffs as usize;
    let coeff = core::slice::from_raw_parts(coeff_ptr, n);
    let zbin = core::slice::from_raw_parts(zbin_ptr, 2);
    let round = core::slice::from_raw_parts(round_ptr, 2);
    let quant = core::slice::from_raw_parts(quant_ptr, 2);
    let quant_shift = core::slice::from_raw_parts(quant_shift_ptr, 2);
    let dequant = core::slice::from_raw_parts(dequant_ptr, 2);
    let iscan_slice = core::slice::from_raw_parts(iscan, n);
    let qcoeff = core::slice::from_raw_parts_mut(qcoeff_ptr.cast::<MaybeUninit<tran_low_t>>(), n);
    let dqcoeff = core::slice::from_raw_parts_mut(dqcoeff_ptr.cast::<MaybeUninit<tran_low_t>>(), n);
    *eob_ptr = quantize_b_32x32_neon_impl(
        coeff,
        zbin,
        round,
        quant,
        quant_shift,
        qcoeff,
        dqcoeff,
        dequant,
        iscan_slice,
    );
}

#[inline]
#[target_feature(enable = "neon")]
fn quantize_b_logscale2_8(
    coeff: int16x8_t,
    abs: int16x8_t,
    cond: uint16x8_t,
    round: int16x8_t,
    dequant: int16x8_t,
    quant: int16x8_t,
    quant_shift: int16x8_t,
    qcoeff_out: &mut [MaybeUninit<tran_low_t>; 8],
    dqcoeff_out: &mut [MaybeUninit<tran_low_t>; 8],
) -> uint16x8_t {
    let zero: int16x8_t = vdupq_n_s16(0);
    let one: int16x8_t = vdupq_n_s16(1);

    let coeff_sign: int16x8_t = vreinterpretq_s16_u16(vcltq_s16(coeff, zero));

    let mut tmp: int16x8_t = vqaddq_s16(abs, round);
    tmp = vsraq_n_s16::<1>(tmp, vqdmulhq_s16(tmp, quant));
    let ones: int16x8_t = vandq_s16(vshrq_n_s16::<14>(vmulq_s16(tmp, quant_shift)), one);
    tmp = vqdmulhq_s16(tmp, quant_shift);
    tmp = vaddq_s16(vshlq_s16(tmp, one), ones);

    let mut qcoeff: int16x8_t = vsubq_s16(veorq_s16(tmp, coeff_sign), coeff_sign);
    qcoeff = vbslq_s16(cond, qcoeff, zero);
    store_s16q_to_tran_low_uninit(qcoeff_out, qcoeff);

    // Shift right by log_scale = 2.
    let mut dqcoeff: int16x8_t =
        vreinterpretq_s16_u16(vshrq_n_u16::<2>(vreinterpretq_u16_s16(vmulq_s16(tmp, dequant))));
    dqcoeff = vorrq_s16(vshlq_n_s16::<13>(vqdmulhq_s16(tmp, dequant)), dqcoeff);
    dqcoeff = vsubq_s16(veorq_s16(dqcoeff, coeff_sign), coeff_sign);
    dqcoeff = vbslq_s16(cond, dqcoeff, zero);
    store_s16q_to_tran_low_uninit(dqcoeff_out, dqcoeff);

    let tmp_mask: uint16x8_t = vcgtq_s16(tmp, zero);
    vandq_u16(tmp_mask, cond)
}

#[inline]
#[target_feature(enable = "neon")]
fn quantize_b_64x64_neon_impl(
    coeff: &[tran_low_t],
    zbin: &[i16],
    round: &[i16],
    quant: &[i16],
    quant_shift: &[i16],
    qcoeff: &mut [MaybeUninit<tran_low_t>],
    dqcoeff: &mut [MaybeUninit<tran_low_t>],
    dequant: &[i16],
    iscan: &[i16],
) -> u16 {
    let log_scale: i32 = 2;
    let zbins: [i32; 2] = [
        ROUND_POWER_OF_TWO!(zbin[0] as i32, log_scale),
        ROUND_POWER_OF_TWO!(zbin[1] as i32, log_scale),
    ];
    let rounds: [i32; 2] = [
        ROUND_POWER_OF_TWO!(round[0] as i32, log_scale),
        ROUND_POWER_OF_TWO!(round[1] as i32, log_scale),
    ];

    let mut v_eobmax_76543210: int16x8_t = vdupq_n_s16(-1);

    let v_zbins: int16x8_t = vdupq_n_s16(zbins[1] as i16);
    let v_round: int16x8_t = vdupq_n_s16(rounds[1] as i16);
    let v_dequant: int16x8_t = vdupq_n_s16(dequant[1]);
    let v_quant: int16x8_t = vdupq_n_s16(quant[1]);
    let v_quant_shift: int16x8_t = vdupq_n_s16(quant_shift[1]);

    let v_zbins0: int16x8_t = vsetq_lane_s16::<0>(zbins[0] as i16, v_zbins);
    let mut v_coeff: int16x8_t = load_tran_low_s16q(array_ref(coeff, 0));
    let mut v_abs: int16x8_t = vabsq_s16(v_coeff);
    let mut v_cond: uint16x8_t = vcgeq_s16(v_abs, v_zbins0);

    let mut nz_check: u64 = vget_lane_u64::<0>(vreinterpret_u64_u8(vmovn_u16(v_cond)));
    if nz_check != 0 {
        let v_round0: int16x8_t = vsetq_lane_s16::<0>(rounds[0] as i16, v_round);
        let v_quant0: int16x8_t = vsetq_lane_s16::<0>(quant[0], v_quant);
        let v_dequant0: int16x8_t = vsetq_lane_s16::<0>(dequant[0], v_dequant);
        let v_quant_shift0: int16x8_t = vsetq_lane_s16::<0>(quant_shift[0], v_quant_shift);

        let v_nz_mask: uint16x8_t = quantize_b_logscale2_8(
            v_coeff,
            v_abs,
            v_cond,
            v_round0,
            v_dequant0,
            v_quant0,
            v_quant_shift0,
            array_mut(qcoeff, 0),
            array_mut(dqcoeff, 0),
        );

        let v_iscan: int16x8_t = load_s16x8(array_ref(iscan, 0));
        let v_eobmax: int16x8_t = vmaxq_s16(v_iscan, v_eobmax_76543210);
        v_eobmax_76543210 = vbslq_s16(v_nz_mask, v_eobmax, v_eobmax_76543210);
    } else {
        store_s16q_to_tran_low_uninit(array_mut(qcoeff, 0), vdupq_n_s16(0));
        store_s16q_to_tran_low_uninit(array_mut(dqcoeff, 0), vdupq_n_s16(0));
    }

    for i in (8..coeff.len()).step_by(8) {
        v_coeff = load_tran_low_s16q(array_ref(coeff, i));
        v_abs = vabsq_s16(v_coeff);
        v_cond = vcgeq_s16(v_abs, v_zbins);

        nz_check = vget_lane_u64::<0>(vreinterpret_u64_u8(vmovn_u16(v_cond)));
        if nz_check != 0 {
            let v_nz_mask: uint16x8_t = quantize_b_logscale2_8(
                v_coeff,
                v_abs,
                v_cond,
                v_round,
                v_dequant,
                v_quant,
                v_quant_shift,
                array_mut(qcoeff, i),
                array_mut(dqcoeff, i),
            );

            let v_iscan: int16x8_t = load_s16x8(array_ref(iscan, i));
            let v_eobmax: int16x8_t = vmaxq_s16(v_iscan, v_eobmax_76543210);
            v_eobmax_76543210 = vbslq_s16(v_nz_mask, v_eobmax, v_eobmax_76543210);
        } else {
            store_s16q_to_tran_low_uninit(array_mut(qcoeff, i), vdupq_n_s16(0));
            store_s16q_to_tran_low_uninit(array_mut(dqcoeff, i), vdupq_n_s16(0));
        }
    }
    get_max_eob(v_eobmax_76543210)
}

// SAFETY: caller guarantees `n_coeffs >= 8` and `n_coeffs % 8 == 0`,
// `coeff_ptr` and `iscan` point to `n_coeffs` readable elements, `zbin_ptr`,
// `round_ptr`, `quant_ptr`, `quant_shift_ptr`, and `dequant_ptr` each point to
// at least 2 readable `i16` elements, `qcoeff_ptr` and `dqcoeff_ptr` each point
// to `n_coeffs` writable (possibly uninitialized) non-aliasing `tran_low_t`
// elements, and `eob_ptr` is valid for writes.
pub unsafe extern "C-unwind" fn aom_quantize_b_64x64_neon(
    coeff_ptr: *const tran_low_t,
    n_coeffs: isize,
    zbin_ptr: *const i16,
    round_ptr: *const i16,
    quant_ptr: *const i16,
    quant_shift_ptr: *const i16,
    qcoeff_ptr: *mut tran_low_t,
    dqcoeff_ptr: *mut tran_low_t,
    dequant_ptr: *const i16,
    eob_ptr: *mut u16,
    _scan: *const i16,
    iscan: *const i16,
) {
    let n = n_coeffs as usize;
    let coeff = core::slice::from_raw_parts(coeff_ptr, n);
    let zbin = core::slice::from_raw_parts(zbin_ptr, 2);
    let round = core::slice::from_raw_parts(round_ptr, 2);
    let quant = core::slice::from_raw_parts(quant_ptr, 2);
    let quant_shift = core::slice::from_raw_parts(quant_shift_ptr, 2);
    let dequant = core::slice::from_raw_parts(dequant_ptr, 2);
    let iscan_slice = core::slice::from_raw_parts(iscan, n);
    let qcoeff = core::slice::from_raw_parts_mut(qcoeff_ptr.cast::<MaybeUninit<tran_low_t>>(), n);
    let dqcoeff = core::slice::from_raw_parts_mut(dqcoeff_ptr.cast::<MaybeUninit<tran_low_t>>(), n);
    *eob_ptr = quantize_b_64x64_neon_impl(
        coeff,
        zbin,
        round,
        quant,
        quant_shift,
        qcoeff,
        dqcoeff,
        dequant,
        iscan_slice,
    );
}
