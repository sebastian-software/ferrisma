/*
 * Copyright (c) 2017, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

// Translated by hand from upstream/aom/aom_dsp/x86/highbd_intrapred_sse2.c
// (ADR 0056, ADR 0058). Upstream compiles this file with -msse2.
//
// The file defines the H predictors for every size up to 32x32, the DC_TOP,
// DC_LEFT and DC_128 predictors for the same sizes, and the rectangular V and
// DC predictors. The square V and DC predictors (4x4, 8x8, 16x16, 32x32) live
// only in highbd_intrapred_asm_sse2.asm and are not translated (ADR 0058).
//
// Translation notes:
// - `(void)x;` becomes `let _ = x;`.
// - `uint16_t **dst` parameters of the store helpers become `*mut *mut u16`.
// - `(int16_t)` arguments of `_mm_set1_epi16` become `as i16`.
use core::arch::x86_64::*;

// -----------------------------------------------------------------------------
// Safe SSE2 helpers

#[inline]
#[target_feature(enable = "sse2")]
fn load_u16x4(s: &[u16; 4]) -> __m128i {
    _mm_setr_epi16(s[0] as i16, s[1] as i16, s[2] as i16, s[3] as i16, 0, 0, 0, 0)
}

#[inline]
#[target_feature(enable = "sse2")]
fn load_u16x8(s: &[u16; 8]) -> __m128i {
    _mm_setr_epi16(
        s[0] as i16,
        s[1] as i16,
        s[2] as i16,
        s[3] as i16,
        s[4] as i16,
        s[5] as i16,
        s[6] as i16,
        s[7] as i16,
    )
}

#[inline]
#[target_feature(enable = "sse2")]
fn h_rows_4_lo(left: &[u16; 4]) -> [__m128i; 4] {
    let v = load_u16x4(left);
    [
        _mm_shufflelo_epi16::<0x0>(v),
        _mm_shufflelo_epi16::<0x55>(v),
        _mm_shufflelo_epi16::<0xaa>(v),
        _mm_shufflelo_epi16::<0xff>(v),
    ]
}

#[inline]
#[target_feature(enable = "sse2")]
fn h_rows_4_wide(left: &[u16; 4]) -> [__m128i; 4] {
    let r = h_rows_4_lo(left);
    [
        _mm_unpacklo_epi64(r[0], r[0]),
        _mm_unpacklo_epi64(r[1], r[1]),
        _mm_unpacklo_epi64(r[2], r[2]),
        _mm_unpacklo_epi64(r[3], r[3]),
    ]
}

#[inline]
#[target_feature(enable = "sse2")]
fn h_rows_8_wide(left: &[u16; 8]) -> [__m128i; 8] {
    let v = load_u16x8(left);
    let r0 = _mm_shufflelo_epi16::<0x0>(v);
    let r1 = _mm_shufflelo_epi16::<0x55>(v);
    let r2 = _mm_shufflelo_epi16::<0xaa>(v);
    let r3 = _mm_shufflelo_epi16::<0xff>(v);
    let r4 = _mm_shufflehi_epi16::<0x0>(v);
    let r5 = _mm_shufflehi_epi16::<0x55>(v);
    let r6 = _mm_shufflehi_epi16::<0xaa>(v);
    let r7 = _mm_shufflehi_epi16::<0xff>(v);
    [
        _mm_unpacklo_epi64(r0, r0),
        _mm_unpacklo_epi64(r1, r1),
        _mm_unpacklo_epi64(r2, r2),
        _mm_unpacklo_epi64(r3, r3),
        _mm_unpackhi_epi64(r4, r4),
        _mm_unpackhi_epi64(r5, r5),
        _mm_unpackhi_epi64(r6, r6),
        _mm_unpackhi_epi64(r7, r7),
    ]
}

#[inline]
#[target_feature(enable = "sse2")]
fn dc_sum_4_arr(r: &[u16; 4]) -> __m128i {
    let dcba = load_u16x4(r);
    let xxdc = _mm_shufflelo_epi16::<0xe>(dcba);
    let a = _mm_add_epi16(dcba, xxdc);
    _mm_add_epi16(a, _mm_shufflelo_epi16::<0x1>(a))
}

#[inline]
#[target_feature(enable = "sse2")]
fn dc_sum_8_arr(r: &[u16; 8]) -> __m128i {
    let ref_u16 = load_u16x8(r);
    let dcba = _mm_add_epi16(ref_u16, _mm_srli_si128::<8>(ref_u16));
    let xxdc = _mm_shufflelo_epi16::<0xe>(dcba);
    let a = _mm_add_epi16(dcba, xxdc);
    _mm_add_epi16(a, _mm_shufflelo_epi16::<0x1>(a))
}

#[inline]
#[target_feature(enable = "sse2")]
fn dc_sum_16_arr(r: &[u16; 16]) -> __m128i {
    let lo = dc_sum_8_arr(r[0..8].try_into().unwrap());
    let hi = dc_sum_8_arr(r[8..16].try_into().unwrap());
    _mm_add_epi16(lo, hi)
}

#[inline]
#[target_feature(enable = "sse2")]
fn dc_sum_32_arr(r: &[u16; 32]) -> __m128i {
    let zero = _mm_setzero_si128();
    let sum_a = dc_sum_16_arr(r[0..16].try_into().unwrap());
    let sum_b = dc_sum_16_arr(r[16..32].try_into().unwrap());
    _mm_add_epi32(_mm_unpacklo_epi16(sum_a, zero), _mm_unpacklo_epi16(sum_b, zero))
}

#[inline]
#[target_feature(enable = "sse2")]
fn splat_low_u16(dc: __m128i) -> __m128i {
    let lo = _mm_shufflelo_epi16::<0>(dc);
    _mm_unpacklo_epi64(lo, lo)
}

#[inline]
#[target_feature(enable = "sse2")]
fn dc_avg_4(r: &[u16; 4]) -> __m128i {
    splat_low_u16(_mm_srli_epi16::<2>(_mm_add_epi16(dc_sum_4_arr(r), _mm_cvtsi32_si128(2))))
}

#[inline]
#[target_feature(enable = "sse2")]
fn dc_avg_8(r: &[u16; 8]) -> __m128i {
    splat_low_u16(_mm_srli_epi16::<3>(_mm_add_epi16(dc_sum_8_arr(r), _mm_cvtsi32_si128(4))))
}

#[inline]
#[target_feature(enable = "sse2")]
fn dc_avg_16(r: &[u16; 16]) -> __m128i {
    splat_low_u16(_mm_srli_epi16::<4>(_mm_add_epi16(dc_sum_16_arr(r), _mm_cvtsi32_si128(8))))
}

#[inline]
#[target_feature(enable = "sse2")]
fn dc_avg_32(r: &[u16; 32]) -> __m128i {
    splat_low_u16(_mm_srli_epi32::<5>(_mm_add_epi32(dc_sum_32_arr(r), _mm_cvtsi32_si128(16))))
}

#[inline]
#[target_feature(enable = "sse2")]
fn dc_128_vec(bd: i32) -> __m128i {
    splat_low_u16(_mm_cvtsi32_si128(1 << (bd - 1)))
}

#[inline]
#[target_feature(enable = "sse2")]
fn dc_rect_4_8(a: &[u16; 4], b: &[u16; 8]) -> __m128i {
    let sum = _mm_add_epi16(dc_sum_4_arr(a), dc_sum_8_arr(b));
    let sum32 = ((_mm_cvtsi128_si32(sum) as u32 >> 16) + 6) / 12;
    _mm_set1_epi16(sum32 as i16)
}

#[inline]
#[target_feature(enable = "sse2")]
fn dc_rect_8_16(a: &[u16; 8], b: &[u16; 16]) -> __m128i {
    let zero = _mm_setzero_si128();
    let sum = _mm_add_epi32(
        _mm_unpacklo_epi16(dc_sum_8_arr(a), zero),
        _mm_unpacklo_epi16(dc_sum_16_arr(b), zero),
    );
    let sum32 = (_mm_cvtsi128_si32(sum) as u32 + 12) / 24;
    _mm_set1_epi16(sum32 as i16)
}

#[inline]
#[target_feature(enable = "sse2")]
fn dc_rect_16_32(a: &[u16; 16], b: &[u16; 32]) -> __m128i {
    let zero = _mm_setzero_si128();
    let sum = _mm_add_epi32(
        _mm_unpacklo_epi16(dc_sum_16_arr(a), zero),
        dc_sum_32_arr(b),
    );
    let sum32 = (_mm_cvtsi128_si32(sum) as u32 + 24) / 48;
    _mm_set1_epi16(sum32 as i16)
}

// -----------------------------------------------------------------------------
// Narrow store helpers

#[inline]
#[target_feature(enable = "sse2")]
unsafe fn store_rows_4(mut dst: *mut u16, stride: isize, rows: &[__m128i]) {
    // SAFETY: caller guarantees `dst` has `rows.len()` writable rows of 4 `u16` at `stride`.
    for &row in rows {
        _mm_storel_epi64(dst as *mut __m128i, row);
        dst = dst.offset(stride);
    }
}

#[inline]
#[target_feature(enable = "sse2")]
unsafe fn store_fill_4(mut dst: *mut u16, stride: isize, height: usize, val: __m128i) {
    // SAFETY: caller guarantees `dst` has `height` writable rows of 4 `u16` at `stride`.
    for _ in 0..height {
        _mm_storel_epi64(dst as *mut __m128i, val);
        dst = dst.offset(stride);
    }
}

#[inline]
#[target_feature(enable = "sse2")]
unsafe fn store_rows_8n<const VECS: usize>(mut dst: *mut u16, stride: isize, rows: &[__m128i]) {
    // SAFETY: caller guarantees `dst` has `rows.len()` 16-byte-aligned writable rows of
    // `8 * VECS` `u16` samples at `stride`.
    for &row in rows {
        for v in 0..VECS {
            _mm_store_si128(dst.add(v * 8) as *mut __m128i, row);
        }
        dst = dst.offset(stride);
    }
}

#[inline]
#[target_feature(enable = "sse2")]
unsafe fn store_fill_8n<const VECS: usize>(
    mut dst: *mut u16,
    stride: isize,
    height: usize,
    val: __m128i,
) {
    // SAFETY: caller guarantees `dst` has `height` 16-byte-aligned writable rows of `8 * VECS`
    // `u16` samples at `stride`.
    for _ in 0..height {
        for v in 0..VECS {
            _mm_store_si128(dst.add(v * 8) as *mut __m128i, val);
        }
        dst = dst.offset(stride);
    }
}

#[inline]
#[target_feature(enable = "sse2")]
unsafe fn store_v_8n<const VECS: usize>(
    mut dst: *mut u16,
    stride: isize,
    height: usize,
    row: &[__m128i; VECS],
) {
    // SAFETY: caller guarantees `dst` has `height` 16-byte-aligned writable rows of `8 * VECS`
    // `u16` samples at `stride`.
    for _ in 0..height {
        for (v, &vec) in row.iter().enumerate() {
            _mm_store_si128(dst.add(v * 8) as *mut __m128i, vec);
        }
        dst = dst.offset(stride);
    }
}

// -----------------------------------------------------------------------------
// H_PRED

#[target_feature(enable = "sse2")]
pub unsafe extern "C-unwind" fn aom_highbd_h_predictor_4x4_sse2(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    // SAFETY: caller guarantees `left` points to 4 initialized `u16` and `dst` has 4 writable rows
    // of 4 `u16` at `stride`.
    store_rows_4(dst, stride, &h_rows_4_lo(&*(left as *const [u16; 4])));
}

#[target_feature(enable = "sse2")]
pub unsafe extern "C-unwind" fn aom_highbd_h_predictor_4x8_sse2(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    // SAFETY: caller guarantees `left` points to 8 initialized `u16` and `dst` has 8 writable rows
    // of 4 `u16` at `stride`.
    store_rows_4(dst, stride, &h_rows_4_lo(&*(left as *const [u16; 4])));
    store_rows_4(dst.offset(stride << 2), stride, &h_rows_4_lo(&*(left.add(4) as *const [u16; 4])));
}

#[target_feature(enable = "sse2")]
pub unsafe extern "C-unwind" fn aom_highbd_h_predictor_8x4_sse2(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    // SAFETY: caller guarantees `left` points to 4 initialized `u16` and `dst` has 4
    // 16-byte-aligned writable rows of 8 `u16` at `stride`.
    store_rows_8n::<1>(dst, stride, &h_rows_4_wide(&*(left as *const [u16; 4])));
}

#[target_feature(enable = "sse2")]
pub unsafe extern "C-unwind" fn aom_highbd_h_predictor_8x8_sse2(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    // SAFETY: caller guarantees `left` points to 8 initialized `u16` and `dst` has 8
    // 16-byte-aligned writable rows of 8 `u16` at `stride`.
    store_rows_8n::<1>(dst, stride, &h_rows_8_wide(&*(left as *const [u16; 8])));
}

#[target_feature(enable = "sse2")]
pub unsafe extern "C-unwind" fn aom_highbd_h_predictor_8x16_sse2(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    // SAFETY: caller guarantees `left` points to 16 initialized `u16` and `dst` has 16
    // 16-byte-aligned writable rows of 8 `u16` at `stride`.
    store_rows_8n::<1>(dst, stride, &h_rows_8_wide(&*(left as *const [u16; 8])));
    store_rows_8n::<1>(
        dst.offset(stride << 3),
        stride,
        &h_rows_8_wide(&*(left.add(8) as *const [u16; 8])),
    );
}

#[target_feature(enable = "sse2")]
pub unsafe extern "C-unwind" fn aom_highbd_h_predictor_16x8_sse2(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    // SAFETY: caller guarantees `left` points to 8 initialized `u16` and `dst` has 8
    // 16-byte-aligned writable rows of 16 `u16` at `stride`.
    store_rows_8n::<2>(dst, stride, &h_rows_8_wide(&*(left as *const [u16; 8])));
}

#[target_feature(enable = "sse2")]
pub unsafe extern "C-unwind" fn aom_highbd_h_predictor_16x16_sse2(
    mut dst: *mut u16,
    stride: isize,
    _above: *const u16,
    mut left: *const u16,
    _bd: i32,
) {
    // SAFETY: caller guarantees `left` points to 16 initialized `u16` and `dst` has 16
    // 16-byte-aligned writable rows of 16 `u16` at `stride`.
    for _ in 0..2 {
        store_rows_8n::<2>(dst, stride, &h_rows_8_wide(&*(left as *const [u16; 8])));
        dst = dst.offset(stride << 3);
        left = left.add(8);
    }
}

#[target_feature(enable = "sse2")]
pub unsafe extern "C-unwind" fn aom_highbd_h_predictor_16x32_sse2(
    mut dst: *mut u16,
    stride: isize,
    _above: *const u16,
    mut left: *const u16,
    _bd: i32,
) {
    // SAFETY: caller guarantees `left` points to 32 initialized `u16` and `dst` has 32
    // 16-byte-aligned writable rows of 16 `u16` at `stride`.
    for _ in 0..4 {
        store_rows_8n::<2>(dst, stride, &h_rows_8_wide(&*(left as *const [u16; 8])));
        dst = dst.offset(stride << 3);
        left = left.add(8);
    }
}

#[target_feature(enable = "sse2")]
pub unsafe extern "C-unwind" fn aom_highbd_h_predictor_32x16_sse2(
    mut dst: *mut u16,
    stride: isize,
    _above: *const u16,
    mut left: *const u16,
    _bd: i32,
) {
    // SAFETY: caller guarantees `left` points to 16 initialized `u16` and `dst` has 16
    // 16-byte-aligned writable rows of 32 `u16` at `stride`.
    for _ in 0..2 {
        store_rows_8n::<4>(dst, stride, &h_rows_8_wide(&*(left as *const [u16; 8])));
        dst = dst.offset(stride << 3);
        left = left.add(8);
    }
}

#[target_feature(enable = "sse2")]
pub unsafe extern "C-unwind" fn aom_highbd_h_predictor_32x32_sse2(
    mut dst: *mut u16,
    stride: isize,
    _above: *const u16,
    mut left: *const u16,
    _bd: i32,
) {
    // SAFETY: caller guarantees `left` points to 32 initialized `u16` and `dst` has 32
    // 16-byte-aligned writable rows of 32 `u16` at `stride`.
    for _ in 0..4 {
        store_rows_8n::<4>(dst, stride, &h_rows_8_wide(&*(left as *const [u16; 8])));
        dst = dst.offset(stride << 3);
        left = left.add(8);
    }
}

// -----------------------------------------------------------------------------
// DC_TOP, DC_LEFT, DC_128

#[target_feature(enable = "sse2")]
pub unsafe extern "C-unwind" fn aom_highbd_dc_left_predictor_4x4_sse2(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    // SAFETY: caller guarantees `left` points to 4 initialized `u16` and `dst` has 4 writable rows
    // of 4 `u16` at `stride`.
    store_fill_4(dst, stride, 4, dc_avg_4(&*(left as *const [u16; 4])));
}

#[target_feature(enable = "sse2")]
pub unsafe extern "C-unwind" fn aom_highbd_dc_top_predictor_4x4_sse2(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    _left: *const u16,
    _bd: i32,
) {
    // SAFETY: caller guarantees `above` points to 4 initialized `u16` and `dst` has 4 writable
    // rows of 4 `u16` at `stride`.
    store_fill_4(dst, stride, 4, dc_avg_4(&*(above as *const [u16; 4])));
}

#[target_feature(enable = "sse2")]
pub unsafe extern "C-unwind" fn aom_highbd_dc_128_predictor_4x4_sse2(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    _left: *const u16,
    bd: i32,
) {
    // SAFETY: caller guarantees `dst` has 4 writable rows of 4 `u16` at `stride`.
    store_fill_4(dst, stride, 4, dc_128_vec(bd));
}

#[target_feature(enable = "sse2")]
pub unsafe extern "C-unwind" fn aom_highbd_dc_left_predictor_4x8_sse2(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    // SAFETY: caller guarantees `left` points to 8 initialized `u16` and `dst` has 8 writable rows
    // of 4 `u16` at `stride`.
    store_fill_4(dst, stride, 8, dc_avg_8(&*(left as *const [u16; 8])));
}

#[target_feature(enable = "sse2")]
pub unsafe extern "C-unwind" fn aom_highbd_dc_top_predictor_4x8_sse2(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    _left: *const u16,
    _bd: i32,
) {
    // SAFETY: caller guarantees `above` points to 4 initialized `u16` and `dst` has 8 writable
    // rows of 4 `u16` at `stride`.
    store_fill_4(dst, stride, 8, dc_avg_4(&*(above as *const [u16; 4])));
}

#[target_feature(enable = "sse2")]
pub unsafe extern "C-unwind" fn aom_highbd_dc_128_predictor_4x8_sse2(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    _left: *const u16,
    bd: i32,
) {
    // SAFETY: caller guarantees `dst` has 8 writable rows of 4 `u16` at `stride`.
    store_fill_4(dst, stride, 8, dc_128_vec(bd));
}

#[target_feature(enable = "sse2")]
pub unsafe extern "C-unwind" fn aom_highbd_dc_top_predictor_8x4_sse2(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    _left: *const u16,
    _bd: i32,
) {
    // SAFETY: caller guarantees `above` points to 8 initialized `u16` and `dst` has 4
    // 16-byte-aligned writable rows of 8 `u16` at `stride`.
    store_fill_8n::<1>(dst, stride, 4, dc_avg_8(&*(above as *const [u16; 8])));
}

#[target_feature(enable = "sse2")]
pub unsafe extern "C-unwind" fn aom_highbd_dc_top_predictor_8x8_sse2(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    _left: *const u16,
    _bd: i32,
) {
    // SAFETY: caller guarantees `above` points to 8 initialized `u16` and `dst` has 8
    // 16-byte-aligned writable rows of 8 `u16` at `stride`.
    store_fill_8n::<1>(dst, stride, 8, dc_avg_8(&*(above as *const [u16; 8])));
}

#[target_feature(enable = "sse2")]
pub unsafe extern "C-unwind" fn aom_highbd_dc_top_predictor_8x16_sse2(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    _left: *const u16,
    _bd: i32,
) {
    // SAFETY: caller guarantees `above` points to 8 initialized `u16` and `dst` has 16
    // 16-byte-aligned writable rows of 8 `u16` at `stride`.
    store_fill_8n::<1>(dst, stride, 16, dc_avg_8(&*(above as *const [u16; 8])));
}

#[target_feature(enable = "sse2")]
pub unsafe extern "C-unwind" fn aom_highbd_dc_left_predictor_8x4_sse2(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    // SAFETY: caller guarantees `left` points to 4 initialized `u16` and `dst` has 4
    // 16-byte-aligned writable rows of 8 `u16` at `stride`.
    store_fill_8n::<1>(dst, stride, 4, dc_avg_4(&*(left as *const [u16; 4])));
}

#[target_feature(enable = "sse2")]
pub unsafe extern "C-unwind" fn aom_highbd_dc_left_predictor_8x8_sse2(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    // SAFETY: caller guarantees `left` points to 8 initialized `u16` and `dst` has 8
    // 16-byte-aligned writable rows of 8 `u16` at `stride`.
    store_fill_8n::<1>(dst, stride, 8, dc_avg_8(&*(left as *const [u16; 8])));
}

#[target_feature(enable = "sse2")]
pub unsafe extern "C-unwind" fn aom_highbd_dc_left_predictor_8x16_sse2(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    // SAFETY: caller guarantees `left` points to 16 initialized `u16` and `dst` has 16
    // 16-byte-aligned writable rows of 8 `u16` at `stride`.
    store_fill_8n::<1>(dst, stride, 16, dc_avg_16(&*(left as *const [u16; 16])));
}

#[target_feature(enable = "sse2")]
pub unsafe extern "C-unwind" fn aom_highbd_dc_128_predictor_8x4_sse2(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    _left: *const u16,
    bd: i32,
) {
    // SAFETY: caller guarantees `dst` has 4 16-byte-aligned writable rows of 8 `u16` at `stride`.
    store_fill_8n::<1>(dst, stride, 4, dc_128_vec(bd));
}

#[target_feature(enable = "sse2")]
pub unsafe extern "C-unwind" fn aom_highbd_dc_128_predictor_8x8_sse2(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    _left: *const u16,
    bd: i32,
) {
    // SAFETY: caller guarantees `dst` has 8 16-byte-aligned writable rows of 8 `u16` at `stride`.
    store_fill_8n::<1>(dst, stride, 8, dc_128_vec(bd));
}

#[target_feature(enable = "sse2")]
pub unsafe extern "C-unwind" fn aom_highbd_dc_128_predictor_8x16_sse2(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    _left: *const u16,
    bd: i32,
) {
    // SAFETY: caller guarantees `dst` has 16 16-byte-aligned writable rows of 8 `u16` at `stride`.
    store_fill_8n::<1>(dst, stride, 16, dc_128_vec(bd));
}

#[target_feature(enable = "sse2")]
pub unsafe extern "C-unwind" fn aom_highbd_dc_left_predictor_16x8_sse2(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    // SAFETY: caller guarantees `left` points to 8 initialized `u16` and `dst` has 8
    // 16-byte-aligned writable rows of 16 `u16` at `stride`.
    store_fill_8n::<2>(dst, stride, 8, dc_avg_8(&*(left as *const [u16; 8])));
}

#[target_feature(enable = "sse2")]
pub unsafe extern "C-unwind" fn aom_highbd_dc_left_predictor_16x16_sse2(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    // SAFETY: caller guarantees `left` points to 16 initialized `u16` and `dst` has 16
    // 16-byte-aligned writable rows of 16 `u16` at `stride`.
    store_fill_8n::<2>(dst, stride, 16, dc_avg_16(&*(left as *const [u16; 16])));
}

#[target_feature(enable = "sse2")]
pub unsafe extern "C-unwind" fn aom_highbd_dc_left_predictor_16x32_sse2(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    // SAFETY: caller guarantees `left` points to 32 initialized `u16` and `dst` has 32
    // 16-byte-aligned writable rows of 16 `u16` at `stride`.
    store_fill_8n::<2>(dst, stride, 32, dc_avg_32(&*(left as *const [u16; 32])));
}

#[target_feature(enable = "sse2")]
pub unsafe extern "C-unwind" fn aom_highbd_dc_top_predictor_16x8_sse2(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    _left: *const u16,
    _bd: i32,
) {
    // SAFETY: caller guarantees `above` points to 16 initialized `u16` and `dst` has 8
    // 16-byte-aligned writable rows of 16 `u16` at `stride`.
    store_fill_8n::<2>(dst, stride, 8, dc_avg_16(&*(above as *const [u16; 16])));
}

#[target_feature(enable = "sse2")]
pub unsafe extern "C-unwind" fn aom_highbd_dc_top_predictor_16x16_sse2(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    _left: *const u16,
    _bd: i32,
) {
    // SAFETY: caller guarantees `above` points to 16 initialized `u16` and `dst` has 16
    // 16-byte-aligned writable rows of 16 `u16` at `stride`.
    store_fill_8n::<2>(dst, stride, 16, dc_avg_16(&*(above as *const [u16; 16])));
}

#[target_feature(enable = "sse2")]
pub unsafe extern "C-unwind" fn aom_highbd_dc_top_predictor_16x32_sse2(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    _left: *const u16,
    _bd: i32,
) {
    // SAFETY: caller guarantees `above` points to 16 initialized `u16` and `dst` has 32
    // 16-byte-aligned writable rows of 16 `u16` at `stride`.
    store_fill_8n::<2>(dst, stride, 32, dc_avg_16(&*(above as *const [u16; 16])));
}

#[target_feature(enable = "sse2")]
pub unsafe extern "C-unwind" fn aom_highbd_dc_128_predictor_16x8_sse2(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    _left: *const u16,
    bd: i32,
) {
    // SAFETY: caller guarantees `dst` has 8 16-byte-aligned writable rows of 16 `u16` at `stride`.
    store_fill_8n::<2>(dst, stride, 8, dc_128_vec(bd));
}

#[target_feature(enable = "sse2")]
pub unsafe extern "C-unwind" fn aom_highbd_dc_128_predictor_16x16_sse2(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    _left: *const u16,
    bd: i32,
) {
    // SAFETY: caller guarantees `dst` has 16 16-byte-aligned writable rows of 16 `u16` at `stride`.
    store_fill_8n::<2>(dst, stride, 16, dc_128_vec(bd));
}

#[target_feature(enable = "sse2")]
pub unsafe extern "C-unwind" fn aom_highbd_dc_128_predictor_16x32_sse2(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    _left: *const u16,
    bd: i32,
) {
    // SAFETY: caller guarantees `dst` has 32 16-byte-aligned writable rows of 16 `u16` at `stride`.
    store_fill_8n::<2>(dst, stride, 32, dc_128_vec(bd));
}

#[target_feature(enable = "sse2")]
pub unsafe extern "C-unwind" fn aom_highbd_dc_left_predictor_32x16_sse2(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    // SAFETY: caller guarantees `left` points to 16 initialized `u16` and `dst` has 16
    // 16-byte-aligned writable rows of 32 `u16` at `stride`.
    store_fill_8n::<4>(dst, stride, 16, dc_avg_16(&*(left as *const [u16; 16])));
}

#[target_feature(enable = "sse2")]
pub unsafe extern "C-unwind" fn aom_highbd_dc_left_predictor_32x32_sse2(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    // SAFETY: caller guarantees `left` points to 32 initialized `u16` and `dst` has 32
    // 16-byte-aligned writable rows of 32 `u16` at `stride`.
    store_fill_8n::<4>(dst, stride, 32, dc_avg_32(&*(left as *const [u16; 32])));
}

#[target_feature(enable = "sse2")]
pub unsafe extern "C-unwind" fn aom_highbd_dc_top_predictor_32x16_sse2(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    _left: *const u16,
    _bd: i32,
) {
    // SAFETY: caller guarantees `above` points to 32 initialized `u16` and `dst` has 16
    // 16-byte-aligned writable rows of 32 `u16` at `stride`.
    store_fill_8n::<4>(dst, stride, 16, dc_avg_32(&*(above as *const [u16; 32])));
}

#[target_feature(enable = "sse2")]
pub unsafe extern "C-unwind" fn aom_highbd_dc_128_predictor_32x16_sse2(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    _left: *const u16,
    bd: i32,
) {
    // SAFETY: caller guarantees `dst` has 16 16-byte-aligned writable rows of 32 `u16` at `stride`.
    store_fill_8n::<4>(dst, stride, 16, dc_128_vec(bd));
}

#[target_feature(enable = "sse2")]
pub unsafe extern "C-unwind" fn aom_highbd_dc_top_predictor_32x32_sse2(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    _left: *const u16,
    _bd: i32,
) {
    // SAFETY: caller guarantees `above` points to 32 initialized `u16` and `dst` has 32
    // 16-byte-aligned writable rows of 32 `u16` at `stride`.
    store_fill_8n::<4>(dst, stride, 32, dc_avg_32(&*(above as *const [u16; 32])));
}

#[target_feature(enable = "sse2")]
pub unsafe extern "C-unwind" fn aom_highbd_dc_128_predictor_32x32_sse2(
    dst: *mut u16,
    stride: isize,
    _above: *const u16,
    _left: *const u16,
    bd: i32,
) {
    // SAFETY: caller guarantees `dst` has 32 16-byte-aligned writable rows of 32 `u16` at `stride`.
    store_fill_8n::<4>(dst, stride, 32, dc_128_vec(bd));
}

// -----------------------------------------------------------------------------
// V_PRED

#[target_feature(enable = "sse2")]
pub unsafe extern "C-unwind" fn aom_highbd_v_predictor_4x8_sse2(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    _left: *const u16,
    _bd: i32,
) {
    // SAFETY: caller guarantees `above` points to 4 initialized `u16` and `dst` has 8 writable
    // rows of 4 `u16` at `stride`.
    store_fill_4(dst, stride, 8, load_u16x4(&*(above as *const [u16; 4])));
}

#[target_feature(enable = "sse2")]
pub unsafe extern "C-unwind" fn aom_highbd_v_predictor_8x4_sse2(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    _left: *const u16,
    _bd: i32,
) {
    // SAFETY: caller guarantees `above` points to 8 initialized `u16` and `dst` has 4
    // 16-byte-aligned writable rows of 8 `u16` at `stride`.
    store_v_8n(dst, stride, 4, &[load_u16x8(&*(above as *const [u16; 8]))]);
}

#[target_feature(enable = "sse2")]
pub unsafe extern "C-unwind" fn aom_highbd_v_predictor_8x16_sse2(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    _left: *const u16,
    _bd: i32,
) {
    // SAFETY: caller guarantees `above` points to 8 initialized `u16` and `dst` has 16
    // 16-byte-aligned writable rows of 8 `u16` at `stride`.
    store_v_8n(dst, stride, 16, &[load_u16x8(&*(above as *const [u16; 8]))]);
}

#[target_feature(enable = "sse2")]
pub unsafe extern "C-unwind" fn aom_highbd_v_predictor_16x8_sse2(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    _left: *const u16,
    _bd: i32,
) {
    // SAFETY: caller guarantees `above` points to 16 initialized `u16` and `dst` has 8
    // 16-byte-aligned writable rows of 16 `u16` at `stride`.
    let row = [
        load_u16x8(&*(above as *const [u16; 8])),
        load_u16x8(&*(above.add(8) as *const [u16; 8])),
    ];
    store_v_8n(dst, stride, 8, &row);
}

#[target_feature(enable = "sse2")]
pub unsafe extern "C-unwind" fn aom_highbd_v_predictor_16x32_sse2(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    _left: *const u16,
    _bd: i32,
) {
    // SAFETY: caller guarantees `above` points to 16 initialized `u16` and `dst` has 32
    // 16-byte-aligned writable rows of 16 `u16` at `stride`.
    let row = [
        load_u16x8(&*(above as *const [u16; 8])),
        load_u16x8(&*(above.add(8) as *const [u16; 8])),
    ];
    store_v_8n(dst, stride, 32, &row);
}

#[target_feature(enable = "sse2")]
pub unsafe extern "C-unwind" fn aom_highbd_v_predictor_32x16_sse2(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    _left: *const u16,
    _bd: i32,
) {
    // SAFETY: caller guarantees `above` points to 32 initialized `u16` and `dst` has 16
    // 16-byte-aligned writable rows of 32 `u16` at `stride`.
    let row = [
        load_u16x8(&*(above as *const [u16; 8])),
        load_u16x8(&*(above.add(8) as *const [u16; 8])),
        load_u16x8(&*(above.add(16) as *const [u16; 8])),
        load_u16x8(&*(above.add(24) as *const [u16; 8])),
    ];
    store_v_8n(dst, stride, 16, &row);
}

// -----------------------------------------------------------------------------
// DC_PRED

#[target_feature(enable = "sse2")]
pub unsafe extern "C-unwind" fn aom_highbd_dc_predictor_4x8_sse2(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    // SAFETY: caller guarantees `above` points to 4 initialized `u16`, `left` points to 8
    // initialized `u16`, and `dst` has 8 writable rows of 4 `u16` at `stride`.
    let row = dc_rect_4_8(&*(above as *const [u16; 4]), &*(left as *const [u16; 8]));
    store_fill_4(dst, stride, 8, row);
}

#[target_feature(enable = "sse2")]
pub unsafe extern "C-unwind" fn aom_highbd_dc_predictor_8x4_sse2(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    // SAFETY: caller guarantees `above` points to 8 initialized `u16`, `left` points to 4
    // initialized `u16`, and `dst` has 4 16-byte-aligned writable rows of 8 `u16` at `stride`.
    let row = dc_rect_4_8(&*(left as *const [u16; 4]), &*(above as *const [u16; 8]));
    store_fill_8n::<1>(dst, stride, 4, row);
}

#[target_feature(enable = "sse2")]
pub unsafe extern "C-unwind" fn aom_highbd_dc_predictor_8x16_sse2(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    // SAFETY: caller guarantees `above` points to 8 initialized `u16`, `left` points to 16
    // initialized `u16`, and `dst` has 16 16-byte-aligned writable rows of 8 `u16` at `stride`.
    let row = dc_rect_8_16(&*(above as *const [u16; 8]), &*(left as *const [u16; 16]));
    store_fill_8n::<1>(dst, stride, 16, row);
}

#[target_feature(enable = "sse2")]
pub unsafe extern "C-unwind" fn aom_highbd_dc_predictor_16x8_sse2(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    // SAFETY: caller guarantees `above` points to 16 initialized `u16`, `left` points to 8
    // initialized `u16`, and `dst` has 8 16-byte-aligned writable rows of 16 `u16` at `stride`.
    let row = dc_rect_8_16(&*(left as *const [u16; 8]), &*(above as *const [u16; 16]));
    store_fill_8n::<2>(dst, stride, 8, row);
}

#[target_feature(enable = "sse2")]
pub unsafe extern "C-unwind" fn aom_highbd_dc_predictor_16x32_sse2(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    // SAFETY: caller guarantees `above` points to 16 initialized `u16`, `left` points to 32
    // initialized `u16`, and `dst` has 32 16-byte-aligned writable rows of 16 `u16` at `stride`.
    let row = dc_rect_16_32(&*(above as *const [u16; 16]), &*(left as *const [u16; 32]));
    store_fill_8n::<2>(dst, stride, 32, row);
}

#[target_feature(enable = "sse2")]
pub unsafe extern "C-unwind" fn aom_highbd_dc_predictor_32x16_sse2(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    // SAFETY: caller guarantees `above` points to 32 initialized `u16`, `left` points to 16
    // initialized `u16`, and `dst` has 16 16-byte-aligned writable rows of 32 `u16` at `stride`.
    let row = dc_rect_16_32(&*(left as *const [u16; 16]), &*(above as *const [u16; 32]));
    store_fill_8n::<4>(dst, stride, 16, row);
}
