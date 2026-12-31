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
// - `av1_filter_intra_taps` is the 16-byte aligned table that
//   av1/common/reconintra.c defines; the translated C exports it, and it is
//   read here through a raw pointer to that same object (it is a `static mut`
//   in the translation), so the aligned `xx_load_128` loads see the original
//   alignment.
// - `(int8_t)` arguments of `_mm_insert_epi8` become `as i8 as i32`, the
//   C integer promotion of the `int` parameter; the instruction keeps the
//   low 8 bits either way.
// - `void *` parameters of the static helper become `*mut c_void` /
//   `*const c_void`.
use core::arch::x86_64::*;

use crate::av1::common::common_data::{tx_size_high, tx_size_wide};
use crate::av1::common::reconintra::av1_filter_intra_taps;
use crate::simd::aom_dsp__x86__synonyms::xx_roundn_epi16_unsigned;

/// `TX_SIZE` from av1/common/enums.h.
pub type TX_SIZE = u8;

#[inline]
#[target_feature(enable = "sse4.1")]
fn load_filter_taps_pair(mode: usize, k: usize) -> __m128i {
    let a = &av1_filter_intra_taps.0[mode][k];
    let b = &av1_filter_intra_taps.0[mode][k + 1];
    _mm_setr_epi8(
        a[0], a[1], a[2], a[3], a[4], a[5], a[6], a[7], b[0], b[1], b[2], b[3], b[4], b[5], b[6],
        b[7],
    )
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn load_fintra_u8x4(s: &[u8]) -> __m128i {
    let v = i32::from_ne_bytes([s[0], s[1], s[2], s[3]]);
    _mm_cvtsi32_si128(v)
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn load_fintra_u8x8(s: &[u8]) -> __m128i {
    let v = i64::from_ne_bytes([s[0], s[1], s[2], s[3], s[4], s[5], s[6], s[7]]);
    _mm_cvtsi64_si128(v)
}

//------------------------------------------------------------------------------
// filter_intra_predictor_sse4_1

// This shuffle mask selects 32-bit blocks in the order 0, 1, 0, 1, which
// duplicates the first 8 bytes of a 128-bit vector into the second 8 bytes.
const DUPLICATE_FIRST_HALF: i32 = 0x44;

// Apply all filter taps to the given 7 packed 16-bit values, keeping the 8th
// at zero to preserve the sum.
#[inline]
#[target_feature(enable = "sse4.1")]
fn filter_4x2_vals_sse4_1(pixels: __m128i, taps: &[__m128i; 4]) -> ([u8; 4], [u8; 4]) {
    let mul_0_01 = _mm_maddubs_epi16(pixels, taps[0]);
    let mul_0_23 = _mm_maddubs_epi16(pixels, taps[1]);
    let output_half = _mm_hadd_epi16(mul_0_01, mul_0_23);
    let output = _mm_hadd_epi16(output_half, output_half);
    let output_row0 = _mm_packus_epi16(xx_roundn_epi16_unsigned(output, 4), output);
    let r0 = _mm_cvtsi128_si32(output_row0).to_ne_bytes();

    let mul_1_01 = _mm_maddubs_epi16(pixels, taps[2]);
    let mul_1_23 = _mm_maddubs_epi16(pixels, taps[3]);
    let output_half = _mm_hadd_epi16(mul_1_01, mul_1_23);
    let output = _mm_hadd_epi16(output_half, output_half);
    let output_row1 = _mm_packus_epi16(xx_roundn_epi16_unsigned(output, 4), output);
    let r1 = _mm_cvtsi128_si32(output_row1).to_ne_bytes();
    (r0, r1)
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn filter_4xh_safe(
    above_ext: &[u8],
    left_s: &[u8],
    mode: usize,
    height: usize,
    mut write_row: impl FnMut(usize, &[u8]),
) {
    let taps = [
        load_filter_taps_pair(mode, 0),
        load_filter_taps_pair(mode, 2),
        load_filter_taps_pair(mode, 4),
        load_filter_taps_pair(mode, 6),
    ];
    let top = load_fintra_u8x4(&above_ext[0..4]);
    let mut pixels = _mm_insert_epi8::<4>(top, above_ext[4] as i8 as i32);
    let mut left = if height == 4 {
        load_fintra_u8x4(&left_s[0..4])
    } else {
        load_fintra_u8x8(&left_s[0..8])
    };
    left = _mm_slli_si128::<5>(left);

    pixels = _mm_or_si128(left, pixels);
    pixels = _mm_shuffle_epi32::<DUPLICATE_FIRST_HALF>(pixels);
    let (r0, mut r1) = filter_4x2_vals_sse4_1(pixels, &taps);
    write_row(0, &r0);
    write_row(1, &r1);

    let k_insert_top_left_first_mask: i64 = 0x0F08070302010006;
    let pixel_order1 = _mm_set1_epi64x(k_insert_top_left_first_mask);

    pixels = _mm_or_si128(left, load_fintra_u8x4(&r1));
    pixels = _mm_shuffle_epi8(pixels, pixel_order1);
    let (r2, r3) = filter_4x2_vals_sse4_1(pixels, &taps);
    write_row(2, &r2);
    write_row(3, &r3);
    r1 = r3;

    let mut y: usize = 4;
    if height == 16 {
        left = _mm_slli_si128::<1>(left);
        let k_insert_top_left_second_mask: i64 = 0x0F0B0A0302010009;
        let pixel_order2 = _mm_set1_epi64x(k_insert_top_left_second_mask);

        pixels = _mm_shuffle_epi8(_mm_or_si128(left, load_fintra_u8x4(&r1)), pixel_order2);
        let (a, b) = filter_4x2_vals_sse4_1(pixels, &taps);
        write_row(y, &a);
        write_row(y + 1, &b);
        r1 = b;
        y += 2;

        let mut keep_top_left = _mm_srli_si128::<13>(left);
        left = _mm_srli_si128::<2>(left);
        pixels = _mm_shuffle_epi8(_mm_or_si128(left, load_fintra_u8x4(&r1)), pixel_order2);
        left = load_fintra_u8x8(&left_s[8..16]);
        let (a, b) = filter_4x2_vals_sse4_1(pixels, &taps);
        write_row(y, &a);
        write_row(y + 1, &b);
        r1 = b;
        y += 2;

        keep_top_left = _mm_slli_si128::<6>(keep_top_left);
        left = _mm_or_si128(_mm_slli_si128::<7>(left), keep_top_left);
        pixels = _mm_shuffle_epi8(_mm_or_si128(left, load_fintra_u8x4(&r1)), pixel_order1);
        let (a, b) = filter_4x2_vals_sse4_1(pixels, &taps);
        write_row(y, &a);
        write_row(y + 1, &b);
        r1 = b;
        y += 2;

        left = _mm_srli_si128::<2>(left);
        pixels = _mm_shuffle_epi8(_mm_or_si128(left, load_fintra_u8x4(&r1)), pixel_order1);
        let (a, b) = filter_4x2_vals_sse4_1(pixels, &taps);
        write_row(y, &a);
        write_row(y + 1, &b);
        r1 = b;
        y += 2;
    }

    if height > 4 {
        left = _mm_slli_si128::<6>(_mm_srli_si128::<8>(left));
        pixels = _mm_shuffle_epi8(_mm_or_si128(left, load_fintra_u8x4(&r1)), pixel_order1);
        let (a, b) = filter_4x2_vals_sse4_1(pixels, &taps);
        write_row(y, &a);
        write_row(y + 1, &b);
        r1 = b;
        y += 2;

        left = _mm_srli_si128::<2>(left);
        pixels = _mm_shuffle_epi8(_mm_or_si128(left, load_fintra_u8x4(&r1)), pixel_order1);
        let (a, b) = filter_4x2_vals_sse4_1(pixels, &taps);
        write_row(y, &a);
        write_row(y + 1, &b);
    }
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn filter_intra_predictor_safe_sse4_1(
    above_ext: &[u8],
    left_s: &[u8],
    mode: usize,
    width: usize,
    height: usize,
    mut write_row: impl FnMut(usize, &[u8]),
) {
    if width == 4 {
        filter_4xh_safe(above_ext, left_s, mode, height, write_row);
        return;
    }

    let taps = [
        load_filter_taps_pair(mode, 0),
        load_filter_taps_pair(mode, 2),
        load_filter_taps_pair(mode, 4),
        load_filter_taps_pair(mode, 6),
    ];

    let pixel_order1 = _mm_set1_epi64x(0x0F09080403020100);
    let pixel_order2 = _mm_set1_epi64x(0x0F0A090302010008);

    let mut cur = [[0u8; 32]; 4];
    let mut prev_row = [0u8; 32];

    // Row band y = 0..4, leftmost 4x4 block.
    let mut pixels = load_fintra_u8x8(&above_ext[0..8]);
    let mut left = _mm_slli_si128::<8>(load_fintra_u8x4(&left_s[0..4]));
    pixels = _mm_shuffle_epi8(_mm_or_si128(pixels, left), pixel_order1);
    let (r0, r1) = filter_4x2_vals_sse4_1(pixels, &taps);
    cur[0][0..4].copy_from_slice(&r0);
    cur[1][0..4].copy_from_slice(&r1);

    left = _mm_srli_si128::<1>(left);
    pixels = _mm_shuffle_epi8(_mm_or_si128(load_fintra_u8x4(&cur[1][0..4]), left), pixel_order2);
    let (r2, r3) = filter_4x2_vals_sse4_1(pixels, &taps);
    cur[2][0..4].copy_from_slice(&r2);
    cur[3][0..4].copy_from_slice(&r3);

    let mut x = 4usize;
    while x < width {
        pixels = load_fintra_u8x4(&above_ext[x..x + 4]);
        pixels = _mm_insert_epi8::<4>(pixels, above_ext[x + 4] as i8 as i32);
        pixels = _mm_insert_epi8::<5>(pixels, cur[0][x - 1] as i8 as i32);
        pixels = _mm_insert_epi8::<6>(pixels, cur[1][x - 1] as i8 as i32);
        pixels = _mm_shuffle_epi32::<DUPLICATE_FIRST_HALF>(pixels);
        let (r0, r1) = filter_4x2_vals_sse4_1(pixels, &taps);
        cur[0][x..x + 4].copy_from_slice(&r0);
        cur[1][x..x + 4].copy_from_slice(&r1);

        pixels = load_fintra_u8x4(&cur[1][x - 1..x + 3]);
        pixels = _mm_insert_epi8::<4>(pixels, cur[1][x + 3] as i8 as i32);
        pixels = _mm_insert_epi8::<5>(pixels, cur[2][x - 1] as i8 as i32);
        pixels = _mm_insert_epi8::<6>(pixels, cur[3][x - 1] as i8 as i32);
        pixels = _mm_shuffle_epi32::<DUPLICATE_FIRST_HALF>(pixels);
        let (r2, r3) = filter_4x2_vals_sse4_1(pixels, &taps);
        cur[2][x..x + 4].copy_from_slice(&r2);
        cur[3][x..x + 4].copy_from_slice(&r3);
        x += 4;
    }

    for r in 0..4usize {
        write_row(r, &cur[r][..width]);
    }
    prev_row[..width].copy_from_slice(&cur[3][..width]);

    let mut y = 4usize;
    while y < height {
        pixels = load_fintra_u8x4(&prev_row[0..4]);
        left = _mm_slli_si128::<8>(load_fintra_u8x4(&left_s[y - 1..y + 3]));
        left = _mm_insert_epi8::<12>(left, left_s[y + 3] as i8 as i32);
        pixels = _mm_shuffle_epi8(_mm_or_si128(pixels, left), pixel_order2);
        let (r0, r1) = filter_4x2_vals_sse4_1(pixels, &taps);
        cur[0][0..4].copy_from_slice(&r0);
        cur[1][0..4].copy_from_slice(&r1);

        left = _mm_srli_si128::<2>(left);
        pixels = _mm_shuffle_epi8(_mm_or_si128(load_fintra_u8x4(&cur[1][0..4]), left), pixel_order2);
        let (r2, r3) = filter_4x2_vals_sse4_1(pixels, &taps);
        cur[2][0..4].copy_from_slice(&r2);
        cur[3][0..4].copy_from_slice(&r3);

        let mut x = 4usize;
        while x < width {
            pixels = load_fintra_u8x4(&prev_row[x - 1..x + 3]);
            pixels = _mm_insert_epi8::<4>(pixels, prev_row[x + 3] as i8 as i32);
            pixels = _mm_insert_epi8::<5>(pixels, cur[0][x - 1] as i8 as i32);
            pixels = _mm_insert_epi8::<6>(pixels, cur[1][x - 1] as i8 as i32);
            pixels = _mm_shuffle_epi32::<DUPLICATE_FIRST_HALF>(pixels);
            let (r0, r1) = filter_4x2_vals_sse4_1(pixels, &taps);
            cur[0][x..x + 4].copy_from_slice(&r0);
            cur[1][x..x + 4].copy_from_slice(&r1);

            pixels = load_fintra_u8x4(&cur[1][x - 1..x + 3]);
            pixels = _mm_insert_epi8::<4>(pixels, cur[1][x + 3] as i8 as i32);
            pixels = _mm_insert_epi8::<5>(pixels, cur[2][x - 1] as i8 as i32);
            pixels = _mm_insert_epi8::<6>(pixels, cur[3][x - 1] as i8 as i32);
            pixels = _mm_shuffle_epi32::<DUPLICATE_FIRST_HALF>(pixels);
            let (r2, r3) = filter_4x2_vals_sse4_1(pixels, &taps);
            cur[2][x..x + 4].copy_from_slice(&r2);
            cur[3][x..x + 4].copy_from_slice(&r3);
            x += 4;
        }

        for r in 0..4usize {
            write_row(y + r, &cur[r][..width]);
        }
        prev_row[..width].copy_from_slice(&cur[3][..width]);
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
    // `above` is initialized for `-1..bw`, `left` is initialized for `0..bh`, and `dst` has `bh`
    // writable rows of `bw` `u8` samples at `stride` not overlapping `above` or `left`.
    let bw = tx_size_wide[tx_size as usize] as usize;
    let bh = tx_size_high[tx_size as usize] as usize;
    let above_ext = core::slice::from_raw_parts(above.offset(-1), bw + 1);
    let left_s = core::slice::from_raw_parts(left, bh);
    filter_intra_predictor_safe_sse4_1(above_ext, left_s, mode as usize, bw, bh, |row, data| {
        core::ptr::copy_nonoverlapping(data.as_ptr(), dst.offset(row as isize * stride), data.len());
    });
}
