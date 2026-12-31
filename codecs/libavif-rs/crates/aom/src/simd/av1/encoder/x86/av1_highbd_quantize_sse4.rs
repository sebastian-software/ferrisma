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

// Translated from upstream/aom/av1/encoder/x86/av1_highbd_quantize_sse4.c (ADR 0056, ADR 0058).
// Upstream compiles it with -msse41. The functions were
// transliterated with a typing-aware C-subset printer (not C2Rust) and
// reviewed against the C function by function: the same sequence of intrinsic
// and helper calls, constants and operators in order (ADR 0058).
// ROUND_POWER_OF_TWO (aom_ports/mem.h) is written out through the config's `replace`.
//
// Translation notes:
// - Every function carries `sse4.1`, the flag upstream compiles the file with.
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
use core::arch::x86_64::*;

// Coefficient quantization phase 1
// param[0-2] : rounding/quan/dequan constants
#[inline]
#[target_feature(enable = "sse4.1")]
fn quantize_coeff_phase1_core(
    coeff: &mut __m128i,
    param: &[__m128i; 4],
    shift: i32,
    scale: i32,
    qcoeff: &mut [__m128i; 3],
    dquan: &mut [__m128i; 1],
    sign: &mut __m128i,
) {
    let zero: __m128i = _mm_setzero_si128();
    let one: __m128i = _mm_set1_epi32(1);
    *sign = _mm_cmplt_epi32(*coeff, zero);
    *sign = _mm_or_si128(*sign, one);
    *coeff = _mm_abs_epi32(*coeff);
    qcoeff[0] = _mm_add_epi32(*coeff, param[0]);
    qcoeff[1] = _mm_unpackhi_epi32(qcoeff[0], zero);
    qcoeff[0] = _mm_unpacklo_epi32(qcoeff[0], zero);
    qcoeff[0] = _mm_mul_epi32(qcoeff[0], param[1]);
    qcoeff[0] = _mm_srl_epi64(qcoeff[0], _mm_cvtsi32_si128(shift));
    dquan[0] = _mm_mul_epi32(qcoeff[0], param[2]);
    dquan[0] = _mm_srl_epi64(dquan[0], _mm_cvtsi32_si128(scale));
    let abs_s: __m128i = _mm_sll_epi32(*coeff, _mm_cvtsi32_si128(1 + scale));
    qcoeff[2] = _mm_cmplt_epi32(abs_s, param[3]);
}

// Coefficient quantization phase 2
#[inline]
#[target_feature(enable = "sse4.1")]
fn quantize_coeff_phase2_body(
    (shift, scale): (i32, i32),
    _op0: impl Fn(isize) -> __m128i,
    _op1: impl Fn(isize) -> __m128i,
    _op2: impl Fn(isize, __m128i),
    _op3: impl Fn(isize, __m128i),
    _op4: impl Fn(isize) -> __m128i,
    _op5: impl Fn(isize) -> __m128i,
    _op6: impl Fn(isize, __m128i),
    _op7: impl Fn(isize, __m128i),
) {
    let mut mask0L: __m128i = _mm_set_epi32(-1, -1, 0, 0);
    let mut mask0H: __m128i = _mm_set_epi32(0, 0, -1, -1);
    _op2(1_isize, _mm_mul_epi32(_op0(1_isize), _op1(1_isize)));
    _op2(
        1_isize,
        _mm_srl_epi64(_op0(1_isize), _mm_cvtsi32_si128(shift)),
    );
    _op3(1_isize, _mm_mul_epi32(_op0(1_isize), _op1(2_isize)));
    _op3(
        1_isize,
        _mm_srl_epi64(_op4(1_isize), _mm_cvtsi32_si128(scale)),
    );
    // combine L&H
    _op2(0_isize, _mm_shuffle_epi32::<0xd8>(_op0(0_isize)));
    _op2(1_isize, _mm_shuffle_epi32::<0x8d>(_op0(1_isize)));
    _op2(0_isize, _mm_and_si128(_op0(0_isize), mask0H));
    _op2(1_isize, _mm_and_si128(_op0(1_isize), mask0L));
    _op3(0_isize, _mm_shuffle_epi32::<0xd8>(_op4(0_isize)));
    _op3(1_isize, _mm_shuffle_epi32::<0x8d>(_op4(1_isize)));
    _op3(0_isize, _mm_and_si128(_op4(0_isize), mask0H));
    _op3(1_isize, _mm_and_si128(_op4(1_isize), mask0L));
    _op2(0_isize, _mm_or_si128(_op0(0_isize), _op0(1_isize)));
    _op3(0_isize, _mm_or_si128(_op4(0_isize), _op4(1_isize)));
    _op2(0_isize, _mm_sign_epi32(_op0(0_isize), _op5(0_isize)));
    _op3(0_isize, _mm_sign_epi32(_op4(0_isize), _op5(0_isize)));
    _op2(0_isize, _mm_andnot_si128(_op0(2_isize), _op0(0_isize)));
    _op3(0_isize, _mm_andnot_si128(_op0(2_isize), _op4(0_isize)));
    _op6(0_isize, _op0(0_isize));
    _op7(0_isize, _op4(0_isize));
}

