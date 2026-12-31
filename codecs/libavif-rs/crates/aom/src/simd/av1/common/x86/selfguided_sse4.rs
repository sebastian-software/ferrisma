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

// Translated from upstream/aom/av1/common/x86/selfguided_sse4.c (ADR 0056, ADR 0058).
// Upstream compiles it with -msse41. The functions were
// transliterated with a typing-aware C-subset printer (not C2Rust) and
// reviewed against the C function by function: the same sequence of intrinsic
// and helper calls, constants and operators in order (ADR 0058).
// The restoration and filter macros of av1/common/restoration.h, aom_dsp/aom_filter.h,
// av1/common/enums.h, aom_dsp/aom_dsp_common.h, aom_ports/mem.h and av1/common/convolve.h
// are expanded with the C preprocessor before printing (tools/x86_c2r/c2r.py `cpp`).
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

use crate::aom_mem::aom_mem::{aom_free, aom_memalign};
use crate::av1::common::restoration::{
    av1_decode_xq, av1_one_by_x, av1_sgr_params, av1_x_by_xplus1,
};
use crate::simd::aom_dsp__x86__intrapred_avx2::ptr_ops::*;
use crate::simd::aom_dsp__x86__synonyms::*;
use crate::types::sgr_params_type;
use core::arch::x86_64::*;

// Load 4 bytes from the possibly-misaligned pointer p, extend each byte to
// 32-bit precision and return them in an SSE register.
#[inline]
#[target_feature(enable = "sse4.1")]
fn xx_load_extend_8_32_body(_op0: impl Fn(isize) -> i32) -> __m128i {
    return _mm_cvtepu8_epi32(_mm_cvtsi32_si128(_op0(0_isize)));
}

// Load 4 halfwords from the possibly-misaligned pointer p, extend each
// halfword to 32-bit precision and return them in an SSE register.
#[inline]
#[target_feature(enable = "sse4.1")]
fn xx_load_extend_16_32_body(_op0: impl Fn(isize) -> i64) -> __m128i {
    return _mm_cvtepu16_epi32(_mm_cvtsi64_si128(_op0(0_isize)));
}

// Compute the scan of an SSE register holding 4 32-bit integers. If the
// register holds x0..x3 then the scan will hold x0, x0+x1, x0+x1+x2,
// x0+x1+x2+x3
#[inline]
#[target_feature(enable = "sse4.1")]
fn scan_32(x: __m128i) -> __m128i {
    let x01: __m128i = _mm_add_epi32(x, _mm_slli_si128::<4>(x));
    return _mm_add_epi32(x01, _mm_slli_si128::<8>(x01));
}

// Compute two integral images from src. B sums elements; A sums their
// squares. The images are offset by one pixel, so will have width and height
// equal to width + 1, height + 1 and the first row and column will be zero.
//
// A+1 and B+1 should be aligned to 16 bytes. buf_stride should be a multiple
// of 4.
#[inline]
#[target_feature(enable = "sse4.1")]
fn integral_images_body(
    (src_stride, width, height, buf_stride): (i32, i32, i32, i32),
    _op0: impl Fn(isize) -> i32,
    _op1: impl Fn(isize, u8, usize),
    _op2: impl Fn(isize) -> i32,
    _op3: impl Fn(isize, u8, usize),
    _op4: impl Fn(isize, i32),
    _op5: impl Fn(isize, i32),
    _op6: impl Fn(isize) -> __m128i,
    _op7: impl Fn(isize) -> __m128i,
    _op8: impl Fn(isize) -> i32,
    _op9: impl Fn(isize, __m128i),
    _op10: impl Fn(isize, __m128i),
) {
    // Write out the zero top row
    _op1(
        0_isize,
        0,
        core::mem::size_of::<i32>() * (width + 1) as usize,
    );
    _op3(
        0_isize,
        0,
        core::mem::size_of::<i32>() * (width + 1) as usize,
    );
    let zero: __m128i = _mm_setzero_si128();
    for i in 0..height {
        // Zero the left column.
        _op4(((i + 1) * buf_stride) as isize, 0);
        _op5(
            ((i + 1) * buf_stride) as isize,
            _op2(((i + 1) * buf_stride) as isize),
        );
        // ldiff is the difference H - D where H is the output sample immediately
        // to the left and D is the output sample above it. These are scalars,
        // replicated across the four lanes.
        let mut ldiff1: __m128i = zero;
        let mut ldiff2: __m128i = zero;
        for j in (0..width).step_by(4) {
            let ABj: i32 = 1 + j;
            let above1: __m128i = _op6((ABj as isize) + ((i * buf_stride) as isize));
            let above2: __m128i = _op7((ABj as isize) + ((i * buf_stride) as isize));
            let x1: __m128i = xx_load_extend_8_32_body(|o| {
                _op8(((j as isize) + ((i * src_stride) as isize)) + o)
            });
            let x2: __m128i = _mm_madd_epi16(x1, x1);
            let sc1: __m128i = scan_32(x1);
            let sc2: __m128i = scan_32(x2);
            let row1: __m128i = _mm_add_epi32(_mm_add_epi32(sc1, above1), ldiff1);
            let row2: __m128i = _mm_add_epi32(_mm_add_epi32(sc2, above2), ldiff2);
            _op9((ABj as isize) + (((i + 1) * buf_stride) as isize), row1);
            _op10((ABj as isize) + (((i + 1) * buf_stride) as isize), row2);
            // Calculate the new H - D.
            ldiff1 = _mm_shuffle_epi32::<0xff>(_mm_sub_epi32(row1, above1));
            ldiff2 = _mm_shuffle_epi32::<0xff>(_mm_sub_epi32(row2, above2));
        }
    }
}

