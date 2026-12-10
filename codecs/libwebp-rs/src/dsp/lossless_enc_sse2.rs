// libwebp v1.6.0, src/dsp/lossless_enc_sse2.c:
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
// SSE2 variant of methods for lossless encoder
//
// Author: Skal (pascal.massimino@gmail.com)

//! Translation of `src/dsp/lossless_enc_sse2.c` from libwebp v1.6.0.
//!
//! Work package: WP19 (SIMD x86 encoder).
//!
//! The SSE2 variants of the lossless encoder's transforms, histogram helpers
//! and batch predictors that `VP8LEncDspInitSSE2` assigns, behind the
//! dispatch functions of `src/dsp/lossless_enc.rs` (ADR 0008).
//! `VP8LEncDspInit` runs `VP8LEncDspInitSSE2` when `VP8GetCPUInfo(kSSE2)`
//! holds, so a dispatch function selects these entry points when
//! `features().sse2` holds, after the SSE4.1 and AVX2 variants it may prefer.
//! `VP8LEncDspInitSSE2` assigns:
//!
//! - `VP8LSubtractGreenFromBlueAndRed`: `subtract_green_from_blue_and_red`;
//! - `VP8LTransformColor`: `transform_color`;
//! - `VP8LCollectColorBlueTransforms`: `collect_color_blue_transforms`;
//! - `VP8LCollectColorRedTransforms`: `collect_color_red_transforms`;
//! - `VP8LAddVector`: `add_vector`; `VP8LAddVectorEq`: `add_vector_eq`;
//! - `VP8LCombinedShannonEntropy`: `combined_shannon_entropy` (compiled
//!   because Clang provides `__builtin_ctz`, so `WEBP_HAVE_SLOW_CLZ_CTZ` is
//!   undefined);
//! - `VP8LVectorMismatch`: `vector_mismatch`;
//! - `VP8LBundleColorMap`: `bundle_color_map`;
//! - `VP8LPredictorsSub[0..16]`: `predictor_sub0` to `predictor_sub13`, with
//!   `predictor_sub0` for the sentinels 14 and 15;
//! - the "SSE exports for AVX and above" (`VP8LSubtractGreenFromBlueAndRed_SSE`
//!   and the others, and `VP8LPredictorsSub_SSE`), which
//!   `lossless_enc_avx2.rs` reaches as the `_sse2` functions directly; they
//!   are `pub(crate)` for it.
//!
//! # Deviations from upstream
//!
//! 1. **Unaligned loads and stores** (the class of `common_sse2.rs`,
//!    deviation 1): this file has no aligned access.
//! 2. **Pointers** are slices and positions as in `src/dsp/lossless_enc.rs`:
//!    the batch predictors take the scratch buffer with the positions of the
//!    input row and the row above, and the C pointer increments are indices.
//!    `NULL` as the row above (mode 0) is position 0, which mode 0 does not
//!    read.
//! 3. **Macros** (`CST_5b`, `MK_CST_16`, `GENERATE_PREDICTOR_1`,
//!    `GENERATE_PREDICTOR_2`) are functions and `macro_rules!` of the same
//!    shape; `Average2_m128i` and `GetSumAbsDiff32_SSE2` return their result
//!    instead of writing through a pointer.
//! 4. **Panics on short buffers** come at the vector access, before or after
//!    other writes than in the scalar translation (`common_sse2.rs`,
//!    deviation 3).
//! 5. **One length check per row, exact-chunk iteration, packed GP histogram
//!    indexing, and branchless `CombinedShannonEntropy_SSE2`** (issue #77). All
//!    SSE2 loops in this module slice their input, output, and 256-bin
//!    histogram ranges once and iterate exact chunks (`as_chunks` /
//!    `as_chunks_mut`), eliminating per-access bounds checks and checked
//!    conversions inside the vector loops. `CollectColorBlueTransforms_SSE2`
//!    and `CollectColorRedTransforms_SSE2` pack the 8 bin bytes with
//!    `_mm_packus_epi16` and transfer two `u32` words into GP registers instead
//!    of storing 16 bytes to the stack and loading 8 narrow `u16`s (avoiding
//!    store-to-load forwarding stalls). `CombinedShannonEntropy_SSE2` computes
//!    `sum_x`, `sum_xy` and the bitwise OR of each 16-entry chunk in SSE2 lanes
//!    to skip all-zero chunks, fast-path all-`<256` chunks through
//!    `S_LOG2_TABLE`, and evaluate `<65536` chunks through branchless
//!    `fast_s_log2_u16_branchless`. `PredictorSub0_SSE2` processes 8-pixel
//!    (2×16-byte) chunks with two independent XMM registers before the 4-pixel
//!    remainder. A short buffer then panics before the row is written; the
//!    bytes are unchanged.
//!
//! # Excluded undefined behavior
//!
//! None beyond the C functions': the SSE2 functions compute the C functions'
//! results for every input the library passes (upstream's `-noasm`
//! comparison relies on it). `AddVector_SSE2` and `AddVectorEq_SSE2` assert
//! `size >= 16` and an even size, as C does; the library passes histogram
//! sizes of at least 40.
//!
//! # Checks not applicable
//!
//! 1. **`VP8LEncDspInitSSE2`** only assigns pointers (ADR 0003); its
//!    assignments are the selection in the dispatch functions listed above.

#[cfg(target_arch = "x86")]
use core::arch::x86 as arch;
#[cfg(target_arch = "x86_64")]
use core::arch::x86_64 as arch;

use arch::{
    __m128i, _mm_add_epi8, _mm_add_epi16, _mm_add_epi32, _mm_and_si128, _mm_andnot_si128,
    _mm_avg_epu8, _mm_cmpeq_epi32, _mm_cmpgt_epi16, _mm_cmpgt_epi32, _mm_cvtsi128_si32,
    _mm_movemask_epi8, _mm_mulhi_epi16, _mm_mullo_epi16, _mm_or_si128, _mm_packs_epi16,
    _mm_packs_epi32, _mm_packus_epi16, _mm_sad_epu8, _mm_set1_epi8, _mm_set1_epi16, _mm_set1_epi32,
    _mm_setzero_si128, _mm_shufflehi_epi16, _mm_shufflelo_epi16, _mm_slli_epi16, _mm_slli_epi64,
    _mm_srai_epi16, _mm_srli_epi16, _mm_srli_epi32, _mm_srli_epi64, _mm_srli_si128, _mm_sub_epi8,
    _mm_sub_epi16, _mm_unpackhi_epi8, _mm_unpackhi_epi16, _mm_unpackhi_epi32, _mm_unpacklo_epi8,
    _mm_unpacklo_epi16, _mm_unpacklo_epi32, _mm_xor_si128,
};

use crate::dsp::common_sse2::{loadl_epi64, loadu_si128, storel_epi64, storeu_si128};
use crate::dsp::lossless::VP8LMultipliers;
use crate::dsp::lossless_common::vp8l_fast_s_log2;
use crate::dsp::lossless_enc::{
    S_LOG2_TABLE, fast_s_log2_u16_branchless, vp8l_bundle_color_map_c,
    vp8l_collect_color_blue_transforms_c, vp8l_collect_color_red_transforms_c,
    vp8l_predictors_sub_c, vp8l_subtract_green_from_blue_and_red_c, vp8l_transform_color_c,
};
use crate::dsp::lossless_enc_sse41::count4;
use crate::dsp::lossless_sse2::{at, idx, mm_shuffle, rem_i32};
use crate::webp::format_constants::ARGB_BLACK;

// upstream: src/dsp/lossless_enc_sse2.c CST_5b
/// The multiplier `X`, sign-extended from its byte and pre-shifted by 5.
#[inline]
pub(crate) fn cst_5b(x: u8) -> i32 {
    i32::from((u16::from(x) << 8).cast_signed()) >> 5
}

