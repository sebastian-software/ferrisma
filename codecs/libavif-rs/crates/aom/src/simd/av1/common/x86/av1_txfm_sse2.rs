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

// Translated from upstream/aom/av1/common/x86/av1_txfm_sse2.h (ADR 0056,
// ADR 0058). Names, order, comments and intrinsic sequences follow the
// original. flip_buf_sse2 was translated by hand for the high-bitdepth
// inverse transforms; the other inline functions, which the 8-bit inverse
// transforms (av1_inv_txfm_ssse3.c, av1_inv_txfm_avx2.c) use, were
// transliterated with a typing-aware C-subset printer (not C2Rust) and
// reviewed against the C function by function, as ADR 0058 describes for the
// high-bitdepth transforms.
//
// Translation notes:
// - Every function carries `sse2`, the flag of the header's intrinsics.
// - Array parameters stay raw pointers (`out[i]` -> `*out.offset(i)`).
// - `*(const __m128i *)p` stays a dereference of an aligned `*const __m128i`,
//   as in the C (an SSE2 build requires the alignment too).
// - Shift counts that are run-time `int` values (`_mm_srai_epi32(x, cos_bit)`)
//   use the count-register intrinsics (`_mm_sra_epi32(x, _mm_cvtsi32_si128(n))`),
//   which is what GCC and Clang emit for a non-constant count.
// - The statement macros btf_16_4p_sse2 and btf_16_sse2 become macro_rules
//   with the same expansion. The C macros read `__rounding` and `cos_bit` from
//   the caller's scope; the Rust macros take them as two trailing arguments.
#![allow(
    non_snake_case,
    non_upper_case_globals,
    unused_assignments,
    unused_mut,
    unused_parens
)]
#![allow(unused_variables, dead_code, clippy::all)]

use crate::simd::aom_dsp__x86__intrapred_avx2::ptr_ops::*;
use core::arch::x86_64::*;

macro_rules! btf_16_4p_sse2 {
    ($w0:expr, $w1:expr, $in0:expr, $in1:expr, $out0:expr, $out1:expr, $rounding:expr, $cos_bit:expr) => {{
        let t0: __m128i = _mm_unpacklo_epi16($in0, $in1);
        let u0: __m128i = _mm_madd_epi16(t0, $w0);
        let v0: __m128i = _mm_madd_epi16(t0, $w1);

        let a0: __m128i = _mm_add_epi32(u0, $rounding);
        let b0: __m128i = _mm_add_epi32(v0, $rounding);

        let c0: __m128i = _mm_sra_epi32(a0, _mm_cvtsi32_si128($cos_bit as i32));
        let d0: __m128i = _mm_sra_epi32(b0, _mm_cvtsi32_si128($cos_bit as i32));

        $out0 = _mm_packs_epi32(c0, c0);
        $out1 = _mm_packs_epi32(d0, d0);
    }};
}
pub(crate) use btf_16_4p_sse2;

macro_rules! btf_16_sse2 {
    ($w0:expr, $w1:expr, $in0:expr, $in1:expr, $out0:expr, $out1:expr, $rounding:expr, $cos_bit:expr) => {{
        let t0: __m128i = _mm_unpacklo_epi16($in0, $in1);
        let t1: __m128i = _mm_unpackhi_epi16($in0, $in1);
        let u0: __m128i = _mm_madd_epi16(t0, $w0);
        let u1: __m128i = _mm_madd_epi16(t1, $w0);
        let v0: __m128i = _mm_madd_epi16(t0, $w1);
        let v1: __m128i = _mm_madd_epi16(t1, $w1);

        let a0: __m128i = _mm_add_epi32(u0, $rounding);
        let a1: __m128i = _mm_add_epi32(u1, $rounding);
        let b0: __m128i = _mm_add_epi32(v0, $rounding);
        let b1: __m128i = _mm_add_epi32(v1, $rounding);

        let c0: __m128i = _mm_sra_epi32(a0, _mm_cvtsi32_si128($cos_bit as i32));
        let c1: __m128i = _mm_sra_epi32(a1, _mm_cvtsi32_si128($cos_bit as i32));
        let d0: __m128i = _mm_sra_epi32(b0, _mm_cvtsi32_si128($cos_bit as i32));
        let d1: __m128i = _mm_sra_epi32(b1, _mm_cvtsi32_si128($cos_bit as i32));

        $out0 = _mm_packs_epi32(c0, c1);
        $out1 = _mm_packs_epi32(d0, d1);
    }};
}
pub(crate) use btf_16_sse2;

