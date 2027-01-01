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

// Translated by hand from upstream/aom/av1/common/x86/intra_edge_sse4.c
// (ADR 0056, ADR 0058). Upstream compiles this file with -msse4.1.
//
// Translation notes:
// - The C local `in` is a Rust keyword and is spelled `in_`.
// - Small constant lookup tables are stored as `const` arrays and loaded via
//   value-based SSE4.1 intrinsics (`set_i8x16` / `set_i16x8`).
// - `(char)` / `int` arguments to `_mm_set1_epi8` and `_mm_set1_epi16` are
//   cast to `i8` / `i16`, the parameter types of the intrinsics, which keeps
//   the low 8 / 16 bits as the C conversions do.
// - The CONFIG_AV1_HIGHBITDEPTH half is kept: the translated configuration
//   enables high bit depth.
use core::arch::x86_64::*;

#[inline]
#[target_feature(enable = "sse4.1")]
fn set_i8x16(a: &[i8; 16]) -> __m128i {
    _mm_setr_epi8(
        a[0], a[1], a[2], a[3], a[4], a[5], a[6], a[7], a[8], a[9], a[10], a[11], a[12], a[13],
        a[14], a[15],
    )
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn set_i16x8(a: &[i16; 8]) -> __m128i {
    _mm_setr_epi16(a[0], a[1], a[2], a[3], a[4], a[5], a[6], a[7])
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn filter_edge_3tap_u8_step(
    in0: __m128i,
    out0: __m128i,
    n_out: i32,
    coef0: __m128i,
    shuf0: __m128i,
    shuf1: __m128i,
    iden: __m128i,
) -> __m128i {
    let d0 = _mm_maddubs_epi16(_mm_shuffle_epi8(in0, shuf0), coef0);
    let d1 = _mm_maddubs_epi16(_mm_shuffle_epi8(in0, shuf1), coef0);
    let mut d = _mm_hadd_epi16(d0, d1);
    d = _mm_srai_epi16::<4>(_mm_add_epi16(d, _mm_set1_epi16(8)));
    d = _mm_packus_epi16(d, d);
    let mask = _mm_cmpgt_epi8(_mm_set1_epi8(n_out as i8), iden);
    _mm_blendv_epi8(out0, d, mask)
}

#[inline]
#[target_feature(enable = "sse4.1")]
#[allow(clippy::too_many_arguments)]
fn filter_edge_5tap_u8_step(
    in0: __m128i,
    out0: __m128i,
    n_out: i32,
    coef0: __m128i,
    shuf_a: __m128i,
    shuf_b: __m128i,
    shuf_c: __m128i,
    shuf_d: __m128i,
    iden: __m128i,
) -> __m128i {
    let d0 = _mm_maddubs_epi16(_mm_shuffle_epi8(in0, shuf_a), coef0);
    let d1 = _mm_maddubs_epi16(_mm_shuffle_epi8(in0, shuf_b), coef0);
    let d2 = _mm_maddubs_epi16(_mm_shuffle_epi8(in0, shuf_c), coef0);
    let d3 = _mm_maddubs_epi16(_mm_shuffle_epi8(in0, shuf_d), coef0);
    let mut d = _mm_hadd_epi16(_mm_hadd_epi16(d0, d1), _mm_hadd_epi16(d2, d3));
    d = _mm_srai_epi16::<4>(_mm_add_epi16(d, _mm_set1_epi16(8)));
    d = _mm_packus_epi16(d, d);
    let mask = _mm_cmpgt_epi8(_mm_set1_epi8(n_out as i8), iden);
    _mm_blendv_epi8(out0, d, mask)
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn filter_intra_edge_core_sse4_1(
    sz: i32,
    strength: i32,
    mut read_u8: impl FnMut(isize) -> u8,
    mut write_u8: impl FnMut(isize, u8),
    mut load16: impl FnMut(isize) -> __m128i,
    mut store16: impl FnMut(isize, __m128i),
    mut store8: impl FnMut(isize, __m128i),
) {
    if strength == 0 {
        return;
    }

    #[rustfmt::skip]
    static KERN: [[i8; 16]; 3] = [
        [ 4, 8, 4, 0, 4, 8, 4, 0, 4, 8, 4, 0, 4, 8, 4, 0 ],
        [ 5, 6, 5, 0, 5, 6, 5, 0, 5, 6, 5, 0, 5, 6, 5, 0 ],
        [ 2, 4, 4, 4, 2, 0, 0, 0, 2, 4, 4, 4, 2, 0, 0, 0 ],
    ];
    #[rustfmt::skip]
    static V_CONST: [[i8; 16]; 4] = [
        [ 0, 1, 2, 3, 1, 2, 3, 4, 2, 3, 4, 5, 3, 4, 5, 6 ],
        [ 4, 5, 6, 7, 5, 6, 7, 8, 6, 7, 8, 9, 7, 8, 9, 10 ],
        [ 0, 1, 2, 3, 4, 5, 6, 7, 1, 2, 3, 4, 5, 6, 7, 8 ],
        [ 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15 ],
    ];

    write_u8(-1, read_u8(0));
    let last = _mm_set1_epi8(read_u8((sz - 1) as isize) as i8);
    store16(sz as isize, last);

    let mut in_off: isize = if strength == 3 { -1 } else { 0 };
    let mut out_off: isize = 1;
    let mut len = sz - 1;

    let coef0 = set_i8x16(&KERN[(strength - 1) as usize]);
    let iden = set_i8x16(&V_CONST[3]);
    let mut in0 = load16(in_off);
    if strength < 3 {
        let shuf0 = set_i8x16(&V_CONST[0]);
        let shuf1 = set_i8x16(&V_CONST[1]);
        while len > 0 {
            let n_out = len.min(8);
            let out0 = load16(out_off);
            let res = filter_edge_3tap_u8_step(in0, out0, n_out, coef0, shuf0, shuf1, iden);
            store8(out_off, res);
            let in1 = load16(in_off + 16);
            in0 = _mm_alignr_epi8::<8>(in1, in0);
            in_off += 8;
            out_off += 8;
            len -= n_out;
        }
    } else {
        let two = _mm_set1_epi8(2);
        let shuf_a = set_i8x16(&V_CONST[2]);
        let shuf_b = _mm_add_epi8(shuf_a, two);
        let shuf_c = _mm_add_epi8(shuf_b, two);
        let shuf_d = _mm_add_epi8(shuf_c, two);
        while len > 0 {
            let n_out = len.min(8);
            let out0 = load16(out_off);
            let res = filter_edge_5tap_u8_step(
                in0, out0, n_out, coef0, shuf_a, shuf_b, shuf_c, shuf_d, iden,
            );
            store8(out_off, res);
            let in1 = load16(in_off + 16);
            in0 = _mm_alignr_epi8::<8>(in1, in0);
            in_off += 8;
            out_off += 8;
            len -= n_out;
        }
    }
}

#[target_feature(enable = "sse4.1")]
pub unsafe extern "C-unwind" fn av1_filter_intra_edge_sse4_1(p: *mut u8, sz: i32, strength: i32) {
    // SAFETY: caller guarantees `sz >= 1`, `strength` in `0..=3`, and `p` sits in an intra-edge
    // buffer with initialized readable/writable padding from `p[-1]` through `p[sz + 16]` (and
    // 16 readable bytes beyond the final 8-byte step of the filter window).
    filter_intra_edge_core_sse4_1(
        sz,
        strength,
        |off| *p.offset(off),
        |off, v| *p.offset(off) = v,
        |off| _mm_lddqu_si128(p.offset(off) as *const __m128i),
        |off, v| _mm_storeu_si128(p.offset(off) as *mut __m128i, v),
        |off, v| _mm_storel_epi64(p.offset(off) as *mut __m128i, v),
    );
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn upsample_edge_u8_step(
    in0: __m128i,
    in16: __m128i,
    coef0: __m128i,
    shuf0: __m128i,
    shuf1: __m128i,
) -> (__m128i, __m128i) {
    let in8 = _mm_alignr_epi8::<8>(in16, in0);
    let d0 = _mm_maddubs_epi16(_mm_shuffle_epi8(in0, shuf0), coef0);
    let d1 = _mm_maddubs_epi16(_mm_shuffle_epi8(in0, shuf1), coef0);
    let d2 = _mm_maddubs_epi16(_mm_shuffle_epi8(in8, shuf0), coef0);
    let d3 = _mm_maddubs_epi16(_mm_shuffle_epi8(in8, shuf1), coef0);
    let eight = _mm_set1_epi16(8);
    let d0 = _mm_srai_epi16::<4>(_mm_add_epi16(_mm_hadd_epi16(d0, d1), eight));
    let d2 = _mm_srai_epi16::<4>(_mm_add_epi16(_mm_hadd_epi16(d2, d3), eight));
    let packed = _mm_packus_epi16(d0, d2);
    let in1 = _mm_alignr_epi8::<1>(in16, in0);
    (
        _mm_unpacklo_epi8(in1, packed),
        _mm_unpackhi_epi8(in1, packed),
    )
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn upsample_intra_edge_core_sse4_1(
    sz: i32,
    mut read_u8: impl FnMut(isize) -> u8,
    mut write_u8: impl FnMut(isize, u8),
    mut load16: impl FnMut(isize) -> __m128i,
    mut store16: impl FnMut(isize, __m128i),
) {
    debug_assert!(sz <= 24);
    #[rustfmt::skip]
    static KERNEL: [i8; 16] = [ -1, 9, 9, -1, -1, 9, 9, -1, -1, 9, 9, -1, -1, 9, 9, -1 ];
    #[rustfmt::skip]
    static V_CONST: [[i8; 16]; 2] = [
        [ 0, 1, 2, 3, 1, 2, 3, 4, 2, 3, 4, 5, 3, 4, 5, 6 ],
        [ 4, 5, 6, 7, 5, 6, 7, 8, 6, 7, 8, 9, 7, 8, 9, 10 ],
    ];

    write_u8(-2, read_u8(-1));
    write_u8(sz as isize, read_u8((sz - 1) as isize));

    let mut out_off: isize = -2;
    let mut n = sz + 1;

    let mut in0 = load16(-2);
    let mut in16 = load16(14);
    let coef0 = set_i8x16(&KERNEL);
    let shuf0 = set_i8x16(&V_CONST[0]);
    let shuf1 = set_i8x16(&V_CONST[1]);

    while n > 0 {
        let (out0, out1) = upsample_edge_u8_step(in0, in16, coef0, shuf0, shuf1);
        store16(out_off, out0);
        store16(out_off + 16, out1);
        in0 = in16;
        in16 = _mm_setzero_si128();
        out_off += 32;
        n -= 16;
    }
}

#[target_feature(enable = "sse4.1")]
pub unsafe extern "C-unwind" fn av1_upsample_intra_edge_sse4_1(p: *mut u8, sz: i32) {
    // SAFETY: caller guarantees `1 <= sz <= 24` and `p` sits in an intra-edge buffer with
    // initialized readable/writable padding from `p[-2]` through `p[62]` (32 input bytes read
    // starting at `p[-2]`, up to 64 output bytes written starting at `p[-2]`).
    upsample_intra_edge_core_sse4_1(
        sz,
        |off| *p.offset(off),
        |off, v| *p.offset(off) = v,
        |off| _mm_lddqu_si128(p.offset(off) as *const __m128i),
        |off, v| _mm_storeu_si128(p.offset(off) as *mut __m128i, v),
    );
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn highbd_filter_edge_3tap_step(
    in0: __m128i,
    in8: __m128i,
    out0: __m128i,
    n_out: i32,
    coef0: __m128i,
    iden: __m128i,
) -> __m128i {
    let in1 = _mm_alignr_epi8::<2>(in8, in0);
    let in2 = _mm_alignr_epi8::<4>(in8, in0);
    let in02 = _mm_add_epi16(in0, in2);
    let d0 = _mm_mullo_epi16(_mm_unpacklo_epi16(in02, in1), coef0);
    let d1 = _mm_mullo_epi16(_mm_unpackhi_epi16(in02, in1), coef0);
    let d = _mm_srli_epi16::<4>(_mm_add_epi16(_mm_hadd_epi16(d0, d1), _mm_set1_epi16(8)));
    let mask = _mm_cmpgt_epi16(_mm_set1_epi16(n_out as i16), iden);
    _mm_blendv_epi8(out0, d, mask)
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn highbd_filter_edge_5tap_step(
    in0: __m128i,
    in8: __m128i,
    out0: __m128i,
    n_out: i32,
    coef0: __m128i,
    iden: __m128i,
) -> __m128i {
    let in1 = _mm_alignr_epi8::<2>(in8, in0);
    let in2 = _mm_alignr_epi8::<4>(in8, in0);
    let in3 = _mm_alignr_epi8::<6>(in8, in0);
    let in4 = _mm_alignr_epi8::<8>(in8, in0);
    let in04 = _mm_add_epi16(in0, in4);
    let in123 = _mm_add_epi16(_mm_add_epi16(in1, in2), in3);
    let d0 = _mm_mullo_epi16(_mm_unpacklo_epi16(in04, in123), coef0);
    let d1 = _mm_mullo_epi16(_mm_unpackhi_epi16(in04, in123), coef0);
    let d = _mm_srli_epi16::<4>(_mm_add_epi16(_mm_hadd_epi16(d0, d1), _mm_set1_epi16(8)));
    let mask = _mm_cmpgt_epi16(_mm_set1_epi16(n_out as i16), iden);
    _mm_blendv_epi8(out0, d, mask)
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn highbd_filter_intra_edge_core_sse4_1(
    sz: i32,
    strength: i32,
    mut read_u16: impl FnMut(isize) -> u16,
    mut write_u16: impl FnMut(isize, u16),
    mut load16: impl FnMut(isize) -> __m128i,
    mut store16: impl FnMut(isize, __m128i),
) {
    if strength == 0 {
        return;
    }

    #[rustfmt::skip]
    static KERN: [[i16; 8]; 3] = [
        [ 4, 8, 4, 8, 4, 8, 4, 8 ],
        [ 5, 6, 5, 6, 5, 6, 5, 6 ],
        [ 2, 4, 2, 4, 2, 4, 2, 4 ],
    ];
    static V_CONST: [i16; 8] = [0, 1, 2, 3, 4, 5, 6, 7];

    write_u16(-1, read_u16(0));
    let last = _mm_set1_epi16(read_u16((sz - 1) as isize) as i16);
    store16(sz as isize, last);

    let mut in_off: isize = if strength == 3 { -1 } else { 0 };
    let mut out_off: isize = 1;
    let mut len = sz - 1;

    let coef0 = set_i16x8(&KERN[(strength - 1) as usize]);
    let iden = set_i16x8(&V_CONST);
    let mut in0 = load16(in_off);
    let mut in8 = load16(in_off + 8);
    while len > 0 {
        let n_out = len.min(8);
        let out0 = load16(out_off);
        let res = if strength < 3 {
            highbd_filter_edge_3tap_step(in0, in8, out0, n_out, coef0, iden)
        } else {
            highbd_filter_edge_5tap_step(in0, in8, out0, n_out, coef0, iden)
        };
        store16(out_off, res);
        in_off += 8;
        in0 = in8;
        in8 = load16(in_off + 8);
        out_off += 8;
        len -= n_out;
    }
}

#[target_feature(enable = "sse4.1")]
pub unsafe extern "C-unwind" fn av1_highbd_filter_intra_edge_sse4_1(
    p: *mut u16,
    sz: i32,
    strength: i32,
) {
    // SAFETY: caller guarantees `sz >= 1`, `strength` in `0..=3`, and `p` sits in an intra-edge
    // `u16` buffer with initialized readable/writable padding from `p[-1]` through `p[sz + 8]`
    // (and 8 readable `u16` elements beyond the final 8-sample step).
    highbd_filter_intra_edge_core_sse4_1(
        sz,
        strength,
        |off| *p.offset(off),
        |off, v| *p.offset(off) = v,
        |off| _mm_lddqu_si128(p.offset(off) as *const __m128i),
        |off, v| _mm_storeu_si128(p.offset(off) as *mut __m128i, v),
    );
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn highbd_upsample_edge_step(
    in0: __m128i,
    in8: __m128i,
    coef0: __m128i,
    max0: __m128i,
) -> (__m128i, __m128i) {
    let in1 = _mm_alignr_epi8::<2>(in8, in0);
    let in2 = _mm_alignr_epi8::<4>(in8, in0);
    let in3 = _mm_alignr_epi8::<6>(in8, in0);
    let sum0 = _mm_add_epi16(in0, in3);
    let sum1 = _mm_add_epi16(in1, in2);
    let eight = _mm_set1_epi32(8);
    let d0 = _mm_srai_epi32::<4>(_mm_add_epi32(
        _mm_madd_epi16(_mm_unpacklo_epi16(sum0, sum1), coef0),
        eight,
    ));
    let d1 = _mm_srai_epi32::<4>(_mm_add_epi32(
        _mm_madd_epi16(_mm_unpackhi_epi16(sum0, sum1), coef0),
        eight,
    ));
    let d = _mm_min_epi16(_mm_packus_epi32(d0, d1), max0);
    (_mm_unpacklo_epi16(in1, d), _mm_unpackhi_epi16(in1, d))
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn highbd_upsample_intra_edge_core_sse4_1(
    sz: i32,
    bd: i32,
    mut read_u16: impl FnMut(isize) -> u16,
    mut write_u16: impl FnMut(isize, u16),
    mut load16: impl FnMut(isize) -> __m128i,
    mut store16: impl FnMut(isize, __m128i),
) {
    debug_assert!(sz <= 24);
    static KERNEL: [i16; 8] = [-1, 9, -1, 9, -1, 9, -1, 9];

    write_u16(-2, read_u16(-1));
    write_u16(sz as isize, read_u16((sz - 1) as isize));

    let mut out_off: isize = -2;
    let mut n = sz + 1;

    let mut in0 = load16(-2);
    let mut in8 = load16(6);
    let mut in16 = load16(14);
    let mut in24 = load16(22);
    let coef0 = set_i16x8(&KERNEL);
    let max0 = _mm_set1_epi16(((1 << bd) - 1) as i16);

    while n > 0 {
        let (out0, out1) = highbd_upsample_edge_step(in0, in8, coef0, max0);
        store16(out_off, out0);
        store16(out_off + 8, out1);
        in0 = in8;
        in8 = in16;
        in16 = in24;
        in24 = _mm_setzero_si128();
        out_off += 16;
        n -= 8;
    }
}

#[target_feature(enable = "sse4.1")]
pub unsafe extern "C-unwind" fn av1_highbd_upsample_intra_edge_sse4_1(
    p: *mut u16,
    sz: i32,
    bd: i32,
) {
    // SAFETY: caller guarantees `1 <= sz <= 24` and `p` sits in an intra-edge `u16` buffer with
    // initialized readable/writable padding from `p[-2]` through `p[62]` (32 `u16` inputs read
    // starting at `p[-2]`, up to 64 `u16` outputs written starting at `p[-2]`).
    highbd_upsample_intra_edge_core_sse4_1(
        sz,
        bd,
        |off| *p.offset(off),
        |off, v| *p.offset(off) = v,
        |off| _mm_lddqu_si128(p.offset(off) as *const __m128i),
        |off, v| _mm_storeu_si128(p.offset(off) as *mut __m128i, v),
    );
}