// upstream: src/dsp/lossless_enc_sse2.c MK_CST_16
/// The 32-bit lane `(HI << 16) | (LO & 0xffff)`, splatted.
#[target_feature(enable = "sse2")]
#[inline]
pub(crate) fn mk_cst_16(hi: i32, lo: i32) -> __m128i {
    _mm_set1_epi32(((hi.cast_unsigned() << 16) | (lo & 0xffff).cast_unsigned()).cast_signed())
}

// upstream: src/dsp/lossless_enc_sse2.c SubtractGreenFromBlueAndRed_SSE2
#[target_feature(enable = "sse2")]
pub(crate) fn subtract_green_from_blue_and_red_sse2(argb_data: &mut [u32], num_pixels: i32) {
    let n = usize::try_from(num_pixels).unwrap_or(0);
    let (chunks, tail) = argb_data[..n].as_chunks_mut::<4>();
    for chunk in chunks {
        let input = loadu_si128(chunk); // argb
        let a = _mm_srli_epi16::<8>(input); // 0 a 0 g
        let b = _mm_shufflelo_epi16::<{ mm_shuffle(2, 2, 0, 0) }>(a);
        let c = _mm_shufflehi_epi16::<{ mm_shuffle(2, 2, 0, 0) }>(b); // 0g0g
        let out = _mm_sub_epi8(input, c);
        storeu_si128(chunk, out);
    }
    // fallthrough and finish off with plain-C
    if !tail.is_empty() {
        vp8l_subtract_green_from_blue_and_red_c(tail, rem_i32(tail.len()));
    }
}

// upstream: src/dsp/lossless_enc_sse2.c TransformColor_SSE2
#[target_feature(enable = "sse2")]
#[expect(clippy::many_single_char_names, reason = "the C register names A to I")]
#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "the C pointer parameter, as in vp8l_transform_color"
)]
pub(crate) fn transform_color_sse2(m: &VP8LMultipliers, argb_data: &mut [u32], num_pixels: i32) {
    let mults_rb = mk_cst_16(cst_5b(m.green_to_red), cst_5b(m.green_to_blue));
    let mults_b2 = mk_cst_16(cst_5b(m.red_to_blue), 0);
    let mask_ag = _mm_set1_epi32(0xff00_ff00_u32.cast_signed()); // alpha-green masks
    let mask_rb = _mm_set1_epi32(0x00ff_00ff); // red-blue masks
    let n = usize::try_from(num_pixels).unwrap_or(0);
    let (chunks, tail) = argb_data[..n].as_chunks_mut::<4>();
    for chunk in chunks {
        let input = loadu_si128(chunk); // argb
        let a = _mm_and_si128(input, mask_ag); // a   0   g   0
        let b = _mm_shufflelo_epi16::<{ mm_shuffle(2, 2, 0, 0) }>(a);
        let c = _mm_shufflehi_epi16::<{ mm_shuffle(2, 2, 0, 0) }>(b); // g0g0
        let d = _mm_mulhi_epi16(c, mults_rb); // x dr  x db1
        let e = _mm_slli_epi16::<8>(input); // r 0   b   0
        let f = _mm_mulhi_epi16(e, mults_b2); // x db2 0   0
        let g = _mm_srli_epi32::<16>(f); // 0 0   x db2
        let h = _mm_add_epi8(g, d); // x dr  x  db
        let i_ = _mm_and_si128(h, mask_rb); // 0 dr  0  db
        let out = _mm_sub_epi8(input, i_);
        storeu_si128(chunk, out);
    }
    // fallthrough and finish off with plain-C
    if !tail.is_empty() {
        vp8l_transform_color_c(m, tail, rem_i32(tail.len()));
    }
}

// upstream: src/dsp/lossless_enc_sse2.c SPAN
const SPAN: i32 = 8;

/// The start of row `y` of a tile, `argb + y * stride` in C.
#[inline]
fn row_start(y: i32, stride: i32) -> usize {
    usize::try_from(i64::from(y) * i64::from(stride)).expect("a tile row lies in its buffer")
}

// upstream: src/dsp/lossless_enc_sse2.c CollectColorBlueTransforms_SSE2
#[target_feature(enable = "sse2")]
pub(crate) fn collect_color_blue_transforms_sse2(
    argb: &[u32],
    stride: i32,
    tile_width: i32,
    tile_height: i32,
    green_to_blue: i32,
    red_to_blue: i32,
    histo: &mut [u32],
) {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "the C (uint16_t) cast in CST_5b"
    )]
    let mults_r = mk_cst_16(cst_5b(red_to_blue as u8), 0);
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "the C (uint16_t) cast in CST_5b"
    )]
    let mults_g = mk_cst_16(0, cst_5b(green_to_blue as u8));
    let mask_g = _mm_set1_epi32(0x0000_ff00); // green mask
    let mask_b = _mm_set1_epi32(0x0000_00ff); // blue mask
    let vec_w = usize::try_from(tile_width).unwrap_or(0) & !7;
    if vec_w > 0 && tile_height > 0 {
        let histo_bins: &mut [u32; 256] = (&mut histo[..256])
            .try_into()
            .expect("histogram has 256 bins");
        for y in 0..tile_height {
            let src = row_start(y, stride);
            for chunk in argb[src..][..vec_w].as_chunks::<8>().0 {
                let in0 = loadu_si128(&chunk[0..4]);
                let in1 = loadu_si128(&chunk[4..8]);
                let a0 = _mm_slli_epi16::<8>(in0); // r 0  | b 0
                let a1 = _mm_slli_epi16::<8>(in1);
                let b0 = _mm_and_si128(in0, mask_g); // 0 0  | g 0
                let b1 = _mm_and_si128(in1, mask_g);
                let c0 = _mm_mulhi_epi16(a0, mults_r); // x db | 0 0
                let c1 = _mm_mulhi_epi16(a1, mults_r);
                let d0 = _mm_mulhi_epi16(b0, mults_g); // 0 0  | x db
                let d1 = _mm_mulhi_epi16(b1, mults_g);
                let e0 = _mm_sub_epi8(in0, d0); // x x  | x b'
                let e1 = _mm_sub_epi8(in1, d1);
                let f0 = _mm_srli_epi32::<16>(c0); // 0 0  | x db
                let f1 = _mm_srli_epi32::<16>(c1);
                let g0 = _mm_sub_epi8(e0, f0); // 0 0  | x b'
                let g1 = _mm_sub_epi8(e1, f1);
                let h0 = _mm_and_si128(g0, mask_b); // 0 0  | 0 b
                let h1 = _mm_and_si128(g1, mask_b);
                let i = _mm_packs_epi32(h0, h1); // 0 b' | 0 b'
                let packed = _mm_packus_epi16(i, i);
                count4(histo_bins, _mm_cvtsi128_si32(packed).cast_unsigned());
                count4(
                    histo_bins,
                    _mm_cvtsi128_si32(_mm_srli_epi64::<32>(packed)).cast_unsigned(),
                );
            }
        }
    }
    let left_over = tile_width & (SPAN - 1);
    if left_over > 0 {
        vp8l_collect_color_blue_transforms_c(
            &argb[idx(tile_width - left_over)..],
            stride,
            left_over,
            tile_height,
            green_to_blue,
            red_to_blue,
            histo,
        );
    }
}

