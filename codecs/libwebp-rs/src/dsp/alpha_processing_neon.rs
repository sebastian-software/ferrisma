// libwebp v1.6.0, src/dsp/alpha_processing_neon.c:
//
// Copyright 2017 Google Inc. All Rights Reserved.
//
// Use of this source code is governed by a BSD-style license
// that can be found in the COPYING file in the root of the source
// tree. An additional intellectual property rights grant can be found
// in the file PATENTS. All contributing project authors may
// be found in the AUTHORS file in the root of the source tree.
// -----------------------------------------------------------------------------
//
// Utilities for processing transparent channel, NEON version.
//
// Author: Skal (pascal.massimino@gmail.com)

//! Translation of `src/dsp/alpha_processing_neon.c` from libwebp v1.6.0.
//!
//! Work package: WP20 (NEON).
//!
//! The NEON variants of the alpha dispatch, extraction and premultiplication
//! of `src/dsp/alpha_processing.c`. Each `_neon` function is the body that
//! upstream's `WebPInitAlphaProcessingNEON` assigns; the safe entry point
//! below it, named after the function without the suffix, is what the
//! dispatch function of `src/dsp/alpha_processing.rs` calls on 64-bit ARM.
//!
//! `WebPInitAlphaProcessingNEON` assigns `WebPApplyAlphaMultiply`,
//! `WebPDispatchAlpha`, `WebPDispatchAlphaToGreen`, `WebPExtractAlpha` and
//! `WebPExtractGreen`; `WebPInitAlphaProcessing` calls it unconditionally on
//! 64-bit ARM (`WEBP_NEON_OMIT_C_CODE`), so the dispatch functions of those five
//! pointers return the NEON entry points there.
//!
//! # Deviations from upstream
//!
//! 1. **Loads, stores and alignment** follow the deviations 1 to 3 of
//!    `src/dsp/neon.rs`. `uint32_t tmp[2]`, which `vst1_u8` fills with the
//!    mask, is an `[u8; 8]` read as two native-endian words.
//! 2. **Pointers and strides** are slices and offsets as in the C functions
//!    of `src/dsp/alpha_processing.rs` (its deviation 6): a row starts at
//!    `j * stride`, and the strides are not negative.
//! 3. **`MULTIPLY_BY_ALPHA`** is a function over the four channels as an
//!    array, indexed by the macro's `ALPHA` and `OTHER` arguments.
//! 4. **One length check per row** (issue #77). `DispatchAlpha_NEON`,
//!    `DispatchAlphaToGreen_NEON`, `ExtractAlpha_NEON` and `ExtractGreen_NEON`
//!    slice each row's input and output once and iterate exact chunks, so the
//!    vector loops have no per-access bounds checks. A short buffer then
//!    panics before the row is written; the bytes are unchanged.
//!
//! # Excluded undefined behavior
//!
//! None.
//!
//! # Checks not applicable
//!
//! 1. **`WEBP_RESTRICT`** has no counterpart: the slices cannot alias.

use core::arch::aarch64::{
    uint8x8_t, uint8x8x4_t, uint16x8_t, vaddq_u16, vand_u8, vdup_n_u8, vdupq_n_u16, vmull_u8,
    vshrn_n_u16, vsraq_n_u16,
};

use crate::dsp::neon::{
    vld1_u8, vld4_u8, vld4q_u8_words, vst1_u8, vst1q_u8, vst4_u8, vst4_u8_words,
};

/// The low byte of a value, as a C conversion to `uint8_t` keeps it.
#[expect(
    clippy::cast_possible_truncation,
    reason = "a C conversion to uint8_t keeps the low eight bits"
)]
#[must_use]
fn low_byte(value: u32) -> u8 {
    value as u8
}

/// A non-negative C `int` as an index; negative values count as zero, as
/// the C loops over them do not run.
#[must_use]
fn count(value: i32) -> usize {
    usize::try_from(value).unwrap_or(0)
}

/// A C stride, which these functions take as not negative.
#[must_use]
fn row_stride(value: i32) -> usize {
    usize::try_from(value).expect("the stride is not negative")
}

//------------------------------------------------------------------------------

// upstream: src/dsp/alpha_processing_neon.c MULTIPLIER
#[must_use]
const fn multiplier(a: u32) -> u32 {
    a * 0x8081
}

// upstream: src/dsp/alpha_processing_neon.c PREMULTIPLY
#[must_use]
const fn premultiply(x: u32, m: u32) -> u32 {
    (x * m) >> 23
}

