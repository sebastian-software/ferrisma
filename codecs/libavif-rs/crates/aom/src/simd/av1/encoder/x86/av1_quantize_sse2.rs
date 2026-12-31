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

// Translated from upstream/aom/av1/encoder/x86/av1_quantize_sse2.c (ADR 0056, ADR 0058).
// Upstream compiles it with -msse2. The functions were
// transliterated with a typing-aware C-subset printer (not C2Rust) and
// reviewed against the C function by function: the same sequence of intrinsic
// and helper calls, constants and operators in order (ADR 0058).
//
// Translation notes:
// - Every function carries `sse2`, the flag upstream compiles the file with.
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
use core::arch::x86_64::*;

#[inline]
#[target_feature(enable = "sse2")]
fn read_coeff_body(
    (offset, c0, c1): (isize, &mut __m128i, &mut __m128i),
    _op0: impl Fn(isize) -> __m128i,
) {
    let mut addr: isize = offset;
    if core::mem::size_of::<i32>() == 4 {
        let x0: __m128i = _op0(addr * 4_isize);
        let x1: __m128i = _op0(addr * 4_isize + 16_isize);
        let x2: __m128i = _op0(addr * 4_isize + 32_isize);
        let x3: __m128i = _op0(addr * 4_isize + 48_isize);
        *c0 = _mm_packs_epi32(x0, x1);
        *c1 = _mm_packs_epi32(x2, x3);
    } else {
        *c0 = _op0(addr * 4_isize);
        *c1 = _op0(addr * 4_isize + 16_isize);
    }
}

#[inline]
#[target_feature(enable = "sse2")]
fn write_qcoeff_ref_body(
    (qc0, qc1, offset): (__m128i, __m128i, isize),
    mut _op0: impl FnMut(isize, __m128i),
) {
    let mut addr: isize = offset;
    if core::mem::size_of::<i32>() == 4 {
        let zero: __m128i = _mm_setzero_si128();
        let mut sign_bits: __m128i = _mm_cmplt_epi16(qc0, zero);
        let mut y0: __m128i = _mm_unpacklo_epi16(qc0, sign_bits);
        let mut y1: __m128i = _mm_unpackhi_epi16(qc0, sign_bits);
        _op0(addr * 4_isize, y0);
        _op0(addr * 4_isize + 16_isize, y1);
        sign_bits = _mm_cmplt_epi16(qc1, zero);
        y0 = _mm_unpacklo_epi16(qc1, sign_bits);
        y1 = _mm_unpackhi_epi16(qc1, sign_bits);
        _op0(addr * 4_isize + 32_isize, y0);
        _op0(addr * 4_isize + 48_isize, y1);
    } else {
        _op0(addr * 4_isize, qc0);
        _op0(addr * 4_isize + 16_isize, qc1);
    }
}

#[inline]
#[target_feature(enable = "sse2")]
fn write_zero_body(offset: isize, mut _op0: impl FnMut(isize, __m128i)) {
    let zero: __m128i = _mm_setzero_si128();
    let mut addr: isize = offset;
    if core::mem::size_of::<i32>() == 4 {
        _op0(addr * 4_isize, zero);
        _op0(addr * 4_isize + 16_isize, zero);
        _op0(addr * 4_isize + 32_isize, zero);
        _op0(addr * 4_isize + 48_isize, zero);
    } else {
        _op0(addr * 4_isize, zero);
        _op0(addr * 4_isize + 16_isize, zero);
    }
}