// upstream: src/dsp/lossless_enc_sse2.c CollectColorRedTransforms_SSE2
#[target_feature(enable = "sse2")]
pub(crate) fn collect_color_red_transforms_sse2(
    argb: &[u32],
    stride: i32,
    tile_width: i32,
    tile_height: i32,
    green_to_red: i32,
    histo: &mut [u32],
) {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "the C (uint16_t) cast in CST_5b"
    )]
    let mults_g = mk_cst_16(0, cst_5b(green_to_red as u8));
    let mask_g = _mm_set1_epi32(0x0000_ff00); // green mask
    let mask = _mm_set1_epi32(0xff);
    let vec_w = usize::try_from(tile_width).unwrap_or(0) & !7;
    if vec_w > 0 && tile_height > 0 {
        let histo_bins: &mut [u32; 256] = (&mut histo[..256])
            .try_into()
            .expect("histogram has 256 bins");
        for y in 0..tile_height {
            let src = row_start(y, stride);
            for chunk in argb[src..][..vec_w].as_chunks::<8>().0 {
                let in0 = loadu_si128(&chunk[0..4]);
                let in1 = loadu_si128(&chunk[4..8]);
                let a0 = _mm_and_si128(in0, mask_g); // 0 0  | g 0
                let a1 = _mm_and_si128(in1, mask_g);
                let b0 = _mm_srli_epi32::<16>(in0); // 0 0  | x r
                let b1 = _mm_srli_epi32::<16>(in1);
                let c0 = _mm_mulhi_epi16(a0, mults_g); // 0 0  | x dr
                let c1 = _mm_mulhi_epi16(a1, mults_g);
                let e0 = _mm_sub_epi8(b0, c0); // x x  | x r'
                let e1 = _mm_sub_epi8(b1, c1);
                let f0 = _mm_and_si128(e0, mask); // 0 0  | 0 r'
                let f1 = _mm_and_si128(e1, mask);
                let i = _mm_packs_epi32(f0, f1);
                let packed = _mm_packus_epi16(i, i);
                count4(histo_bins, _mm_cvtsi128_si32(packed).cast_unsigned());
                count4(
                    histo_bins,
                    _mm_cvtsi128_si32(_mm_srli_epi64::<32>(packed)).cast_unsigned(),
                );
            }
        }
    }
    let left_over = tile_width & (SPAN - 1);
    if left_over > 0 {
        vp8l_collect_color_red_transforms_c(
            &argb[idx(tile_width - left_over)..],
            stride,
            left_over,
            tile_height,
            green_to_red,
            histo,
        );
    }
}

// upstream: src/dsp/lossless_enc_sse2.c AddVector_SSE2
#[target_feature(enable = "sse2")]
pub(crate) fn add_vector_sse2(a: &[u32], b: &[u32], out: &mut [u32], size: i32) {
    // Size is, at minimum, NUM_DISTANCE_CODES (40) and may be as large as
    // NUM_LITERAL_CODES (256) + NUM_LENGTH_CODES (24) + (0 or a non-zero power of
    // 2). See the usage in VP8LHistogramAdd().
    debug_assert!(size >= 16);
    debug_assert_eq!(size % 2, 0);
    let n = idx(size);
    let (a16, a_rem) = a[..n].as_chunks::<16>();
    let (b16, b_rem) = b[..n].as_chunks::<16>();
    let (o16, o_rem) = out[..n].as_chunks_mut::<16>();
    for ((ac, bc), oc) in a16.iter().zip(b16).zip(o16) {
        let a0 = loadu_si128(&ac[0..4]);
        let a1 = loadu_si128(&ac[4..8]);
        let a2 = loadu_si128(&ac[8..12]);
        let a3 = loadu_si128(&ac[12..16]);
        let b0 = loadu_si128(&bc[0..4]);
        let b1 = loadu_si128(&bc[4..8]);
        let b2 = loadu_si128(&bc[8..12]);
        let b3 = loadu_si128(&bc[12..16]);
        storeu_si128(&mut oc[0..4], _mm_add_epi32(a0, b0));
        storeu_si128(&mut oc[4..8], _mm_add_epi32(a1, b1));
        storeu_si128(&mut oc[8..12], _mm_add_epi32(a2, b2));
        storeu_si128(&mut oc[12..16], _mm_add_epi32(a3, b3));
    }
    let (a8, a_tail) = a_rem.as_chunks::<8>();
    let (b8, b_tail) = b_rem.as_chunks::<8>();
    let (o8, o_tail) = o_rem.as_chunks_mut::<8>();
    if let ([ac], [bc], [oc]) = (a8, b8, o8) {
        let a0 = loadu_si128(&ac[0..4]);
        let a1 = loadu_si128(&ac[4..8]);
        let b0 = loadu_si128(&bc[0..4]);
        let b1 = loadu_si128(&bc[4..8]);
        storeu_si128(&mut oc[0..4], _mm_add_epi32(a0, b0));
        storeu_si128(&mut oc[4..8], _mm_add_epi32(a1, b1));
    }
    // Match upstream AddVector_SSE2: only `size & 7 == 4` and `size & 7 == 2`
    // are handled; a 6-element tail is left untouched (real histogram sizes
    // are 40 or 280 + 2^k, so `size & 7` is never 6).
    if a_tail.len() == 4 {
        let a0 = loadu_si128(a_tail);
        let b0 = loadu_si128(b_tail);
        storeu_si128(o_tail, _mm_add_epi32(a0, b0));
    } else if a_tail.len() == 2 {
        let a0 = loadl_epi64(a_tail);
        let b0 = loadl_epi64(b_tail);
        storel_epi64(o_tail, _mm_add_epi32(a0, b0));
    }
}

// upstream: src/dsp/lossless_enc_sse2.c AddVectorEq_SSE2
#[target_feature(enable = "sse2")]
pub(crate) fn add_vector_eq_sse2(a: &[u32], out: &mut [u32], size: i32) {
    // Size is, at minimum, NUM_DISTANCE_CODES (40) and may be as large as
    // NUM_LITERAL_CODES (256) + NUM_LENGTH_CODES (24) + (0 or a non-zero power of
    // 2). See the usage in VP8LHistogramAdd().
    debug_assert!(size >= 16);
    debug_assert_eq!(size % 2, 0);
    let n = idx(size);
    let (a16, a_rem) = a[..n].as_chunks::<16>();
    let (o16, o_rem) = out[..n].as_chunks_mut::<16>();
    for (ac, oc) in a16.iter().zip(o16) {
        let a0 = loadu_si128(&ac[0..4]);
        let a1 = loadu_si128(&ac[4..8]);
        let a2 = loadu_si128(&ac[8..12]);
        let a3 = loadu_si128(&ac[12..16]);
        let b0 = loadu_si128(&oc[0..4]);
        let b1 = loadu_si128(&oc[4..8]);
        let b2 = loadu_si128(&oc[8..12]);
        let b3 = loadu_si128(&oc[12..16]);
        storeu_si128(&mut oc[0..4], _mm_add_epi32(a0, b0));
        storeu_si128(&mut oc[4..8], _mm_add_epi32(a1, b1));
        storeu_si128(&mut oc[8..12], _mm_add_epi32(a2, b2));
        storeu_si128(&mut oc[12..16], _mm_add_epi32(a3, b3));
    }
    let (a8, a_tail) = a_rem.as_chunks::<8>();
    let (o8, o_tail) = o_rem.as_chunks_mut::<8>();
    if let ([ac], [oc]) = (a8, o8) {
        let a0 = loadu_si128(&ac[0..4]);
        let a1 = loadu_si128(&ac[4..8]);
        let b0 = loadu_si128(&oc[0..4]);
        let b1 = loadu_si128(&oc[4..8]);
        storeu_si128(&mut oc[0..4], _mm_add_epi32(a0, b0));
        storeu_si128(&mut oc[4..8], _mm_add_epi32(a1, b1));
    }
    // Match upstream AddVectorEq_SSE2: only `size & 7 == 4` and `size & 7 == 2`
    // are handled; a 6-element tail is left untouched.
    if a_tail.len() == 4 {
        let a0 = loadu_si128(a_tail);
        let b0 = loadu_si128(o_tail);
        storeu_si128(o_tail, _mm_add_epi32(a0, b0));
    } else if a_tail.len() == 2 {
        let a0 = loadl_epi64(a_tail);
        let b0 = loadl_epi64(o_tail);
        storel_epi64(o_tail, _mm_add_epi32(a0, b0));
    }
}

/// Packs four 32-bit comparison masks (`0` / `-1`) into a 16-bit lane bitmask.
#[target_feature(enable = "sse2")]
#[inline]
fn movemask_epi32x4(m0: __m128i, m1: __m128i, m2: __m128i, m3: __m128i) -> u32 {
    let p = _mm_packs_epi16(_mm_packs_epi32(m0, m1), _mm_packs_epi32(m2, m3));
    _mm_movemask_epi8(p).cast_unsigned()
}

