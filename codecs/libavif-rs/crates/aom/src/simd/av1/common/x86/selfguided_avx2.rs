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

// Translated from upstream/aom/av1/common/x86/selfguided_avx2.c (ADR 0056, ADR 0058).
// Upstream compiles it with -mavx2. The functions were
// transliterated with a typing-aware C-subset printer (not C2Rust) and
// reviewed against the C function by function: the same sequence of intrinsic
// and helper calls, constants and operators in order (ADR 0058).
// The restoration and filter macros of av1/common/restoration.h, aom_dsp/aom_filter.h,
// av1/common/enums.h, aom_dsp/aom_dsp_common.h, aom_ports/mem.h and av1/common/convolve.h
// are expanded with the C preprocessor before printing (tools/x86_c2r/c2r.py `cpp`).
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

use crate::aom_mem::aom_mem::{aom_free, aom_memalign};
use crate::av1::common::restoration::{
    av1_decode_xq, av1_one_by_x, av1_sgr_params, av1_x_by_xplus1,
};
use crate::simd::aom_dsp__x86__intrapred_avx2::ptr_ops::*;
use crate::simd::aom_dsp__x86__synonyms::*;
use crate::simd::aom_dsp__x86__synonyms_avx2::*;
use crate::simd::av1__common__x86__selfguided_sse4::{
    av1_apply_selfguided_restoration_sse4_1, av1_selfguided_restoration_sse4_1,
};
use crate::types::sgr_params_type;
use core::arch::x86_64::*;

// Load 8 bytes from the possibly-misaligned pointer p, extend each byte to
// 32-bit precision and return them in an AVX2 register.
#[inline]
#[target_feature(enable = "avx2")]
fn yy256_load_extend_8_32_body(_op0: impl Fn(isize) -> i64) -> __m256i {
    return _mm256_cvtepu8_epi32(_mm_cvtsi64_si128(_op0(0_isize)));
}

// Load 8 halfwords from the possibly-misaligned pointer p, extend each
// halfword to 32-bit precision and return them in an AVX2 register.
#[inline]
#[target_feature(enable = "avx2")]
fn yy256_load_extend_16_32_body(_op0: impl Fn(isize) -> __m128i) -> __m256i {
    return _mm256_cvtepu16_epi32(_op0(0_isize));
}

// Compute the scan of an AVX2 register holding 8 32-bit integers. If the
// register holds x0..x7 then the scan will hold x0, x0+x1, x0+x1+x2, ...,
// x0+x1+...+x7
//
// Let [...] represent a 128-bit block, and let a, ..., h be 32-bit integers
// (assumed small enough to be able to add them without overflow).
//
// Use -> as shorthand for summing, i.e. h->a = h + g + f + e + d + c + b + a.
//
// x   = [h g f e][d c b a]
// x01 = [g f e 0][c b a 0]
// x02 = [g+h f+g e+f e][c+d b+c a+b a]
// x03 = [e+f e 0 0][a+b a 0 0]
// x04 = [e->h e->g e->f e][a->d a->c a->b a]
// s   = a->d
// s01 = [a->d a->d a->d a->d]
// s02 = [a->d a->d a->d a->d][0 0 0 0]
// ret = [a->h a->g a->f a->e][a->d a->c a->b a]
#[inline]
#[target_feature(enable = "avx2")]
fn scan_32(x: __m256i) -> __m256i {
    let x01: __m256i = _mm256_slli_si256::<4>(x);
    let x02: __m256i = _mm256_add_epi32(x, x01);
    let x03: __m256i = _mm256_slli_si256::<8>(x02);
    let x04: __m256i = _mm256_add_epi32(x02, x03);
    let s: i32 = _mm256_extract_epi32::<3>(x04);
    let s01: __m128i = _mm_set1_epi32(s);
    let s02: __m256i = _mm256_insertf128_si256::<1>(_mm256_setzero_si256(), s01);
    return _mm256_add_epi32(x04, s02);
}

// Compute two integral images from src. B sums elements; A sums their
// squares. The images are offset by one pixel, so will have width and height
// equal to width + 1, height + 1 and the first row and column will be zero.
//
// A+1 and B+1 should be aligned to 32 bytes. buf_stride should be a multiple
// of 8.
#[inline]
#[target_feature(enable = "avx2")]
unsafe fn memset_zero_avx_ref(
    dest: *mut i32,
    zero: __m256i,
    count: usize,
) -> *mut core::ffi::c_void {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`dest`) are valid for the region and alignment accessed by `memset_zero_avx_ref`.
    let mut i: u32 = 0;
    {
        i = 0;
        while (i as usize) < count & 0xffffffe0 {
            _mm256_storeu_si256(dest.offset(i as isize) as *mut __m256i, zero);
            _mm256_storeu_si256(dest.offset(i as isize).offset(8) as *mut __m256i, zero);
            _mm256_storeu_si256(dest.offset(i as isize).offset(16) as *mut __m256i, zero);
            _mm256_storeu_si256(dest.offset(i as isize).offset(24) as *mut __m256i, zero);
            i += 32;
        }
    }
    {
        while (i as usize) < count & 0xfffffff8 {
            _mm256_storeu_si256(dest.offset(i as isize) as *mut __m256i, zero);
            i += 8;
        }
    }
    {
        while (i as usize) < count {
            *dest.offset(i as isize) = 0;
            i += 1;
        }
    }
    return dest as *mut core::ffi::c_void;
}