#[inline]
#[target_feature(enable = "sse2")]
pub unsafe fn flip_buf_sse2(in_: *mut __m128i, out: *mut __m128i, size: i32) {
    // SAFETY: Caller guarantees x86-64 `sse2` is available and `in_` and `out`
    // point to valid, aligned buffers of at least `size` `__m128i` vectors.
    for i in 0..size {
        *out.offset((size - i - 1) as isize) = *in_.offset(i as isize);
    }
}

#[inline]
#[target_feature(enable = "sse2")]
pub(crate) fn btf_16_w4_sse2_val(
    w0: __m128i,
    w1: __m128i,
    __rounding: __m128i,
    cos_bit: i8,
    in0: __m128i,
    in1: __m128i,
) -> (__m128i, __m128i) {
    let t0: __m128i = _mm_unpacklo_epi16(in0, in1);
    let u0: __m128i = _mm_madd_epi16(t0, w0);
    let v0: __m128i = _mm_madd_epi16(t0, w1);
    let a0: __m128i = _mm_add_epi32(u0, __rounding);
    let b0: __m128i = _mm_add_epi32(v0, __rounding);
    let c0: __m128i = _mm_sra_epi32(a0, _mm_cvtsi32_si128(cos_bit as i32));
    let d0: __m128i = _mm_sra_epi32(b0, _mm_cvtsi32_si128(cos_bit as i32));
    (_mm_packs_epi32(c0, c0), _mm_packs_epi32(d0, c0))
}

use crate::simd::aom_dsp__x86__txfm_common_sse2::pair_set_epi16;

// From av1/common/av1_txfm.h.
const NewSqrt2Bits: i32 = 12;
// 2^12 * sqrt(2)
const NewSqrt2: i32 = 5793;

#[inline]
#[target_feature(enable = "sse2")]
fn btf_16_w4_sse2_core(
    w0: __m128i,
    w1: __m128i,
    __rounding: __m128i,
    cos_bit: i8,
    in0: __m128i,
    in1: __m128i,
    out0: &mut __m128i,
    out1: &mut __m128i,
) {
    let t0: __m128i = _mm_unpacklo_epi16(in0, in1);
    let u0: __m128i = _mm_madd_epi16(t0, w0);
    let v0: __m128i = _mm_madd_epi16(t0, w1);
    let a0: __m128i = _mm_add_epi32(u0, __rounding);
    let b0: __m128i = _mm_add_epi32(v0, __rounding);
    let c0: __m128i = _mm_sra_epi32(a0, _mm_cvtsi32_si128(cos_bit as i32));
    let d0: __m128i = _mm_sra_epi32(b0, _mm_cvtsi32_si128(cos_bit as i32));
    *out0 = _mm_packs_epi32(c0, c0);
    *out1 = _mm_packs_epi32(d0, c0);
}

#[inline]
#[target_feature(enable = "sse2")]
pub unsafe fn btf_16_w4_sse2(
    w0: *const __m128i,
    w1: *const __m128i,
    __rounding: __m128i,
    cos_bit: i8,
    in0: *const __m128i,
    in1: *const __m128i,
    out0: *mut __m128i,
    out1: *mut __m128i,
) {
    // SAFETY: Caller guarantees x86-64 `sse2` is available and pointer arguments point to valid, aligned buffers: `w0` (valid `__m128i`), `w1` (valid `__m128i`), `in0` (valid `__m128i`), `in1` (valid `__m128i`), `out0` (valid `__m128i`), `out1` (valid `__m128i`).
    let (w0_v, w1_v, in0_v, in1_v) = (*w0, *w1, *in0, *in1);
    let [mut out0_v, mut out1_v] = [_mm_setzero_si128(); 2];
    btf_16_w4_sse2_core(
        w0_v,
        w1_v,
        __rounding,
        cos_bit,
        in0_v,
        in1_v,
        &mut out0_v,
        &mut out1_v,
    );
    (*out0, *out1) = (out0_v, out1_v);
}