/// Horizontal bitwise OR of four `u32` lanes.
#[target_feature(enable = "sse2")]
#[inline]
fn hor_epi32(v: __m128i) -> u32 {
    let s = _mm_or_si128(v, _mm_srli_si128::<8>(v));
    let s = _mm_or_si128(s, _mm_srli_si128::<4>(s));
    _mm_cvtsi128_si32(s).cast_unsigned()
}

/// Horizontal wrapping sum of four `u32` lanes.
#[target_feature(enable = "sse2")]
#[inline]
fn hsum_epi32(v: __m128i) -> u32 {
    let s = _mm_add_epi32(v, _mm_srli_si128::<8>(v));
    let s = _mm_add_epi32(s, _mm_srli_si128::<4>(s));
    _mm_cvtsi128_si32(s).cast_unsigned()
}

// upstream: src/dsp/lossless_enc_sse2.c CombinedShannonEntropy_SSE2
#[target_feature(enable = "sse2")]
#[expect(non_snake_case, reason = "the C parameter names X and Y")]
pub(crate) fn combined_shannon_entropy_sse2(X: &[u32], Y: &[u32]) -> u64 {
    let mut ret_x: u64 = 0;
    let mut ret_xy: u64 = 0;
    let zero = _mm_setzero_si128();
    let mut x_total = zero;
    let mut comb_total = zero;

    let x_chunks = X[..256].as_chunks::<16>().0;
    let y_chunks = Y[..256].as_chunks::<16>().0;
    for (xc, yc) in x_chunks.iter().zip(y_chunks) {
        let x0 = loadu_si128(&xc[0..4]);
        let y0 = loadu_si128(&yc[0..4]);
        let x1 = loadu_si128(&xc[4..8]);
        let y1 = loadu_si128(&yc[4..8]);
        let x2 = loadu_si128(&xc[8..12]);
        let y2 = loadu_si128(&yc[8..12]);
        let x3 = loadu_si128(&xc[12..16]);
        let y3 = loadu_si128(&yc[12..16]);
        let xy0 = _mm_add_epi32(x0, y0);
        let xy1 = _mm_add_epi32(x1, y1);
        let xy2 = _mm_add_epi32(x2, y2);
        let xy3 = _mm_add_epi32(x3, y3);

        x_total = _mm_add_epi32(
            x_total,
            _mm_add_epi32(_mm_add_epi32(x0, x1), _mm_add_epi32(x2, x3)),
        );
        comb_total = _mm_add_epi32(
            comb_total,
            _mm_add_epi32(_mm_add_epi32(xy0, xy1), _mm_add_epi32(xy2, xy3)),
        );

        let or_x = _mm_or_si128(_mm_or_si128(x0, x1), _mm_or_si128(x2, x3));
        let or_xy = _mm_or_si128(_mm_or_si128(xy0, xy1), _mm_or_si128(xy2, xy3));
        let bits = hor_epi32(_mm_or_si128(or_x, or_xy));
        if bits == 0 {
            continue;
        }
        if bits < 256 {
            for (&xv, &yv) in xc.iter().zip(yc) {
                let xy = xv.wrapping_add(yv);
                ret_x = ret_x.wrapping_add(S_LOG2_TABLE[(xv & 0xff) as usize]);
                ret_xy = ret_xy.wrapping_add(S_LOG2_TABLE[(xy & 0xff) as usize]);
            }
            continue;
        }
        let mut x_nz = (!movemask_epi32x4(
            _mm_cmpeq_epi32(x0, zero),
            _mm_cmpeq_epi32(x1, zero),
            _mm_cmpeq_epi32(x2, zero),
            _mm_cmpeq_epi32(x3, zero),
        )) & 0xffff;
        let mut comb_nz = (!movemask_epi32x4(
            _mm_cmpeq_epi32(xy0, zero),
            _mm_cmpeq_epi32(xy1, zero),
            _mm_cmpeq_epi32(xy2, zero),
            _mm_cmpeq_epi32(xy3, zero),
        )) & 0xffff;
        if bits < 65_536 {
            while x_nz != 0 {
                let j = (x_nz.trailing_zeros() as usize) & 15;
                ret_x = ret_x.wrapping_add(fast_s_log2_u16_branchless(xc[j]));
                x_nz &= x_nz - 1;
            }
            while comb_nz != 0 {
                let j = (comb_nz.trailing_zeros() as usize) & 15;
                let xy = xc[j].wrapping_add(yc[j]);
                ret_xy = ret_xy.wrapping_add(fast_s_log2_u16_branchless(xy));
                comb_nz &= comb_nz - 1;
            }
        } else {
            while x_nz != 0 {
                let j = (x_nz.trailing_zeros() as usize) & 15;
                ret_x = ret_x.wrapping_add(vp8l_fast_s_log2(xc[j]));
                x_nz &= x_nz - 1;
            }
            while comb_nz != 0 {
                let j = (comb_nz.trailing_zeros() as usize) & 15;
                let xy = xc[j].wrapping_add(yc[j]);
                ret_xy = ret_xy.wrapping_add(vp8l_fast_s_log2(xy));
                comb_nz &= comb_nz - 1;
            }
        }
    }
    let sum_x = hsum_epi32(x_total);
    let sum_xy = hsum_epi32(comb_total);
    let retval = ret_x.wrapping_add(ret_xy);
    vp8l_fast_s_log2(sum_x)
        .wrapping_add(vp8l_fast_s_log2(sum_xy))
        .wrapping_sub(retval)
}

// upstream: src/dsp/lossless_enc_sse2.c VectorMismatch_SSE2
#[target_feature(enable = "sse2")]
pub(crate) fn vector_mismatch_sse2(array1: &[u32], array2: &[u32], length: i32) -> i32 {
    let n = usize::try_from(length).unwrap_or(0);
    let a1 = &array1[..n];
    let a2 = &array2[..n];
    let mut match_len: usize = 0;

    let (c1_8, rem1) = a1.as_chunks::<8>();
    let (c2_8, rem2) = a2.as_chunks::<8>();
    let mut mismatched = false;
    for (x, y) in c1_8.iter().zip(c2_8) {
        let a0 = loadu_si128(&x[0..4]);
        let b0 = loadu_si128(&y[0..4]);
        if _mm_movemask_epi8(_mm_cmpeq_epi32(a0, b0)) != 0xffff {
            mismatched = true;
            break;
        }
        match_len += 4;
        let a1 = loadu_si128(&x[4..8]);
        let b1 = loadu_si128(&y[4..8]);
        if _mm_movemask_epi8(_mm_cmpeq_epi32(a1, b1)) != 0xffff {
            mismatched = true;
            break;
        }
        match_len += 4;
    }
    if !mismatched
        && rem1.len() >= 4
        && _mm_movemask_epi8(_mm_cmpeq_epi32(
            loadu_si128(&rem1[0..4]),
            loadu_si128(&rem2[0..4]),
        )) == 0xffff
    {
        match_len += 4;
    }
    while match_len < n && a1[match_len] == a2[match_len] {
        match_len += 1;
    }
    rem_i32(match_len)
}

