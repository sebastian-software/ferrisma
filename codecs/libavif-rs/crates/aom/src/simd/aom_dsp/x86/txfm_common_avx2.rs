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

// Translated by hand from upstream/aom/aom_dsp/x86/txfm_common_avx2.h (ADR
// 0056, ADR 0058). Names, order, comments, and intrinsic sequences follow the
// original. Every helper carries the smallest target feature its own
// intrinsics need: `avx` for helpers that only use AVX loads, stores, sets,
// and 128-bit lane inserts (flip_buf_avx2, which uses no intrinsic, also gets
// `avx` because it moves 256-bit vectors), `avx2` for everything else.
//
// Translation notes:
// - Pointer and array parameters stay raw pointers (`T *` -> `*mut T`,
//   `const T *` -> `*const T`), so in-place calls keep the C aliasing. Local
//   arrays are zero-initialized; the C code never reads an element before
//   writing it.
// - The run-time shift counts of btf_16_w16_avx2, round_shift_16bit_w16_avx2,
//   round_shift_32_avx2, round_shift_array_32_avx2, and
//   round_shift_rect_array_32_avx2 (`_mm256_srai_epi16/32`,
//   `_mm256_slli_epi16/32` with an `int` count) are translated with the
//   count-register intrinsics (`_mm256_sra_epi32(v, _mm_cvtsi32_si128(n))`,
//   ...). GCC and Clang emit exactly these instructions for a non-constant
//   count, the count is zero-extended by MOVD in both, and counts above the
//   lane width saturate identically, so the result is bit-identical for every
//   `int` count. The callers pass table-driven `cos_bit` and shift values, so a
//   const-generic signature is not possible. Constant counts keep the
//   immediate intrinsic.
// - load_32bit_to_16bit_w16_avx2 dereferences `(const __m256i *)(a + 8)` in C,
//   which VEX encodings fold into an unaligned memory operand; it is read with
//   ptr::read_unaligned, which gives the same value for every address the C
//   accepts.
// - transpose_16bit_16x16_avx2's LOADL/LOADR macros become local macro_rules
//   with the same expansion.

use core::arch::x86_64::*;
use core::ptr;

// From av1/common/av1_txfm.h.
const NewSqrt2Bits: i32 = 12;
// 2^12 * sqrt(2)
const NewSqrt2: i32 = 5793;

#[inline]
#[target_feature(enable = "avx")]
pub fn pair_set_w16_epi16(a: i16, b: i16) -> __m256i {
    _mm256_set1_epi32((((a as u16) as u32) | (((b as u16) as u32) << 16)) as i32)
}

#[inline]
#[target_feature(enable = "avx2")]
fn btf_16_w16_vals_avx2(
    w0: __m256i,
    w1: __m256i,
    in0: __m256i,
    in1: __m256i,
    _r: __m256i,
    cos_bit: i32,
) -> (__m256i, __m256i) {
    let t0 = _mm256_unpacklo_epi16(in0, in1);
    let t1 = _mm256_unpackhi_epi16(in0, in1);
    let u0 = _mm256_madd_epi16(t0, w0);
    let u1 = _mm256_madd_epi16(t1, w0);
    let v0 = _mm256_madd_epi16(t0, w1);
    let v1 = _mm256_madd_epi16(t1, w1);

    let a0 = _mm256_add_epi32(u0, _r);
    let a1 = _mm256_add_epi32(u1, _r);
    let b0 = _mm256_add_epi32(v0, _r);
    let b1 = _mm256_add_epi32(v1, _r);

    // _mm256_srai_epi32(x, cos_bit) with a run-time count.
    let shift = _mm_cvtsi32_si128(cos_bit);
    let c0 = _mm256_sra_epi32(a0, shift);
    let c1 = _mm256_sra_epi32(a1, shift);
    let d0 = _mm256_sra_epi32(b0, shift);
    let d1 = _mm256_sra_epi32(b1, shift);

    (_mm256_packs_epi32(c0, c1), _mm256_packs_epi32(d0, d1))
}

