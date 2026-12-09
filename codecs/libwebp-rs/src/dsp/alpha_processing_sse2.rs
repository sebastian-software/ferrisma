// libwebp v1.6.0, src/dsp/alpha_processing_sse2.c:
//
// Copyright 2014 Google Inc. All Rights Reserved.
//
// Use of this source code is governed by a BSD-style license
// that can be found in the COPYING file in the root of the source
// tree. An additional intellectual property rights grant can be found
// in the file PATENTS. All contributing project authors may
// be found in the AUTHORS file in the root of the source tree.
// -----------------------------------------------------------------------------
//
// Utilities for processing transparent channel.
//
// Author: Skal (pascal.massimino@gmail.com)

//! Translation of `src/dsp/alpha_processing_sse2.c` from libwebp v1.6.0.
//!
//! Work package: WP18 (SIMD x86 decoder).
//!
//! The SSE2 alpha functions that `WebPInitAlphaProcessingSSE2` assigns, behind
//! the dispatch functions of `src/dsp/alpha_processing.rs` (ADR 0008). Each
//! `#[target_feature]` function keeps the upstream name; each function that
//! the `Init` function assigns to a pointer has a safe `pub(crate)` entry point
//! named after it without the suffix, which the dispatch function calls after
//! testing `features().sse2`. `WebPInitAlphaProcessingSSE2` assigns:
//!
//! - `WebPMultARGBRow`, `WebPMultRow`: `mult_argb_row`, `mult_row`;
//! - `WebPApplyAlphaMultiply`: `apply_alpha_multiply`;
//! - `WebPDispatchAlpha`, `WebPDispatchAlphaToGreen`: `dispatch_alpha`,
//!   `dispatch_alpha_to_green`;
//! - `WebPExtractAlpha`, `WebPExtractGreen`: `extract_alpha`,
//!   `extract_green` (`alpha_processing_sse41.rs` overrides the former);
//! - `WebPHasAlpha8b`, `WebPHasAlpha32b`, `WebPAlphaReplace`:
//!   `has_alpha8b`, `has_alpha32b`, `alpha_replace`.
//!
//! `WebPApplyAlphaMultiply4444` and `WebPPackRGB` keep their C functions. The
//! buffers, strides and lengths follow `src/dsp/alpha_processing.rs` (WP4).
//!
//! # Deviations from upstream
//!
//! 1. **Unaligned loads and stores** (the class of `common_sse2.rs`,
//!    deviation 1): this file has no aligned access.
//! 2. **Cached load-blend-store in `DispatchAlpha_SSE2`** (issue #77).
//!    Upstream writes the alpha bytes with `_mm_maskmoveu_si128`, a
//!    non-temporal store (which also requires an `_mm_sfence` in Rust before
//!    other accesses). The translation instead performs a cached unaligned
//!    load-blend-store (`loadu_si128`, `_mm_andnot_si128`, `_mm_or_si128`,
//!    `storeu_si128`) with the same `alpha_mask` over the same 16-byte spans,
//!    whose non-alpha bytes in the unpacked alpha vectors are zero. The stored
//!    bytes and return value are bit-identical, and no fence is needed.
//! 3. **Vector store bounds.** Because `blend_alpha_si128` loads and stores a
//!    full 16-byte vector, the slice must hold all 16 bytes (as
//!    `_mm_maskmoveu_si128` in Rust already required). The loop bound
//!    `i + 16 <= width - 1` keeps that range within the `4 * width - 3` bytes
//!    ending at the last alpha byte `dst[4 * width - 4]`, so no valid input
//!    reaches the assertion.
//! 4. **Panics on short buffers.** Each vector access slices the exact span it
//!    reads or writes, so a buffer shorter than the function's rows panics at
//!    that slice index, with the message of the scalar translation's index
//!    panic, but possibly before or after other writes than the scalar
//!    function makes (`common_sse2.rs`, deviation 3). Valid inputs never
//!    reach it.
//! 5. **One length check per row and exact-chunk iteration** (issue #77). All
//!    SSE2 loops in this module (`DispatchAlpha_SSE2`,
//!    `DispatchAlphaToGreen_SSE2`, `ExtractAlpha_SSE2`, `ExtractGreen_SSE2`,
//!    `ApplyAlphaMultiply_SSE2`, `HasAlpha8b_SSE2`, `HasAlpha32b_SSE2`,
//!    `AlphaReplace_SSE2`, `MultARGBRow_SSE2` and `MultRow_SSE2`) slice each
//!    row's ranges once and iterate exact chunks (`as_chunks` /
//!    `as_chunks_mut`), eliminating per-access bounds checks inside the vector
//!    loops. `ExtractGreen_SSE2` also packs via 16-bit shifts and
//!    `_mm_packus_epi16` + `0x00ff` mask instead of 32-bit shifts/masks +
//!    `_mm_packs_epi32`, saving two ALU operations per 16 pixels. A short
//!    buffer then panics before the row is written; the bytes are unchanged.
//!
//! # Excluded undefined behavior
//!
//! 1. **Negative strides.** The scalar translation converts the strides with a
//!    checked conversion, so a negative stride panics, as in
//!    `alpha_processing.rs`; this file does the same. Zero and negative
//!    widths, heights and lengths process nothing, as in C.
//!
//! # Checks not applicable
//!
//! 1. **`WebPInitAlphaProcessingSSE2`** only assigns pointers (ADR 0003); its
//!    assignments are the selection in the dispatch functions listed above.
//! 2. **Differential probe.** The parity tests compare each function with the
//!    C translation it replaces (`tests/wp18_alpha.rs`); the reference oracle
//!    has no SSE2 code, and the diagnostic `release-simd` oracle runs the WP4
//!    and WP7 probes against upstream's SSE2.