// Compute two integral images from src. B sums elements; A sums their squares
//
// A and B should be aligned to 16 bytes. buf_stride should be a multiple of 4.
#[inline]
#[target_feature(enable = "sse4.1")]
fn integral_images_highbd_body(
    (src_stride, width, height, buf_stride): (i32, i32, i32, i32),
    _op0: impl Fn(isize) -> i32,
    _op1: impl Fn(isize, u8, usize),
    _op2: impl Fn(isize) -> i32,
    _op3: impl Fn(isize, u8, usize),
    _op4: impl Fn(isize, i32),
    _op5: impl Fn(isize, i32),
    _op6: impl Fn(isize) -> __m128i,
    _op7: impl Fn(isize) -> __m128i,
    _op8: impl Fn(isize) -> i64,
    _op9: impl Fn(isize, __m128i),
    _op10: impl Fn(isize, __m128i),
) {
    // Write out the zero top row
    _op1(
        0_isize,
        0,
        core::mem::size_of::<i32>() * (width + 1) as usize,
    );
    _op3(
        0_isize,
        0,
        core::mem::size_of::<i32>() * (width + 1) as usize,
    );
    let zero: __m128i = _mm_setzero_si128();
    for i in 0..height {
        // Zero the left column.
        _op4(((i + 1) * buf_stride) as isize, 0);
        _op5(
            ((i + 1) * buf_stride) as isize,
            _op2(((i + 1) * buf_stride) as isize),
        );
        // ldiff is the difference H - D where H is the output sample immediately
        // to the left and D is the output sample above it. These are scalars,
        // replicated across the four lanes.
        let mut ldiff1: __m128i = zero;
        let mut ldiff2: __m128i = zero;
        for j in (0..width).step_by(4) {
            let ABj: i32 = 1 + j;
            let above1: __m128i = _op6((ABj as isize) + ((i * buf_stride) as isize));
            let above2: __m128i = _op7((ABj as isize) + ((i * buf_stride) as isize));
            let x1: __m128i = xx_load_extend_16_32_body(|o| {
                _op8((((j as isize) + ((i * src_stride) as isize)) * 2_isize) + o)
            });
            let x2: __m128i = _mm_madd_epi16(x1, x1);
            let sc1: __m128i = scan_32(x1);
            let sc2: __m128i = scan_32(x2);
            let row1: __m128i = _mm_add_epi32(_mm_add_epi32(sc1, above1), ldiff1);
            let row2: __m128i = _mm_add_epi32(_mm_add_epi32(sc2, above2), ldiff2);
            _op9((ABj as isize) + (((i + 1) * buf_stride) as isize), row1);
            _op10((ABj as isize) + (((i + 1) * buf_stride) as isize), row2);
            // Calculate the new H - D.
            ldiff1 = _mm_shuffle_epi32::<0xff>(_mm_sub_epi32(row1, above1));
            ldiff2 = _mm_shuffle_epi32::<0xff>(_mm_sub_epi32(row2, above2));
        }
    }
}