#[inline]
#[target_feature(enable = "avx2")]
pub unsafe fn btf_16_w16_avx2(
    w0: __m256i,
    w1: __m256i,
    in0: *mut __m256i,
    in1: *mut __m256i,
    _r: __m256i,
    cos_bit: i32,
) {
    // SAFETY: caller guarantees `in0` and `in1` each point to an initialized, writable,
    // 32-byte-aligned `__m256i`.
    (*in0, *in1) = btf_16_w16_vals_avx2(w0, w1, *in0, *in1, _r, cos_bit);
}

#[inline]
#[target_feature(enable = "avx2")]
fn btf_16_adds_subs_vals_avx2(in0: __m256i, in1: __m256i) -> (__m256i, __m256i) {
    (_mm256_adds_epi16(in0, in1), _mm256_subs_epi16(in0, in1))
}

#[inline]
#[target_feature(enable = "avx2")]
pub unsafe fn btf_16_adds_subs_avx2(in0: *mut __m256i, in1: *mut __m256i) {
    // SAFETY: caller guarantees `in0` and `in1` each point to an initialized, writable,
    // 32-byte-aligned `__m256i`.
    (*in0, *in1) = btf_16_adds_subs_vals_avx2(*in0, *in1);
}

#[inline]
#[target_feature(enable = "avx2")]
fn btf_32_add_sub_vals_avx2(in0: __m256i, in1: __m256i) -> (__m256i, __m256i) {
    (_mm256_add_epi32(in0, in1), _mm256_sub_epi32(in0, in1))
}

#[inline]
#[target_feature(enable = "avx2")]
pub unsafe fn btf_32_add_sub_avx2(in0: *mut __m256i, in1: *mut __m256i) {
    // SAFETY: caller guarantees `in0` and `in1` each point to an initialized, writable,
    // 32-byte-aligned `__m256i`.
    (*in0, *in1) = btf_32_add_sub_vals_avx2(*in0, *in1);
}

#[inline]
#[target_feature(enable = "avx2")]
pub unsafe fn btf_16_adds_subs_out_avx2(
    out0: *mut __m256i,
    out1: *mut __m256i,
    in0: __m256i,
    in1: __m256i,
) {
    // SAFETY: caller guarantees `out0` and `out1` each point to a writable, 32-byte-aligned
    // `__m256i`.
    (*out0, *out1) = btf_16_adds_subs_vals_avx2(in0, in1);
}

#[inline]
#[target_feature(enable = "avx2")]
pub unsafe fn btf_32_add_sub_out_avx2(
    out0: *mut __m256i,
    out1: *mut __m256i,
    in0: __m256i,
    in1: __m256i,
) {
    // SAFETY: caller guarantees `out0` and `out1` each point to a writable, 32-byte-aligned
    // `__m256i`.
    (*out0, *out1) = btf_32_add_sub_vals_avx2(in0, in1);
}

#[inline]
#[target_feature(enable = "avx")]
fn for_each_row_avx(out_size: i32, mut f: impl FnMut(usize)) {
    for i in 0..out_size.max(0) as usize {
        f(i);
    }
}

#[inline]
#[target_feature(enable = "avx")]
fn for_each_row_flip_avx(out_size: i32, mut f: impl FnMut(usize, usize)) {
    let n = out_size.max(0) as usize;
    for i in 0..n {
        f(i, n - i - 1);
    }
}

#[inline]
#[target_feature(enable = "avx")]
pub unsafe fn load_16bit_to_16bit_avx2(a: *const i16) -> __m256i {
    // SAFETY: caller guarantees `a` is 32-byte aligned and points to 16 initialized `i16` values.
    _mm256_load_si256(a as *const __m256i)
}