// upstream: src/dsp/lossless_enc_sse2.c BundleColorMap_SSE2
#[target_feature(enable = "sse2")]
pub(crate) fn bundle_color_map_sse2(row: &[u8], width: i32, xbits: i32, dst: &mut [u32]) {
    debug_assert!(xbits >= 0);
    debug_assert!(xbits <= 3);
    let n = usize::try_from(width).unwrap_or(0);
    let (row_chunks, row_tail) = row[..n].as_chunks::<16>();
    let d: usize;
    match xbits {
        0 => {
            let ff = _mm_set1_epi16(0xff00_u16.cast_signed());
            let zero = _mm_setzero_si128();
            d = row_chunks.len() * 16;
            let dst_chunks = dst[..d].as_chunks_mut::<16>().0;
            // Store 0xff000000 | (row[x] << 8).
            for (rc, dc) in row_chunks.iter().zip(dst_chunks) {
                let input = loadu_si128(rc);
                let in_lo = _mm_unpacklo_epi8(zero, input);
                let dst0 = _mm_unpacklo_epi16(in_lo, ff);
                let dst1 = _mm_unpackhi_epi16(in_lo, ff);
                let in_hi = _mm_unpackhi_epi8(zero, input);
                let dst2 = _mm_unpacklo_epi16(in_hi, ff);
                let dst3 = _mm_unpackhi_epi16(in_hi, ff);
                storeu_si128(&mut dc[0..4], dst0);
                storeu_si128(&mut dc[4..8], dst1);
                storeu_si128(&mut dc[8..12], dst2);
                storeu_si128(&mut dc[12..16], dst3);
            }
        }
        1 => {
            let ff = _mm_set1_epi16(0xff00_u16.cast_signed());
            let mul = _mm_set1_epi16(0x110);
            d = row_chunks.len() * 8;
            let dst_chunks = dst[..d].as_chunks_mut::<8>().0;
            for (rc, dc) in row_chunks.iter().zip(dst_chunks) {
                // 0a0b | (where a/b are 4 bits).
                let input = loadu_si128(rc);
                let tmp = _mm_mullo_epi16(input, mul); // aba0
                let pack = _mm_and_si128(tmp, ff); // ab00
                let dst0 = _mm_unpacklo_epi16(pack, ff);
                let dst1 = _mm_unpackhi_epi16(pack, ff);
                storeu_si128(&mut dc[0..4], dst0);
                storeu_si128(&mut dc[4..8], dst1);
            }
        }
        2 => {
            let mask_or = _mm_set1_epi32(0xff00_0000_u32.cast_signed());
            let mul_cst = _mm_set1_epi16(0x0104);
            let mask_mul = _mm_set1_epi16(0x0f00);
            d = row_chunks.len() * 4;
            let dst_chunks = dst[..d].as_chunks_mut::<4>().0;
            for (rc, dc) in row_chunks.iter().zip(dst_chunks) {
                // 000a000b000c000d | (where a/b/c/d are 2 bits).
                let input = loadu_si128(rc);
                let mul = _mm_mullo_epi16(input, mul_cst); // 00ab00b000cd00d0
                let tmp = _mm_and_si128(mul, mask_mul); // 00ab000000cd0000
                let shift = _mm_srli_epi32::<12>(tmp); // 00000000ab000000
                let pack = _mm_or_si128(shift, tmp); // 00000000abcd0000
                // Convert to 0xff00**00.
                let res = _mm_or_si128(pack, mask_or);
                storeu_si128(dc, res);
            }
        }
        _ => {
            debug_assert_eq!(xbits, 3);
            d = row_chunks.len() * 2;
            let dst_chunks = dst[..d].as_chunks_mut::<2>().0;
            for (rc, dc) in row_chunks.iter().zip(dst_chunks) {
                // 0000000a00000000b... | (where a/b are 1 bit).
                let input = loadu_si128(rc);
                let shift = _mm_slli_epi64::<7>(input);
                let mv = _mm_movemask_epi8(shift).cast_unsigned();
                dc[0] = 0xff00_0000 | ((mv & 0xff) << 8);
                dc[1] = 0xff00_0000 | (mv & 0xff00);
            }
        }
    }
    if !row_tail.is_empty() {
        vp8l_bundle_color_map_c(row_tail, rem_i32(row_tail.len()), xbits, &mut dst[d..]);
    }
}

//------------------------------------------------------------------------------
// Batch version of Predictor Transform subtraction

// upstream: src/dsp/lossless_enc_sse2.c Average2_m128i
#[target_feature(enable = "sse2")]
#[inline]
pub(crate) fn average2_m128i(a0: __m128i, a1: __m128i) -> __m128i {
    // (a + b) >> 1 = ((a + b + 1) >> 1) - ((a ^ b) & 1)
    let ones = _mm_set1_epi8(1);
    let avg1 = _mm_avg_epu8(a0, a1);
    let one = _mm_and_si128(_mm_xor_si128(a0, a1), ones);
    _mm_sub_epi8(avg1, one)
}

// upstream: src/dsp/lossless_enc_sse2.c PredictorSub0_SSE2
/// Predictor0: `ARGB_BLACK`.
#[target_feature(enable = "sse2")]
pub(crate) fn predictor_sub0_sse2(
    data: &[u32],
    in_pos: usize,
    _upper_pos: usize,
    num_pixels: i32,
    out: &mut [u32],
) {
    let n = usize::try_from(num_pixels).unwrap_or(0);
    let vec_n = n & !3;
    let black = _mm_set1_epi32(ARGB_BLACK.cast_signed());
    if vec_n > 0 {
        let (s8, s_rem) = data[in_pos..][..vec_n].as_chunks::<8>();
        let (d8, d_rem) = out[..vec_n].as_chunks_mut::<8>();
        for (s, d) in s8.iter().zip(d8) {
            let v0 = _mm_sub_epi8(loadu_si128(&s[0..4]), black);
            let v1 = _mm_sub_epi8(loadu_si128(&s[4..8]), black);
            storeu_si128(&mut d[0..4], v0);
            storeu_si128(&mut d[4..8], v1);
        }
        if !s_rem.is_empty() {
            storeu_si128(d_rem, _mm_sub_epi8(loadu_si128(s_rem), black));
        }
    }
    if vec_n < n {
        // C: upper is NULL.
        vp8l_predictors_sub_c(
            0,
            data,
            in_pos + vec_n,
            0,
            rem_i32(n - vec_n),
            &mut out[vec_n..],
        );
    }
}

/// The row a batch predictor reads a neighbor from: the input row (`in` in C)
/// or the row above (`upper`).
#[derive(Clone, Copy)]
pub(crate) enum Row {
    In,
    Upper,
}

/// The base position of the neighbor `delta` pixels from `row`.
#[inline]
pub(crate) fn neighbor_base(row: Row, delta: isize, in_pos: usize, upper_pos: usize) -> usize {
    let base = match row {
        Row::In => in_pos,
        Row::Upper => upper_pos,
    };
    at(base, delta)
}

// upstream: src/dsp/lossless_enc_sse2.c GENERATE_PREDICTOR_1
/// The residual against one neighbor, given by its row and its offset from
/// pixel `i`.
macro_rules! generate_predictor_1 {
    ($x:literal, $name:ident, $row:ident, $delta:literal) => {
        #[target_feature(enable = "sse2")]
        pub(crate) fn $name(
            data: &[u32],
            in_pos: usize,
            upper_pos: usize,
            num_pixels: i32,
            out: &mut [u32],
        ) {
            let n = usize::try_from(num_pixels).unwrap_or(0);
            let vec_n = n & !3;
            if vec_n > 0 {
                let pred_pos = neighbor_base(Row::$row, $delta, in_pos, upper_pos);
                for ((s, p), d) in data[in_pos..][..vec_n]
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .zip(data[pred_pos..][..vec_n].as_chunks::<4>().0)
                    .zip(out[..vec_n].as_chunks_mut::<4>().0)
                {
                    let res = _mm_sub_epi8(loadu_si128(s), loadu_si128(p));
                    storeu_si128(d, res);
                }
            }
            if vec_n < n {
                vp8l_predictors_sub_c(
                    $x,
                    data,
                    in_pos + vec_n,
                    upper_pos + vec_n,
                    rem_i32(n - vec_n),
                    &mut out[vec_n..],
                );
            }
        }
    };
}

// upstream: src/dsp/lossless_enc_sse2.c PredictorSub1_SSE2
generate_predictor_1!(1, predictor_sub1_sse2, In, -1); // Predictor1: L
// upstream: src/dsp/lossless_enc_sse2.c PredictorSub2_SSE2
generate_predictor_1!(2, predictor_sub2_sse2, Upper, 0); // Predictor2: T
// upstream: src/dsp/lossless_enc_sse2.c PredictorSub3_SSE2
generate_predictor_1!(3, predictor_sub3_sse2, Upper, 1); // Predictor3: TR
// upstream: src/dsp/lossless_enc_sse2.c PredictorSub4_SSE2
generate_predictor_1!(4, predictor_sub4_sse2, Upper, -1); // Predictor4: TL

