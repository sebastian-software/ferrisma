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

// Translated from upstream/aom/aom_dsp/x86/quantize_avx2.c (ADR 0056, ADR 0058).
// Upstream compiles it with -mavx2. The functions were
// transliterated with a typing-aware C-subset printer (not C2Rust) and
// reviewed against the C function by function: the same sequence of intrinsic
// and helper calls, constants and operators in order (ADR 0058).
//
// Translation notes:
// - Every function carries `avx2`, the flag upstream compiles the file with.
//   The RTCD specializations are exported under their upstream names.
// - Pointer and array parameters stay raw pointers; local arrays are Rust
//   arrays and start zeroed. DECLARE_ALIGNED arrays keep their alignment
//   through `Aligned16`/`Aligned32`.
// - C integer conversions are explicit (`as`); `assert` becomes
//   `debug_assert!`. Immediate operands become const generics; shift counts
//   that are run-time `int` values use the count-register intrinsics, which is
//   what GCC and Clang emit for a non-constant count.
// - Scalar accesses through cast pointers (`*(int *)p`) are unaligned reads
//   and writes, as x86 compilers emit them.
#![allow(
    non_snake_case,
    non_upper_case_globals,
    unused_assignments,
    unused_mut,
    unused_parens
)]
#![allow(unused_variables, dead_code, clippy::all)]

use crate::simd::aom_dsp__x86__intrapred_avx2::ptr_ops::*;
use crate::simd::aom_dsp__x86__quantize_x86::*;
use crate::simd::aom_dsp__x86__synonyms::*;
use crate::simd::aom_dsp__x86__synonyms_avx2::*;
use core::arch::x86_64::*;

#[inline]
#[target_feature(enable = "avx2")]
fn load_b_values_avx2_ref_body(
    (zbin, round, quant, dequant, shift, log_scale): (
        &mut __m256i,
        &mut __m256i,
        &mut __m256i,
        &mut __m256i,
        &mut __m256i,
        i32,
    ),
    _op0: impl Fn(isize) -> __m128i,
    _op1: impl Fn(isize) -> __m128i,
    _op2: impl Fn(isize) -> __m128i,
    _op3: impl Fn(isize) -> __m128i,
    _op4: impl Fn(isize) -> __m128i,
) {
    *zbin = _mm256_castsi128_si256(_op0(0_isize));
    *zbin = _mm256_permute4x64_epi64::<0x54>(*zbin);
    if log_scale > 0 {
        let rnd: __m256i = _mm256_set1_epi16((1 << (log_scale - 1)) as i16);
        *zbin = _mm256_add_epi16(*zbin, rnd);
        *zbin = _mm256_sra_epi16(*zbin, _mm_cvtsi32_si128(log_scale));
    }
    // Subtracting 1 here eliminates a _mm256_cmpeq_epi16() instruction when
    // calculating the zbin mask. (See quantize_b_logscale{0,1,2}_16)
    *zbin = _mm256_sub_epi16(*zbin, _mm256_set1_epi16(1));
    *round = _mm256_castsi128_si256(_op1(0_isize));
    *round = _mm256_permute4x64_epi64::<0x54>(*round);
    if log_scale > 0 {
        let rnd: __m256i = _mm256_set1_epi16((1 << (log_scale - 1)) as i16);
        *round = _mm256_add_epi16(*round, rnd);
        *round = _mm256_sra_epi16(*round, _mm_cvtsi32_si128(log_scale));
    }
    *quant = _mm256_castsi128_si256(_op2(0_isize));
    *quant = _mm256_permute4x64_epi64::<0x54>(*quant);
    *dequant = _mm256_castsi128_si256(_op3(0_isize));
    *dequant = _mm256_permute4x64_epi64::<0x54>(*dequant);
    *shift = _mm256_castsi128_si256(_op4(0_isize));
    *shift = _mm256_permute4x64_epi64::<0x54>(*shift);
}

