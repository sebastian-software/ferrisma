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
// - Store helpers take `dst: *mut u16` directly and index rows by `stride`.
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
// Safe loop cores and narrow store helpers

#[inline]
#[target_feature(enable = "sse2")]
fn store_rows_core<const W: usize>(
    rows: &[__m128i],
    mut store4: impl FnMut(isize, __m128i),
    mut store8: impl FnMut(isize, usize, __m128i),
) {
    for (r, &row) in rows.iter().enumerate() {
        if W == 4 {
            store4(r as isize, row);
        } else {
            for v in 0..(W / 8) {
                store8(r as isize, v * 8, row);
            }
        }
    }
}

#[inline]
#[target_feature(enable = "sse2")]
unsafe fn store_rows_sse2<const W: usize>(dst: *mut u16, stride: isize, rows: &[__m128i]) {
    // SAFETY: caller guarantees `dst` has `rows.len()` writable rows of `W` `u16` samples at
    // `stride`, 16-byte aligned per row when `W >= 8`.
    store_rows_core::<W>(
        rows,
        |r, v| _mm_storel_epi64(dst.offset(r * stride) as *mut __m128i, v),
        |r, c, v| _mm_store_si128(dst.offset(r * stride).add(c) as *mut __m128i, v),
    );
}

#[inline]
#[target_feature(enable = "sse2")]
fn store_fill_core<const W: usize>(
    height: usize,
    val: __m128i,
    mut store4: impl FnMut(isize, __m128i),
    mut store8: impl FnMut(isize, usize, __m128i),
) {
    for r in 0..height {
        if W == 4 {
            store4(r as isize, val);
        } else {
            for v in 0..(W / 8) {
                store8(r as isize, v * 8, val);
            }
        }
    }
}

#[inline]
#[target_feature(enable = "sse2")]
unsafe fn store_fill_sse2<const W: usize>(
    dst: *mut u16,
    stride: isize,
    height: usize,
    val: __m128i,
) {
    // SAFETY: caller guarantees `dst` has `height` writable rows of `W` `u16` samples at
    // `stride`, 16-byte aligned per row when `W >= 8`.
    store_fill_core::<W>(
        height,
        val,
        |r, v| _mm_storel_epi64(dst.offset(r * stride) as *mut __m128i, v),
        |r, c, v| _mm_store_si128(dst.offset(r * stride).add(c) as *mut __m128i, v),
    );
}

#[inline]
#[target_feature(enable = "sse2")]
fn store_v_8n_core<const VECS: usize>(
    height: usize,
    row: &[__m128i; VECS],
    mut store: impl FnMut(isize, usize, __m128i),
) {
    for r in 0..height {
        for (v, &vec) in row.iter().enumerate() {
            store(r as isize, v * 8, vec);
        }
    }
}

#[inline]
#[target_feature(enable = "sse2")]
unsafe fn store_v_8n<const VECS: usize>(
    dst: *mut u16,
    stride: isize,
    height: usize,
    row: &[__m128i; VECS],
) {
    // SAFETY: caller guarantees `dst` has `height` 16-byte-aligned writable rows of `8 * VECS`
    // `u16` samples at `stride`.
    store_v_8n_core::<VECS>(height, row, |r, c, v| {
        _mm_store_si128(dst.offset(r * stride).add(c) as *mut __m128i, v);
    });
}

#[inline]
#[target_feature(enable = "sse2")]
fn h_pred_bands_sse2<const BANDS: usize, const STEP: usize>(mut emit_band: impl FnMut(usize)) {
    for band in 0..BANDS {
        emit_band(band * STEP);
    }
}

#[inline]
#[target_feature(enable = "sse2")]
fn load_v_row_8n<const VECS: usize>(above: &[u16]) -> [__m128i; VECS] {
    core::array::from_fn(|v| load_u16x8(above[v * 8..v * 8 + 8].try_into().unwrap()))
}

// -----------------------------------------------------------------------------
// H_PRED