#[inline]
#[target_feature(enable = "avx")]
pub unsafe fn load_buffer_16bit_to_16bit_avx2(
    in_: *const i16,
    stride: i32,
    out: *mut __m256i,
    out_size: i32,
) {
    // SAFETY: caller guarantees `in_` has `out_size.max(0)` 32-byte-aligned rows of 16
    // initialized `i16` values at `stride`, and `out` has `out_size.max(0)` writable `__m256i`
    // slots.
    for_each_row_avx(out_size, |i| {
        *out.add(i) = load_16bit_to_16bit_avx2(in_.offset(i as isize * stride as isize));
    });
}

#[inline]
#[target_feature(enable = "avx")]
pub unsafe fn load_buffer_16bit_to_16bit_flip_avx2(
    in_: *const i16,
    stride: i32,
    out: *mut __m256i,
    out_size: i32,
) {
    // SAFETY: caller guarantees `in_` has `out_size.max(0)` 32-byte-aligned rows of 16
    // initialized `i16` values at `stride`, and `out` has `out_size.max(0)` writable `__m256i`
    // slots.
    for_each_row_flip_avx(out_size, |i, dst| {
        *out.add(dst) = load_16bit_to_16bit_avx2(in_.offset(i as isize * stride as isize));
    });
}

#[inline]
#[target_feature(enable = "avx2")]
fn pack_32bit_to_16bit_w16_avx2(a_low: __m256i, a_high: __m256i) -> __m256i {
    _mm256_permute4x64_epi64::<0xD8>(_mm256_packs_epi32(a_low, a_high))
}

#[inline]
#[target_feature(enable = "avx2")]
pub unsafe fn load_32bit_to_16bit_w16_avx2(a: *const i32) -> __m256i {
    // SAFETY: caller guarantees `a` points to 16 readable, initialized `i32` values.
    pack_32bit_to_16bit_w16_avx2(
        _mm256_lddqu_si256(a as *const __m256i),
        ptr::read_unaligned(a.add(8) as *const __m256i),
    )
}

#[inline]
#[target_feature(enable = "avx2")]
pub unsafe fn load_buffer_32bit_to_16bit_w16_avx2(
    in_: *const i32,
    stride: i32,
    out: *mut __m256i,
    out_size: i32,
) {
    // SAFETY: caller guarantees `in_` has `out_size.max(0)` rows of 16 initialized `i32` values
    // at `stride`, and `out` has `out_size.max(0)` writable `__m256i` slots.
    for_each_row_avx(out_size, |i| {
        *out.add(i) = load_32bit_to_16bit_w16_avx2(in_.offset(i as isize * stride as isize));
    });
}

#[inline]
#[target_feature(enable = "avx2")]
fn transpose2_8x8_arr_avx2(in_: &[__m256i; 8]) -> [__m256i; 8] {
    let mut t = [_mm256_setzero_si256(); 8];
    let mut u = [_mm256_setzero_si256(); 8];
    for i in 0..4usize {
        t[2 * i] = _mm256_unpacklo_epi16(in_[2 * i], in_[2 * i + 1]);
        t[2 * i + 1] = _mm256_unpackhi_epi16(in_[2 * i], in_[2 * i + 1]);
    }
    for i in 0..2usize {
        u[i] = _mm256_unpacklo_epi32(t[i], t[i + 2]);
        u[i + 2] = _mm256_unpackhi_epi32(t[i], t[i + 2]);

        u[i + 4] = _mm256_unpacklo_epi32(t[i + 4], t[i + 6]);
        u[i + 6] = _mm256_unpackhi_epi32(t[i + 4], t[i + 6]);
    }
    [
        _mm256_unpacklo_epi64(u[0], u[4]),
        _mm256_unpackhi_epi64(u[0], u[4]),
        _mm256_unpacklo_epi64(u[2], u[6]),
        _mm256_unpackhi_epi64(u[2], u[6]),
        _mm256_unpacklo_epi64(u[1], u[5]),
        _mm256_unpackhi_epi64(u[1], u[5]),
        _mm256_unpacklo_epi64(u[3], u[7]),
        _mm256_unpackhi_epi64(u[3], u[7]),
    ]
}