#[cfg(target_arch = "x86")]
use core::arch::x86 as arch;
#[cfg(target_arch = "x86_64")]
use core::arch::x86_64 as arch;

use arch::{
    __m128i, _mm_add_epi16, _mm_and_si128, _mm_andnot_si128, _mm_cmpeq_epi8, _mm_cmpeq_epi32,
    _mm_movemask_epi8, _mm_mulhi_epu16, _mm_mullo_epi16, _mm_or_si128, _mm_packs_epi32,
    _mm_packus_epi16, _mm_set_epi16, _mm_set_epi32, _mm_set1_epi8, _mm_set1_epi16, _mm_set1_epi32,
    _mm_setzero_si128, _mm_shufflehi_epi16, _mm_shufflelo_epi16, _mm_srai_epi32, _mm_srli_epi16,
    _mm_unpackhi_epi8, _mm_unpackhi_epi16, _mm_unpacklo_epi8, _mm_unpacklo_epi16,
};

use crate::dsp::alpha_processing::{webp_mult_argb_row_c, webp_mult_row_c};
use crate::dsp::common_sse2::{loadl_epi64, loadu_si128, storel_epi64, storeu_si128};

/// A C `int` index or count that the loops keep non-negative, as `usize`.
fn idx(i: i32) -> usize {
    usize::try_from(i).expect("a non-negative index")
}

/// A C `int` stride, which the scalar translation requires to be non-negative.
fn stride(value: i32) -> usize {
    usize::try_from(value).expect("the stride is not negative")
}

/// The low byte of a C `uint32_t`, as a conversion to `uint8_t` keeps it.
#[expect(
    clippy::cast_possible_truncation,
    reason = "a C conversion to uint8_t keeps the low eight bits"
)]
fn low_byte(value: u32) -> u8 {
    value as u8
}

/// The `_MM_SHUFFLE(z, y, x, w)` immediate.
const fn mm_shuffle(z: i32, y: i32, x: i32, w: i32) -> i32 {
    (z << 6) | (y << 4) | (x << 2) | w
}

/// Replaces the bytes of `dst[..16]` selected by `alpha_mask` with the
/// corresponding bytes of `value`, whose unselected bytes are zero.
/// Replaces upstream's non-temporal `_mm_maskmoveu_si128` (deviation 2).
#[target_feature(enable = "sse2")]
#[inline]
fn blend_alpha_si128(value: __m128i, alpha_mask: __m128i, dst: &mut [u8]) {
    let cur = loadu_si128(dst);
    let merged = _mm_or_si128(_mm_andnot_si128(alpha_mask, cur), value);
    storeu_si128(dst, merged);
}

//------------------------------------------------------------------------------