// upstream: src/dsp/lossless_enc_sse2.c PredictorSub5_SSE2
/// Predictor5: avg2(avg2(L, TR), T)
#[target_feature(enable = "sse2")]
#[expect(non_snake_case, reason = "the C register names L, T and TR")]
pub(crate) fn predictor_sub5_sse2(
    data: &[u32],
    in_pos: usize,
    upper_pos: usize,
    num_pixels: i32,
    out: &mut [u32],
) {
    let n = usize::try_from(num_pixels).unwrap_or(0);
    let vec_n = n & !3;
    if vec_n > 0 {
        let in_span = &data[at(in_pos, -1)..][..=vec_n];
        let upper_span = &data[upper_pos..][..=vec_n];
        for ((((l_c, s_c), t_c), tr_c), d) in in_span[..vec_n]
            .as_chunks::<4>()
            .0
            .iter()
            .zip(in_span[1..].as_chunks::<4>().0)
            .zip(upper_span[..vec_n].as_chunks::<4>().0)
            .zip(upper_span[1..].as_chunks::<4>().0)
            .zip(out[..vec_n].as_chunks_mut::<4>().0)
        {
            let L = loadu_si128(l_c);
            let T = loadu_si128(t_c);
            let TR = loadu_si128(tr_c);
            let src = loadu_si128(s_c);
            let avg = average2_m128i(L, TR);
            let pred = average2_m128i(avg, T);
            storeu_si128(d, _mm_sub_epi8(src, pred));
        }
    }
    if vec_n < n {
        vp8l_predictors_sub_c(
            5,
            data,
            in_pos + vec_n,
            upper_pos + vec_n,
            rem_i32(n - vec_n),
            &mut out[vec_n..],
        );
    }
}

// upstream: src/dsp/lossless_enc_sse2.c GENERATE_PREDICTOR_2
/// The residual against the average of two neighbors, each given by its row
/// and its offset from pixel `i`.
macro_rules! generate_predictor_2 {
    ($x:literal, $name:ident, ($a_row:ident, $a_delta:literal), ($b_row:ident, $b_delta:literal)) => {
        #[target_feature(enable = "sse2")]
        pub(crate) fn $name(
            data: &[u32],
            in_pos: usize,
            upper_pos: usize,
            num_pixels: i32,
            out: &mut [u32],
        ) {
            let n = usize::try_from(num_pixels).unwrap_or(0);
            let vec_n = n & !3;
            if vec_n > 0 {
                let a_pos = neighbor_base(Row::$a_row, $a_delta, in_pos, upper_pos);
                let b_pos = neighbor_base(Row::$b_row, $b_delta, in_pos, upper_pos);
                for (((a_c, b_c), s_c), d) in data[a_pos..][..vec_n]
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .zip(data[b_pos..][..vec_n].as_chunks::<4>().0)
                    .zip(data[in_pos..][..vec_n].as_chunks::<4>().0)
                    .zip(out[..vec_n].as_chunks_mut::<4>().0)
                {
                    let pred = average2_m128i(loadu_si128(a_c), loadu_si128(b_c));
                    storeu_si128(d, _mm_sub_epi8(loadu_si128(s_c), pred));
                }
            }
            if vec_n < n {
                vp8l_predictors_sub_c(
                    $x,
                    data,
                    in_pos + vec_n,
                    upper_pos + vec_n,
                    rem_i32(n - vec_n),
                    &mut out[vec_n..],
                );
            }
        }
    };
}

// upstream: src/dsp/lossless_enc_sse2.c PredictorSub6_SSE2
generate_predictor_2!(6, predictor_sub6_sse2, (In, -1), (Upper, -1)); // Predictor6: avg(L, TL)
// upstream: src/dsp/lossless_enc_sse2.c PredictorSub7_SSE2
generate_predictor_2!(7, predictor_sub7_sse2, (In, -1), (Upper, 0)); // Predictor7: avg(L, T)
// upstream: src/dsp/lossless_enc_sse2.c PredictorSub8_SSE2
generate_predictor_2!(8, predictor_sub8_sse2, (Upper, -1), (Upper, 0)); // Predictor8: avg(TL, T)
// upstream: src/dsp/lossless_enc_sse2.c PredictorSub9_SSE2
generate_predictor_2!(9, predictor_sub9_sse2, (Upper, 0), (Upper, 1)); // Predictor9: average(T, TR)

// upstream: src/dsp/lossless_enc_sse2.c PredictorSub10_SSE2
/// Predictor10: avg(avg(L,TL), avg(T, TR)).
#[target_feature(enable = "sse2")]
#[expect(non_snake_case, reason = "the C register names L, TL, T and TR")]
pub(crate) fn predictor_sub10_sse2(
    data: &[u32],
    in_pos: usize,
    upper_pos: usize,
    num_pixels: i32,
    out: &mut [u32],
) {
    let n = usize::try_from(num_pixels).unwrap_or(0);
    let vec_n = n & !3;
    if vec_n > 0 {
        let in_span = &data[at(in_pos, -1)..][..=vec_n];
        let upper_span = &data[at(upper_pos, -1)..][..vec_n + 2];
        for (((((l_c, s_c), tl_c), t_c), tr_c), d) in in_span[..vec_n]
            .as_chunks::<4>()
            .0
            .iter()
            .zip(in_span[1..].as_chunks::<4>().0)
            .zip(upper_span[..vec_n].as_chunks::<4>().0)
            .zip(upper_span[1..=vec_n].as_chunks::<4>().0)
            .zip(upper_span[2..].as_chunks::<4>().0)
            .zip(out[..vec_n].as_chunks_mut::<4>().0)
        {
            let L = loadu_si128(l_c);
            let src = loadu_si128(s_c);
            let TL = loadu_si128(tl_c);
            let T = loadu_si128(t_c);
            let TR = loadu_si128(tr_c);
            let avg_ttr = average2_m128i(T, TR);
            let avg_ltl = average2_m128i(L, TL);
            let avg = average2_m128i(avg_ttr, avg_ltl);
            storeu_si128(d, _mm_sub_epi8(src, avg));
        }
    }
    if vec_n < n {
        vp8l_predictors_sub_c(
            10,
            data,
            in_pos + vec_n,
            upper_pos + vec_n,
            rem_i32(n - vec_n),
            &mut out[vec_n..],
        );
    }
}

// upstream: src/dsp/lossless_enc_sse2.c GetSumAbsDiff32_SSE2
/// Predictor11: select.
#[target_feature(enable = "sse2")]
#[inline]
#[expect(non_snake_case, reason = "the C parameter names A and B")]
fn get_sum_abs_diff32_sse2(A: __m128i, B: __m128i) -> __m128i {
    // We can unpack with any value on the upper 32 bits, provided it's the same
    // on both operands (to that their sum of abs diff is zero). Here we use *A.
    let a_lo = _mm_unpacklo_epi32(A, A);
    let b_lo = _mm_unpacklo_epi32(B, A);
    let a_hi = _mm_unpackhi_epi32(A, A);
    let b_hi = _mm_unpackhi_epi32(B, A);
    let s_lo = _mm_sad_epu8(a_lo, b_lo);
    let s_hi = _mm_sad_epu8(a_hi, b_hi);
    _mm_packs_epi32(s_lo, s_hi)
}