#[inline]
#[target_feature(enable = "avx2")]
fn integral_images_body(
    (src_stride, width, height, buf_stride): (i32, i32, i32, i32),
    _op0: impl Fn(isize, __m256i, usize) -> *mut core::ffi::c_void,
    _op1: impl Fn(isize, __m256i, usize) -> *mut core::ffi::c_void,
    _op2: impl Fn(isize, i32),
    _op3: impl Fn(isize) -> i32,
    _op4: impl Fn(isize, i32),
    _op5: impl Fn(isize) -> __m256i,
    _op6: impl Fn(isize) -> __m256i,
    _op7: impl Fn(isize) -> i64,
    _op8: impl Fn(isize, __m256i),
    _op9: impl Fn(isize, __m256i),
) {
    let zero: __m256i = _mm256_setzero_si256();
    // Write out the zero top row
    _op0(0_isize, zero, (width + 8) as usize);
    _op1(0_isize, zero, (width + 8) as usize);
    for i in 0..height {
        // Zero the left column.
        _op2(((i + 1) * buf_stride) as isize, 0);
        _op4(
            ((i + 1) * buf_stride) as isize,
            _op3(((i + 1) * buf_stride) as isize),
        );
        // ldiff is the difference H - D where H is the output sample immediately
        // to the left and D is the output sample above it. These are scalars,
        // replicated across the eight lanes.
        let mut ldiff1: __m256i = zero;
        let mut ldiff2: __m256i = zero;
        for j in (0..width).step_by(8) {
            let ABj: i32 = 1 + j;
            let above1: __m256i = _op5((ABj as isize) + ((i * buf_stride) as isize));
            let above2: __m256i = _op6((ABj as isize) + ((i * buf_stride) as isize));
            let x1: __m256i = yy256_load_extend_8_32_body(|o| {
                _op7(((j as isize) + ((i * src_stride) as isize)) + o)
            });
            let x2: __m256i = _mm256_madd_epi16(x1, x1);
            let sc1: __m256i = scan_32(x1);
            let sc2: __m256i = scan_32(x2);
            let row1: __m256i = _mm256_add_epi32(_mm256_add_epi32(sc1, above1), ldiff1);
            let row2: __m256i = _mm256_add_epi32(_mm256_add_epi32(sc2, above2), ldiff2);
            _op8((ABj as isize) + (((i + 1) * buf_stride) as isize), row1);
            _op9((ABj as isize) + (((i + 1) * buf_stride) as isize), row2);
            // Calculate the new H - D.
            ldiff1 = _mm256_set1_epi32(_mm256_extract_epi32::<7>(_mm256_sub_epi32(row1, above1)));
            ldiff2 = _mm256_set1_epi32(_mm256_extract_epi32::<7>(_mm256_sub_epi32(row2, above2)));
        }
    }
}

// Compute two integral images from src. B sums elements; A sums their squares
//
// A and B should be aligned to 32 bytes. buf_stride should be a multiple of 8.
#[inline]
#[target_feature(enable = "avx2")]
fn integral_images_highbd_body(
    (src_stride, width, height, buf_stride): (i32, i32, i32, i32),
    _op0: impl Fn(isize, __m256i, usize) -> *mut core::ffi::c_void,
    _op1: impl Fn(isize, __m256i, usize) -> *mut core::ffi::c_void,
    _op2: impl Fn(isize, i32),
    _op3: impl Fn(isize) -> i32,
    _op4: impl Fn(isize, i32),
    _op5: impl Fn(isize) -> __m256i,
    _op6: impl Fn(isize) -> __m256i,
    _op7: impl Fn(isize) -> __m128i,
    _op8: impl Fn(isize, __m256i),
    _op9: impl Fn(isize, __m256i),
) {
    let zero: __m256i = _mm256_setzero_si256();
    // Write out the zero top row
    _op0(0_isize, zero, (width + 8) as usize);
    _op1(0_isize, zero, (width + 8) as usize);
    for i in 0..height {
        // Zero the left column.
        _op2(((i + 1) * buf_stride) as isize, 0);
        _op4(
            ((i + 1) * buf_stride) as isize,
            _op3(((i + 1) * buf_stride) as isize),
        );
        // ldiff is the difference H - D where H is the output sample immediately
        // to the left and D is the output sample above it. These are scalars,
        // replicated across the eight lanes.
        let mut ldiff1: __m256i = zero;
        let mut ldiff2: __m256i = zero;
        for j in (0..width).step_by(8) {
            let ABj: i32 = 1 + j;
            let above1: __m256i = _op5((ABj as isize) + ((i * buf_stride) as isize));
            let above2: __m256i = _op6((ABj as isize) + ((i * buf_stride) as isize));
            let x1: __m256i = yy256_load_extend_16_32_body(|o| {
                _op7((((j as isize) + ((i * src_stride) as isize)) * 2_isize) + o)
            });
            let x2: __m256i = _mm256_madd_epi16(x1, x1);
            let sc1: __m256i = scan_32(x1);
            let sc2: __m256i = scan_32(x2);
            let row1: __m256i = _mm256_add_epi32(_mm256_add_epi32(sc1, above1), ldiff1);
            let row2: __m256i = _mm256_add_epi32(_mm256_add_epi32(sc2, above2), ldiff2);
            _op8((ABj as isize) + (((i + 1) * buf_stride) as isize), row1);
            _op9((ABj as isize) + (((i + 1) * buf_stride) as isize), row2);
            // Calculate the new H - D.
            ldiff1 = _mm256_set1_epi32(_mm256_extract_epi32::<7>(_mm256_sub_epi32(row1, above1)));
            ldiff2 = _mm256_set1_epi32(_mm256_extract_epi32::<7>(_mm256_sub_epi32(row2, above2)));
        }
    }
}