#[inline]
#[target_feature(enable = "avx2")]
pub unsafe fn transpose2_8x8_avx2(in_: *const __m256i, out: *mut __m256i) {
    // SAFETY: caller guarantees `in_` points to 8 initialized `__m256i` values and `out`
    // points to 8 writable `__m256i` slots (may alias `in_`).
    let src = (in_ as *const [__m256i; 8]).read();
    (out as *mut [__m256i; 8]).write(transpose2_8x8_arr_avx2(&src));
}

#[inline]
#[target_feature(enable = "avx2")]
fn transpose_16bit_16x16_arr_avx2(in_: &[__m256i; 16]) -> [__m256i; 16] {
    let mut left = [_mm256_setzero_si256(); 8];
    let mut right = [_mm256_setzero_si256(); 8];
    for idx in 0..8usize {
        left[idx] = _mm256_inserti128_si256::<1>(
            _mm256_castsi128_si256(_mm256_castsi256_si128(in_[idx])),
            _mm256_castsi256_si128(in_[idx + 8]),
        );
        right[idx] = _mm256_inserti128_si256::<1>(
            _mm256_castsi128_si256(_mm256_extracti128_si256::<1>(in_[idx])),
            _mm256_extracti128_si256::<1>(in_[idx + 8]),
        );
    }
    let top = transpose2_8x8_arr_avx2(&left);
    let bot = transpose2_8x8_arr_avx2(&right);
    let mut out = [_mm256_setzero_si256(); 16];
    out[0..8].copy_from_slice(&top);
    out[8..16].copy_from_slice(&bot);
    out
}

#[inline]
#[target_feature(enable = "avx2")]
pub unsafe fn transpose_16bit_16x16_avx2(in_: *const __m256i, out: *mut __m256i) {
    // SAFETY: caller guarantees `in_` points to 16 initialized `__m256i` values and `out`
    // points to 16 writable `__m256i` slots (may alias `in_`).
    let src = (in_ as *const [__m256i; 16]).read();
    (out as *mut [__m256i; 16]).write(transpose_16bit_16x16_arr_avx2(&src));
}

#[inline]
#[target_feature(enable = "avx2")]
fn transpose_16bit_16x8_arr_avx2(in_: &[__m256i; 8]) -> [__m256i; 8] {
    let a0 = _mm256_unpacklo_epi16(in_[0], in_[1]);
    let a1 = _mm256_unpacklo_epi16(in_[2], in_[3]);
    let a2 = _mm256_unpacklo_epi16(in_[4], in_[5]);
    let a3 = _mm256_unpacklo_epi16(in_[6], in_[7]);
    let a4 = _mm256_unpackhi_epi16(in_[0], in_[1]);
    let a5 = _mm256_unpackhi_epi16(in_[2], in_[3]);
    let a6 = _mm256_unpackhi_epi16(in_[4], in_[5]);
    let a7 = _mm256_unpackhi_epi16(in_[6], in_[7]);

    let b0 = _mm256_unpacklo_epi32(a0, a1);
    let b1 = _mm256_unpacklo_epi32(a2, a3);
    let b2 = _mm256_unpacklo_epi32(a4, a5);
    let b3 = _mm256_unpacklo_epi32(a6, a7);
    let b4 = _mm256_unpackhi_epi32(a0, a1);
    let b5 = _mm256_unpackhi_epi32(a2, a3);
    let b6 = _mm256_unpackhi_epi32(a4, a5);
    let b7 = _mm256_unpackhi_epi32(a6, a7);

    [
        _mm256_unpacklo_epi64(b0, b1),
        _mm256_unpackhi_epi64(b0, b1),
        _mm256_unpacklo_epi64(b4, b5),
        _mm256_unpackhi_epi64(b4, b5),
        _mm256_unpacklo_epi64(b2, b3),
        _mm256_unpackhi_epi64(b2, b3),
        _mm256_unpacklo_epi64(b6, b7),
        _mm256_unpackhi_epi64(b6, b7),
    ]
}

