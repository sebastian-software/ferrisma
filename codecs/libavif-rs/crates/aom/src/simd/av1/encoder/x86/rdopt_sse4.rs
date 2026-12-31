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

// Translated from upstream/aom/av1/encoder/x86/rdopt_sse4.c (ADR 0056, ADR 0058).
// Upstream compiles it with -msse41. The functions were
// transliterated with a typing-aware C-subset printer (not C2Rust) and
// reviewed against the C function by function: the same sequence of intrinsic
// and helper calls, constants and operators in order (ADR 0058).
// The final floating-point block is the same sequence of single-precision
// conversions and operations as the original, with no contraction, and calls
// the C library's sqrtf as the original does.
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

use crate::simd::aom_dsp__x86__synonyms::*;
use core::arch::x86_64::*;

extern "C" {
    fn sqrtf(_: f32) -> f32;
}

// Process horizontal and vertical correlations in a 4x4 block of pixels.
// We actually use the 4x4 pixels to calculate correlations corresponding to
// the top-left 3x3 pixels, so this function must be called with 1x1 overlap,
// moving the window along/down by 3 pixels at a time.
#[inline]
#[target_feature(enable = "sse4.1")]
fn horver_correlation_4x4_simd_1(
    pixelsa: __m128i,
    pixelsb: __m128i,
    xy_sum_32: &mut __m128i,
    _esc128: &mut [__m128i; 3],
) {
    // pixelsa = [d c b a l k j i] as i16
    // pixelsb = [h g f e p o n m] as i16
    let slli_a: __m128i = _mm_slli_epi64::<{ 16 }>(pixelsa);
    let slli_b: __m128i = _mm_slli_epi64::<{ 16 }>(pixelsb);
    // slli_a = [c b a 0 k j i 0] as i16
    // slli_b = [g f e 0 o n m 0] as i16
    let xy_madd_a: __m128i = _mm_madd_epi16(pixelsa, slli_a);
    let xy_madd_b: __m128i = _mm_madd_epi16(pixelsb, slli_b);
    // xy_madd_a = [bc+cd ab jk+kl ij] as i32
    // xy_madd_b = [fg+gh ef no+op mn] as i32
    let xy32: __m128i = _mm_hadd_epi32(xy_madd_b, xy_madd_a);
    // xy32 = [ab+bc+cd ij+jk+kl ef+fg+gh mn+no+op] as i32
    *xy_sum_32 = _mm_add_epi32(*xy_sum_32, xy32);
    let xz_madd_a: __m128i = _mm_madd_epi16(slli_a, slli_b);
    // xz_madd_a = [bf+cg ae jn+ko im] i32
    let swap_b: __m128i = _mm_srli_si128::<8>(slli_b);
    // swap_b = [0 0 0 0 g f e 0] as i16
    let xz_madd_b: __m128i = _mm_madd_epi16(slli_a, swap_b);
    // xz_madd_b = [0 0 gk+fj ei] i32
    let xz32: __m128i = _mm_hadd_epi32(xz_madd_b, xz_madd_a);
    *_esc128 = [slli_a, swap_b, xz32];
}