// upstream: src/dsp/alpha_processing_neon.c MULTIPLY_BY_ALPHA
/// Multiplies the channels 1, 2 and `other` of `v` by the channel `alpha`,
/// divided by 255 with `(v + 1 + (v >> 8)) >> 8`.
#[target_feature(enable = "neon")]
#[must_use]
fn multiply_by_alpha(v: uint8x8x4_t, alpha: usize, other: usize, k_one: uint16x8_t) -> uint8x8x4_t {
    let mut channels: [uint8x8_t; 4] = [v.0, v.1, v.2, v.3];
    let alpha = channels[alpha];
    let r1 = vmull_u8(channels[1], alpha);
    let g1 = vmull_u8(channels[2], alpha);
    let b1 = vmull_u8(channels[other], alpha);
    // we use: v / 255 = (v + 1 + (v >> 8)) >> 8
    let r2 = vsraq_n_u16::<8>(r1, r1);
    let g2 = vsraq_n_u16::<8>(g1, g1);
    let b2 = vsraq_n_u16::<8>(b1, b1);
    let r3 = vaddq_u16(r2, k_one);
    let g3 = vaddq_u16(g2, k_one);
    let b3 = vaddq_u16(b2, k_one);
    channels[1] = vshrn_n_u16::<8>(r3);
    channels[2] = vshrn_n_u16::<8>(g3);
    channels[other] = vshrn_n_u16::<8>(b3);
    uint8x8x4_t(channels[0], channels[1], channels[2], channels[3])
}

// upstream: src/dsp/alpha_processing_neon.c ApplyAlphaMultiply_NEON
#[target_feature(enable = "neon")]
#[expect(
    clippy::similar_names,
    clippy::many_single_char_names,
    reason = "the C names rgba, rgbx, w, h, i, a and x"
)]
fn apply_alpha_multiply_neon(rgba: &mut [u8], alpha_first: bool, w: i32, h: i32, stride: i32) {
    let k_one = vdupq_n_u16(1);
    let w = count(w);
    let stride = row_stride(stride);
    for row in 0..count(h) {
        let rgbx = row * stride;
        let mut i = 0;
        if alpha_first {
            while i + 8 <= w {
                // load aaaa...|rrrr...|gggg...|bbbb...
                let mut rgbx_v = vld4_u8(&rgba[rgbx + 4 * i..]);
                rgbx_v = multiply_by_alpha(rgbx_v, 0, 3, k_one);
                vst4_u8(&mut rgba[rgbx + 4 * i..], rgbx_v);
                i += 8;
            }
        } else {
            while i + 8 <= w {
                let mut rgbx_v = vld4_u8(&rgba[rgbx + 4 * i..]);
                rgbx_v = multiply_by_alpha(rgbx_v, 3, 0, k_one);
                vst4_u8(&mut rgba[rgbx + 4 * i..], rgbx_v);
                i += 8;
            }
        }
        // Finish with left-overs.
        while i < w {
            let rgb = rgbx + usize::from(alpha_first);
            let alpha = rgbx + if alpha_first { 0 } else { 3 };
            let a = u32::from(rgba[alpha + 4 * i]);
            if a != 0xff {
                let mult = multiplier(a);
                for k in 0..3 {
                    let x = u32::from(rgba[rgb + 4 * i + k]);
                    rgba[rgb + 4 * i + k] = low_byte(premultiply(x, mult));
                }
            }
            i += 1;
        }
    }
}

/// Entry point of `ApplyAlphaMultiply_NEON` for `WebPApplyAlphaMultiply`.
pub(crate) fn apply_alpha_multiply(
    rgba: &mut [u8],
    alpha_first: bool,
    w: i32,
    h: i32,
    stride: i32,
) {
    // SAFETY: NEON is in the AArch64 baseline that this module is compiled for,
    // and upstream selects the NEON variant there unconditionally (ADR 0008).
    unsafe { apply_alpha_multiply_neon(rgba, alpha_first, w, h, stride) }
}

//------------------------------------------------------------------------------

/// The C epilogue of `DispatchAlpha_NEON` and `ExtractAlpha_NEON`: whether
/// every byte of `alpha_mask` repeated and of `mask8` is 0xff.
#[target_feature(enable = "neon")]
#[must_use]
fn all_ones(alpha_mask: u32, mask8: uint8x8_t) -> bool {
    let mut tmp = [0_u8; 8];
    vst1_u8(&mut tmp, mask8);
    let mut alpha_mask = alpha_mask.wrapping_mul(0x0101_0101);
    alpha_mask &= u32::from_ne_bytes([tmp[0], tmp[1], tmp[2], tmp[3]]);
    alpha_mask &= u32::from_ne_bytes([tmp[4], tmp[5], tmp[6], tmp[7]]);
    alpha_mask == 0xffff_ffff
}