#[inline]
#[target_feature(enable = "avx2")]
pub unsafe fn transpose_16bit_16x8_avx2(in_: *const __m256i, out: *mut __m256i) {
    // SAFETY: caller guarantees `in_` points to 8 initialized `__m256i` values and `out`
    // points to 8 writable `__m256i` slots (may alias `in_`).
    let src = (in_ as *const [__m256i; 8]).read();
    (out as *mut [__m256i; 8]).write(transpose_16bit_16x8_arr_avx2(&src));
}

#[inline]
#[target_feature(enable = "avx")]
pub unsafe fn flip_buf_avx2(in_: *mut __m256i, out: *mut __m256i, size: i32) {
    // SAFETY: caller guarantees `in_` points to `size.max(0)` initialized `__m256i` values and
    // `out` points to `size.max(0)` writable `__m256i` slots not overlapping `in_`.
    for_each_row_flip_avx(size, |i, dst| *out.add(dst) = *in_.add(i));
}

#[inline]
#[target_feature(enable = "avx2")]
fn round_shift_16bit_w16_slice_avx2(buf: &mut [__m256i], bit: i32) {
    if bit < 0 {
        let shift = -bit;
        let round = _mm256_set1_epi16((1 << (shift - 1)) as i16);
        let shift_v = _mm_cvtsi32_si128(shift);
        for v in buf {
            let tmp = _mm256_adds_epi16(*v, round);
            // _mm256_srai_epi16(tmp, shift) with a run-time count.
            *v = _mm256_sra_epi16(tmp, shift_v);
        }
    } else if bit > 0 {
        let shift_v = _mm_cvtsi32_si128(bit);
        for v in buf {
            // _mm256_slli_epi16(*v, bit) with a run-time count.
            *v = _mm256_sll_epi16(*v, shift_v);
        }
    }
}

#[inline]
#[target_feature(enable = "avx2")]
pub unsafe fn round_shift_16bit_w16_avx2(in_: *mut __m256i, size: i32, bit: i32) {
    // SAFETY: caller guarantees `in_` points to `size.max(0)` initialized, writable,
    // 32-byte-aligned `__m256i` values.
    if size > 0 {
        round_shift_16bit_w16_slice_avx2(core::slice::from_raw_parts_mut(in_, size as usize), bit);
    }
}

#[inline]
#[target_feature(enable = "avx2")]
pub fn round_shift_32_avx2(vec: __m256i, bit: i32) -> __m256i {
    let round = _mm256_set1_epi32(1 << (bit - 1));
    let tmp = _mm256_add_epi32(vec, round);
    // _mm256_srai_epi32(tmp, bit) with a run-time count.
    _mm256_sra_epi32(tmp, _mm_cvtsi32_si128(bit))
}

#[inline]
#[target_feature(enable = "avx2")]
fn round_shift_vec_32_avx2(v: __m256i, bit: i32) -> __m256i {
    if bit > 0 {
        round_shift_32_avx2(v, bit)
    } else {
        // _mm256_slli_epi32(v, -bit) with a run-time count.
        _mm256_sll_epi32(v, _mm_cvtsi32_si128(-bit))
    }
}

#[inline]
#[target_feature(enable = "avx2")]
fn round_shift_array_32_core_avx2(
    size: i32,
    bit: i32,
    mut load: impl FnMut(usize) -> __m256i,
    mut store: impl FnMut(usize, __m256i),
) {
    for i in 0..size.max(0) as usize {
        store(i, round_shift_vec_32_avx2(load(i), bit));
    }
}

#[inline]
#[target_feature(enable = "avx2")]
pub unsafe fn round_shift_array_32_avx2(
    input: *mut __m256i,
    output: *mut __m256i,
    size: i32,
    bit: i32,
) {
    // SAFETY: caller guarantees `input` points to `size.max(0)` initialized `__m256i` values
    // and `output` points to `size.max(0)` writable `__m256i` slots (may alias `input`).
    round_shift_array_32_core_avx2(size, bit, |i| *input.add(i), |i, v| *output.add(i) = v);
}