#[inline]
#[target_feature(enable = "sse2")]
fn quantize_body(
    (n_coeffs, round0, round1, quant0, quant1, dequant0, dequant1, thr0, thr1, eob): (
        isize,
        &__m128i,
        &__m128i,
        &__m128i,
        &__m128i,
        &__m128i,
        &__m128i,
        &__m128i,
        &__m128i,
        &mut __m128i,
    ),
    _op0: impl Fn(isize) -> __m128i,
    _op1: impl Fn(isize, __m128i),
    _op2: impl Fn(isize, __m128i),
    _op3: impl Fn(isize) -> __m128i,
) {
    let mut coeff0: __m128i = _mm_setzero_si128();
    let mut coeff1: __m128i = _mm_setzero_si128();
    // Do DC and first 15 AC
    read_coeff_body((n_coeffs, &mut coeff0, &mut coeff1), &_op0);
    // Poor man's sign extract
    let coeff0_sign: __m128i = _mm_srai_epi16::<{ 15 }>(coeff0);
    let coeff1_sign: __m128i = _mm_srai_epi16::<{ 15 }>(coeff1);
    let mut qcoeff0: __m128i = _mm_xor_si128(coeff0, coeff0_sign);
    let mut qcoeff1: __m128i = _mm_xor_si128(coeff1, coeff1_sign);
    qcoeff0 = _mm_sub_epi16(qcoeff0, coeff0_sign);
    qcoeff1 = _mm_sub_epi16(qcoeff1, coeff1_sign);
    let mask0: __m128i = _mm_or_si128(
        _mm_cmpgt_epi16(qcoeff0, *thr0),
        _mm_cmpeq_epi16(qcoeff0, *thr0),
    );
    let mask1: __m128i = _mm_or_si128(
        _mm_cmpgt_epi16(qcoeff1, *thr1),
        _mm_cmpeq_epi16(qcoeff1, *thr1),
    );
    let nzflag: i32 = _mm_movemask_epi8(mask0) | _mm_movemask_epi8(mask1);
    if nzflag != 0 {
        qcoeff0 = _mm_adds_epi16(qcoeff0, *round0);
        qcoeff1 = _mm_adds_epi16(qcoeff1, *round1);
        let qtmp0: __m128i = _mm_mulhi_epi16(qcoeff0, *quant0);
        let qtmp1: __m128i = _mm_mulhi_epi16(qcoeff1, *quant1);
        // Reinsert signs
        qcoeff0 = _mm_xor_si128(qtmp0, coeff0_sign);
        qcoeff1 = _mm_xor_si128(qtmp1, coeff1_sign);
        qcoeff0 = _mm_sub_epi16(qcoeff0, coeff0_sign);
        qcoeff1 = _mm_sub_epi16(qcoeff1, coeff1_sign);
        write_qcoeff_ref_body((qcoeff0, qcoeff1, n_coeffs), &_op1);
        coeff0 = _mm_mullo_epi16(qcoeff0, *dequant0);
        coeff1 = _mm_mullo_epi16(qcoeff1, *dequant1);
        write_qcoeff_ref_body((coeff0, coeff1, n_coeffs), &_op2);
        let zero: __m128i = _mm_setzero_si128();
        // Scan for eob
        let zero_coeff0: __m128i = _mm_cmpeq_epi16(coeff0, zero);
        let zero_coeff1: __m128i = _mm_cmpeq_epi16(coeff1, zero);
        let nzero_coeff0: __m128i = _mm_cmpeq_epi16(zero_coeff0, zero);
        let nzero_coeff1: __m128i = _mm_cmpeq_epi16(zero_coeff1, zero);
        let iscan0: __m128i = _op3((n_coeffs) * 2_isize);
        let iscan1: __m128i = _op3((n_coeffs) * 2_isize + 16_isize);
        // Add one to convert from indices to counts
        let iscan0_nz: __m128i = _mm_sub_epi16(iscan0, nzero_coeff0);
        let iscan1_nz: __m128i = _mm_sub_epi16(iscan1, nzero_coeff1);
        let eob0: __m128i = _mm_and_si128(iscan0_nz, nzero_coeff0);
        let eob1: __m128i = _mm_and_si128(iscan1_nz, nzero_coeff1);
        let eob2: __m128i = _mm_max_epi16(eob0, eob1);
        *eob = _mm_max_epi16(*eob, eob2);
    } else {
        write_zero_body(n_coeffs, &_op1);
        write_zero_body(n_coeffs, &_op2);
    }
}

#[inline]
#[target_feature(enable = "sse2")]
fn av1_quantize_fp_sse2_body<
    _F0: Fn(usize, isize, __m128i),
    _F1: Fn(isize) -> __m128i,
    _F2: Fn(isize, u16),