#[inline]
#[target_feature(enable = "avx2")]
fn load_coefficients_avx2_body(_op0: impl Fn(isize) -> __m256i) -> __m256i {
    let coeff1: __m256i = _op0(0_isize);
    let coeff2: __m256i = _op0(8_isize * 4_isize);
    return _mm256_packs_epi32(coeff1, coeff2);
}

#[inline]
#[target_feature(enable = "avx2")]
pub unsafe fn load_coefficients_avx2(coeff_ptr: *const i32) -> __m256i {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`coeff_ptr`) are valid for the region and alignment accessed by `load_coefficients_avx2`.
    return load_coefficients_avx2_body(_rda_b(coeff_ptr));
}

#[inline]
#[target_feature(enable = "avx2")]
fn store_coefficients_avx2_body(coeff_vals: __m256i, _op0: impl Fn(isize, __m256i)) {
    let mut coeff_sign: __m256i = _mm256_srai_epi16::<{ 15 }>(coeff_vals);
    let mut coeff_vals_lo: __m256i = _mm256_unpacklo_epi16(coeff_vals, coeff_sign);
    let mut coeff_vals_hi: __m256i = _mm256_unpackhi_epi16(coeff_vals, coeff_sign);
    _op0(0_isize, coeff_vals_lo);
    _op0(8_isize * 4_isize, coeff_vals_hi);
}

#[inline]
#[target_feature(enable = "avx2")]
pub unsafe fn store_coefficients_avx2(coeff_vals: __m256i, coeff_ptr: *mut i32) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`coeff_ptr`) are valid for the region and alignment accessed by `store_coefficients_avx2`.
    store_coefficients_avx2_body(coeff_vals, _wra_b(coeff_ptr));
}

#[inline]
#[target_feature(enable = "avx2")]
fn quantize_b_logscale0_16_ref_body(
    (v_quant, v_dequant, v_round, v_zbin, v_quant_shift): (
        __m256i,
        __m256i,
        __m256i,
        __m256i,
        __m256i,
    ),
    _op0: impl Fn(isize) -> __m256i,
    _op1: impl Fn(isize, __m256i),
    _op2: impl Fn(isize, __m256i),
) -> __m256i {
    let v_coeff: __m256i = load_coefficients_avx2_body(&_op0);
    let v_abs_coeff: __m256i = _mm256_abs_epi16(v_coeff);
    let v_zbin_mask: __m256i = _mm256_cmpgt_epi16(v_abs_coeff, v_zbin);
    if _mm256_movemask_epi8(v_zbin_mask) == 0 {
        _op1(0_isize, _mm256_setzero_si256());
        _op2(0_isize, _mm256_setzero_si256());
        _op1(8_isize * 4_isize, _mm256_setzero_si256());
        _op2(8_isize * 4_isize, _mm256_setzero_si256());
        return _mm256_setzero_si256();
    }
    // tmp = v_zbin_mask ? (int64_t)abs_coeff + log_scaled_round : 0
    let v_tmp_rnd: __m256i = _mm256_and_si256(_mm256_adds_epi16(v_abs_coeff, v_round), v_zbin_mask);
    //  tmp32 = (int)(((((tmp * quant_ptr[rc != 0]) >> 16) + tmp) *
    //                 quant_shift_ptr[rc != 0]) >>
    //                (16 - log_scale + AOM_QM_BITS));
    let v_tmp32_a: __m256i = _mm256_mulhi_epi16(v_tmp_rnd, v_quant);
    let v_tmp32_b: __m256i = _mm256_add_epi16(v_tmp32_a, v_tmp_rnd);
    let v_tmp32: __m256i = _mm256_mulhi_epi16(v_tmp32_b, v_quant_shift);
    let v_nz_mask: __m256i = _mm256_cmpgt_epi16(v_tmp32, _mm256_setzero_si256());
    let v_qcoeff: __m256i = _mm256_sign_epi16(v_tmp32, v_coeff);
    let v_dqcoeff: __m256i = _mm256_mullo_epi16(v_qcoeff, v_dequant);
    store_coefficients_avx2_body(v_qcoeff, &_op1);
    store_coefficients_avx2_body(v_dqcoeff, &_op2);
    return v_nz_mask;
}