#[inline]
#[target_feature(enable = "sse4.1")]
unsafe fn quantize_coeff_phase2(
    qcoeff: *mut __m128i,
    dquan: *mut __m128i,
    sign: *const __m128i,
    param: *const __m128i,
    shift: i32,
    scale: i32,
    qAddr: *mut i32,
    dqAddr: *mut i32,
) {
    // SAFETY: Caller guarantees x86-64 `sse4.1` is available and pointer arguments (`qcoeff`, `dquan`, `sign`, `param`, `qAddr`, `dqAddr`) are valid for the region and alignment accessed by `quantize_coeff_phase2`.
    quantize_coeff_phase2_body(
        (shift, scale),
        _rd(qcoeff.cast_const()),
        _rd(param),
        _wr(qcoeff),
        _wr(dquan),
        _rd(dquan.cast_const()),
        _rd(sign),
        _wru_b(qAddr),
        _wru_b(dqAddr),
    );
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn find_eob_ref_body(
    eob: &mut __m128i,
    _op0: impl Fn(isize) -> __m128i,
    _op1: impl Fn(isize) -> __m128i,
) {
    let zero: __m128i = _mm_setzero_si128();
    let mut mask: __m128i;
    let mut iscanIdx: __m128i;
    let q0: __m128i = _op0(0_isize);
    let q1: __m128i = _op0(4_isize * 4_isize);
    let mut nz_flag0: __m128i = _mm_cmpeq_epi32(q0, zero);
    let mut nz_flag1: __m128i = _mm_cmpeq_epi32(q1, zero);
    nz_flag0 = _mm_cmpeq_epi32(nz_flag0, zero);
    nz_flag1 = _mm_cmpeq_epi32(nz_flag1, zero);
    mask = _mm_packs_epi32(nz_flag0, nz_flag1);
    iscanIdx = _op1(0_isize);
    iscanIdx = _mm_sub_epi16(iscanIdx, mask);
    iscanIdx = _mm_and_si128(iscanIdx, mask);
    *eob = _mm_max_epi16(*eob, iscanIdx);
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn get_accumulated_eob_core(eob: &mut __m128i) -> u16 {
    let mut eob_shuffled: __m128i;
    let mut eobValue: u16 = 0;
    eob_shuffled = _mm_shuffle_epi32::<0xe>(*eob);
    *eob = _mm_max_epi16(*eob, eob_shuffled);
    eob_shuffled = _mm_shufflelo_epi16::<0xe>(*eob);
    *eob = _mm_max_epi16(*eob, eob_shuffled);
    eob_shuffled = _mm_shufflelo_epi16::<0x1>(*eob);
    *eob = _mm_max_epi16(*eob, eob_shuffled);
    eobValue = _mm_extract_epi16::<0>(*eob) as u16;
    return eobValue;
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn av1_highbd_quantize_fp_sse4_1_body<
    _F0: Fn(usize, isize) -> __m128i,
    _F1: Fn(usize, isize) -> i16,
    _F2: Fn(usize, isize) -> i32,
    _F3: Fn(isize, u8, usize),
    _F4: Fn(isize, u8, usize),
    _F5: Fn(isize) -> __m128i,
    _F6: Fn(isize, u16),
>(
    (_op4, mut count): (_F0, isize),
    (_op5, log_scale): (_F1, i32),
    (_op0, _op1): (_F2, _F3),
    (_op3, _op10, _op11): (_F4, _F5, _F6),
    _op8: impl Fn(
        &mut [__m128i],
        isize,
        &mut [__m128i],
        isize,
        &__m128i,
        &[__m128i],
        isize,
        i32,
        i32,
        isize,
        isize,
    ),
) {
    let mut iscan: isize = 0;
    let mut coeff: [__m128i; 2] = [_mm_setzero_si128(); 2];
    let mut qcoeff: [__m128i; 3] = [_mm_setzero_si128(); 3];
    let mut dequant: [__m128i; 2] = [_mm_setzero_si128(); 2];
    let mut qparam: [__m128i; 4] = [_mm_setzero_si128(); 4];
    let mut coeff_sign: __m128i = _mm_setzero_si128();
    let mut eob: __m128i = _mm_setzero_si128();
    let mut src: isize = 0_isize;
    let mut quanAddr: isize = 0_isize;
    let mut dquanAddr: isize = 0_isize;
    let shift: i32 = 16 - log_scale;
    let coeff_stride: i32 = 4;
    let quan_stride: i32 = coeff_stride;
    let _ = 0_isize;
    let _ = 0_isize;
    let _ = 0_isize;
    _op1(quanAddr, 0, count as usize * core::mem::size_of::<i32>());
    _op3(dquanAddr, 0, count as usize * core::mem::size_of::<i32>());
    coeff[0] = _op4(0, src * 4_isize);
    let round1: i32 = (_op5(0, 1_isize) as i32 + ((1 << log_scale) >> 1)) >> log_scale;
    let round0: i32 = (_op5(0, 0_isize) as i32 + ((1 << log_scale) >> 1)) >> log_scale;
    qparam[0] = _mm_set_epi32(round1, round1, round1, round0);
    qparam[1] = _mm_set_epi64x(
        _op5(1, 1_isize) as u32 as i64,
        _op5(1, 0_isize) as u32 as i64,
    );
    qparam[2] = _mm_set_epi64x(
        _op5(2, 1_isize) as u32 as i64,
        _op5(2, 0_isize) as u32 as i64,
    );
    qparam[3] = _mm_set_epi32(
        _op5(2, 1_isize) as i32,
        _op5(2, 1_isize) as i32,
        _op5(2, 1_isize) as i32,
        _op5(2, 0_isize) as i32,
    );
    // DC and first 3 AC
    quantize_coeff_phase1_core(
        &mut coeff[0],
        &qparam,
        shift,
        log_scale,
        &mut qcoeff,
        (&mut dequant[..1]).try_into().unwrap(),
        &mut coeff_sign,
    );
    // update round/quan/dquan for AC
    qparam[0] = _mm_unpackhi_epi64(qparam[0], qparam[0]);
    qparam[1] = _mm_set1_epi64x(_op5(1, 1_isize) as u32 as i64);
    qparam[2] = _mm_set1_epi64x(_op5(2, 1_isize) as u32 as i64);
    qparam[3] = _mm_set1_epi32(_op5(2, 1_isize) as i32);
    _op8(
        &mut qcoeff[..],
        0_isize,
        &mut dequant[..],
        0_isize,
        &coeff_sign,
        &qparam[..],
        0_isize,
        shift,
        log_scale,
        quanAddr,
        dquanAddr,
    );
    // next 4 AC
    coeff[1] = _op4(0, (src + (coeff_stride as isize)) * 4_isize);
    quantize_coeff_phase1_core(
        &mut coeff[1],
        &qparam,
        shift,
        log_scale,
        &mut qcoeff,
        (&mut dequant[..1]).try_into().unwrap(),
        &mut coeff_sign,
    );
    _op8(
        &mut qcoeff[..],
        0_isize,
        &mut dequant[..],
        0_isize,
        &coeff_sign,
        &qparam[..],
        0_isize,
        shift,
        log_scale,
        quanAddr + (quan_stride as isize),
        dquanAddr + (quan_stride as isize),
    );
    find_eob_ref_body(
        &mut eob,
        |o| _op4(1, ((quanAddr) * 4_isize) + o),
        |o| _op10(((iscan) * 2_isize) + o),
    );
    count -= 8;
    // loop for the rest of AC
    while count > 0 {
        src = src + ((coeff_stride << 1) as isize);
        quanAddr = quanAddr + ((quan_stride << 1) as isize);
        dquanAddr = dquanAddr + ((quan_stride << 1) as isize);
        iscan = iscan + ((quan_stride << 1) as isize);
        coeff[0] = _op4(0, src * 4_isize);
        coeff[1] = _op4(0, (src + (coeff_stride as isize)) * 4_isize);
        quantize_coeff_phase1_core(
            &mut coeff[0],
            &qparam,
            shift,
            log_scale,
            &mut qcoeff,
            (&mut dequant[..1]).try_into().unwrap(),
            &mut coeff_sign,
        );
        _op8(
            &mut qcoeff[..],
            0_isize,
            &mut dequant[..],
            0_isize,
            &coeff_sign,
            &qparam[..],
            0_isize,
            shift,
            log_scale,
            quanAddr,
            dquanAddr,
        );
        quantize_coeff_phase1_core(
            &mut coeff[1],
            &qparam,
            shift,
            log_scale,
            &mut qcoeff,
            (&mut dequant[..1]).try_into().unwrap(),
            &mut coeff_sign,
        );
        _op8(
            &mut qcoeff[..],
            0_isize,
            &mut dequant[..],
            0_isize,
            &coeff_sign,
            &qparam[..],
            0_isize,
            shift,
            log_scale,
            quanAddr + (quan_stride as isize),
            dquanAddr + (quan_stride as isize),
        );
        find_eob_ref_body(
            &mut eob,
            |o| _op4(1, ((quanAddr) * 4_isize) + o),
            |o| _op10(((iscan) * 2_isize) + o),
        );
        count -= 8;
    }
    _op11(0_isize, get_accumulated_eob_core(&mut eob));
}

#[target_feature(enable = "sse4.1")]
pub unsafe extern "C-unwind" fn av1_highbd_quantize_fp_sse4_1(
    coeff_ptr: *const i32,
    mut count: isize,
    zbin_ptr: *const i16,
    round_ptr: *const i16,
    quant_ptr: *const i16,
    quant_shift_ptr: *const i16,
    qcoeff_ptr: *mut i32,
    dqcoeff_ptr: *mut i32,
    dequant_ptr: *const i16,
    eob_ptr: *mut u16,
    scan: *const i16,
    mut iscan: *const i16,
    log_scale: i32,
) {
    // SAFETY: Caller guarantees x86-64 `sse4.1` is available and pointer arguments (`coeff_ptr`, `zbin_ptr`, `round_ptr`, `quant_ptr`, `quant_shift_ptr`, `qcoeff_ptr`, `dqcoeff_ptr`, `dequant_ptr`, `eob_ptr`, `scan`, `iscan`) are valid for the region and alignment accessed by `av1_highbd_quantize_fp_sse4_1`.
    av1_highbd_quantize_fp_sse4_1_body(
        (_rdu_bn([coeff_ptr, qcoeff_ptr.cast_const()]), count),
        (_rd_n([round_ptr, quant_ptr, dequant_ptr]), log_scale),
        (_rdm_n([qcoeff_ptr, dqcoeff_ptr]), _wbytes(qcoeff_ptr)),
        (_wbytes(dqcoeff_ptr), _rdu_b(iscan), _wr(eob_ptr)),
        |a0, o0, a1, o1, a2, a3, o3, a4, a5, o6, o7| unsafe {
            quantize_coeff_phase2(
                a0.as_mut_ptr().offset(o0),
                a1.as_mut_ptr().offset(o1),
                a2 as *const _,
                a3.as_ptr().offset(o3),
                a4,
                a5,
                qcoeff_ptr.offset(o6),
                dqcoeff_ptr.offset(o7),
            )
        },
    );
}