// upstream: src/dsp/alpha_processing_sse2.c DispatchAlpha_SSE2
#[target_feature(enable = "sse2")]
fn dispatch_alpha_sse2(
    alpha: &[u8],
    alpha_stride: i32,
    width: i32,
    height: i32,
    dst: &mut [u8],
    dst_stride: i32,
) -> bool {
    // alpha_and stores an 'and' operation of all the alpha[] values. The final
    // value is not 0xff if any of the alpha[] is not equal to 0xff.
    let mut alpha_and: u32 = 0xff;
    let zero = _mm_setzero_si128();
    let alpha_mask = _mm_set1_epi32(0xff); // to preserve A
    let all_0xff = _mm_set1_epi8(0xff_u8.cast_signed());
    let mut all_alphas16 = all_0xff;
    let mut all_alphas8 = all_0xff;
    let alpha_stride = stride(alpha_stride);
    let dst_stride = stride(dst_stride);
    let width = usize::try_from(width).unwrap_or(0);
    let height = usize::try_from(height).unwrap_or(0);

    // We must be able to access 3 extra bytes after the last written byte
    // 'dst[4 * width - 4]', because we don't know if alpha is the first or the
    // last byte of the quadruplet.
    if width > 0 {
        let vec16 = (width - 1) & !15;
        for j in 0..height {
            // The row's alpha and destination spans, checked once (deviation 5).
            let alpha = &alpha[j * alpha_stride..][..width];
            let dst = &mut dst[j * dst_stride..][..4 * width - 3];
            let (alpha_16, alpha_rem) = alpha.split_at(vec16);
            let (dst_16, dst_rem) = dst.split_at_mut(4 * vec16);
            for (a_chunk, d_chunk) in alpha_16
                .as_chunks::<16>()
                .0
                .iter()
                .zip(dst_16.as_chunks_mut::<64>().0)
            {
                // load 16 alpha bytes
                let a0 = loadu_si128(a_chunk);
                let a1_lo = _mm_unpacklo_epi8(a0, zero);
                let a1_hi = _mm_unpackhi_epi8(a0, zero);
                let a2_lo_lo = _mm_unpacklo_epi16(a1_lo, zero);
                let a2_lo_hi = _mm_unpackhi_epi16(a1_lo, zero);
                let a2_hi_lo = _mm_unpacklo_epi16(a1_hi, zero);
                let a2_hi_hi = _mm_unpackhi_epi16(a1_hi, zero);
                blend_alpha_si128(a2_lo_lo, alpha_mask, &mut d_chunk[0..16]);
                blend_alpha_si128(a2_lo_hi, alpha_mask, &mut d_chunk[16..32]);
                blend_alpha_si128(a2_hi_lo, alpha_mask, &mut d_chunk[32..48]);
                blend_alpha_si128(a2_hi_hi, alpha_mask, &mut d_chunk[48..64]);
                // accumulate 16 alpha 'and' in parallel
                all_alphas16 = _mm_and_si128(all_alphas16, a0);
            }
            let (alpha_tail, dst_tail) = if alpha_rem.len() > 8 {
                // load 8 alpha bytes
                let (a_head, a_tail) = alpha_rem.split_at(8);
                let (d_head, d_tail) = dst_rem.split_at_mut(32);
                let a0 = loadl_epi64(a_head);
                let a1 = _mm_unpacklo_epi8(a0, zero);
                let a2_lo = _mm_unpacklo_epi16(a1, zero);
                let a2_hi = _mm_unpackhi_epi16(a1, zero);
                blend_alpha_si128(a2_lo, alpha_mask, &mut d_head[0..16]);
                blend_alpha_si128(a2_hi, alpha_mask, &mut d_head[16..32]);
                // accumulate 8 alpha 'and' in parallel
                all_alphas8 = _mm_and_si128(all_alphas8, a0);
                (a_tail, d_tail)
            } else {
                (alpha_rem, dst_rem)
            };
            for (k, &alpha_value) in alpha_tail.iter().enumerate() {
                dst_tail[4 * k] = alpha_value;
                alpha_and &= u32::from(alpha_value);
            }
        }
    }
    // Combine the eight alpha 'and' into a 8-bit mask.
    alpha_and &= (_mm_movemask_epi8(_mm_cmpeq_epi8(all_alphas8, all_0xff)) & 0xff).cast_unsigned();
    alpha_and != 0xff || _mm_movemask_epi8(_mm_cmpeq_epi8(all_alphas16, all_0xff)) != 0xffff
}

/// Entry point of [`dispatch_alpha_sse2`] for `webp_dispatch_alpha`.
pub(crate) fn dispatch_alpha(
    alpha: &[u8],
    alpha_stride: i32,
    width: i32,
    height: i32,
    dst: &mut [u8],
    dst_stride: i32,
) -> bool {
    // SAFETY: `webp_dispatch_alpha` calls this entry point only after
    // `features().sse2`, the answer of `VP8GetCPUInfo(kSSE2)`, selected the
    // SSE2 variant, so the CPU has the function's only feature.
    unsafe { dispatch_alpha_sse2(alpha, alpha_stride, width, height, dst, dst_stride) }
}