#[inline]
#[target_feature(enable = "avx2")]
fn get_max_lane_eob_body(
    (v_eobmax, v_mask): (__m256i, __m256i),
    _op0: impl Fn(isize) -> __m256i,
) -> __m256i {
    let v_iscan: __m256i = _op0(0_isize);
    let v_iscan_perm: __m256i = _mm256_permute4x64_epi64::<0xD8>(v_iscan);
    let v_iscan_plus1: __m256i = _mm256_sub_epi16(v_iscan_perm, v_mask);
    let v_nz_iscan: __m256i = _mm256_and_si256(v_iscan_plus1, v_mask);
    return _mm256_max_epi16(v_eobmax, v_nz_iscan);
}

#[inline]
#[target_feature(enable = "avx2")]
pub unsafe fn get_max_lane_eob(iscan: *const i16, v_eobmax: __m256i, v_mask: __m256i) -> __m256i {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`iscan`) are valid for the region and alignment accessed by `get_max_lane_eob`.
    return get_max_lane_eob_body((v_eobmax, v_mask), _rdu_b(iscan));
}

#[inline]
#[target_feature(enable = "avx2")]
pub fn accumulate_eob256(eob256: __m256i) -> i16 {
    let eob_lo: __m128i = _mm256_castsi256_si128(eob256);
    let eob_hi: __m128i = _mm256_extractf128_si256::<1>(eob256);
    let mut eob: __m128i = _mm_max_epi16(eob_lo, eob_hi);
    let mut eob_shuffled: __m128i = _mm_shuffle_epi32::<0xe>(eob);
    eob = _mm_max_epi16(eob, eob_shuffled);
    eob_shuffled = _mm_shufflelo_epi16::<0xe>(eob);
    eob = _mm_max_epi16(eob, eob_shuffled);
    eob_shuffled = _mm_shufflelo_epi16::<0x1>(eob);
    eob = _mm_max_epi16(eob, eob_shuffled);
    return _mm_extract_epi16::<1>(eob) as i16;
}

#[inline]
#[target_feature(enable = "avx2")]
fn aom_quantize_b_avx2_body<
    _F0: Fn(usize, isize, __m256i),
    _F1: Fn(isize) -> __m256i,
    _F2: Fn(isize) -> __m256i,
    _F3: Fn(isize, u16),
