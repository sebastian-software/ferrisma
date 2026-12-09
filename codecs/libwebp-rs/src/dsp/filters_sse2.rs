// libwebp v1.6.0, src/dsp/filters_sse2.c:
//
// Copyright 2015 Google Inc. All Rights Reserved.
//
// Use of this source code is governed by a BSD-style license
// that can be found in the COPYING file in the root of the source
// tree. An additional intellectual property rights grant can be found
// in the file PATENTS. All contributing project authors may
// be found in the AUTHORS file in the root of the source tree.
// -----------------------------------------------------------------------------
//
// SSE2 variant of alpha filters
//
// Author: Skal (pascal.massimino@gmail.com)

//! Translation of `src/dsp/filters_sse2.c` from libwebp v1.6.0.
//!
//! Work package: WP18 (SIMD x86 decoder).
//!
//! The SSE2 alpha-plane filters and unfilters that `VP8FiltersInitSSE2`
//! assigns, behind `webp_filters` and `webp_unfilters` in `src/dsp/filters.rs`
//! (ADR 0008). Each `#[target_feature]` function keeps the upstream name; each
//! function that the `Init` function assigns to a table entry has a safe
//! `pub(crate)` entry point named after it without the suffix, which the
//! dispatch function calls after testing `features().sse2`.
//! `VP8FiltersInitSSE2` assigns:
//!
//! - `WebPUnfilters[WEBP_FILTER_HORIZONTAL]`, `[WEBP_FILTER_VERTICAL]`,
//!   `[WEBP_FILTER_GRADIENT]`: `horizontal_unfilter`,
//!   `vertical_unfilter`, `gradient_unfilter` (the vertical one unless
//!   `CHROMIUM` is defined, which the reference configuration does not);
//! - `WebPFilters[WEBP_FILTER_HORIZONTAL]`, `[WEBP_FILTER_VERTICAL]`,
//!   `[WEBP_FILTER_GRADIENT]`: `horizontal_filter`, `vertical_filter`,
//!   `gradient_filter`.
//!
//! `WebPUnfilters[WEBP_FILTER_NONE]` keeps the C function, and
//! `WebPFilters[WEBP_FILTER_NONE]` stays NULL. The planes, rows and strides
//! follow `src/dsp/filters.rs` (WP4): a C pointer from which the code also
//! reads backwards (`src[i - 1]`, `top[i - 1]`, `row[-1]`) is a slice and the
//! position of the pointer in it.
//!
//! # Deviations from upstream
//!
//! 1. **Unaligned loads and stores** (the class of `common_sse2.rs`,
//!    deviation 1): this file has no aligned access.
//! 2. **No in-place forms.** C may unfilter in place (`in == out`) or with the
//!    previous row equal to the output (`prev == out`); the Rust signature of
//!    `WebPUnfilterFunc` takes distinct slices, and a caller that needs the
//!    in-place form passes a copy (WP4, deviation 15). The SSE2 unfilters read
//!    each input span before they write the same span, so the copy gives
//!    upstream's bytes for `in == out`. For `prev == out` upstream's
//!    `GradientUnfilter_SSE2` does not: it writes `out[0]` and then
//!    `GradientPredictInverse_SSE2` reads `top[-1]`, the same byte, where
//!    `GradientUnfilter_C` reads `prev` before writing ("in case prev==out").
//!    With the copy the translation gives the scalar result there; upstream's
//!    SSE2 gives another (the `release-simd` oracle shows it for every width
//!    from 2 on in `tests/wp4_filters.rs`). No API of the port reaches the
//!    aliasing form: the alpha decoder, the only caller, passes distinct
//!    rows, which the `compile_fail` doctest of `webp_unfilters` and
//!    `tests/wp4_unfilter_aliasing.rs` prove (owner decision of 2026-11-22,
//!    ADR 0008 amendment log).
//! 3. **`DCHECK`** becomes `debug_assert!`s of the width, height and stride
//!    conditions (ADR 0003); its `NULL` and `in != out` assertions hold by the
//!    borrow rules.
//! 4. **Panics on short buffers.** Each vector access slices the exact span it
//!    reads or writes, so a short buffer panics at that slice index, possibly
//!    before or after other writes than the scalar function makes
//!    (`common_sse2.rs`, deviation 3). Valid inputs never reach it.
//! 5. **One length check per row** (issue #77). All row filter and unfilter
//!    loops (`PredictLineTop_SSE2`, `PredictLineLeft_SSE2`,
//!    `GradientPredictDirect_SSE2`, `HorizontalUnfilter_SSE2`,
//!    `VerticalUnfilter_SSE2`, and `GradientPredictInverse_SSE2`) slice their
//!    row ranges once and iterate exact chunks, eliminating per-access bounds
//!    checks and letting the compiler vectorize scalar tails. A short buffer
//!    then panics before the row is written; the bytes are unchanged.
//! 6. **Wider SSE2 horizontal unfilter, 16-byte gradient filter, and
//!    branchless GP recurrence in `GradientPredictInverse_SSE2`** (issue #77).
//!    `HorizontalUnfilter_SSE2` computes the local 16-byte mod-256 prefix sum
//!    independently of the carry and adds the broadcast previous byte at the
//!    end, breaking the loop-carried dependency chain across chunks.
//!    `GradientPredictDirect_SSE2` widens its
//!    main loop to 16 bytes per iteration using `_mm_unpacklo_epi8` /
//!    `_mm_unpackhi_epi8` and `_mm_packus_epi16`. `GradientPredictInverse_SSE2`
//!    replaces upstream's 8-step serial XMM shift-and-mask inner loop with a
//!    hoisted-bounds branchless scalar recurrence over `left + (top - top_left)`
//!    clamped to `0..=255`, avoiding the per-byte XMM dependency chain while
//!    producing bit-identical bytes for every input.
//!
//! # Excluded undefined behavior
//!
//! 1. **Zero-width unfilters.** `HorizontalUnfilter_SSE2`, and through it the
//!    vertical and gradient unfilters without a previous row, and
//!    `GradientUnfilter_SSE2` with one, write `out[0]` before they test the
//!    width, where the C functions write nothing for a width of 0. This is
//!    upstream's SSE2 behavior, which the translation keeps; a zero width
//!    with empty slices panics at `in[0]`. The alpha decoder never passes a
//!    width below 1, and the parity tests compare widths from 1 on (and 0 for
//!    the vertical unfilter with a previous row, where both agree).
//! 2. **Filter sizes.** `DCHECK` requires a positive width and height and a
//!    stride of at least the width; the forward filters are compared only
//!    there, as the scalar translation panics on a non-positive width.
//!
//! # Checks not applicable
//!
//! 1. **`VP8FiltersInitSSE2`** only assigns table entries (ADR 0003); its
//!    assignments are the selection in `webp_filters` and `webp_unfilters`.
//!    The `CHROMIUM` branch, which keeps the C vertical unfilter, is not
//!    compiled in the reference configuration.
//! 2. **Differential probe.** The parity tests compare each function with the
//!    C translation it replaces (`tests/wp18_filters.rs`); the diagnostic
//!    `release-simd` oracle runs the WP4 probe against upstream's SSE2.