// Compute 8 values of boxsum from the given integral image. ii should point
// at the middle of the box (for the first value). r is the box radius.
#[inline]
#[target_feature(enable = "avx2")]
fn boxsum_from_ii_body((stride, r): (i32, i32), _op0: impl Fn(isize) -> __m256i) -> __m256i {
    let tl: __m256i = _op0(-((r + 1) as isize) - (((r + 1) * stride) as isize));
    let tr: __m256i = _op0(((r + 0) as isize) - (((r + 1) * stride) as isize));
    let bl: __m256i = _op0(-((r + 1) as isize) + ((r * stride) as isize));
    let br: __m256i = _op0(((r + 0) as isize) + ((r * stride) as isize));
    let u: __m256i = _mm256_sub_epi32(tr, tl);
    let v: __m256i = _mm256_sub_epi32(br, bl);
    return _mm256_sub_epi32(v, u);
}

#[inline]
#[target_feature(enable = "avx2")]
fn round_for_shift(shift: u32) -> __m256i {
    return _mm256_set1_epi32((1 << shift) >> 1);
}

#[inline]
#[target_feature(enable = "avx2")]
fn compute_p(sum1: __m256i, sum2: __m256i, bit_depth: i32, n: i32) -> __m256i {
    let mut an: __m256i;
    let mut bb: __m256i;
    if bit_depth > 8 {
        let rounding_a: __m256i = round_for_shift((2 * (bit_depth - 8)) as u32);
        let rounding_b: __m256i = round_for_shift((bit_depth - 8) as u32);
        let shift_a: __m128i = _mm_cvtsi32_si128(2 * (bit_depth - 8));
        let shift_b: __m128i = _mm_cvtsi32_si128(bit_depth - 8);
        let a: __m256i = _mm256_srl_epi32(_mm256_add_epi32(sum2, rounding_a), shift_a);
        let b: __m256i = _mm256_srl_epi32(_mm256_add_epi32(sum1, rounding_b), shift_b);
        // b < 2^14, so we can use a 16-bit madd rather than a 32-bit
        // mullo to square it
        bb = _mm256_madd_epi16(b, b);
        an = _mm256_max_epi32(_mm256_mullo_epi32(a, _mm256_set1_epi32(n)), bb);
    } else {
        bb = _mm256_madd_epi16(sum1, sum1);
        an = _mm256_mullo_epi32(sum2, _mm256_set1_epi32(n));
    }
    return _mm256_sub_epi32(an, bb);
}