>(
    (_op6, _op5): (_F0, _F1),
    (_op8, _op9, n_coeffs): (_F2, _F3, isize),
    _op0: impl Fn(usize, isize) -> __m128i,
) {
    let mut coeff_ptr: isize = 0;
    let mut qcoeff_ptr: isize = 0;
    let mut dqcoeff_ptr: isize = 0;
    let mut iscan: isize = 0;
    let _ = 0_isize;
    let mut v_zbin: __m256i = _mm256_setzero_si256();
    let mut v_round: __m256i = _mm256_setzero_si256();
    let mut v_quant: __m256i = _mm256_setzero_si256();
    let mut v_dequant: __m256i = _mm256_setzero_si256();
    let mut v_quant_shift: __m256i = _mm256_setzero_si256();
    let mut v_eobmax: __m256i = _mm256_setzero_si256();
    load_b_values_avx2_ref_body(
        (
            &mut v_zbin,
            &mut v_round,
            &mut v_quant,
            &mut v_dequant,
            &mut v_quant_shift,
            0,
        ),
        |_r0| _op0(0, _r0),
        |_r0| _op0(1, _r0),
        |_r0| _op0(2, _r0),
        |_r0| _op0(3, _r0),
        |_r0| _op0(4, _r0),
    );
    // Do DC and first 15 AC.
    let mut v_nz_mask: __m256i = quantize_b_logscale0_16_ref_body(
        (v_quant, v_dequant, v_round, v_zbin, v_quant_shift),
        |o| _op5(((coeff_ptr) * 4_isize) + o),
        |o, v| _op6(0, ((qcoeff_ptr) * 4_isize) + o, v),
        |o, v| _op6(1, ((dqcoeff_ptr) * 4_isize) + o, v),
    );
    v_eobmax = get_max_lane_eob_body((v_eobmax, v_nz_mask), |o| _op8(((iscan) * 2_isize) + o));
    v_round = _mm256_unpackhi_epi64(v_round, v_round);
    v_quant = _mm256_unpackhi_epi64(v_quant, v_quant);
    v_dequant = _mm256_unpackhi_epi64(v_dequant, v_dequant);
    v_quant_shift = _mm256_unpackhi_epi64(v_quant_shift, v_quant_shift);
    v_zbin = _mm256_unpackhi_epi64(v_zbin, v_zbin);
    {
        let mut count: isize = n_coeffs - 16;
        while count > 0 {
            coeff_ptr = coeff_ptr + 16_isize;
            qcoeff_ptr = qcoeff_ptr + 16_isize;
            dqcoeff_ptr = dqcoeff_ptr + 16_isize;
            iscan = iscan + 16_isize;
            v_nz_mask = quantize_b_logscale0_16_ref_body(
                (v_quant, v_dequant, v_round, v_zbin, v_quant_shift),
                |o| _op5(((coeff_ptr) * 4_isize) + o),
                |o, v| _op6(0, ((qcoeff_ptr) * 4_isize) + o, v),
                |o, v| _op6(1, ((dqcoeff_ptr) * 4_isize) + o, v),
            );
            v_eobmax =
                get_max_lane_eob_body((v_eobmax, v_nz_mask), |o| _op8(((iscan) * 2_isize) + o));
            count -= 16;
        }
    }
    _op9(0_isize, accumulate_eob256(v_eobmax) as u16);
}

#[target_feature(enable = "avx2")]
pub unsafe extern "C-unwind" fn aom_quantize_b_avx2(
    mut coeff_ptr: *const i32,
    n_coeffs: isize,
    zbin_ptr: *const i16,
    round_ptr: *const i16,
    quant_ptr: *const i16,
    quant_shift_ptr: *const i16,
    mut qcoeff_ptr: *mut i32,
    mut dqcoeff_ptr: *mut i32,
    dequant_ptr: *const i16,
    eob_ptr: *mut u16,
    scan: *const i16,
    mut iscan: *const i16,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`coeff_ptr`, `zbin_ptr`, `round_ptr`, `quant_ptr`, `quant_shift_ptr`, `qcoeff_ptr`, `dqcoeff_ptr`, `dequant_ptr`, `eob_ptr`, `scan`, `iscan`) are valid for the region and alignment accessed by `aom_quantize_b_avx2`.
    aom_quantize_b_avx2_body(
        (_wra_bn([qcoeff_ptr, dqcoeff_ptr]), _rda_b(coeff_ptr)),
        (_rdu_b(iscan), _wr(eob_ptr), n_coeffs),
        _rda_bn([zbin_ptr, round_ptr, quant_ptr, dequant_ptr, quant_shift_ptr]),
    );
}

