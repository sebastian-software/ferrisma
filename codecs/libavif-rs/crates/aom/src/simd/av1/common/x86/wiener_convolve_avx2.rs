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

// Translated from upstream/aom/av1/common/x86/wiener_convolve_avx2.c (ADR 0056, ADR 0058).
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

use crate::av1::common::convolve::{
    av1_highbd_wiener_convolve_add_src_c, av1_wiener_convolve_add_src_c,
};
use crate::simd::aom_dsp__x86__convolve_avx2::*;
use crate::simd::aom_dsp__x86__intrapred_avx2::ptr_ops::*;
use crate::simd::aom_dsp__x86__synonyms::*;
use crate::simd::aom_dsp__x86__synonyms_avx2::*;
use crate::types::WienerConvolveParams;
use core::arch::x86_64::*;

// 128-bit xmmwords are written as [ ... ] with the MSB on the left.
// 256-bit ymmwords are written as two xmmwords, [ ... ][ ... ] with the MSB
// on the left.
// A row of, say, 8-bit pixels with values p0, p1, p2, ..., p30, p31 will be
// loaded and stored as [ p31 ... p17 p16 ][ p15 ... p1 p0 ].
// Exploiting the range of wiener filter coefficients,
// horizontal filtering can be done in 16 bit intermediate precision.
// The details are as follows :
// Consider the horizontal wiener filter coefficients of the following form :
//      [C0, C1, C2, 2^(FILTER_BITS) -2 * (C0 + C1 + C2), C2, C1, C0]
// Subtracting  2^(FILTER_BITS) from the centre tap we get the following  :
//      [C0, C1, C2,     -2 * (C0 + C1 + C2),             C2, C1, C0]
// The sum of the product "C0 * p0 + C1 * p1 + C2 * p2 -2 * (C0 + C1 + C2) * p3
// + C2 * p4 + C1 * p5 + C0 * p6" would be in the range of signed 16 bit
// precision. Finally, after rounding the above result by round_0, we multiply
// the centre pixel by 2^(FILTER_BITS - round_0) and add it to get the
// horizontal filter output.
#[inline]
#[target_feature(enable = "avx2")]
fn av1_wiener_convolve_add_src_avx2_body<
    _F0: Fn(usize, isize) -> __m128i,
    _F1: Fn(isize) -> __m256i,
    _F2: Fn(isize, u8, usize),
    _F3: Fn(isize, __m256i),
    _F4: Fn(isize) -> __m128i,
    _F5: Fn(isize) -> __m128i,
    _F6: Fn(isize, i64),