#[inline]
#[target_feature(enable = "sse2")]
pub(crate) fn load_16bit_to_16bit_body(_op0: impl Fn(isize) -> __m128i) -> __m128i {
    return _op0(0_isize);
}

#[inline]
#[target_feature(enable = "sse2")]
pub unsafe fn load_16bit_to_16bit(a: *const i16) -> __m128i {
    // SAFETY: Caller guarantees x86-64 `sse2` is available and pointer arguments (`a`) are valid for the region and alignment accessed by `load_16bit_to_16bit`.
    return _mm_load_si128(a as *const __m128i);
}

#[inline]
#[target_feature(enable = "sse2")]
pub(crate) fn load_32bit_to_16bit_body(_op0: impl Fn(isize) -> __m128i) -> __m128i {
    let a_low: __m128i = _op0(0_isize);
    return _mm_packs_epi32(a_low, _op0(4_isize * 4_isize));
}

#[inline]
#[target_feature(enable = "sse2")]
pub unsafe fn load_32bit_to_16bit(a: *const i32) -> __m128i {
    // SAFETY: Caller guarantees x86-64 `sse2` is available and pointer arguments (`a`) are valid for the region and alignment accessed by `load_32bit_to_16bit`.
    let a_low: __m128i = _mm_load_si128(a as *const __m128i);
    return _mm_packs_epi32(a_low, *(a.offset(4) as *const __m128i));
}

#[inline]
#[target_feature(enable = "sse2")]
pub(crate) fn load_32bit_to_16bit_w4_body(_op0: impl Fn(isize) -> __m128i) -> __m128i {
    let a_low: __m128i = _op0(0_isize);
    return _mm_packs_epi32(a_low, a_low);
}

#[inline]
#[target_feature(enable = "sse2")]
pub unsafe fn load_32bit_to_16bit_w4(a: *const i32) -> __m128i {
    // SAFETY: Caller guarantees x86-64 `sse2` is available and pointer arguments (`a`) are valid for the region and alignment accessed by `load_32bit_to_16bit_w4`.
    let a_low: __m128i = _mm_load_si128(a as *const __m128i);
    return _mm_packs_epi32(a_low, a_low);
}

// Store 4 16 bit values. Sign extend the values.
#[inline]
#[target_feature(enable = "sse2")]
pub(crate) fn store_16bit_to_32bit_w4_body(a: __m128i, _op0: impl Fn(isize, __m128i)) {
    let a_lo: __m128i = _mm_unpacklo_epi16(a, a);
    let a_1: __m128i = _mm_srai_epi32::<{ 16 }>(a_lo);
    _op0(0_isize, a_1);
}

#[inline]
#[target_feature(enable = "sse2")]
pub unsafe fn store_16bit_to_32bit_w4(a: __m128i, b: *mut i32) {
    // SAFETY: Caller guarantees x86-64 `sse2` is available and pointer arguments (`b`) are valid for the region and alignment accessed by `store_16bit_to_32bit_w4`.
    store_16bit_to_32bit_w4_body(a, _wra_b(b));
}

// Store 8 16 bit values. Sign extend the values.
#[inline]
#[target_feature(enable = "sse2")]
pub(crate) fn store_16bit_to_32bit_body(a: __m128i, _op0: impl Fn(isize, __m128i)) {
    let a_lo: __m128i = _mm_unpacklo_epi16(a, a);
    let a_hi: __m128i = _mm_unpackhi_epi16(a, a);
    let a_1: __m128i = _mm_srai_epi32::<{ 16 }>(a_lo);
    let a_2: __m128i = _mm_srai_epi32::<{ 16 }>(a_hi);
    _op0(0_isize, a_1);
    _op0(4_isize * 4_isize, a_2);
}

#[inline]
#[target_feature(enable = "sse2")]
pub unsafe fn store_16bit_to_32bit(a: __m128i, b: *mut i32) {
    // SAFETY: Caller guarantees x86-64 `sse2` is available and pointer arguments (`b`) are valid for the region and alignment accessed by `store_16bit_to_32bit`.
    store_16bit_to_32bit_body(a, _wra_b(b));
}

