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
    offset: isize,
    _op0: impl Fn(isize) -> __m128i,
    _op1: impl Fn(isize, __m128i),
    _op2: impl Fn(isize, __m128i),
) {
    let mut addr: isize = offset;
    if core::mem::size_of::<i32>() == 4 {
        let x0: __m128i = _op0(addr * 4_isize);
        let x1: __m128i = _op0(addr * 4_isize + 16_isize);
        let x2: __m128i = _op0(addr * 4_isize + 32_isize);
        let x3: __m128i = _op0(addr * 4_isize + 48_isize);
        _op1(0_isize, _mm_packs_epi32(x0, x1));
        _op2(0_isize, _mm_packs_epi32(x2, x3));
    } else {
        _op1(0_isize, _op0(addr * 4_isize));
        _op2(0_isize, _op0(addr * 4_isize + 16_isize));
    }
}

#[inline]
#[target_feature(enable = "sse2")]
unsafe fn read_coeff(coeff: *const i32, offset: isize, c0: *mut __m128i, c1: *mut __m128i) {
    // SAFETY: Caller guarantees x86-64 `sse2` is available and pointer arguments (`coeff`, `c0`, `c1`) are valid for the region and alignment accessed by `read_coeff`.
    read_coeff_body(offset, _rda_b(coeff), _wr(c0), _wr(c1));
}