#[cfg(target_arch = "x86")]
use core::arch::x86 as arch;
#[cfg(target_arch = "x86_64")]
use core::arch::x86_64 as arch;

use arch::{
    _mm_add_epi8, _mm_add_epi16, _mm_cvtsi128_si32, _mm_packus_epi16, _mm_set1_epi8,
    _mm_setzero_si128, _mm_shuffle_epi32, _mm_shufflehi_epi16, _mm_slli_si128, _mm_sub_epi8,
    _mm_sub_epi16, _mm_unpackhi_epi8, _mm_unpacklo_epi8,
};

use crate::dsp::common_sse2::{loadl_epi64, loadu_si128, storel_epi64, storeu_si128};

/// A C `int` index or count that the loops keep non-negative, as `usize`.
fn idx(i: i32) -> usize {
    usize::try_from(i).expect("a non-negative index")
}

/// The low byte of a C `int`, as a conversion to `uint8_t` keeps it.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a C conversion to uint8_t keeps the low eight bits"
)]
fn low_byte(value: i32) -> u8 {
    value as u8
}

//------------------------------------------------------------------------------
// Helpful macro.

// upstream: src/dsp/filters_sse2.c DCHECK
/// The `DCHECK` assertions of the forward filters (deviation 3).
fn dcheck(width: i32, height: i32, stride: i32) {
    debug_assert!(width > 0);
    debug_assert!(height > 0);
    debug_assert!(stride >= width);
}

