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

// Translated from upstream/aom/aom_dsp/x86/quantize_ssse3.c (ADR 0056, ADR 0058).
// Upstream compiles it with -mssse3. The functions were
// transliterated with a typing-aware C-subset printer (not C2Rust) and
// reviewed against the C function by function: the same sequence of intrinsic
// and helper calls, constants and operators in order (ADR 0058).
//
// Translation notes:
// - Every function carries `ssse3`, the flag upstream compiles the file with.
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

use crate::aom_dsp::quantize::aom_quantize_b_helper_c;
use crate::simd::aom_dsp__x86__intrapred_avx2::ptr_ops::*;
use crate::simd::aom_dsp__x86__quantize_x86::*;
use crate::simd::aom_dsp__x86__synonyms::*;
use core::arch::x86_64::*;

#[inline]
#[target_feature(enable = "ssse3")]
fn calculate_qcoeff_64x64_core(
    coeff: &mut __m128i,
    round: __m128i,
    quant: __m128i,
    shift: __m128i,
) {
    let mut tmp: __m128i;
    let mut qcoeff: __m128i;
    let mut tmp1: __m128i;
    qcoeff = _mm_adds_epi16(*coeff, round);
    tmp = _mm_mulhi_epi16(qcoeff, quant);
    qcoeff = _mm_add_epi16(tmp, qcoeff);
    tmp = _mm_mullo_epi16(qcoeff, shift);
    tmp = _mm_srli_epi16::<{ 14 }>(tmp);
    tmp1 = _mm_mulhi_epi16(qcoeff, shift);
    tmp1 = _mm_slli_epi16::<{ 2 }>(tmp1);
    *coeff = _mm_or_si128(tmp, tmp1);
}

#[inline]
#[target_feature(enable = "ssse3")]
fn calculate_dqcoeff_and_store_64x64_body(
    (qcoeff, dequant, zero): (__m128i, __m128i, __m128i),
    mut _op0: impl FnMut(isize, __m128i),
) {
    // Un-sign to bias rounding like C.
    let coeff: __m128i = _mm_abs_epi16(qcoeff);
    let sign_0: __m128i = _mm_unpacklo_epi16(zero, qcoeff);
    let sign_1: __m128i = _mm_unpackhi_epi16(zero, qcoeff);
    let low: __m128i = _mm_mullo_epi16(coeff, dequant);
    let high: __m128i = _mm_mulhi_epi16(coeff, dequant);
    let mut dqcoeff32_0: __m128i = _mm_unpacklo_epi16(low, high);
    let mut dqcoeff32_1: __m128i = _mm_unpackhi_epi16(low, high);
    // "Divide" by 4.
    dqcoeff32_0 = _mm_srli_epi32::<{ 2 }>(dqcoeff32_0);
    dqcoeff32_1 = _mm_srli_epi32::<{ 2 }>(dqcoeff32_1);
    dqcoeff32_0 = _mm_sign_epi32(dqcoeff32_0, sign_0);
    dqcoeff32_1 = _mm_sign_epi32(dqcoeff32_1, sign_1);
    _op0(0_isize, dqcoeff32_0);
    _op0(4_isize * 4_isize, dqcoeff32_1);
}

#[inline]
#[target_feature(enable = "ssse3")]
fn aom_quantize_b_64x64_ssse3_body<
    _F0: Fn(usize, isize, __m128i),
    _F1: Fn(isize) -> __m128i,
    _F2: Fn(isize, u16),