#[inline]
#[target_feature(enable = "sse2")]
pub fn scale_round_sse2(a: __m128i, scale: i32) -> __m128i {
    let scale_rounding: __m128i = pair_set_epi16(scale, 1 << (NewSqrt2Bits - 1));
    let b: __m128i = _mm_madd_epi16(a, scale_rounding);
    return _mm_srai_epi32::<{ NewSqrt2Bits }>(b);
}

#[inline]
#[target_feature(enable = "sse2")]
pub(crate) fn store_rect_16bit_to_32bit_w4_body(a: __m128i, _op0: impl Fn(isize, __m128i)) {
    let one: __m128i = _mm_set1_epi16(1);
    let a_lo: __m128i = _mm_unpacklo_epi16(a, one);
    let b_lo: __m128i = scale_round_sse2(a_lo, NewSqrt2);
    _op0(0_isize, b_lo);
}

#[inline]
#[target_feature(enable = "sse2")]
pub unsafe fn store_rect_16bit_to_32bit_w4(a: __m128i, b: *mut i32) {
    // SAFETY: Caller guarantees x86-64 `sse2` is available and pointer arguments (`b`) are valid for the region and alignment accessed by `store_rect_16bit_to_32bit_w4`.
    store_rect_16bit_to_32bit_w4_body(a, _wra_b(b));
}

#[inline]
#[target_feature(enable = "sse2")]
pub(crate) fn store_rect_16bit_to_32bit_body(a: __m128i, _op0: impl Fn(isize, __m128i)) {
    let one: __m128i = _mm_set1_epi16(1);
    let a_lo: __m128i = _mm_unpacklo_epi16(a, one);
    let a_hi: __m128i = _mm_unpackhi_epi16(a, one);
    let b_lo: __m128i = scale_round_sse2(a_lo, NewSqrt2);
    let b_hi: __m128i = scale_round_sse2(a_hi, NewSqrt2);
    _op0(0_isize, b_lo);
    _op0(4_isize * 4_isize, b_hi);
}

#[inline]
#[target_feature(enable = "sse2")]
pub unsafe fn store_rect_16bit_to_32bit(a: __m128i, b: *mut i32) {
    // SAFETY: Caller guarantees x86-64 `sse2` is available and pointer arguments (`b`) are valid for the region and alignment accessed by `store_rect_16bit_to_32bit`.
    store_rect_16bit_to_32bit_body(a, _wra_b(b));
}

#[inline]
#[target_feature(enable = "sse2")]
pub(crate) fn load_buffer_16bit_to_16bit_w4_body(
    (stride, out_size): (i32, i32),
    _op0: impl Fn(isize) -> i64,
    _op1: impl Fn(isize, __m128i),
) {
    for i in 0..out_size {
        _op1(
            i as isize,
            _mm_cvtsi64_si128(_op0(((i * stride) as isize) * 2_isize)),
        );
    }
}

#[inline]
#[target_feature(enable = "sse2")]
pub unsafe fn load_buffer_16bit_to_16bit_w4(
    in_: *const i16,
    stride: i32,
    out: *mut __m128i,
    out_size: i32,
) {
    // SAFETY: Caller guarantees x86-64 `sse2` is available and pointer arguments (`in_`, `out`) are valid for the region and alignment accessed by `load_buffer_16bit_to_16bit_w4`.
    load_buffer_16bit_to_16bit_w4_body((stride, out_size), _rdu_b(in_), _wr(out));
}

#[inline]
#[target_feature(enable = "sse2")]
pub(crate) fn load_buffer_16bit_to_16bit_w4_flip_body(
    (stride, out_size): (i32, i32),
    _op0: impl Fn(isize) -> i64,
    _op1: impl Fn(isize, __m128i),
) {
    for i in 0..out_size {
        _op1(
            (out_size - i - 1) as isize,
            _mm_cvtsi64_si128(_op0(((i * stride) as isize) * 2_isize)),
        );
    }
}

#[inline]
#[target_feature(enable = "sse2")]
pub unsafe fn load_buffer_16bit_to_16bit_w4_flip(
    in_: *const i16,
    stride: i32,
    out: *mut __m128i,
    out_size: i32,
) {
    // SAFETY: Caller guarantees x86-64 `sse2` is available and pointer arguments (`in_`, `out`) are valid for the region and alignment accessed by `load_buffer_16bit_to_16bit_w4_flip`.
    load_buffer_16bit_to_16bit_w4_flip_body((stride, out_size), _rdu_b(in_), _wr(out));
}

