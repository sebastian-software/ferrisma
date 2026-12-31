/*
 * Copyright (c) 2018, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

// Translated from upstream/aom/aom_dsp/x86/quantize_x86.h (ADR 0056, ADR
// 0058). invert_sign_32_sse2 and calculate_non_zero_count, which the
// high-bitdepth adaptive quantizers use, were translated by hand first; the
// other inline functions, which the 8-bit quantizers use, were
// transliterated with a typing-aware C-subset printer (not C2Rust) and
// reviewed against the C function by function: the same sequence of intrinsic
// and helper calls, constants and operators in order (ADR 0058). Every helper carries
// `sse2`, the smallest feature of its intrinsics.
#![allow(
    non_snake_case,
    non_upper_case_globals,
    unused_assignments,
    unused_mut,
    unused_parens
)]
#![allow(unused_variables, dead_code, clippy::all)]

use crate::simd::aom_dsp__x86__intrapred_avx2::ptr_ops::*;
use core::arch::x86_64::*;

// From aom_dsp/aom_dsp_common.h.
const AOM_QM_BITS: i32 = 5;

#[inline]
#[target_feature(enable = "sse2")]
pub fn invert_sign_32_sse2(mut a: __m128i, sign: __m128i) -> __m128i {
    a = _mm_xor_si128(a, sign);
    _mm_sub_epi32(a, sign)
}

#[inline]
#[target_feature(enable = "sse2")]
pub fn calculate_non_zero_count(mask: __m128i) -> i32 {
    let mut mask0: __m128i;
    let mut mask1: __m128i;
    let non_zero_count: i32;
    mask0 = _mm_unpackhi_epi64(mask, mask);
    mask1 = _mm_max_epi16(mask0, mask);
    mask0 = _mm_shuffle_epi32::<1>(mask1);
    mask0 = _mm_max_epi16(mask0, mask1);
    mask1 = _mm_srli_epi32::<16>(mask0);
    mask0 = _mm_max_epi16(mask0, mask1);
    non_zero_count = _mm_extract_epi16::<0>(mask0) + 1;

    non_zero_count
}

#[inline]
#[target_feature(enable = "sse2")]
pub unsafe fn load_b_values(
    zbin_ptr: *const i16,
    zbin: *mut __m128i,
    round_ptr: *const i16,
    round: *mut __m128i,
    quant_ptr: *const i16,
    quant: *mut __m128i,
    dequant_ptr: *const i16,
    dequant: *mut __m128i,
    shift_ptr: *const i16,
    shift: *mut __m128i,
) {
    // SAFETY: Caller guarantees x86-64 `sse2` is available and pointer arguments (`zbin_ptr`, `zbin`, `round_ptr`, `round`, `quant_ptr`, `quant`, `dequant_ptr`, `dequant`, `shift_ptr`, `shift`) are valid for the region and alignment accessed by `load_b_values`.
    *zbin = _mm_load_si128(zbin_ptr as *const __m128i);
    *round = _mm_load_si128(round_ptr as *const __m128i);
    *quant = _mm_load_si128(quant_ptr as *const __m128i);
    *zbin = _mm_sub_epi16(*zbin, _mm_set1_epi16(1));
    *dequant = _mm_load_si128(dequant_ptr as *const __m128i);
    *shift = _mm_load_si128(shift_ptr as *const __m128i);
}

// With ssse3 and later abs() and sign() are preferred.
#[inline]
#[target_feature(enable = "sse2")]
pub fn invert_sign_sse2(mut a: __m128i, sign: __m128i) -> __m128i {
    a = _mm_xor_si128(a, sign);
    return _mm_sub_epi16(a, sign);
}

#[inline]
#[target_feature(enable = "sse2")]
pub(crate) fn calculate_qcoeff_core(
    coeff: &mut __m128i,
    round: __m128i,
    quant: __m128i,
    shift: __m128i,
) {
    let mut tmp: __m128i;
    let mut qcoeff: __m128i;
    qcoeff = _mm_adds_epi16(*coeff, round);
    tmp = _mm_mulhi_epi16(qcoeff, quant);
    qcoeff = _mm_add_epi16(tmp, qcoeff);
    *coeff = _mm_mulhi_epi16(qcoeff, shift);
}

#[inline]
#[target_feature(enable = "sse2")]
pub unsafe fn calculate_qcoeff(
    coeff: *mut __m128i,
    round: __m128i,
    quant: __m128i,
    shift: __m128i,
) {
    // SAFETY: Caller guarantees x86-64 `sse2` is available and pointer arguments point to valid, aligned buffers: `coeff` (valid `__m128i`).
    let mut coeff_v = *coeff;
    calculate_qcoeff_core(&mut coeff_v, round, quant, shift);
    *coeff = coeff_v;
}

#[inline]
#[target_feature(enable = "sse2")]
pub(crate) fn calculate_qcoeff_log_scale_core(
    coeff: &mut __m128i,
    round: __m128i,
    quant: __m128i,
    shift: __m128i,
    log_scale: i32,
) {
    let mut tmp: __m128i;
    let mut tmp1: __m128i;
    let mut qcoeff: __m128i;
    qcoeff = _mm_adds_epi16(*coeff, round);
    tmp = _mm_mulhi_epi16(qcoeff, quant);
    qcoeff = _mm_add_epi16(tmp, qcoeff);
    tmp = _mm_mullo_epi16(qcoeff, shift);
    tmp = _mm_srl_epi16(tmp, _mm_cvtsi32_si128(16 - log_scale));
    tmp1 = _mm_mulhi_epi16(qcoeff, shift);
    tmp1 = _mm_sll_epi16(tmp1, _mm_cvtsi32_si128(log_scale));
    *coeff = _mm_or_si128(tmp, tmp1);
}

#[inline]
#[target_feature(enable = "sse2")]
pub unsafe fn calculate_qcoeff_log_scale(
    coeff: *mut __m128i,
    round: __m128i,
    quant: __m128i,
    shift: *const __m128i,
    log_scale: *const i32,
) {
    // SAFETY: Caller guarantees x86-64 `sse2` is available and pointer arguments point to valid, aligned buffers: `coeff` (valid `__m128i`), `shift` (valid `__m128i`), `log_scale` (valid `i32`).
    let (shift_v, log_scale_v) = (*shift, *log_scale);
    let mut coeff_v = *coeff;
    calculate_qcoeff_log_scale_core(&mut coeff_v, round, quant, shift_v, log_scale_v);
    *coeff = coeff_v;
}

#[inline]
#[target_feature(enable = "sse2")]
pub fn calculate_dqcoeff(qcoeff: __m128i, dequant: __m128i) -> __m128i {
    return _mm_mullo_epi16(qcoeff, dequant);
}

#[inline]
#[target_feature(enable = "sse2")]
fn calculate_dqcoeff_and_store_log_scale_body(
    (qcoeff, dequant, zero): (__m128i, __m128i, __m128i),
    _op0: impl Fn(isize) -> i32,
    _op1: impl Fn(isize, __m128i),
) {
    // calculate abs
    let mut coeff_sign: __m128i = _mm_srai_epi16::<{ 15 }>(qcoeff);
    let mut coeff: __m128i = invert_sign_sse2(qcoeff, coeff_sign);
    let sign_0: __m128i = _mm_unpacklo_epi16(coeff_sign, zero);
    let sign_1: __m128i = _mm_unpackhi_epi16(coeff_sign, zero);
    let low: __m128i = _mm_mullo_epi16(coeff, dequant);
    let high: __m128i = _mm_mulhi_epi16(coeff, dequant);
    let mut dqcoeff32_0: __m128i = _mm_unpacklo_epi16(low, high);
    let mut dqcoeff32_1: __m128i = _mm_unpackhi_epi16(low, high);
    dqcoeff32_0 = _mm_srl_epi32(dqcoeff32_0, _mm_cvtsi32_si128(_op0(0_isize)));
    dqcoeff32_1 = _mm_srl_epi32(dqcoeff32_1, _mm_cvtsi32_si128(_op0(0_isize)));
    dqcoeff32_0 = invert_sign_32_sse2(dqcoeff32_0, sign_0);
    dqcoeff32_1 = invert_sign_32_sse2(dqcoeff32_1, sign_1);
    _op1(0_isize, dqcoeff32_0);
    _op1(4_isize * 4_isize, dqcoeff32_1);
}

#[inline]
#[target_feature(enable = "sse2")]
pub unsafe fn calculate_dqcoeff_and_store_log_scale(
    qcoeff: __m128i,
    dequant: __m128i,
    zero: __m128i,
    dqcoeff: *mut i32,
    log_scale: *const i32,
) {
    // SAFETY: Caller guarantees x86-64 `sse2` is available and pointer arguments (`dqcoeff`, `log_scale`) are valid for the region and alignment accessed by `calculate_dqcoeff_and_store_log_scale`.
    calculate_dqcoeff_and_store_log_scale_body(
        (qcoeff, dequant, zero),
        _rd(log_scale),
        _wra_b(dqcoeff),
    );
}

// Scan 16 values for eob reference in scan_ptr. Use masks (-1) from comparing
// to zbin to add 1 to the index in 'scan'.
#[inline]
#[target_feature(enable = "sse2")]
fn scan_for_eob_body(
    (zbin_mask0, zbin_mask1, index, zero): (__m128i, __m128i, i32, __m128i),
    _op0: impl Fn(isize) -> __m128i,
    _op1: impl Fn(isize) -> __m128i,
    _op2: impl Fn(isize) -> __m128i,
) -> __m128i {
    let zero_coeff0: __m128i = _mm_cmpeq_epi16(_op0(0_isize), zero);
    let zero_coeff1: __m128i = _mm_cmpeq_epi16(_op1(0_isize), zero);
    let mut scan0: __m128i = _op2((index as isize) * 2_isize);
    let mut scan1: __m128i = _op2(((index as isize) + 8_isize) * 2_isize);
    let mut eob0: __m128i;
    let mut eob1: __m128i;
    // Add one to convert from indices to counts
    scan0 = _mm_sub_epi16(scan0, zbin_mask0);
    scan1 = _mm_sub_epi16(scan1, zbin_mask1);
    eob0 = _mm_andnot_si128(zero_coeff0, scan0);
    eob1 = _mm_andnot_si128(zero_coeff1, scan1);
    return _mm_max_epi16(eob0, eob1);
}

#[inline]
#[target_feature(enable = "sse2")]
pub unsafe fn scan_for_eob(
    coeff0: *mut __m128i,
    coeff1: *mut __m128i,
    zbin_mask0: __m128i,
    zbin_mask1: __m128i,
    scan_ptr: *const i16,
    index: i32,
    zero: __m128i,
) -> __m128i {
    // SAFETY: Caller guarantees x86-64 `sse2` is available and pointer arguments (`coeff0`, `coeff1`, `scan_ptr`) are valid for the region and alignment accessed by `scan_for_eob`.
    return scan_for_eob_body(
        (zbin_mask0, zbin_mask1, index, zero),
        _rd(coeff0.cast_const()),
        _rd(coeff1.cast_const()),
        _rda_b(scan_ptr),
    );
}

#[inline]
#[target_feature(enable = "sse2")]
pub fn accumulate_eob(mut eob: __m128i) -> i16 {
    let mut eob_shuffled: __m128i;
    eob_shuffled = _mm_shuffle_epi32::<0xe>(eob);
    eob = _mm_max_epi16(eob, eob_shuffled);
    eob_shuffled = _mm_shufflelo_epi16::<0xe>(eob);
    eob = _mm_max_epi16(eob, eob_shuffled);
    eob_shuffled = _mm_shufflelo_epi16::<0x1>(eob);
    eob = _mm_max_epi16(eob, eob_shuffled);
    return _mm_extract_epi16::<1>(eob) as i16;
}

#[inline]
#[target_feature(enable = "sse2")]
fn load_coefficients_body(_op0: impl Fn(isize) -> __m128i) -> __m128i {
    const _: () = assert!(core::mem::size_of::<i32>() == 4);
    let coeff1: __m128i = _op0(0_isize);
    let coeff2: __m128i = _op0(4_isize * 4_isize);
    return _mm_packs_epi32(coeff1, coeff2);
}

#[inline]
#[target_feature(enable = "sse2")]
pub unsafe fn load_coefficients(coeff_ptr: *const i32) -> __m128i {
    // SAFETY: Caller guarantees x86-64 `sse2` is available and pointer arguments (`coeff_ptr`) are valid for the region and alignment accessed by `load_coefficients`.
    return load_coefficients_body(_rda_b(coeff_ptr));
}

#[inline]
#[target_feature(enable = "sse2")]
fn store_coefficients_body(coeff_vals: __m128i, _op0: impl Fn(isize, __m128i)) {
    const _: () = assert!(core::mem::size_of::<i32>() == 4);
    let mut one: __m128i = _mm_set1_epi16(1);
    let mut coeff_vals_hi: __m128i = _mm_mulhi_epi16(coeff_vals, one);
    let mut coeff_vals_lo: __m128i = _mm_mullo_epi16(coeff_vals, one);
    let mut coeff_vals_1: __m128i = _mm_unpacklo_epi16(coeff_vals_lo, coeff_vals_hi);
    let mut coeff_vals_2: __m128i = _mm_unpackhi_epi16(coeff_vals_lo, coeff_vals_hi);
    _op0(0_isize, coeff_vals_1);
    _op0(4_isize * 4_isize, coeff_vals_2);
}

#[inline]
#[target_feature(enable = "sse2")]
pub unsafe fn store_coefficients(coeff_vals: __m128i, coeff_ptr: *mut i32) {
    // SAFETY: Caller guarantees x86-64 `sse2` is available and pointer arguments (`coeff_ptr`) are valid for the region and alignment accessed by `store_coefficients`.
    store_coefficients_body(coeff_vals, _wra_b(coeff_ptr));
}

#[inline]
#[target_feature(enable = "sse2")]
fn update_mask1_body(
    _op0: impl Fn(isize) -> __m128i,
    _op1: impl Fn(isize) -> __m128i,
    _op2: impl Fn(isize) -> __m128i,
    _op3: impl Fn(isize, i32),
    _op4: impl Fn(isize) -> __m128i,
    _op5: impl Fn(isize, __m128i),
) {
    let mut all_zero: __m128i;
    let mut temp_mask: __m128i = _mm_setzero_si128();
    all_zero = _mm_or_si128(_op0(0_isize), _op1(0_isize));
    if _mm_movemask_epi8(all_zero) != 0 {
        let mut iscan0: __m128i = _op2(0_isize);
        let mut mask0: __m128i = _mm_and_si128(_op0(0_isize), iscan0);
        let mut iscan1: __m128i = _op2(8_isize * 2_isize);
        let mut mask1: __m128i = _mm_and_si128(_op1(0_isize), iscan1);
        temp_mask = _mm_max_epi16(mask0, mask1);
        _op3(0_isize, 1);
    }
    _op5(0_isize, _mm_max_epi16(temp_mask, _op4(0_isize)));
}

#[inline]
#[target_feature(enable = "sse2")]
pub unsafe fn update_mask1(
    cmp_mask0: *mut __m128i,
    cmp_mask1: *mut __m128i,
    iscan_ptr: *const i16,
    is_found: *mut i32,
    mask: *mut __m128i,
) {
    // SAFETY: Caller guarantees x86-64 `sse2` is available and pointer arguments (`cmp_mask0`, `cmp_mask1`, `iscan_ptr`, `is_found`, `mask`) are valid for the region and alignment accessed by `update_mask1`.
    update_mask1_body(
        _rd(cmp_mask0.cast_const()),
        _rd(cmp_mask1.cast_const()),
        _rda_b(iscan_ptr),
        _wr(is_found),
        _rd(mask.cast_const()),
        _wr(mask),
    );
}

#[inline]
#[target_feature(enable = "sse2")]
fn update_mask0_body(
    _op0: impl Fn(isize) -> __m128i,
    _op1: impl Fn(isize) -> __m128i,
    _op2: impl Fn(isize) -> __m128i,
    _op3: impl Fn(isize) -> __m128i,
    _op4: impl Fn(isize, i32),
    _op5: impl Fn(isize) -> __m128i,
    _op6: impl Fn(isize, __m128i),
) {
    let mut zero: __m128i = _mm_setzero_si128();
    let mut coeff: [__m128i; 4] = [_mm_setzero_si128(); 4];
    let mut cmp_mask0: __m128i = _mm_setzero_si128();
    let mut cmp_mask1: __m128i = _mm_setzero_si128();
    let mut cmp_mask2: __m128i;
    let mut cmp_mask3: __m128i;
    coeff[0] = _mm_unpacklo_epi16(_op0(0_isize), zero);
    coeff[1] = _mm_unpackhi_epi16(_op0(0_isize), zero);
    coeff[2] = _mm_unpacklo_epi16(_op1(0_isize), zero);
    coeff[3] = _mm_unpackhi_epi16(_op1(0_isize), zero);
    coeff[0] = _mm_slli_epi32::<{ AOM_QM_BITS }>(coeff[0]);
    cmp_mask0 = _mm_cmpgt_epi32(coeff[0], _op2(0_isize));
    coeff[1] = _mm_slli_epi32::<{ AOM_QM_BITS }>(coeff[1]);
    cmp_mask1 = _mm_cmpgt_epi32(coeff[1], _op2(1_isize));
    coeff[2] = _mm_slli_epi32::<{ AOM_QM_BITS }>(coeff[2]);
    cmp_mask2 = _mm_cmpgt_epi32(coeff[2], _op2(1_isize));
    coeff[3] = _mm_slli_epi32::<{ AOM_QM_BITS }>(coeff[3]);
    cmp_mask3 = _mm_cmpgt_epi32(coeff[3], _op2(1_isize));
    cmp_mask0 = _mm_packs_epi32(cmp_mask0, cmp_mask1);
    cmp_mask1 = _mm_packs_epi32(cmp_mask2, cmp_mask3);
    update_mask1_body(
        |o: isize| {
            debug_assert_eq!(o, 0);
            cmp_mask0
        },
        |o: isize| {
            debug_assert_eq!(o, 0);
            cmp_mask1
        },
        &_op3,
        &_op4,
        &_op5,
        &_op6,
    );
}

#[inline]
#[target_feature(enable = "sse2")]
pub unsafe fn update_mask0(
    qcoeff0: *mut __m128i,
    qcoeff1: *mut __m128i,
    threshold: *mut __m128i,
    iscan_ptr: *const i16,
    is_found: *mut i32,
    mask: *mut __m128i,
) {
    // SAFETY: Caller guarantees x86-64 `sse2` is available and pointer arguments (`qcoeff0`, `qcoeff1`, `threshold`, `iscan_ptr`, `is_found`, `mask`) are valid for the region and alignment accessed by `update_mask0`.
    update_mask0_body(
        _rd(qcoeff0.cast_const()),
        _rd(qcoeff1.cast_const()),
        _rd(threshold.cast_const()),
        _rda_b(iscan_ptr),
        _wr(is_found),
        _rd(mask.cast_const()),
        _wr(mask),
    );
}