// upstream: src/dsp/alpha_processing_sse2.c DispatchAlphaToGreen_SSE2
#[target_feature(enable = "sse2")]
fn dispatch_alpha_to_green_sse2(
    alpha: &[u8],
    alpha_stride: i32,
    width: i32,
    height: i32,
    dst: &mut [u32],
    dst_stride: i32,
) {
    let zero = _mm_setzero_si128();
    let alpha_stride = stride(alpha_stride);
    let dst_stride = stride(dst_stride);
    let w = usize::try_from(width).unwrap_or(0);
    if w == 0 {
        return;
    }
    for j in 0..idx(height.max(0)) {
        let (alpha_chunks, alpha_tail) = alpha[j * alpha_stride..][..w].as_chunks::<16>();
        let (dst_chunks, dst_tail) = dst[j * dst_stride..][..w].as_chunks_mut::<16>();
        for (ac, dc) in alpha_chunks.iter().zip(dst_chunks) {
            // process 16 alpha bytes
            let a0 = loadu_si128(ac);
            let a1 = _mm_unpacklo_epi8(zero, a0); // note the 'zero' first!
            let b1 = _mm_unpackhi_epi8(zero, a0);
            let a2_lo = _mm_unpacklo_epi16(a1, zero);
            let b2_lo = _mm_unpacklo_epi16(b1, zero);
            let a2_hi = _mm_unpackhi_epi16(a1, zero);
            let b2_hi = _mm_unpackhi_epi16(b1, zero);
            storeu_si128(&mut dc[0..4], a2_lo);
            storeu_si128(&mut dc[4..8], a2_hi);
            storeu_si128(&mut dc[8..12], b2_lo);
            storeu_si128(&mut dc[12..16], b2_hi);
        }
        for (&a, d) in alpha_tail.iter().zip(dst_tail) {
            *d = u32::from(a) << 8;
        }
    }
}

/// Entry point of [`dispatch_alpha_to_green_sse2`] for
/// `webp_dispatch_alpha_to_green`.
pub(crate) fn dispatch_alpha_to_green(
    alpha: &[u8],
    alpha_stride: i32,
    width: i32,
    height: i32,
    dst: &mut [u32],
    dst_stride: i32,
) {
    // SAFETY: `webp_dispatch_alpha_to_green` calls this entry point only after
    // `features().sse2` selected the SSE2 variant, so the CPU has SSE2.
    unsafe { dispatch_alpha_to_green_sse2(alpha, alpha_stride, width, height, dst, dst_stride) }
}

// upstream: src/dsp/alpha_processing_sse2.c ExtractAlpha_SSE2
#[target_feature(enable = "sse2")]
fn extract_alpha_sse2(
    argb: &[u8],
    argb_stride: i32,
    width: i32,
    height: i32,
    alpha: &mut [u8],
    alpha_stride: i32,
) -> bool {
    // alpha_and stores an 'and' operation of all the alpha[] values. The final
    // value is not 0xff if any of the alpha[] is not equal to 0xff.
    let mut alpha_and: u32 = 0xff;
    let a_mask = _mm_set1_epi32(0xff); // to preserve alpha
    let all_0xff = _mm_set_epi32(0, 0, !0, !0);
    let mut all_alphas = all_0xff;
    let argb_stride = stride(argb_stride);
    let alpha_stride = stride(alpha_stride);
    let w = usize::try_from(width).unwrap_or(0);
    if w == 0 {
        return true;
    }

    // We must be able to access 3 extra bytes after the last written byte
    // 'src[4 * width - 4]', because we don't know if alpha is the first or the
    // last byte of the quadruplet.
    let limit = (w - 1) & !7;
    let row_bytes = 4 * w - 3;

    for j in 0..idx(height.max(0)) {
        let argb_row = &argb[j * argb_stride..][..row_bytes];
        let alpha_row = &mut alpha[j * alpha_stride..][..w];
        let argb_chunks = argb_row[..4 * limit].as_chunks::<32>().0;
        let alpha_chunks = alpha_row[..limit].as_chunks_mut::<8>().0;
        for (src_c, dst_c) in argb_chunks.iter().zip(alpha_chunks) {
            // load 32 argb bytes
            let a0 = loadu_si128(&src_c[0..16]);
            let a1 = loadu_si128(&src_c[16..32]);
            let b0 = _mm_and_si128(a0, a_mask);
            let b1 = _mm_and_si128(a1, a_mask);
            let c0 = _mm_packs_epi32(b0, b1);
            let d0 = _mm_packus_epi16(c0, c0);
            // store
            storel_epi64(dst_c, d0);
            // accumulate eight alpha 'and' in parallel
            all_alphas = _mm_and_si128(all_alphas, d0);
        }
        for i in limit..w {
            let alpha_value = u32::from(argb_row[4 * i]);
            alpha_row[i] = low_byte(alpha_value);
            alpha_and &= alpha_value;
        }
    }
    // Combine the eight alpha 'and' into a 8-bit mask.
    alpha_and &= _mm_movemask_epi8(_mm_cmpeq_epi8(all_alphas, all_0xff)).cast_unsigned();
    alpha_and == 0xff
}