// upstream: src/dsp/alpha_processing_neon.c DispatchAlpha_NEON
#[target_feature(enable = "neon")]
fn dispatch_alpha_neon(
    alpha: &[u8],
    alpha_stride: i32,
    width: i32,
    height: i32,
    dst: &mut [u8],
    dst_stride: i32,
) -> bool {
    let mut alpha_mask = 0xff_u32;
    let mut mask8 = vdup_n_u8(0xff);
    let width = count(width);
    let alpha_stride = row_stride(alpha_stride);
    let dst_stride = row_stride(dst_stride);
    if width > 0 {
        // We don't know if alpha is first or last in dst[] (depending on rgbA/Argb
        // mode). So we must be sure dst[4*i + 8 - 1] is writable for the store.
        // Hence the test with 'width - 1' instead of just 'width'.
        let vec8 = (width - 1) & !7;
        for j in 0..count(height) {
            // The row's alpha and destination spans, checked once (deviation 4).
            let alpha_row = &alpha[j * alpha_stride..][..width];
            let dst_row = &mut dst[j * dst_stride..][..4 * width - 3];
            let (alpha_head, alpha_tail) = alpha_row.split_at(vec8);
            let (dst_head, dst_tail) = dst_row.split_at_mut(4 * vec8);
            for (a_chunk, d_chunk) in alpha_head
                .as_chunks::<8>()
                .0
                .iter()
                .zip(dst_head.as_chunks_mut::<32>().0)
            {
                let mut rgb_x = vld4_u8(d_chunk);
                let alphas = vld1_u8(a_chunk);
                rgb_x.0 = alphas;
                vst4_u8(d_chunk, rgb_x);
                mask8 = vand_u8(mask8, alphas);
            }
            for (k, &alpha_value) in alpha_tail.iter().enumerate() {
                dst_tail[4 * k] = alpha_value;
                alpha_mask &= u32::from(alpha_value);
            }
        }
    }
    !all_ones(alpha_mask, mask8)
}

/// Entry point of `DispatchAlpha_NEON` for `WebPDispatchAlpha`.
pub(crate) fn dispatch_alpha(
    alpha: &[u8],
    alpha_stride: i32,
    width: i32,
    height: i32,
    dst: &mut [u8],
    dst_stride: i32,
) -> bool {
    // SAFETY: NEON is in the AArch64 baseline that this module is compiled for,
    // and upstream selects the NEON variant there unconditionally (ADR 0008).
    unsafe { dispatch_alpha_neon(alpha, alpha_stride, width, height, dst, dst_stride) }
}

// upstream: src/dsp/alpha_processing_neon.c DispatchAlphaToGreen_NEON
#[target_feature(enable = "neon")]
fn dispatch_alpha_to_green_neon(
    alpha: &[u8],
    alpha_stride: i32,
    width: i32,
    height: i32,
    dst: &mut [u32],
    dst_stride: i32,
) {
    let zero = vdup_n_u8(0);
    // leave A/R/B channels zero'd.
    let mut greens = uint8x8x4_t(zero, zero, zero, zero);
    let width = count(width);
    let alpha_stride = row_stride(alpha_stride);
    let dst_stride = row_stride(dst_stride);
    if width > 0 {
        let vec8 = width & !7;
        for j in 0..count(height) {
            // The row's alpha and destination spans, checked once (deviation 4).
            let (alpha_head, alpha_tail) = alpha[j * alpha_stride..][..width].split_at(vec8);
            let (dst_head, dst_tail) = dst[j * dst_stride..][..width].split_at_mut(vec8);
            for (a_chunk, d_chunk) in alpha_head
                .as_chunks::<8>()
                .0
                .iter()
                .zip(dst_head.as_chunks_mut::<8>().0)
            {
                greens.1 = vld1_u8(a_chunk);
                vst4_u8_words(d_chunk, greens);
            }
            for (&a_val, d_val) in alpha_tail.iter().zip(dst_tail) {
                *d_val = u32::from(a_val) << 8;
            }
        }
    }
}