// upstream: src/dsp/filters_sse2.c PredictLineTop_SSE2
#[target_feature(enable = "sse2")]
fn predict_line_top_sse2(src: &[u8], pred: &[u8], dst: &mut [u8], length: i32) {
    debug_assert!(length >= 0);
    let length = usize::try_from(length).unwrap_or(0);
    let (src_chunks, src_tail) = src[..length].as_chunks::<32>();
    let (pred_chunks, pred_tail) = pred[..length].as_chunks::<32>();
    let (dst_chunks, dst_tail) = dst[..length].as_chunks_mut::<32>();
    for ((s, p), d) in src_chunks.iter().zip(pred_chunks).zip(dst_chunks) {
        let a0 = loadu_si128(&s[0..16]);
        let a1 = loadu_si128(&s[16..32]);
        let b0 = loadu_si128(&p[0..16]);
        let b1 = loadu_si128(&p[16..32]);
        let c0 = _mm_sub_epi8(a0, b0);
        let c1 = _mm_sub_epi8(a1, b1);
        storeu_si128(&mut d[0..16], c0);
        storeu_si128(&mut d[16..32], c1);
    }
    for ((&s, &p), d) in src_tail.iter().zip(pred_tail).zip(dst_tail) {
        *d = s.wrapping_sub(p);
    }
}

// upstream: src/dsp/filters_sse2.c PredictLineLeft_SSE2
/// Special case for left-based prediction (when preds==dst-1 or preds==src-1).
/// C's `src` is `src[src_pos..]`, which the function also reads one byte
/// before.
#[target_feature(enable = "sse2")]
fn predict_line_left_sse2(src: &[u8], src_pos: usize, dst: &mut [u8], length: i32) {
    debug_assert!(length >= 0);
    // The bytes the function reads, from C's `src[-1]`, and writes, checked
    // once (deviation 5): C's `src + i` is `src[1 + i]` here. A negative
    // length runs neither loop, as in C.
    let length = usize::try_from(length).unwrap_or(0);
    let src = &src[src_pos - 1..][..=length];
    let dst = &mut dst[..length];
    let (cur_chunks, cur_tail) = src[1..].as_chunks::<32>();
    let (prev_chunks, prev_tail) = src[..length].as_chunks::<32>();
    let (dst_chunks, dst_tail) = dst.as_chunks_mut::<32>();
    for ((c, p), d) in cur_chunks.iter().zip(prev_chunks).zip(dst_chunks) {
        let a0 = loadu_si128(&c[0..16]);
        let b0 = loadu_si128(&p[0..16]);
        let a1 = loadu_si128(&c[16..32]);
        let b1 = loadu_si128(&p[16..32]);
        let c0 = _mm_sub_epi8(a0, b0);
        let c1 = _mm_sub_epi8(a1, b1);
        storeu_si128(&mut d[0..16], c0);
        storeu_si128(&mut d[16..32], c1);
    }
    for ((&c, &p), d) in cur_tail.iter().zip(prev_tail).zip(dst_tail) {
        *d = c.wrapping_sub(p);
    }
}

//------------------------------------------------------------------------------
// Horizontal filter.

// upstream: src/dsp/filters_sse2.c DoHorizontalFilter_SSE2
#[target_feature(enable = "sse2")]
#[inline]
fn do_horizontal_filter_sse2(input: &[u8], width: i32, height: i32, stride: i32, out: &mut [u8]) {
    dcheck(width, height, stride);
    let stride = idx(stride);

    // Leftmost pixel is the same as input for topmost scanline.
    out[0] = input[0];
    predict_line_left_sse2(input, 1, &mut out[1..], width - 1);

    // Filter line-by-line.
    for row in 1..idx(height) {
        let cur = row * stride;
        // Leftmost pixel is predicted from above.
        out[cur] = input[cur].wrapping_sub(input[cur - stride]);
        predict_line_left_sse2(input, cur + 1, &mut out[cur + 1..], width - 1);
    }
}

//------------------------------------------------------------------------------
// Vertical filter.