/// Entry point of [`extract_alpha_sse2`] for `webp_extract_alpha`.
pub(crate) fn extract_alpha(
    argb: &[u8],
    argb_stride: i32,
    width: i32,
    height: i32,
    alpha: &mut [u8],
    alpha_stride: i32,
) -> bool {
    // SAFETY: `webp_extract_alpha` calls this entry point only after
    // `features().sse2` selected the SSE2 variant, so the CPU has SSE2.
    unsafe { extract_alpha_sse2(argb, argb_stride, width, height, alpha, alpha_stride) }
}

// upstream: src/dsp/alpha_processing_sse2.c ExtractGreen_SSE2
#[target_feature(enable = "sse2")]
fn extract_green_sse2(argb: &[u32], alpha: &mut [u8], size: i32) {
    let mask = _mm_set1_epi16(0x00ff);
    let n = usize::try_from(size).unwrap_or(0);
    let (argb16, argb_rem) = argb[..n].as_chunks::<16>();
    let (alpha16, alpha_rem) = alpha[..n].as_chunks_mut::<16>();

    for (src_c, dst_c) in argb16.iter().zip(alpha16) {
        let a0 = loadu_si128(&src_c[0..4]);
        let a1 = loadu_si128(&src_c[4..8]);
        let a2 = loadu_si128(&src_c[8..12]);
        let a3 = loadu_si128(&src_c[12..16]);
        let b0 = _mm_srli_epi16::<8>(a0);
        let b1 = _mm_srli_epi16::<8>(a1);
        let b2 = _mm_srli_epi16::<8>(a2);
        let b3 = _mm_srli_epi16::<8>(a3);
        let c0 = _mm_and_si128(_mm_packus_epi16(b0, b1), mask);
        let c1 = _mm_and_si128(_mm_packus_epi16(b2, b3), mask);
        let e = _mm_packus_epi16(c0, c1);
        storeu_si128(dst_c, e);
    }
    let (argb8, argb_tail) = argb_rem.as_chunks::<8>();
    let (alpha8, alpha_tail) = alpha_rem.as_chunks_mut::<8>();
    if let (Some(src_c), Some(dst_c)) = (argb8.first(), alpha8.first_mut()) {
        let a0 = loadu_si128(&src_c[0..4]);
        let a1 = loadu_si128(&src_c[4..8]);
        let b0 = _mm_srli_epi16::<8>(a0);
        let b1 = _mm_srli_epi16::<8>(a1);
        let c = _mm_and_si128(_mm_packus_epi16(b0, b1), mask);
        let e = _mm_packus_epi16(c, c);
        storel_epi64(dst_c, e);
    }
    for (&px, dst) in argb_tail.iter().zip(alpha_tail) {
        *dst = low_byte(px >> 8);
    }
}

/// Entry point of [`extract_green_sse2`] for `webp_extract_green`.
pub(crate) fn extract_green(argb: &[u32], alpha: &mut [u8], size: i32) {
    // SAFETY: `webp_extract_green` calls this entry point only after
    // `features().sse2` selected the SSE2 variant, so the CPU has SSE2.
    unsafe { extract_green_sse2(argb, alpha, size) }
}

//------------------------------------------------------------------------------
// Non-dither premultiplied modes

// upstream: src/dsp/alpha_processing_sse2.c MULTIPLIER
fn multiplier(a: u32) -> u32 {
    a * 0x8081
}

// upstream: src/dsp/alpha_processing_sse2.c PREMULTIPLY
fn premultiply(x: u8, m: u32) -> u8 {
    low_byte((u32::from(x) * m) >> 23)
}