#[inline]
#[target_feature(enable = "sse2")]
pub(crate) fn load_buffer_16bit_to_16bit_body(
    (stride, out_size): (i32, i32),
    _op0: impl Fn(isize) -> __m128i,
    _op1: impl Fn(isize, __m128i),
) {
    for i in 0..out_size {
        _op1(
            i as isize,
            load_16bit_to_16bit_body(|o| _op0((((i * stride) as isize) * 2_isize) + o)),
        );
    }
}

#[inline]
#[target_feature(enable = "sse2")]
pub unsafe fn load_buffer_16bit_to_16bit(
    in_: *const i16,
    stride: i32,
    out: *mut __m128i,
    out_size: i32,
) {
    // SAFETY: Caller guarantees x86-64 `sse2` is available and pointer arguments (`in_`, `out`) are valid for the region and alignment accessed by `load_buffer_16bit_to_16bit`.
    load_buffer_16bit_to_16bit_body((stride, out_size), _rda_b(in_), _wr(out));
}

#[inline]
#[target_feature(enable = "sse2")]
pub(crate) fn load_buffer_16bit_to_16bit_flip_body(
    (stride, out_size): (i32, i32),
    _op0: impl Fn(isize) -> __m128i,
    _op1: impl Fn(isize, __m128i),
) {
    for i in 0..out_size {
        _op1(
            (out_size - i - 1) as isize,
            load_16bit_to_16bit_body(|o| _op0((((i * stride) as isize) * 2_isize) + o)),
        );
    }
}

#[inline]
#[target_feature(enable = "sse2")]
pub unsafe fn load_buffer_16bit_to_16bit_flip(
    in_: *const i16,
    stride: i32,
    out: *mut __m128i,
    out_size: i32,
) {
    // SAFETY: Caller guarantees x86-64 `sse2` is available and pointer arguments (`in_`, `out`) are valid for the region and alignment accessed by `load_buffer_16bit_to_16bit_flip`.
    load_buffer_16bit_to_16bit_flip_body((stride, out_size), _rda_b(in_), _wr(out));
}

#[inline]
#[target_feature(enable = "sse2")]
pub(crate) fn load_buffer_32bit_to_16bit_body(
    (stride, out_size): (i32, i32),
    _op0: impl Fn(isize) -> __m128i,
    _op1: impl Fn(isize, __m128i),
) {
    for i in 0..out_size {
        _op1(
            i as isize,
            load_32bit_to_16bit_body(|o| _op0((((i * stride) as isize) * 4_isize) + o)),
        );
    }
}

#[inline]
#[target_feature(enable = "sse2")]
pub unsafe fn load_buffer_32bit_to_16bit(
    in_: *const i32,
    stride: i32,
    out: *mut __m128i,
    out_size: i32,
) {
    // SAFETY: Caller guarantees x86-64 `sse2` is available and pointer arguments (`in_`, `out`) are valid for the region and alignment accessed by `load_buffer_32bit_to_16bit`.
    load_buffer_32bit_to_16bit_body((stride, out_size), _rda_b(in_), _wr(out));
}

#[inline]
#[target_feature(enable = "sse2")]
pub(crate) fn load_buffer_32bit_to_16bit_w4_body(
    (stride, out_size): (i32, i32),
    _op0: impl Fn(isize) -> __m128i,
    _op1: impl Fn(isize, __m128i),
) {
    for i in 0..out_size {
        _op1(
            i as isize,
            load_32bit_to_16bit_w4_body(|o| _op0((((i * stride) as isize) * 4_isize) + o)),
        );
    }
}

#[inline]
#[target_feature(enable = "sse2")]
pub unsafe fn load_buffer_32bit_to_16bit_w4(
    in_: *const i32,
    stride: i32,
    out: *mut __m128i,
    out_size: i32,
) {
    // SAFETY: Caller guarantees x86-64 `sse2` is available and pointer arguments (`in_`, `out`) are valid for the region and alignment accessed by `load_buffer_32bit_to_16bit_w4`.
    load_buffer_32bit_to_16bit_w4_body((stride, out_size), _rda_b(in_), _wr(out));
}