// upstream: src/dsp/lossless_enc_sse2.c PredictorSub11_SSE2
#[target_feature(enable = "sse2")]
#[expect(non_snake_case, reason = "the C register names L, T, TL, A and B")]
pub(crate) fn predictor_sub11_sse2(
    data: &[u32],
    in_pos: usize,
    upper_pos: usize,
    num_pixels: i32,
    out: &mut [u32],
) {
    let n = usize::try_from(num_pixels).unwrap_or(0);
    let vec_n = n & !3;
    if vec_n > 0 {
        let in_span = &data[at(in_pos, -1)..][..=vec_n];
        let upper_span = &data[at(upper_pos, -1)..][..=vec_n];
        for ((((l_c, s_c), tl_c), t_c), d) in in_span[..vec_n]
            .as_chunks::<4>()
            .0
            .iter()
            .zip(in_span[1..].as_chunks::<4>().0)
            .zip(upper_span[..vec_n].as_chunks::<4>().0)
            .zip(upper_span[1..].as_chunks::<4>().0)
            .zip(out[..vec_n].as_chunks_mut::<4>().0)
        {
            let L = loadu_si128(l_c);
            let T = loadu_si128(t_c);
            let TL = loadu_si128(tl_c);
            let src = loadu_si128(s_c);
            let pa = get_sum_abs_diff32_sse2(T, TL); // pa = sum |T-TL|
            let pb = get_sum_abs_diff32_sse2(L, TL); // pb = sum |L-TL|
            let mask = _mm_cmpgt_epi32(pb, pa);
            let A = _mm_and_si128(mask, L);
            let B = _mm_andnot_si128(mask, T);
            let pred = _mm_or_si128(A, B); // pred = (L > T)? L : T
            storeu_si128(d, _mm_sub_epi8(src, pred));
        }
    }
    if vec_n < n {
        vp8l_predictors_sub_c(
            11,
            data,
            in_pos + vec_n,
            upper_pos + vec_n,
            rem_i32(n - vec_n),
            &mut out[vec_n..],
        );
    }
}

// upstream: src/dsp/lossless_enc_sse2.c PredictorSub12_SSE2
/// Predictor12: `ClampedSubSubtractFull`.
#[target_feature(enable = "sse2")]
#[expect(non_snake_case, reason = "the C register names L, T and TL")]
pub(crate) fn predictor_sub12_sse2(
    data: &[u32],
    in_pos: usize,
    upper_pos: usize,
    num_pixels: i32,
    out: &mut [u32],
) {
    let n = usize::try_from(num_pixels).unwrap_or(0);
    let vec_n = n & !3;
    let zero = _mm_setzero_si128();
    if vec_n > 0 {
        let in_span = &data[at(in_pos, -1)..][..=vec_n];
        let upper_span = &data[at(upper_pos, -1)..][..=vec_n];
        for ((((l_c, s_c), tl_c), t_c), d) in in_span[..vec_n]
            .as_chunks::<4>()
            .0
            .iter()
            .zip(in_span[1..].as_chunks::<4>().0)
            .zip(upper_span[..vec_n].as_chunks::<4>().0)
            .zip(upper_span[1..].as_chunks::<4>().0)
            .zip(out[..vec_n].as_chunks_mut::<4>().0)
        {
            let src = loadu_si128(s_c);
            let L = loadu_si128(l_c);
            let L_lo = _mm_unpacklo_epi8(L, zero);
            let L_hi = _mm_unpackhi_epi8(L, zero);
            let T = loadu_si128(t_c);
            let T_lo = _mm_unpacklo_epi8(T, zero);
            let T_hi = _mm_unpackhi_epi8(T, zero);
            let TL = loadu_si128(tl_c);
            let TL_lo = _mm_unpacklo_epi8(TL, zero);
            let TL_hi = _mm_unpackhi_epi8(TL, zero);
            let diff_lo = _mm_sub_epi16(T_lo, TL_lo);
            let diff_hi = _mm_sub_epi16(T_hi, TL_hi);
            let pred_lo = _mm_add_epi16(L_lo, diff_lo);
            let pred_hi = _mm_add_epi16(L_hi, diff_hi);
            let pred = _mm_packus_epi16(pred_lo, pred_hi);
            storeu_si128(d, _mm_sub_epi8(src, pred));
        }
    }
    if vec_n < n {
        vp8l_predictors_sub_c(
            12,
            data,
            in_pos + vec_n,
            upper_pos + vec_n,
            rem_i32(n - vec_n),
            &mut out[vec_n..],
        );
    }
}

// upstream: src/dsp/lossless_enc_sse2.c PredictorSub13_SSE2
/// Predictors13: `ClampedAddSubtractHalf`
#[target_feature(enable = "sse2")]
#[expect(non_snake_case, reason = "the C register names L, T, TL and A4")]
pub(crate) fn predictor_sub13_sse2(
    data: &[u32],
    in_pos: usize,
    upper_pos: usize,
    num_pixels: i32,
    out: &mut [u32],
) {
    let n = usize::try_from(num_pixels).unwrap_or(0);
    let vec_n = n & !3;
    let zero = _mm_setzero_si128();
    if vec_n > 0 {
        let in_span = &data[at(in_pos, -1)..][..=vec_n];
        let upper_span = &data[at(upper_pos, -1)..][..=vec_n];
        for ((((l_c, s_c), tl_c), t_c), d) in in_span[..vec_n]
            .as_chunks::<4>()
            .0
            .iter()
            .zip(in_span[1..].as_chunks::<4>().0)
            .zip(upper_span[..vec_n].as_chunks::<4>().0)
            .zip(upper_span[1..].as_chunks::<4>().0)
            .zip(out[..vec_n].as_chunks_mut::<4>().0)
        {
            let L = loadu_si128(l_c);
            let src = loadu_si128(s_c);
            let T = loadu_si128(t_c);
            let TL = loadu_si128(tl_c);
            // lo.
            let A4_lo = {
                let L_lo = _mm_unpacklo_epi8(L, zero);
                let T_lo = _mm_unpacklo_epi8(T, zero);
                let TL_lo = _mm_unpacklo_epi8(TL, zero);
                let sum_lo = _mm_add_epi16(T_lo, L_lo);
                let avg_lo = _mm_srli_epi16::<1>(sum_lo);
                let A1_lo = _mm_sub_epi16(avg_lo, TL_lo);
                let bit_fix_lo = _mm_cmpgt_epi16(TL_lo, avg_lo);
                let A2_lo = _mm_sub_epi16(A1_lo, bit_fix_lo);
                let A3_lo = _mm_srai_epi16::<1>(A2_lo);
                _mm_add_epi16(avg_lo, A3_lo)
            };
            // hi.
            let A4_hi = {
                let L_hi = _mm_unpackhi_epi8(L, zero);
                let T_hi = _mm_unpackhi_epi8(T, zero);
                let TL_hi = _mm_unpackhi_epi8(TL, zero);
                let sum_hi = _mm_add_epi16(T_hi, L_hi);
                let avg_hi = _mm_srli_epi16::<1>(sum_hi);
                let A1_hi = _mm_sub_epi16(avg_hi, TL_hi);
                let bit_fix_hi = _mm_cmpgt_epi16(TL_hi, avg_hi);
                let A2_hi = _mm_sub_epi16(A1_hi, bit_fix_hi);
                let A3_hi = _mm_srai_epi16::<1>(A2_hi);
                _mm_add_epi16(avg_hi, A3_hi)
            };
            let pred = _mm_packus_epi16(A4_lo, A4_hi);
            storeu_si128(d, _mm_sub_epi8(src, pred));
        }
    }
    if vec_n < n {
        vp8l_predictors_sub_c(
            13,
            data,
            in_pos + vec_n,
            upper_pos + vec_n,
            rem_i32(n - vec_n),
            &mut out[vec_n..],
        );
    }
}

//------------------------------------------------------------------------------
// Entry points (ADR 0008). `VP8LEncDspInitSSE2` assigns these; the dispatch
// functions of `src/dsp/lossless_enc.rs` call them only after
// `features().sse2`, the answer of `VP8GetCPUInfo(kSSE2)`, selected the SSE2
// variant.

/// Entry point of [`subtract_green_from_blue_and_red_sse2`].
pub(crate) fn subtract_green_from_blue_and_red(argb_data: &mut [u32], num_pixels: i32) {
    // SAFETY: called only after `features().sse2` selected the SSE2 variant,
    // so the CPU has SSE2.
    unsafe { subtract_green_from_blue_and_red_sse2(argb_data, num_pixels) }
}