// upstream: src/dsp/alpha_processing_sse2.c APPLY_ALPHA
/// Premultiplies the four pixels at the start of `rgbx`.
/// We can't use a 'const int' for the SHUFFLE value, because it has to be an
/// immediate in the `_mm_shufflexx_epi16()` instruction. We really need a macro.
/// We use: `v / 255 = (v * 0x8081) >> 23`, where `v = alpha * {r,g,b}` is a
/// 16bit value.
#[target_feature(enable = "sse2")]
#[inline]
fn apply_alpha<const SHUFFLE: i32>(
    rgbx: &mut [u8],
    zero: __m128i,
    k_mask: __m128i,
    k_mult: __m128i,
) {
    let argb0 = loadu_si128(rgbx);
    let argb1_lo = _mm_unpacklo_epi8(argb0, zero);
    let argb1_hi = _mm_unpackhi_epi8(argb0, zero);
    let alpha0_lo = _mm_or_si128(argb1_lo, k_mask);
    let alpha0_hi = _mm_or_si128(argb1_hi, k_mask);
    let alpha1_lo = _mm_shufflelo_epi16::<SHUFFLE>(alpha0_lo);
    let alpha1_hi = _mm_shufflelo_epi16::<SHUFFLE>(alpha0_hi);
    let alpha2_lo = _mm_shufflehi_epi16::<SHUFFLE>(alpha1_lo);
    let alpha2_hi = _mm_shufflehi_epi16::<SHUFFLE>(alpha1_hi);
    // alpha2 = [ff a0 a0 a0][ff a1 a1 a1]
    let a0_lo = _mm_mullo_epi16(alpha2_lo, argb1_lo);
    let a0_hi = _mm_mullo_epi16(alpha2_hi, argb1_hi);
    let a1_lo = _mm_mulhi_epu16(a0_lo, k_mult);
    let a1_hi = _mm_mulhi_epu16(a0_hi, k_mult);
    let a2_lo = _mm_srli_epi16::<7>(a1_lo);
    let a2_hi = _mm_srli_epi16::<7>(a1_hi);
    let a3 = _mm_packus_epi16(a2_lo, a2_hi);
    storeu_si128(rgbx, a3);
}

// upstream: src/dsp/alpha_processing_sse2.c ApplyAlphaMultiply_SSE2
#[target_feature(enable = "sse2")]
fn apply_alpha_multiply_sse2(rgba: &mut [u8], alpha_first: bool, w: i32, h: i32, stride_: i32) {
    let zero = _mm_setzero_si128();
    let k_mult = _mm_set1_epi16(0x8081_u16.cast_signed());
    let k_mask = _mm_set_epi16(0, 0xff, 0xff, 0, 0, 0xff, 0xff, 0);
    let row_stride = stride(stride_);
    let width = usize::try_from(w).unwrap_or(0);
    let height = usize::try_from(h).unwrap_or(0);
    if width == 0 || height == 0 {
        return;
    }
    let rgb = usize::from(alpha_first);
    let alpha_idx = if alpha_first { 0 } else { 3 };
    for j in 0..height {
        let row = &mut rgba[j * row_stride..][..4 * width];
        let (chunks, tail) = row.as_chunks_mut::<16>();
        if alpha_first {
            for chunk in chunks {
                apply_alpha::<{ mm_shuffle(0, 0, 0, 1) }>(chunk, zero, k_mask, k_mult);
            }
        } else {
            for chunk in chunks {
                apply_alpha::<{ mm_shuffle(2, 3, 3, 3) }>(chunk, zero, k_mask, k_mult);
            }
        }
        // Finish with left-overs.
        for px in tail.as_chunks_mut::<4>().0 {
            let a = u32::from(px[alpha_idx]);
            if a != 0xff {
                let mult = multiplier(a);
                px[rgb] = premultiply(px[rgb], mult);
                px[rgb + 1] = premultiply(px[rgb + 1], mult);
                px[rgb + 2] = premultiply(px[rgb + 2], mult);
            }
        }
    }
}

/// Entry point of [`apply_alpha_multiply_sse2`] for `webp_apply_alpha_multiply`.
pub(crate) fn apply_alpha_multiply(
    rgba: &mut [u8],
    alpha_first: bool,
    w: i32,
    h: i32,
    stride: i32,
) {
    // SAFETY: `webp_apply_alpha_multiply` calls this entry point only after
    // `features().sse2` selected the SSE2 variant, so the CPU has SSE2.
    unsafe { apply_alpha_multiply_sse2(rgba, alpha_first, w, h, stride) }
}

//------------------------------------------------------------------------------
// Alpha detection

// upstream: src/dsp/alpha_processing_sse2.c HasAlpha8b_SSE2
#[target_feature(enable = "sse2")]
fn has_alpha8b_sse2(src: &[u8], length: i32) -> bool {
    let n = usize::try_from(length).unwrap_or(0);
    let all_0xff = _mm_set1_epi8(0xff_u8.cast_signed());
    let (chunks, tail) = src[..n].as_chunks::<16>();
    for chunk in chunks {
        let v = loadu_si128(chunk);
        let bits = _mm_cmpeq_epi8(v, all_0xff);
        let mask = _mm_movemask_epi8(bits);
        if mask != 0xffff {
            return true;
        }
    }
    tail.iter().any(|&b| b != 0xff)
}

/// Entry point of [`has_alpha8b_sse2`] for `webp_has_alpha8b`.
pub(crate) fn has_alpha8b(src: &[u8], length: i32) -> bool {
    // SAFETY: `webp_has_alpha8b` calls this entry point only after
    // `features().sse2` selected the SSE2 variant, so the CPU has SSE2.
    unsafe { has_alpha8b_sse2(src, length) }
}