#[inline]
#[target_feature(enable = "avx2")]
fn quantize_b_logscale_16_ref_body(
    (v_quant, v_dequant, v_round, v_zbin, v_quant_shift, log_scale): (
        __m256i,
        __m256i,
        __m256i,
        __m256i,
        __m256i,
        i32,
    ),
    _op0: impl Fn(isize) -> __m256i,
    _op1: impl Fn(isize, __m256i),
    _op2: impl Fn(isize, __m256i),
) -> __m256i {
    let v_coeff: __m256i = load_coefficients_avx2_body(&_op0);
    let v_abs_coeff: __m256i = _mm256_abs_epi16(v_coeff);
    let v_zbin_mask: __m256i = _mm256_cmpgt_epi16(v_abs_coeff, v_zbin);
    if _mm256_movemask_epi8(v_zbin_mask) == 0 {
        _op1(0_isize, _mm256_setzero_si256());
        _op2(0_isize, _mm256_setzero_si256());
        _op1(8_isize * 4_isize, _mm256_setzero_si256());
        _op2(8_isize * 4_isize, _mm256_setzero_si256());
        return _mm256_setzero_si256();
    }
    // tmp = v_zbin_mask ? (int64_t)abs_coeff + log_scaled_round : 0
    let v_tmp_rnd: __m256i = _mm256_and_si256(_mm256_adds_epi16(v_abs_coeff, v_round), v_zbin_mask);
    //  tmp32 = (int)(((((tmp * quant_ptr[rc != 0]) >> 16) + tmp) *
    //                 quant_shift_ptr[rc != 0]) >>
    //                (16 - log_scale + AOM_QM_BITS));
    let v_tmp32_a: __m256i = _mm256_mulhi_epi16(v_tmp_rnd, v_quant);
    let v_tmp32_b: __m256i = _mm256_add_epi16(v_tmp32_a, v_tmp_rnd);
    let v_tmp32_hi: __m256i = _mm256_sll_epi16(
        _mm256_mulhi_epi16(v_tmp32_b, v_quant_shift),
        _mm_cvtsi32_si128(log_scale),
    );
    let v_tmp32_lo: __m256i = _mm256_srl_epi16(
        _mm256_mullo_epi16(v_tmp32_b, v_quant_shift),
        _mm_cvtsi32_si128(16 - log_scale),
    );
    let v_tmp32: __m256i = _mm256_or_si256(v_tmp32_hi, v_tmp32_lo);
    let v_dqcoeff_hi: __m256i = _mm256_sll_epi16(
        _mm256_mulhi_epi16(v_tmp32, v_dequant),
        _mm_cvtsi32_si128(16 - log_scale),
    );
    let v_dqcoeff_lo: __m256i = _mm256_srl_epi16(
        _mm256_mullo_epi16(v_tmp32, v_dequant),
        _mm_cvtsi32_si128(log_scale),
    );
    let v_dqcoeff: __m256i =
        _mm256_sign_epi16(_mm256_or_si256(v_dqcoeff_hi, v_dqcoeff_lo), v_coeff);
    let v_qcoeff: __m256i = _mm256_sign_epi16(v_tmp32, v_coeff);
    let v_nz_mask: __m256i = _mm256_cmpgt_epi16(v_tmp32, _mm256_setzero_si256());
    store_coefficients_avx2_body(v_qcoeff, &_op1);
    store_coefficients_avx2_body(v_dqcoeff, &_op2);
    return v_nz_mask;
}