#[inline]
#[target_feature(enable = "avx2")]
fn round_shift_rect_vec_32_avx2(v: __m256i, bit: i32, sqrt2: __m256i) -> __m256i {
    let r0 = round_shift_vec_32_avx2(v, bit);
    let r1 = _mm256_mullo_epi32(sqrt2, r0);
    round_shift_32_avx2(r1, NewSqrt2Bits)
}

#[inline]
#[target_feature(enable = "avx2")]
pub(crate) fn round_shift_rect_slice_32_avx2(buf: &mut [__m256i], bit: i32, val: i32) {
    let sqrt2 = _mm256_set1_epi32(val);
    for v in buf {
        *v = round_shift_rect_vec_32_avx2(*v, bit, sqrt2);
    }
}

#[inline]
#[target_feature(enable = "avx2")]
fn round_shift_rect_array_32_core_avx2(
    size: i32,
    bit: i32,
    val: i32,
    mut load: impl FnMut(usize) -> __m256i,
    mut store: impl FnMut(usize, __m256i),
) {
    let sqrt2 = _mm256_set1_epi32(val);
    for i in 0..size.max(0) as usize {
        store(i, round_shift_rect_vec_32_avx2(load(i), bit, sqrt2));
    }
}

#[inline]
#[target_feature(enable = "avx2")]
pub unsafe fn round_shift_rect_array_32_avx2(
    input: *mut __m256i,
    output: *mut __m256i,
    size: i32,
    bit: i32,
    val: i32,
) {
    // SAFETY: caller guarantees `input` points to `size.max(0)` initialized `__m256i` values
    // and `output` points to `size.max(0)` writable `__m256i` slots (may alias `input`).
    round_shift_rect_array_32_core_avx2(
        size,
        bit,
        val,
        |i| *input.add(i),
        |i, v| *output.add(i) = v,
    );
}

#[inline]
#[target_feature(enable = "avx2")]
pub fn scale_round_avx2(a: __m256i, scale: i32) -> __m256i {
    let scale_rounding = pair_set_w16_epi16(scale as i16, (1 << (NewSqrt2Bits - 1)) as i16);
    let b = _mm256_madd_epi16(a, scale_rounding);
    _mm256_srai_epi32::<NewSqrt2Bits>(b)
}

#[inline]
#[target_feature(enable = "avx2")]
fn store_rect_16bit_to_32bit_w8_vals(a: __m256i) -> (__m128i, __m128i, __m256i) {
    let one = _mm256_set1_epi16(1);
    let a_lo = _mm256_unpacklo_epi16(a, one);
    let a_hi = _mm256_unpackhi_epi16(a, one);
    let b_lo = scale_round_avx2(a_lo, NewSqrt2);
    let b_hi = scale_round_avx2(a_hi, NewSqrt2);
    let temp = _mm256_permute2f128_si256::<0x31>(b_lo, b_hi);
    (
        _mm256_castsi256_si128(b_lo),
        _mm256_castsi256_si128(b_hi),
        temp,
    )
}

#[inline]
#[target_feature(enable = "avx2")]
pub unsafe fn store_rect_16bit_to_32bit_w8_avx2(a: __m256i, b: *mut i32) {
    // SAFETY: caller guarantees `b` is 32-byte aligned and valid for aligned stores at
    // `b[0..4]`, `b[4..8]`, and `b[64..72]`.
    let (lo, hi, temp) = store_rect_16bit_to_32bit_w8_vals(a);
    _mm_store_si128(b as *mut __m128i, lo);
    _mm_store_si128(b.add(4) as *mut __m128i, hi);
    _mm256_store_si256(b.add(64) as *mut __m256i, temp);
}