/// Entry point of `DispatchAlphaToGreen_NEON` for `WebPDispatchAlphaToGreen`.
pub(crate) fn dispatch_alpha_to_green(
    alpha: &[u8],
    alpha_stride: i32,
    width: i32,
    height: i32,
    dst: &mut [u32],
    dst_stride: i32,
) {
    // SAFETY: NEON is in the AArch64 baseline that this module is compiled for,
    // and upstream selects the NEON variant there unconditionally (ADR 0008).
    unsafe { dispatch_alpha_to_green_neon(alpha, alpha_stride, width, height, dst, dst_stride) }
}

// upstream: src/dsp/alpha_processing_neon.c ExtractAlpha_NEON
#[target_feature(enable = "neon")]
fn extract_alpha_neon(
    argb: &[u8],
    argb_stride: i32,
    width: i32,
    height: i32,
    alpha: &mut [u8],
    alpha_stride: i32,
) -> bool {
    let mut alpha_mask = 0xff_u32;
    let mut mask8 = vdup_n_u8(0xff);
    let width = count(width);
    let argb_stride = row_stride(argb_stride);
    let alpha_stride = row_stride(alpha_stride);
    if width > 0 {
        // We don't know if alpha is first or last in dst[] (depending on rgbA/Argb
        // mode). So we must be sure dst[4*i + 8 - 1] is writable for the store.
        // Hence the test with 'width - 1' instead of just 'width'.
        let vec8 = (width - 1) & !7;
        for j in 0..count(height) {
            // The row's source and alpha spans, checked once (deviation 4).
            let (argb_head, argb_tail) =
                argb[j * argb_stride..][..4 * width - 3].split_at(4 * vec8);
            let (alpha_head, alpha_tail) = alpha[j * alpha_stride..][..width].split_at_mut(vec8);
            for (s_chunk, a_chunk) in argb_head
                .as_chunks::<32>()
                .0
                .iter()
                .zip(alpha_head.as_chunks_mut::<8>().0)
            {
                let rgb_x = vld4_u8(s_chunk);
                let alphas = rgb_x.0;
                vst1_u8(a_chunk, alphas);
                mask8 = vand_u8(mask8, alphas);
            }
            for (k, out) in alpha_tail.iter_mut().enumerate() {
                let alpha_value = argb_tail[4 * k];
                *out = alpha_value;
                alpha_mask &= u32::from(alpha_value);
            }
        }
    }
    all_ones(alpha_mask, mask8)
}

/// Entry point of `ExtractAlpha_NEON` for `WebPExtractAlpha`.
pub(crate) fn extract_alpha(
    argb: &[u8],
    argb_stride: i32,
    width: i32,
    height: i32,
    alpha: &mut [u8],
    alpha_stride: i32,
) -> bool {
    // SAFETY: NEON is in the AArch64 baseline that this module is compiled for,
    // and upstream selects the NEON variant there unconditionally (ADR 0008).
    unsafe { extract_alpha_neon(argb, argb_stride, width, height, alpha, alpha_stride) }
}

// upstream: src/dsp/alpha_processing_neon.c ExtractGreen_NEON
#[target_feature(enable = "neon")]
fn extract_green_neon(argb: &[u32], alpha: &mut [u8], size: i32) {
    let size = count(size);
    let vec16 = size & !15;
    // The row's pixels and green bytes, checked once (deviation 4).
    let (argb_head, argb_tail) = argb[..size].split_at(vec16);
    let (alpha_head, alpha_tail) = alpha[..size].split_at_mut(vec16);
    for (s_chunk, a_chunk) in argb_head
        .as_chunks::<16>()
        .0
        .iter()
        .zip(alpha_head.as_chunks_mut::<16>().0)
    {
        let rgb_x = vld4q_u8_words(s_chunk);
        let greens = rgb_x.1;
        vst1q_u8(a_chunk, greens);
    }
    for (&argb_val, out) in argb_tail.iter().zip(alpha_tail) {
        *out = low_byte(argb_val >> 8);
    }
}

/// Entry point of `ExtractGreen_NEON` for `WebPExtractGreen`.
pub(crate) fn extract_green(argb: &[u32], alpha: &mut [u8], size: i32) {
    // SAFETY: NEON is in the AArch64 baseline that this module is compiled for,
    // and upstream selects the NEON variant there unconditionally (ADR 0008).
    unsafe { extract_green_neon(argb, alpha, size) }
}

//------------------------------------------------------------------------------

// upstream: src/dsp/alpha_processing_neon.c WebPInitAlphaProcessingNEON
// The pointer assignments are the dispatch functions of
// `src/dsp/alpha_processing.rs` named in the module documentation (ADR 0008).