macro_rules! highbd_h_predictor_sse2 {
    ($name:ident, w4, $h:literal) => {
        #[target_feature(enable = "sse2")]
        pub unsafe extern "C-unwind" fn $name(
            dst: *mut u16,
            stride: isize,
            _above: *const u16,
            left: *const u16,
            _bd: i32,
        ) {
            // SAFETY: caller guarantees `left` points to `$h` initialized `u16` and `dst` has
            // `$h` writable rows of 4 `u16` at `stride`.
            h_pred_bands_sse2::<{ $h / 4 }, 4>(|off| {
                store_rows_sse2::<4>(
                    dst.offset(off as isize * stride),
                    stride,
                    &h_rows_4_lo(&*(left.add(off) as *const [u16; 4])),
                );
            });
        }
    };
    ($name:ident, w8_4) => {
        #[target_feature(enable = "sse2")]
        pub unsafe extern "C-unwind" fn $name(
            dst: *mut u16,
            stride: isize,
            _above: *const u16,
            left: *const u16,
            _bd: i32,
        ) {
            // SAFETY: caller guarantees `left` points to 4 initialized `u16` and `dst` has 4
            // 16-byte-aligned writable rows of 8 `u16` at `stride`.
            store_rows_sse2::<8>(dst, stride, &h_rows_4_wide(&*(left as *const [u16; 4])));
        }
    };
    ($name:ident, w8n, $w:literal, $h:literal) => {
        #[target_feature(enable = "sse2")]
        pub unsafe extern "C-unwind" fn $name(
            dst: *mut u16,
            stride: isize,
            _above: *const u16,
            left: *const u16,
            _bd: i32,
        ) {
            // SAFETY: caller guarantees `left` points to `$h` initialized `u16` and `dst` has
            // `$h` 16-byte-aligned writable rows of `$w` `u16` at `stride`.
            h_pred_bands_sse2::<{ $h / 8 }, 8>(|off| {
                store_rows_sse2::<$w>(
                    dst.offset(off as isize * stride),
                    stride,
                    &h_rows_8_wide(&*(left.add(off) as *const [u16; 8])),
                );
            });
        }
    };
}

highbd_h_predictor_sse2!(aom_highbd_h_predictor_4x4_sse2, w4, 4);
highbd_h_predictor_sse2!(aom_highbd_h_predictor_4x8_sse2, w4, 8);
highbd_h_predictor_sse2!(aom_highbd_h_predictor_8x4_sse2, w8_4);
highbd_h_predictor_sse2!(aom_highbd_h_predictor_8x8_sse2, w8n, 8, 8);
highbd_h_predictor_sse2!(aom_highbd_h_predictor_8x16_sse2, w8n, 8, 16);
highbd_h_predictor_sse2!(aom_highbd_h_predictor_16x8_sse2, w8n, 16, 8);
highbd_h_predictor_sse2!(aom_highbd_h_predictor_16x16_sse2, w8n, 16, 16);
highbd_h_predictor_sse2!(aom_highbd_h_predictor_16x32_sse2, w8n, 16, 32);
highbd_h_predictor_sse2!(aom_highbd_h_predictor_32x16_sse2, w8n, 32, 16);
highbd_h_predictor_sse2!(aom_highbd_h_predictor_32x32_sse2, w8n, 32, 32);

// -----------------------------------------------------------------------------
// DC_TOP, DC_LEFT, DC_128

macro_rules! highbd_dc_left_predictor_sse2 {
    ($name:ident, $w:literal, $h:literal, $avg:ident) => {
        #[target_feature(enable = "sse2")]
        pub unsafe extern "C-unwind" fn $name(
            dst: *mut u16,
            stride: isize,
            _above: *const u16,
            left: *const u16,
            _bd: i32,
        ) {
            // SAFETY: caller guarantees `left` points to `$h` initialized `u16` and `dst` has
            // `$h` writable rows of `$w` `u16` at `stride` (16-byte aligned when `$w >= 8`).
            store_fill_sse2::<$w>(dst, stride, $h, $avg(&*(left as *const [u16; $h])));
        }
    };
}

macro_rules! highbd_dc_top_predictor_sse2 {
    ($name:ident, $w:literal, $h:literal, $avg:ident) => {
        #[target_feature(enable = "sse2")]
        pub unsafe extern "C-unwind" fn $name(
            dst: *mut u16,
            stride: isize,
            above: *const u16,
            _left: *const u16,
            _bd: i32,
        ) {
            // SAFETY: caller guarantees `above` points to `$w` initialized `u16` and `dst` has
            // `$h` writable rows of `$w` `u16` at `stride` (16-byte aligned when `$w >= 8`).
            store_fill_sse2::<$w>(dst, stride, $h, $avg(&*(above as *const [u16; $w])));
        }
    };
}