// upstream: src/dsp/alpha_processing_sse2.c HasAlpha32b_SSE2
#[target_feature(enable = "sse2")]
fn has_alpha32b_sse2(src: &[u8], length: i32) -> bool {
    let n = usize::try_from(length).unwrap_or(0);
    if n == 0 {
        return false;
    }
    let alpha_mask = _mm_set1_epi32(0xff);
    let all_0xff = _mm_set1_epi8(0xff_u8.cast_signed());
    // We don't know if we can access the last 3 bytes after the last alpha
    // value 'src[4 * length - 4]' (because we don't know if alpha is the first
    // or the last byte of the quadruplet). Hence the '-3' protection below.
    let limit = 4 * n - 3;
    let span = &src[..limit];
    let (chunks64, rem) = span.as_chunks::<64>();
    for c in chunks64 {
        let a0 = loadu_si128(&c[0..16]);
        let a1 = loadu_si128(&c[16..32]);
        let a2 = loadu_si128(&c[32..48]);
        let a3 = loadu_si128(&c[48..64]);
        let b0 = _mm_and_si128(a0, alpha_mask);
        let b1 = _mm_and_si128(a1, alpha_mask);
        let b2 = _mm_and_si128(a2, alpha_mask);
        let b3 = _mm_and_si128(a3, alpha_mask);
        let c0 = _mm_packs_epi32(b0, b1);
        let c1 = _mm_packs_epi32(b2, b3);
        let d = _mm_packus_epi16(c0, c1);
        let bits = _mm_cmpeq_epi8(d, all_0xff);
        let mask = _mm_movemask_epi8(bits);
        if mask != 0xffff {
            return true;
        }
    }
    let (chunks32, tail) = rem.as_chunks::<32>();
    for c in chunks32 {
        let a0 = loadu_si128(&c[0..16]);
        let a1 = loadu_si128(&c[16..32]);
        let b0 = _mm_and_si128(a0, alpha_mask);
        let b1 = _mm_and_si128(a1, alpha_mask);
        let c = _mm_packs_epi32(b0, b1);
        let d = _mm_packus_epi16(c, c);
        let bits = _mm_cmpeq_epi8(d, all_0xff);
        let mask = _mm_movemask_epi8(bits);
        if mask != 0xffff {
            return true;
        }
    }
    let mut i = 0;
    while i < tail.len() {
        if tail[i] != 0xff {
            return true;
        }
        i += 4;
    }
    false
}

/// Entry point of [`has_alpha32b_sse2`] for `webp_has_alpha32b`.
pub(crate) fn has_alpha32b(src: &[u8], length: i32) -> bool {
    // SAFETY: `webp_has_alpha32b` calls this entry point only after
    // `features().sse2` selected the SSE2 variant, so the CPU has SSE2.
    unsafe { has_alpha32b_sse2(src, length) }
}

// upstream: src/dsp/alpha_processing_sse2.c AlphaReplace_SSE2
#[target_feature(enable = "sse2")]
fn alpha_replace_sse2(src: &mut [u32], length: i32, color: u32) {
    let n = usize::try_from(length).unwrap_or(0);
    let m_color = _mm_set1_epi32(color.cast_signed());
    let zero = _mm_setzero_si128();
    let (chunks, tail) = src[..n].as_chunks_mut::<8>();
    for c in chunks {
        let a0 = loadu_si128(&c[0..4]);
        let a1 = loadu_si128(&c[4..8]);
        let b0 = _mm_srai_epi32::<24>(a0);
        let b1 = _mm_srai_epi32::<24>(a1);
        let c0 = _mm_cmpeq_epi32(b0, zero);
        let c1 = _mm_cmpeq_epi32(b1, zero);
        let d0 = _mm_and_si128(c0, m_color);
        let d1 = _mm_and_si128(c1, m_color);
        let e0 = _mm_andnot_si128(c0, a0);
        let e1 = _mm_andnot_si128(c1, a1);
        storeu_si128(&mut c[0..4], _mm_or_si128(d0, e0));
        storeu_si128(&mut c[4..8], _mm_or_si128(d1, e1));
    }
    for px in tail {
        if (*px >> 24) == 0 {
            *px = color;
        }
    }
}

/// Entry point of [`alpha_replace_sse2`] for `webp_alpha_replace`.
pub(crate) fn alpha_replace(src: &mut [u32], length: i32, color: u32) {
    // SAFETY: `webp_alpha_replace` calls this entry point only after
    // `features().sse2` selected the SSE2 variant, so the CPU has SSE2.
    unsafe { alpha_replace_sse2(src, length, color) }
}