>(
    (_op4, _op3): (_F0, _F1),
    (_op7, mut n_coeffs): (_F2, isize),
    _op0: impl Fn(usize, isize) -> __m128i,
) {
    let mut coeff_ptr: isize = 0;
    let mut qcoeff_ptr: isize = 0;
    let mut dqcoeff_ptr: isize = 0;
    let mut iscan_ptr: isize = 0;
    let _ = 0_isize;
    let _ = 0_isize;
    let _ = 0_isize;
    coeff_ptr = coeff_ptr + (n_coeffs);
    iscan_ptr = iscan_ptr + (n_coeffs);
    qcoeff_ptr = qcoeff_ptr + (n_coeffs);
    dqcoeff_ptr = dqcoeff_ptr + (n_coeffs);
    n_coeffs = -n_coeffs;
    let round0: __m128i = _op0(0, 0_isize);
    let round1: __m128i = _mm_unpackhi_epi64(round0, round0);
    let quant0: __m128i = _op0(1, 0_isize);
    let quant1: __m128i = _mm_unpackhi_epi64(quant0, quant0);
    let dequant0: __m128i = _op0(2, 0_isize);
    let dequant1: __m128i = _mm_unpackhi_epi64(dequant0, dequant0);
    let thr0: __m128i = _mm_srai_epi16::<{ 1 }>(dequant0);
    let thr1: __m128i = _mm_srai_epi16::<{ 1 }>(dequant1);
    let mut eob: __m128i = _mm_setzero_si128();
    quantize_body(
        (
            n_coeffs, &round0, &round1, &quant0, &quant1, &dequant0, &dequant1, &thr0, &thr1,
            &mut eob,
        ),
        |o| _op3(((coeff_ptr) * 4_isize) + o),
        |o, v| _op4(0, ((qcoeff_ptr) * 4_isize) + o, v),
        |o, v| _op4(1, ((dqcoeff_ptr) * 4_isize) + o, v),
        |o| _op0(3, ((iscan_ptr) * 2_isize) + o),
    );
    n_coeffs += (8 * 2) as isize;
    // AC only loop
    while n_coeffs < 0 {
        quantize_body(
            (
                n_coeffs, &round1, &round1, &quant1, &quant1, &dequant1, &dequant1, &thr1, &thr1,
                &mut eob,
            ),
            |o| _op3(((coeff_ptr) * 4_isize) + o),
            |o, v| _op4(0, ((qcoeff_ptr) * 4_isize) + o, v),
            |o, v| _op4(1, ((dqcoeff_ptr) * 4_isize) + o, v),
            |o| _op0(3, ((iscan_ptr) * 2_isize) + o),
        );
        n_coeffs += (8 * 2) as isize;
    }
    // Accumulate EOB
    {
        let mut eob_shuffled: __m128i;
        eob_shuffled = _mm_shuffle_epi32::<0xe>(eob);
        eob = _mm_max_epi16(eob, eob_shuffled);
        eob_shuffled = _mm_shufflelo_epi16::<0xe>(eob);
        eob = _mm_max_epi16(eob, eob_shuffled);
        eob_shuffled = _mm_shufflelo_epi16::<0x1>(eob);
        eob = _mm_max_epi16(eob, eob_shuffled);
        _op7(0_isize, _mm_extract_epi16::<1>(eob) as u16);
    }
}

#[target_feature(enable = "sse2")]
pub unsafe extern "C-unwind" fn av1_quantize_fp_sse2(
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
    // SAFETY: Caller guarantees x86-64 `sse2` is available and pointer arguments (`coeff_ptr`, `zbin_ptr`, `round_ptr`, `quant_ptr`, `quant_shift_ptr`, `qcoeff_ptr`, `dqcoeff_ptr`, `dequant_ptr`, `eob_ptr`, `scan_ptr`, `iscan_ptr`) are valid for the region and alignment accessed by `av1_quantize_fp_sse2`.
    av1_quantize_fp_sse2_body(
        (_wra_bn([qcoeff_ptr, dqcoeff_ptr]), _rda_b(coeff_ptr)),
        (_wr(eob_ptr), n_coeffs),
        _rda_bn([round_ptr, quant_ptr, dequant_ptr, iscan_ptr]),
    );
}

