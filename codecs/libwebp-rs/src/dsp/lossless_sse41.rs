// libwebp v1.6.0, src/dsp/lossless_sse41.c:
//
// Copyright 2021 Google Inc. All Rights Reserved.
//
// Use of this source code is governed by a BSD-style license
// that can be found in the COPYING file in the root of the source
// tree. An additional intellectual property rights grant can be found
// in the file PATENTS. All contributing project authors may
// be found in the AUTHORS file in the root of the source tree.
// -----------------------------------------------------------------------------
//
// SSE41 variant of methods for lossless decoder

//! Translation of `src/dsp/lossless_sse41.c` from libwebp v1.6.0.
//!
//! Work package: WP18 (SIMD x86 decoder).
//!
//! The SSE4.1 color inverse transform and the BGRA-to-RGB and BGRA-to-BGR
//! converters that `VP8LDspInitSSE41` assigns, behind the dispatch functions
//! of `src/dsp/lossless.rs` (ADR 0008). `VP8LDspInit` runs `VP8LDspInitSSE41`
//! only inside its SSE2 branch, so a dispatch function selects these entry
//! points when both `features().sse2` and `features().sse4_1` hold, before the
//! SSE2 variant. `VP8LDspInitSSE41` assigns:
//!
//! - `VP8LTransformColorInverse`: `transform_color_inverse`;
//! - `VP8LConvertBGRAToRGB`: `convert_bgra_to_rgb`;
//! - `VP8LConvertBGRAToBGR`: `convert_bgra_to_bgr`;
//! - the "SSE exports for AVX and above" `VP8LTransformColorInverse_SSE` and
//!   `VP8LConvertBGRAToRGB_SSE`, which `lossless_avx2.rs` reaches directly:
//!   `transform_color_inverse_sse41` is `pub(crate)` for it.
//!
//! # Deviations from upstream
//!
//! 1. **Unaligned loads and stores** (the class of `common_sse2.rs`,
//!    deviation 1): this file has no aligned access.
//! 2. **`ARGB_TO_RGB_SSE41`**, a macro over the caller's `in`, `out`,
//!    `num_pixels` and permutations, is a function that takes them by
//!    reference; `CST` is a function over a multiplier.
//! 3. **Panics on short buffers** come at the vector access, before or after
//!    other writes than in the scalar translation (`common_sse2.rs`,
//!    deviation 3).
//! 4. **One length check per row and disjoint slice splits** (issue #77).
//!    `TransformColorInverse_SSE41`, `ConvertBGRAToRGB_SSE41` and
//!    `ConvertBGRAToBGR_SSE41` slice their input and output once (splitting
//!    `data` around the output slice via `split_at_mut` when in place or
//!    disjoint) and iterate exact chunks, eliminating per-access bounds checks
//!    in the vector loops. A short buffer then panics before the row is
//!    written; the bytes are unchanged.
//!
//! # Excluded undefined behavior
//!
//! None: the SSE4.1 functions compute the C functions' results for every
//! input (upstream's `-noasm` comparison relies on it, and the parity tests
//! cover the full value ranges).
//!
//! # Checks not applicable
//!
//! 1. **`VP8LDspInitSSE41`** only assigns pointers (ADR 0003); its
//!    assignments are the selection in the dispatch functions listed above.
//! 2. **Differential probe.** The parity tests compare each function with the
//!    C translation it replaces (`tests/wp18_lossless.rs`).

#[cfg(target_arch = "x86")]
use core::arch::x86 as arch;
#[cfg(target_arch = "x86_64")]
use core::arch::x86_64 as arch;

use arch::{
    __m128i, _mm_add_epi8, _mm_blend_epi16, _mm_blendv_epi8, _mm_mulhi_epi16, _mm_set1_epi32,
    _mm_setr_epi8, _mm_shuffle_epi8, _mm_shuffle_epi32,
};

use crate::dsp::common_sse2::{loadu_si128, storeu_si128};
use crate::dsp::lossless::{
    VP8LMultipliers, vp8l_convert_bgra_to_bgr_c, vp8l_convert_bgra_to_rgb_c,
    vp8l_transform_color_inverse_c,
};
use crate::dsp::lossless_sse2::{read_disjoint, rem_i32};

//------------------------------------------------------------------------------
// Color-space conversion functions

// upstream: src/dsp/lossless_sse41.c CST
/// sign-extended multiplying constants, pre-shifted by 5.
#[inline]
fn cst(x: u8) -> i32 {
    i32::from((u16::from(x) << 8).cast_signed()) >> 5 // sign-extend
}