#[inline]
#[target_feature(enable = "avx2")]
pub unsafe fn store_rect_buffer_16bit_to_32bit_w8_avx2(
    in_: *const __m256i,
    out: *mut i32,
    stride: i32,
    out_size: i32,
) {
    // SAFETY: caller guarantees `in_` points to `out_size.max(0)` initialized `__m256i` values
    // and each `out.offset(i * stride)` meets `store_rect_16bit_to_32bit_w8_avx2`'s alignment
    // and extent invariants.
    for_each_row_avx(out_size, |i| {
        store_rect_16bit_to_32bit_w8_avx2(*in_.add(i), out.offset(i as isize * stride as isize));
    });
}

#[inline]
#[target_feature(enable = "avx")]
fn pack_reg_arr(in1: &[__m128i; 8], in2: &[__m128i; 8]) -> [__m256i; 8] {
    [
        _mm256_insertf128_si256::<0x1>(_mm256_castsi128_si256(in1[0]), in2[0]),
        _mm256_insertf128_si256::<0x1>(_mm256_castsi128_si256(in1[1]), in2[1]),
        _mm256_insertf128_si256::<0x1>(_mm256_castsi128_si256(in1[2]), in2[2]),
        _mm256_insertf128_si256::<0x1>(_mm256_castsi128_si256(in1[3]), in2[3]),
        _mm256_insertf128_si256::<0x1>(_mm256_castsi128_si256(in1[4]), in2[4]),
        _mm256_insertf128_si256::<0x1>(_mm256_castsi128_si256(in1[5]), in2[5]),
        _mm256_insertf128_si256::<0x1>(_mm256_castsi128_si256(in1[6]), in2[6]),
        _mm256_insertf128_si256::<0x1>(_mm256_castsi128_si256(in1[7]), in2[7]),
    ]
}

#[inline]
#[target_feature(enable = "avx")]
pub unsafe fn pack_reg(in1: *const __m128i, in2: *const __m128i, out: *mut __m256i) {
    // SAFETY: caller guarantees `in1` and `in2` each point to 8 initialized `__m128i` values and
    // `out` points to 8 writable `__m256i` slots.
    let s1 = (in1 as *const [__m128i; 8]).read();
    let s2 = (in2 as *const [__m128i; 8]).read();
    (out as *mut [__m256i; 8]).write(pack_reg_arr(&s1, &s2));
}

#[inline]
#[target_feature(enable = "avx2")]
fn extract_reg_arr(in_: &[__m256i; 8]) -> [__m128i; 16] {
    [
        _mm256_castsi256_si128(in_[0]),
        _mm256_castsi256_si128(in_[1]),
        _mm256_castsi256_si128(in_[2]),
        _mm256_castsi256_si128(in_[3]),
        _mm256_castsi256_si128(in_[4]),
        _mm256_castsi256_si128(in_[5]),
        _mm256_castsi256_si128(in_[6]),
        _mm256_castsi256_si128(in_[7]),
        _mm256_extracti128_si256::<0x01>(in_[0]),
        _mm256_extracti128_si256::<0x01>(in_[1]),
        _mm256_extracti128_si256::<0x01>(in_[2]),
        _mm256_extracti128_si256::<0x01>(in_[3]),
        _mm256_extracti128_si256::<0x01>(in_[4]),
        _mm256_extracti128_si256::<0x01>(in_[5]),
        _mm256_extracti128_si256::<0x01>(in_[6]),
        _mm256_extracti128_si256::<0x01>(in_[7]),
    ]
}

#[inline]
#[target_feature(enable = "avx2")]
pub unsafe fn extract_reg(in_: *const __m256i, out1: *mut __m128i) {
    // SAFETY: caller guarantees `in_` points to 8 initialized `__m256i` values and `out1` points
    // to 16 writable `__m128i` slots.
    let src = (in_ as *const [__m256i; 8]).read();
    (out1 as *mut [__m128i; 16]).write(extract_reg_arr(&src));
}
