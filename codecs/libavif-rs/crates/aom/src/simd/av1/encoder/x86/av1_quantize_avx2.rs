/*
 * Copyright (c) 2017, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

// Translated from upstream/aom/av1/encoder/x86/av1_quantize_avx2.c (ADR 0056, ADR 0058).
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
use crate::simd::aom_dsp__x86__quantize_avx2::{
    accumulate_eob256, get_max_lane_eob, load_coefficients_avx2, store_coefficients_avx2,
};
use crate::simd::aom_dsp__x86__quantize_x86::*;
use crate::simd::aom_dsp__x86__synonyms::*;
use crate::simd::aom_dsp__x86__synonyms_avx2::*;
use core::arch::x86_64::*;

// stdint.h
const INT16_MAX: i32 = 0x7fff;

#[inline]
#[target_feature(enable = "avx2")]
fn write_zero_body(_op0: impl Fn(isize, __m256i)) {
    let zero: __m256i = _mm256_setzero_si256();
    _op0(0_isize, zero);
    _op0(32_isize, zero);
}

#[inline]
#[target_feature(enable = "avx2")]
fn init_one_qp_core(p: __m128i, qp: &mut __m256i) {
    let ac: __m128i = _mm_unpackhi_epi64(p, p);
    *qp = _mm256_insertf128_si256::<1>(_mm256_castsi128_si256(p), ac);
}

#[inline]
#[target_feature(enable = "avx2")]
fn init_qp_ref_body(
    (log_scale, thr, qp): (i32, &mut __m256i, &mut [__m256i; 3]),
    _op0: impl Fn(isize) -> __m128i,
    _op1: impl Fn(isize) -> __m128i,
    _op2: impl Fn(isize) -> __m128i,
) {
    let mut round: __m128i = _op0(0_isize);
    let quant: __m128i = _op1(0_isize);
    let dequant: __m128i = _op2(0_isize);
    if log_scale > 0 {
        let rnd: __m128i = _mm_set1_epi16(((1 as i32) << (log_scale - 1)) as i16);
        round = _mm_add_epi16(round, rnd);
        round = _mm_sra_epi16(round, _mm_cvtsi32_si128(log_scale));
    }
    init_one_qp_core(round, &mut qp[0]);
    init_one_qp_core(quant, &mut qp[1]);
    if log_scale == 1 {
        qp[1] = _mm256_sll_epi16(qp[1], _mm_cvtsi32_si128(log_scale));
    }
    init_one_qp_core(dequant, &mut qp[2]);
    *thr = _mm256_sra_epi16(qp[2], _mm_cvtsi32_si128(1 + log_scale));
    // Subtracting 1 here eliminates a _mm256_cmpeq_epi16() instruction when
    // calculating the zbin mask.
    *thr = _mm256_sub_epi16(*thr, _mm256_set1_epi16(1));
}

#[inline]
#[target_feature(enable = "avx2")]
fn init_qp_simd_1(
    dequant: __m128i,
    log_scale: i32,
    qp: &mut [__m256i; 3],
    quant: __m128i,
    round_out: &mut __m128i,
    thr: &mut __m256i,
) {
    let mut round: __m128i = *round_out;
    if log_scale > 0 {
        let rnd: __m128i = _mm_set1_epi16(((1 as i32) << (log_scale - 1)) as i16);
        round = _mm_add_epi16(round, rnd);
        round = _mm_sra_epi16(round, _mm_cvtsi32_si128(log_scale));
    }
    init_one_qp_core(round, &mut qp[0]);
    init_one_qp_core(quant, &mut qp[1]);
    if log_scale == 1 {
        qp[1] = _mm256_sll_epi16(qp[1], _mm_cvtsi32_si128(log_scale));
    }
    init_one_qp_core(dequant, &mut qp[2]);
    *thr = _mm256_sra_epi16(qp[2], _mm_cvtsi32_si128(1 + log_scale));
    // Subtracting 1 here eliminates a _mm256_cmpeq_epi16() instruction when
    // calculating the zbin mask.
    *thr = _mm256_sub_epi16(*thr, _mm256_set1_epi16(1));
    *round_out = round;
}

#[inline]
#[target_feature(enable = "avx2")]
fn update_qp_core(thr: &mut __m256i, qp: &mut [__m256i; 3]) {
    qp[0] = _mm256_permute2x128_si256::<0x11>(qp[0], qp[0]);
    qp[1] = _mm256_permute2x128_si256::<0x11>(qp[1], qp[1]);
    qp[2] = _mm256_permute2x128_si256::<0x11>(qp[2], qp[2]);
    *thr = _mm256_permute2x128_si256::<0x11>(*thr, *thr);
}

#[inline]
#[target_feature(enable = "avx2")]
fn quant_gather_eob(eob: __m256i) -> u16 {
    let eob_lo: __m128i = _mm256_castsi256_si128(eob);
    let eob_hi: __m128i = _mm256_extractf128_si256::<1>(eob);
    let mut eob_s: __m128i = _mm_max_epi16(eob_lo, eob_hi);
    eob_s = _mm_subs_epu16(_mm_set1_epi16(INT16_MAX as i16), eob_s);
    eob_s = _mm_minpos_epu16(eob_s);
    return (INT16_MAX - _mm_extract_epi16::<0>(eob_s)) as u16;
}

#[inline]
#[target_feature(enable = "avx2")]
fn quantize_lp_16_first_ref_body(
    (round256, quant256, dequant256, eob): (__m256i, __m256i, __m256i, &mut __m256i),
    _op0: impl Fn(isize) -> __m256i,
    _op1: impl Fn(isize, __m256i),
    _op2: impl Fn(isize, __m256i),
    _op3: impl Fn(isize) -> __m256i,
) {
    let coeff: __m256i = _op0(0_isize);
    let abs_coeff: __m256i = _mm256_abs_epi16(coeff);
    let tmp_rnd: __m256i = _mm256_adds_epi16(abs_coeff, round256);
    let abs_qcoeff: __m256i = _mm256_mulhi_epi16(tmp_rnd, quant256);
    let qcoeff: __m256i = _mm256_sign_epi16(abs_qcoeff, coeff);
    let dqcoeff: __m256i = _mm256_mullo_epi16(qcoeff, dequant256);
    let nz_mask: __m256i = _mm256_cmpgt_epi16(abs_qcoeff, _mm256_setzero_si256());
    _op1(0_isize, qcoeff);
    _op2(0_isize, dqcoeff);
    let iscan: __m256i = _op3(0_isize);
    let iscan_plus1: __m256i = _mm256_sub_epi16(iscan, nz_mask);
    let nz_iscan: __m256i = _mm256_and_si256(iscan_plus1, nz_mask);
    *eob = _mm256_max_epi16(*eob, nz_iscan);
}

#[inline]
#[target_feature(enable = "avx2")]
fn quantize_lp_16_first_simd_1(_in256: [__m256i; 4], _esc256: &mut [__m256i; 3]) {
    let [coeff, dequant256, quant256, round256] = _in256;
    let abs_coeff: __m256i = _mm256_abs_epi16(coeff);
    let tmp_rnd: __m256i = _mm256_adds_epi16(abs_coeff, round256);
    let abs_qcoeff: __m256i = _mm256_mulhi_epi16(tmp_rnd, quant256);
    let qcoeff: __m256i = _mm256_sign_epi16(abs_qcoeff, coeff);
    let dqcoeff: __m256i = _mm256_mullo_epi16(qcoeff, dequant256);
    let nz_mask: __m256i = _mm256_cmpgt_epi16(abs_qcoeff, _mm256_setzero_si256());
    *_esc256 = [qcoeff, dqcoeff, nz_mask];
}

#[inline]
#[target_feature(enable = "avx2")]
fn quantize_lp_16_first_simd_2(eob: &mut __m256i, iscan: __m256i, nz_mask: __m256i) {
    let iscan_plus1: __m256i = _mm256_sub_epi16(iscan, nz_mask);
    let nz_iscan: __m256i = _mm256_and_si256(iscan_plus1, nz_mask);
    *eob = _mm256_max_epi16(*eob, nz_iscan);
}

#[inline]
#[target_feature(enable = "avx2")]
fn quantize_lp_16_ref_body(
    (n_coeffs, round256, quant256, dequant256, eob): (
        isize,
        __m256i,
        __m256i,
        __m256i,
        &mut __m256i,
    ),
    _op0: impl Fn(isize) -> __m256i,
    _op1: impl Fn(isize, __m256i),
    _op2: impl Fn(isize, __m256i),
    _op3: impl Fn(isize) -> __m256i,
) {
    let coeff: __m256i = _op0((n_coeffs) * 2_isize);
    let abs_coeff: __m256i = _mm256_abs_epi16(coeff);
    let tmp_rnd: __m256i = _mm256_adds_epi16(abs_coeff, round256);
    let abs_qcoeff: __m256i = _mm256_mulhi_epi16(tmp_rnd, quant256);
    let qcoeff: __m256i = _mm256_sign_epi16(abs_qcoeff, coeff);
    let dqcoeff: __m256i = _mm256_mullo_epi16(qcoeff, dequant256);
    let nz_mask: __m256i = _mm256_cmpgt_epi16(abs_qcoeff, _mm256_setzero_si256());
    _op1((n_coeffs) * 2_isize, qcoeff);
    _op2((n_coeffs) * 2_isize, dqcoeff);
    let iscan: __m256i = _op3((n_coeffs) * 2_isize);
    let iscan_plus1: __m256i = _mm256_sub_epi16(iscan, nz_mask);
    let nz_iscan: __m256i = _mm256_and_si256(iscan_plus1, nz_mask);
    *eob = _mm256_max_epi16(*eob, nz_iscan);
}

#[inline]
#[target_feature(enable = "avx2")]
fn av1_quantize_lp_avx2_body<
    _F0: Fn(usize, isize) -> __m128i,
    _F1: Fn(usize, isize, __m256i),
    _F2: Fn(isize, u16),
>(
    (_op0, n_coeffs): (_F0, isize),
    (_op4, _op7): (_F1, _F2),
    _op3: impl Fn(usize, isize) -> __m256i,
) {
    let _ = 0_isize;
    let mut eob256: __m256i = _mm256_setzero_si256();
    // Setup global values.
    let mut round256: __m256i = _mm256_castsi128_si256(_op0(0, 0_isize));
    let mut quant256: __m256i = _mm256_castsi128_si256(_op0(1, 0_isize));
    let mut dequant256: __m256i = _mm256_castsi128_si256(_op0(2, 0_isize));
    // Populate upper AC values.
    round256 = _mm256_permute4x64_epi64::<0x54>(round256);
    quant256 = _mm256_permute4x64_epi64::<0x54>(quant256);
    dequant256 = _mm256_permute4x64_epi64::<0x54>(dequant256);
    // Process DC and the first 15 AC coeffs.
    quantize_lp_16_first_ref_body(
        (round256, quant256, dequant256, &mut eob256),
        |_r0| _op3(0, _r0),
        |_r0, _r1| _op4(0, _r0, _r1),
        |_r0, _r1| _op4(1, _r0, _r1),
        |_r0| _op3(1, _r0),
    );
    if n_coeffs > 16 {
        // Overwrite the DC constants with AC constants
        dequant256 = _mm256_permute2x128_si256::<0x31>(dequant256, dequant256);
        quant256 = _mm256_permute2x128_si256::<0x31>(quant256, quant256);
        round256 = _mm256_permute2x128_si256::<0x31>(round256, round256);
        // AC only loop.
        for idx in (16..n_coeffs as i32).step_by(16) {
            quantize_lp_16_ref_body(
                (idx as isize, round256, quant256, dequant256, &mut eob256),
                |_r0| _op3(0, _r0),
                |_r0, _r1| _op4(0, _r0, _r1),
                |_r0, _r1| _op4(1, _r0, _r1),
                |_r0| _op3(1, _r0),
            );
        }
    }
    _op7(0_isize, accumulate_eob256(eob256) as u16);
}

#[target_feature(enable = "avx2")]
pub unsafe extern "C-unwind" fn av1_quantize_lp_avx2(
    coeff_ptr: *const i16,
    n_coeffs: isize,
    round_ptr: *const i16,
    quant_ptr: *const i16,
    qcoeff_ptr: *mut i16,
    dqcoeff_ptr: *mut i16,
    dequant_ptr: *const i16,
    eob_ptr: *mut u16,
    scan: *const i16,
    iscan: *const i16,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`coeff_ptr`, `round_ptr`, `quant_ptr`, `qcoeff_ptr`, `dqcoeff_ptr`, `dequant_ptr`, `eob_ptr`, `scan`, `iscan`) are valid for the region and alignment accessed by `av1_quantize_lp_avx2`.
    av1_quantize_lp_avx2_body(
        (_rda_bn([round_ptr, quant_ptr, dequant_ptr]), n_coeffs),
        (_wru_bn([qcoeff_ptr, dqcoeff_ptr]), _wr(eob_ptr)),
        _rdu_bn([coeff_ptr, iscan]),
    );
}

#[inline]
#[target_feature(enable = "avx2")]
fn quantize_fp_16_ref_body(
    (thr, eob): (__m256i, &mut __m256i),
    _op0: impl Fn(isize) -> __m256i,
    _op1: impl Fn(isize) -> __m256i,
    _op2: impl Fn(__m256i, isize),
    _op3: impl Fn(__m256i, isize),
    _op4: impl Fn(isize, __m256i, __m256i) -> __m256i,
    _op5: impl Fn(isize, __m256i),
    _op6: impl Fn(isize, __m256i),
) {
    let coeff: __m256i = _op0(0_isize);
    let abs_coeff: __m256i = _mm256_abs_epi16(coeff);
    let mask: __m256i = _mm256_cmpgt_epi16(abs_coeff, thr);
    let nzflag: i32 = _mm256_movemask_epi8(mask);
    if nzflag != 0 {
        let tmp_rnd: __m256i = _mm256_adds_epi16(abs_coeff, _op1(0_isize));
        let abs_q: __m256i = _mm256_mulhi_epi16(tmp_rnd, _op1(1_isize));
        let q: __m256i = _mm256_sign_epi16(abs_q, coeff);
        let dq: __m256i = _mm256_mullo_epi16(q, _op1(2_isize));
        let nz_mask: __m256i = _mm256_cmpgt_epi16(abs_q, _mm256_setzero_si256());
        _op2(q, 0_isize);
        _op3(dq, 0_isize);
        *eob = _op4(0_isize, *eob, nz_mask);
    } else {
        write_zero_body(&_op5);
        write_zero_body(&_op6);
    }
}

#[inline]
#[target_feature(enable = "avx2")]
fn av1_quantize_fp_avx2_body<
    _F0: Fn(usize, isize) -> __m128i,
    _F1: Fn(usize, isize, __m256i),
    _F2: Fn(isize, u16),
>(
    (_op0, mut n_coeffs): (_F0, isize),
    (_op7, _op9): (_F1, _F2),
    _op3: impl Fn(isize) -> __m256i,
    _op4: impl Fn(usize, __m256i, isize),
    _op6: impl Fn(isize, __m256i, __m256i) -> __m256i,
) {
    let mut coeff_ptr: isize = 0;
    let mut qcoeff_ptr: isize = 0;
    let mut dqcoeff_ptr: isize = 0;
    let mut iscan_ptr: isize = 0;
    let _ = 0_isize;
    let _ = 0_isize;
    let _ = 0_isize;
    let log_scale: i32 = 0;
    let step: i32 = 16;
    let mut qp: [__m256i; 3] = [_mm256_setzero_si256(); 3];
    let mut thr: __m256i = _mm256_setzero_si256();
    let mut eob: __m256i = _mm256_setzero_si256();
    init_qp_ref_body(
        (log_scale, &mut thr, &mut qp),
        |_r0| _op0(0, _r0),
        |_r0| _op0(1, _r0),
        |_r0| _op0(2, _r0),
    );
    quantize_fp_16_ref_body(
        (thr, &mut eob),
        |o0| _op3((coeff_ptr) + o0),
        |o: isize| qp[o as usize],
        |a0, o1| _op4(0, a0, (qcoeff_ptr) + o1),
        |a0, o1| _op4(1, a0, (dqcoeff_ptr) + o1),
        |o0, a1, a2| _op6((iscan_ptr) + o0, a1, a2),
        |o, v| _op7(0, ((qcoeff_ptr) * 4_isize) + o, v),
        |o, v| _op7(1, ((dqcoeff_ptr) * 4_isize) + o, v),
    );
    coeff_ptr = coeff_ptr + (step as isize);
    qcoeff_ptr = qcoeff_ptr + (step as isize);
    dqcoeff_ptr = dqcoeff_ptr + (step as isize);
    iscan_ptr = iscan_ptr + (step as isize);
    n_coeffs -= step as isize;
    update_qp_core(&mut thr, &mut qp);
    while n_coeffs > 0 {
        quantize_fp_16_ref_body(
            (thr, &mut eob),
            |o0| _op3((coeff_ptr) + o0),
            |o: isize| qp[o as usize],
            |a0, o1| _op4(0, a0, (qcoeff_ptr) + o1),
            |a0, o1| _op4(1, a0, (dqcoeff_ptr) + o1),
            |o0, a1, a2| _op6((iscan_ptr) + o0, a1, a2),
            |o, v| _op7(0, ((qcoeff_ptr) * 4_isize) + o, v),
            |o, v| _op7(1, ((dqcoeff_ptr) * 4_isize) + o, v),
        );
        coeff_ptr = coeff_ptr + (step as isize);
        qcoeff_ptr = qcoeff_ptr + (step as isize);
        dqcoeff_ptr = dqcoeff_ptr + (step as isize);
        iscan_ptr = iscan_ptr + (step as isize);
        n_coeffs -= step as isize;
    }
    _op9(0_isize, quant_gather_eob(eob));
}

#[target_feature(enable = "avx2")]
pub unsafe extern "C-unwind" fn av1_quantize_fp_avx2(
    mut coeff_ptr: *const i32,
    mut n_coeffs: isize,
    zbin_ptr: *const i16,
    round_ptr: *const i16,
    quant_ptr: *const i16,
    quant_shift_ptr: *const i16,
    mut qcoeff_ptr: *mut i32,
    mut dqcoeff_ptr: *mut i32,
    dequant_ptr: *const i16,
    eob_ptr: *mut u16,
    scan_ptr: *const i16,
    mut iscan_ptr: *const i16,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`coeff_ptr`, `zbin_ptr`, `round_ptr`, `quant_ptr`, `quant_shift_ptr`, `qcoeff_ptr`, `dqcoeff_ptr`, `dequant_ptr`, `eob_ptr`, `scan_ptr`, `iscan_ptr`) are valid for the region and alignment accessed by `av1_quantize_fp_avx2`.
    av1_quantize_fp_avx2_body(
        (_rdu_bn([round_ptr, quant_ptr, dequant_ptr]), n_coeffs),
        (_wru_bn([qcoeff_ptr, dqcoeff_ptr]), _wr(eob_ptr)),
        |o0| unsafe { load_coefficients_avx2(coeff_ptr.offset(o0)) },
        |i: usize, a0, o1| unsafe {
            store_coefficients_avx2(a0, [qcoeff_ptr, dqcoeff_ptr][i].offset(o1))
        },
        |o0, a1, a2| unsafe { get_max_lane_eob(iscan_ptr.offset(o0), a1, a2) },
    );
}

#[inline]
#[target_feature(enable = "avx2")]
fn quantize_fp_32x32_ref_body(
    (thr, eob): (__m256i, &mut __m256i),
    _op0: impl Fn(isize) -> __m256i,
    _op1: impl Fn(isize) -> __m256i,
    _op2: impl Fn(__m256i, isize),
    _op3: impl Fn(__m256i, isize),
    _op4: impl Fn(isize, __m256i, __m256i) -> __m256i,
    _op5: impl Fn(isize, __m256i),
    _op6: impl Fn(isize, __m256i),
) {
    let coeff: __m256i = _op0(0_isize);
    let abs_coeff: __m256i = _mm256_abs_epi16(coeff);
    let mask: __m256i = _mm256_cmpgt_epi16(abs_coeff, thr);
    let nzflag: i32 = _mm256_movemask_epi8(mask);
    if nzflag != 0 {
        let tmp_rnd: __m256i = _mm256_adds_epi16(abs_coeff, _op1(0_isize));
        let abs_q: __m256i = _mm256_mulhi_epu16(tmp_rnd, _op1(1_isize));
        let q: __m256i = _mm256_sign_epi16(abs_q, coeff);
        let abs_dq: __m256i = _mm256_srli_epi16::<{ 1 }>(_mm256_mullo_epi16(abs_q, _op1(2_isize)));
        let nz_mask: __m256i = _mm256_cmpgt_epi16(abs_q, _mm256_setzero_si256());
        let dq: __m256i = _mm256_sign_epi16(abs_dq, coeff);
        _op2(q, 0_isize);
        _op3(dq, 0_isize);
        *eob = _op4(0_isize, *eob, nz_mask);
    } else {
        write_zero_body(&_op5);
        write_zero_body(&_op6);
    }
}

#[inline]
#[target_feature(enable = "avx2")]
fn av1_quantize_fp_32x32_avx2_body<
    _F0: Fn(usize, isize) -> __m128i,
    _F1: Fn(usize, isize, __m256i),
    _F2: Fn(isize, u16),
>(
    (_op0, mut n_coeffs): (_F0, isize),
    (_op7, _op9): (_F1, _F2),
    _op3: impl Fn(isize) -> __m256i,
    _op4: impl Fn(usize, __m256i, isize),
    _op6: impl Fn(isize, __m256i, __m256i) -> __m256i,
) {
    let mut coeff_ptr: isize = 0;
    let mut qcoeff_ptr: isize = 0;
    let mut dqcoeff_ptr: isize = 0;
    let mut iscan_ptr: isize = 0;
    let _ = 0_isize;
    let _ = 0_isize;
    let _ = 0_isize;
    let log_scale: i32 = 1;
    let step: u32 = 16;
    let mut qp: [__m256i; 3] = [_mm256_setzero_si256(); 3];
    let mut thr: __m256i = _mm256_setzero_si256();
    let mut eob: __m256i = _mm256_setzero_si256();
    init_qp_ref_body(
        (log_scale, &mut thr, &mut qp),
        |_r0| _op0(0, _r0),
        |_r0| _op0(1, _r0),
        |_r0| _op0(2, _r0),
    );
    quantize_fp_32x32_ref_body(
        (thr, &mut eob),
        |o0| _op3((coeff_ptr) + o0),
        |o: isize| qp[o as usize],
        |a0, o1| _op4(0, a0, (qcoeff_ptr) + o1),
        |a0, o1| _op4(1, a0, (dqcoeff_ptr) + o1),
        |o0, a1, a2| _op6((iscan_ptr) + o0, a1, a2),
        |o, v| _op7(0, ((qcoeff_ptr) * 4_isize) + o, v),
        |o, v| _op7(1, ((dqcoeff_ptr) * 4_isize) + o, v),
    );
    coeff_ptr = coeff_ptr + (step as isize);
    qcoeff_ptr = qcoeff_ptr + (step as isize);
    dqcoeff_ptr = dqcoeff_ptr + (step as isize);
    iscan_ptr = iscan_ptr + (step as isize);
    n_coeffs -= step as isize;
    update_qp_core(&mut thr, &mut qp);
    while n_coeffs > 0 {
        quantize_fp_32x32_ref_body(
            (thr, &mut eob),
            |o0| _op3((coeff_ptr) + o0),
            |o: isize| qp[o as usize],
            |a0, o1| _op4(0, a0, (qcoeff_ptr) + o1),
            |a0, o1| _op4(1, a0, (dqcoeff_ptr) + o1),
            |o0, a1, a2| _op6((iscan_ptr) + o0, a1, a2),
            |o, v| _op7(0, ((qcoeff_ptr) * 4_isize) + o, v),
            |o, v| _op7(1, ((dqcoeff_ptr) * 4_isize) + o, v),
        );
        coeff_ptr = coeff_ptr + (step as isize);
        qcoeff_ptr = qcoeff_ptr + (step as isize);
        dqcoeff_ptr = dqcoeff_ptr + (step as isize);
        iscan_ptr = iscan_ptr + (step as isize);
        n_coeffs -= step as isize;
    }
    _op9(0_isize, quant_gather_eob(eob));
}

#[target_feature(enable = "avx2")]
pub unsafe extern "C-unwind" fn av1_quantize_fp_32x32_avx2(
    mut coeff_ptr: *const i32,
    mut n_coeffs: isize,
    zbin_ptr: *const i16,
    round_ptr: *const i16,
    quant_ptr: *const i16,
    quant_shift_ptr: *const i16,
    mut qcoeff_ptr: *mut i32,
    mut dqcoeff_ptr: *mut i32,
    dequant_ptr: *const i16,
    eob_ptr: *mut u16,
    scan_ptr: *const i16,
    mut iscan_ptr: *const i16,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`coeff_ptr`, `zbin_ptr`, `round_ptr`, `quant_ptr`, `quant_shift_ptr`, `qcoeff_ptr`, `dqcoeff_ptr`, `dequant_ptr`, `eob_ptr`, `scan_ptr`, `iscan_ptr`) are valid for the region and alignment accessed by `av1_quantize_fp_32x32_avx2`.
    av1_quantize_fp_32x32_avx2_body(
        (_rdu_bn([round_ptr, quant_ptr, dequant_ptr]), n_coeffs),
        (_wru_bn([qcoeff_ptr, dqcoeff_ptr]), _wr(eob_ptr)),
        |o0| unsafe { load_coefficients_avx2(coeff_ptr.offset(o0)) },
        |i: usize, a0, o1| unsafe {
            store_coefficients_avx2(a0, [qcoeff_ptr, dqcoeff_ptr][i].offset(o1))
        },
        |o0, a1, a2| unsafe { get_max_lane_eob(iscan_ptr.offset(o0), a1, a2) },
    );
}

#[inline]
#[target_feature(enable = "avx2")]
fn quantize_fp_64x64_ref_body(
    (thr, eob): (__m256i, &mut __m256i),
    _op0: impl Fn(isize) -> __m256i,
    _op1: impl Fn(isize) -> __m256i,
    _op2: impl Fn(__m256i, isize),
    _op3: impl Fn(__m256i, isize),
    _op4: impl Fn(isize, __m256i, __m256i) -> __m256i,
    _op5: impl Fn(isize, __m256i),
    _op6: impl Fn(isize, __m256i),
) {
    let coeff: __m256i = _op0(0_isize);
    let abs_coeff: __m256i = _mm256_abs_epi16(coeff);
    let mask: __m256i = _mm256_cmpgt_epi16(abs_coeff, thr);
    let nzflag: i32 = _mm256_movemask_epi8(mask);
    if nzflag != 0 {
        let tmp_rnd: __m256i = _mm256_and_si256(_mm256_adds_epi16(abs_coeff, _op1(0_isize)), mask);
        let qh: __m256i = _mm256_slli_epi16::<{ 2 }>(_mm256_mulhi_epi16(tmp_rnd, _op1(1_isize)));
        let ql: __m256i = _mm256_srli_epi16::<{ 14 }>(_mm256_mullo_epi16(tmp_rnd, _op1(1_isize)));
        let abs_q: __m256i = _mm256_or_si256(qh, ql);
        let dqh: __m256i = _mm256_slli_epi16::<{ 14 }>(_mm256_mulhi_epi16(abs_q, _op1(2_isize)));
        let dql: __m256i = _mm256_srli_epi16::<{ 2 }>(_mm256_mullo_epi16(abs_q, _op1(2_isize)));
        let abs_dq: __m256i = _mm256_or_si256(dqh, dql);
        let q: __m256i = _mm256_sign_epi16(abs_q, coeff);
        let dq: __m256i = _mm256_sign_epi16(abs_dq, coeff);
        // Check the signed q/dq value here instead of the absolute value. When
        // dequant equals 4, the dequant threshold (*thr) becomes 0 after being
        // scaled down by (1 + log_scale). See init_qp(). When *thr is 0 and the
        // abs_coeff is 0, the nzflag will be set. As a result, the eob will be
        // incorrectly calculated. The psign instruction corrects the error by
        // zeroing out q/dq if coeff is zero.
        let z_mask: __m256i = _mm256_cmpeq_epi16(dq, _mm256_setzero_si256());
        let nz_mask: __m256i = _mm256_cmpeq_epi16(z_mask, _mm256_setzero_si256());
        _op2(q, 0_isize);
        _op3(dq, 0_isize);
        *eob = _op4(0_isize, *eob, nz_mask);
    } else {
        write_zero_body(&_op5);
        write_zero_body(&_op6);
    }
}

#[inline]
#[target_feature(enable = "avx2")]
fn av1_quantize_fp_64x64_avx2_body<
    _F0: Fn(usize, isize) -> __m128i,
    _F1: Fn(usize, isize, __m256i),
    _F2: Fn(isize, u16),
>(
    (_op0, mut n_coeffs): (_F0, isize),
    (_op7, _op9): (_F1, _F2),
    _op3: impl Fn(isize) -> __m256i,
    _op4: impl Fn(usize, __m256i, isize),
    _op6: impl Fn(isize, __m256i, __m256i) -> __m256i,
) {
    let mut coeff_ptr: isize = 0;
    let mut qcoeff_ptr: isize = 0;
    let mut dqcoeff_ptr: isize = 0;
    let mut iscan_ptr: isize = 0;
    let _ = 0_isize;
    let _ = 0_isize;
    let _ = 0_isize;
    let log_scale: i32 = 2;
    let step: u32 = 16;
    let mut qp: [__m256i; 3] = [_mm256_setzero_si256(); 3];
    let mut thr: __m256i = _mm256_setzero_si256();
    let mut eob: __m256i = _mm256_setzero_si256();
    init_qp_ref_body(
        (log_scale, &mut thr, &mut qp),
        |_r0| _op0(0, _r0),
        |_r0| _op0(1, _r0),
        |_r0| _op0(2, _r0),
    );
    quantize_fp_64x64_ref_body(
        (thr, &mut eob),
        |o0| _op3((coeff_ptr) + o0),
        |o: isize| qp[o as usize],
        |a0, o1| _op4(0, a0, (qcoeff_ptr) + o1),
        |a0, o1| _op4(1, a0, (dqcoeff_ptr) + o1),
        |o0, a1, a2| _op6((iscan_ptr) + o0, a1, a2),
        |o, v| _op7(0, ((qcoeff_ptr) * 4_isize) + o, v),
        |o, v| _op7(1, ((dqcoeff_ptr) * 4_isize) + o, v),
    );
    coeff_ptr = coeff_ptr + (step as isize);
    qcoeff_ptr = qcoeff_ptr + (step as isize);
    dqcoeff_ptr = dqcoeff_ptr + (step as isize);
    iscan_ptr = iscan_ptr + (step as isize);
    n_coeffs -= step as isize;
    update_qp_core(&mut thr, &mut qp);
    while n_coeffs > 0 {
        quantize_fp_64x64_ref_body(
            (thr, &mut eob),
            |o0| _op3((coeff_ptr) + o0),
            |o: isize| qp[o as usize],
            |a0, o1| _op4(0, a0, (qcoeff_ptr) + o1),
            |a0, o1| _op4(1, a0, (dqcoeff_ptr) + o1),
            |o0, a1, a2| _op6((iscan_ptr) + o0, a1, a2),
            |o, v| _op7(0, ((qcoeff_ptr) * 4_isize) + o, v),
            |o, v| _op7(1, ((dqcoeff_ptr) * 4_isize) + o, v),
        );
        coeff_ptr = coeff_ptr + (step as isize);
        qcoeff_ptr = qcoeff_ptr + (step as isize);
        dqcoeff_ptr = dqcoeff_ptr + (step as isize);
        iscan_ptr = iscan_ptr + (step as isize);
        n_coeffs -= step as isize;
    }
    _op9(0_isize, quant_gather_eob(eob));
}

#[target_feature(enable = "avx2")]
pub unsafe extern "C-unwind" fn av1_quantize_fp_64x64_avx2(
    mut coeff_ptr: *const i32,
    mut n_coeffs: isize,
    zbin_ptr: *const i16,
    round_ptr: *const i16,
    quant_ptr: *const i16,
    quant_shift_ptr: *const i16,
    mut qcoeff_ptr: *mut i32,
    mut dqcoeff_ptr: *mut i32,
    dequant_ptr: *const i16,
    eob_ptr: *mut u16,
    scan_ptr: *const i16,
    mut iscan_ptr: *const i16,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`coeff_ptr`, `zbin_ptr`, `round_ptr`, `quant_ptr`, `quant_shift_ptr`, `qcoeff_ptr`, `dqcoeff_ptr`, `dequant_ptr`, `eob_ptr`, `scan_ptr`, `iscan_ptr`) are valid for the region and alignment accessed by `av1_quantize_fp_64x64_avx2`.
    av1_quantize_fp_64x64_avx2_body(
        (_rdu_bn([round_ptr, quant_ptr, dequant_ptr]), n_coeffs),
        (_wru_bn([qcoeff_ptr, dqcoeff_ptr]), _wr(eob_ptr)),
        |o0| unsafe { load_coefficients_avx2(coeff_ptr.offset(o0)) },
        |i: usize, a0, o1| unsafe {
            store_coefficients_avx2(a0, [qcoeff_ptr, dqcoeff_ptr][i].offset(o1))
        },
        |o0, a1, a2| unsafe { get_max_lane_eob(iscan_ptr.offset(o0), a1, a2) },
    );
}