// upstream: src/dsp/filters_sse2.c DoVerticalFilter_SSE2
#[target_feature(enable = "sse2")]
#[inline]
fn do_vertical_filter_sse2(input: &[u8], width: i32, height: i32, stride: i32, out: &mut [u8]) {
    dcheck(width, height, stride);
    let stride = idx(stride);

    // Very first top-left pixel is copied.
    out[0] = input[0];
    // Rest of top scan-line is left-predicted.
    predict_line_left_sse2(input, 1, &mut out[1..], width - 1);

    // Filter line-by-line.
    for row in 1..idx(height) {
        let cur = row * stride;
        predict_line_top_sse2(
            &input[cur..],
            &input[cur - stride..],
            &mut out[cur..],
            width,
        );
    }
}

//------------------------------------------------------------------------------
// Gradient filter.

// upstream: src/dsp/filters_sse2.c GradientPredictor_SSE2
fn gradient_predictor_sse2(a: u8, b: u8, c: u8) -> i32 {
    let g = i32::from(a) + i32::from(b) - i32::from(c);
    if (g & !0xff) == 0 {
        g
    } else if g < 0 {
        0
    } else {
        255
    } // clip to 8bit
}

// upstream: src/dsp/filters_sse2.c GradientPredictDirect_SSE2
/// C's `row` and `top` are `row[row_pos..]` and `top[top_pos..]`, which the
/// function also reads one byte before.
#[target_feature(enable = "sse2")]
#[expect(clippy::many_single_char_names, reason = "the C register names")]
fn gradient_predict_direct_sse2(
    row: &[u8],
    row_pos: usize,
    top: &[u8],
    top_pos: usize,
    out: &mut [u8],
    length: i32,
) {
    let length = usize::try_from(length).unwrap_or(0);
    if length == 0 {
        return;
    }
    let row = &row[row_pos - 1..][..=length];
    let top = &top[top_pos - 1..][..=length];
    let out = &mut out[..length];
    let zero = _mm_setzero_si128();

    let (r_prev_16, r_prev_rem) = row[..length].as_chunks::<16>();
    let (r_cur_16, r_cur_rem) = row[1..].as_chunks::<16>();
    let (t_prev_16, t_prev_rem) = top[..length].as_chunks::<16>();
    let (t_cur_16, t_cur_rem) = top[1..].as_chunks::<16>();
    let (out_16, out_rem) = out.as_chunks_mut::<16>();

    for ((((rp, rc), tp), tc), o) in r_prev_16
        .iter()
        .zip(r_cur_16)
        .zip(t_prev_16)
        .zip(t_cur_16)
        .zip(out_16)
    {
        let a0 = loadu_si128(rp);
        let b0 = loadu_si128(tc);
        let c0 = loadu_si128(tp);
        let d = loadu_si128(rc);
        let a_lo = _mm_unpacklo_epi8(a0, zero);
        let b_lo = _mm_unpacklo_epi8(b0, zero);
        let c_lo = _mm_unpacklo_epi8(c0, zero);
        let f_lo = _mm_sub_epi16(_mm_add_epi16(a_lo, b_lo), c_lo);
        let a_hi = _mm_unpackhi_epi8(a0, zero);
        let b_hi = _mm_unpackhi_epi8(b0, zero);
        let c_hi = _mm_unpackhi_epi8(c0, zero);
        let f_hi = _mm_sub_epi16(_mm_add_epi16(a_hi, b_hi), c_hi);
        let g = _mm_packus_epi16(f_lo, f_hi);
        storeu_si128(o, _mm_sub_epi8(d, g));
    }

    let (r_prev_8, r_prev_tail) = r_prev_rem.as_chunks::<8>();
    let (r_cur_8, r_cur_tail) = r_cur_rem.as_chunks::<8>();
    let (t_prev_8, t_prev_tail) = t_prev_rem.as_chunks::<8>();
    let (t_cur_8, t_cur_tail) = t_cur_rem.as_chunks::<8>();
    let (out_8, out_tail) = out_rem.as_chunks_mut::<8>();

    for ((((rp, rc), tp), tc), o) in r_prev_8
        .iter()
        .zip(r_cur_8)
        .zip(t_prev_8)
        .zip(t_cur_8)
        .zip(out_8)
    {
        let a0 = loadl_epi64(rp);
        let b0 = loadl_epi64(tc);
        let c0 = loadl_epi64(tp);
        let d = loadl_epi64(rc);
        let a1 = _mm_unpacklo_epi8(a0, zero);
        let b1 = _mm_unpacklo_epi8(b0, zero);
        let c1 = _mm_unpacklo_epi8(c0, zero);
        let e = _mm_add_epi16(a1, b1);
        let f = _mm_sub_epi16(e, c1);
        let g = _mm_packus_epi16(f, zero);
        let h = _mm_sub_epi8(d, g);
        storel_epi64(o, h);
    }

    for ((((&rp, &rc), &tp), &tc), o) in r_prev_tail
        .iter()
        .zip(r_cur_tail)
        .zip(t_prev_tail)
        .zip(t_cur_tail)
        .zip(out_tail)
    {
        let delta = gradient_predictor_sse2(rp, tc, tp);
        *o = low_byte(i32::from(rc) - delta);
    }
}