// Assumes that C, D are integral images for the original buffer which has been
// extended to have a padding of SGRPROJ_BORDER_VERT/SGRPROJ_BORDER_HORZ pixels
// on the sides. A, B, C, D point at logical position (0, 0).
#[inline]
#[target_feature(enable = "avx2")]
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
    _op2: impl Fn(isize) -> __m256i,
    _op3: impl Fn(isize) -> __m256i,
    _op4: impl Fn(isize, __m256i) -> __m256i,
    _op5: impl Fn(isize, __m256i),
    _op6: impl Fn(isize, __m256i),
) {
    let mut params: isize = sgr_params_idx as isize;
    let r: i32 = _op0(params, radius_idx as usize);
    let n: i32 = (2 * r + 1) * (2 * r + 1);
    let s: __m256i = _mm256_set1_epi32(_op1(params, radius_idx as usize));
    // one_over_n[n-1] is 2^12/n, so easily fits in an int16
    let one_over_n: __m256i = _mm256_set1_epi32(av1_one_by_x[(n - 1) as usize]);
    let rnd_z: __m256i = round_for_shift(20);
    let rnd_res: __m256i = round_for_shift(12);
    // Set up masks
    let ones32: __m128i = _mm_set_epi32(0, 0, !0, !0);
    let mut mask: [__m256i; 8] = [_mm256_setzero_si256(); 8];
    for idx in 0..8 {
        let shift: __m128i = _mm_cvtsi32_si128(8 * (8 - idx));
        mask[idx as usize] = _mm256_cvtepi8_epi32(_mm_srl_epi64(ones32, shift));
    }
    for i in -1..height + 1 {
        for j in (-1..width + 1).step_by(8) {
            let mut Cij: isize = ((i * buf_stride) as isize) + (j as isize);
            let mut Dij: isize = ((i * buf_stride) as isize) + (j as isize);
            let mut sum1: __m256i = boxsum_from_ii_body((buf_stride, r), |o| _op2((Dij) + o));
            let mut sum2: __m256i = boxsum_from_ii_body((buf_stride, r), |o| _op3((Cij) + o));
            // When width + 2 isn't a multiple of 8, sum1 and sum2 will contain
            // some uninitialised data in their upper words. We use a mask to
            // ensure that these bits are set to 0.
            let mut idx: i32 = if 8 < width + 1 - j { 8 } else { width + 1 - j };
            debug_assert!(idx >= 1);
            if idx < 8 {
                sum1 = _mm256_and_si256(mask[idx as usize], sum1);
                sum2 = _mm256_and_si256(mask[idx as usize], sum2);
            }
            let p: __m256i = compute_p(sum1, sum2, bit_depth, n);
            let z: __m256i = _mm256_min_epi32(
                _mm256_srli_epi32::<{ 20 }>(_mm256_add_epi32(_mm256_mullo_epi32(p, s), rnd_z)),
                _mm256_set1_epi32(255),
            );
            let a_res: __m256i = _op4(0_isize, z);
            _op5(((i * buf_stride) as isize) + (j as isize), a_res);
            let a_complement: __m256i = _mm256_sub_epi32(_mm256_set1_epi32(1 << 8), a_res);
            // sum1 might have lanes greater than 2^15, so we can't use madd to do
            // multiplication involving sum1. However, a_complement and one_over_n
            // are both less than 256, so we can multiply them first.
            let a_comp_over_n: __m256i = _mm256_madd_epi16(a_complement, one_over_n);
            let b_int: __m256i = _mm256_mullo_epi32(a_comp_over_n, sum1);
            let b_res: __m256i = _mm256_srli_epi32::<{ 12 }>(_mm256_add_epi32(b_int, rnd_res));
            _op6(((i * buf_stride) as isize) + (j as isize), b_res);
        }
    }
}

// Calculate 8 values of the "cross sum" starting at buf. This is a 3x3 filter
// where the outer four corners have weight 3 and all other pixels have weight
// 4.
//
// Pixels are indexed as follows:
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
#[target_feature(enable = "avx2")]
fn cross_sum_body(stride: i32, _op0: impl Fn(isize) -> __m256i) -> __m256i {
    let xtl: __m256i = _op0(-1_isize - (stride as isize));
    let xt: __m256i = _op0(-(stride as isize));
    let xtr: __m256i = _op0(1_isize - (stride as isize));
    let xl: __m256i = _op0(-1_isize);
    let x: __m256i = _op0(0_isize);
    let xr: __m256i = _op0(1_isize);
    let xbl: __m256i = _op0(-1_isize + (stride as isize));
    let xb: __m256i = _op0(stride as isize);
    let xbr: __m256i = _op0(1_isize + (stride as isize));
    let fours: __m256i = _mm256_add_epi32(
        xl,
        _mm256_add_epi32(xt, _mm256_add_epi32(xr, _mm256_add_epi32(xb, x))),
    );
    let threes: __m256i = _mm256_add_epi32(xtl, _mm256_add_epi32(xtr, _mm256_add_epi32(xbr, xbl)));
    return _mm256_sub_epi32(
        _mm256_slli_epi32::<{ 2 }>(_mm256_add_epi32(fours, threes)),
        threes,
    );
}

// The final filter for self-guided restoration. Computes a weighted average
// across A, B with "cross sums" (see cross_sum implementation above).
#[inline]
#[target_feature(enable = "avx2")]
fn final_filter_body<_F0: Fn(usize, isize) -> __m256i, _F1: Fn(isize, __m256i)>(
    (_op0, dst_stride, buf_stride, dgd_stride): (_F0, i32, i32, i32),
    (_op3, height, highbd, width): (_F1, i32, i32, i32),
    _op2: impl Fn((bool, isize)) -> __m128i,
) {
    let nb: i32 = 5;
    let rounding: __m256i = round_for_shift((8 + nb - 4) as u32);
    let mut dgd_real: (bool, isize) = if highbd != 0 {
        (false, 0_isize)
    } else {
        (true, 0_isize)
    };
    for i in 0..height {
        for j in (0..width).step_by(8) {
            let a: __m256i = cross_sum_body(buf_stride, |o| {
                _op0(0, (((i * buf_stride) as isize) + (j as isize)) + o)
            });
            let b: __m256i = cross_sum_body(buf_stride, |o| {
                _op0(1, (((i * buf_stride) as isize) + (j as isize)) + o)
            });
            let raw: __m128i = _op2({
                let _p = dgd_real;
                (_p.0, _p.1 + (((i * dgd_stride + j) << highbd) as isize))
            });
            let src: __m256i = if highbd != 0 {
                _mm256_cvtepu16_epi32(raw)
            } else {
                _mm256_cvtepu8_epi32(raw)
            };
            let mut v: __m256i = _mm256_add_epi32(_mm256_madd_epi16(a, src), b);
            let mut w: __m256i =
                _mm256_sra_epi32(_mm256_add_epi32(v, rounding), _mm_cvtsi32_si128(8 + nb - 4));
            _op3(((i * dst_stride) as isize) + (j as isize), w);
        }
    }
}