#[inline]
#[target_feature(enable = "avx2")]
fn quantize_b_no_qmatrix_avx2_ref_body(
    (n_coeffs, eob_ptr, log_scale): (isize, &mut u16, i32),
    _op0: impl Fn(isize) -> __m128i,
    _op1: impl Fn(isize) -> __m128i,
    _op2: impl Fn(isize) -> __m128i,
    _op3: impl Fn(isize) -> __m128i,
    _op4: impl Fn(isize) -> __m128i,
    _op5: impl Fn(isize) -> __m256i,
    _op6: impl Fn(isize, __m256i),
    _op7: impl Fn(isize, __m256i),
    _op8: impl Fn(isize) -> __m256i,
) {
    let mut coeff_ptr: isize = 0;
    let mut qcoeff_ptr: isize = 0;
    let mut dqcoeff_ptr: isize = 0;
    let mut iscan: isize = 0;
    let mut v_zbin: __m256i = _mm256_setzero_si256();
    let mut v_round: __m256i = _mm256_setzero_si256();
    let mut v_quant: __m256i = _mm256_setzero_si256();
    let mut v_dequant: __m256i = _mm256_setzero_si256();
    let mut v_quant_shift: __m256i = _mm256_setzero_si256();
    let mut v_eobmax: __m256i = _mm256_setzero_si256();
    load_b_values_avx2_ref_body(
        (
            &mut v_zbin,
            &mut v_round,
            &mut v_quant,
            &mut v_dequant,
            &mut v_quant_shift,
            log_scale,
        ),
        &_op0,
        &_op1,
        &_op2,
        &_op3,
        &_op4,
    );
    // Do DC and first 15 AC.
    let mut v_nz_mask: __m256i = quantize_b_logscale_16_ref_body(
        (
            v_quant,
            v_dequant,
            v_round,
            v_zbin,
            v_quant_shift,
            log_scale,
        ),
        |o| _op5(((coeff_ptr) * 4_isize) + o),
        |o, v| _op6(((qcoeff_ptr) * 4_isize) + o, v),
        |o, v| _op7(((dqcoeff_ptr) * 4_isize) + o, v),
    );
    v_eobmax = get_max_lane_eob_body((v_eobmax, v_nz_mask), |o| _op8(((iscan) * 2_isize) + o));
    v_round = _mm256_unpackhi_epi64(v_round, v_round);
    v_quant = _mm256_unpackhi_epi64(v_quant, v_quant);
    v_dequant = _mm256_unpackhi_epi64(v_dequant, v_dequant);
    v_quant_shift = _mm256_unpackhi_epi64(v_quant_shift, v_quant_shift);
    v_zbin = _mm256_unpackhi_epi64(v_zbin, v_zbin);
    {
        let mut count: isize = n_coeffs - 16;
        while count > 0 {
            coeff_ptr = coeff_ptr + 16_isize;
            qcoeff_ptr = qcoeff_ptr + 16_isize;
            dqcoeff_ptr = dqcoeff_ptr + 16_isize;
            iscan = iscan + 16_isize;
            v_nz_mask = quantize_b_logscale_16_ref_body(
                (
                    v_quant,
                    v_dequant,
                    v_round,
                    v_zbin,
                    v_quant_shift,
                    log_scale,
                ),
                |o| _op5(((coeff_ptr) * 4_isize) + o),
                |o, v| _op6(((qcoeff_ptr) * 4_isize) + o, v),
                |o, v| _op7(((dqcoeff_ptr) * 4_isize) + o, v),
            );
            v_eobmax =
                get_max_lane_eob_body((v_eobmax, v_nz_mask), |o| _op8(((iscan) * 2_isize) + o));
            count -= 16;
        }
    }
    *eob_ptr = accumulate_eob256(v_eobmax) as u16;
}

#[inline]
#[target_feature(enable = "avx2")]
fn aom_quantize_b_32x32_avx2_body<
    _F0: Fn(usize, isize, __m256i),
    _F1: Fn(isize) -> __m256i,
    _F2: Fn(isize) -> __m256i,
    _F3: Fn(isize, u16),
>(
    (_op7, _op6): (_F0, _F1),
    (_op9, _op0, n_coeffs): (_F2, _F3, isize),
    _op1: impl Fn(usize, isize) -> __m128i,
) {
    let _ = 0_isize;
    {
        let mut _prw_9 = 0;
        quantize_b_no_qmatrix_avx2_ref_body(
            (n_coeffs, &mut _prw_9, 1),
            |_r0| _op1(0, _r0),
            |_r0| _op1(1, _r0),
            |_r0| _op1(2, _r0),
            |_r0| _op1(3, _r0),
            |_r0| _op1(4, _r0),
            &_op6,
            |_r0, _r1| _op7(0, _r0, _r1),
            |_r0, _r1| _op7(1, _r0, _r1),
            &_op9,
        );
        _op0(0_isize, _prw_9);
    };
}