// Compute 4 values of boxsum from the given integral image. ii should point
// at the middle of the box (for the first value). r is the box radius.
#[inline]
#[target_feature(enable = "sse4.1")]
fn boxsum_from_ii_body((stride, r): (i32, i32), _op0: impl Fn(isize) -> __m128i) -> __m128i {
    let tl: __m128i = _op0(-((r + 1) as isize) - (((r + 1) * stride) as isize));
    let tr: __m128i = _op0(((r + 0) as isize) - (((r + 1) * stride) as isize));
    let bl: __m128i = _op0(-((r + 1) as isize) + ((r * stride) as isize));
    let br: __m128i = _op0(((r + 0) as isize) + ((r * stride) as isize));
    let u: __m128i = _mm_sub_epi32(tr, tl);
    let v: __m128i = _mm_sub_epi32(br, bl);
    return _mm_sub_epi32(v, u);
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn round_for_shift(shift: u32) -> __m128i {
    return _mm_set1_epi32((1 << shift) >> 1);
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn compute_p(sum1: __m128i, sum2: __m128i, bit_depth: i32, n: i32) -> __m128i {
    let mut an: __m128i;
    let mut bb: __m128i;
    if bit_depth > 8 {
        let rounding_a: __m128i = round_for_shift((2 * (bit_depth - 8)) as u32);
        let rounding_b: __m128i = round_for_shift((bit_depth - 8) as u32);
        let shift_a: __m128i = _mm_cvtsi32_si128(2 * (bit_depth - 8));
        let shift_b: __m128i = _mm_cvtsi32_si128(bit_depth - 8);
        let a: __m128i = _mm_srl_epi32(_mm_add_epi32(sum2, rounding_a), shift_a);
        let b: __m128i = _mm_srl_epi32(_mm_add_epi32(sum1, rounding_b), shift_b);
        // b < 2^14, so we can use a 16-bit madd rather than a 32-bit
        // mullo to square it
        bb = _mm_madd_epi16(b, b);
        an = _mm_max_epi32(_mm_mullo_epi32(a, _mm_set1_epi32(n)), bb);
    } else {
        bb = _mm_madd_epi16(sum1, sum1);
        an = _mm_mullo_epi32(sum2, _mm_set1_epi32(n));
    }
    return _mm_sub_epi32(an, bb);
}

// Assumes that C, D are integral images for the original buffer which has been
// extended to have a padding of SGRPROJ_BORDER_VERT/SGRPROJ_BORDER_HORZ pixels
// on the sides. A, B, C, D point at logical position (0, 0).
#[inline]
#[target_feature(enable = "sse4.1")]
fn calc_ab_body(
    (width, height, buf_stride, bit_depth, sgr_params_idx, radius_idx): (
        i32,
        i32,
        i32,
        i32,
        i32,
        i32,
    ),
    _op0: impl Fn(isize, usize) -> i32,
    _op1: impl Fn(isize, usize) -> i32,
    _op2: impl Fn(isize) -> __m128i,
    _op3: impl Fn(isize) -> __m128i,
    _op4: impl Fn(isize, __m128i),
    _op5: impl Fn(isize, __m128i),
) {
    let mut params: isize = sgr_params_idx as isize;
    let r: i32 = _op0(params, radius_idx as usize);
    let n: i32 = (2 * r + 1) * (2 * r + 1);
    let s: __m128i = _mm_set1_epi32(_op1(params, radius_idx as usize));
    // one_over_n[n-1] is 2^12/n, so easily fits in an int16
    let one_over_n: __m128i = _mm_set1_epi32(av1_one_by_x[(n - 1) as usize]);
    let rnd_z: __m128i = round_for_shift(20);
    let rnd_res: __m128i = round_for_shift(12);
    // Set up masks
    let ones32: __m128i = _mm_set_epi32(0, 0, !0, !0);
    let mut mask: [__m128i; 4] = [_mm_setzero_si128(); 4];
    for idx in 0..4 {
        let shift: __m128i = _mm_cvtsi32_si128(8 * (4 - idx));
        mask[idx as usize] = _mm_cvtepi8_epi32(_mm_srl_epi64(ones32, shift));
    }
    for i in -1..height + 1 {
        for j in (-1..width + 1).step_by(4) {
            let mut Cij: isize = ((i * buf_stride) as isize) + (j as isize);
            let mut Dij: isize = ((i * buf_stride) as isize) + (j as isize);
            let mut sum1: __m128i = boxsum_from_ii_body((buf_stride, r), |o| _op2((Dij) + o));
            let mut sum2: __m128i = boxsum_from_ii_body((buf_stride, r), |o| _op3((Cij) + o));
            // When width + 2 isn't a multiple of 4, sum1 and sum2 will contain
            // some uninitialised data in their upper words. We use a mask to
            // ensure that these bits are set to 0.
            let mut idx: i32 = if 4 < width + 1 - j { 4 } else { width + 1 - j };
            debug_assert!(idx >= 1);
            if idx < 4 {
                sum1 = _mm_and_si128(mask[idx as usize], sum1);
                sum2 = _mm_and_si128(mask[idx as usize], sum2);
            }
            let p: __m128i = compute_p(sum1, sum2, bit_depth, n);
            let z: __m128i = _mm_min_epi32(
                _mm_srli_epi32::<{ 20 }>(_mm_add_epi32(_mm_mullo_epi32(p, s), rnd_z)),
                _mm_set1_epi32(255),
            );
            // 'Gather' type instructions are not available pre-AVX2, so synthesize a
            // gather using scalar loads.
            let a_res: __m128i = _mm_set_epi32(
                av1_x_by_xplus1[_mm_extract_epi32::<3>(z) as usize],
                av1_x_by_xplus1[_mm_extract_epi32::<2>(z) as usize],
                av1_x_by_xplus1[_mm_extract_epi32::<1>(z) as usize],
                av1_x_by_xplus1[_mm_extract_epi32::<0>(z) as usize],
            );
            _op4(((i * buf_stride) as isize) + (j as isize), a_res);
            let a_complement: __m128i = _mm_sub_epi32(_mm_set1_epi32(1 << 8), a_res);
            // sum1 might have lanes greater than 2^15, so we can't use madd to do
            // multiplication involving sum1. However, a_complement and one_over_n
            // are both less than 256, so we can multiply them first.
            let a_comp_over_n: __m128i = _mm_madd_epi16(a_complement, one_over_n);
            let b_int: __m128i = _mm_mullo_epi32(a_comp_over_n, sum1);
            let b_res: __m128i = _mm_srli_epi32::<{ 12 }>(_mm_add_epi32(b_int, rnd_res));
            _op5(((i * buf_stride) as isize) + (j as isize), b_res);
        }
    }
}

// Calculate 4 values of the "cross sum" starting at buf. This is a 3x3 filter
// where the outer four corners have weight 3 and all other pixels have weight
// 4.
//
// Pixels are indexed like this:
// xtl  xt   xtr
// xl    x   xr
// xbl  xb   xbr
//
// buf points to x
//
// fours = xl + xt + xr + xb + x
// threes = xtl + xtr + xbr + xbl
// cross_sum = 4 * fours + 3 * threes
//           = 4 * (fours + threes) - threes
//           = (fours + threes) << 2 - threes
#[inline]
#[target_feature(enable = "sse4.1")]
fn cross_sum_body(stride: i32, _op0: impl Fn(isize) -> __m128i) -> __m128i {
    let xtl: __m128i = _op0(-1_isize - (stride as isize));
    let xt: __m128i = _op0(-(stride as isize));
    let xtr: __m128i = _op0(1_isize - (stride as isize));
    let xl: __m128i = _op0(-1_isize);
    let x: __m128i = _op0(0_isize);
    let xr: __m128i = _op0(1_isize);
    let xbl: __m128i = _op0(-1_isize + (stride as isize));
    let xb: __m128i = _op0(stride as isize);
    let xbr: __m128i = _op0(1_isize + (stride as isize));
    let fours: __m128i = _mm_add_epi32(
        xl,
        _mm_add_epi32(xt, _mm_add_epi32(xr, _mm_add_epi32(xb, x))),
    );
    let threes: __m128i = _mm_add_epi32(xtl, _mm_add_epi32(xtr, _mm_add_epi32(xbr, xbl)));
    return _mm_sub_epi32(
        _mm_slli_epi32::<{ 2 }>(_mm_add_epi32(fours, threes)),
        threes,
    );
}

// The final filter for self-guided restoration. Computes a weighted average
// across A, B with "cross sums" (see cross_sum implementation above).
#[inline]
#[target_feature(enable = "sse4.1")]
fn final_filter_body<_F0: Fn(usize, isize) -> __m128i, _F1: Fn(isize, __m128i)>(
    (_op0, dst_stride, buf_stride, dgd_stride): (_F0, i32, i32, i32),
    (_op3, height, highbd, width): (_F1, i32, i32, i32),
    _op2: impl Fn((bool, isize)) -> i64,
) {
    let nb: i32 = 5;
    let rounding: __m128i = round_for_shift((8 + nb - 4) as u32);
    let mut dgd_real: (bool, isize) = if highbd != 0 {
        (false, 0_isize)
    } else {
        (true, 0_isize)
    };
    for i in 0..height {
        for j in (0..width).step_by(4) {
            let a: __m128i = cross_sum_body(buf_stride, |o| {
                _op0(0, (((i * buf_stride) as isize) + (j as isize)) + o)
            });
            let b: __m128i = cross_sum_body(buf_stride, |o| {
                _op0(1, (((i * buf_stride) as isize) + (j as isize)) + o)
            });
            let raw: __m128i = _mm_cvtsi64_si128(_op2({
                let _p = dgd_real;
                (_p.0, _p.1 + (((i * dgd_stride + j) << highbd) as isize))
            }));
            let src: __m128i = if highbd != 0 {
                _mm_cvtepu16_epi32(raw)
            } else {
                _mm_cvtepu8_epi32(raw)
            };
            let mut v: __m128i = _mm_add_epi32(_mm_madd_epi16(a, src), b);
            let mut w: __m128i =
                _mm_sra_epi32(_mm_add_epi32(v, rounding), _mm_cvtsi32_si128(8 + nb - 4));
            _op3(((i * dst_stride) as isize) + (j as isize), w);
        }
    }
}

#[inline]
#[target_feature(enable = "sse4.1")]
unsafe fn final_filter(
    dst: *mut i32,
    dst_stride: i32,
    A: *const i32,
    B: *const i32,
    buf_stride: i32,
    dgd8: *const core::ffi::c_void,
    dgd_stride: i32,
    width: i32,
    height: i32,
    highbd: i32,
) {
    // SAFETY: Caller guarantees x86-64 `sse4.1` is available and pointer arguments (`dst`, `A`, `B`, `dgd8`) are valid for the region and alignment accessed by `final_filter`.
    let _b_4 = ((dgd8 as usize) << 1) as *mut u16;
    let _s0 = |(s, o): (bool, isize)| unsafe {
        if s {
            dgd8.offset(o) as *const i64
        } else {
            _b_4.byte_offset(o) as *const i64
        }
    };
    final_filter_body(
        (_rdu_n([A, B]), dst_stride, buf_stride, dgd_stride),
        (_wru(dst), height, highbd, width),
        |(s, o)| unsafe { core::ptr::read_unaligned(_s0((s, o))) },
    );
}

// Assumes that C, D are integral images for the original buffer which has been
// extended to have a padding of SGRPROJ_BORDER_VERT/SGRPROJ_BORDER_HORZ pixels
// on the sides. A, B, C, D point at logical position (0, 0).
#[inline]
#[target_feature(enable = "sse4.1")]
fn calc_ab_fast_body(
    (width, height, buf_stride, bit_depth, sgr_params_idx, radius_idx): (
        i32,
        i32,
        i32,
        i32,
        i32,
        i32,
    ),
    _op0: impl Fn(isize, usize) -> i32,
    _op1: impl Fn(isize, usize) -> i32,
    _op2: impl Fn(isize) -> __m128i,
    _op3: impl Fn(isize) -> __m128i,
    _op4: impl Fn(isize, __m128i),
    _op5: impl Fn(isize, __m128i),
) {
    let mut params: isize = sgr_params_idx as isize;
    let r: i32 = _op0(params, radius_idx as usize);
    let n: i32 = (2 * r + 1) * (2 * r + 1);
    let s: __m128i = _mm_set1_epi32(_op1(params, radius_idx as usize));
    // one_over_n[n-1] is 2^12/n, so easily fits in an int16
    let one_over_n: __m128i = _mm_set1_epi32(av1_one_by_x[(n - 1) as usize]);
    let rnd_z: __m128i = round_for_shift(20);
    let rnd_res: __m128i = round_for_shift(12);
    // Set up masks
    let ones32: __m128i = _mm_set_epi32(0, 0, !0, !0);
    let mut mask: [__m128i; 4] = [_mm_setzero_si128(); 4];
    for idx in 0..4 {
        let shift: __m128i = _mm_cvtsi32_si128(8 * (4 - idx));
        mask[idx as usize] = _mm_cvtepi8_epi32(_mm_srl_epi64(ones32, shift));
    }
    for i in (-1..height + 1).step_by(2) {
        for j in (-1..width + 1).step_by(4) {
            let mut Cij: isize = ((i * buf_stride) as isize) + (j as isize);
            let mut Dij: isize = ((i * buf_stride) as isize) + (j as isize);
            let mut sum1: __m128i = boxsum_from_ii_body((buf_stride, r), |o| _op2((Dij) + o));
            let mut sum2: __m128i = boxsum_from_ii_body((buf_stride, r), |o| _op3((Cij) + o));
            // When width + 2 isn't a multiple of 4, sum1 and sum2 will contain
            // some uninitialised data in their upper words. We use a mask to
            // ensure that these bits are set to 0.
            let mut idx: i32 = if 4 < width + 1 - j { 4 } else { width + 1 - j };
            debug_assert!(idx >= 1);
            if idx < 4 {
                sum1 = _mm_and_si128(mask[idx as usize], sum1);
                sum2 = _mm_and_si128(mask[idx as usize], sum2);
            }
            let p: __m128i = compute_p(sum1, sum2, bit_depth, n);
            let z: __m128i = _mm_min_epi32(
                _mm_srli_epi32::<{ 20 }>(_mm_add_epi32(_mm_mullo_epi32(p, s), rnd_z)),
                _mm_set1_epi32(255),
            );
            // 'Gather' type instructions are not available pre-AVX2, so synthesize a
            // gather using scalar loads.
            let a_res: __m128i = _mm_set_epi32(
                av1_x_by_xplus1[_mm_extract_epi32::<3>(z) as usize],
                av1_x_by_xplus1[_mm_extract_epi32::<2>(z) as usize],
                av1_x_by_xplus1[_mm_extract_epi32::<1>(z) as usize],
                av1_x_by_xplus1[_mm_extract_epi32::<0>(z) as usize],
            );
            _op4(((i * buf_stride) as isize) + (j as isize), a_res);
            let a_complement: __m128i = _mm_sub_epi32(_mm_set1_epi32(1 << 8), a_res);
            // sum1 might have lanes greater than 2^15, so we can't use madd to do
            // multiplication involving sum1. However, a_complement and one_over_n
            // are both less than 256, so we can multiply them first.
            let a_comp_over_n: __m128i = _mm_madd_epi16(a_complement, one_over_n);
            let b_int: __m128i = _mm_mullo_epi32(a_comp_over_n, sum1);
            let b_res: __m128i = _mm_srli_epi32::<{ 12 }>(_mm_add_epi32(b_int, rnd_res));
            _op5(((i * buf_stride) as isize) + (j as isize), b_res);
        }
    }
}

// Calculate 4 values of the "cross sum" starting at buf.
//
// Pixels are indexed like this:
// xtl  xt   xtr
//  -   buf   -
// xbl  xb   xbr
//
// Pixels are weighted like this:
//  5    6    5
//  0    0    0
//  5    6    5
//
// fives = xtl + xtr + xbl + xbr
// sixes = xt + xb
// cross_sum = 6 * sixes + 5 * fives
//           = 5 * (fives + sixes) - sixes
//           = (fives + sixes) << 2 + (fives + sixes) + sixes
#[inline]
#[target_feature(enable = "sse4.1")]
fn cross_sum_fast_even_row_body(stride: i32, _op0: impl Fn(isize) -> __m128i) -> __m128i {
    let xtl: __m128i = _op0(-1_isize - (stride as isize));
    let xt: __m128i = _op0(-(stride as isize));
    let xtr: __m128i = _op0(1_isize - (stride as isize));
    let xbl: __m128i = _op0(-1_isize + (stride as isize));
    let xb: __m128i = _op0(stride as isize);
    let xbr: __m128i = _op0(1_isize + (stride as isize));
    let fives: __m128i = _mm_add_epi32(xtl, _mm_add_epi32(xtr, _mm_add_epi32(xbr, xbl)));
    let sixes: __m128i = _mm_add_epi32(xt, xb);
    let fives_plus_sixes: __m128i = _mm_add_epi32(fives, sixes);
    return _mm_add_epi32(
        _mm_add_epi32(_mm_slli_epi32::<{ 2 }>(fives_plus_sixes), fives_plus_sixes),
        sixes,
    );
}

// Calculate 4 values of the "cross sum" starting at buf.
//
// Pixels are indexed like this:
// xl    x   xr
//
// Pixels are weighted like this:
//  5    6    5
//
// buf points to x
//
// fives = xl + xr
// sixes = x
// cross_sum = 5 * fives + 6 * sixes
//           = 4 * (fives + sixes) + (fives + sixes) + sixes
//           = (fives + sixes) << 2 + (fives + sixes) + sixes
#[inline]
#[target_feature(enable = "sse4.1")]
fn cross_sum_fast_odd_row_body(_op0: impl Fn(isize) -> __m128i) -> __m128i {
    let xl: __m128i = _op0(-1_isize);
    let x: __m128i = _op0(0_isize);
    let xr: __m128i = _op0(1_isize);
    let fives: __m128i = _mm_add_epi32(xl, xr);
    let sixes: __m128i = x;
    let fives_plus_sixes: __m128i = _mm_add_epi32(fives, sixes);
    return _mm_add_epi32(
        _mm_add_epi32(_mm_slli_epi32::<{ 2 }>(fives_plus_sixes), fives_plus_sixes),
        sixes,
    );
}

// The final filter for the self-guided restoration. Computes a
// weighted average across A, B with "cross sums" (see cross_sum_...
// implementations above).
#[inline]
#[target_feature(enable = "sse4.1")]
fn final_filter_fast_body<_F0: Fn(usize, isize) -> __m128i, _F1: Fn(isize, __m128i)>(
    (_op0, dst_stride, buf_stride, dgd_stride): (_F0, i32, i32, i32),
    (_op3, height, highbd, width): (_F1, i32, i32, i32),
    _op2: impl Fn((bool, isize)) -> i64,
) {
    let nb0: i32 = 5;
    let nb1: i32 = 4;
    let rounding0: __m128i = round_for_shift((8 + nb0 - 4) as u32);
    let rounding1: __m128i = round_for_shift((8 + nb1 - 4) as u32);
    let mut dgd_real: (bool, isize) = if highbd != 0 {
        (false, 0_isize)
    } else {
        (true, 0_isize)
    };
    for i in 0..height {
        if !(i & 1 != 0) {
            // even row
            for j in (0..width).step_by(4) {
                let a: __m128i = cross_sum_fast_even_row_body(buf_stride, |o| {
                    _op0(0, (((i * buf_stride) as isize) + (j as isize)) + o)
                });
                let b: __m128i = cross_sum_fast_even_row_body(buf_stride, |o| {
                    _op0(1, (((i * buf_stride) as isize) + (j as isize)) + o)
                });
                let raw: __m128i = _mm_cvtsi64_si128(_op2({
                    let _p = dgd_real;
                    (_p.0, _p.1 + (((i * dgd_stride + j) << highbd) as isize))
                }));
                let src: __m128i = if highbd != 0 {
                    _mm_cvtepu16_epi32(raw)
                } else {
                    _mm_cvtepu8_epi32(raw)
                };
                let mut v: __m128i = _mm_add_epi32(_mm_madd_epi16(a, src), b);
                let mut w: __m128i =
                    _mm_sra_epi32(_mm_add_epi32(v, rounding0), _mm_cvtsi32_si128(8 + nb0 - 4));
                _op3(((i * dst_stride) as isize) + (j as isize), w);
            }
        } else {
            // odd row
            for j in (0..width).step_by(4) {
                let a: __m128i = cross_sum_fast_odd_row_body(|o| {
                    _op0(0, (((i * buf_stride) as isize) + (j as isize)) + o)
                });
                let b: __m128i = cross_sum_fast_odd_row_body(|o| {
                    _op0(1, (((i * buf_stride) as isize) + (j as isize)) + o)
                });
                let raw: __m128i = _mm_cvtsi64_si128(_op2({
                    let _p = dgd_real;
                    (_p.0, _p.1 + (((i * dgd_stride + j) << highbd) as isize))
                }));
                let src: __m128i = if highbd != 0 {
                    _mm_cvtepu16_epi32(raw)
                } else {
                    _mm_cvtepu8_epi32(raw)
                };
                let mut v: __m128i = _mm_add_epi32(_mm_madd_epi16(a, src), b);
                let mut w: __m128i =
                    _mm_sra_epi32(_mm_add_epi32(v, rounding1), _mm_cvtsi32_si128(8 + nb1 - 4));
                _op3(((i * dst_stride) as isize) + (j as isize), w);
            }
        }
    }
}

#[inline]
#[target_feature(enable = "sse4.1")]
unsafe fn final_filter_fast(
    dst: *mut i32,
    dst_stride: i32,
    A: *const i32,
    B: *const i32,
    buf_stride: i32,
    dgd8: *const core::ffi::c_void,
    dgd_stride: i32,
    width: i32,
    height: i32,
    highbd: i32,
) {
    // SAFETY: Caller guarantees x86-64 `sse4.1` is available and pointer arguments (`dst`, `A`, `B`, `dgd8`) are valid for the region and alignment accessed by `final_filter_fast`.
    let _b_4 = ((dgd8 as usize) << 1) as *mut u16;
    let _s0 = |(s, o): (bool, isize)| unsafe {
        if s {
            dgd8.offset(o) as *const i64
        } else {
            _b_4.byte_offset(o) as *const i64
        }
    };
    final_filter_fast_body(
        (_rdu_n([A, B]), dst_stride, buf_stride, dgd_stride),
        (_wru(dst), height, highbd, width),
        |(s, o)| unsafe { core::ptr::read_unaligned(_s0((s, o))) },
    );
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn av1_selfguided_restoration_sse4_1_body<
    _F0: Fn(isize) -> i64,
    _F1: Fn(isize) -> __m128i,
    _F2: Fn(isize) -> __m128i,
    _F3: Fn(isize) -> i32,
    _F4: Fn(isize, u8, usize),
    _F5: Fn(isize) -> i32,
    _F6: Fn(isize, __m128i),
    _F7: Fn(isize, __m128i),
    _F8: Fn(isize, i32),
>(
    (_op4, _op3): (_F0, _F1),
    (_op9, _op0, height): (_F2, _F3, i32),
    (sgr_params_idx, _op1, dgd_stride, flt_stride): (i32, _F4, i32, i32),
    (_op6, bit_depth, _op5, _op10, _op2): (_F5, i32, _F6, _F7, _F8),
    (highbd, width): (i32, i32),
    _op7: impl Fn(isize, usize) -> i32,
    _op8: impl Fn(isize, usize) -> i32,
    _op11: impl Fn(i32, isize, isize, i32, i32, i32, i32, i32),
    _op12: impl Fn(i32, isize, isize, i32, i32, i32, i32, i32),
) -> i32 {
    _op1(
        0_isize,
        0,
        4 * core::mem::size_of::<i32>() * ((64 + 3 * 2 + 20) * (64 + 3 * 2 + 20)) as usize,
    );
    let width_ext: i32 = width + 2 * 3;
    let height_ext: i32 = height + 2 * 3;
    // Adjusting the stride of A and B here appears to avoid bad cache effects,
    // leading to a significant speed improvement.
    // We also align the stride to a multiple of 16 bytes for efficiency.
    let mut buf_stride: i32 = ((width_ext + 3) & !3) + 16;
    // The "tl" pointers point at the top-left of the initialised data for the
    // array. Adding 3 here ensures that column 1 is 16-byte aligned.
    let mut Atl: isize = ((0 * ((64 + 3 * 2 + 20) * (64 + 3 * 2 + 20))) as isize) + 3_isize;
    let mut Btl: isize = ((1 * ((64 + 3 * 2 + 20) * (64 + 3 * 2 + 20))) as isize) + 3_isize;
    let mut Ctl: isize = ((2 * ((64 + 3 * 2 + 20) * (64 + 3 * 2 + 20))) as isize) + 3_isize;
    let mut Dtl: isize = ((3 * ((64 + 3 * 2 + 20) * (64 + 3 * 2 + 20))) as isize) + 3_isize;
    // The "0" pointers are (- SGRPROJ_BORDER_VERT, -SGRPROJ_BORDER_HORZ). Note
    // there's a zero row and column in A, B (integral images), so we move down
    // and right one for them.
    let buf_diag_border: i32 = 3 + buf_stride * 3;
    let mut A0: isize = Atl + 1_isize + (buf_stride as isize);
    let mut B0: isize = Btl + 1_isize + (buf_stride as isize);
    let mut C0: isize = Ctl + 1_isize + (buf_stride as isize);
    let mut D0: isize = Dtl + 1_isize + (buf_stride as isize);
    // Finally, A, B, C, D point at position (0, 0).
    let mut A: isize = A0 + (buf_diag_border as isize);
    let mut B: isize = B0 + (buf_diag_border as isize);
    let mut C: isize = C0 + (buf_diag_border as isize);
    let mut D: isize = D0 + (buf_diag_border as isize);
    let dgd_diag_border: i32 = 3 + dgd_stride * 3;
    let mut dgd0: isize = -(dgd_diag_border as isize);
    // Generate integral images from the input. C will contain sums of squares; D
    // will contain just sums
    if highbd != 0 {
        integral_images_highbd_body(
            (dgd_stride, width_ext, height_ext, buf_stride),
            |o| _op0((Ctl) + o),
            |o, v, n| _op1((Ctl) + o, v, n),
            |o| _op0((Dtl) + o),
            |o, v, n| _op1((Dtl) + o, v, n),
            |o, v| _op2((Dtl) + o, v),
            |o, v| _op2((Ctl) + o, v),
            |o| _op3((Dtl) + o),
            |o| _op3((Ctl) + o),
            |o| _op4(((dgd0) * 2_isize) + o),
            |o, v| _op5((Dtl) + o, v),
            |o, v| _op5((Ctl) + o, v),
        );
    } else {
        integral_images_body(
            (dgd_stride, width_ext, height_ext, buf_stride),
            |o| _op0((Ctl) + o),
            |o, v, n| _op1((Ctl) + o, v, n),
            |o| _op0((Dtl) + o),
            |o, v, n| _op1((Dtl) + o, v, n),
            |o, v| _op2((Dtl) + o, v),
            |o, v| _op2((Ctl) + o, v),
            |o| _op3((Dtl) + o),
            |o| _op3((Ctl) + o),
            |o| _op6((dgd0) + o),
            |o, v| _op5((Dtl) + o, v),
            |o, v| _op5((Ctl) + o, v),
        );
    }
    let mut params: isize = sgr_params_idx as isize;
    // Write to flt0 and flt1
    // If params->r == 0 we skip the corresponding filter. We only allow one of
    // the radii to be 0, as having both equal to 0 would be equivalent to
    // skipping SGR entirely.
    debug_assert!(!(_op7(params, 0 as usize) == 0 && _op7(params, 1 as usize) == 0));
    debug_assert!(_op7(params, 0 as usize) < (if 3 < 3 { 3 } else { 3 }));
    debug_assert!(_op7(params, 1 as usize) < (if 3 < 3 { 3 } else { 3 }));
    if _op7(params, 0 as usize) > 0 {
        calc_ab_fast_body(
            (width, height, buf_stride, bit_depth, sgr_params_idx, 0),
            &_op7,
            &_op8,
            |o| _op9((D) + o),
            |o| _op9((C) + o),
            |o, v| _op10((A) + o, v),
            |o, v| _op10((B) + o, v),
        );
        _op11(
            flt_stride, A, B, buf_stride, dgd_stride, width, height, highbd,
        );
    }
    if _op7(params, 1 as usize) > 0 {
        calc_ab_body(
            (width, height, buf_stride, bit_depth, sgr_params_idx, 1),
            &_op7,
            &_op8,
            |o| _op9((D) + o),
            |o| _op9((C) + o),
            |o, v| _op10((A) + o, v),
            |o, v| _op10((B) + o, v),
        );
        _op12(
            flt_stride, A, B, buf_stride, dgd_stride, width, height, highbd,
        );
    }
    return 0;
}

#[target_feature(enable = "sse4.1")]
pub unsafe extern "C-unwind" fn av1_selfguided_restoration_sse4_1(
    dgd8: *const u8,
    width: i32,
    height: i32,
    dgd_stride: i32,
    flt0: *mut i32,
    flt1: *mut i32,
    flt_stride: i32,
    sgr_params_idx: i32,
    bit_depth: i32,
    highbd: i32,
) -> i32 {
    // SAFETY: Caller guarantees x86-64 `sse4.1` is available and pointer arguments (`dgd8`, `flt0`, `flt1`) are valid for the region and alignment accessed by `av1_selfguided_restoration_sse4_1`.
    let buf: *mut i32 = aom_memalign(
        16,
        4 * core::mem::size_of::<i32>() * ((64 + 3 * 2 + 20) * (64 + 3 * 2 + 20)) as usize,
    ) as *mut i32;
    if buf.is_null() {
        return -1;
    }
    let _b_4 = ((dgd8 as usize) << 1) as *mut u16;
    let _ret = av1_selfguided_restoration_sse4_1_body(
        (_rdu_b(_b_4.cast_const()), _rda(buf.cast_const())),
        (_rdu(buf.cast_const()), _rd(buf.cast_const()), height),
        (sgr_params_idx, _wbytes(buf), dgd_stride, flt_stride),
        (_rdu(dgd8), bit_depth, _wra(buf), _wru(buf), _wr(buf)),
        (highbd, width),
        |o, i| unsafe { (*av1_sgr_params.as_ptr().offset(o)).r[i] },
        |o, i| unsafe { (*av1_sgr_params.as_ptr().offset(o)).s[i] },
        |a1, o2, o3, a4, a6, a7, a8, a9| unsafe {
            final_filter_fast(
                flt0,
                a1,
                buf.offset(o2) as *const _,
                buf.offset(o3) as *const _,
                a4,
                dgd8 as *const _,
                a6,
                a7,
                a8,
                a9,
            )
        },
        |a1, o2, o3, a4, a6, a7, a8, a9| unsafe {
            final_filter(
                flt1,
                a1,
                buf.offset(o2) as *const _,
                buf.offset(o3) as *const _,
                a4,
                dgd8 as *const _,
                a6,
                a7,
                a8,
                a9,
            )
        },
    );
    aom_free(buf as *mut core::ffi::c_void);
    return _ret;
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn av1_apply_selfguided_restoration_sse4_1_body<
    _F0: Fn(isize) -> __m128i,
    _F1: Fn(isize) -> __m128i,
    _F2: Fn(isize) -> i64,
    _F3: Fn(isize, __m128i),
    _F4: Fn(isize, i64),
>(
    (_op5, _op2): (_F0, _F1),
    (dst_stride, _op3, _op6, _op7, height): (i32, _F2, _F3, _F4, i32),
    (bit_depth, stride, highbd, width, eps): (i32, i32, i32, i32, i32),
    _op0: impl Fn(i32, i32, i32, isize, isize, i32, i32, i32, i32) -> i32,
    _op1: impl Fn(isize, &mut [i32], isize, isize),
    _op4: impl Fn(isize, usize) -> i32,
) -> i32 {
    let mut flt0: isize = 0_isize;
    let mut flt1: isize =
        flt0 + (((256 * 3 / 2 + 2 * 3 + 16) * (256 * 3 / 2 + 2 * 3 + 8)) as isize);
    debug_assert!(width * height <= (256 * 3 / 2 + 2 * 3 + 16) * (256 * 3 / 2 + 2 * 3 + 8));
    let ret: i32 = _op0(
        width, height, stride, flt0, flt1, width, eps, bit_depth, highbd,
    );
    if ret != 0 {
        return ret;
    }
    let mut params: isize = eps as isize;
    let mut xq: [i32; 2] = [0; 2];
    _op1(0_isize, &mut xq[..], 0_isize, params);
    let mut xq0: __m128i = _mm_set1_epi32(xq[0]);
    let mut xq1: __m128i = _mm_set1_epi32(xq[1]);
    for i in 0..height {
        // Calculate output in batches of 8 pixels
        for j in (0..width).step_by(8) {
            let k: i32 = i * width + j;
            let m: i32 = i * dst_stride + j;
            let mut dat8ij: isize = ((i * stride) as isize) + (j as isize);
            let mut src: __m128i;
            if highbd != 0 {
                src = _op2(dat8ij);
            } else {
                src = _mm_cvtepu8_epi16(_mm_cvtsi64_si128(_op3(dat8ij)));
            }
            let u: __m128i = _mm_slli_epi16::<{ 4 }>(src);
            let u_0: __m128i = _mm_cvtepu16_epi32(u);
            let u_1: __m128i = _mm_cvtepu16_epi32(_mm_srli_si128::<8>(u));
            let mut v_0: __m128i = _mm_slli_epi32::<{ 7 }>(u_0);
            let mut v_1: __m128i = _mm_slli_epi32::<{ 7 }>(u_1);
            if _op4(params, 0 as usize) > 0 {
                let f1_0: __m128i = _mm_sub_epi32(_op5(flt0 + (k as isize)), u_0);
                v_0 = _mm_add_epi32(v_0, _mm_mullo_epi32(xq0, f1_0));
                let f1_1: __m128i = _mm_sub_epi32(_op5(flt0 + ((k + 4) as isize)), u_1);
                v_1 = _mm_add_epi32(v_1, _mm_mullo_epi32(xq0, f1_1));
            }
            if _op4(params, 1 as usize) > 0 {
                let f2_0: __m128i = _mm_sub_epi32(_op5(flt1 + (k as isize)), u_0);
                v_0 = _mm_add_epi32(v_0, _mm_mullo_epi32(xq1, f2_0));
                let f2_1: __m128i = _mm_sub_epi32(_op5(flt1 + ((k + 4) as isize)), u_1);
                v_1 = _mm_add_epi32(v_1, _mm_mullo_epi32(xq1, f2_1));
            }
            let rounding: __m128i = round_for_shift((7 + 4) as u32);
            let w_0: __m128i = _mm_srai_epi32::<{ 7 + 4 }>(_mm_add_epi32(v_0, rounding));
            let w_1: __m128i = _mm_srai_epi32::<{ 7 + 4 }>(_mm_add_epi32(v_1, rounding));
            if highbd != 0 {
                // Pack into 16 bits and clamp to [0, 2^bit_depth)
                let tmp: __m128i = _mm_packus_epi32(w_0, w_1);
                let max: __m128i = _mm_set1_epi16(((1 << bit_depth) - 1) as i16);
                let res: __m128i = _mm_min_epi16(tmp, max);
                _op6(m as isize, res);
            } else {
                // Pack into 8 bits and clamp to [0, 256)
                let tmp: __m128i = _mm_packs_epi32(w_0, w_1);
                let res: __m128i = _mm_packus_epi16(tmp, tmp);
                // "don't care" value
                _op7(m as isize, _mm_cvtsi128_si64(res));
            }
        }
    }
    return 0;
}

#[target_feature(enable = "sse4.1")]
pub unsafe extern "C-unwind" fn av1_apply_selfguided_restoration_sse4_1(
    dat8: *const u8,
    width: i32,
    height: i32,
    stride: i32,
    eps: i32,
    xqd: *const i32,
    dst8: *mut u8,
    dst_stride: i32,
    tmpbuf: *mut i32,
    bit_depth: i32,
    highbd: i32,
) -> i32 {
    // SAFETY: Caller guarantees x86-64 `sse4.1` is available and pointer arguments (`dat8`, `xqd`, `dst8`, `tmpbuf`) are valid for the region and alignment accessed by `av1_apply_selfguided_restoration_sse4_1`.
    let _b_5 = ((dat8 as usize) << 1) as *mut u16;
    let _b_6 = ((dst8 as usize) << 1) as *mut u16;
    return av1_apply_selfguided_restoration_sse4_1_body(
        (_rdu(tmpbuf.cast_const()), _rdu(_b_5.cast_const())),
        (dst_stride, _rdu(dat8), _wru(_b_6), _wru(dst8), height),
        (bit_depth, stride, highbd, width, eps),
        |a1, a2, a3, o4, o5, a6, a7, a8, a9| unsafe {
            av1_selfguided_restoration_sse4_1(
                dat8,
                a1,
                a2,
                a3,
                tmpbuf.offset(o4),
                tmpbuf.offset(o5),
                a6,
                a7,
                a8,
                a9,
            )
        },
        |o0, a1, o1, o2| unsafe {
            av1_decode_xq(
                xqd.offset(o0),
                a1.as_mut_ptr().offset(o1),
                av1_sgr_params.as_ptr().offset(o2),
            )
        },
        |o, i| unsafe { (*av1_sgr_params.as_ptr().offset(o)).r[i] },
    );
}