// upstream: src/dsp/filters_sse2.c DoGradientFilter_SSE2
#[target_feature(enable = "sse2")]
#[inline]
fn do_gradient_filter_sse2(input: &[u8], width: i32, height: i32, stride: i32, out: &mut [u8]) {
    dcheck(width, height, stride);
    let stride = idx(stride);

    // left prediction for top scan-line
    out[0] = input[0];
    predict_line_left_sse2(input, 1, &mut out[1..], width - 1);

    // Filter line-by-line.
    for row in 1..idx(height) {
        let cur = row * stride;
        out[cur] = low_byte(i32::from(input[cur]) - i32::from(input[cur - stride]));
        gradient_predict_direct_sse2(
            input,
            cur + 1,
            input,
            cur + 1 - stride,
            &mut out[cur + 1..],
            width - 1,
        );
    }
}

//------------------------------------------------------------------------------

// upstream: src/dsp/filters_sse2.c HorizontalFilter_SSE2
#[target_feature(enable = "sse2")]
fn horizontal_filter_sse2(
    data: &[u8],
    width: i32,
    height: i32,
    stride: i32,
    filtered_data: &mut [u8],
) {
    do_horizontal_filter_sse2(data, width, height, stride, filtered_data);
}

/// Entry point of [`horizontal_filter_sse2`] for `webp_filters` with
/// `WEBP_FILTER_HORIZONTAL`.
pub(crate) fn horizontal_filter(
    data: &[u8],
    width: i32,
    height: i32,
    stride: i32,
    filtered_data: &mut [u8],
) {
    // SAFETY: `webp_filters` calls this entry point only after
    // `features().sse2`, the answer of `VP8GetCPUInfo(kSSE2)`, selected the
    // SSE2 variant, so the CPU has the function's only feature.
    unsafe { horizontal_filter_sse2(data, width, height, stride, filtered_data) }
}

// upstream: src/dsp/filters_sse2.c VerticalFilter_SSE2
#[target_feature(enable = "sse2")]
fn vertical_filter_sse2(
    data: &[u8],
    width: i32,
    height: i32,
    stride: i32,
    filtered_data: &mut [u8],
) {
    do_vertical_filter_sse2(data, width, height, stride, filtered_data);
}

/// Entry point of [`vertical_filter_sse2`] for `webp_filters` with
/// `WEBP_FILTER_VERTICAL`.
pub(crate) fn vertical_filter(
    data: &[u8],
    width: i32,
    height: i32,
    stride: i32,
    filtered_data: &mut [u8],
) {
    // SAFETY: `webp_filters` calls this entry point only after
    // `features().sse2` selected the SSE2 variant, so the CPU has SSE2.
    unsafe { vertical_filter_sse2(data, width, height, stride, filtered_data) }
}

// upstream: src/dsp/filters_sse2.c GradientFilter_SSE2
#[target_feature(enable = "sse2")]
fn gradient_filter_sse2(
    data: &[u8],
    width: i32,
    height: i32,
    stride: i32,
    filtered_data: &mut [u8],
) {
    do_gradient_filter_sse2(data, width, height, stride, filtered_data);
}

/// Entry point of [`gradient_filter_sse2`] for `webp_filters` with
/// `WEBP_FILTER_GRADIENT`.
pub(crate) fn gradient_filter(
    data: &[u8],
    width: i32,
    height: i32,
    stride: i32,
    filtered_data: &mut [u8],
) {
    // SAFETY: `webp_filters` calls this entry point only after
    // `features().sse2` selected the SSE2 variant, so the CPU has SSE2.
    unsafe { gradient_filter_sse2(data, width, height, stride, filtered_data) }
}

