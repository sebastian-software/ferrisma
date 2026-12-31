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

// Translated by hand from upstream/aom/av1/common/x86/filterintra_sse4.c
// (ADR 0056, ADR 0058). Upstream compiles this file with -msse4.1.
//
// Translation notes:
// - `av1_filter_intra_taps` is read safely from `reconintra::av1_filter_intra_taps`
//   and packed into four SSE4.1 tap-pair vectors before entering the loops.
// - `(int8_t)` arguments of `_mm_insert_epi8` become `as i8 as i32`, the
//   C integer promotion of the `int` parameter; the instruction keeps the
//   low 8 bits either way.
use core::arch::x86_64::*;

use crate::av1::common::common_data::{tx_size_high, tx_size_wide};
use crate::av1::common::reconintra::av1_filter_intra_taps;
use crate::simd::aom_dsp__x86__synonyms::xx_roundn_epi16_unsigned;

/// `TX_SIZE` from av1/common/enums.h.
pub type TX_SIZE = u8;

// This shuffle mask selects 32-bit blocks in the order 0, 1, 0, 1, which
// duplicates the first 8 bytes of a 128-bit vector into the second 8 bytes.
const DUPLICATE_FIRST_HALF: i32 = 0x44;

#[inline]
#[target_feature(enable = "sse4.1")]
fn pack_taps_pair(a: &[i8; 8], b: &[i8; 8]) -> __m128i {
    _mm_setr_epi8(
        a[0], a[1], a[2], a[3], a[4], a[5], a[6], a[7], b[0], b[1], b[2], b[3], b[4], b[5], b[6],
        b[7],
    )
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn load_filter_taps(mode: usize) -> [__m128i; 4] {
    let mt = &av1_filter_intra_taps.0[mode];
    [
        pack_taps_pair(&mt[0], &mt[1]),
        pack_taps_pair(&mt[2], &mt[3]),
        pack_taps_pair(&mt[4], &mt[5]),
        pack_taps_pair(&mt[6], &mt[7]),
    ]
}

// Apply all filter taps to the given 7 packed 16-bit values, keeping the 8th
// at zero to preserve the sum. Returns two packed 4-byte rows.
#[inline]
#[target_feature(enable = "sse4.1")]
fn filter_4x2_u32_sse4_1(pixels: __m128i, taps: &[__m128i; 4]) -> (u32, u32) {
    let mul_0_01 = _mm_maddubs_epi16(pixels, taps[0]);
    let mul_0_23 = _mm_maddubs_epi16(pixels, taps[1]);
    let output_half = _mm_hadd_epi16(mul_0_01, mul_0_23);
    let output = _mm_hadd_epi16(output_half, output_half);
    let output_row0 = _mm_packus_epi16(xx_roundn_epi16_unsigned(output, 4), output);
    let r0 = _mm_cvtsi128_si32(output_row0) as u32;

    let mul_1_01 = _mm_maddubs_epi16(pixels, taps[2]);
    let mul_1_23 = _mm_maddubs_epi16(pixels, taps[3]);
    let output_half = _mm_hadd_epi16(mul_1_01, mul_1_23);
    let output = _mm_hadd_epi16(output_half, output_half);
    let output_row1 = _mm_packus_epi16(xx_roundn_epi16_unsigned(output, 4), output);
    let r1 = _mm_cvtsi128_si32(output_row1) as u32;
    (r0, r1)
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn pack_7bytes_sse4_1(first4: u32, b4: u8, b5: u8, b6: u8) -> __m128i {
    let word = (first4 as u64) | ((b4 as u64) << 32) | ((b5 as u64) << 40) | ((b6 as u64) << 48);
    _mm_shuffle_epi32::<DUPLICATE_FIRST_HALF>(_mm_cvtsi64_si128(word as i64))
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn pack_below_4x2_sse4_1(prev_r1: u32, cur_r1: u32, prev_r2: u32, prev_r3: u32) -> __m128i {
    let word = ((prev_r1 >> 24) as u64)
        | ((cur_r1 as u64) << 8)
        | (((prev_r2 >> 24) as u64) << 40)
        | (((prev_r3 >> 24) as u64) << 48);
    _mm_shuffle_epi32::<DUPLICATE_FIRST_HALF>(_mm_cvtsi64_si128(word as i64))
}

#[inline]
#[target_feature(enable = "sse4.1")]
unsafe fn filter_4xh_sse4_1(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
    taps: &[__m128i; 4],
    height: usize,
) {
    // SAFETY: caller guarantees `height` is in `{4, 8, 16}`, `above` is readable and initialized
    // for `-1..4`, `left` is readable and initialized for `0..height`, and `dst` has `height`
    // writable rows of 4 `u8` samples at `stride`.
    let above_m1 = above.offset(-1);
    let top = _mm_cvtsi32_si128((above_m1 as *const i32).read_unaligned());
    let mut pixels = _mm_insert_epi8::<4>(top, *above_m1.add(4) as i8 as i32);
    let mut left_v = if height == 4 {
        _mm_cvtsi32_si128((left as *const i32).read_unaligned())
    } else {
        _mm_cvtsi64_si128((left as *const i64).read_unaligned())
    };
    left_v = _mm_slli_si128::<5>(left_v);

    pixels = _mm_shuffle_epi32::<DUPLICATE_FIRST_HALF>(_mm_or_si128(left_v, pixels));
    let (r0, mut r1) = filter_4x2_u32_sse4_1(pixels, taps);
    (dst as *mut u32).write_unaligned(r0);
    (dst.offset(stride) as *mut u32).write_unaligned(r1);

    let pixel_order1 = _mm_set1_epi64x(0x0F08070302010006);

    pixels = _mm_shuffle_epi8(
        _mm_or_si128(left_v, _mm_cvtsi32_si128(r1 as i32)),
        pixel_order1,
    );
    let (r2, r3) = filter_4x2_u32_sse4_1(pixels, taps);
    (dst.offset(2 * stride) as *mut u32).write_unaligned(r2);
    (dst.offset(3 * stride) as *mut u32).write_unaligned(r3);
    r1 = r3;

    let mut y: isize = 4;
    if height == 16 {
        left_v = _mm_slli_si128::<1>(left_v);
        let pixel_order2 = _mm_set1_epi64x(0x0F0B0A0302010009);

        pixels = _mm_shuffle_epi8(
            _mm_or_si128(left_v, _mm_cvtsi32_si128(r1 as i32)),
            pixel_order2,
        );
        let (a, b) = filter_4x2_u32_sse4_1(pixels, taps);
        (dst.offset(y * stride) as *mut u32).write_unaligned(a);
        (dst.offset((y + 1) * stride) as *mut u32).write_unaligned(b);
        r1 = b;
        y += 2;

        let mut keep_top_left = _mm_srli_si128::<13>(left_v);
        left_v = _mm_srli_si128::<2>(left_v);
        pixels = _mm_shuffle_epi8(
            _mm_or_si128(left_v, _mm_cvtsi32_si128(r1 as i32)),
            pixel_order2,
        );
        left_v = _mm_cvtsi64_si128((left.add(8) as *const i64).read_unaligned());
        let (a, b) = filter_4x2_u32_sse4_1(pixels, taps);
        (dst.offset(y * stride) as *mut u32).write_unaligned(a);
        (dst.offset((y + 1) * stride) as *mut u32).write_unaligned(b);
        r1 = b;
        y += 2;

        keep_top_left = _mm_slli_si128::<6>(keep_top_left);
        left_v = _mm_or_si128(_mm_slli_si128::<7>(left_v), keep_top_left);
        pixels = _mm_shuffle_epi8(
            _mm_or_si128(left_v, _mm_cvtsi32_si128(r1 as i32)),
            pixel_order1,
        );
        let (a, b) = filter_4x2_u32_sse4_1(pixels, taps);
        (dst.offset(y * stride) as *mut u32).write_unaligned(a);
        (dst.offset((y + 1) * stride) as *mut u32).write_unaligned(b);
        r1 = b;
        y += 2;

        left_v = _mm_srli_si128::<2>(left_v);
        pixels = _mm_shuffle_epi8(
            _mm_or_si128(left_v, _mm_cvtsi32_si128(r1 as i32)),
            pixel_order1,
        );
        let (a, b) = filter_4x2_u32_sse4_1(pixels, taps);
        (dst.offset(y * stride) as *mut u32).write_unaligned(a);
        (dst.offset((y + 1) * stride) as *mut u32).write_unaligned(b);
        r1 = b;
        y += 2;
    }

    if height > 4 {
        left_v = _mm_slli_si128::<6>(_mm_srli_si128::<8>(left_v));
        pixels = _mm_shuffle_epi8(
            _mm_or_si128(left_v, _mm_cvtsi32_si128(r1 as i32)),
            pixel_order1,
        );
        let (a, b) = filter_4x2_u32_sse4_1(pixels, taps);
        (dst.offset(y * stride) as *mut u32).write_unaligned(a);
        (dst.offset((y + 1) * stride) as *mut u32).write_unaligned(b);
        r1 = b;
        y += 2;

        left_v = _mm_srli_si128::<2>(left_v);
        pixels = _mm_shuffle_epi8(
            _mm_or_si128(left_v, _mm_cvtsi32_si128(r1 as i32)),
            pixel_order1,
        );
        let (a, b) = filter_4x2_u32_sse4_1(pixels, taps);
        (dst.offset(y * stride) as *mut u32).write_unaligned(a);
        (dst.offset((y + 1) * stride) as *mut u32).write_unaligned(b);
    }
}

#[target_feature(enable = "sse4.1")]
pub unsafe extern "C-unwind" fn av1_filter_intra_predictor_sse4_1(
    dst: *mut u8,
    stride: isize,
    tx_size: TX_SIZE,
    above: *const u8,
    left: *const u8,
    mode: i32,
) {
    // SAFETY: caller guarantees `tx_size` has `bw, bh <= 32` (multiples of 4), `mode` in `0..5`,
    // `above` is readable and initialized for `-1..bw`, `left` is readable and initialized for
    // `0..bh`, and `dst` has `bh` writable rows of `bw` `u8` samples at `stride` not overlapping
    // `above` or `left`.
    let bw = tx_size_wide[tx_size as usize] as usize;
    let bh = tx_size_high[tx_size as usize] as usize;
    let taps = load_filter_taps(mode as usize);

    if bw == 4 {
        filter_4xh_sse4_1(dst, stride, above, left, &taps, bh);
        return;
    }

    let pixel_order1 = _mm_set1_epi64x(0x0F09080403020100);
    let pixel_order2 = _mm_set1_epi64x(0x0F0A090302010008);
    let above_m1 = above.offset(-1);

    // Row band y = 0..4.
    let row0 = dst;
    let row1 = dst.offset(stride);
    let row2 = dst.offset(2 * stride);
    let row3 = dst.offset(3 * stride);

    let above8 = _mm_cvtsi64_si128((above_m1 as *const i64).read_unaligned());
    let mut left_v = _mm_slli_si128::<8>(_mm_cvtsi32_si128((left as *const i32).read_unaligned()));
    let pixels = _mm_shuffle_epi8(_mm_or_si128(above8, left_v), pixel_order1);
    let (mut prev_r0, mut prev_r1) = filter_4x2_u32_sse4_1(pixels, &taps);
    (row0 as *mut u32).write_unaligned(prev_r0);
    (row1 as *mut u32).write_unaligned(prev_r1);

    left_v = _mm_srli_si128::<1>(left_v);
    let pixels = _mm_shuffle_epi8(
        _mm_or_si128(_mm_cvtsi32_si128(prev_r1 as i32), left_v),
        pixel_order2,
    );
    let (mut prev_r2, mut prev_r3) = filter_4x2_u32_sse4_1(pixels, &taps);
    (row2 as *mut u32).write_unaligned(prev_r2);
    (row3 as *mut u32).write_unaligned(prev_r3);

    let mut x = 4usize;
    while x < bw {
        let a_ptr = above_m1.add(x);
        let pixels = pack_7bytes_sse4_1(
            (a_ptr as *const u32).read_unaligned(),
            *a_ptr.add(4),
            (prev_r0 >> 24) as u8,
            (prev_r1 >> 24) as u8,
        );
        let (r0, r1) = filter_4x2_u32_sse4_1(pixels, &taps);
        (row0.add(x) as *mut u32).write_unaligned(r0);
        (row1.add(x) as *mut u32).write_unaligned(r1);

        let pixels = pack_below_4x2_sse4_1(prev_r1, r1, prev_r2, prev_r3);
        let (r2, r3) = filter_4x2_u32_sse4_1(pixels, &taps);
        (row2.add(x) as *mut u32).write_unaligned(r2);
        (row3.add(x) as *mut u32).write_unaligned(r3);
        prev_r0 = r0;
        prev_r1 = r1;
        prev_r2 = r2;
        prev_r3 = r3;
        x += 4;
    }

    let mut y = 4usize;
    while y < bh {
        let prev_row = dst.offset((y as isize - 1) * stride);
        let row0 = dst.offset(y as isize * stride);
        let row1 = dst.offset((y as isize + 1) * stride);
        let row2 = dst.offset((y as isize + 2) * stride);
        let row3 = dst.offset((y as isize + 3) * stride);

        let p_above = _mm_cvtsi32_si128((prev_row as *const i32).read_unaligned());
        let mut left_v = _mm_slli_si128::<8>(_mm_cvtsi32_si128(
            (left.add(y - 1) as *const i32).read_unaligned(),
        ));
        left_v = _mm_insert_epi8::<12>(left_v, *left.add(y + 3) as i8 as i32);
        let pixels = _mm_shuffle_epi8(_mm_or_si128(p_above, left_v), pixel_order2);
        let (mut prev_r0, mut prev_r1) = filter_4x2_u32_sse4_1(pixels, &taps);
        (row0 as *mut u32).write_unaligned(prev_r0);
        (row1 as *mut u32).write_unaligned(prev_r1);

        left_v = _mm_srli_si128::<2>(left_v);
        let pixels = _mm_shuffle_epi8(
            _mm_or_si128(_mm_cvtsi32_si128(prev_r1 as i32), left_v),
            pixel_order2,
        );
        let (mut prev_r2, mut prev_r3) = filter_4x2_u32_sse4_1(pixels, &taps);
        (row2 as *mut u32).write_unaligned(prev_r2);
        (row3 as *mut u32).write_unaligned(prev_r3);

        let mut x = 4usize;
        while x < bw {
            let p_ptr = prev_row.add(x - 1);
            let pixels = pack_7bytes_sse4_1(
                (p_ptr as *const u32).read_unaligned(),
                *p_ptr.add(4),
                (prev_r0 >> 24) as u8,
                (prev_r1 >> 24) as u8,
            );
            let (r0, r1) = filter_4x2_u32_sse4_1(pixels, &taps);
            (row0.add(x) as *mut u32).write_unaligned(r0);
            (row1.add(x) as *mut u32).write_unaligned(r1);

            let pixels = pack_below_4x2_sse4_1(prev_r1, r1, prev_r2, prev_r3);
            let (r2, r3) = filter_4x2_u32_sse4_1(pixels, &taps);
            (row2.add(x) as *mut u32).write_unaligned(r2);
            (row3.add(x) as *mut u32).write_unaligned(r3);
            prev_r0 = r0;
            prev_r1 = r1;
            prev_r2 = r2;
            prev_r3 = r3;
            x += 4;
        }
        y += 4;
    }
}