#[inline]
#[target_feature(enable = "avx2")]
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
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`dst`, `A`, `B`, `dgd8`) are valid for the region and alignment accessed by `final_filter`.
    let _b_4 = ((dgd8 as usize) << 1) as *mut u16;
    let _s0 = |(s, o): (bool, isize)| unsafe {
        if s {
            dgd8.offset(o) as *const __m128i
        } else {
            _b_4.byte_offset(o) as *const __m128i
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
#[target_feature(enable = "avx2")]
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
    _op2: impl Fn(isize) -> __m256i,
    _op3: impl Fn(isize) -> __m256i,
    _op4: impl Fn(isize, __m256i) -> __m256i,
    _op5: impl Fn(isize, __m256i),
    _op6: impl Fn(isize, __m256i),
) {
    let mut params: isize = sgr_params_idx as isize;
    let r: i32 = _op0(params, radius_idx as usize);
    let n: i32 = (2 * r + 1) * (2 * r + 1);
    let s: __m256i = _mm256_set1_epi32(_op1(params, radius_idx as usize));
    // one_over_n[n-1] is 2^12/n, so easily fits in an int16
    let one_over_n: __m256i = _mm256_set1_epi32(av1_one_by_x[(n - 1) as usize]);
    let rnd_z: __m256i = round_for_shift(20);
    let rnd_res: __m256i = round_for_shift(12);
    // Set up masks
    let ones32: __m128i = _mm_set_epi32(0, 0, !0, !0);
    let mut mask: [__m256i; 8] = [_mm256_setzero_si256(); 8];
    for idx in 0..8 {
        let shift: __m128i = _mm_cvtsi32_si128(8 * (8 - idx));
        mask[idx as usize] = _mm256_cvtepi8_epi32(_mm_srl_epi64(ones32, shift));
    }
    for i in (-1..height + 1).step_by(2) {
        for j in (-1..width + 1).step_by(8) {
            let mut Cij: isize = ((i * buf_stride) as isize) + (j as isize);
            let mut Dij: isize = ((i * buf_stride) as isize) + (j as isize);
            let mut sum1: __m256i = boxsum_from_ii_body((buf_stride, r), |o| _op2((Dij) + o));
            let mut sum2: __m256i = boxsum_from_ii_body((buf_stride, r), |o| _op3((Cij) + o));
            // When width + 2 isn't a multiple of 8, sum1 and sum2 will contain
            // some uninitialised data in their upper words. We use a mask to
            // ensure that these bits are set to 0.
            let mut idx: i32 = if 8 < width + 1 - j { 8 } else { width + 1 - j };
            debug_assert!(idx >= 1);
            if idx < 8 {
                sum1 = _mm256_and_si256(mask[idx as usize], sum1);
                sum2 = _mm256_and_si256(mask[idx as usize], sum2);
            }
            let p: __m256i = compute_p(sum1, sum2, bit_depth, n);
            let z: __m256i = _mm256_min_epi32(
                _mm256_srli_epi32::<{ 20 }>(_mm256_add_epi32(_mm256_mullo_epi32(p, s), rnd_z)),
                _mm256_set1_epi32(255),
            );
            let a_res: __m256i = _op4(0_isize, z);
            _op5(((i * buf_stride) as isize) + (j as isize), a_res);
            let a_complement: __m256i = _mm256_sub_epi32(_mm256_set1_epi32(1 << 8), a_res);
            // sum1 might have lanes greater than 2^15, so we can't use madd to do
            // multiplication involving sum1. However, a_complement and one_over_n
            // are both less than 256, so we can multiply them first.
            let a_comp_over_n: __m256i = _mm256_madd_epi16(a_complement, one_over_n);
            let b_int: __m256i = _mm256_mullo_epi32(a_comp_over_n, sum1);
            let b_res: __m256i = _mm256_srli_epi32::<{ 12 }>(_mm256_add_epi32(b_int, rnd_res));
            _op6(((i * buf_stride) as isize) + (j as isize), b_res);
        }
    }
}

// Calculate 8 values of the "cross sum" starting at buf.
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
#[target_feature(enable = "avx2")]
fn cross_sum_fast_even_row_body(stride: i32, _op0: impl Fn(isize) -> __m256i) -> __m256i {
    let xtl: __m256i = _op0(-1_isize - (stride as isize));
    let xt: __m256i = _op0(-(stride as isize));
    let xtr: __m256i = _op0(1_isize - (stride as isize));
    let xbl: __m256i = _op0(-1_isize + (stride as isize));
    let xb: __m256i = _op0(stride as isize);
    let xbr: __m256i = _op0(1_isize + (stride as isize));
    let fives: __m256i = _mm256_add_epi32(xtl, _mm256_add_epi32(xtr, _mm256_add_epi32(xbr, xbl)));
    let sixes: __m256i = _mm256_add_epi32(xt, xb);
    let fives_plus_sixes: __m256i = _mm256_add_epi32(fives, sixes);
    return _mm256_add_epi32(
        _mm256_add_epi32(
            _mm256_slli_epi32::<{ 2 }>(fives_plus_sixes),
            fives_plus_sixes,
        ),
        sixes,
    );
}

// Calculate 8 values of the "cross sum" starting at buf.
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
#[target_feature(enable = "avx2")]
fn cross_sum_fast_odd_row_body(_op0: impl Fn(isize) -> __m256i) -> __m256i {
    let xl: __m256i = _op0(-1_isize);
    let x: __m256i = _op0(0_isize);
    let xr: __m256i = _op0(1_isize);
    let fives: __m256i = _mm256_add_epi32(xl, xr);
    let sixes: __m256i = x;
    let fives_plus_sixes: __m256i = _mm256_add_epi32(fives, sixes);
    return _mm256_add_epi32(
        _mm256_add_epi32(
            _mm256_slli_epi32::<{ 2 }>(fives_plus_sixes),
            fives_plus_sixes,
        ),
        sixes,
    );
}

// The final filter for the self-guided restoration. Computes a
// weighted average across A, B with "cross sums" (see cross_sum_...
// implementations above).
#[inline]
#[target_feature(enable = "avx2")]
fn final_filter_fast_body<_F0: Fn(usize, isize) -> __m256i, _F1: Fn(isize, __m256i)>(
    (_op0, dst_stride, buf_stride, dgd_stride): (_F0, i32, i32, i32),
    (_op3, height, highbd, width): (_F1, i32, i32, i32),
    _op2: impl Fn((bool, isize)) -> __m128i,
) {
    let nb0: i32 = 5;
    let nb1: i32 = 4;
    let rounding0: __m256i = round_for_shift((8 + nb0 - 4) as u32);
    let rounding1: __m256i = round_for_shift((8 + nb1 - 4) as u32);
    let mut dgd_real: (bool, isize) = if highbd != 0 {
        (false, 0_isize)
    } else {
        (true, 0_isize)
    };
    for i in 0..height {
        if !(i & 1 != 0) {
            // even row
            for j in (0..width).step_by(8) {
                let a: __m256i = cross_sum_fast_even_row_body(buf_stride, |o| {
                    _op0(0, (((i * buf_stride) as isize) + (j as isize)) + o)
                });
                let b: __m256i = cross_sum_fast_even_row_body(buf_stride, |o| {
                    _op0(1, (((i * buf_stride) as isize) + (j as isize)) + o)
                });
                let raw: __m128i = _op2({
                    let _p = dgd_real;
                    (_p.0, _p.1 + (((i * dgd_stride + j) << highbd) as isize))
                });
                let src: __m256i = if highbd != 0 {
                    _mm256_cvtepu16_epi32(raw)
                } else {
                    _mm256_cvtepu8_epi32(raw)
                };
                let mut v: __m256i = _mm256_add_epi32(_mm256_madd_epi16(a, src), b);
                let mut w: __m256i = _mm256_sra_epi32(
                    _mm256_add_epi32(v, rounding0),
                    _mm_cvtsi32_si128(8 + nb0 - 4),
                );
                _op3(((i * dst_stride) as isize) + (j as isize), w);
            }
        } else {
            // odd row
            for j in (0..width).step_by(8) {
                let a: __m256i = cross_sum_fast_odd_row_body(|o| {
                    _op0(0, (((i * buf_stride) as isize) + (j as isize)) + o)
                });
                let b: __m256i = cross_sum_fast_odd_row_body(|o| {
                    _op0(1, (((i * buf_stride) as isize) + (j as isize)) + o)
                });
                let raw: __m128i = _op2({
                    let _p = dgd_real;
                    (_p.0, _p.1 + (((i * dgd_stride + j) << highbd) as isize))
                });
                let src: __m256i = if highbd != 0 {
                    _mm256_cvtepu16_epi32(raw)
                } else {
                    _mm256_cvtepu8_epi32(raw)
                };
                let mut v: __m256i = _mm256_add_epi32(_mm256_madd_epi16(a, src), b);
                let mut w: __m256i = _mm256_sra_epi32(
                    _mm256_add_epi32(v, rounding1),
                    _mm_cvtsi32_si128(8 + nb1 - 4),
                );
                _op3(((i * dst_stride) as isize) + (j as isize), w);
            }
        }
    }
}

#[inline]
#[target_feature(enable = "avx2")]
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
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`dst`, `A`, `B`, `dgd8`) are valid for the region and alignment accessed by `final_filter_fast`.
    let _b_4 = ((dgd8 as usize) << 1) as *mut u16;
    let _s0 = |(s, o): (bool, isize)| unsafe {
        if s {
            dgd8.offset(o) as *const __m128i
        } else {
            _b_4.byte_offset(o) as *const __m128i
        }
    };
    final_filter_fast_body(
        (_rdu_n([A, B]), dst_stride, buf_stride, dgd_stride),
        (_wru(dst), height, highbd, width),
        |(s, o)| unsafe { core::ptr::read_unaligned(_s0((s, o))) },
    );
}