// -----------------------------------------------------------------------------
// Apply alpha value to rows

// upstream: src/dsp/alpha_processing_sse2.c MultARGBRow_SSE2
#[target_feature(enable = "sse2")]
fn mult_argb_row_sse2(ptr: &mut [u32], width: i32, inverse: bool) {
    let n = usize::try_from(width).unwrap_or(0);
    if n == 0 {
        return;
    }
    if inverse {
        webp_mult_argb_row_c(ptr, width, inverse);
        return;
    }
    let zero = _mm_setzero_si128();
    let k128 = _mm_set1_epi16(128);
    let k_mult = _mm_set1_epi16(0x0101);
    let k_mask = _mm_set_epi16(0, 0xff, 0, 0, 0, 0xff, 0, 0);
    let (chunks, tail) = ptr[..n].as_chunks_mut::<2>();
    for c in chunks {
        // To compute 'result = (int)(a * x / 255. + .5)', we use:
        //   tmp = a * v + 128, result = (tmp * 0x0101u) >> 16
        let a0 = loadl_epi64(c);
        let a1 = _mm_unpacklo_epi8(a0, zero);
        let a2 = _mm_or_si128(a1, k_mask);
        let a3 = _mm_shufflelo_epi16::<{ mm_shuffle(2, 3, 3, 3) }>(a2);
        let a4 = _mm_shufflehi_epi16::<{ mm_shuffle(2, 3, 3, 3) }>(a3);
        // here, A4 = [ff a0 a0 a0][ff a1 a1 a1]
        let a5 = _mm_mullo_epi16(a4, a1);
        let a6 = _mm_add_epi16(a5, k128);
        let a7 = _mm_mulhi_epu16(a6, k_mult);
        let a10 = _mm_packus_epi16(a7, zero);
        storel_epi64(c, a10);
    }
    if !tail.is_empty() {
        webp_mult_argb_row_c(tail, 1, inverse);
    }
}

/// Entry point of [`mult_argb_row_sse2`] for `webp_mult_argb_row`.
pub(crate) fn mult_argb_row(ptr: &mut [u32], width: i32, inverse: bool) {
    // SAFETY: `webp_mult_argb_row` calls this entry point only after
    // `features().sse2` selected the SSE2 variant, so the CPU has SSE2.
    unsafe { mult_argb_row_sse2(ptr, width, inverse) }
}

// upstream: src/dsp/alpha_processing_sse2.c MultRow_SSE2
#[target_feature(enable = "sse2")]
fn mult_row_sse2(ptr: &mut [u8], alpha: &[u8], width: i32, inverse: bool) {
    let n = usize::try_from(width).unwrap_or(0);
    if n == 0 {
        return;
    }
    if inverse {
        webp_mult_row_c(ptr, alpha, width, inverse);
        return;
    }
    let zero = _mm_setzero_si128();
    let k128 = _mm_set1_epi16(128);
    let k_mult = _mm_set1_epi16(0x0101);
    let (ptr_chunks, ptr_tail) = ptr[..n].as_chunks_mut::<8>();
    let (alpha_chunks, alpha_tail) = alpha[..n].as_chunks::<8>();
    for (pc, ac) in ptr_chunks.iter_mut().zip(alpha_chunks) {
        let v0 = loadl_epi64(pc);
        let a0 = loadl_epi64(ac);
        let v1 = _mm_unpacklo_epi8(v0, zero);
        let a1 = _mm_unpacklo_epi8(a0, zero);
        let v2 = _mm_mullo_epi16(v1, a1);
        let v3 = _mm_add_epi16(v2, k128);
        let v4 = _mm_mulhi_epu16(v3, k_mult);
        let v5 = _mm_packus_epi16(v4, zero);
        storel_epi64(pc, v5);
    }
    if !ptr_tail.is_empty() {
        let rem = i32::try_from(ptr_tail.len()).expect("tail is shorter than 8 bytes");
        webp_mult_row_c(ptr_tail, alpha_tail, rem, inverse);
    }
}

/// Entry point of [`mult_row_sse2`] for `webp_mult_row`.
pub(crate) fn mult_row(ptr: &mut [u8], alpha: &[u8], width: i32, inverse: bool) {
    // SAFETY: `webp_mult_row` calls this entry point only after
    // `features().sse2` selected the SSE2 variant, so the CPU has SSE2.
    unsafe { mult_row_sse2(ptr, alpha, width, inverse) }
}

// upstream: src/dsp/alpha_processing_sse2.c WebPInitAlphaProcessingSSE2 (no counterpart: it only assigns pointers, ADR 0003; the module documentation lists them)