>(
    (_op2, w, h): (_F0, i32, i32),
    (_op7, _op0): (_F1, _F2),
    (_op6, _op3, src_stride): (_F3, _F4, isize),
    (dst_stride, x_step_q4, y_step_q4, _op5, _op9): (isize, i32, i32, _F5, _F6),
    _op1: impl Fn(isize) -> i32,
    _op4: impl Fn(isize) -> i32,
    _op8: impl Fn(&[__m256i], isize, &[__m256i], isize) -> __m256i,
) {
    let bd: i32 = 8;
    debug_assert!(x_step_q4 == 16 && y_step_q4 == 16);
    debug_assert!(!(w & 7 != 0));
    let _ = x_step_q4;
    let _ = y_step_q4;
    let mut im_h: i32 = h + 8 - 2;
    let mut im_stride: i32 = 8;
    _op0((im_h * im_stride) as isize, 0, (1 << 7) as usize);
    let mut i: i32 = 0;
    let mut j: i32 = 0;
    let center_tap: i32 = (8 - 1) / 2;
    let mut src_ptr: isize = -(center_tap as isize * src_stride) - (center_tap as isize);
    let mut filt: [__m256i; 4] = [_mm256_setzero_si256(); 4];
    let mut coeffs_h: [__m256i; 4] = [_mm256_setzero_si256(); 4];
    let mut coeffs_v: [__m256i; 4] = [_mm256_setzero_si256(); 4];
    let mut filt_center: __m256i;
    debug_assert!(_op1(0_isize) > 0);
    filt[0] = _mm256_setr_epi8(
        filt1_global_avx2.0[0] as i8,
        filt1_global_avx2.0[1] as i8,
        filt1_global_avx2.0[2] as i8,
        filt1_global_avx2.0[3] as i8,
        filt1_global_avx2.0[4] as i8,
        filt1_global_avx2.0[5] as i8,
        filt1_global_avx2.0[6] as i8,
        filt1_global_avx2.0[7] as i8,
        filt1_global_avx2.0[8] as i8,
        filt1_global_avx2.0[9] as i8,
        filt1_global_avx2.0[10] as i8,
        filt1_global_avx2.0[11] as i8,
        filt1_global_avx2.0[12] as i8,
        filt1_global_avx2.0[13] as i8,
        filt1_global_avx2.0[14] as i8,
        filt1_global_avx2.0[15] as i8,
        filt1_global_avx2.0[16] as i8,
        filt1_global_avx2.0[17] as i8,
        filt1_global_avx2.0[18] as i8,
        filt1_global_avx2.0[19] as i8,
        filt1_global_avx2.0[20] as i8,
        filt1_global_avx2.0[21] as i8,
        filt1_global_avx2.0[22] as i8,
        filt1_global_avx2.0[23] as i8,
        filt1_global_avx2.0[24] as i8,
        filt1_global_avx2.0[25] as i8,
        filt1_global_avx2.0[26] as i8,
        filt1_global_avx2.0[27] as i8,
        filt1_global_avx2.0[28] as i8,
        filt1_global_avx2.0[29] as i8,
        filt1_global_avx2.0[30] as i8,
        filt1_global_avx2.0[31] as i8,
    );
    filt[1] = _mm256_setr_epi8(
        filt2_global_avx2.0[0] as i8,
        filt2_global_avx2.0[1] as i8,
        filt2_global_avx2.0[2] as i8,
        filt2_global_avx2.0[3] as i8,
        filt2_global_avx2.0[4] as i8,
        filt2_global_avx2.0[5] as i8,
        filt2_global_avx2.0[6] as i8,
        filt2_global_avx2.0[7] as i8,
        filt2_global_avx2.0[8] as i8,
        filt2_global_avx2.0[9] as i8,
        filt2_global_avx2.0[10] as i8,
        filt2_global_avx2.0[11] as i8,
        filt2_global_avx2.0[12] as i8,
        filt2_global_avx2.0[13] as i8,
        filt2_global_avx2.0[14] as i8,
        filt2_global_avx2.0[15] as i8,
        filt2_global_avx2.0[16] as i8,
        filt2_global_avx2.0[17] as i8,
        filt2_global_avx2.0[18] as i8,
        filt2_global_avx2.0[19] as i8,
        filt2_global_avx2.0[20] as i8,
        filt2_global_avx2.0[21] as i8,
        filt2_global_avx2.0[22] as i8,
        filt2_global_avx2.0[23] as i8,
        filt2_global_avx2.0[24] as i8,
        filt2_global_avx2.0[25] as i8,
        filt2_global_avx2.0[26] as i8,
        filt2_global_avx2.0[27] as i8,
        filt2_global_avx2.0[28] as i8,
        filt2_global_avx2.0[29] as i8,
        filt2_global_avx2.0[30] as i8,
        filt2_global_avx2.0[31] as i8,
    );
    filt[2] = _mm256_setr_epi8(
        filt3_global_avx2.0[0] as i8,
        filt3_global_avx2.0[1] as i8,
        filt3_global_avx2.0[2] as i8,
        filt3_global_avx2.0[3] as i8,
        filt3_global_avx2.0[4] as i8,
        filt3_global_avx2.0[5] as i8,
        filt3_global_avx2.0[6] as i8,
        filt3_global_avx2.0[7] as i8,
        filt3_global_avx2.0[8] as i8,
        filt3_global_avx2.0[9] as i8,
        filt3_global_avx2.0[10] as i8,
        filt3_global_avx2.0[11] as i8,
        filt3_global_avx2.0[12] as i8,
        filt3_global_avx2.0[13] as i8,
        filt3_global_avx2.0[14] as i8,
        filt3_global_avx2.0[15] as i8,
        filt3_global_avx2.0[16] as i8,
        filt3_global_avx2.0[17] as i8,
        filt3_global_avx2.0[18] as i8,
        filt3_global_avx2.0[19] as i8,
        filt3_global_avx2.0[20] as i8,
        filt3_global_avx2.0[21] as i8,
        filt3_global_avx2.0[22] as i8,
        filt3_global_avx2.0[23] as i8,
        filt3_global_avx2.0[24] as i8,
        filt3_global_avx2.0[25] as i8,
        filt3_global_avx2.0[26] as i8,
        filt3_global_avx2.0[27] as i8,
        filt3_global_avx2.0[28] as i8,
        filt3_global_avx2.0[29] as i8,
        filt3_global_avx2.0[30] as i8,
        filt3_global_avx2.0[31] as i8,
    );
    filt[3] = _mm256_setr_epi8(
        filt4_global_avx2.0[0] as i8,
        filt4_global_avx2.0[1] as i8,
        filt4_global_avx2.0[2] as i8,
        filt4_global_avx2.0[3] as i8,
        filt4_global_avx2.0[4] as i8,
        filt4_global_avx2.0[5] as i8,
        filt4_global_avx2.0[6] as i8,
        filt4_global_avx2.0[7] as i8,
        filt4_global_avx2.0[8] as i8,
        filt4_global_avx2.0[9] as i8,
        filt4_global_avx2.0[10] as i8,
        filt4_global_avx2.0[11] as i8,
        filt4_global_avx2.0[12] as i8,
        filt4_global_avx2.0[13] as i8,
        filt4_global_avx2.0[14] as i8,
        filt4_global_avx2.0[15] as i8,
        filt4_global_avx2.0[16] as i8,
        filt4_global_avx2.0[17] as i8,
        filt4_global_avx2.0[18] as i8,
        filt4_global_avx2.0[19] as i8,
        filt4_global_avx2.0[20] as i8,
        filt4_global_avx2.0[21] as i8,
        filt4_global_avx2.0[22] as i8,
        filt4_global_avx2.0[23] as i8,
        filt4_global_avx2.0[24] as i8,
        filt4_global_avx2.0[25] as i8,
        filt4_global_avx2.0[26] as i8,
        filt4_global_avx2.0[27] as i8,
        filt4_global_avx2.0[28] as i8,
        filt4_global_avx2.0[29] as i8,
        filt4_global_avx2.0[30] as i8,
        filt4_global_avx2.0[31] as i8,
    );
    filt_center = _mm256_setr_epi8(
        filt_center_global_avx2.0[0] as i8,
        filt_center_global_avx2.0[1] as i8,
        filt_center_global_avx2.0[2] as i8,
        filt_center_global_avx2.0[3] as i8,
        filt_center_global_avx2.0[4] as i8,
        filt_center_global_avx2.0[5] as i8,
        filt_center_global_avx2.0[6] as i8,
        filt_center_global_avx2.0[7] as i8,
        filt_center_global_avx2.0[8] as i8,
        filt_center_global_avx2.0[9] as i8,
        filt_center_global_avx2.0[10] as i8,
        filt_center_global_avx2.0[11] as i8,
        filt_center_global_avx2.0[12] as i8,
        filt_center_global_avx2.0[13] as i8,
        filt_center_global_avx2.0[14] as i8,
        filt_center_global_avx2.0[15] as i8,
        filt_center_global_avx2.0[16] as i8,
        filt_center_global_avx2.0[17] as i8,
        filt_center_global_avx2.0[18] as i8,
        filt_center_global_avx2.0[19] as i8,
        filt_center_global_avx2.0[20] as i8,
        filt_center_global_avx2.0[21] as i8,
        filt_center_global_avx2.0[22] as i8,
        filt_center_global_avx2.0[23] as i8,
        filt_center_global_avx2.0[24] as i8,
        filt_center_global_avx2.0[25] as i8,
        filt_center_global_avx2.0[26] as i8,
        filt_center_global_avx2.0[27] as i8,
        filt_center_global_avx2.0[28] as i8,
        filt_center_global_avx2.0[29] as i8,
        filt_center_global_avx2.0[30] as i8,
        filt_center_global_avx2.0[31] as i8,
    );
    let coeffs_x: __m128i = _op2(0, 0_isize);
    let filter_coeffs_x: __m256i = _mm256_broadcastsi128_si256(coeffs_x);
    // coeffs 0 1 0 1 0 1 0 1
    coeffs_h[0] = _mm256_shuffle_epi8(filter_coeffs_x, _mm256_set1_epi16(0x0200_u32 as i16));
    // coeffs 2 3 2 3 2 3 2 3
    coeffs_h[1] = _mm256_shuffle_epi8(filter_coeffs_x, _mm256_set1_epi16(0x0604_u32 as i16));
    // coeffs 4 5 4 5 4 5 4 5
    coeffs_h[2] = _mm256_shuffle_epi8(filter_coeffs_x, _mm256_set1_epi16(0x0a08_u32 as i16));
    // coeffs 6 7 6 7 6 7 6 7
    coeffs_h[3] = _mm256_shuffle_epi8(filter_coeffs_x, _mm256_set1_epi16(0x0e0c_u32 as i16));
    let round_const_h: __m256i = _mm256_set1_epi16((1 << (_op1(0_isize) - 1)) as i16);
    let round_const_horz: __m256i = _mm256_set1_epi16((1 << (bd + 7 - _op1(0_isize) - 1)) as i16);
    let clamp_low: __m256i = _mm256_setzero_si256();
    let clamp_high: __m256i = _mm256_set1_epi16(((1 << (bd + 1 + 7 - _op1(0_isize))) - 1) as i16);
    let round_shift_h: __m128i = _mm_cvtsi32_si128(_op1(0_isize));
    // Add an offset to account for the "add_src" part of the convolve function.
    let zero_128: __m128i = _mm_setzero_si128();
    let offset_0: __m128i = _mm_insert_epi16::<3>(zero_128, 1 << 7);
    let coeffs_y: __m128i = _mm_add_epi16(_op3(0_isize), offset_0);
    let filter_coeffs_y: __m256i = _mm256_broadcastsi128_si256(coeffs_y);
    // coeffs 0 1 0 1 0 1 0 1
    coeffs_v[0] = _mm256_shuffle_epi32::<0x00>(filter_coeffs_y);
    // coeffs 2 3 2 3 2 3 2 3
    coeffs_v[1] = _mm256_shuffle_epi32::<0x55>(filter_coeffs_y);
    // coeffs 4 5 4 5 4 5 4 5
    coeffs_v[2] = _mm256_shuffle_epi32::<0xaa>(filter_coeffs_y);
    // coeffs 6 7 6 7 6 7 6 7
    coeffs_v[3] = _mm256_shuffle_epi32::<0xff>(filter_coeffs_y);
    let round_const_v: __m256i =
        _mm256_set1_epi32((1 << (_op4(0_isize) - 1)) - (1 << (bd + _op4(0_isize) - 1)));
    let round_shift_v: __m128i = _mm_cvtsi32_si128(_op4(0_isize));
    {
        j = 0;
        while j < w {
            {
                i = 0;
                while i < im_h {
                    let mut data: __m256i = _mm256_castsi128_si256(_op5(
                        src_ptr + (i as isize * src_stride + j as isize),
                    ));
                    // Load the next line
                    if i + 1 < im_h {
                        data = _mm256_inserti128_si256::<1>(
                            data,
                            _op5(src_ptr + (i as isize * src_stride + j as isize + src_stride)),
                        );
                    }
                    let mut res: __m256i = convolve_lowbd_x_core(data, &coeffs_h, &filt);
                    res = _mm256_sra_epi16(_mm256_add_epi16(res, round_const_h), round_shift_h);
                    let mut data_0: __m256i = _mm256_shuffle_epi8(data, filt_center);
                    // multiply the center pixel by 2^(FILTER_BITS - round_0) and add it to
                    // the result
                    data_0 = _mm256_sll_epi16(data_0, _mm_cvtsi32_si128(7 - _op1(0_isize)));
                    res = _mm256_add_epi16(res, data_0);
                    res = _mm256_add_epi16(res, round_const_horz);
                    let res_clamped: __m256i =
                        _mm256_min_epi16(_mm256_max_epi16(res, clamp_low), clamp_high);
                    _op6(((i * im_stride) as isize) * 2_isize, res_clamped);
                    i += 2;
                }
            }
            // Vertical filter
            {
                let mut src_0: __m256i = _op7(((0 * im_stride) as isize) * 2_isize);
                let mut src_1: __m256i = _op7(((1 * im_stride) as isize) * 2_isize);
                let mut src_2: __m256i = _op7(((2 * im_stride) as isize) * 2_isize);
                let mut src_3: __m256i = _op7(((3 * im_stride) as isize) * 2_isize);
                let mut src_4: __m256i = _op7(((4 * im_stride) as isize) * 2_isize);
                let mut src_5: __m256i = _op7(((5 * im_stride) as isize) * 2_isize);
                let mut s: [__m256i; 8] = [_mm256_setzero_si256(); 8];
                s[0] = _mm256_unpacklo_epi16(src_0, src_1);
                s[1] = _mm256_unpacklo_epi16(src_2, src_3);
                s[2] = _mm256_unpacklo_epi16(src_4, src_5);
                s[4] = _mm256_unpackhi_epi16(src_0, src_1);
                s[5] = _mm256_unpackhi_epi16(src_2, src_3);
                s[6] = _mm256_unpackhi_epi16(src_4, src_5);
                {
                    i = 0;
                    while i < h - 1 {
                        let mut data: isize = (i * im_stride) as isize;
                        let s6: __m256i = _op7((data + ((6 * im_stride) as isize)) * 2_isize);
                        let s7: __m256i = _op7((data + ((7 * im_stride) as isize)) * 2_isize);
                        s[3] = _mm256_unpacklo_epi16(s6, s7);
                        s[7] = _mm256_unpackhi_epi16(s6, s7);
                        let mut res_a: __m256i =
                            convolve_core((&s[..4]).try_into().unwrap(), &coeffs_v);
                        let mut res_b: __m256i = _op8(&s[..], 4 as isize, &coeffs_v[..], 0_isize);
                        let res_a_round: __m256i =
                            _mm256_sra_epi32(_mm256_add_epi32(res_a, round_const_v), round_shift_v);
                        let res_b_round: __m256i =
                            _mm256_sra_epi32(_mm256_add_epi32(res_b, round_const_v), round_shift_v);
                        // rounding code
                        // 16 bit conversion
                        let res_16bit: __m256i = _mm256_packs_epi32(res_a_round, res_b_round);
                        // 8 bit conversion and saturation to uint8
                        let res_8b: __m256i = _mm256_packus_epi16(res_16bit, res_16bit);
                        let res_0: __m128i = _mm256_castsi256_si128(res_8b);
                        let res_1: __m128i = _mm256_extracti128_si256::<1>(res_8b);
                        // Store values into the destination buffer
                        let mut p_0: isize = i as isize * dst_stride + j as isize;
                        let mut p_1: isize = i as isize * dst_stride + j as isize + dst_stride;
                        _op9(p_0, _mm_cvtsi128_si64(res_0));
                        _op9(p_1, _mm_cvtsi128_si64(res_1));
                        s[0] = s[1];
                        s[1] = s[2];
                        s[2] = s[3];
                        s[4] = s[5];
                        s[5] = s[6];
                        s[6] = s[7];
                        i += 2;
                    }
                }
                if h - i != 0 {
                    s[0] = _mm256_permute2x128_si256::<0x20>(s[0], s[4]);
                    s[1] = _mm256_permute2x128_si256::<0x20>(s[1], s[5]);
                    s[2] = _mm256_permute2x128_si256::<0x20>(s[2], s[6]);
                    let mut data: isize = (i * im_stride) as isize;
                    let s6_: __m128i = _op2(1, (data + ((6 * im_stride) as isize)) * 2_isize);
                    let s7_: __m128i = _op2(1, (data + ((7 * im_stride) as isize)) * 2_isize);
                    let mut s3: __m128i = _mm_unpacklo_epi16(s6_, s7_);
                    let mut s7: __m128i = _mm_unpackhi_epi16(s6_, s7_);
                    s[3] = _mm256_inserti128_si256::<1>(_mm256_castsi128_si256(s3), s7);
                    let mut convolveres: __m256i =
                        convolve_core((&s[..4]).try_into().unwrap(), &coeffs_v);
                    let res_round: __m256i = _mm256_sra_epi32(
                        _mm256_add_epi32(convolveres, round_const_v),
                        round_shift_v,
                    );
                    // rounding code
                    // 16 bit conversion
                    let mut reslo: __m128i = _mm256_castsi256_si128(res_round);
                    let mut reshi: __m128i = _mm256_extracti128_si256::<1>(res_round);
                    let res_16bit: __m128i = _mm_packus_epi32(reslo, reshi);
                    // 8 bit conversion and saturation to uint8
                    let res_8b: __m128i = _mm_packus_epi16(res_16bit, res_16bit);
                    let mut p_0: isize = i as isize * dst_stride + j as isize;
                    _op9(p_0, _mm_cvtsi128_si64(res_8b));
                }
            }
            j += 8;
        }
    }
}