#[inline]
#[target_feature(enable = "avx2")]
fn av1_selfguided_restoration_avx2_body<
    _F0: Fn(isize) -> __m128i,
    _F1: Fn(isize) -> __m256i,
    _F2: Fn(isize) -> __m256i,
    _F3: Fn(isize) -> i32,
    _F4: Fn(isize) -> i64,
    _F5: Fn(isize, __m256i),
    _F6: Fn(isize, __m256i),
    _F7: Fn(isize, i32),
>(
    (_op4, _op3): (_F0, _F1),
    (_op9, _op2, height): (_F2, _F3, i32),
    (sgr_params_idx, dgd_stride, flt_stride, _op6): (i32, i32, i32, _F4),
    (bit_depth, _op5, _op11, _op1, highbd): (i32, _F5, _F6, _F7, i32),
    width: i32,
    _op0: impl Fn(isize, __m256i, usize) -> *mut core::ffi::c_void,
    _op7: impl Fn(isize, usize) -> i32,
    _op8: impl Fn(isize, usize) -> i32,
    _op10: impl Fn(isize, __m256i) -> __m256i,
    _op12: impl Fn(i32, isize, isize, i32, i32, i32, i32, i32),
    _op13: impl Fn(i32, isize, isize, i32, i32, i32, i32, i32),
) -> i32 {
    // The ALIGN_POWER_OF_TWO macro here ensures that column 1 of Atl, Btl,
    // Ctl and Dtl is 32-byte aligned.
    let buf_elts: i32 = ((64 + 3 * 2 + 20) * (64 + 3 * 2 + 20) + ((1 << 3) - 1)) & !((1 << 3) - 1);
    let width_ext: i32 = width + 2 * 3;
    let height_ext: i32 = height + 2 * 3;
    // Adjusting the stride of A and B here appears to avoid bad cache effects,
    // leading to a significant speed improvement.
    // We also align the stride to a multiple of 32 bytes for efficiency.
    let mut buf_stride: i32 = (width_ext + 16 + ((1 << 3) - 1)) & !((1 << 3) - 1);
    // The "tl" pointers point at the top-left of the initialised data for the
    // array.
    let mut Atl: isize = ((0 * buf_elts) as isize) + 7_isize;
    let mut Btl: isize = ((1 * buf_elts) as isize) + 7_isize;
    let mut Ctl: isize = ((2 * buf_elts) as isize) + 7_isize;
    let mut Dtl: isize = ((3 * buf_elts) as isize) + 7_isize;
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
            |o0, a1, a2| _op0((Ctl) + o0, a1, a2),
            |o0, a1, a2| _op0((Dtl) + o0, a1, a2),
            |o, v| _op1((Dtl) + o, v),
            |o| _op2((Dtl) + o),
            |o, v| _op1((Ctl) + o, v),
            |o| _op3((Dtl) + o),
            |o| _op3((Ctl) + o),
            |o| _op4(((dgd0) * 2_isize) + o),
            |o, v| _op5((Dtl) + o, v),
            |o, v| _op5((Ctl) + o, v),
        );
    } else {
        integral_images_body(
            (dgd_stride, width_ext, height_ext, buf_stride),
            |o0, a1, a2| _op0((Ctl) + o0, a1, a2),
            |o0, a1, a2| _op0((Dtl) + o0, a1, a2),
            |o, v| _op1((Dtl) + o, v),
            |o| _op2((Dtl) + o),
            |o, v| _op1((Ctl) + o, v),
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
            &_op10,
            |o, v| _op11((A) + o, v),
            |o, v| _op11((B) + o, v),
        );
        _op12(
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
            &_op10,
            |o, v| _op11((A) + o, v),
            |o, v| _op11((B) + o, v),
        );
        _op13(
            flt_stride, A, B, buf_stride, dgd_stride, width, height, highbd,
        );
    }
    return 0;
}