>(
    (_op6, _op5): (_F0, _F1),
    (_op9, n_coeffs): (_F2, isize),
    _op0: impl Fn(usize, isize) -> __m128i,
) {
    let zero: __m128i = _mm_setzero_si128();
    let one: __m128i = _mm_set1_epi16(1);
    let two: __m128i = _mm_set1_epi16(2);
    let mut index: i32 = 0;
    let mut zbin: __m128i;
    let mut round: __m128i;
    let mut quant: __m128i;
    let mut dequant: __m128i;
    let mut shift: __m128i = _mm_setzero_si128();
    let mut coeff0: __m128i;
    let mut coeff1: __m128i;
    let mut qcoeff0: __m128i = _mm_setzero_si128();
    let mut qcoeff1: __m128i = _mm_setzero_si128();
    let mut cmp_mask0: __m128i;
    let mut cmp_mask1: __m128i;
    let mut all_zero: __m128i;
    let mut eob: __m128i = zero;
    let mut eob0: __m128i;
    let _ = 0_isize;
    let _ = n_coeffs;
    // Setup global values.
    zbin = _op0(0, 0_isize);
    round = _op0(1, 0_isize);
    quant = _op0(2, 0_isize);
    dequant = _op0(3, 0_isize);
    shift = _op0(4, 0_isize);
    // Shift with rounding.
    zbin = _mm_add_epi16(zbin, two);
    round = _mm_add_epi16(round, two);
    zbin = _mm_srli_epi16::<{ 2 }>(zbin);
    round = _mm_srli_epi16::<{ 2 }>(round);
    zbin = _mm_sub_epi16(zbin, one);
    // Do DC and first 15 AC.
    coeff0 = crate::simd::aom_dsp__x86__quantize_x86::load_coefficients_body(&_op5);
    coeff1 = crate::simd::aom_dsp__x86__quantize_x86::load_coefficients_body(|o| {
        _op5(((8_isize) * 4_isize) + o)
    });
    qcoeff0 = _mm_abs_epi16(coeff0);
    qcoeff1 = _mm_abs_epi16(coeff1);
    cmp_mask0 = _mm_cmpgt_epi16(qcoeff0, zbin);
    zbin = _mm_unpackhi_epi64(zbin, zbin);
    cmp_mask1 = _mm_cmpgt_epi16(qcoeff1, zbin);
    all_zero = _mm_or_si128(cmp_mask0, cmp_mask1);
    if _mm_movemask_epi8(all_zero) == 0 {
        _op6(0, 0_isize, zero);
        _op6(0, 4_isize * 4_isize, zero);
        _op6(0, 8_isize * 4_isize, zero);
        _op6(0, 12_isize * 4_isize, zero);
        _op6(1, 0_isize, zero);
        _op6(1, 4_isize * 4_isize, zero);
        _op6(1, 8_isize * 4_isize, zero);
        _op6(1, 12_isize * 4_isize, zero);
        round = _mm_unpackhi_epi64(round, round);
        quant = _mm_unpackhi_epi64(quant, quant);
        shift = _mm_unpackhi_epi64(shift, shift);
        dequant = _mm_unpackhi_epi64(dequant, dequant);
    } else {
        calculate_qcoeff_64x64_core(&mut qcoeff0, round, quant, shift);
        round = _mm_unpackhi_epi64(round, round);
        quant = _mm_unpackhi_epi64(quant, quant);
        shift = _mm_unpackhi_epi64(shift, shift);
        calculate_qcoeff_64x64_core(&mut qcoeff1, round, quant, shift);
        // Reinsert signs.
        qcoeff0 = _mm_sign_epi16(qcoeff0, coeff0);
        qcoeff1 = _mm_sign_epi16(qcoeff1, coeff1);
        // Mask out zbin threshold coeffs.
        qcoeff0 = _mm_and_si128(qcoeff0, cmp_mask0);
        qcoeff1 = _mm_and_si128(qcoeff1, cmp_mask1);
        crate::simd::aom_dsp__x86__quantize_x86::store_coefficients_body(qcoeff0, |_r0, _r1| {
            _op6(0, _r0, _r1)
        });
        crate::simd::aom_dsp__x86__quantize_x86::store_coefficients_body(qcoeff1, |o, v| {
            _op6(0, ((8_isize) * 4_isize) + o, v)
        });
        calculate_dqcoeff_and_store_64x64_body((qcoeff0, dequant, zero), |_r0, _r1| {
            _op6(1, _r0, _r1)
        });
        dequant = _mm_unpackhi_epi64(dequant, dequant);
        calculate_dqcoeff_and_store_64x64_body((qcoeff1, dequant, zero), |o, v| {
            _op6(1, ((8_isize) * 4_isize) + o, v)
        });
        eob = crate::simd::aom_dsp__x86__quantize_x86::scan_for_eob_body(
            (&qcoeff0, &qcoeff1, cmp_mask0, cmp_mask1, 0, zero),
            |_r0| _op0(5, _r0),
        );
    }
    // AC only loop.
    {
        index = 16;
        while index < 1024 {
            coeff0 = crate::simd::aom_dsp__x86__quantize_x86::load_coefficients_body(|o| {
                _op5(((index as isize) * 4_isize) + o)
            });
            coeff1 = crate::simd::aom_dsp__x86__quantize_x86::load_coefficients_body(|o| {
                _op5((((index as isize) + 8_isize) * 4_isize) + o)
            });
            qcoeff0 = _mm_abs_epi16(coeff0);
            qcoeff1 = _mm_abs_epi16(coeff1);
            cmp_mask0 = _mm_cmpgt_epi16(qcoeff0, zbin);
            cmp_mask1 = _mm_cmpgt_epi16(qcoeff1, zbin);
            all_zero = _mm_or_si128(cmp_mask0, cmp_mask1);
            if _mm_movemask_epi8(all_zero) == 0 {
                _op6(0, (index as isize) * 4_isize, zero);
                _op6(0, ((index as isize) + 4_isize) * 4_isize, zero);
                _op6(0, ((index as isize) + 8_isize) * 4_isize, zero);
                _op6(0, ((index as isize) + 12_isize) * 4_isize, zero);
                _op6(1, (index as isize) * 4_isize, zero);
                _op6(1, ((index as isize) + 4_isize) * 4_isize, zero);
                _op6(1, ((index as isize) + 8_isize) * 4_isize, zero);
                _op6(1, ((index as isize) + 12_isize) * 4_isize, zero);
                index += 16;
                continue;
            }
            calculate_qcoeff_64x64_core(&mut qcoeff0, round, quant, shift);
            calculate_qcoeff_64x64_core(&mut qcoeff1, round, quant, shift);
            qcoeff0 = _mm_sign_epi16(qcoeff0, coeff0);
            qcoeff1 = _mm_sign_epi16(qcoeff1, coeff1);
            qcoeff0 = _mm_and_si128(qcoeff0, cmp_mask0);
            qcoeff1 = _mm_and_si128(qcoeff1, cmp_mask1);
            crate::simd::aom_dsp__x86__quantize_x86::store_coefficients_body(qcoeff0, |o, v| {
                _op6(0, ((index as isize) * 4_isize) + o, v)
            });
            crate::simd::aom_dsp__x86__quantize_x86::store_coefficients_body(qcoeff1, |o, v| {
                _op6(0, (((index as isize) + 8_isize) * 4_isize) + o, v)
            });
            calculate_dqcoeff_and_store_64x64_body((qcoeff0, dequant, zero), |o, v| {
                _op6(1, ((index as isize) * 4_isize) + o, v)
            });
            calculate_dqcoeff_and_store_64x64_body((qcoeff1, dequant, zero), |o, v| {
                _op6(1, ((8_isize + (index as isize)) * 4_isize) + o, v)
            });
            eob0 = crate::simd::aom_dsp__x86__quantize_x86::scan_for_eob_body(
                (&qcoeff0, &qcoeff1, cmp_mask0, cmp_mask1, index, zero),
                |_r0| _op0(5, _r0),
            );
            eob = _mm_max_epi16(eob, eob0);
            index += 16;
        }
    }
    _op9(0_isize, accumulate_eob(eob) as u16);
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn aom_quantize_b_64x64_ssse3(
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
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`coeff_ptr`, `zbin_ptr`, `round_ptr`, `quant_ptr`, `quant_shift_ptr`, `qcoeff_ptr`, `dqcoeff_ptr`, `dequant_ptr`, `eob_ptr`, `scan`, `iscan`) are valid for the region and alignment accessed by `aom_quantize_b_64x64_ssse3`.
    aom_quantize_b_64x64_ssse3_body(
        (_wra_bn([qcoeff_ptr, dqcoeff_ptr]), _rda_b(coeff_ptr)),
        (_wr(eob_ptr), n_coeffs),
        _rda_bn([
            zbin_ptr,
            round_ptr,
            quant_ptr,
            dequant_ptr,
            quant_shift_ptr,
            iscan,
        ]),
    );
}