macro_rules! highbd_dc_128_predictor_sse2 {
    ($name:ident, $w:literal, $h:literal) => {
        #[target_feature(enable = "sse2")]
        pub unsafe extern "C-unwind" fn $name(
            dst: *mut u16,
            stride: isize,
            _above: *const u16,
            _left: *const u16,
            bd: i32,
        ) {
            // SAFETY: caller guarantees `dst` has `$h` writable rows of `$w` `u16` at `stride`
            // (16-byte aligned when `$w >= 8`).
            store_fill_sse2::<$w>(dst, stride, $h, dc_128_vec(bd));
        }
    };
}

highbd_dc_left_predictor_sse2!(aom_highbd_dc_left_predictor_4x4_sse2, 4, 4, dc_avg_4);
highbd_dc_top_predictor_sse2!(aom_highbd_dc_top_predictor_4x4_sse2, 4, 4, dc_avg_4);
highbd_dc_128_predictor_sse2!(aom_highbd_dc_128_predictor_4x4_sse2, 4, 4);
highbd_dc_left_predictor_sse2!(aom_highbd_dc_left_predictor_4x8_sse2, 4, 8, dc_avg_8);
highbd_dc_top_predictor_sse2!(aom_highbd_dc_top_predictor_4x8_sse2, 4, 8, dc_avg_4);
highbd_dc_128_predictor_sse2!(aom_highbd_dc_128_predictor_4x8_sse2, 4, 8);

highbd_dc_top_predictor_sse2!(aom_highbd_dc_top_predictor_8x4_sse2, 8, 4, dc_avg_8);
highbd_dc_top_predictor_sse2!(aom_highbd_dc_top_predictor_8x8_sse2, 8, 8, dc_avg_8);
highbd_dc_top_predictor_sse2!(aom_highbd_dc_top_predictor_8x16_sse2, 8, 16, dc_avg_8);
highbd_dc_left_predictor_sse2!(aom_highbd_dc_left_predictor_8x4_sse2, 8, 4, dc_avg_4);
highbd_dc_left_predictor_sse2!(aom_highbd_dc_left_predictor_8x8_sse2, 8, 8, dc_avg_8);
highbd_dc_left_predictor_sse2!(aom_highbd_dc_left_predictor_8x16_sse2, 8, 16, dc_avg_16);
highbd_dc_128_predictor_sse2!(aom_highbd_dc_128_predictor_8x4_sse2, 8, 4);
highbd_dc_128_predictor_sse2!(aom_highbd_dc_128_predictor_8x8_sse2, 8, 8);
highbd_dc_128_predictor_sse2!(aom_highbd_dc_128_predictor_8x16_sse2, 8, 16);

highbd_dc_left_predictor_sse2!(aom_highbd_dc_left_predictor_16x8_sse2, 16, 8, dc_avg_8);
highbd_dc_left_predictor_sse2!(aom_highbd_dc_left_predictor_16x16_sse2, 16, 16, dc_avg_16);
highbd_dc_left_predictor_sse2!(aom_highbd_dc_left_predictor_16x32_sse2, 16, 32, dc_avg_32);
highbd_dc_top_predictor_sse2!(aom_highbd_dc_top_predictor_16x8_sse2, 16, 8, dc_avg_16);
highbd_dc_top_predictor_sse2!(aom_highbd_dc_top_predictor_16x16_sse2, 16, 16, dc_avg_16);
highbd_dc_top_predictor_sse2!(aom_highbd_dc_top_predictor_16x32_sse2, 16, 32, dc_avg_16);
highbd_dc_128_predictor_sse2!(aom_highbd_dc_128_predictor_16x8_sse2, 16, 8);
highbd_dc_128_predictor_sse2!(aom_highbd_dc_128_predictor_16x16_sse2, 16, 16);
highbd_dc_128_predictor_sse2!(aom_highbd_dc_128_predictor_16x32_sse2, 16, 32);

highbd_dc_left_predictor_sse2!(aom_highbd_dc_left_predictor_32x16_sse2, 32, 16, dc_avg_16);
highbd_dc_left_predictor_sse2!(aom_highbd_dc_left_predictor_32x32_sse2, 32, 32, dc_avg_32);
highbd_dc_top_predictor_sse2!(aom_highbd_dc_top_predictor_32x16_sse2, 32, 16, dc_avg_32);
highbd_dc_128_predictor_sse2!(aom_highbd_dc_128_predictor_32x16_sse2, 32, 16);
highbd_dc_top_predictor_sse2!(aom_highbd_dc_top_predictor_32x32_sse2, 32, 32, dc_avg_32);
highbd_dc_128_predictor_sse2!(aom_highbd_dc_128_predictor_32x32_sse2, 32, 32);

// -----------------------------------------------------------------------------
// V_PRED