#[target_feature(enable = "avx2")]
pub unsafe extern "C-unwind" fn av1_wiener_convolve_add_src_avx2(
    src: *const u8,
    src_stride: isize,
    dst: *mut u8,
    dst_stride: isize,
    filter_x: *const i16,
    x_step_q4: i32,
    filter_y: *const i16,
    y_step_q4: i32,
    w: i32,
    h: i32,
    conv_params: *const WienerConvolveParams,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`src`, `dst`, `filter_x`, `filter_y`, `conv_params`) are valid for the region and alignment accessed by `av1_wiener_convolve_add_src_avx2`.
    let mut im_block: Aligned32<[i16; (((1 << 7) + 8) * 8) as usize]> =
        Aligned32([0; (((1 << 7) + 8) * 8) as usize]);
    let _p_im_block = im_block.0.as_mut_ptr();
    av1_wiener_convolve_add_src_avx2_body(
        (_rdu_bn([filter_x, _p_im_block.cast_const()]), w, h),
        (_rdu_b(_p_im_block.cast_const()), _wbytes(_p_im_block)),
        (_wra_b(_p_im_block), _rdu(filter_y), src_stride),
        (dst_stride, x_step_q4, y_step_q4, _rdu(src), _wru(dst)),
        |o| unsafe { (*conv_params.offset(o)).round_0 },
        |o| unsafe { (*conv_params.offset(o)).round_1 },
        |a0, o0, a1, o1| unsafe { convolve(a0.as_ptr().offset(o0), a1.as_ptr().offset(o1)) },
    );
}