// upstream: src/dsp/lossless_sse41.c TransformColorInverse_SSE41
#[target_feature(enable = "sse4.1")]
#[expect(clippy::many_single_char_names, reason = "the C register names A to G")]
#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "the C pointer parameter, as in vp8l_transform_color_inverse"
)]
pub(crate) fn transform_color_inverse_sse41(
    m: &VP8LMultipliers,
    data: &mut [u32],
    src_pos: usize,
    num_pixels: i32,
    dst_pos: usize,
) {
    let mults_rb = _mm_set1_epi32(
        ((cst(m.green_to_red).cast_unsigned() << 16)
            | (cst(m.green_to_blue) & 0xffff).cast_unsigned())
        .cast_signed(),
    );
    let mults_b2 = _mm_set1_epi32(cst(m.red_to_blue));
    let mask_ag = _mm_set1_epi32(0xff00_ff00_u32.cast_signed());
    let perm1 = _mm_setr_epi8(-1, 1, -1, 1, -1, 5, -1, 5, -1, 9, -1, 9, -1, 13, -1, 13);
    let perm2 = _mm_setr_epi8(-1, 2, -1, -1, -1, 6, -1, -1, -1, 10, -1, -1, -1, 14, -1, -1);
    let n = usize::try_from(num_pixels).unwrap_or(0);
    let vec_n = n & !3;
    if vec_n > 0 {
        let mut done = false;
        if let Some(dst_end) = dst_pos.checked_add(vec_n)
            && dst_end <= data.len()
        {
            if src_pos == dst_pos {
                for chunk in data[dst_pos..dst_end].as_chunks_mut::<4>().0 {
                    let a = loadu_si128(chunk);
                    let b = _mm_shuffle_epi8(a, perm1); // argb -> g0g0
                    let c = _mm_mulhi_epi16(b, mults_rb);
                    let d = _mm_add_epi8(a, c);
                    let e = _mm_shuffle_epi8(d, perm2);
                    let f = _mm_mulhi_epi16(e, mults_b2);
                    let g = _mm_add_epi8(d, f);
                    storeu_si128(chunk, _mm_blendv_epi8(g, a, mask_ag));
                }
                done = true;
            } else {
                let (before, rest) = data.split_at_mut(dst_pos);
                let (dst_slice, after) = rest.split_at_mut(vec_n);
                if let Some(src_slice) = read_disjoint(before, after, dst_end, src_pos, vec_n) {
                    for (s, dst_c) in src_slice
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .zip(dst_slice.as_chunks_mut::<4>().0)
                    {
                        let a = loadu_si128(s);
                        let b = _mm_shuffle_epi8(a, perm1); // argb -> g0g0
                        let c = _mm_mulhi_epi16(b, mults_rb);
                        let d = _mm_add_epi8(a, c);
                        let e = _mm_shuffle_epi8(d, perm2);
                        let f = _mm_mulhi_epi16(e, mults_b2);
                        let g = _mm_add_epi8(d, f);
                        storeu_si128(dst_c, _mm_blendv_epi8(g, a, mask_ag));
                    }
                    done = true;
                }
            }
        }
        if !done {
            let mut i = 0;
            while i < vec_n {
                let a = loadu_si128(&data[src_pos + i..]);
                let b = _mm_shuffle_epi8(a, perm1); // argb -> g0g0
                let c = _mm_mulhi_epi16(b, mults_rb);
                let d = _mm_add_epi8(a, c);
                let e = _mm_shuffle_epi8(d, perm2);
                let f = _mm_mulhi_epi16(e, mults_b2);
                let g = _mm_add_epi8(d, f);
                let out = _mm_blendv_epi8(g, a, mask_ag);
                storeu_si128(&mut data[dst_pos + i..], out);
                i += 4;
            }
        }
    }
    // Fall-back to C-version for left-overs.
    if vec_n < n {
        vp8l_transform_color_inverse_c(
            m,
            data,
            src_pos + vec_n,
            rem_i32(n - vec_n),
            dst_pos + vec_n,
        );
    }
}

/// Entry point of [`transform_color_inverse_sse41`] for
/// `vp8l_transform_color_inverse`.
#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "the C pointer parameter, as in vp8l_transform_color_inverse"
)]
pub(crate) fn transform_color_inverse(
    m: &VP8LMultipliers,
    data: &mut [u32],
    src_pos: usize,
    num_pixels: i32,
    dst_pos: usize,
) {
    // SAFETY: `vp8l_transform_color_inverse` calls this entry point only after
    // `features().sse2` and `features().sse4_1`, the answers of
    // `VP8GetCPUInfo(kSSE2)` and `VP8GetCPUInfo(kSSE4_1)`, selected the SSE4.1
    // variant, so the CPU has SSE4.1, which the function requires.
    unsafe { transform_color_inverse_sse41(m, data, src_pos, num_pixels, dst_pos) }
}

//------------------------------------------------------------------------------