#[inline]
#[target_feature(enable = "sse2")]
pub(crate) fn load_buffer_32bit_to_16bit_flip_body(
    (stride, out_size): (i32, i32),
    _op0: impl Fn(isize) -> __m128i,
    _op1: impl Fn(isize, __m128i),
) {
    for i in 0..out_size {
        _op1(
            (out_size - i - 1) as isize,
            load_32bit_to_16bit_body(|o| _op0((((i * stride) as isize) * 4_isize) + o)),
        );
    }
}

#[inline]
#[target_feature(enable = "sse2")]
pub unsafe fn load_buffer_32bit_to_16bit_flip(
    in_: *const i32,
    stride: i32,
    out: *mut __m128i,
    out_size: i32,
) {
    // SAFETY: Caller guarantees x86-64 `sse2` is available and pointer arguments (`in_`, `out`) are valid for the region and alignment accessed by `load_buffer_32bit_to_16bit_flip`.
    load_buffer_32bit_to_16bit_flip_body((stride, out_size), _rda_b(in_), _wr(out));
}

#[inline]
#[target_feature(enable = "sse2")]
pub(crate) fn store_buffer_16bit_to_32bit_w4_body(
    (stride, out_size): (i32, i32),
    _op0: impl Fn(isize) -> __m128i,
    _op1: impl Fn(isize, __m128i),
) {
    for i in 0..out_size {
        store_16bit_to_32bit_w4_body(_op0(i as isize), |o, v| {
            _op1((((i * stride) as isize) * 4_isize) + o, v)
        });
    }
}

#[inline]
#[target_feature(enable = "sse2")]
pub unsafe fn store_buffer_16bit_to_32bit_w4(
    in_: *const __m128i,
    out: *mut i32,
    stride: i32,
    out_size: i32,
) {
    // SAFETY: Caller guarantees x86-64 `sse2` is available and pointer arguments (`in_`, `out`) are valid for the region and alignment accessed by `store_buffer_16bit_to_32bit_w4`.
    store_buffer_16bit_to_32bit_w4_body((stride, out_size), _rd(in_), _wra_b(out));
}

#[inline]
#[target_feature(enable = "sse2")]
pub(crate) fn store_buffer_16bit_to_32bit_w8_body(
    (stride, out_size): (i32, i32),
    _op0: impl Fn(isize) -> __m128i,
    _op1: impl Fn(isize, __m128i),
) {
    for i in 0..out_size {
        store_16bit_to_32bit_body(_op0(i as isize), |o, v| {
            _op1((((i * stride) as isize) * 4_isize) + o, v)
        });
    }
}

#[inline]
#[target_feature(enable = "sse2")]
pub unsafe fn store_buffer_16bit_to_32bit_w8(
    in_: *const __m128i,
    out: *mut i32,
    stride: i32,
    out_size: i32,
) {
    // SAFETY: Caller guarantees x86-64 `sse2` is available and pointer arguments (`in_`, `out`) are valid for the region and alignment accessed by `store_buffer_16bit_to_32bit_w8`.
    store_buffer_16bit_to_32bit_w8_body((stride, out_size), _rd(in_), _wra_b(out));
}

#[inline]
#[target_feature(enable = "sse2")]
pub(crate) fn store_rect_buffer_16bit_to_32bit_w4_body(
    (stride, out_size): (i32, i32),
    _op0: impl Fn(isize) -> __m128i,
    _op1: impl Fn(isize, __m128i),
) {
    for i in 0..out_size {
        store_rect_16bit_to_32bit_w4_body(_op0(i as isize), |o, v| {
            _op1((((i * stride) as isize) * 4_isize) + o, v)
        });
    }
}

#[inline]
#[target_feature(enable = "sse2")]
pub unsafe fn store_rect_buffer_16bit_to_32bit_w4(
    in_: *const __m128i,
    out: *mut i32,
    stride: i32,
    out_size: i32,
) {
    // SAFETY: Caller guarantees x86-64 `sse2` is available and pointer arguments (`in_`, `out`) are valid for the region and alignment accessed by `store_rect_buffer_16bit_to_32bit_w4`.
    store_rect_buffer_16bit_to_32bit_w4_body((stride, out_size), _rd(in_), _wra_b(out));
}