/// Entry point of [`transform_color_sse2`].
#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "the C pointer parameter, as in vp8l_transform_color"
)]
pub(crate) fn transform_color(m: &VP8LMultipliers, argb_data: &mut [u32], num_pixels: i32) {
    // SAFETY: called only after `features().sse2` selected the SSE2 variant,
    // so the CPU has SSE2.
    unsafe { transform_color_sse2(m, argb_data, num_pixels) }
}

/// Entry point of [`collect_color_blue_transforms_sse2`].
pub(crate) fn collect_color_blue_transforms(
    argb: &[u32],
    stride: i32,
    tile_width: i32,
    tile_height: i32,
    green_to_blue: i32,
    red_to_blue: i32,
    histo: &mut [u32],
) {
    // SAFETY: called only after `features().sse2` selected the SSE2 variant,
    // so the CPU has SSE2.
    unsafe {
        collect_color_blue_transforms_sse2(
            argb,
            stride,
            tile_width,
            tile_height,
            green_to_blue,
            red_to_blue,
            histo,
        );
    }
}

/// Entry point of [`collect_color_red_transforms_sse2`].
pub(crate) fn collect_color_red_transforms(
    argb: &[u32],
    stride: i32,
    tile_width: i32,
    tile_height: i32,
    green_to_red: i32,
    histo: &mut [u32],
) {
    // SAFETY: called only after `features().sse2` selected the SSE2 variant,
    // so the CPU has SSE2.
    unsafe {
        collect_color_red_transforms_sse2(
            argb,
            stride,
            tile_width,
            tile_height,
            green_to_red,
            histo,
        );
    }
}

/// Entry point of [`add_vector_sse2`].
pub(crate) fn add_vector(a: &[u32], b: &[u32], out: &mut [u32], size: i32) {
    // SAFETY: called only after `features().sse2` selected the SSE2 variant,
    // so the CPU has SSE2.
    unsafe { add_vector_sse2(a, b, out, size) }
}

/// Entry point of [`add_vector_eq_sse2`].
pub(crate) fn add_vector_eq(a: &[u32], out: &mut [u32], size: i32) {
    // SAFETY: called only after `features().sse2` selected the SSE2 variant,
    // so the CPU has SSE2.
    unsafe { add_vector_eq_sse2(a, out, size) }
}

/// Entry point of [`combined_shannon_entropy_sse2`].
pub(crate) fn combined_shannon_entropy(x: &[u32], y: &[u32]) -> u64 {
    // SAFETY: called only after `features().sse2` selected the SSE2 variant,
    // so the CPU has SSE2.
    unsafe { combined_shannon_entropy_sse2(x, y) }
}

/// Entry point of [`vector_mismatch_sse2`].
pub(crate) fn vector_mismatch(array1: &[u32], array2: &[u32], length: i32) -> i32 {
    // SAFETY: called only after `features().sse2` selected the SSE2 variant,
    // so the CPU has SSE2.
    unsafe { vector_mismatch_sse2(array1, array2, length) }
}

/// Entry point of [`bundle_color_map_sse2`].
pub(crate) fn bundle_color_map(row: &[u8], width: i32, xbits: i32, dst: &mut [u32]) {
    // SAFETY: called only after `features().sse2` selected the SSE2 variant,
    // so the CPU has SSE2.
    unsafe { bundle_color_map_sse2(row, width, xbits, dst) }
}

/// Generates the entry point of an SSE2 batch predictor for
/// `vp8l_predictors_sub`.
macro_rules! predictor_sub_entry {
    ($entry:ident, $body:ident) => {
        #[doc = concat!("Entry point of [`", stringify!($body), "`].")]
        pub(crate) fn $entry(
            data: &[u32],
            in_pos: usize,
            upper_pos: usize,
            num_pixels: i32,
            out: &mut [u32],
        ) {
            // SAFETY: called only after `features().sse2` selected the SSE2
            // variant, so the CPU has SSE2.
            unsafe { $body(data, in_pos, upper_pos, num_pixels, out) }
        }
    };
}

predictor_sub_entry!(predictor_sub0, predictor_sub0_sse2);
predictor_sub_entry!(predictor_sub1, predictor_sub1_sse2);
predictor_sub_entry!(predictor_sub2, predictor_sub2_sse2);
predictor_sub_entry!(predictor_sub3, predictor_sub3_sse2);
predictor_sub_entry!(predictor_sub4, predictor_sub4_sse2);
predictor_sub_entry!(predictor_sub5, predictor_sub5_sse2);
predictor_sub_entry!(predictor_sub6, predictor_sub6_sse2);
predictor_sub_entry!(predictor_sub7, predictor_sub7_sse2);
predictor_sub_entry!(predictor_sub8, predictor_sub8_sse2);
predictor_sub_entry!(predictor_sub9, predictor_sub9_sse2);
predictor_sub_entry!(predictor_sub10, predictor_sub10_sse2);
predictor_sub_entry!(predictor_sub11, predictor_sub11_sse2);
predictor_sub_entry!(predictor_sub12, predictor_sub12_sse2);
predictor_sub_entry!(predictor_sub13, predictor_sub13_sse2);

/// `VP8LPredictorsSub` as `VP8LEncDspInitSSE2` fills it, with
/// `PredictorSub0_SSE2` for the sentinels 14 and 15; it is also
/// `VP8LPredictorsSub_SSE`, the table the AVX2 functions fall back on.
pub(crate) static PREDICTORS_SUB: [crate::dsp::lossless_enc::PredictorSubFunc; 16] = [
    predictor_sub0,
    predictor_sub1,
    predictor_sub2,
    predictor_sub3,
    predictor_sub4,
    predictor_sub5,
    predictor_sub6,
    predictor_sub7,
    predictor_sub8,
    predictor_sub9,
    predictor_sub10,
    predictor_sub11,
    predictor_sub12,
    predictor_sub13,
    predictor_sub0, // <- padding security sentinels
    predictor_sub0,
];

#[cfg(test)]
mod tests {
    use super::{add_vector, add_vector_eq};

    /// Regression test for upstream `AddVector_SSE2` / `AddVectorEq_SSE2` tail
    /// behavior (issues #463, #464, #465): for even `size >= 16`, upstream
    /// processes 16-element blocks, an optional 8-element block (`size & 8`),
    /// and then only `size & 7 == 4` or `size & 7 == 2`, leaving the trailing
    /// 6 elements untouched whenever `size & 7 == 6` (for example `size = 22`
    /// or `size = 30`).
    #[test]
    fn add_vector_sse2_matches_upstream_tail_behavior() {
        if !std::arch::is_x86_feature_detected!("sse2") {
            return;
        }
        for size in (16_usize..=64).step_by(2) {
            let a: Vec<u32> = (0..size)
                .map(|i| {
                    u32::try_from(i)
                        .unwrap()
                        .wrapping_mul(0x0102_0305)
                        .wrapping_add(1)
                })
                .collect();
            let b: Vec<u32> = (0..size)
                .map(|i| {
                    u32::try_from(i)
                        .unwrap()
                        .wrapping_mul(0x0709_0b0d)
                        .wrapping_add(3)
                })
                .collect();
            let updated = if (size & 7) == 6 { size - 6 } else { size };

            let sentinel = 0xdead_beef_u32;
            let mut out = vec![sentinel; size];
            add_vector(&a, &b, &mut out, i32::try_from(size).unwrap());
            let mut expected = vec![sentinel; size];
            for i in 0..updated {
                expected[i] = a[i].wrapping_add(b[i]);
            }
            assert_eq!(
                out, expected,
                "add_vector_sse2 tail mismatch for size {size}"
            );

            let mut out_eq = b.clone();
            add_vector_eq(&a, &mut out_eq, i32::try_from(size).unwrap());
            let mut expected_eq = b.clone();
            for i in 0..updated {
                expected_eq[i] = expected_eq[i].wrapping_add(a[i]);
            }
            assert_eq!(
                out_eq, expected_eq,
                "add_vector_eq_sse2 tail mismatch for size {size}"
            );
        }
    }
}
