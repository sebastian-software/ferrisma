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
    let lo = i64::from_le_bytes(a.map(|x| x as u8));
    let hi = i64::from_le_bytes(b.map(|x| x as u8));
    _mm_set_epi64x(hi, lo)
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
fn read_le_u32(s: &[u8]) -> u32 {
    u32::from_le_bytes([s[0], s[1], s[2], s[3]])
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn read_le_i64(s: &[u8]) -> i64 {
    i64::from_le_bytes([s[0], s[1], s[2], s[3], s[4], s[5], s[6], s[7]])
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn filter_4xh_core_sse4_1(
    above_m1: &[u8],
    left: &[u8],
    taps: &[__m128i; 4],
    height: usize,
    mut store_u32: impl FnMut(usize, usize, u32),
) {
    let top = _mm_cvtsi32_si128(read_le_u32(above_m1) as i32);
    let mut pixels = _mm_insert_epi8::<4>(top, above_m1[4] as i8 as i32);
    let mut left_v = if height == 4 {
        _mm_cvtsi32_si128(read_le_u32(left) as i32)
    } else {
        _mm_cvtsi64_si128(read_le_i64(left))
    };
    left_v = _mm_slli_si128::<5>(left_v);

    pixels = _mm_shuffle_epi32::<DUPLICATE_FIRST_HALF>(_mm_or_si128(left_v, pixels));
    let (r0, mut r1) = filter_4x2_u32_sse4_1(pixels, taps);
    store_u32(0, 0, r0);
    store_u32(1, 0, r1);

    let pixel_order1 = _mm_set1_epi64x(0x0F08070302010006);

    pixels = _mm_shuffle_epi8(
        _mm_or_si128(left_v, _mm_cvtsi32_si128(r1 as i32)),
        pixel_order1,
    );
    let (r2, r3) = filter_4x2_u32_sse4_1(pixels, taps);
    store_u32(2, 0, r2);
    store_u32(3, 0, r3);
    r1 = r3;

    let mut y: usize = 4;
    if height == 16 {
        left_v = _mm_slli_si128::<1>(left_v);
        let pixel_order2 = _mm_set1_epi64x(0x0F0B0A0302010009);

        pixels = _mm_shuffle_epi8(
            _mm_or_si128(left_v, _mm_cvtsi32_si128(r1 as i32)),
            pixel_order2,
        );
        let (a, b) = filter_4x2_u32_sse4_1(pixels, taps);
        store_u32(y, 0, a);
        store_u32(y + 1, 0, b);
        r1 = b;
        y += 2;

        let mut keep_top_left = _mm_srli_si128::<13>(left_v);
        left_v = _mm_srli_si128::<2>(left_v);
        pixels = _mm_shuffle_epi8(
            _mm_or_si128(left_v, _mm_cvtsi32_si128(r1 as i32)),
            pixel_order2,
        );
        left_v = _mm_cvtsi64_si128(read_le_i64(&left[8..]));
        let (a, b) = filter_4x2_u32_sse4_1(pixels, taps);
        store_u32(y, 0, a);
        store_u32(y + 1, 0, b);
        r1 = b;
        y += 2;

        keep_top_left = _mm_slli_si128::<6>(keep_top_left);
        left_v = _mm_or_si128(_mm_slli_si128::<7>(left_v), keep_top_left);
        pixels = _mm_shuffle_epi8(
            _mm_or_si128(left_v, _mm_cvtsi32_si128(r1 as i32)),
            pixel_order1,
        );
        let (a, b) = filter_4x2_u32_sse4_1(pixels, taps);
        store_u32(y, 0, a);
        store_u32(y + 1, 0, b);
        r1 = b;
        y += 2;

        left_v = _mm_srli_si128::<2>(left_v);
        pixels = _mm_shuffle_epi8(
            _mm_or_si128(left_v, _mm_cvtsi32_si128(r1 as i32)),
            pixel_order1,
        );
        let (a, b) = filter_4x2_u32_sse4_1(pixels, taps);
        store_u32(y, 0, a);
        store_u32(y + 1, 0, b);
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
        store_u32(y, 0, a);
        store_u32(y + 1, 0, b);
        r1 = b;
        y += 2;

        left_v = _mm_srli_si128::<2>(left_v);
        pixels = _mm_shuffle_epi8(
            _mm_or_si128(left_v, _mm_cvtsi32_si128(r1 as i32)),
            pixel_order1,
        );
        let (a, b) = filter_4x2_u32_sse4_1(pixels, taps);
        store_u32(y, 0, a);
        store_u32(y + 1, 0, b);
    }
}

#[inline]
#[target_feature(enable = "sse4.1")]
#[allow(clippy::too_many_arguments)]
fn filter_intra_predictor_core_sse4_1(
    bw: usize,
    bh: usize,
    above_m1: &[u8],
    left: &[u8],
    mode: usize,
    mut load_dst_u32: impl FnMut(usize, usize) -> u32,
    mut load_dst_u8: impl FnMut(usize, usize) -> u8,
    mut store_dst_u32: impl FnMut(usize, usize, u32),
) {
    let taps = load_filter_taps(mode);

    if bw == 4 {
        filter_4xh_core_sse4_1(above_m1, left, &taps, bh, store_dst_u32);
        return;
    }

    let pixel_order1 = _mm_set1_epi64x(0x0F09080403020100);
    let pixel_order2 = _mm_set1_epi64x(0x0F0A090302010008);

    // Row band y = 0..4.
    let above8 = _mm_cvtsi64_si128(read_le_i64(above_m1));
    let mut left_v = _mm_slli_si128::<8>(_mm_cvtsi32_si128(read_le_u32(left) as i32));
    let pixels = _mm_shuffle_epi8(_mm_or_si128(above8, left_v), pixel_order1);
    let (mut prev_r0, mut prev_r1) = filter_4x2_u32_sse4_1(pixels, &taps);
    store_dst_u32(0, 0, prev_r0);
    store_dst_u32(1, 0, prev_r1);

    left_v = _mm_srli_si128::<1>(left_v);
    let pixels = _mm_shuffle_epi8(
        _mm_or_si128(_mm_cvtsi32_si128(prev_r1 as i32), left_v),
        pixel_order2,
    );
    let (mut prev_r2, mut prev_r3) = filter_4x2_u32_sse4_1(pixels, &taps);
    store_dst_u32(2, 0, prev_r2);
    store_dst_u32(3, 0, prev_r3);

    let mut x = 4usize;
    while x < bw {
        let pixels = pack_7bytes_sse4_1(
            read_le_u32(&above_m1[x..]),
            above_m1[x + 4],
            (prev_r0 >> 24) as u8,
            (prev_r1 >> 24) as u8,
        );
        let (r0, r1) = filter_4x2_u32_sse4_1(pixels, &taps);
        store_dst_u32(0, x, r0);
        store_dst_u32(1, x, r1);

        let pixels = pack_below_4x2_sse4_1(prev_r1, r1, prev_r2, prev_r3);
        let (r2, r3) = filter_4x2_u32_sse4_1(pixels, &taps);
        store_dst_u32(2, x, r2);
        store_dst_u32(3, x, r3);
        prev_r0 = r0;
        prev_r1 = r1;
        prev_r2 = r2;
        prev_r3 = r3;
        x += 4;
    }

    let mut y = 4usize;
    while y < bh {
        let p_above = _mm_cvtsi32_si128(load_dst_u32(y - 1, 0) as i32);
        let mut left_v = _mm_slli_si128::<8>(_mm_cvtsi32_si128(read_le_u32(&left[y - 1..]) as i32));
        left_v = _mm_insert_epi8::<12>(left_v, left[y + 3] as i8 as i32);
        let pixels = _mm_shuffle_epi8(_mm_or_si128(p_above, left_v), pixel_order2);
        let (mut prev_r0, mut prev_r1) = filter_4x2_u32_sse4_1(pixels, &taps);
        store_dst_u32(y, 0, prev_r0);
        store_dst_u32(y + 1, 0, prev_r1);

        left_v = _mm_srli_si128::<2>(left_v);
        let pixels = _mm_shuffle_epi8(
            _mm_or_si128(_mm_cvtsi32_si128(prev_r1 as i32), left_v),
            pixel_order2,
        );
        let (mut prev_r2, mut prev_r3) = filter_4x2_u32_sse4_1(pixels, &taps);
        store_dst_u32(y + 2, 0, prev_r2);
        store_dst_u32(y + 3, 0, prev_r3);

        let mut x = 4usize;
        while x < bw {
            let pixels = pack_7bytes_sse4_1(
                load_dst_u32(y - 1, x - 1),
                load_dst_u8(y - 1, x + 3),
                (prev_r0 >> 24) as u8,
                (prev_r1 >> 24) as u8,
            );
            let (r0, r1) = filter_4x2_u32_sse4_1(pixels, &taps);
            store_dst_u32(y, x, r0);
            store_dst_u32(y + 1, x, r1);

            let pixels = pack_below_4x2_sse4_1(prev_r1, r1, prev_r2, prev_r3);
            let (r2, r3) = filter_4x2_u32_sse4_1(pixels, &taps);
            store_dst_u32(y + 2, x, r2);
            store_dst_u32(y + 3, x, r3);
            prev_r0 = r0;
            prev_r1 = r1;
            prev_r2 = r2;
            prev_r3 = r3;
            x += 4;
        }
        y += 4;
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
    // `above` or `left`. Each band `y >= 4` only reads row `y - 1` written by the prior band.
    let bw = tx_size_wide[tx_size as usize] as usize;
    let bh = tx_size_high[tx_size as usize] as usize;
    filter_intra_predictor_core_sse4_1(
        bw,
        bh,
        core::slice::from_raw_parts(above.offset(-1), bw + 1),
        core::slice::from_raw_parts(left, bh),
        mode as usize,
        |y, x| (dst.offset(y as isize * stride).add(x) as *const u32).read_unaligned(),
        |y, x| *dst.offset(y as isize * stride).add(x),
        |y, x, v| (dst.offset(y as isize * stride).add(x) as *mut u32).write_unaligned(v),
    );
}