#[inline]
#[target_feature(enable = "sse2")]
pub(crate) fn store_rect_buffer_16bit_to_32bit_w8_body(
    (stride, out_size): (i32, i32),
    _op0: impl Fn(isize) -> __m128i,
    _op1: impl Fn(isize, __m128i),
) {
    for i in 0..out_size {
        store_rect_16bit_to_32bit_body(_op0(i as isize), |o, v| {
            _op1((((i * stride) as isize) * 4_isize) + o, v)
        });
    }
}

#[inline]
#[target_feature(enable = "sse2")]
pub unsafe fn store_rect_buffer_16bit_to_32bit_w8(
    in_: *const __m128i,
    out: *mut i32,
    stride: i32,
    out_size: i32,
) {
    // SAFETY: Caller guarantees x86-64 `sse2` is available and pointer arguments (`in_`, `out`) are valid for the region and alignment accessed by `store_rect_buffer_16bit_to_32bit_w8`.
    store_rect_buffer_16bit_to_32bit_w8_body((stride, out_size), _rd(in_), _wra_b(out));
}

#[inline]
#[target_feature(enable = "sse2")]
pub(crate) fn store_buffer_16bit_to_16bit_8x8_body(
    stride: i32,
    _op0: impl Fn(isize) -> __m128i,
    _op1: impl Fn(isize, __m128i),
) {
    for i in 0..8 {
        _op1(((i * stride) as isize) * 2_isize, _op0(i as isize));
    }
}

#[inline]
#[target_feature(enable = "sse2")]
pub unsafe fn store_buffer_16bit_to_16bit_8x8(in_: *const __m128i, out: *mut u16, stride: i32) {
    // SAFETY: Caller guarantees x86-64 `sse2` is available and pointer arguments (`in_`, `out`) are valid for the region and alignment accessed by `store_buffer_16bit_to_16bit_8x8`.
    store_buffer_16bit_to_16bit_8x8_body(stride, _rd(in_), _wra_b(out));
}

#[inline]
#[target_feature(enable = "sse2")]
fn round_shift_16bit_core(in_: &mut [__m128i], size: i32, mut bit: i32) {
    if bit < 0 {
        bit = -bit;
        let mut rounding: __m128i = _mm_set1_epi16((1 << (bit - 1)) as i16);
        for i in 0..size {
            in_[i as usize] = _mm_adds_epi16(in_[i as usize], rounding);
            in_[i as usize] = _mm_sra_epi16(in_[i as usize], _mm_cvtsi32_si128(bit));
        }
    } else if bit > 0 {
        for i in 0..size {
            in_[i as usize] = _mm_sll_epi16(in_[i as usize], _mm_cvtsi32_si128(bit));
        }
    }
}

#[inline]
#[target_feature(enable = "sse2")]
pub unsafe fn round_shift_16bit(in_: *mut __m128i, size: i32, mut bit: i32) {
    // SAFETY: Caller guarantees x86-64 `sse2` is available and pointer arguments point to valid, aligned buffers: `in_` (>= `size` `__m128i`).
    round_shift_16bit_core(
        core::slice::from_raw_parts_mut(in_, size as usize),
        size,
        bit,
    );
}

#[inline]
#[target_feature(enable = "sse2")]
pub(crate) fn round_shift_16bit_body(
    (size, mut bit): (i32, i32),
    _op0: impl Fn(isize) -> __m128i,
    _op1: impl Fn(isize, __m128i),
) {
    if bit < 0 {
        bit = -bit;
        let mut rounding: __m128i = _mm_set1_epi16((1 << (bit - 1)) as i16);
        for i in 0..size {
            _op1(i as isize, _mm_adds_epi16(_op0(i as isize), rounding));
            _op1(
                i as isize,
                _mm_sra_epi16(_op0(i as isize), _mm_cvtsi32_si128(bit)),
            );
        }
    } else if bit > 0 {
        for i in 0..size {
            _op1(
                i as isize,
                _mm_sll_epi16(_op0(i as isize), _mm_cvtsi32_si128(bit)),
            );
        }
    }
}

// AOM_AV1_COMMON_X86_AV1_TXFM_SSE2_H_