#[inline]
#[target_feature(enable = "sse2")]
fn quantize_lp_body(
    (n_coeffs, round0, round1, quant0, quant1, dequant0, dequant1, eob): (
        isize,
        &__m128i,
        &__m128i,
        &__m128i,
        &__m128i,
        &__m128i,
        &__m128i,
        &mut __m128i,
    ),
    _op0: impl Fn(isize) -> __m128i,
    _op1: impl Fn((bool, isize), __m128i),
    _op2: impl Fn(isize) -> __m128i,
) {
    let mut read: isize = n_coeffs;
    let mut coeff0: __m128i = _op0(read * 2_isize);
    let mut coeff1: __m128i = _op0(read * 2_isize + 16_isize);
    // Poor man's sign extract
    let coeff0_sign: __m128i = _mm_srai_epi16::<{ 15 }>(coeff0);
    let coeff1_sign: __m128i = _mm_srai_epi16::<{ 15 }>(coeff1);
    let mut qcoeff0: __m128i = _mm_xor_si128(coeff0, coeff0_sign);
    let mut qcoeff1: __m128i = _mm_xor_si128(coeff1, coeff1_sign);
    qcoeff0 = _mm_sub_epi16(qcoeff0, coeff0_sign);
    qcoeff1 = _mm_sub_epi16(qcoeff1, coeff1_sign);
    qcoeff0 = _mm_adds_epi16(qcoeff0, *round0);
    qcoeff1 = _mm_adds_epi16(qcoeff1, *round1);
    let qtmp0: __m128i = _mm_mulhi_epi16(qcoeff0, *quant0);
    let qtmp1: __m128i = _mm_mulhi_epi16(qcoeff1, *quant1);
    // Reinsert signs
    qcoeff0 = _mm_xor_si128(qtmp0, coeff0_sign);
    qcoeff1 = _mm_xor_si128(qtmp1, coeff1_sign);
    qcoeff0 = _mm_sub_epi16(qcoeff0, coeff0_sign);
    qcoeff1 = _mm_sub_epi16(qcoeff1, coeff1_sign);
    let mut addr: (bool, isize) = (false, n_coeffs);
    _op1(
        {
            let _p = addr;
            (_p.0, _p.1 * 2_isize)
        },
        qcoeff0,
    );
    _op1(
        {
            let _p = {
                let _p = addr;
                (_p.0, _p.1 * 2_isize)
            };
            (_p.0, _p.1 + 16_isize)
        },
        qcoeff1,
    );
    coeff0 = _mm_mullo_epi16(qcoeff0, *dequant0);
    coeff1 = _mm_mullo_epi16(qcoeff1, *dequant1);
    addr = (true, n_coeffs);
    _op1(
        {
            let _p = addr;
            (_p.0, _p.1 * 2_isize)
        },
        coeff0,
    );
    _op1(
        {
            let _p = {
                let _p = addr;
                (_p.0, _p.1 * 2_isize)
            };
            (_p.0, _p.1 + 16_isize)
        },
        coeff1,
    );
    let zero: __m128i = _mm_setzero_si128();
    // Scan for eob
    let zero_coeff0: __m128i = _mm_cmpeq_epi16(coeff0, zero);
    let zero_coeff1: __m128i = _mm_cmpeq_epi16(coeff1, zero);
    let nzero_coeff0: __m128i = _mm_cmpeq_epi16(zero_coeff0, zero);
    let nzero_coeff1: __m128i = _mm_cmpeq_epi16(zero_coeff1, zero);
    let iscan0: __m128i = _op2((n_coeffs) * 2_isize);
    let iscan1: __m128i = _op2((n_coeffs) * 2_isize + 16_isize);
    // Add one to convert from indices to counts
    let iscan0_nz: __m128i = _mm_sub_epi16(iscan0, nzero_coeff0);
    let iscan1_nz: __m128i = _mm_sub_epi16(iscan1, nzero_coeff1);
    let eob0: __m128i = _mm_and_si128(iscan0_nz, nzero_coeff0);
    let eob1: __m128i = _mm_and_si128(iscan1_nz, nzero_coeff1);
    let eob2: __m128i = _mm_max_epi16(eob0, eob1);
    *eob = _mm_max_epi16(*eob, eob2);
}