//------------------------------------------------------------------------------
// Inverse transforms

// upstream: src/dsp/filters_sse2.c HorizontalUnfilter_SSE2
#[target_feature(enable = "sse2")]
fn horizontal_unfilter_sse2(prev: Option<&[u8]>, input: &[u8], out: &mut [u8], width: i32) {
    let first = input[0].wrapping_add(prev.map_or(0, |prev| prev[0]));
    out[0] = first;
    if width <= 1 {
        return;
    }
    let width = idx(width);
    let (in_chunks, in_tail) = input[1..width].as_chunks::<16>();
    let (out_chunks, out_tail) = out[1..width].as_chunks_mut::<16>();
    let mut last = _mm_set1_epi8(first.cast_signed());
    for (in_c, out_c) in in_chunks.iter().zip(out_chunks) {
        let a0 = loadu_si128(in_c);
        let a1 = _mm_add_epi8(a0, _mm_slli_si128::<1>(a0));
        let a2 = _mm_add_epi8(a1, _mm_slli_si128::<2>(a1));
        let a3 = _mm_add_epi8(a2, _mm_slli_si128::<4>(a2));
        let a4 = _mm_add_epi8(a3, _mm_slli_si128::<8>(a3));
        let a5 = _mm_add_epi8(a4, last);
        storeu_si128(out_c, a5);
        let hi = _mm_unpackhi_epi8(a5, a5);
        let hi2 = _mm_shufflehi_epi16::<{ 3 | (3 << 2) | (3 << 4) | (3 << 6) }>(hi);
        last = _mm_shuffle_epi32::<{ 3 | (3 << 2) | (3 << 4) | (3 << 6) }>(hi2);
    }
    let mut carry = low_byte(_mm_cvtsi128_si32(last));
    for (&inp, dst) in in_tail.iter().zip(out_tail) {
        carry = inp.wrapping_add(carry);
        *dst = carry;
    }
}

/// Entry point of [`horizontal_unfilter_sse2`] for `webp_unfilters` with
/// `WEBP_FILTER_HORIZONTAL`.
pub(crate) fn horizontal_unfilter(prev: Option<&[u8]>, input: &[u8], out: &mut [u8], width: i32) {
    // SAFETY: `webp_unfilters` calls this entry point only after
    // `features().sse2` selected the SSE2 variant, so the CPU has SSE2.
    unsafe { horizontal_unfilter_sse2(prev, input, out, width) }
}

// upstream: src/dsp/filters_sse2.c VerticalUnfilter_SSE2
#[target_feature(enable = "sse2")]
fn vertical_unfilter_sse2(prev: Option<&[u8]>, input: &[u8], out: &mut [u8], width: i32) {
    match prev {
        None => horizontal_unfilter_sse2(None, input, out, width),
        Some(prev) => {
            debug_assert!(width >= 0);
            // The row's bytes, checked once (deviation 5). A negative width
            // runs neither loop, as in C.
            let width = usize::try_from(width).unwrap_or(0);
            let (in_chunks, in_tail) = input[..width].as_chunks::<32>();
            let (prev_chunks, prev_tail) = prev[..width].as_chunks::<32>();
            let (out_chunks, out_tail) = out[..width].as_chunks_mut::<32>();
            for ((inp, p), o) in in_chunks.iter().zip(prev_chunks).zip(out_chunks) {
                let a0 = loadu_si128(&inp[0..16]);
                let a1 = loadu_si128(&inp[16..32]);
                let b0 = loadu_si128(&p[0..16]);
                let b1 = loadu_si128(&p[16..32]);
                let c0 = _mm_add_epi8(a0, b0);
                let c1 = _mm_add_epi8(a1, b1);
                storeu_si128(&mut o[0..16], c0);
                storeu_si128(&mut o[16..32], c1);
            }
            for ((&inp, &p), o) in in_tail.iter().zip(prev_tail).zip(out_tail) {
                *o = inp.wrapping_add(p);
            }
        }
    }
}