#[target_feature(enable = "avx2")]
pub unsafe extern "C-unwind" fn aom_quantize_b_32x32_avx2(
    coeff_ptr: *const i32,
    n_coeffs: isize,
    zbin_ptr: *const i16,
    round_ptr: *const i16,
    quant_ptr: *const i16,
    quant_shift_ptr: *const i16,
    qcoeff_ptr: *mut i32,
    dqcoeff_ptr: *mut i32,
    dequant_ptr: *const i16,
    eob_ptr: *mut u16,
    scan: *const i16,
    iscan: *const i16,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`coeff_ptr`, `zbin_ptr`, `round_ptr`, `quant_ptr`, `quant_shift_ptr`, `qcoeff_ptr`, `dqcoeff_ptr`, `dequant_ptr`, `eob_ptr`, `scan`, `iscan`) are valid for the region and alignment accessed by `aom_quantize_b_32x32_avx2`.
    aom_quantize_b_32x32_avx2_body(
        (_wra_bn([qcoeff_ptr, dqcoeff_ptr]), _rda_b(coeff_ptr)),
        (_rdu_b(iscan), _wr(eob_ptr), n_coeffs),
        _rda_bn([zbin_ptr, round_ptr, quant_ptr, dequant_ptr, quant_shift_ptr]),
    );
}

#[inline]
#[target_feature(enable = "avx2")]
fn aom_quantize_b_64x64_avx2_body<
    _F0: Fn(usize, isize, __m256i),
    _F1: Fn(isize) -> __m256i,
    _F2: Fn(isize) -> __m256i,
    _F3: Fn(isize, u16),
>(
    (_op7, _op6): (_F0, _F1),
    (_op9, _op0, n_coeffs): (_F2, _F3, isize),
    _op1: impl Fn(usize, isize) -> __m128i,
) {
    let _ = 0_isize;
    {
        let mut _prw_9 = 0;
        quantize_b_no_qmatrix_avx2_ref_body(
            (n_coeffs, &mut _prw_9, 2),
            |_r0| _op1(0, _r0),
            |_r0| _op1(1, _r0),
            |_r0| _op1(2, _r0),
            |_r0| _op1(3, _r0),
            |_r0| _op1(4, _r0),
            &_op6,
            |_r0, _r1| _op7(0, _r0, _r1),
            |_r0, _r1| _op7(1, _r0, _r1),
            &_op9,
        );
        _op0(0_isize, _prw_9);
    };
}

#[target_feature(enable = "avx2")]
pub unsafe extern "C-unwind" fn aom_quantize_b_64x64_avx2(
    coeff_ptr: *const i32,
    n_coeffs: isize,
    zbin_ptr: *const i16,
    round_ptr: *const i16,
    quant_ptr: *const i16,
    quant_shift_ptr: *const i16,
    qcoeff_ptr: *mut i32,
    dqcoeff_ptr: *mut i32,
    dequant_ptr: *const i16,
    eob_ptr: *mut u16,
    scan: *const i16,
    iscan: *const i16,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`coeff_ptr`, `zbin_ptr`, `round_ptr`, `quant_ptr`, `quant_shift_ptr`, `qcoeff_ptr`, `dqcoeff_ptr`, `dequant_ptr`, `eob_ptr`, `scan`, `iscan`) are valid for the region and alignment accessed by `aom_quantize_b_64x64_avx2`.
    aom_quantize_b_64x64_avx2_body(
        (_wra_bn([qcoeff_ptr, dqcoeff_ptr]), _rda_b(coeff_ptr)),
        (_rdu_b(iscan), _wr(eob_ptr), n_coeffs),
        _rda_bn([zbin_ptr, round_ptr, quant_ptr, dequant_ptr, quant_shift_ptr]),
    );
}