#[inline]
#[target_feature(enable = "sse2")]
fn write_qcoeff_ref_body(
    (qc0, qc1, offset): (__m128i, __m128i, isize),
    _op0: impl Fn(isize, __m128i),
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
fn write_zero_body(offset: isize, _op0: impl Fn(isize, __m128i)) {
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
    n_coeffs: isize,
    _op0: impl Fn(isize, &mut __m128i, &mut __m128i),
    _op1: impl Fn(isize) -> __m128i,
    _op2: impl Fn(isize) -> __m128i,
    _op3: impl Fn(isize) -> __m128i,
    _op4: impl Fn(isize) -> __m128i,
    _op5: impl Fn(isize) -> __m128i,
    _op6: impl Fn(isize) -> __m128i,
    _op7: impl Fn(isize, __m128i),
    _op8: impl Fn(isize) -> __m128i,
    _op9: impl Fn(isize) -> __m128i,
    _op10: impl Fn(isize, __m128i),
    _op11: impl Fn(isize) -> __m128i,
    _op12: impl Fn(isize) -> __m128i,
    _op13: impl Fn(isize, __m128i),
) {
    let mut coeff0: __m128i = _mm_setzero_si128();
    let mut coeff1: __m128i = _mm_setzero_si128();
    // Do DC and first 15 AC
    _op0(n_coeffs, &mut coeff0, &mut coeff1);
    // Poor man's sign extract
    let coeff0_sign: __m128i = _mm_srai_epi16::<{ 15 }>(coeff0);
    let coeff1_sign: __m128i = _mm_srai_epi16::<{ 15 }>(coeff1);
    let mut qcoeff0: __m128i = _mm_xor_si128(coeff0, coeff0_sign);
    let mut qcoeff1: __m128i = _mm_xor_si128(coeff1, coeff1_sign);
    qcoeff0 = _mm_sub_epi16(qcoeff0, coeff0_sign);
    qcoeff1 = _mm_sub_epi16(qcoeff1, coeff1_sign);
    let mask0: __m128i = _mm_or_si128(
        _mm_cmpgt_epi16(qcoeff0, _op1(0_isize)),
        _mm_cmpeq_epi16(qcoeff0, _op1(0_isize)),
    );
    let mask1: __m128i = _mm_or_si128(
        _mm_cmpgt_epi16(qcoeff1, _op2(0_isize)),
        _mm_cmpeq_epi16(qcoeff1, _op2(0_isize)),
    );
    let nzflag: i32 = _mm_movemask_epi8(mask0) | _mm_movemask_epi8(mask1);
    if nzflag != 0 {
        qcoeff0 = _mm_adds_epi16(qcoeff0, _op3(0_isize));
        qcoeff1 = _mm_adds_epi16(qcoeff1, _op4(0_isize));
        let qtmp0: __m128i = _mm_mulhi_epi16(qcoeff0, _op5(0_isize));
        let qtmp1: __m128i = _mm_mulhi_epi16(qcoeff1, _op6(0_isize));
        // Reinsert signs
        qcoeff0 = _mm_xor_si128(qtmp0, coeff0_sign);
        qcoeff1 = _mm_xor_si128(qtmp1, coeff1_sign);
        qcoeff0 = _mm_sub_epi16(qcoeff0, coeff0_sign);
        qcoeff1 = _mm_sub_epi16(qcoeff1, coeff1_sign);
        write_qcoeff_ref_body((qcoeff0, qcoeff1, n_coeffs), &_op7);
        coeff0 = _mm_mullo_epi16(qcoeff0, _op8(0_isize));
        coeff1 = _mm_mullo_epi16(qcoeff1, _op9(0_isize));
        write_qcoeff_ref_body((coeff0, coeff1, n_coeffs), &_op10);
        let zero: __m128i = _mm_setzero_si128();
        // Scan for eob
        let zero_coeff0: __m128i = _mm_cmpeq_epi16(coeff0, zero);
        let zero_coeff1: __m128i = _mm_cmpeq_epi16(coeff1, zero);
        let nzero_coeff0: __m128i = _mm_cmpeq_epi16(zero_coeff0, zero);
        let nzero_coeff1: __m128i = _mm_cmpeq_epi16(zero_coeff1, zero);
        let iscan0: __m128i = _op11((n_coeffs) * 2_isize);
        let iscan1: __m128i = _op11((n_coeffs) * 2_isize + 16_isize);
        // Add one to convert from indices to counts
        let iscan0_nz: __m128i = _mm_sub_epi16(iscan0, nzero_coeff0);
        let iscan1_nz: __m128i = _mm_sub_epi16(iscan1, nzero_coeff1);
        let eob0: __m128i = _mm_and_si128(iscan0_nz, nzero_coeff0);
        let eob1: __m128i = _mm_and_si128(iscan1_nz, nzero_coeff1);
        let eob2: __m128i = _mm_max_epi16(eob0, eob1);
        _op13(0_isize, _mm_max_epi16(_op12(0_isize), eob2));
    } else {
        write_zero_body(n_coeffs, &_op7);
        write_zero_body(n_coeffs, &_op10);
    }
}

#[inline]
#[target_feature(enable = "sse2")]
unsafe fn quantize(
    iscan_ptr: *const i16,
    coeff_ptr: *const i32,
    n_coeffs: isize,
    qcoeff_ptr: *mut i32,
    dqcoeff_ptr: *mut i32,
    round0: *const __m128i,
    round1: *const __m128i,
    quant0: *const __m128i,
    quant1: *const __m128i,
    dequant0: *const __m128i,
    dequant1: *const __m128i,
    thr0: *const __m128i,
    thr1: *const __m128i,
    eob: *mut __m128i,
) {
    // SAFETY: Caller guarantees x86-64 `sse2` is available and pointer arguments (`iscan_ptr`, `coeff_ptr`, `qcoeff_ptr`, `dqcoeff_ptr`, `round0`, `round1`, `quant0`, `quant1`, `dequant0`, `dequant1`, `thr0`, `thr1`, `eob`) are valid for the region and alignment accessed by `quantize`.
    quantize_body(
        n_coeffs,
        |a1, a2, a3| unsafe { read_coeff(coeff_ptr, a1, a2 as *mut _, a3 as *mut _) },
        _rd(thr0),
        _rd(thr1),
        _rd(round0),
        _rd(round1),
        _rd(quant0),
        _rd(quant1),
        _wra_b(qcoeff_ptr),
        _rd(dequant0),
        _rd(dequant1),
        _wra_b(dqcoeff_ptr),
        _rda_b(iscan_ptr),
        _rd(eob.cast_const()),
        _wr(eob),
    );
}

#[inline]
#[target_feature(enable = "sse2")]
fn av1_quantize_fp_sse2_body<_F0: Fn(usize, isize) -> __m128i>(
    (_op0, mut n_coeffs): (_F0, isize),
    _op4: impl Fn(isize, u16),
    _op3: impl Fn(
        isize,
        isize,
        isize,
        isize,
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
    _op3(
        iscan_ptr,
        coeff_ptr,
        n_coeffs,
        qcoeff_ptr,
        dqcoeff_ptr,
        &round0,
        &round1,
        &quant0,
        &quant1,
        &dequant0,
        &dequant1,
        &thr0,
        &thr1,
        &mut eob,
    );
    n_coeffs += (8 * 2) as isize;
    // AC only loop
    while n_coeffs < 0 {
        _op3(
            iscan_ptr,
            coeff_ptr,
            n_coeffs,
            qcoeff_ptr,
            dqcoeff_ptr,
            &round1,
            &round1,
            &quant1,
            &quant1,
            &dequant1,
            &dequant1,
            &thr1,
            &thr1,
            &mut eob,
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
        _op4(0_isize, _mm_extract_epi16::<1>(eob) as u16);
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
        (_rda_bn([round_ptr, quant_ptr, dequant_ptr]), n_coeffs),
        _wr(eob_ptr),
        |o0, o1, a2, o3, o4, a5, a6, a7, a8, a9, a10, a11, a12, a13| unsafe {
            quantize(
                iscan_ptr.offset(o0),
                coeff_ptr.offset(o1),
                a2,
                qcoeff_ptr.offset(o3),
                dqcoeff_ptr.offset(o4),
                a5 as *const _,
                a6 as *const _,
                a7 as *const _,
                a8 as *const _,
                a9 as *const _,
                a10 as *const _,
                a11 as *const _,
                a12 as *const _,
                a13 as *mut _,
            )
        },
    );
}

#[inline]
#[target_feature(enable = "sse2")]
fn quantize_lp_body<_F0: Fn(usize, isize) -> __m128i, _F1: Fn(isize, __m128i)>(
    (_op0, n_coeffs, _op10): (_F0, isize, _F1),
    _op1: impl Fn(usize, isize) -> __m128i,
    _op5: impl Fn((bool, isize), __m128i),
) {
    let mut read: isize = n_coeffs;
    let mut coeff0: __m128i = _op0(0, read * 2_isize);
    let mut coeff1: __m128i = _op0(0, read * 2_isize + 16_isize);
    // Poor man's sign extract
    let coeff0_sign: __m128i = _mm_srai_epi16::<{ 15 }>(coeff0);
    let coeff1_sign: __m128i = _mm_srai_epi16::<{ 15 }>(coeff1);
    let mut qcoeff0: __m128i = _mm_xor_si128(coeff0, coeff0_sign);
    let mut qcoeff1: __m128i = _mm_xor_si128(coeff1, coeff1_sign);
    qcoeff0 = _mm_sub_epi16(qcoeff0, coeff0_sign);
    qcoeff1 = _mm_sub_epi16(qcoeff1, coeff1_sign);
    qcoeff0 = _mm_adds_epi16(qcoeff0, _op1(0, 0_isize));
    qcoeff1 = _mm_adds_epi16(qcoeff1, _op1(1, 0_isize));
    let qtmp0: __m128i = _mm_mulhi_epi16(qcoeff0, _op1(2, 0_isize));
    let qtmp1: __m128i = _mm_mulhi_epi16(qcoeff1, _op1(3, 0_isize));
    // Reinsert signs
    qcoeff0 = _mm_xor_si128(qtmp0, coeff0_sign);
    qcoeff1 = _mm_xor_si128(qtmp1, coeff1_sign);
    qcoeff0 = _mm_sub_epi16(qcoeff0, coeff0_sign);
    qcoeff1 = _mm_sub_epi16(qcoeff1, coeff1_sign);
    let mut addr: (bool, isize) = (false, n_coeffs);
    _op5(
        {
            let _p = addr;
            (_p.0, _p.1 * 2_isize)
        },
        qcoeff0,
    );
    _op5(
        {
            let _p = {
                let _p = addr;
                (_p.0, _p.1 * 2_isize)
            };
            (_p.0, _p.1 + 16_isize)
        },
        qcoeff1,
    );
    coeff0 = _mm_mullo_epi16(qcoeff0, _op1(4, 0_isize));
    coeff1 = _mm_mullo_epi16(qcoeff1, _op1(5, 0_isize));
    addr = (true, n_coeffs);
    _op5(
        {
            let _p = addr;
            (_p.0, _p.1 * 2_isize)
        },
        coeff0,
    );
    _op5(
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
    let iscan0: __m128i = _op0(1, (n_coeffs) * 2_isize);
    let iscan1: __m128i = _op0(1, (n_coeffs) * 2_isize + 16_isize);
    // Add one to convert from indices to counts
    let iscan0_nz: __m128i = _mm_sub_epi16(iscan0, nzero_coeff0);
    let iscan1_nz: __m128i = _mm_sub_epi16(iscan1, nzero_coeff1);
    let eob0: __m128i = _mm_and_si128(iscan0_nz, nzero_coeff0);
    let eob1: __m128i = _mm_and_si128(iscan1_nz, nzero_coeff1);
    let eob2: __m128i = _mm_max_epi16(eob0, eob1);
    _op10(0_isize, _mm_max_epi16(_op1(6, 0_isize), eob2));
}

#[inline]
#[target_feature(enable = "sse2")]
unsafe fn quantize_lp(
    iscan_ptr: *const i16,
    coeff_ptr: *const i16,
    n_coeffs: isize,
    qcoeff_ptr: *mut i16,
    dqcoeff_ptr: *mut i16,
    round0: *const __m128i,
    round1: *const __m128i,
    quant0: *const __m128i,
    quant1: *const __m128i,
    dequant0: *const __m128i,
    dequant1: *const __m128i,
    eob: *mut __m128i,
) {
    // SAFETY: Caller guarantees x86-64 `sse2` is available and pointer arguments (`iscan_ptr`, `coeff_ptr`, `qcoeff_ptr`, `dqcoeff_ptr`, `round0`, `round1`, `quant0`, `quant1`, `dequant0`, `dequant1`, `eob`) are valid for the region and alignment accessed by `quantize_lp`.
    let _s0 = |(s, o): (bool, isize)| unsafe {
        (if s { dqcoeff_ptr } else { qcoeff_ptr }).byte_offset(o)
    };
    quantize_lp_body(
        (_rda_bn([coeff_ptr, iscan_ptr]), n_coeffs, _wr(eob)),
        _rd_n([
            round0,
            round1,
            quant0,
            quant1,
            dequant0,
            dequant1,
            eob.cast_const(),
        ]),
        |(s, o), v| unsafe { *(_s0((s, o)) as *mut __m128i) = v },
    );
}

#[inline]
#[target_feature(enable = "sse2")]
fn av1_quantize_lp_sse2_body<_F0: Fn(usize, isize) -> __m128i>(
    (_op0, mut n_coeffs): (_F0, isize),
    _op4: impl Fn(isize, u16),
    _op3: impl Fn(
        isize,
        isize,
        isize,
        isize,
        isize,
        &__m128i,
        &__m128i,
        &__m128i,
        &__m128i,
        &__m128i,
        &__m128i,
        &mut __m128i,
    ),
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
    _op3(
        iscan,
        coeff_ptr,
        n_coeffs,
        qcoeff_ptr,
        dqcoeff_ptr,
        &round0,
        &round1,
        &quant0,
        &quant1,
        &dequant0,
        &dequant1,
        &mut eob,
    );
    n_coeffs += (8 * 2) as isize;
    // AC only loop
    while n_coeffs < 0 {
        _op3(
            iscan,
            coeff_ptr,
            n_coeffs,
            qcoeff_ptr,
            dqcoeff_ptr,
            &round1,
            &round1,
            &quant1,
            &quant1,
            &dequant1,
            &dequant1,
            &mut eob,
        );
        n_coeffs += (8 * 2) as isize;
    }
    // Accumulate EOB
    _op4(0_isize, accumulate_eob(eob) as u16);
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
        (_rda_bn([round_ptr, quant_ptr, dequant_ptr]), n_coeffs),
        _wr(eob_ptr),
        |o0, o1, a2, o3, o4, a5, a6, a7, a8, a9, a10, a11| unsafe {
            quantize_lp(
                iscan.offset(o0),
                coeff_ptr.offset(o1),
                a2,
                qcoeff_ptr.offset(o3),
                dqcoeff_ptr.offset(o4),
                a5 as *const _,
                a6 as *const _,
                a7 as *const _,
                a8 as *const _,
                a9 as *const _,
                a10 as *const _,
                a11 as *mut _,
            )
        },
    );
}