/// Entry point of [`vertical_unfilter_sse2`] for `webp_unfilters` with
/// `WEBP_FILTER_VERTICAL`.
pub(crate) fn vertical_unfilter(prev: Option<&[u8]>, input: &[u8], out: &mut [u8], width: i32) {
    // SAFETY: `webp_unfilters` calls this entry point only after
    // `features().sse2` selected the SSE2 variant, so the CPU has SSE2.
    unsafe { vertical_unfilter_sse2(prev, input, out, width) }
}

// upstream: src/dsp/filters_sse2.c GradientPredictInverse_SSE2
/// C's `top` and `row` are `top[top_pos..]` and `row[row_pos..]`, which the
/// function also reads one byte before.
#[target_feature(enable = "sse2")]
fn gradient_predict_inverse_sse2(
    input: &[u8],
    top: &[u8],
    top_pos: usize,
    row: &mut [u8],
    row_pos: usize,
    length: i32,
) {
    if length > 0 {
        // The bytes the function reads and writes, checked once (deviations 5
        // and 6): branchless GP recurrence over `left + (top - top_left)`
        // clamped to `0..=255`, avoiding the per-byte XMM shift-and-mask chain.
        let length = idx(length);
        let input = &input[..length];
        let top_slice = &top[top_pos - 1..][..=length];
        let top_prev = &top_slice[..length];
        let top_cur = &top_slice[1..];
        let mut left = i32::from(row[row_pos - 1]);
        let out = &mut row[row_pos..][..length];

        let (in_chunks, in_tail) = input.as_chunks::<4>();
        let (cur_chunks, cur_tail) = top_cur.as_chunks::<4>();
        let (prev_chunks, prev_tail) = top_prev.as_chunks::<4>();
        let (out_chunks, out_tail) = out.as_chunks_mut::<4>();

        for (((inp, cur), prev), dst) in in_chunks
            .iter()
            .zip(cur_chunks)
            .zip(prev_chunks)
            .zip(out_chunks)
        {
            let d0 = i32::from(cur[0]) - i32::from(prev[0]);
            let d1 = i32::from(cur[1]) - i32::from(prev[1]);
            let d2 = i32::from(cur[2]) - i32::from(prev[2]);
            let d3 = i32::from(cur[3]) - i32::from(prev[3]);

            let v0 = inp[0].wrapping_add(low_byte((left + d0).clamp(0, 255)));
            dst[0] = v0;
            let v1 = inp[1].wrapping_add(low_byte((i32::from(v0) + d1).clamp(0, 255)));
            dst[1] = v1;
            let v2 = inp[2].wrapping_add(low_byte((i32::from(v1) + d2).clamp(0, 255)));
            dst[2] = v2;
            let v3 = inp[3].wrapping_add(low_byte((i32::from(v2) + d3).clamp(0, 255)));
            dst[3] = v3;
            left = i32::from(v3);
        }
        for (((&inp, &cur), &prev), dst) in
            in_tail.iter().zip(cur_tail).zip(prev_tail).zip(out_tail)
        {
            let v = inp.wrapping_add(low_byte(
                (left + i32::from(cur) - i32::from(prev)).clamp(0, 255),
            ));
            *dst = v;
            left = i32::from(v);
        }
    }
}

// upstream: src/dsp/filters_sse2.c GradientUnfilter_SSE2
#[target_feature(enable = "sse2")]
fn gradient_unfilter_sse2(prev: Option<&[u8]>, input: &[u8], out: &mut [u8], width: i32) {
    match prev {
        None => horizontal_unfilter_sse2(None, input, out, width),
        Some(prev) => {
            out[0] = input[0].wrapping_add(prev[0]); // predict from above
            gradient_predict_inverse_sse2(&input[1..], prev, 1, out, 1, width - 1);
        }
    }
}

/// Entry point of [`gradient_unfilter_sse2`] for `webp_unfilters` with
/// `WEBP_FILTER_GRADIENT`.
pub(crate) fn gradient_unfilter(prev: Option<&[u8]>, input: &[u8], out: &mut [u8], width: i32) {
    // SAFETY: `webp_unfilters` calls this entry point only after
    // `features().sse2` selected the SSE2 variant, so the CPU has SSE2.
    unsafe { gradient_unfilter_sse2(prev, input, out, width) }
}

// upstream: src/dsp/filters_sse2.c VP8FiltersInitSSE2 (no counterpart: it only assigns table entries, ADR 0003; the module documentation lists them)
