/*
 * Copyright (c) 2021, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

// Translated from upstream/aom/aom_dsp/x86/intrapred_sse4.c (ADR 0056, ADR 0058).
// Upstream compiles it with -msse41. The functions were
// transliterated with a typing-aware C-subset printer (not C2Rust) and
// reviewed against the C function by function: the same sequence of intrinsic
// and helper calls, constants and operators in order (ADR 0058).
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
use crate::simd::aom_dsp__x86__intrapred_utils::*;
use crate::simd::aom_dsp__x86__intrapred_x86::*;
use crate::simd::aom_dsp__x86__lpf_common_sse2::*;
use crate::simd::aom_dsp__x86__synonyms::*;
use core::arch::x86_64::*;

const SMOOTH_WEIGHT_LOG2_SCALE: i32 = 8;

// SSE2
// SSE4.1
// Low bit depth functions
static Mask: Aligned16<[[[u8; 16]; 33]; 2]> = Aligned16([
    [
        [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        [0xff, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        [0xff, 0xff, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        [0xff, 0xff, 0xff, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        [0xff, 0xff, 0xff, 0xff, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        [
            0xff, 0xff, 0xff, 0xff, 0xff, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        ],
        [
            0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        ],
        [
            0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        ],
        [
            0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0, 0, 0, 0, 0, 0, 0, 0,
        ],
        [
            0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0, 0, 0, 0, 0, 0, 0,
        ],
        [
            0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0, 0, 0, 0, 0, 0,
        ],
        [
            0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0, 0, 0, 0, 0,
        ],
        [
            0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0, 0, 0, 0,
        ],
        [
            0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0, 0, 0,
        ],
        [
            0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0,
            0,
        ],
        [
            0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff,
            0xff, 0,
        ],
        [
            0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff,
            0xff, 0xff,
        ],
        [
            0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff,
            0xff, 0xff,
        ],
        [
            0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff,
            0xff, 0xff,
        ],
        [
            0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff,
            0xff, 0xff,
        ],
        [
            0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff,
            0xff, 0xff,
        ],
        [
            0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff,
            0xff, 0xff,
        ],
        [
            0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff,
            0xff, 0xff,
        ],
        [
            0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff,
            0xff, 0xff,
        ],
        [
            0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff,
            0xff, 0xff,
        ],
        [
            0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff,
            0xff, 0xff,
        ],
        [
            0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff,
            0xff, 0xff,
        ],
        [
            0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff,
            0xff, 0xff,
        ],
        [
            0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff,
            0xff, 0xff,
        ],
        [
            0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff,
            0xff, 0xff,
        ],
        [
            0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff,
            0xff, 0xff,
        ],
        [
            0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff,
            0xff, 0xff,
        ],
        [
            0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff,
            0xff, 0xff,
        ],
    ],
    [
        [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        [0xff, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        [0xff, 0xff, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        [0xff, 0xff, 0xff, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        [0xff, 0xff, 0xff, 0xff, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        [
            0xff, 0xff, 0xff, 0xff, 0xff, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        ],
        [
            0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        ],
        [
            0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        ],
        [
            0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0, 0, 0, 0, 0, 0, 0, 0,
        ],
        [
            0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0, 0, 0, 0, 0, 0, 0,
        ],
        [
            0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0, 0, 0, 0, 0, 0,
        ],
        [
            0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0, 0, 0, 0, 0,
        ],
        [
            0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0, 0, 0, 0,
        ],
        [
            0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0, 0, 0,
        ],
        [
            0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0,
            0,
        ],
        [
            0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff,
            0xff, 0,
        ],
        [
            0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff,
            0xff, 0xff,
        ],
    ],
]);

// clang-format on
#[inline]
#[target_feature(enable = "sse4.1")]
fn dr_prediction_z1_HxW_internal_sse4_1_body(
    (H, W, upsample_above, dx): (i32, i32, i32, i32),
    _op0: impl Fn(isize) -> u8,
    _op1: impl Fn(isize, __m128i),
    _op2: impl Fn(isize) -> __m128i,
) {
    let frac_bits: i32 = 6 - upsample_above;
    let max_base_x: i32 = (W + H - 1) << upsample_above;
    debug_assert!(dx > 0);
    // pre-filter above pixels
    // store in temp buffers:
    //   above[x] * 32 + 16
    //   above[x+1] - above[x]
    // final pixels will be calculated as:
    //   (above[x] * 32 + 16 + (above[x+1] - above[x]) * shift) >> 5
    let mut a0: __m128i;
    let mut a1: __m128i;
    let mut a32: __m128i;
    let mut a16: __m128i;
    let mut diff: __m128i;
    let mut c3f: __m128i;
    let mut a_mbase_x: __m128i;
    a16 = _mm_set1_epi16(16);
    a_mbase_x = _mm_set1_epi8(_op0(max_base_x as isize) as i8);
    c3f = _mm_set1_epi16(0x3f);
    let mut x: i32 = dx;
    for r in 0..W {
        let mut b: __m128i;
        let mut res: __m128i;
        let mut res1: __m128i;
        let mut shift: __m128i;
        let mut a0_above: __m128i;
        let mut a1_above: __m128i;
        let mut base: i32 = x >> frac_bits;
        let mut base_max_diff: i32 = (max_base_x - base) >> upsample_above;
        if base_max_diff <= 0 {
            for i in r..W {
                _op1(i as isize, a_mbase_x);
            } // save 4 values
            return;
        }
        if base_max_diff > H {
            base_max_diff = H;
        }
        a0_above = _op2(base as isize);
        a1_above = _op2((base as isize) + 1_isize);
        if upsample_above != 0 {
            a0_above = _mm_shuffle_epi8(a0_above, {
                let _a = &EvenOddMaskx.0[0];
                _mm_setr_epi8(
                    _a[0] as i8,
                    _a[1] as i8,
                    _a[2] as i8,
                    _a[3] as i8,
                    _a[4] as i8,
                    _a[5] as i8,
                    _a[6] as i8,
                    _a[7] as i8,
                    _a[8] as i8,
                    _a[9] as i8,
                    _a[10] as i8,
                    _a[11] as i8,
                    _a[12] as i8,
                    _a[13] as i8,
                    _a[14] as i8,
                    _a[15] as i8,
                )
            });
            a1_above = _mm_srli_si128::<8>(a0_above);
            shift = _mm_srli_epi16::<{ 1 }>(_mm_and_si128(
                _mm_sll_epi16(_mm_set1_epi16(x as i16), _mm_cvtsi32_si128(upsample_above)),
                c3f,
            ));
        } else {
            shift = _mm_srli_epi16::<{ 1 }>(_mm_and_si128(_mm_set1_epi16(x as i16), c3f));
        }
        // lower half
        a0 = _mm_cvtepu8_epi16(a0_above);
        a1 = _mm_cvtepu8_epi16(a1_above);
        diff = _mm_sub_epi16(a1, a0); // a[x+1] - a[x]
        a32 = _mm_slli_epi16::<{ 5 }>(a0); // a[x] * 32
        a32 = _mm_add_epi16(a32, a16); // a[x] * 32 + 16
        b = _mm_mullo_epi16(diff, shift);
        res = _mm_add_epi16(a32, b);
        res = _mm_srli_epi16::<{ 5 }>(res);
        // uppar half
        a0 = _mm_cvtepu8_epi16(_mm_srli_si128::<8>(a0_above));
        a1 = _mm_cvtepu8_epi16(_mm_srli_si128::<8>(a1_above));
        diff = _mm_sub_epi16(a1, a0); // a[x+1] - a[x]
        a32 = _mm_slli_epi16::<{ 5 }>(a0); // a[x] * 32
        a32 = _mm_add_epi16(a32, a16); // a[x] * 32 + 16
        b = _mm_mullo_epi16(diff, shift);
        res1 = _mm_add_epi16(a32, b);
        res1 = _mm_srli_epi16::<{ 5 }>(res1);
        res = _mm_packus_epi16(res, res1);
        _op1(
            r as isize,
            _mm_blendv_epi8(a_mbase_x, res, {
                let _a = &Mask.0[0][base_max_diff as usize];
                _mm_setr_epi8(
                    _a[0] as i8,
                    _a[1] as i8,
                    _a[2] as i8,
                    _a[3] as i8,
                    _a[4] as i8,
                    _a[5] as i8,
                    _a[6] as i8,
                    _a[7] as i8,
                    _a[8] as i8,
                    _a[9] as i8,
                    _a[10] as i8,
                    _a[11] as i8,
                    _a[12] as i8,
                    _a[13] as i8,
                    _a[14] as i8,
                    _a[15] as i8,
                )
            }),
        );
        x += dx;
    }
}

#[inline]
#[target_feature(enable = "sse4.1")]
unsafe fn dr_prediction_z1_HxW_internal_sse4_1(
    H: i32,
    W: i32,
    dst: *mut __m128i,
    above: *const u8,
    upsample_above: i32,
    dx: i32,
) {
    // SAFETY: Caller guarantees x86-64 `sse4.1` is available and pointer arguments (`dst`, `above`) are valid for the region and alignment accessed by `dr_prediction_z1_HxW_internal_sse4_1`.
    dr_prediction_z1_HxW_internal_sse4_1_body(
        (H, W, upsample_above, dx),
        _rd(above),
        _wr(dst),
        _rdu(above),
    );
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn dr_prediction_z1_4xN_sse4_1_body(
    (N, stride, upsample_above, dx): (i32, isize, i32, i32),
    _op0: impl Fn(i32, i32, &mut [__m128i], isize, i32, i32),
    _op1: impl Fn(isize, i32),
) {
    let mut dstvec: [__m128i; 16] = [_mm_setzero_si128(); 16];
    _op0(4, N, &mut dstvec[..], 0_isize, upsample_above, dx);
    for i in 0..N {
        _op1(stride * i as isize, _mm_cvtsi128_si32(dstvec[i as usize]));
    }
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn dr_prediction_z1_8xN_sse4_1_body(
    (N, stride, upsample_above, dx): (i32, isize, i32, i32),
    _op0: impl Fn(i32, i32, &mut [__m128i], isize, i32, i32),
    _op1: impl Fn(isize, i64),
) {
    let mut dstvec: [__m128i; 32] = [_mm_setzero_si128(); 32];
    _op0(8, N, &mut dstvec[..], 0_isize, upsample_above, dx);
    for i in 0..N {
        _op1(stride * i as isize, _mm_cvtsi128_si64(dstvec[i as usize]));
    }
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn dr_prediction_z1_16xN_sse4_1_body(
    (N, stride, upsample_above, dx): (i32, isize, i32, i32),
    _op0: impl Fn(i32, i32, &mut [__m128i], isize, i32, i32),
    _op1: impl Fn(isize, __m128i),
) {
    let mut dstvec: [__m128i; 64] = [_mm_setzero_si128(); 64];
    _op0(16, N, &mut dstvec[..], 0_isize, upsample_above, dx);
    for i in 0..N {
        _op1(stride * i as isize, dstvec[i as usize]);
    }
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn dr_prediction_z1_32xN_internal_sse4_1_body(
    (N, upsample_above, dx): (i32, i32, i32),
    _op0: impl Fn(isize) -> u8,
    _op1: impl Fn(isize, __m128i),
    _op2: impl Fn(isize, __m128i),
    _op3: impl Fn(isize) -> __m128i,
) {
    // here upsample_above is 0 by design of av1_use_intra_edge_upsample
    let _ = upsample_above;
    let frac_bits: i32 = 6;
    let max_base_x: i32 = 32 + N - 1;
    // pre-filter above pixels
    // store in temp buffers:
    //   above[x] * 32 + 16
    //   above[x+1] - above[x]
    // final pixels will be calculated as:
    //   (above[x] * 32 + 16 + (above[x+1] - above[x]) * shift) >> 5
    let mut a0: __m128i;
    let mut a1: __m128i;
    let mut a32: __m128i;
    let mut a16: __m128i;
    let mut a_mbase_x: __m128i;
    let mut diff: __m128i;
    let mut c3f: __m128i;
    a16 = _mm_set1_epi16(16);
    a_mbase_x = _mm_set1_epi8(_op0(max_base_x as isize) as i8);
    c3f = _mm_set1_epi16(0x3f);
    let mut x: i32 = dx;
    for r in 0..N {
        let mut b: __m128i;
        let mut res: __m128i;
        let mut res1: __m128i;
        let mut res16: [__m128i; 2] = [_mm_setzero_si128(); 2];
        let mut a0_above: __m128i;
        let mut a1_above: __m128i;
        let mut base: i32 = x >> frac_bits;
        let mut base_max_diff: i32 = max_base_x - base;
        if base_max_diff <= 0 {
            for i in r..N {
                _op1(i as isize, a_mbase_x); // save 32 values
                _op2(i as isize, a_mbase_x);
            }
            return;
        }
        if base_max_diff > 32 {
            base_max_diff = 32;
        }
        let mut shift: __m128i =
            _mm_srli_epi16::<{ 1 }>(_mm_and_si128(_mm_set1_epi16(x as i16), c3f));
        {
            let mut j: i32 = 0;
            let mut jj: i32 = 0;
            while j < 32 {
                let mut mdiff: i32 = base_max_diff - j;
                if mdiff <= 0 {
                    res16[jj as usize] = a_mbase_x;
                } else {
                    a0_above = _op3((base as isize) + (j as isize));
                    a1_above = _op3((base as isize) + (j as isize) + 1_isize);
                    // lower half
                    a0 = _mm_cvtepu8_epi16(a0_above);
                    a1 = _mm_cvtepu8_epi16(a1_above);
                    diff = _mm_sub_epi16(a1, a0); // a[x+1] - a[x]
                    a32 = _mm_slli_epi16::<{ 5 }>(a0); // a[x] * 32
                    a32 = _mm_add_epi16(a32, a16); // a[x] * 32 + 16
                    b = _mm_mullo_epi16(diff, shift);
                    res = _mm_add_epi16(a32, b);
                    res = _mm_srli_epi16::<{ 5 }>(res);
                    // uppar half
                    a0 = _mm_cvtepu8_epi16(_mm_srli_si128::<8>(a0_above));
                    a1 = _mm_cvtepu8_epi16(_mm_srli_si128::<8>(a1_above));
                    diff = _mm_sub_epi16(a1, a0); // a[x+1] - a[x]
                    a32 = _mm_slli_epi16::<{ 5 }>(a0); // a[x] * 32
                    a32 = _mm_add_epi16(a32, a16); // a[x] * 32 + 16
                    b = _mm_mullo_epi16(diff, shift);
                    res1 = _mm_add_epi16(a32, b);
                    res1 = _mm_srli_epi16::<{ 5 }>(res1);
                    res16[jj as usize] = _mm_packus_epi16(res, res1);
                }
                j += 16;
                jj += 1;
            }
        } // 16 8bit values
        _op1(
            r as isize,
            _mm_blendv_epi8(a_mbase_x, res16[0], {
                let _a = &Mask.0[0][base_max_diff as usize];
                _mm_setr_epi8(
                    _a[0] as i8,
                    _a[1] as i8,
                    _a[2] as i8,
                    _a[3] as i8,
                    _a[4] as i8,
                    _a[5] as i8,
                    _a[6] as i8,
                    _a[7] as i8,
                    _a[8] as i8,
                    _a[9] as i8,
                    _a[10] as i8,
                    _a[11] as i8,
                    _a[12] as i8,
                    _a[13] as i8,
                    _a[14] as i8,
                    _a[15] as i8,
                )
            }),
        ); // 16 8bit values
        _op2(
            r as isize,
            _mm_blendv_epi8(a_mbase_x, res16[1], {
                let _a = &Mask.0[1][base_max_diff as usize];
                _mm_setr_epi8(
                    _a[0] as i8,
                    _a[1] as i8,
                    _a[2] as i8,
                    _a[3] as i8,
                    _a[4] as i8,
                    _a[5] as i8,
                    _a[6] as i8,
                    _a[7] as i8,
                    _a[8] as i8,
                    _a[9] as i8,
                    _a[10] as i8,
                    _a[11] as i8,
                    _a[12] as i8,
                    _a[13] as i8,
                    _a[14] as i8,
                    _a[15] as i8,
                )
            }),
        ); // 16 8bit values
        x += dx;
    }
}

#[inline]
#[target_feature(enable = "sse4.1")]
unsafe fn dr_prediction_z1_32xN_internal_sse4_1(
    N: i32,
    dstvec: *mut __m128i,
    dstvec_h: *mut __m128i,
    above: *const u8,
    upsample_above: i32,
    dx: i32,
) {
    // SAFETY: Caller guarantees x86-64 `sse4.1` is available and pointer arguments (`dstvec`, `dstvec_h`, `above`) are valid for the region and alignment accessed by `dr_prediction_z1_32xN_internal_sse4_1`.
    dr_prediction_z1_32xN_internal_sse4_1_body(
        (N, upsample_above, dx),
        _rd(above),
        _wr(dstvec),
        _wr(dstvec_h),
        _rdu(above),
    );
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn dr_prediction_z1_32xN_sse4_1_body(
    (N, stride, upsample_above, dx): (i32, isize, i32, i32),
    _op0: impl Fn(i32, &mut [__m128i], isize, &mut [__m128i], isize, i32, i32),
    _op1: impl Fn(isize, __m128i),
) {
    let mut dstvec: [__m128i; 64] = [_mm_setzero_si128(); 64];
    let mut dstvec_h: [__m128i; 64] = [_mm_setzero_si128(); 64];
    _op0(
        N,
        &mut dstvec[..],
        0_isize,
        &mut dstvec_h[..],
        0_isize,
        upsample_above,
        dx,
    );
    for i in 0..N {
        _op1(stride * i as isize, dstvec[i as usize]);
        _op1((stride * i as isize) + 16_isize, dstvec_h[i as usize]);
    }
}

#[inline]
#[target_feature(enable = "sse4.1")]
unsafe fn dr_prediction_z1_32xN_sse4_1(
    N: i32,
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    upsample_above: i32,
    dx: i32,
) {
    // SAFETY: Caller guarantees x86-64 `sse4.1` is available and pointer arguments (`dst`, `above`) are valid for the region and alignment accessed by `dr_prediction_z1_32xN_sse4_1`.
    dr_prediction_z1_32xN_sse4_1_body(
        (N, stride, upsample_above, dx),
        |a0, a1, o1, a2, o2, a4, a5| unsafe {
            dr_prediction_z1_32xN_internal_sse4_1(
                a0,
                a1.as_mut_ptr().offset(o1),
                a2.as_mut_ptr().offset(o2),
                above,
                a4,
                a5,
            )
        },
        _wru(dst),
    );
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn dr_prediction_z1_64xN_sse4_1_body(
    (N, stride, upsample_above, dx): (i32, isize, i32, i32),
    _op0: impl Fn(isize) -> u8,
    _op1: impl Fn(isize, __m128i),
    _op2: impl Fn(isize) -> __m128i,
) {
    let mut dst: isize = 0;
    // here upsample_above is 0 by design of av1_use_intra_edge_upsample
    let _ = upsample_above;
    let frac_bits: i32 = 6;
    let max_base_x: i32 = 64 + N - 1;
    // pre-filter above pixels
    // store in temp buffers:
    //   above[x] * 32 + 16
    //   above[x+1] - above[x]
    // final pixels will be calculated as:
    //   (above[x] * 32 + 16 + (above[x+1] - above[x]) * shift) >> 5
    let mut a0: __m128i;
    let mut a1: __m128i;
    let mut a32: __m128i;
    let mut a16: __m128i;
    let mut a_mbase_x: __m128i;
    let mut diff: __m128i;
    let mut c3f: __m128i;
    let mut max_base: __m128i;
    let mut base_inc: __m128i;
    let mut mask: __m128i;
    a16 = _mm_set1_epi16(16);
    a_mbase_x = _mm_set1_epi8(_op0(max_base_x as isize) as i8);
    max_base = _mm_set1_epi8(max_base_x as i8);
    c3f = _mm_set1_epi16(0x3f);
    let mut x: i32 = dx;
    {
        let mut r: i32 = 0;
        while r < N {
            let mut b: __m128i;
            let mut res: __m128i;
            let mut res1: __m128i;
            let mut base: i32 = x >> frac_bits;
            if base >= max_base_x {
                for i in r..N {
                    _op1(dst, a_mbase_x); // save 32 values
                    _op1(dst + 16_isize, a_mbase_x);
                    _op1(dst + 32_isize, a_mbase_x);
                    _op1(dst + 48_isize, a_mbase_x);
                    dst = dst + (stride);
                }
                return;
            }
            let mut shift: __m128i =
                _mm_srli_epi16::<{ 1 }>(_mm_and_si128(_mm_set1_epi16(x as i16), c3f)); // 8 element
            let mut a0_above: __m128i;
            let mut a1_above: __m128i;
            let mut res_val: __m128i;
            for j in (0..64).step_by(16) {
                let mut mdif: i32 = max_base_x - (base + j);
                if mdif <= 0 {
                    _op1(dst + (j as isize), a_mbase_x);
                } else {
                    a0_above = _op2((base as isize) + (j as isize)); // load 16 element
                    a1_above = _op2((base as isize) + 1_isize + (j as isize));
                    // lower half
                    a0 = _mm_cvtepu8_epi16(a0_above);
                    a1 = _mm_cvtepu8_epi16(a1_above);
                    diff = _mm_sub_epi16(a1, a0); // a[x+1] - a[x]
                    a32 = _mm_slli_epi16::<{ 5 }>(a0); // a[x] * 32
                    a32 = _mm_add_epi16(a32, a16); // a[x] * 32 + 16
                    b = _mm_mullo_epi16(diff, shift);
                    res = _mm_add_epi16(a32, b);
                    res = _mm_srli_epi16::<{ 5 }>(res);
                    // uppar half
                    a0 = _mm_cvtepu8_epi16(_mm_srli_si128::<8>(a0_above));
                    a1 = _mm_cvtepu8_epi16(_mm_srli_si128::<8>(a1_above));
                    diff = _mm_sub_epi16(a1, a0); // a[x+1] - a[x]
                    a32 = _mm_slli_epi16::<{ 5 }>(a0); // a[x] * 32
                    a32 = _mm_add_epi16(a32, a16); // a[x] * 32 + 16
                    b = _mm_mullo_epi16(diff, shift);
                    res1 = _mm_add_epi16(a32, b);
                    res1 = _mm_srli_epi16::<{ 5 }>(res1);
                    res = _mm_packus_epi16(res, res1); // 16 8bit values
                    base_inc = _mm_setr_epi8(
                        (base + j) as i8,
                        (base + j + 1) as i8,
                        (base + j + 2) as i8,
                        (base + j + 3) as i8,
                        (base + j + 4) as i8,
                        (base + j + 5) as i8,
                        (base + j + 6) as i8,
                        (base + j + 7) as i8,
                        (base + j + 8) as i8,
                        (base + j + 9) as i8,
                        (base + j + 10) as i8,
                        (base + j + 11) as i8,
                        (base + j + 12) as i8,
                        (base + j + 13) as i8,
                        (base + j + 14) as i8,
                        (base + j + 15) as i8,
                    );
                    mask = _mm_cmpgt_epi8(_mm_subs_epu8(max_base, base_inc), _mm_setzero_si128());
                    res_val = _mm_blendv_epi8(a_mbase_x, res, mask);
                    _op1(dst + (j as isize), res_val);
                }
            }
            x += dx;
            r += 1;
            dst = dst + (stride);
        }
    }
}

#[inline]
#[target_feature(enable = "sse4.1")]
unsafe fn dr_prediction_z1_64xN_sse4_1(
    N: i32,
    mut dst: *mut u8,
    stride: isize,
    above: *const u8,
    upsample_above: i32,
    dx: i32,
) {
    // SAFETY: Caller guarantees x86-64 `sse4.1` is available and pointer arguments (`dst`, `above`) are valid for the region and alignment accessed by `dr_prediction_z1_64xN_sse4_1`.
    dr_prediction_z1_64xN_sse4_1_body(
        (N, stride, upsample_above, dx),
        _rd(above),
        _wru(dst),
        _rdu(above),
    );
}

// Directional prediction, zone 1: 0 < angle < 90
#[inline]
#[target_feature(enable = "sse4.1")]
fn av1_dr_prediction_z1_sse4_1_body<
    _F0: Fn(isize) -> __m128i,
    _F1: Fn(isize) -> u8,
    _F2: Fn(isize, i32),
    _F3: Fn(isize, i64),
    _F4: Fn(isize, __m128i),
>(
    (upsample_above, _op6, _op5, _op1, bw): (i32, _F0, _F1, _F2, i32),
    (_op2, _op3, stride, bh, dx, dy): (_F3, _F4, isize, i32, i32, i32),
    _op0: impl Fn(i32, i32, &mut [__m128i], isize, isize, i32, i32),
    _op4: impl Fn(i32, &mut [__m128i], isize, &mut [__m128i], isize, isize, i32, i32),
) {
    let _ = 0_isize;
    let _ = dy;
    match bw {
        4 => {
            dr_prediction_z1_4xN_sse4_1_body(
                (bh, stride, upsample_above, dx),
                |a0, a1, a2, o2, a4, a5| _op0(a0, a1, a2, o2, 0_isize, a4, a5),
                &_op1,
            );
        }
        8 => {
            dr_prediction_z1_8xN_sse4_1_body(
                (bh, stride, upsample_above, dx),
                |a0, a1, a2, o2, a4, a5| _op0(a0, a1, a2, o2, 0_isize, a4, a5),
                &_op2,
            );
        }
        16 => {
            dr_prediction_z1_16xN_sse4_1_body(
                (bh, stride, upsample_above, dx),
                |a0, a1, a2, o2, a4, a5| _op0(a0, a1, a2, o2, 0_isize, a4, a5),
                &_op3,
            );
        }
        32 => {
            dr_prediction_z1_32xN_sse4_1_body(
                (bh, stride, upsample_above, dx),
                |a0, a1, o1, a2, o2, a4, a5| _op4(a0, a1, o1, a2, o2, 0_isize, a4, a5),
                &_op3,
            );
        }
        64 => {
            dr_prediction_z1_64xN_sse4_1_body(
                (bh, stride, upsample_above, dx),
                &_op5,
                &_op3,
                &_op6,
            );
        }
        _ => {
            debug_assert!(0 != 0, "Invalid block size");
        }
    }
    return;
}

#[target_feature(enable = "sse4.1")]
pub unsafe extern "C-unwind" fn av1_dr_prediction_z1_sse4_1(
    dst: *mut u8,
    stride: isize,
    bw: i32,
    bh: i32,
    above: *const u8,
    left: *const u8,
    upsample_above: i32,
    dx: i32,
    dy: i32,
) {
    // SAFETY: Caller guarantees x86-64 `sse4.1` is available and pointer arguments (`dst`, `above`, `left`) are valid for the region and alignment accessed by `av1_dr_prediction_z1_sse4_1`.
    av1_dr_prediction_z1_sse4_1_body(
        (upsample_above, _rdu(above), _rd(above), _wru(dst), bw),
        (_wru(dst), _wru(dst), stride, bh, dx, dy),
        |a0, a1, a2, o2, o3, a4, a5| unsafe {
            dr_prediction_z1_HxW_internal_sse4_1(
                a0,
                a1,
                a2.as_mut_ptr().offset(o2),
                above.offset(o3),
                a4,
                a5,
            )
        },
        |a0, a1, o1, a2, o2, o3, a4, a5| unsafe {
            dr_prediction_z1_32xN_internal_sse4_1(
                a0,
                a1.as_mut_ptr().offset(o1),
                a2.as_mut_ptr().offset(o2),
                above.offset(o3),
                a4,
                a5,
            )
        },
    );
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn dr_prediction_z2_Nx4_sse4_1_body<
    _F0: Fn(isize) -> i16,
    _F1: Fn(isize, __m128i),
    _F2: Fn(isize) -> __m128i,
    _F3: Fn(isize) -> u8,
    _F4: Fn(isize, i32),
>(
    (_op2, _op1, dx): (_F0, _F1, i32),
    (upsample_above, upsample_left, _op0, _op3): (i32, i32, _F2, _F3),
    (_op4, stride, dy, N): (_F4, isize, i32, i32),
) {
    let mut dst: isize = 0;
    let min_base_x: i32 = -(1 << upsample_above);
    let min_base_y: i32 = -(1 << upsample_left);
    let frac_bits_x: i32 = 6 - upsample_above;
    let frac_bits_y: i32 = 6 - upsample_left;
    debug_assert!(dx > 0);
    // pre-filter above pixels
    // store in temp buffers:
    //   above[x] * 32 + 16
    //   above[x+1] - above[x]
    // final pixels will be calculated as:
    //   (above[x] * 32 + 16 + (above[x+1] - above[x]) * shift) >> 5
    let mut a0_x: __m128i;
    let mut a1_x: __m128i;
    let mut a32: __m128i;
    let mut diff: __m128i;
    let c3f: __m128i = _mm_set1_epi16(0x3f);
    let min_y_base: __m128i = _mm_set1_epi16(min_base_y as i16);
    let c1234: __m128i = _mm_setr_epi16(0, 1, 2, 3, 4, 0, 0, 0);
    let dy_reg: __m128i = _mm_set1_epi16(dy as i16);
    let a16: __m128i = _mm_set1_epi16(16);
    for r in 0..N {
        let mut b: __m128i;
        let mut res: __m128i;
        let mut shift: __m128i;
        let mut r6: __m128i;
        let mut ydx: __m128i;
        let mut resx: __m128i;
        let mut resy: __m128i;
        let mut resxy: __m128i;
        let mut a0_above: __m128i;
        let mut a1_above: __m128i;
        let mut y: i32 = r + 1;
        let mut base_x: i32 = (-y * dx) >> frac_bits_x;
        let mut base_shift: i32 = 0;
        if base_x < min_base_x - 1 {
            base_shift = (min_base_x - base_x - 1) >> upsample_above;
        }
        let mut base_min_diff: i32 = (min_base_x - base_x + upsample_above) >> upsample_above;
        if base_min_diff > 4 {
            base_min_diff = 4;
        } else {
            if base_min_diff < 0 {
                base_min_diff = 0;
            }
        }
        if base_shift > 3 {
            a0_x = _mm_setzero_si128();
            a1_x = _mm_setzero_si128();
            shift = _mm_setzero_si128();
        } else {
            a0_above = _op0((base_x as isize) + (base_shift as isize));
            ydx = _mm_set1_epi16((y * dx) as i16);
            r6 = _mm_slli_epi16::<{ 6 }>(c1234);
            if upsample_above != 0 {
                a0_above = _mm_shuffle_epi8(a0_above, {
                    let _a = &EvenOddMaskx.0[base_shift as usize];
                    _mm_setr_epi8(
                        _a[0] as i8,
                        _a[1] as i8,
                        _a[2] as i8,
                        _a[3] as i8,
                        _a[4] as i8,
                        _a[5] as i8,
                        _a[6] as i8,
                        _a[7] as i8,
                        _a[8] as i8,
                        _a[9] as i8,
                        _a[10] as i8,
                        _a[11] as i8,
                        _a[12] as i8,
                        _a[13] as i8,
                        _a[14] as i8,
                        _a[15] as i8,
                    )
                });
                a1_above = _mm_srli_si128::<8>(a0_above);
                shift = _mm_srli_epi16::<{ 1 }>(_mm_and_si128(
                    _mm_sll_epi16(_mm_sub_epi16(r6, ydx), _mm_cvtsi32_si128(upsample_above)),
                    c3f,
                ));
            } else {
                a0_above = _mm_shuffle_epi8(a0_above, {
                    let _a = &LoadMaskx.0[base_shift as usize];
                    _mm_setr_epi8(
                        _a[0] as i8,
                        _a[1] as i8,
                        _a[2] as i8,
                        _a[3] as i8,
                        _a[4] as i8,
                        _a[5] as i8,
                        _a[6] as i8,
                        _a[7] as i8,
                        _a[8] as i8,
                        _a[9] as i8,
                        _a[10] as i8,
                        _a[11] as i8,
                        _a[12] as i8,
                        _a[13] as i8,
                        _a[14] as i8,
                        _a[15] as i8,
                    )
                });
                a1_above = _mm_srli_si128::<1>(a0_above);
                shift = _mm_srli_epi16::<{ 1 }>(_mm_and_si128(_mm_sub_epi16(r6, ydx), c3f));
            }
            a0_x = _mm_cvtepu8_epi16(a0_above);
            a1_x = _mm_cvtepu8_epi16(a1_above);
        }
        // y calc
        let mut a0_y: __m128i;
        let mut a1_y: __m128i;
        let mut shifty: __m128i;
        if base_x < min_base_x {
            let mut y_c: __m128i;
            let mut base_y_c_reg: __m128i;
            let mut mask: __m128i;
            let mut c1234_: __m128i;
            c1234_ = _mm_srli_si128::<2>(c1234);
            r6 = _mm_set1_epi16((r << 6) as i16);
            y_c = _mm_sub_epi16(r6, _mm_mullo_epi16(c1234_, dy_reg));
            base_y_c_reg = _mm_sra_epi16(y_c, _mm_cvtsi32_si128(frac_bits_y));
            mask = _mm_cmpgt_epi16(min_y_base, base_y_c_reg);
            base_y_c_reg = _mm_andnot_si128(mask, base_y_c_reg);
            _op1(0_isize, base_y_c_reg);
            a0_y = _mm_setr_epi16(
                _op3(_op2(0_isize) as isize) as i16,
                _op3(_op2(1_isize) as isize) as i16,
                _op3(_op2(2_isize) as isize) as i16,
                _op3(_op2(3_isize) as isize) as i16,
                0,
                0,
                0,
                0,
            );
            base_y_c_reg = _mm_add_epi16(base_y_c_reg, _mm_srli_epi16::<{ 4 }>(a16));
            _op1(0_isize, base_y_c_reg);
            a1_y = _mm_setr_epi16(
                _op3(_op2(0_isize) as isize) as i16,
                _op3(_op2(1_isize) as isize) as i16,
                _op3(_op2(2_isize) as isize) as i16,
                _op3(_op2(3_isize) as isize) as i16,
                0,
                0,
                0,
                0,
            );
            if upsample_left != 0 {
                shifty = _mm_srli_epi16::<{ 1 }>(_mm_and_si128(
                    _mm_sll_epi16(y_c, _mm_cvtsi32_si128(upsample_left)),
                    c3f,
                ));
            } else {
                shifty = _mm_srli_epi16::<{ 1 }>(_mm_and_si128(y_c, c3f));
            }
            a0_x = _mm_unpacklo_epi64(a0_x, a0_y);
            a1_x = _mm_unpacklo_epi64(a1_x, a1_y);
            shift = _mm_unpacklo_epi64(shift, shifty);
        }
        diff = _mm_sub_epi16(a1_x, a0_x); // a[x+1] - a[x]
        a32 = _mm_slli_epi16::<{ 5 }>(a0_x); // a[x] * 32
        a32 = _mm_add_epi16(a32, a16); // a[x] * 32 + 16
        b = _mm_mullo_epi16(diff, shift);
        res = _mm_add_epi16(a32, b);
        res = _mm_srli_epi16::<{ 5 }>(res);
        resx = _mm_packus_epi16(res, res);
        resy = _mm_srli_si128::<4>(resx);
        resxy = _mm_blendv_epi8(resx, resy, {
            let _a = &Mask.0[0][base_min_diff as usize];
            _mm_setr_epi8(
                _a[0] as i8,
                _a[1] as i8,
                _a[2] as i8,
                _a[3] as i8,
                _a[4] as i8,
                _a[5] as i8,
                _a[6] as i8,
                _a[7] as i8,
                _a[8] as i8,
                _a[9] as i8,
                _a[10] as i8,
                _a[11] as i8,
                _a[12] as i8,
                _a[13] as i8,
                _a[14] as i8,
                _a[15] as i8,
            )
        });
        _op4(dst, _mm_cvtsi128_si32(resxy));
        dst = dst + (stride);
    }
}

#[inline]
#[target_feature(enable = "sse4.1")]
unsafe fn dr_prediction_z2_Nx4_sse4_1(
    N: i32,
    mut dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
    upsample_above: i32,
    upsample_left: i32,
    dx: i32,
    dy: i32,
) {
    // SAFETY: Caller guarantees x86-64 `sse4.1` is available and pointer arguments (`dst`, `above`, `left`) are valid for the region and alignment accessed by `dr_prediction_z2_Nx4_sse4_1`.
    let mut base_y_c: Aligned32<[i16; 8]> = Aligned32([0; 8]);
    let _p_base_y_c = base_y_c.0.as_mut_ptr();
    dr_prediction_z2_Nx4_sse4_1_body(
        (_rd(_p_base_y_c.cast_const()), _wra_b(_p_base_y_c), dx),
        (upsample_above, upsample_left, _rdu(above), _rd(left)),
        (_wru(dst), stride, dy, N),
    );
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn dr_prediction_z2_Nx8_sse4_1_body<
    _F0: Fn(isize) -> i16,
    _F1: Fn(isize, __m128i),
    _F2: Fn(isize) -> __m128i,
    _F3: Fn(isize) -> u8,
    _F4: Fn(isize, i64),
>(
    (_op2, _op1, dx): (_F0, _F1, i32),
    (upsample_above, upsample_left, _op0, _op3): (i32, i32, _F2, _F3),
    (_op4, stride, dy, N): (_F4, isize, i32, i32),
) {
    let mut dst: isize = 0;
    let min_base_x: i32 = -(1 << upsample_above);
    let min_base_y: i32 = -(1 << upsample_left);
    let frac_bits_x: i32 = 6 - upsample_above;
    let frac_bits_y: i32 = 6 - upsample_left;
    // pre-filter above pixels
    // store in temp buffers:
    //   above[x] * 32 + 16
    //   above[x+1] - above[x]
    // final pixels will be calculated as:
    //   (above[x] * 32 + 16 + (above[x+1] - above[x]) * shift) >> 5
    let mut diff: __m128i;
    let mut a32: __m128i;
    let mut a0_x: __m128i;
    let mut a1_x: __m128i;
    let mut a0_y: __m128i;
    let mut a1_y: __m128i;
    let mut a0_above: __m128i;
    let mut a1_above: __m128i;
    let a16: __m128i = _mm_set1_epi16(16);
    let c3f: __m128i = _mm_set1_epi16(0x3f);
    let min_y_base: __m128i = _mm_set1_epi16(min_base_y as i16);
    let dy_reg: __m128i = _mm_set1_epi16(dy as i16);
    let c1234: __m128i = _mm_setr_epi16(1, 2, 3, 4, 5, 6, 7, 8);
    for r in 0..N {
        let mut b: __m128i;
        let mut res: __m128i;
        let mut res1: __m128i;
        let mut shift: __m128i;
        let mut resx: __m128i;
        let mut resy: __m128i;
        let mut resxy: __m128i;
        let mut r6: __m128i;
        let mut ydx: __m128i;
        let mut y: i32 = r + 1;
        let mut base_x: i32 = (-y * dx) >> frac_bits_x;
        let mut base_shift: i32 = 0;
        if base_x < min_base_x - 1 {
            base_shift = (min_base_x - base_x - 1) >> upsample_above;
        }
        let mut base_min_diff: i32 = (min_base_x - base_x + upsample_above) >> upsample_above;
        if base_min_diff > 8 {
            base_min_diff = 8;
        } else {
            if base_min_diff < 0 {
                base_min_diff = 0;
            }
        }
        if base_shift > 7 {
            resx = _mm_setzero_si128();
        } else {
            a0_above = _op0((base_x as isize) + (base_shift as isize));
            ydx = _mm_set1_epi16((y * dx) as i16);
            r6 = _mm_slli_epi16::<{ 6 }>(_mm_srli_si128::<2>(c1234));
            if upsample_above != 0 {
                a0_above = _mm_shuffle_epi8(a0_above, {
                    let _a = &EvenOddMaskx.0[base_shift as usize];
                    _mm_setr_epi8(
                        _a[0] as i8,
                        _a[1] as i8,
                        _a[2] as i8,
                        _a[3] as i8,
                        _a[4] as i8,
                        _a[5] as i8,
                        _a[6] as i8,
                        _a[7] as i8,
                        _a[8] as i8,
                        _a[9] as i8,
                        _a[10] as i8,
                        _a[11] as i8,
                        _a[12] as i8,
                        _a[13] as i8,
                        _a[14] as i8,
                        _a[15] as i8,
                    )
                });
                a1_above = _mm_srli_si128::<8>(a0_above);
                shift = _mm_srli_epi16::<{ 1 }>(_mm_and_si128(
                    _mm_sll_epi16(_mm_sub_epi16(r6, ydx), _mm_cvtsi32_si128(upsample_above)),
                    c3f,
                ));
            } else {
                a1_above = _mm_srli_si128::<1>(a0_above);
                a0_above = _mm_shuffle_epi8(a0_above, {
                    let _a = &LoadMaskx.0[base_shift as usize];
                    _mm_setr_epi8(
                        _a[0] as i8,
                        _a[1] as i8,
                        _a[2] as i8,
                        _a[3] as i8,
                        _a[4] as i8,
                        _a[5] as i8,
                        _a[6] as i8,
                        _a[7] as i8,
                        _a[8] as i8,
                        _a[9] as i8,
                        _a[10] as i8,
                        _a[11] as i8,
                        _a[12] as i8,
                        _a[13] as i8,
                        _a[14] as i8,
                        _a[15] as i8,
                    )
                });
                a1_above = _mm_shuffle_epi8(a1_above, {
                    let _a = &LoadMaskx.0[base_shift as usize];
                    _mm_setr_epi8(
                        _a[0] as i8,
                        _a[1] as i8,
                        _a[2] as i8,
                        _a[3] as i8,
                        _a[4] as i8,
                        _a[5] as i8,
                        _a[6] as i8,
                        _a[7] as i8,
                        _a[8] as i8,
                        _a[9] as i8,
                        _a[10] as i8,
                        _a[11] as i8,
                        _a[12] as i8,
                        _a[13] as i8,
                        _a[14] as i8,
                        _a[15] as i8,
                    )
                });
                shift = _mm_srli_epi16::<{ 1 }>(_mm_and_si128(_mm_sub_epi16(r6, ydx), c3f));
            }
            a0_x = _mm_cvtepu8_epi16(a0_above);
            a1_x = _mm_cvtepu8_epi16(a1_above);
            diff = _mm_sub_epi16(a1_x, a0_x); // a[x+1] - a[x]
            a32 = _mm_slli_epi16::<{ 5 }>(a0_x); // a[x] * 32
            a32 = _mm_add_epi16(a32, a16); // a[x] * 32 + 16
            b = _mm_mullo_epi16(diff, shift);
            res = _mm_add_epi16(a32, b);
            res = _mm_srli_epi16::<{ 5 }>(res);
            resx = _mm_packus_epi16(res, res);
        }
        // y calc
        if base_x < min_base_x {
            let mut y_c: __m128i;
            let mut base_y_c_reg: __m128i;
            let mut mask: __m128i;
            r6 = _mm_set1_epi16((r << 6) as i16);
            y_c = _mm_sub_epi16(r6, _mm_mullo_epi16(c1234, dy_reg));
            base_y_c_reg = _mm_sra_epi16(y_c, _mm_cvtsi32_si128(frac_bits_y));
            mask = _mm_cmpgt_epi16(min_y_base, base_y_c_reg);
            base_y_c_reg = _mm_andnot_si128(mask, base_y_c_reg);
            _op1(0_isize, base_y_c_reg);
            a0_y = _mm_setr_epi16(
                _op3(_op2(0_isize) as isize) as i16,
                _op3(_op2(1_isize) as isize) as i16,
                _op3(_op2(2_isize) as isize) as i16,
                _op3(_op2(3_isize) as isize) as i16,
                _op3(_op2(4_isize) as isize) as i16,
                _op3(_op2(5_isize) as isize) as i16,
                _op3(_op2(6_isize) as isize) as i16,
                _op3(_op2(7_isize) as isize) as i16,
            );
            base_y_c_reg = _mm_add_epi16(base_y_c_reg, _mm_srli_epi16::<{ 4 }>(a16));
            _op1(0_isize, base_y_c_reg);
            a1_y = _mm_setr_epi16(
                _op3(_op2(0_isize) as isize) as i16,
                _op3(_op2(1_isize) as isize) as i16,
                _op3(_op2(2_isize) as isize) as i16,
                _op3(_op2(3_isize) as isize) as i16,
                _op3(_op2(4_isize) as isize) as i16,
                _op3(_op2(5_isize) as isize) as i16,
                _op3(_op2(6_isize) as isize) as i16,
                _op3(_op2(7_isize) as isize) as i16,
            );
            if upsample_left != 0 {
                shift = _mm_srli_epi16::<{ 1 }>(_mm_and_si128(
                    _mm_sll_epi16(y_c, _mm_cvtsi32_si128(upsample_left)),
                    c3f,
                ));
            } else {
                shift = _mm_srli_epi16::<{ 1 }>(_mm_and_si128(y_c, c3f));
            }
            diff = _mm_sub_epi16(a1_y, a0_y); // a[x+1] - a[x]
            a32 = _mm_slli_epi16::<{ 5 }>(a0_y); // a[x] * 32
            a32 = _mm_add_epi16(a32, a16); // a[x] * 32 + 16
            b = _mm_mullo_epi16(diff, shift);
            res1 = _mm_add_epi16(a32, b);
            res1 = _mm_srli_epi16::<{ 5 }>(res1);
            resy = _mm_packus_epi16(res1, res1);
            resxy = _mm_blendv_epi8(resx, resy, {
                let _a = &Mask.0[0][base_min_diff as usize];
                _mm_setr_epi8(
                    _a[0] as i8,
                    _a[1] as i8,
                    _a[2] as i8,
                    _a[3] as i8,
                    _a[4] as i8,
                    _a[5] as i8,
                    _a[6] as i8,
                    _a[7] as i8,
                    _a[8] as i8,
                    _a[9] as i8,
                    _a[10] as i8,
                    _a[11] as i8,
                    _a[12] as i8,
                    _a[13] as i8,
                    _a[14] as i8,
                    _a[15] as i8,
                )
            });
            _op4(dst, _mm_cvtsi128_si64(resxy));
        } else {
            _op4(dst, _mm_cvtsi128_si64(resx));
        }
        dst = dst + (stride);
    }
}

#[inline]
#[target_feature(enable = "sse4.1")]
unsafe fn dr_prediction_z2_Nx8_sse4_1(
    N: i32,
    mut dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
    upsample_above: i32,
    upsample_left: i32,
    dx: i32,
    dy: i32,
) {
    // SAFETY: Caller guarantees x86-64 `sse4.1` is available and pointer arguments (`dst`, `above`, `left`) are valid for the region and alignment accessed by `dr_prediction_z2_Nx8_sse4_1`.
    let mut base_y_c: Aligned32<[i16; 16]> = Aligned32([0; 16]);
    let _p_base_y_c = base_y_c.0.as_mut_ptr();
    dr_prediction_z2_Nx8_sse4_1_body(
        (_rd(_p_base_y_c.cast_const()), _wra_b(_p_base_y_c), dx),
        (upsample_above, upsample_left, _rdu(above), _rd(left)),
        (_wru(dst), stride, dy, N),
    );
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn dr_prediction_z2_HxW_sse4_1_body<
    _F0: Fn(isize) -> i16,
    _F1: Fn(usize, isize) -> __m128i,
    _F2: Fn(isize, __m128i),
    _F3: Fn(isize) -> u8,
    _F4: Fn(isize, __m128i),
>(
    (_op3, _op0): (_F0, _F1),
    (_op2, upsample_above, upsample_left, dx): (_F2, i32, i32, i32),
    (_op4, _op5, stride, dy, H, W): (_F3, _F4, isize, i32, i32, i32),
) {
    let mut dst: isize = 0;
    // here upsample_above and upsample_left are 0 by design of
    // av1_use_intra_edge_upsample
    let min_base_x: i32 = -1;
    let min_base_y: i32 = -1;
    let _ = upsample_above;
    let _ = upsample_left;
    let frac_bits_x: i32 = 6;
    let frac_bits_y: i32 = 6;
    let mut a0_x: __m128i;
    let mut a1_x: __m128i;
    let mut a0_y: __m128i;
    let mut a1_y: __m128i;
    let mut a0_y_h: __m128i;
    let mut a1_y_h: __m128i;
    let mut a32: __m128i;
    let mut diff: __m128i;
    let mut shifty: __m128i;
    let mut shifty_h: __m128i;
    let mut a0_above: __m128i;
    let mut a1_above: __m128i;
    let a16: __m128i = _mm_set1_epi16(16);
    let c1: __m128i = _mm_srli_epi16::<{ 4 }>(a16);
    let min_y_base: __m128i = _mm_set1_epi16(min_base_y as i16);
    let c3f: __m128i = _mm_set1_epi16(0x3f);
    let dy256: __m128i = _mm_set1_epi16(dy as i16);
    let c0123: __m128i = _mm_setr_epi16(0, 1, 2, 3, 4, 5, 6, 7);
    let c0123_h: __m128i = _mm_setr_epi16(8, 9, 10, 11, 12, 13, 14, 15);
    let c1234: __m128i = _mm_add_epi16(c0123, c1);
    let c1234_h: __m128i = _mm_add_epi16(c0123_h, c1);
    for r in 0..H {
        let mut b: __m128i;
        let mut res: __m128i;
        let mut res1: __m128i;
        let mut shift: __m128i;
        let mut reg_j: __m128i;
        let mut r6: __m128i;
        let mut ydx: __m128i;
        let mut resx: __m128i;
        let mut resy: __m128i;
        let mut resxy: __m128i;
        let mut y: i32 = r + 1;
        ydx = _mm_set1_epi16((y * dx) as i16);
        let mut base_x: i32 = (-y * dx) >> frac_bits_x;
        for j in (0..W).step_by(16) {
            reg_j = _mm_set1_epi16(j as i16);
            let mut base_shift: i32 = 0;
            if base_x + j < min_base_x - 1 {
                base_shift = min_base_x - (base_x + j) - 1;
            }
            let mut base_min_diff: i32 = min_base_x - base_x - j;
            if base_min_diff > 16 {
                base_min_diff = 16;
            } else {
                if base_min_diff < 0 {
                    base_min_diff = 0;
                }
            }
            if base_shift < 16 {
                a0_above = _op0(0, (base_x as isize) + (base_shift as isize) + (j as isize));
                a1_above = _op0(
                    0,
                    (base_x as isize) + (base_shift as isize) + 1_isize + (j as isize),
                );
                a0_above = _mm_shuffle_epi8(a0_above, {
                    let _a = &LoadMaskx.0[base_shift as usize];
                    _mm_setr_epi8(
                        _a[0] as i8,
                        _a[1] as i8,
                        _a[2] as i8,
                        _a[3] as i8,
                        _a[4] as i8,
                        _a[5] as i8,
                        _a[6] as i8,
                        _a[7] as i8,
                        _a[8] as i8,
                        _a[9] as i8,
                        _a[10] as i8,
                        _a[11] as i8,
                        _a[12] as i8,
                        _a[13] as i8,
                        _a[14] as i8,
                        _a[15] as i8,
                    )
                });
                a1_above = _mm_shuffle_epi8(a1_above, {
                    let _a = &LoadMaskx.0[base_shift as usize];
                    _mm_setr_epi8(
                        _a[0] as i8,
                        _a[1] as i8,
                        _a[2] as i8,
                        _a[3] as i8,
                        _a[4] as i8,
                        _a[5] as i8,
                        _a[6] as i8,
                        _a[7] as i8,
                        _a[8] as i8,
                        _a[9] as i8,
                        _a[10] as i8,
                        _a[11] as i8,
                        _a[12] as i8,
                        _a[13] as i8,
                        _a[14] as i8,
                        _a[15] as i8,
                    )
                });
                a0_x = _mm_cvtepu8_epi16(a0_above);
                a1_x = _mm_cvtepu8_epi16(a1_above);
                r6 = _mm_slli_epi16::<{ 6 }>(_mm_add_epi16(c0123, reg_j));
                shift = _mm_srli_epi16::<{ 1 }>(_mm_and_si128(_mm_sub_epi16(r6, ydx), c3f));
                diff = _mm_sub_epi16(a1_x, a0_x); // a[x+1] - a[x]
                a32 = _mm_slli_epi16::<{ 5 }>(a0_x); // a[x] * 32
                a32 = _mm_add_epi16(a32, a16); // a[x] * 32 + 16
                b = _mm_mullo_epi16(diff, shift);
                res = _mm_add_epi16(a32, b);
                res = _mm_srli_epi16::<{ 5 }>(res); // 16 16-bit values
                a0_x = _mm_cvtepu8_epi16(_mm_srli_si128::<8>(a0_above));
                a1_x = _mm_cvtepu8_epi16(_mm_srli_si128::<8>(a1_above));
                r6 = _mm_slli_epi16::<{ 6 }>(_mm_add_epi16(c0123_h, reg_j));
                shift = _mm_srli_epi16::<{ 1 }>(_mm_and_si128(_mm_sub_epi16(r6, ydx), c3f));
                diff = _mm_sub_epi16(a1_x, a0_x); // a[x+1] - a[x]
                a32 = _mm_slli_epi16::<{ 5 }>(a0_x); // a[x] * 32
                a32 = _mm_add_epi16(a32, a16); // a[x] * 32 + 16
                b = _mm_mullo_epi16(diff, shift);
                res1 = _mm_add_epi16(a32, b);
                res1 = _mm_srli_epi16::<{ 5 }>(res1); // 16 16-bit values
                resx = _mm_packus_epi16(res, res1);
            } else {
                resx = _mm_setzero_si128();
            }
            // y calc
            if base_x < min_base_x {
                let mut c_reg: __m128i;
                let mut c_reg_h: __m128i;
                let mut y_reg: __m128i;
                let mut y_reg_h: __m128i;
                let mut base_y: __m128i;
                let mut base_y_h: __m128i;
                let mut mask: __m128i;
                let mut mask_h: __m128i;
                let mut mul16: __m128i;
                let mut mul16_h: __m128i;
                r6 = _mm_set1_epi16((r << 6) as i16);
                c_reg = _mm_add_epi16(reg_j, c1234);
                c_reg_h = _mm_add_epi16(reg_j, c1234_h);
                mul16 = _mm_min_epu16(
                    _mm_mullo_epi16(c_reg, dy256),
                    _mm_srli_epi16::<{ 1 }>(min_y_base),
                );
                mul16_h = _mm_min_epu16(
                    _mm_mullo_epi16(c_reg_h, dy256),
                    _mm_srli_epi16::<{ 1 }>(min_y_base),
                );
                y_reg = _mm_sub_epi16(r6, mul16);
                y_reg_h = _mm_sub_epi16(r6, mul16_h);
                base_y = _mm_sra_epi16(y_reg, _mm_cvtsi32_si128(frac_bits_y));
                base_y_h = _mm_sra_epi16(y_reg_h, _mm_cvtsi32_si128(frac_bits_y));
                mask = _mm_cmpgt_epi16(min_y_base, base_y);
                mask_h = _mm_cmpgt_epi16(min_y_base, base_y_h);
                base_y = _mm_blendv_epi8(base_y, min_y_base, mask);
                base_y_h = _mm_blendv_epi8(base_y_h, min_y_base, mask_h);
                let mut min_y: i16 = _mm_extract_epi16::<7>(base_y_h) as i16;
                let mut max_y: i16 = _mm_extract_epi16::<0>(base_y) as i16;
                let mut offset_diff: i16 = (max_y as i32 - min_y as i32) as i16;
                if (offset_diff as i32) < 16 {
                    let mut min_y_reg: __m128i = _mm_set1_epi16(min_y);
                    let mut base_y_offset: __m128i = _mm_sub_epi16(base_y, min_y_reg);
                    let mut base_y_offset_h: __m128i = _mm_sub_epi16(base_y_h, min_y_reg);
                    let mut y_offset: __m128i = _mm_packs_epi16(base_y_offset, base_y_offset_h);
                    let mut a0_mask: __m128i = _op0(1, min_y as isize);
                    let mut a1_mask: __m128i = _op0(1, (min_y as isize) + 1_isize);
                    let mut LoadMask: __m128i = {
                        let _a = &LoadMaskz2.0[(offset_diff as i32 / 4) as usize];
                        _mm_setr_epi32(_a[0], _a[1], _a[2], _a[3])
                    };
                    a0_mask = _mm_and_si128(a0_mask, LoadMask);
                    a1_mask = _mm_and_si128(a1_mask, LoadMask);
                    a0_mask = _mm_shuffle_epi8(a0_mask, y_offset);
                    a1_mask = _mm_shuffle_epi8(a1_mask, y_offset);
                    a0_y = _mm_cvtepu8_epi16(a0_mask);
                    a1_y = _mm_cvtepu8_epi16(a1_mask);
                    a0_y_h = _mm_cvtepu8_epi16(_mm_srli_si128::<8>(a0_mask));
                    a1_y_h = _mm_cvtepu8_epi16(_mm_srli_si128::<8>(a1_mask));
                } else {
                    base_y = _mm_andnot_si128(mask, base_y);
                    base_y_h = _mm_andnot_si128(mask_h, base_y_h);
                    _op2(0_isize, base_y);
                    _op2(8_isize * 2_isize, base_y_h);
                    a0_y = _mm_setr_epi16(
                        _op4(_op3(0_isize) as isize) as i16,
                        _op4(_op3(1_isize) as isize) as i16,
                        _op4(_op3(2_isize) as isize) as i16,
                        _op4(_op3(3_isize) as isize) as i16,
                        _op4(_op3(4_isize) as isize) as i16,
                        _op4(_op3(5_isize) as isize) as i16,
                        _op4(_op3(6_isize) as isize) as i16,
                        _op4(_op3(7_isize) as isize) as i16,
                    );
                    a0_y_h = _mm_setr_epi16(
                        _op4(_op3(8_isize) as isize) as i16,
                        _op4(_op3(9_isize) as isize) as i16,
                        _op4(_op3(10_isize) as isize) as i16,
                        _op4(_op3(11_isize) as isize) as i16,
                        _op4(_op3(12_isize) as isize) as i16,
                        _op4(_op3(13_isize) as isize) as i16,
                        _op4(_op3(14_isize) as isize) as i16,
                        _op4(_op3(15_isize) as isize) as i16,
                    );
                    base_y = _mm_add_epi16(base_y, c1);
                    base_y_h = _mm_add_epi16(base_y_h, c1);
                    _op2(0_isize, base_y);
                    _op2(8_isize * 2_isize, base_y_h);
                    a1_y = _mm_setr_epi16(
                        _op4(_op3(0_isize) as isize) as i16,
                        _op4(_op3(1_isize) as isize) as i16,
                        _op4(_op3(2_isize) as isize) as i16,
                        _op4(_op3(3_isize) as isize) as i16,
                        _op4(_op3(4_isize) as isize) as i16,
                        _op4(_op3(5_isize) as isize) as i16,
                        _op4(_op3(6_isize) as isize) as i16,
                        _op4(_op3(7_isize) as isize) as i16,
                    );
                    a1_y_h = _mm_setr_epi16(
                        _op4(_op3(8_isize) as isize) as i16,
                        _op4(_op3(9_isize) as isize) as i16,
                        _op4(_op3(10_isize) as isize) as i16,
                        _op4(_op3(11_isize) as isize) as i16,
                        _op4(_op3(12_isize) as isize) as i16,
                        _op4(_op3(13_isize) as isize) as i16,
                        _op4(_op3(14_isize) as isize) as i16,
                        _op4(_op3(15_isize) as isize) as i16,
                    );
                }
                shifty = _mm_srli_epi16::<{ 1 }>(_mm_and_si128(y_reg, c3f));
                shifty_h = _mm_srli_epi16::<{ 1 }>(_mm_and_si128(y_reg_h, c3f));
                diff = _mm_sub_epi16(a1_y, a0_y); // a[x+1] - a[x]
                a32 = _mm_slli_epi16::<{ 5 }>(a0_y); // a[x] * 32
                a32 = _mm_add_epi16(a32, a16); // a[x] * 32 + 16
                b = _mm_mullo_epi16(diff, shifty);
                res = _mm_add_epi16(a32, b);
                res = _mm_srli_epi16::<{ 5 }>(res); // 16 16-bit values
                diff = _mm_sub_epi16(a1_y_h, a0_y_h); // a[x+1] - a[x]
                a32 = _mm_slli_epi16::<{ 5 }>(a0_y_h); // a[x] * 32
                a32 = _mm_add_epi16(a32, a16); // a[x] * 32 + 16
                b = _mm_mullo_epi16(diff, shifty_h);
                res1 = _mm_add_epi16(a32, b);
                res1 = _mm_srli_epi16::<{ 5 }>(res1); // 16 16-bit values
                resy = _mm_packus_epi16(res, res1);
            } else {
                resy = _mm_setzero_si128();
            }
            resxy = _mm_blendv_epi8(resx, resy, {
                let _a = &Mask.0[0][base_min_diff as usize];
                _mm_setr_epi8(
                    _a[0] as i8,
                    _a[1] as i8,
                    _a[2] as i8,
                    _a[3] as i8,
                    _a[4] as i8,
                    _a[5] as i8,
                    _a[6] as i8,
                    _a[7] as i8,
                    _a[8] as i8,
                    _a[9] as i8,
                    _a[10] as i8,
                    _a[11] as i8,
                    _a[12] as i8,
                    _a[13] as i8,
                    _a[14] as i8,
                    _a[15] as i8,
                )
            });
            _op5(dst + (j as isize), resxy);
        } // for j
        dst = dst + (stride);
    }
}

#[inline]
#[target_feature(enable = "sse4.1")]
unsafe fn dr_prediction_z2_HxW_sse4_1(
    H: i32,
    W: i32,
    mut dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
    upsample_above: i32,
    upsample_left: i32,
    dx: i32,
    dy: i32,
) {
    // SAFETY: Caller guarantees x86-64 `sse4.1` is available and pointer arguments (`dst`, `above`, `left`) are valid for the region and alignment accessed by `dr_prediction_z2_HxW_sse4_1`.
    let mut base_y_c: Aligned32<[i16; 16]> = Aligned32([0; 16]);
    let _p_base_y_c = base_y_c.0.as_mut_ptr();
    dr_prediction_z2_HxW_sse4_1_body(
        (_rd(_p_base_y_c.cast_const()), _rdu_n([above, left])),
        (_wra_b(_p_base_y_c), upsample_above, upsample_left, dx),
        (_rd(left), _wru(dst), stride, dy, H, W),
    );
}

// Directional prediction, zone 2: 90 < angle < 180
#[inline]
#[target_feature(enable = "sse4.1")]
fn av1_dr_prediction_z2_sse4_1_body(
    (upsample_above, upsample_left, stride, bw, bh, dx, dy): (i32, i32, isize, i32, i32, i32, i32),
    _op0: impl Fn(i32, isize, i32, i32, i32, i32),
    _op1: impl Fn(i32, isize, i32, i32, i32, i32),
    _op2: impl Fn(i32, i32, isize, i32, i32, i32, i32),
) {
    debug_assert!(dx > 0);
    debug_assert!(dy > 0);
    match bw {
        4 => {
            _op0(bh, stride, upsample_above, upsample_left, dx, dy);
        }
        8 => {
            _op1(bh, stride, upsample_above, upsample_left, dx, dy);
        }
        _ => {
            _op2(bh, bw, stride, upsample_above, upsample_left, dx, dy);
        }
    }
    return;
}

#[target_feature(enable = "sse4.1")]
pub unsafe extern "C-unwind" fn av1_dr_prediction_z2_sse4_1(
    dst: *mut u8,
    stride: isize,
    bw: i32,
    bh: i32,
    above: *const u8,
    left: *const u8,
    upsample_above: i32,
    upsample_left: i32,
    dx: i32,
    dy: i32,
) {
    // SAFETY: Caller guarantees x86-64 `sse4.1` is available and pointer arguments (`dst`, `above`, `left`) are valid for the region and alignment accessed by `av1_dr_prediction_z2_sse4_1`.
    av1_dr_prediction_z2_sse4_1_body(
        (upsample_above, upsample_left, stride, bw, bh, dx, dy),
        |a0, a2, a5, a6, a7, a8| unsafe {
            dr_prediction_z2_Nx4_sse4_1(a0, dst, a2, above, left, a5, a6, a7, a8)
        },
        |a0, a2, a5, a6, a7, a8| unsafe {
            dr_prediction_z2_Nx8_sse4_1(a0, dst, a2, above, left, a5, a6, a7, a8)
        },
        |a0, a1, a3, a6, a7, a8, a9| unsafe {
            dr_prediction_z2_HxW_sse4_1(a0, a1, dst, a3, above, left, a6, a7, a8, a9)
        },
    );
}

// z3 functions
#[inline]
#[target_feature(enable = "sse4.1")]
fn dr_prediction_z3_4x4_sse4_1_body(
    (stride, upsample_left, dy): (isize, i32, i32),
    _op0: impl Fn(i32, i32, &mut [__m128i], isize, i32, i32),
    _op1: impl Fn(isize, i32),
) {
    let mut dstvec: [__m128i; 4] = [_mm_setzero_si128(); 4];
    let mut d: [__m128i; 4] = [_mm_setzero_si128(); 4];
    _op0(4, 4, &mut dstvec[..], 0_isize, upsample_left, dy);
    {
        let mut _rw_4 = d[0];
        let mut _rw_5 = _mm_setzero_si128();
        let mut _rw_6 = _mm_setzero_si128();
        let mut _rw_7 = _mm_setzero_si128();
        transpose4x8_8x4_low_sse2_core(
            dstvec[0], dstvec[1], dstvec[2], dstvec[3], &mut _rw_4, &mut _rw_5, &mut _rw_6,
            &mut _rw_7,
        );
        d[0] = _rw_4;
        d[1] = _rw_5;
        d[2] = _rw_6;
        d[3] = _rw_7;
    }
    _op1(stride * 0, _mm_cvtsi128_si32(d[0]));
    _op1(stride * 1, _mm_cvtsi128_si32(d[1]));
    _op1(stride * 2, _mm_cvtsi128_si32(d[2]));
    _op1(stride * 3, _mm_cvtsi128_si32(d[3]));
    return;
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn dr_prediction_z3_8x8_sse4_1_body(
    (stride, upsample_left, dy): (isize, i32, i32),
    _op0: impl Fn(i32, i32, &mut [__m128i], isize, i32, i32),
    _op1: impl Fn(isize, i64),
) {
    let mut dstvec: [__m128i; 8] = [_mm_setzero_si128(); 8];
    let mut d: [__m128i; 8] = [_mm_setzero_si128(); 8];
    _op0(8, 8, &mut dstvec[..], 0_isize, upsample_left, dy);
    {
        let mut _rw_8 = _mm_setzero_si128();
        let mut _rw_9 = _mm_setzero_si128();
        let mut _rw_10 = _mm_setzero_si128();
        let mut _rw_11 = _mm_setzero_si128();
        transpose8x8_sse2_core(
            dstvec[0],
            dstvec[1],
            dstvec[2],
            dstvec[3],
            dstvec[4],
            dstvec[5],
            dstvec[6],
            dstvec[7],
            &mut _rw_8,
            &mut _rw_9,
            &mut _rw_10,
            &mut _rw_11,
        );
        d[0] = _rw_8;
        d[1] = _rw_9;
        d[2] = _rw_10;
        d[3] = _rw_11;
    }
    _op1(0 * stride, _mm_cvtsi128_si64(d[0]));
    _op1(1 * stride, _mm_cvtsi128_si64(_mm_srli_si128::<8>(d[0])));
    _op1(2 * stride, _mm_cvtsi128_si64(d[1]));
    _op1(3 * stride, _mm_cvtsi128_si64(_mm_srli_si128::<8>(d[1])));
    _op1(4 * stride, _mm_cvtsi128_si64(d[2]));
    _op1(5 * stride, _mm_cvtsi128_si64(_mm_srli_si128::<8>(d[2])));
    _op1(6 * stride, _mm_cvtsi128_si64(d[3]));
    _op1(7 * stride, _mm_cvtsi128_si64(_mm_srli_si128::<8>(d[3])));
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn dr_prediction_z3_4x8_sse4_1_body(
    (stride, upsample_left, dy): (isize, i32, i32),
    _op0: impl Fn(i32, i32, &mut [__m128i], isize, i32, i32),
    _op1: impl Fn(isize, i32),
) {
    let mut dstvec: [__m128i; 4] = [_mm_setzero_si128(); 4];
    let mut d: [__m128i; 8] = [_mm_setzero_si128(); 8];
    _op0(8, 4, &mut dstvec[..], 0_isize, upsample_left, dy);
    {
        let mut _rw_4 = _mm_setzero_si128();
        let mut _rw_5 = _mm_setzero_si128();
        let mut _rw_6 = _mm_setzero_si128();
        let mut _rw_7 = _mm_setzero_si128();
        let mut _rw_8 = _mm_setzero_si128();
        let mut _rw_9 = _mm_setzero_si128();
        let mut _rw_10 = _mm_setzero_si128();
        let mut _rw_11 = _mm_setzero_si128();
        transpose4x8_8x4_sse2_core(
            dstvec[0],
            dstvec[1],
            dstvec[2],
            dstvec[3],
            &mut _rw_4,
            &mut _rw_5,
            &mut _rw_6,
            &mut _rw_7,
            &mut _rw_8,
            &mut _rw_9,
            &mut _rw_10,
            &mut _rw_11,
        );
        d[0] = _rw_4;
        d[1] = _rw_5;
        d[2] = _rw_6;
        d[3] = _rw_7;
        d[4] = _rw_8;
        d[5] = _rw_9;
        d[6] = _rw_10;
        d[7] = _rw_11;
    }
    for i in 0..8 {
        _op1(stride * i as isize, _mm_cvtsi128_si32(d[i as usize]));
    }
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn dr_prediction_z3_8x4_sse4_1_body(
    (stride, upsample_left, dy): (isize, i32, i32),
    _op0: impl Fn(i32, i32, &mut [__m128i], isize, i32, i32),
    _op1: impl Fn(isize, i64),
) {
    let mut dstvec: [__m128i; 8] = [_mm_setzero_si128(); 8];
    let mut d: [__m128i; 4] = [_mm_setzero_si128(); 4];
    _op0(4, 8, &mut dstvec[..], 0_isize, upsample_left, dy);
    {
        let mut _rw_8 = d[0];
        let mut _rw_9 = _mm_setzero_si128();
        let mut _rw_10 = d[2];
        let mut _rw_11 = _mm_setzero_si128();
        transpose8x8_low_sse2_core(
            dstvec[0],
            dstvec[1],
            dstvec[2],
            dstvec[3],
            dstvec[4],
            dstvec[5],
            dstvec[6],
            dstvec[7],
            &mut _rw_8,
            &mut _rw_9,
            &mut _rw_10,
            &mut _rw_11,
        );
        d[0] = _rw_8;
        d[1] = _rw_9;
        d[2] = _rw_10;
        d[3] = _rw_11;
    }
    _op1(0 * stride, _mm_cvtsi128_si64(d[0]));
    _op1(1 * stride, _mm_cvtsi128_si64(d[1]));
    _op1(2 * stride, _mm_cvtsi128_si64(d[2]));
    _op1(3 * stride, _mm_cvtsi128_si64(d[3]));
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn dr_prediction_z3_8x16_sse4_1_body(
    (stride, upsample_left, dy): (isize, i32, i32),
    _op0: impl Fn(i32, i32, &mut [__m128i], isize, i32, i32),
    _op1: impl Fn(isize, i64),
) {
    let mut dstvec: [__m128i; 8] = [_mm_setzero_si128(); 8];
    let mut d: [__m128i; 8] = [_mm_setzero_si128(); 8];
    _op0(16, 8, &mut dstvec[..], 0_isize, upsample_left, dy);
    {
        let mut _rw_8 = _mm_setzero_si128();
        let mut _rw_9 = _mm_setzero_si128();
        let mut _rw_10 = _mm_setzero_si128();
        let mut _rw_11 = _mm_setzero_si128();
        let mut _rw_12 = _mm_setzero_si128();
        let mut _rw_13 = _mm_setzero_si128();
        let mut _rw_14 = _mm_setzero_si128();
        let mut _rw_15 = _mm_setzero_si128();
        transpose8x16_16x8_sse2_core(
            dstvec[0],
            dstvec[1],
            dstvec[2],
            dstvec[3],
            dstvec[4],
            dstvec[5],
            dstvec[6],
            dstvec[7],
            &mut _rw_8,
            &mut _rw_9,
            &mut _rw_10,
            &mut _rw_11,
            &mut _rw_12,
            &mut _rw_13,
            &mut _rw_14,
            &mut _rw_15,
        );
        d[0] = _rw_8;
        d[1] = _rw_9;
        d[2] = _rw_10;
        d[3] = _rw_11;
        d[4] = _rw_12;
        d[5] = _rw_13;
        d[6] = _rw_14;
        d[7] = _rw_15;
    }
    for i in 0..8 {
        _op1(i as isize * stride, _mm_cvtsi128_si64(d[i as usize]));
        _op1(
            (i + 8) as isize * stride,
            _mm_cvtsi128_si64(_mm_srli_si128::<8>(d[i as usize])),
        );
    }
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn dr_prediction_z3_16x8_sse4_1_body(
    (stride, upsample_left, dy): (isize, i32, i32),
    _op0: impl Fn(i32, i32, &mut [__m128i], isize, i32, i32),
    _op1: impl Fn(isize, __m128i),
) {
    let mut dstvec: [__m128i; 16] = [_mm_setzero_si128(); 16];
    let mut d: [__m128i; 16] = [_mm_setzero_si128(); 16];
    _op0(8, 16, &mut dstvec[..], 0_isize, upsample_left, dy);
    {
        let mut _rw_16 = _mm_setzero_si128();
        let mut _rw_17 = _mm_setzero_si128();
        let mut _rw_18 = _mm_setzero_si128();
        let mut _rw_19 = _mm_setzero_si128();
        let mut _rw_20 = _mm_setzero_si128();
        let mut _rw_21 = _mm_setzero_si128();
        let mut _rw_22 = _mm_setzero_si128();
        let mut _rw_23 = _mm_setzero_si128();
        transpose16x8_8x16_sse2_core(
            dstvec[0],
            dstvec[1],
            dstvec[2],
            dstvec[3],
            dstvec[4],
            dstvec[5],
            dstvec[6],
            dstvec[7],
            dstvec[8],
            dstvec[9],
            dstvec[10],
            dstvec[11],
            dstvec[12],
            dstvec[13],
            dstvec[14],
            dstvec[15],
            &mut _rw_16,
            &mut _rw_17,
            &mut _rw_18,
            &mut _rw_19,
            &mut _rw_20,
            &mut _rw_21,
            &mut _rw_22,
            &mut _rw_23,
        );
        d[0] = _rw_16;
        d[1] = _rw_17;
        d[2] = _rw_18;
        d[3] = _rw_19;
        d[4] = _rw_20;
        d[5] = _rw_21;
        d[6] = _rw_22;
        d[7] = _rw_23;
    }
    for i in 0..8 {
        _op1(i as isize * stride, d[i as usize]);
    }
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn dr_prediction_z3_4x16_sse4_1_body(
    (stride, upsample_left, dy): (isize, i32, i32),
    _op0: impl Fn(i32, i32, &mut [__m128i], isize, i32, i32),
    _op1: impl Fn(&mut [__m128i], isize, &mut [__m128i], isize),
    _op2: impl Fn(isize, i32),
) {
    let mut dstvec: [__m128i; 4] = [_mm_setzero_si128(); 4];
    let mut d: [__m128i; 16] = [_mm_setzero_si128(); 16];
    _op0(16, 4, &mut dstvec[..], 0_isize, upsample_left, dy);
    _op1(&mut dstvec[..], 0_isize, &mut d[..], 0_isize);
    for i in 0..16 {
        _op2(stride * i as isize, _mm_cvtsi128_si32(d[i as usize]));
    }
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn dr_prediction_z3_16x4_sse4_1_body(
    (stride, upsample_left, dy): (isize, i32, i32),
    _op0: impl Fn(i32, i32, &mut [__m128i], isize, i32, i32),
    _op1: impl Fn(isize, __m128i),
) {
    let mut dstvec: [__m128i; 16] = [_mm_setzero_si128(); 16];
    let mut d: [__m128i; 8] = [_mm_setzero_si128(); 8];
    _op0(4, 16, &mut dstvec[..], 0_isize, upsample_left, dy);
    for i in 4..8 {
        d[i as usize] = _mm_setzero_si128();
    }
    {
        let mut _rw_16 = _mm_setzero_si128();
        let mut _rw_17 = _mm_setzero_si128();
        let mut _rw_18 = _mm_setzero_si128();
        let mut _rw_19 = _mm_setzero_si128();
        let mut _rw_20 = _mm_setzero_si128();
        let mut _rw_21 = _mm_setzero_si128();
        let mut _rw_22 = _mm_setzero_si128();
        let mut _rw_23 = _mm_setzero_si128();
        transpose16x8_8x16_sse2_core(
            dstvec[0],
            dstvec[1],
            dstvec[2],
            dstvec[3],
            dstvec[4],
            dstvec[5],
            dstvec[6],
            dstvec[7],
            dstvec[8],
            dstvec[9],
            dstvec[10],
            dstvec[11],
            dstvec[12],
            dstvec[13],
            dstvec[14],
            dstvec[15],
            &mut _rw_16,
            &mut _rw_17,
            &mut _rw_18,
            &mut _rw_19,
            &mut _rw_20,
            &mut _rw_21,
            &mut _rw_22,
            &mut _rw_23,
        );
        d[0] = _rw_16;
        d[1] = _rw_17;
        d[2] = _rw_18;
        d[3] = _rw_19;
        d[4] = _rw_20;
        d[5] = _rw_21;
        d[6] = _rw_22;
        d[7] = _rw_23;
    }
    for i in 0..4 {
        _op1(i as isize * stride, d[i as usize]);
    }
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn dr_prediction_z3_8x32_sse4_1_body(
    (stride, upsample_left, dy): (isize, i32, i32),
    _op0: impl Fn(i32, &mut [__m128i], isize, &mut [__m128i], isize, i32, i32),
    _op1: impl Fn(&mut [__m128i], isize, &mut [__m128i], isize),
    _op2: impl Fn(isize, i64),
) {
    let mut dstvec: [__m128i; 16] = [_mm_setzero_si128(); 16];
    let mut d: [__m128i; 16] = [_mm_setzero_si128(); 16];
    let mut dstvec_h: [__m128i; 16] = [_mm_setzero_si128(); 16];
    let mut d_h: [__m128i; 16] = [_mm_setzero_si128(); 16];
    _op0(
        8,
        &mut dstvec[..],
        0_isize,
        &mut dstvec_h[..],
        0_isize,
        upsample_left,
        dy,
    );
    for i in 8..16 {
        dstvec[i as usize] = _mm_setzero_si128();
        dstvec_h[i as usize] = _mm_setzero_si128();
    }
    _op1(&mut dstvec[..], 0_isize, &mut d[..], 0_isize);
    _op1(&mut dstvec_h[..], 0_isize, &mut d_h[..], 0_isize);
    for i in 0..16 {
        _op2(i as isize * stride, _mm_cvtsi128_si64(d[i as usize]));
    }
    for i in 0..16 {
        _op2(
            (i + 16) as isize * stride,
            _mm_cvtsi128_si64(d_h[i as usize]),
        );
    }
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn dr_prediction_z3_32x8_sse4_1_body(
    (stride, upsample_left, dy): (isize, i32, i32),
    _op0: impl Fn(i32, i32, &mut [__m128i], isize, i32, i32),
    _op1: impl Fn(isize, __m128i),
) {
    let mut dstvec: [__m128i; 32] = [_mm_setzero_si128(); 32];
    let mut d: [__m128i; 16] = [_mm_setzero_si128(); 16];
    _op0(8, 32, &mut dstvec[..], 0_isize, upsample_left, dy);
    {
        let mut _rw_16 = _mm_setzero_si128();
        let mut _rw_17 = _mm_setzero_si128();
        let mut _rw_18 = _mm_setzero_si128();
        let mut _rw_19 = _mm_setzero_si128();
        let mut _rw_20 = _mm_setzero_si128();
        let mut _rw_21 = _mm_setzero_si128();
        let mut _rw_22 = _mm_setzero_si128();
        let mut _rw_23 = _mm_setzero_si128();
        transpose16x8_8x16_sse2_core(
            dstvec[0],
            dstvec[1],
            dstvec[2],
            dstvec[3],
            dstvec[4],
            dstvec[5],
            dstvec[6],
            dstvec[7],
            dstvec[8],
            dstvec[9],
            dstvec[10],
            dstvec[11],
            dstvec[12],
            dstvec[13],
            dstvec[14],
            dstvec[15],
            &mut _rw_16,
            &mut _rw_17,
            &mut _rw_18,
            &mut _rw_19,
            &mut _rw_20,
            &mut _rw_21,
            &mut _rw_22,
            &mut _rw_23,
        );
        d[0] = _rw_16;
        d[1] = _rw_17;
        d[2] = _rw_18;
        d[3] = _rw_19;
        d[4] = _rw_20;
        d[5] = _rw_21;
        d[6] = _rw_22;
        d[7] = _rw_23;
    }
    {
        let mut _rw_16 = _mm_setzero_si128();
        let mut _rw_17 = _mm_setzero_si128();
        let mut _rw_18 = _mm_setzero_si128();
        let mut _rw_19 = _mm_setzero_si128();
        let mut _rw_20 = _mm_setzero_si128();
        let mut _rw_21 = _mm_setzero_si128();
        let mut _rw_22 = _mm_setzero_si128();
        let mut _rw_23 = _mm_setzero_si128();
        transpose16x8_8x16_sse2_core(
            dstvec[(0 + 16) as usize],
            dstvec[(1 + 16) as usize],
            dstvec[(2 + 16) as usize],
            dstvec[(3 + 16) as usize],
            dstvec[(4 + 16) as usize],
            dstvec[(5 + 16) as usize],
            dstvec[(6 + 16) as usize],
            dstvec[(7 + 16) as usize],
            dstvec[(8 + 16) as usize],
            dstvec[(9 + 16) as usize],
            dstvec[(10 + 16) as usize],
            dstvec[(11 + 16) as usize],
            dstvec[(12 + 16) as usize],
            dstvec[(13 + 16) as usize],
            dstvec[(14 + 16) as usize],
            dstvec[(15 + 16) as usize],
            &mut _rw_16,
            &mut _rw_17,
            &mut _rw_18,
            &mut _rw_19,
            &mut _rw_20,
            &mut _rw_21,
            &mut _rw_22,
            &mut _rw_23,
        );
        d[(0 + 8) as usize] = _rw_16;
        d[(1 + 8) as usize] = _rw_17;
        d[(2 + 8) as usize] = _rw_18;
        d[(3 + 8) as usize] = _rw_19;
        d[(4 + 8) as usize] = _rw_20;
        d[(5 + 8) as usize] = _rw_21;
        d[(6 + 8) as usize] = _rw_22;
        d[(7 + 8) as usize] = _rw_23;
    }
    for i in 0..8 {
        _op1(i as isize * stride, d[i as usize]);
        _op1((i as isize * stride) + 16_isize, d[(i + 8) as usize]);
    }
}

// !CONFIG_REALTIME_ONLY || CONFIG_AV1_DECODER
#[inline]
#[target_feature(enable = "sse4.1")]
fn dr_prediction_z3_16x16_sse4_1_body(
    (stride, upsample_left, dy): (isize, i32, i32),
    _op0: impl Fn(i32, i32, &mut [__m128i], isize, i32, i32),
    _op1: impl Fn(&mut [__m128i], isize, &mut [__m128i], isize),
    _op2: impl Fn(isize, __m128i),
) {
    let mut dstvec: [__m128i; 16] = [_mm_setzero_si128(); 16];
    let mut d: [__m128i; 16] = [_mm_setzero_si128(); 16];
    _op0(16, 16, &mut dstvec[..], 0_isize, upsample_left, dy);
    _op1(&mut dstvec[..], 0_isize, &mut d[..], 0_isize);
    for i in 0..16 {
        _op2(i as isize * stride, d[i as usize]);
    }
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn dr_prediction_z3_32x32_sse4_1_body(
    (stride, upsample_left, dy): (isize, i32, i32),
    _op0: impl Fn(i32, &mut [__m128i], isize, &mut [__m128i], isize, i32, i32),
    _op1: impl Fn(&mut [__m128i], isize, &mut [__m128i], isize),
    _op2: impl Fn(isize, __m128i),
) {
    let mut dstvec: [__m128i; 32] = [_mm_setzero_si128(); 32];
    let mut d: [__m128i; 32] = [_mm_setzero_si128(); 32];
    let mut dstvec_h: [__m128i; 32] = [_mm_setzero_si128(); 32];
    let mut d_h: [__m128i; 32] = [_mm_setzero_si128(); 32];
    _op0(
        32,
        &mut dstvec[..],
        0_isize,
        &mut dstvec_h[..],
        0_isize,
        upsample_left,
        dy,
    );
    _op1(&mut dstvec[..], 0_isize, &mut d[..], 0_isize);
    _op1(&mut dstvec_h[..], 0_isize, &mut d_h[..], 0_isize);
    _op1(&mut dstvec[..], 16 as isize, &mut d[..], 16 as isize);
    _op1(&mut dstvec_h[..], 16 as isize, &mut d_h[..], 16 as isize);
    for j in 0..16 {
        _op2(j as isize * stride, d[j as usize]);
        _op2((j as isize * stride) + 16_isize, d[(j + 16) as usize]);
    }
    for j in 0..16 {
        _op2((j + 16) as isize * stride, d_h[j as usize]);
        _op2(
            ((j + 16) as isize * stride) + 16_isize,
            d_h[(j + 16) as usize],
        );
    }
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn dr_prediction_z3_64x64_sse4_1_body(
    (stride, upsample_left, dy): (isize, i32, i32),
    _op0: impl Fn(i32, &mut [u8], isize, isize, i32, i32),
    _op1: impl Fn(&[u8], isize, isize, isize, i32, i32),
) {
    let mut dstT: [u8; (64 * 64) as usize] = [0; (64 * 64) as usize];
    _op0(64, &mut dstT[..], 0_isize, 64, upsample_left, dy);
    _op1(&dstT[..], 0_isize, 64, stride, 64, 64);
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn dr_prediction_z3_16x32_sse4_1_body(
    (stride, upsample_left, dy): (isize, i32, i32),
    _op0: impl Fn(i32, &mut [__m128i], isize, &mut [__m128i], isize, i32, i32),
    _op1: impl Fn(&mut [__m128i], isize, &mut [__m128i], isize),
    _op2: impl Fn(isize, __m128i),
) {
    let mut dstvec: [__m128i; 16] = [_mm_setzero_si128(); 16];
    let mut d: [__m128i; 16] = [_mm_setzero_si128(); 16];
    let mut dstvec_h: [__m128i; 16] = [_mm_setzero_si128(); 16];
    let mut d_h: [__m128i; 16] = [_mm_setzero_si128(); 16];
    _op0(
        16,
        &mut dstvec[..],
        0_isize,
        &mut dstvec_h[..],
        0_isize,
        upsample_left,
        dy,
    );
    _op1(&mut dstvec[..], 0_isize, &mut d[..], 0_isize);
    _op1(&mut dstvec_h[..], 0_isize, &mut d_h[..], 0_isize);
    // store
    for j in 0..16 {
        _op2(j as isize * stride, d[j as usize]);
        _op2((j + 16) as isize * stride, d_h[j as usize]);
    }
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn dr_prediction_z3_32x16_sse4_1_body(
    (stride, upsample_left, dy): (isize, i32, i32),
    _op0: impl Fn(i32, i32, &mut [__m128i], isize, i32, i32),
    _op1: impl Fn(&mut [__m128i], isize, &mut [__m128i], isize),
    _op2: impl Fn(isize, __m128i),
) {
    let mut dstvec: [__m128i; 32] = [_mm_setzero_si128(); 32];
    let mut d: [__m128i; 16] = [_mm_setzero_si128(); 16];
    _op0(16, 32, &mut dstvec[..], 0_isize, upsample_left, dy);
    for i in (0..32).step_by(16) {
        _op1(&mut dstvec[..], i as isize, &mut d[..], 0_isize);
        for j in 0..16 {
            _op2((j as isize * stride) + (i as isize), d[j as usize]);
        }
    }
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn dr_prediction_z3_32x64_sse4_1_body(
    (stride, upsample_left, dy): (isize, i32, i32),
    _op0: impl Fn(i32, &mut [u8], isize, isize, i32, i32),
    _op1: impl Fn(&[u8], isize, isize, isize, i32, i32),
) {
    let mut dstT: [u8; (64 * 32) as usize] = [0; (64 * 32) as usize];
    _op0(32, &mut dstT[..], 0_isize, 64, upsample_left, dy);
    _op1(&dstT[..], 0_isize, 64, stride, 32, 64);
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn dr_prediction_z3_64x32_sse4_1_body(
    (stride, upsample_left, dy): (isize, i32, i32),
    _op0: impl Fn(i32, &mut [u8], isize, isize, i32, i32),
    _op1: impl Fn(&[u8], isize, isize, isize, i32, i32),
) {
    let mut dstT: [u8; (32 * 64) as usize] = [0; (32 * 64) as usize];
    _op0(64, &mut dstT[..], 0_isize, 32, upsample_left, dy);
    _op1(&dstT[..], 0_isize, 32, stride, 64, 32);
    return;
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn dr_prediction_z3_16x64_sse4_1_body(
    (stride, upsample_left, dy): (isize, i32, i32),
    _op0: impl Fn(i32, &mut [u8], isize, isize, i32, i32),
    _op1: impl Fn(&[u8], isize, isize, isize, i32, i32),
) {
    let mut dstT: [u8; (64 * 16) as usize] = [0; (64 * 16) as usize];
    _op0(16, &mut dstT[..], 0_isize, 64, upsample_left, dy);
    _op1(&dstT[..], 0_isize, 64, stride, 16, 64);
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn dr_prediction_z3_64x16_sse4_1_body(
    (stride, upsample_left, dy): (isize, i32, i32),
    _op0: impl Fn(i32, i32, &mut [__m128i], isize, i32, i32),
    _op1: impl Fn(&mut [__m128i], isize, &mut [__m128i], isize),
    _op2: impl Fn(isize, __m128i),
) {
    let mut dstvec: [__m128i; 64] = [_mm_setzero_si128(); 64];
    let mut d: [__m128i; 16] = [_mm_setzero_si128(); 16];
    _op0(16, 64, &mut dstvec[..], 0_isize, upsample_left, dy);
    for i in (0..64).step_by(16) {
        _op1(&mut dstvec[..], i as isize, &mut d[..], 0_isize);
        for j in 0..16 {
            _op2((j as isize * stride) + (i as isize), d[j as usize]);
        }
    }
}

// !CONFIG_REALTIME_ONLY || CONFIG_AV1_DECODER
#[inline]
#[target_feature(enable = "sse4.1")]
fn av1_dr_prediction_z3_sse4_1_body<
    _F0: Fn(isize, i32),
    _F1: Fn(isize, i64),
    _F2: Fn(isize, __m128i),
>(
    (upsample_left, _op1, _op2, _op4, stride): (i32, _F0, _F1, _F2, isize),
    (bw, bh, dx, dy): (i32, i32, i32, i32),
    _op0: impl Fn(i32, i32, &mut [__m128i], isize, isize, i32, i32),
    _op3: impl Fn(&mut [__m128i], isize, &mut [__m128i], isize),
    _op5: impl Fn(i32, &mut [__m128i], isize, &mut [__m128i], isize, isize, i32, i32),
    _op6: impl Fn(i32, &mut [u8], isize, isize, isize, i32, i32),
    _op7: impl Fn(&[u8], isize, isize, isize, isize, i32, i32),
    _op8: impl Fn(&mut [__m128i], isize, &mut [__m128i], isize),
    _op9: impl Fn(i32, &mut [u8], isize, isize, isize, i32, i32),
) {
    let _ = 0_isize;
    let _ = dx;
    debug_assert!(dx == 1);
    debug_assert!(dy > 0);
    if bw == bh {
        match bw {
            4 => {
                dr_prediction_z3_4x4_sse4_1_body(
                    (stride, upsample_left, dy),
                    |a0, a1, a2, o2, a4, a5| _op0(a0, a1, a2, o2, 0_isize, a4, a5),
                    &_op1,
                );
            }
            8 => {
                dr_prediction_z3_8x8_sse4_1_body(
                    (stride, upsample_left, dy),
                    |a0, a1, a2, o2, a4, a5| _op0(a0, a1, a2, o2, 0_isize, a4, a5),
                    &_op2,
                );
            }
            16 => {
                dr_prediction_z3_16x16_sse4_1_body(
                    (stride, upsample_left, dy),
                    |a0, a1, a2, o2, a4, a5| _op0(a0, a1, a2, o2, 0_isize, a4, a5),
                    &_op3,
                    &_op4,
                );
            }
            32 => {
                dr_prediction_z3_32x32_sse4_1_body(
                    (stride, upsample_left, dy),
                    |a0, a1, o1, a2, o2, a4, a5| _op5(a0, a1, o1, a2, o2, 0_isize, a4, a5),
                    &_op3,
                    &_op4,
                );
            }
            64 => {
                dr_prediction_z3_64x64_sse4_1_body(
                    (stride, upsample_left, dy),
                    |a0, a1, o1, a2, a4, a5| _op6(a0, a1, o1, a2, 0_isize, a4, a5),
                    |a0, o0, a1, a3, a4, a5| _op7(a0, o0, a1, 0_isize, a3, a4, a5),
                );
            }
            _ => {
                debug_assert!(0 != 0, "Invalid block size");
            }
        }
    } else {
        if bw < bh {
            if bw + bw == bh {
                match bw {
                    4 => {
                        dr_prediction_z3_4x8_sse4_1_body(
                            (stride, upsample_left, dy),
                            |a0, a1, a2, o2, a4, a5| _op0(a0, a1, a2, o2, 0_isize, a4, a5),
                            &_op1,
                        );
                    }
                    8 => {
                        dr_prediction_z3_8x16_sse4_1_body(
                            (stride, upsample_left, dy),
                            |a0, a1, a2, o2, a4, a5| _op0(a0, a1, a2, o2, 0_isize, a4, a5),
                            &_op2,
                        );
                    }
                    16 => {
                        dr_prediction_z3_16x32_sse4_1_body(
                            (stride, upsample_left, dy),
                            |a0, a1, o1, a2, o2, a4, a5| _op5(a0, a1, o1, a2, o2, 0_isize, a4, a5),
                            &_op3,
                            &_op4,
                        );
                    }
                    32 => {
                        dr_prediction_z3_32x64_sse4_1_body(
                            (stride, upsample_left, dy),
                            |a0, a1, o1, a2, a4, a5| _op6(a0, a1, o1, a2, 0_isize, a4, a5),
                            |a0, o0, a1, a3, a4, a5| _op7(a0, o0, a1, 0_isize, a3, a4, a5),
                        );
                    }
                    _ => {
                        debug_assert!(0 != 0, "Invalid block size");
                    }
                }
            } else {
                match bw {
                    4 => {
                        dr_prediction_z3_4x16_sse4_1_body(
                            (stride, upsample_left, dy),
                            |a0, a1, a2, o2, a4, a5| _op0(a0, a1, a2, o2, 0_isize, a4, a5),
                            &_op8,
                            &_op1,
                        );
                    }
                    8 => {
                        dr_prediction_z3_8x32_sse4_1_body(
                            (stride, upsample_left, dy),
                            |a0, a1, o1, a2, o2, a4, a5| _op5(a0, a1, o1, a2, o2, 0_isize, a4, a5),
                            &_op3,
                            &_op2,
                        );
                    }
                    16 => {
                        dr_prediction_z3_16x64_sse4_1_body(
                            (stride, upsample_left, dy),
                            |a0, a1, o1, a2, a4, a5| _op6(a0, a1, o1, a2, 0_isize, a4, a5),
                            |a0, o0, a1, a3, a4, a5| _op7(a0, o0, a1, 0_isize, a3, a4, a5),
                        );
                    }
                    _ => {
                        debug_assert!(0 != 0, "Invalid block size");
                    }
                }
            }
        } else {
            // !CONFIG_REALTIME_ONLY || CONFIG_AV1_DECODER
            if bh + bh == bw {
                match bh {
                    4 => {
                        dr_prediction_z3_8x4_sse4_1_body(
                            (stride, upsample_left, dy),
                            |a0, a1, a2, o2, a4, a5| _op0(a0, a1, a2, o2, 0_isize, a4, a5),
                            &_op2,
                        );
                    }
                    8 => {
                        dr_prediction_z3_16x8_sse4_1_body(
                            (stride, upsample_left, dy),
                            |a0, a1, a2, o2, a4, a5| _op0(a0, a1, a2, o2, 0_isize, a4, a5),
                            &_op4,
                        );
                    }
                    16 => {
                        dr_prediction_z3_32x16_sse4_1_body(
                            (stride, upsample_left, dy),
                            |a0, a1, a2, o2, a4, a5| _op0(a0, a1, a2, o2, 0_isize, a4, a5),
                            &_op3,
                            &_op4,
                        );
                    }
                    32 => {
                        dr_prediction_z3_64x32_sse4_1_body(
                            (stride, upsample_left, dy),
                            |a0, a1, o1, a2, a4, a5| _op9(a0, a1, o1, a2, 0_isize, a4, a5),
                            |a0, o0, a1, a3, a4, a5| _op7(a0, o0, a1, 0_isize, a3, a4, a5),
                        );
                    }
                    _ => {
                        debug_assert!(0 != 0, "Invalid block size");
                    }
                }
            } else {
                match bh {
                    4 => {
                        dr_prediction_z3_16x4_sse4_1_body(
                            (stride, upsample_left, dy),
                            |a0, a1, a2, o2, a4, a5| _op0(a0, a1, a2, o2, 0_isize, a4, a5),
                            &_op4,
                        );
                    }
                    8 => {
                        dr_prediction_z3_32x8_sse4_1_body(
                            (stride, upsample_left, dy),
                            |a0, a1, a2, o2, a4, a5| _op0(a0, a1, a2, o2, 0_isize, a4, a5),
                            &_op4,
                        );
                    }
                    16 => {
                        dr_prediction_z3_64x16_sse4_1_body(
                            (stride, upsample_left, dy),
                            |a0, a1, a2, o2, a4, a5| _op0(a0, a1, a2, o2, 0_isize, a4, a5),
                            &_op3,
                            &_op4,
                        );
                    }
                    _ => {
                        debug_assert!(0 != 0, "Invalid block size");
                    }
                }
            }
        }
    }
}

#[target_feature(enable = "sse4.1")]
pub unsafe extern "C-unwind" fn av1_dr_prediction_z3_sse4_1(
    dst: *mut u8,
    stride: isize,
    bw: i32,
    bh: i32,
    above: *const u8,
    left: *const u8,
    upsample_left: i32,
    dx: i32,
    dy: i32,
) {
    // SAFETY: Caller guarantees x86-64 `sse4.1` is available and pointer arguments (`dst`, `above`, `left`) are valid for the region and alignment accessed by `av1_dr_prediction_z3_sse4_1`.
    av1_dr_prediction_z3_sse4_1_body(
        (upsample_left, _wru(dst), _wru(dst), _wru(dst), stride),
        (bw, bh, dx, dy),
        |a0, a1, a2, o2, o3, a4, a5| unsafe {
            dr_prediction_z1_HxW_internal_sse4_1(
                a0,
                a1,
                a2.as_mut_ptr().offset(o2),
                left.offset(o3),
                a4,
                a5,
            )
        },
        |a0, o0, a1, o1| unsafe {
            transpose16x16_sse2(a0.as_mut_ptr().offset(o0), a1.as_mut_ptr().offset(o1))
        },
        |a0, a1, o1, a2, o2, o3, a4, a5| unsafe {
            dr_prediction_z1_32xN_internal_sse4_1(
                a0,
                a1.as_mut_ptr().offset(o1),
                a2.as_mut_ptr().offset(o2),
                left.offset(o3),
                a4,
                a5,
            )
        },
        |a0, a1, o1, a2, o3, a4, a5| unsafe {
            dr_prediction_z1_64xN_sse4_1(
                a0,
                a1.as_mut_ptr().offset(o1),
                a2,
                left.offset(o3),
                a4,
                a5,
            )
        },
        |a0, o0, a1, o2, a3, a4, a5| unsafe {
            transpose(a0.as_ptr().offset(o0), a1, dst.offset(o2), a3, a4, a5)
        },
        |a0, o0, a1, o1| unsafe {
            transpose4x16_sse2(a0.as_mut_ptr().offset(o0), a1.as_mut_ptr().offset(o1))
        },
        |a0, a1, o1, a2, o3, a4, a5| unsafe {
            dr_prediction_z1_32xN_sse4_1(
                a0,
                a1.as_mut_ptr().offset(o1),
                a2,
                left.offset(o3),
                a4,
                a5,
            )
        },
    );
}

// !CONFIG_REALTIME_ONLY || CONFIG_AV1_DECODER