#[inline]
#[target_feature(enable = "sse4.1")]
unsafe fn horver_correlation_4x4_ref(
    diff: *const i16,
    stride: i32,
    xy_sum_32: &mut __m128i,
    xz_sum_32: *mut __m128i,
    x_sum_32: *mut __m128i,
    x2_sum_32: *mut __m128i,
) {
    // SAFETY: Caller guarantees x86-64 `sse4.1` is available and pointer arguments (`diff`, `xz_sum_32`, `x_sum_32`, `x2_sum_32`) are valid for the region and alignment accessed by `horver_correlation_4x4_ref`.
    // Pixels in this 4x4   [ a b c d ]
    // are referred to as:  [ e f g h ]
    //                      [ i j k l ]
    //                      [ m n o p ]
    let pixelsa: __m128i = xx_loadu_2x64(
        diff.offset((0 * stride) as isize) as *const core::ffi::c_void,
        diff.offset((2 * stride) as isize) as *const core::ffi::c_void,
    );
    let pixelsb: __m128i = xx_loadu_2x64(
        diff.offset((1 * stride) as isize) as *const core::ffi::c_void,
        diff.offset((3 * stride) as isize) as *const core::ffi::c_void,
    );
    let mut _esc128 = [_mm_setzero_si128(); 3];
    horver_correlation_4x4_simd_1(pixelsa, pixelsb, xy_sum_32, &mut _esc128);
    let [mut slli_a, mut swap_b, mut xz32] = _esc128;
    // xz32 = [ae+bf+cg im+jn+ko 0 ei+fj+gk] i32
    *xz_sum_32 = _mm_add_epi32(*xz_sum_32, xz32);
    // Now calculate the straight sums, x_sum += a+b+c+e+f+g+i+j+k
    // (sum up every element in slli_a and swap_b)
    let sum_slli_a: __m128i = _mm_hadd_epi16(slli_a, slli_a);
    let sum_slli_a32: __m128i = _mm_cvtepi16_epi32(sum_slli_a);
    // sum_slli_a32 = [c+b a k+j i] as i32
    let swap_b32: __m128i = _mm_cvtepi16_epi32(swap_b);
    // swap_b32 = [g f e 0] as i32
    *x_sum_32 = _mm_add_epi32(*x_sum_32, sum_slli_a32);
    *x_sum_32 = _mm_add_epi32(*x_sum_32, swap_b32);
    // sum = [c+b+g a+f k+j+e i] as i32
    // Also sum their squares
    let slli_a_2: __m128i = _mm_madd_epi16(slli_a, slli_a);
    let swap_b_2: __m128i = _mm_madd_epi16(swap_b, swap_b);
    // slli_a_2 = [c2+b2 a2 k2+j2 i2]
    // swap_b_2 = [0 0 g2+f2 e2]
    let sum2: __m128i = _mm_hadd_epi32(slli_a_2, swap_b_2);
    // sum2 = [0 g2+f2+e2 c2+b2+a2 k2+j2+i2]
    *x2_sum_32 = _mm_add_epi32(*x2_sum_32, sum2);
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn av1_get_horver_correlation_full_sse4_1_simd_1(
    x2_sum_out: &mut i64,
    x2_tmp: &[i32; 4],
    _rw128: &mut [__m128i; 4],
) {
    let mut x2_sum: i64 = *x2_sum_out;
    let [mut x2_sum_32, mut x_sum_32, mut xy_sum_32, mut xz_sum_32] = *_rw128;
    x2_sum += x2_tmp[2] as i64 + x2_tmp[1] as i64 + x2_tmp[0] as i64;
    xy_sum_32 = _mm_setzero_si128();
    xz_sum_32 = _mm_setzero_si128();
    x_sum_32 = _mm_setzero_si128();
    x2_sum_32 = _mm_setzero_si128();
    *x2_sum_out = x2_sum;
    *_rw128 = [x2_sum_32, x_sum_32, xy_sum_32, xz_sum_32];
}

#[target_feature(enable = "sse4.1")]
pub unsafe extern "C-unwind" fn av1_get_horver_correlation_full_sse4_1(
    diff: *const i16,
    stride: i32,
    width: i32,
    height: i32,
    hcorr: *mut f32,
    vcorr: *mut f32,
) {
    // SAFETY: Caller guarantees x86-64 `sse4.1` is available and pointer arguments (`diff`, `hcorr`, `vcorr`) are valid for the region and alignment accessed by `av1_get_horver_correlation_full_sse4_1`.
    // The following notation is used:
    // x - current pixel
    // y - right neighbour pixel
    // z - below neighbour pixel
    // w - down-right neighbour pixel
    let mut xy_sum: i64 = 0;
    let mut xz_sum: i64 = 0;
    let mut x_sum: i64 = 0;
    let mut x2_sum: i64 = 0;
    // Process horizontal and vertical correlations through the body in 4x4
    // blocks.  This excludes the final row and column and possibly one extra
    // column depending how 3 divides into width and height
    let mut xy_tmp: [i32; 4] = [0, 0, 0, 0];
    let mut xz_tmp: [i32; 4] = [0, 0, 0, 0];
    let mut x_tmp: [i32; 4] = [0, 0, 0, 0];
    let mut x2_tmp: [i32; 4] = [0, 0, 0, 0];
    let mut xy_sum_32: __m128i = _mm_setzero_si128();
    let mut xz_sum_32: __m128i = _mm_setzero_si128();
    let mut x_sum_32: __m128i = _mm_setzero_si128();
    let mut x2_sum_32: __m128i = _mm_setzero_si128();
    for i in (0..=height - 4).step_by(3) {
        for j in (0..=width - 4).step_by(3) {
            horver_correlation_4x4_ref(
                diff.offset((i * stride + j) as isize),
                stride,
                &mut xy_sum_32,
                &raw mut xz_sum_32,
                &raw mut x_sum_32,
                &raw mut x2_sum_32,
            );
        }
        xx_storeu_128(xy_tmp.as_mut_ptr() as *mut core::ffi::c_void, xy_sum_32);
        xx_storeu_128(xz_tmp.as_mut_ptr() as *mut core::ffi::c_void, xz_sum_32);
        xx_storeu_128(x_tmp.as_mut_ptr() as *mut core::ffi::c_void, x_sum_32);
        xx_storeu_128(x2_tmp.as_mut_ptr() as *mut core::ffi::c_void, x2_sum_32);
        xy_sum += xy_tmp[3] as i64 + xy_tmp[2] as i64 + xy_tmp[1] as i64;
        xz_sum += xz_tmp[3] as i64 + xz_tmp[2] as i64 + xz_tmp[0] as i64;
        x_sum += x_tmp[3] as i64 + x_tmp[2] as i64 + x_tmp[1] as i64 + x_tmp[0] as i64;
        let mut _rw128 = [x2_sum_32, x_sum_32, xy_sum_32, xz_sum_32];
        av1_get_horver_correlation_full_sse4_1_simd_1(&mut x2_sum, &x2_tmp, &mut _rw128);
        [x2_sum_32, x_sum_32, xy_sum_32, xz_sum_32] = _rw128;
    }
    // x_sum now covers every pixel except the final 1-2 rows and 1-2 cols
    let mut x_finalrow: i64 = 0;
    let mut x_finalcol: i64 = 0;
    let mut x2_finalrow: i64 = 0;
    let mut x2_finalcol: i64 = 0;
    // Do we have 2 rows remaining or just the one?  Note that width and height
    // are powers of 2, so each modulo 3 must be 1 or 2.
    if height % 3 == 1 {
        // Just horiz corrs on the final row
        let x0: i16 = *diff.offset(((height - 1) * stride) as isize);
        x_sum += x0 as i64;
        x_finalrow += x0 as i64;
        x2_sum += (x0 as i32 * x0 as i32) as i64;
        x2_finalrow += (x0 as i32 * x0 as i32) as i64;
        for j in 0..width - 1 {
            let x: i16 = *diff.offset(((height - 1) * stride + j) as isize);
            let y: i16 = *diff.offset(((height - 1) * stride + j + 1) as isize);
            xy_sum += (x as i32 * y as i32) as i64;
            x_sum += y as i64;
            x2_sum += (y as i32 * y as i32) as i64;
            x_finalrow += y as i64;
            x2_finalrow += (y as i32 * y as i32) as i64;
        }
    } else {
        // Two rows remaining to do
        let x0: i16 = *diff.offset(((height - 2) * stride) as isize);
        let z0: i16 = *diff.offset(((height - 1) * stride) as isize);
        x_sum += (x0 as i32 + z0 as i32) as i64;
        x2_sum += (x0 as i32 * x0 as i32 + z0 as i32 * z0 as i32) as i64;
        x_finalrow += z0 as i64;
        x2_finalrow += (z0 as i32 * z0 as i32) as i64;
        for j in 0..width - 1 {
            let x: i16 = *diff.offset(((height - 2) * stride + j) as isize);
            let y: i16 = *diff.offset(((height - 2) * stride + j + 1) as isize);
            let z: i16 = *diff.offset(((height - 1) * stride + j) as isize);
            let w: i16 = *diff.offset(((height - 1) * stride + j + 1) as isize);
            // Horizontal and vertical correlations for the penultimate row:
            xy_sum += (x as i32 * y as i32) as i64;
            xz_sum += (x as i32 * z as i32) as i64;
            // Now just horizontal correlations for the final row:
            xy_sum += (z as i32 * w as i32) as i64;
            x_sum += (y as i32 + w as i32) as i64;
            x2_sum += (y as i32 * y as i32 + w as i32 * w as i32) as i64;
            x_finalrow += w as i64;
            x2_finalrow += (w as i32 * w as i32) as i64;
        }
    }
    // Do we have 2 columns remaining or just the one?
    if width % 3 == 1 {
        // Just vert corrs on the final col
        let x0: i16 = *diff.offset((width - 1) as isize);
        x_sum += x0 as i64;
        x_finalcol += x0 as i64;
        x2_sum += (x0 as i32 * x0 as i32) as i64;
        x2_finalcol += (x0 as i32 * x0 as i32) as i64;
        for i in 0..height - 1 {
            let x: i16 = *diff.offset((i * stride + width - 1) as isize);
            let z: i16 = *diff.offset(((i + 1) * stride + width - 1) as isize);
            xz_sum += (x as i32 * z as i32) as i64;
            x_finalcol += z as i64;
            x2_finalcol += (z as i32 * z as i32) as i64;
            // So the bottom-right elements don't get counted twice:
            if i < height - (if height % 3 == 1 { 2 } else { 3 }) {
                x_sum += z as i64;
                x2_sum += (z as i32 * z as i32) as i64;
            }
        }
    } else {
        // Two cols remaining
        let x0: i16 = *diff.offset((width - 2) as isize);
        let y0: i16 = *diff.offset((width - 1) as isize);
        x_sum += (x0 as i32 + y0 as i32) as i64;
        x2_sum += (x0 as i32 * x0 as i32 + y0 as i32 * y0 as i32) as i64;
        x_finalcol += y0 as i64;
        x2_finalcol += (y0 as i32 * y0 as i32) as i64;
        for i in 0..height - 1 {
            let x: i16 = *diff.offset((i * stride + width - 2) as isize);
            let y: i16 = *diff.offset((i * stride + width - 1) as isize);
            let z: i16 = *diff.offset(((i + 1) * stride + width - 2) as isize);
            let w: i16 = *diff.offset(((i + 1) * stride + width - 1) as isize);
            // Horizontal and vertical correlations for the penultimate col:
            // Skip these on the last iteration of this loop if we also had two
            // rows remaining, otherwise the final horizontal and vertical correlation
            // get erroneously processed twice
            if i < height - 2 || height % 3 == 1 {
                xy_sum += (x as i32 * y as i32) as i64;
                xz_sum += (x as i32 * z as i32) as i64;
            }
            x_finalcol += w as i64;
            x2_finalcol += (w as i32 * w as i32) as i64;
            // So the bottom-right elements don't get counted twice:
            if i < height - (if height % 3 == 1 { 2 } else { 3 }) {
                x_sum += (z as i32 + w as i32) as i64;
                x2_sum += (z as i32 * z as i32 + w as i32 * w as i32) as i64;
            }
            // Now just vertical correlations for the final column:
            xz_sum += (y as i32 * w as i32) as i64;
        }
    }
    // Calculate the simple sums and squared-sums
    let mut x_firstrow: i64 = 0;
    let mut x_firstcol: i64 = 0;
    let mut x2_firstrow: i64 = 0;
    let mut x2_firstcol: i64 = 0;
    for j in 0..width {
        x_firstrow += *diff.offset(j as isize) as i64;
        x2_firstrow += (*diff.offset(j as isize) as i32 * *diff.offset(j as isize) as i32) as i64;
    }
    for i in 0..height {
        x_firstcol += *diff.offset((i * stride) as isize) as i64;
        x2_firstcol += (*diff.offset((i * stride) as isize) as i32
            * *diff.offset((i * stride) as isize) as i32) as i64;
    }
    let mut xhor_sum: i64 = x_sum - x_finalcol;
    let mut xver_sum: i64 = x_sum - x_finalrow;
    let mut y_sum: i64 = x_sum - x_firstcol;
    let mut z_sum: i64 = x_sum - x_firstrow;
    let mut x2hor_sum: i64 = x2_sum - x2_finalcol;
    let mut x2ver_sum: i64 = x2_sum - x2_finalrow;
    let mut y2_sum: i64 = x2_sum - x2_firstcol;
    let mut z2_sum: i64 = x2_sum - x2_firstrow;
    let num_hor: f32 = (height * (width - 1)) as f32;
    let num_ver: f32 = ((height - 1) * width) as f32;
    let xhor_var_n: f32 = x2hor_sum as f32 - (xhor_sum * xhor_sum) as f32 / num_hor;
    let xver_var_n: f32 = x2ver_sum as f32 - (xver_sum * xver_sum) as f32 / num_ver;
    let y_var_n: f32 = y2_sum as f32 - (y_sum * y_sum) as f32 / num_hor;
    let z_var_n: f32 = z2_sum as f32 - (z_sum * z_sum) as f32 / num_ver;
    let xy_var_n: f32 = xy_sum as f32 - (xhor_sum * y_sum) as f32 / num_hor;
    let xz_var_n: f32 = xz_sum as f32 - (xver_sum * z_sum) as f32 / num_ver;
    if xhor_var_n > 0 as f32 && y_var_n > 0 as f32 {
        *hcorr = xy_var_n / sqrtf(xhor_var_n * y_var_n);
        *hcorr = if *hcorr < 0 as f32 { 0 as f32 } else { *hcorr };
    } else {
        *hcorr = 1.0;
    }
    if xver_var_n > 0 as f32 && z_var_n > 0 as f32 {
        *vcorr = xz_var_n / sqrtf(xver_var_n * z_var_n);
        *vcorr = if *vcorr < 0 as f32 { 0 as f32 } else { *vcorr };
    } else {
        *vcorr = 1.0;
    }
}