macro_rules! highbd_v_predictor_sse2 {
    ($name:ident, w4, $h:literal) => {
        #[target_feature(enable = "sse2")]
        pub unsafe extern "C-unwind" fn $name(
            dst: *mut u16,
            stride: isize,
            above: *const u16,
            _left: *const u16,
            _bd: i32,
        ) {
            // SAFETY: caller guarantees `above` points to 4 initialized `u16` and `dst` has
            // `$h` writable rows of 4 `u16` at `stride`.
            store_fill_sse2::<4>(dst, stride, $h, load_u16x4(&*(above as *const [u16; 4])));
        }
    };
    ($name:ident, w8n, $vecs:literal, $h:literal) => {
        #[target_feature(enable = "sse2")]
        pub unsafe extern "C-unwind" fn $name(
            dst: *mut u16,
            stride: isize,
            above: *const u16,
            _left: *const u16,
            _bd: i32,
        ) {
            // SAFETY: caller guarantees `above` points to `8 * $vecs` initialized `u16` and
            // `dst` has `$h` 16-byte-aligned writable rows of `8 * $vecs` `u16` at `stride`.
            let row = load_v_row_8n::<$vecs>(core::slice::from_raw_parts(above, $vecs * 8));
            store_v_8n(dst, stride, $h, &row);
        }
    };
}

highbd_v_predictor_sse2!(aom_highbd_v_predictor_4x8_sse2, w4, 8);
highbd_v_predictor_sse2!(aom_highbd_v_predictor_8x4_sse2, w8n, 1, 4);
highbd_v_predictor_sse2!(aom_highbd_v_predictor_8x16_sse2, w8n, 1, 16);
highbd_v_predictor_sse2!(aom_highbd_v_predictor_16x8_sse2, w8n, 2, 8);
highbd_v_predictor_sse2!(aom_highbd_v_predictor_16x32_sse2, w8n, 2, 32);
highbd_v_predictor_sse2!(aom_highbd_v_predictor_32x16_sse2, w8n, 4, 16);

// -----------------------------------------------------------------------------
// DC_PRED

macro_rules! highbd_dc_rect_predictor_sse2 {
    ($name:ident, tall, $w:literal, $h:literal, $rect:ident) => {
        #[target_feature(enable = "sse2")]
        pub unsafe extern "C-unwind" fn $name(
            dst: *mut u16,
            stride: isize,
            above: *const u16,
            left: *const u16,
            _bd: i32,
        ) {
            // SAFETY: caller guarantees `above` points to `$w` initialized `u16`, `left` points
            // to `$h` initialized `u16`, and `dst` has `$h` writable rows of `$w` `u16` at
            // `stride` (16-byte aligned when `$w >= 8`).
            let row = $rect(&*(above as *const [u16; $w]), &*(left as *const [u16; $h]));
            store_fill_sse2::<$w>(dst, stride, $h, row);
        }
    };
    ($name:ident, wide, $w:literal, $h:literal, $rect:ident) => {
        #[target_feature(enable = "sse2")]
        pub unsafe extern "C-unwind" fn $name(
            dst: *mut u16,
            stride: isize,
            above: *const u16,
            left: *const u16,
            _bd: i32,
        ) {
            // SAFETY: caller guarantees `above` points to `$w` initialized `u16`, `left` points
            // to `$h` initialized `u16`, and `dst` has `$h` 16-byte-aligned writable rows of
            // `$w` `u16` at `stride`.
            let row = $rect(&*(left as *const [u16; $h]), &*(above as *const [u16; $w]));
            store_fill_sse2::<$w>(dst, stride, $h, row);
        }
    };
}

highbd_dc_rect_predictor_sse2!(aom_highbd_dc_predictor_4x8_sse2, tall, 4, 8, dc_rect_4_8);
highbd_dc_rect_predictor_sse2!(aom_highbd_dc_predictor_8x4_sse2, wide, 8, 4, dc_rect_4_8);
highbd_dc_rect_predictor_sse2!(aom_highbd_dc_predictor_8x16_sse2, tall, 8, 16, dc_rect_8_16);
highbd_dc_rect_predictor_sse2!(aom_highbd_dc_predictor_16x8_sse2, wide, 16, 8, dc_rect_8_16);
highbd_dc_rect_predictor_sse2!(aom_highbd_dc_predictor_16x32_sse2, tall, 16, 32, dc_rect_16_32);
highbd_dc_rect_predictor_sse2!(aom_highbd_dc_predictor_32x16_sse2, wide, 32, 16, dc_rect_16_32);