#[inline]
#[target_feature(enable = "sse2")]
fn av1_quantize_lp_sse2_body<_F0: Fn(usize, isize, __m128i), _F1: Fn(isize, u16)>(
    (_op4, _op7): (_F0, _F1),
    mut n_coeffs: isize,
    _op0: impl Fn(usize, isize) -> __m128i,
) {
    let mut coeff_ptr: isize = 0;
    let mut qcoeff_ptr: isize = 0;
    let mut dqcoeff_ptr: isize = 0;
    let mut iscan: isize = 0;
    let _ = 0_isize;
    coeff_ptr = coeff_ptr + (n_coeffs);
    iscan = iscan + (n_coeffs);
    qcoeff_ptr = qcoeff_ptr + (n_coeffs);
    dqcoeff_ptr = dqcoeff_ptr + (n_coeffs);
    n_coeffs = -n_coeffs;
    // Setup global values
    let round0: __m128i = _op0(0, 0_isize);
    let round1: __m128i = _mm_unpackhi_epi64(round0, round0);
    let quant0: __m128i = _op0(1, 0_isize);
    let quant1: __m128i = _mm_unpackhi_epi64(quant0, quant0);
    let dequant0: __m128i = _op0(2, 0_isize);
    let dequant1: __m128i = _mm_unpackhi_epi64(dequant0, dequant0);
    let mut eob: __m128i = _mm_setzero_si128();
    // DC and first 15 AC
    quantize_lp_body(
        (
            n_coeffs, &round0, &round1, &quant0, &quant1, &dequant0, &dequant1, &mut eob,
        ),
        |o| _op0(3, ((coeff_ptr) * 2_isize) + o),
        |(s, o), v| {
            if s {
                _op4(1, ((dqcoeff_ptr) * 2_isize) + o, v)
            } else {
                _op4(0, ((qcoeff_ptr) * 2_isize) + o, v)
            }
        },
        |o| _op0(4, ((iscan) * 2_isize) + o),
    );
    n_coeffs += (8 * 2) as isize;
    // AC only loop
    while n_coeffs < 0 {
        quantize_lp_body(
            (
                n_coeffs, &round1, &round1, &quant1, &quant1, &dequant1, &dequant1, &mut eob,
            ),
            |o| _op0(3, ((coeff_ptr) * 2_isize) + o),
            |(s, o), v| {
                if s {
                    _op4(1, ((dqcoeff_ptr) * 2_isize) + o, v)
                } else {
                    _op4(0, ((qcoeff_ptr) * 2_isize) + o, v)
                }
            },
            |o| _op0(4, ((iscan) * 2_isize) + o),
        );
        n_coeffs += (8 * 2) as isize;
    }
    // Accumulate EOB
    _op7(0_isize, accumulate_eob(eob) as u16);
}

#[target_feature(enable = "sse2")]
pub unsafe extern "C-unwind" fn av1_quantize_lp_sse2(
    mut coeff_ptr: *const i16,
    mut n_coeffs: isize,
    round_ptr: *const i16,
    quant_ptr: *const i16,
    mut qcoeff_ptr: *mut i16,
    mut dqcoeff_ptr: *mut i16,
    dequant_ptr: *const i16,
    eob_ptr: *mut u16,
    scan: *const i16,
    mut iscan: *const i16,
) {
    // SAFETY: Caller guarantees x86-64 `sse2` is available and pointer arguments (`coeff_ptr`, `round_ptr`, `quant_ptr`, `qcoeff_ptr`, `dqcoeff_ptr`, `dequant_ptr`, `eob_ptr`, `scan`, `iscan`) are valid for the region and alignment accessed by `av1_quantize_lp_sse2`.
    av1_quantize_lp_sse2_body(
        (_wra_bn([qcoeff_ptr, dqcoeff_ptr]), _wr(eob_ptr)),
        n_coeffs,
        _rda_bn([round_ptr, quant_ptr, dequant_ptr, coeff_ptr, iscan]),
    );
}