#[target_feature(enable = "avx2")]
pub unsafe extern "C-unwind" fn av1_selfguided_restoration_avx2(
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
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`dgd8`, `flt0`, `flt1`) are valid for the region and alignment accessed by `av1_selfguided_restoration_avx2`.
    let buf: *mut i32 = aom_memalign(
        32,
        4 * core::mem::size_of::<i32>()
            * (((64 + 3 * 2 + 20) * (64 + 3 * 2 + 20) + ((1 << 3) - 1)) & !((1 << 3) - 1)) as usize,
    ) as *mut i32;
    if buf.is_null() {
        return -1;
    }
    let _b_4 = ((dgd8 as usize) << 1) as *mut u16;
    let _ret = av1_selfguided_restoration_avx2_body(
        (_rdu_b(_b_4.cast_const()), _rda(buf.cast_const())),
        (_rdu(buf.cast_const()), _rd(buf.cast_const()), height),
        (sgr_params_idx, dgd_stride, flt_stride, _rdu(dgd8)),
        (bit_depth, _wra(buf), _wru(buf), _wr(buf), highbd),
        width,
        |o0, a1, a2| unsafe { memset_zero_avx_ref(buf.offset(o0), a1, a2) },
        |o, i| unsafe { (*av1_sgr_params.as_ptr().offset(o)).r[i] },
        |o, i| unsafe { (*av1_sgr_params.as_ptr().offset(o)).s[i] },
        |o0, a1| unsafe { _mm256_i32gather_epi32::<4>(av1_x_by_xplus1.as_ptr().offset(o0), a1) },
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
#[target_feature(enable = "avx2")]
fn av1_apply_selfguided_restoration_avx2_body<
    _F0: Fn(isize) -> __m256i,
    _F1: Fn(isize) -> __m128i,
    _F2: Fn(isize) -> __m128i,
    _F3: Fn(isize, __m256i),
    _F4: Fn(isize, __m128i),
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
    let mut xq0: __m256i = _mm256_set1_epi32(xq[0]);
    let mut xq1: __m256i = _mm256_set1_epi32(xq[1]);
    for i in 0..height {
        // Calculate output in batches of 16 pixels
        for j in (0..width).step_by(16) {
            let k: i32 = i * width + j;
            let m: i32 = i * dst_stride + j;
            let mut dat8ij: isize = ((i * stride) as isize) + (j as isize);
            let mut ep_0: __m256i;
            let mut ep_1: __m256i;
            let mut src_0: __m128i;
            let mut src_1: __m128i;
            if highbd != 0 {
                src_0 = _op2(dat8ij);
                src_1 = _op2(dat8ij + 8_isize);
                ep_0 = _mm256_cvtepu16_epi32(src_0);
                ep_1 = _mm256_cvtepu16_epi32(src_1);
            } else {
                src_0 = _op3(dat8ij);
                ep_0 = _mm256_cvtepu8_epi32(src_0);
                ep_1 = _mm256_cvtepu8_epi32(_mm_srli_si128::<8>(src_0));
            }
            let u_0: __m256i = _mm256_slli_epi32::<{ 4 }>(ep_0);
            let u_1: __m256i = _mm256_slli_epi32::<{ 4 }>(ep_1);
            let mut v_0: __m256i = _mm256_slli_epi32::<{ 7 }>(u_0);
            let mut v_1: __m256i = _mm256_slli_epi32::<{ 7 }>(u_1);
            if _op4(params, 0 as usize) > 0 {
                let f1_0: __m256i = _mm256_sub_epi32(_op5(flt0 + (k as isize)), u_0);
                v_0 = _mm256_add_epi32(v_0, _mm256_mullo_epi32(xq0, f1_0));
                let f1_1: __m256i = _mm256_sub_epi32(_op5(flt0 + ((k + 8) as isize)), u_1);
                v_1 = _mm256_add_epi32(v_1, _mm256_mullo_epi32(xq0, f1_1));
            }
            if _op4(params, 1 as usize) > 0 {
                let f2_0: __m256i = _mm256_sub_epi32(_op5(flt1 + (k as isize)), u_0);
                v_0 = _mm256_add_epi32(v_0, _mm256_mullo_epi32(xq1, f2_0));
                let f2_1: __m256i = _mm256_sub_epi32(_op5(flt1 + ((k + 8) as isize)), u_1);
                v_1 = _mm256_add_epi32(v_1, _mm256_mullo_epi32(xq1, f2_1));
            }
            let rounding: __m256i = round_for_shift((7 + 4) as u32);
            let w_0: __m256i = _mm256_srai_epi32::<{ 7 + 4 }>(_mm256_add_epi32(v_0, rounding));
            let w_1: __m256i = _mm256_srai_epi32::<{ 7 + 4 }>(_mm256_add_epi32(v_1, rounding));
            if highbd != 0 {
                // Pack into 16 bits and clamp to [0, 2^bit_depth)
                // Note that packing into 16 bits messes up the order of the bits,
                // so we use a permute function to correct this
                let tmp: __m256i = _mm256_packus_epi32(w_0, w_1);
                let tmp2: __m256i = _mm256_permute4x64_epi64::<0xd8>(tmp);
                let max: __m256i = _mm256_set1_epi16(((1 << bit_depth) - 1) as i16);
                let res: __m256i = _mm256_min_epi16(tmp2, max);
                _op6(m as isize, res);
            } else {
                // Pack into 8 bits and clamp to [0, 256)
                // Note that each pack messes up the order of the bits,
                // so we use a permute function to correct this
                let tmp: __m256i = _mm256_packs_epi32(w_0, w_1);
                let tmp2: __m256i = _mm256_permute4x64_epi64::<0xd8>(tmp);
                let res: __m256i = _mm256_packus_epi16(tmp2, tmp2);
                // "don't care" value
                let res2: __m128i = _mm256_castsi256_si128(_mm256_permute4x64_epi64::<0xd8>(res));
                _op7(m as isize, res2);
            }
        }
    }
    return 0;
}

#[target_feature(enable = "avx2")]
pub unsafe extern "C-unwind" fn av1_apply_selfguided_restoration_avx2(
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
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`dat8`, `xqd`, `dst8`, `tmpbuf`) are valid for the region and alignment accessed by `av1_apply_selfguided_restoration_avx2`.
    let _b_5 = ((dat8 as usize) << 1) as *mut u16;
    let _b_6 = ((dst8 as usize) << 1) as *mut u16;
    return av1_apply_selfguided_restoration_avx2_body(
        (_rdu(tmpbuf.cast_const()), _rdu(_b_5.cast_const())),
        (dst_stride, _rdu(dat8), _wru(_b_6), _wru(dst8), height),
        (bit_depth, stride, highbd, width, eps),
        |a1, a2, a3, o4, o5, a6, a7, a8, a9| unsafe {
            av1_selfguided_restoration_avx2(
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