// upstream: src/dsp/lossless_sse41.c ARGB_TO_RGB_SSE41
/// Converts blocks of 16 pixels from `src` to 48 bytes in `dst` with the four
/// permutations, returning the remaining slices.
#[target_feature(enable = "sse4.1")]
#[inline]
fn argb_to_rgb_sse41<'s, 'd>(
    src: &'s [u32],
    dst: &'d mut [u8],
    num_pixels: i32,
    perm: &[__m128i; 4],
) -> (&'s [u32], &'d mut [u8]) {
    let n = usize::try_from(num_pixels).unwrap_or(0);
    let vec_n = n & !15;
    let (src_head, src_tail) = src[..n].split_at(vec_n);
    let (dst_head, dst_tail) = dst[..3 * n].split_at_mut(3 * vec_n);
    for (s, d) in src_head
        .as_chunks::<16>()
        .0
        .iter()
        .zip(dst_head.as_chunks_mut::<48>().0)
    {
        let in0 = loadu_si128(&s[0..4]);
        let in1 = loadu_si128(&s[4..8]);
        let in2 = loadu_si128(&s[8..12]);
        let in3 = loadu_si128(&s[12..16]);
        let a0 = _mm_shuffle_epi8(in0, perm[0]);
        let a1 = _mm_shuffle_epi8(in1, perm[1]);
        let a2 = _mm_shuffle_epi8(in2, perm[2]);
        let a3 = _mm_shuffle_epi8(in3, perm[3]);
        let b0 = _mm_blend_epi16::<0xc0>(a0, a1);
        let b1 = _mm_blend_epi16::<0xf0>(a1, a2);
        let b2 = _mm_blend_epi16::<0xfc>(a2, a3);
        storeu_si128(&mut d[0..16], b0);
        storeu_si128(&mut d[16..32], b1);
        storeu_si128(&mut d[32..48], b2);
    }
    (src_tail, dst_tail)
}

// upstream: src/dsp/lossless_sse41.c ConvertBGRAToRGB_SSE41
#[target_feature(enable = "sse4.1")]
fn convert_bgra_to_rgb_sse41(src: &[u32], num_pixels: i32, dst: &mut [u8]) {
    let perm0 = _mm_setr_epi8(2, 1, 0, 6, 5, 4, 10, 9, 8, 14, 13, 12, -1, -1, -1, -1);
    let perm1 = _mm_shuffle_epi32::<0x39>(perm0);
    let perm2 = _mm_shuffle_epi32::<0x4e>(perm0);
    let perm3 = _mm_shuffle_epi32::<0x93>(perm0);

    let (src_tail, dst_tail) =
        argb_to_rgb_sse41(src, dst, num_pixels, &[perm0, perm1, perm2, perm3]);

    // left-overs
    if !src_tail.is_empty() {
        vp8l_convert_bgra_to_rgb_c(src_tail, rem_i32(src_tail.len()), dst_tail);
    }
}

/// Entry point of [`convert_bgra_to_rgb_sse41`] for `vp8l_convert_bgra_to_rgb`.
pub(crate) fn convert_bgra_to_rgb(src: &[u32], num_pixels: i32, dst: &mut [u8]) {
    // SAFETY: `vp8l_convert_bgra_to_rgb` calls this entry point only after
    // `features().sse2` and `features().sse4_1` selected the SSE4.1 variant,
    // so the CPU has SSE4.1, which the function requires.
    unsafe { convert_bgra_to_rgb_sse41(src, num_pixels, dst) }
}

// upstream: src/dsp/lossless_sse41.c ConvertBGRAToBGR_SSE41
#[target_feature(enable = "sse4.1")]
fn convert_bgra_to_bgr_sse41(src: &[u32], num_pixels: i32, dst: &mut [u8]) {
    let perm0 = _mm_setr_epi8(0, 1, 2, 4, 5, 6, 8, 9, 10, 12, 13, 14, -1, -1, -1, -1);
    let perm1 = _mm_shuffle_epi32::<0x39>(perm0);
    let perm2 = _mm_shuffle_epi32::<0x4e>(perm0);
    let perm3 = _mm_shuffle_epi32::<0x93>(perm0);

    let (src_tail, dst_tail) =
        argb_to_rgb_sse41(src, dst, num_pixels, &[perm0, perm1, perm2, perm3]);

    // left-overs
    if !src_tail.is_empty() {
        vp8l_convert_bgra_to_bgr_c(src_tail, rem_i32(src_tail.len()), dst_tail);
    }
}

/// Entry point of [`convert_bgra_to_bgr_sse41`] for `vp8l_convert_bgra_to_bgr`.
pub(crate) fn convert_bgra_to_bgr(src: &[u32], num_pixels: i32, dst: &mut [u8]) {
    // SAFETY: `vp8l_convert_bgra_to_bgr` calls this entry point only after
    // `features().sse2` and `features().sse4_1` selected the SSE4.1 variant,
    // so the CPU has SSE4.1, which the function requires.
    unsafe { convert_bgra_to_bgr_sse41(src, num_pixels, dst) }
}

// upstream: src/dsp/lossless_sse41.c VP8LDspInitSSE41 (no counterpart: it only assigns pointers, ADR 0003; the module documentation lists them)
