// libwebp v1.6.0, src/dsp/lossless_enc_avx2.c:
//
// Copyright 2025 Google Inc. All Rights Reserved.
//
// Use of this source code is governed by a BSD-style license
// that can be found in the COPYING file in the root of the source
// tree. An additional intellectual property rights grant can be found
// in the file PATENTS. All contributing project authors may
// be found in the AUTHORS file in the root of the source tree.
// -----------------------------------------------------------------------------
//
// AVX2 variant of methods for lossless encoder
//
// Author: Vincent Rabaud (vrabaud@google.com)

//! Translation of `src/dsp/lossless_enc_avx2.c` from libwebp v1.6.0.
//!
//! Work package: WP19 (SIMD x86 encoder).
//!
//! The AVX2 variants that `VP8LEncDspInitAVX2` assigns, behind the dispatch
//! functions of `src/dsp/lossless_enc.rs` (ADR 0008). `VP8LEncDspInit` runs
//! `VP8LEncDspInitAVX2` only inside its SSE2 and SSE4.1 branches, so a
//! dispatch function selects these entry points when `features().sse2`,
//! `features().sse4_1` and `features().avx2` hold. `VP8LEncDspInitAVX2`
//! assigns `VP8LSubtractGreenFromBlueAndRed`, `VP8LTransformColor`,
//! `VP8LCollectColorBlueTransforms`, `VP8LCollectColorRedTransforms`,
//! `VP8LAddVector`, `VP8LAddVectorEq`, `VP8LCombinedShannonEntropy`,
//! `VP8LVectorMismatch`, `VP8LBundleColorMap` and `VP8LPredictorsSub[0..16]`
//! (with `PredictorSub0_AVX2` for the sentinels).
//!
//! The left-overs go to the "SSE exports" (`VP8LSubtractGreenFromBlueAndRed_SSE`
//! and the others) as upstream's `Init` functions leave them on an AVX2
//! machine: `VP8LEncDspInitSSE41` replaces the subtract-green and the two
//! collect exports with its SSE4.1 functions, `VP8LEncDspInitSSE2` sets the
//! others and copies its `VP8LPredictorsSub` table to `VP8LPredictorsSub_SSE`.
//! The translation calls those functions directly.
//!
//! # Deviations from upstream
//!
//! 1. **Unaligned loads and stores** through the checked `loadu_si256` and
//!    `storeu_si256` of `lossless_avx2.rs` and the 128-bit ones of
//!    `common_sse2.rs`; this file has no aligned access.
//!    `_mm256_storeu2_m128i(hi, lo, a)` is the two 128-bit stores of the low
//!    and the high half, which write the same bytes.
//! 2. **Pointers** are slices and positions as in `lossless_enc_sse2.rs`
//!    (its deviation 2).
//! 3. **Macros** as in `lossless_enc_sse2.rs` (its deviation 3).
//! 4. **One length check per row, exact-chunk iteration, packed GP histogram
//!    indexing, and branchless `CombinedShannonEntropy_AVX2`** (issue #77). All
//!    AVX2 loops slice their input, output, and 256-bin histogram ranges once
//!    and iterate exact chunks (`as_chunks` / `as_chunks_mut`), eliminating
//!    per-access bounds checks inside the vector loops.
//!    `CollectColorBlueTransforms_AVX2` and `CollectColorRedTransforms_AVX2`
//!    pack each lane's four bin bytes with `_mm256_shuffle_epi8` and transfer
//!    two `u32` words to GP registers instead of storing 32 bytes to the stack
//!    and loading 8 individual bytes (avoiding store-to-load forwarding
//!    stalls). `CombinedShannonEntropy_AVX2` computes `sum_x`, `sum_xy` and the
//!    bitwise OR of each 32-entry chunk in AVX2 lanes to skip all-zero chunks,
//!    fast-path all-`<256` chunks through `S_LOG2_TABLE`, and evaluate `<65536`
//!    chunks through branchless `fast_s_log2_u16_branchless`. A short buffer
//!    then panics before the row is written; the bytes are unchanged.
//!
//! # Excluded undefined behavior
//!
//! None beyond the C functions': `AddVector_AVX2` and `AddVectorEq_AVX2`
//! assert `size >= 32` and an even size, as C does; the library passes
//! histogram sizes of at least 40.
//!
//! # Checks not applicable
//!
//! 1. **`VP8LEncDspInitAVX2`** only assigns pointers (ADR 0003); its
//!    assignments are the selection in the dispatch functions.

#[cfg(target_arch = "x86")]
use core::arch::x86 as arch;
#[cfg(target_arch = "x86_64")]
use core::arch::x86_64 as arch;

use arch::{
    __m256i, _mm_add_epi32, _mm_cvtsi128_si32, _mm_or_si128, _mm_srli_si128, _mm256_add_epi8,
    _mm256_add_epi16, _mm256_add_epi32, _mm256_and_si256, _mm256_andnot_si256, _mm256_avg_epu8,
    _mm256_castsi256_si128, _mm256_cmpeq_epi32, _mm256_cmpgt_epi16, _mm256_cmpgt_epi32,
    _mm256_extracti128_si256, _mm256_madd_epi16, _mm256_movemask_epi8, _mm256_mulhi_epi16,
    _mm256_mullo_epi16, _mm256_or_si256, _mm256_packs_epi16, _mm256_packs_epi32,
    _mm256_packus_epi16, _mm256_permutevar8x32_epi32, _mm256_sad_epu8, _mm256_set_epi8,
    _mm256_set_epi32, _mm256_set1_epi8, _mm256_set1_epi16, _mm256_set1_epi32, _mm256_setr_epi8,
    _mm256_setzero_si256, _mm256_shuffle_epi8, _mm256_slli_epi16, _mm256_slli_epi64,
    _mm256_srai_epi16, _mm256_srli_epi16, _mm256_srli_epi32, _mm256_sub_epi8, _mm256_sub_epi16,
    _mm256_unpackhi_epi8, _mm256_unpackhi_epi16, _mm256_unpackhi_epi32, _mm256_unpacklo_epi8,
    _mm256_unpacklo_epi16, _mm256_unpacklo_epi32, _mm256_xor_si256,
};

use crate::dsp::common_sse2::storeu_si128;
use crate::dsp::lossless::VP8LMultipliers;
use crate::dsp::lossless_avx2::{loadu_si256, storeu_si256};
use crate::dsp::lossless_common::vp8l_fast_s_log2;
use crate::dsp::lossless_enc::{S_LOG2_TABLE, fast_s_log2_u16_branchless};
use crate::dsp::lossless_enc_sse2::{
    Row, bundle_color_map_sse2, cst_5b, neighbor_base, predictor_sub0_sse2, predictor_sub1_sse2,
    predictor_sub2_sse2, predictor_sub3_sse2, predictor_sub4_sse2, predictor_sub5_sse2,
    predictor_sub6_sse2, predictor_sub7_sse2, predictor_sub8_sse2, predictor_sub9_sse2,
    predictor_sub10_sse2, predictor_sub11_sse2, predictor_sub12_sse2, predictor_sub13_sse2,
    transform_color_sse2,
};
use crate::dsp::lossless_enc_sse41::{
    collect_color_blue_transforms_sse41, collect_color_red_transforms_sse41, count4,
    subtract_green_from_blue_and_red_sse41,
};
use crate::dsp::lossless_sse2::{at, idx, rem_i32};
use crate::webp::format_constants::ARGB_BLACK;

// upstream: src/dsp/lossless_enc_avx2.c MK_CST_16
#[target_feature(enable = "avx2")]
#[inline]
fn mk_cst_16(hi: i32, lo: i32) -> __m256i {
    _mm256_set1_epi32(((hi.cast_unsigned() << 16) | (lo & 0xffff).cast_unsigned()).cast_signed())
}

/// `VP8LPredictorsSub_SSE[mode]`: the SSE2 table that `VP8LEncDspInitSSE2`
/// copies, with `PredictorSub0_SSE2` for the sentinels.
#[target_feature(enable = "avx2")]
fn predictors_sub_sse(
    mode: usize,
    data: &[u32],
    in_pos: usize,
    upper_pos: usize,
    num_pixels: i32,
    out: &mut [u32],
) {
    match mode {
        1 => predictor_sub1_sse2(data, in_pos, upper_pos, num_pixels, out),
        2 => predictor_sub2_sse2(data, in_pos, upper_pos, num_pixels, out),
        3 => predictor_sub3_sse2(data, in_pos, upper_pos, num_pixels, out),
        4 => predictor_sub4_sse2(data, in_pos, upper_pos, num_pixels, out),
        5 => predictor_sub5_sse2(data, in_pos, upper_pos, num_pixels, out),
        6 => predictor_sub6_sse2(data, in_pos, upper_pos, num_pixels, out),
        7 => predictor_sub7_sse2(data, in_pos, upper_pos, num_pixels, out),
        8 => predictor_sub8_sse2(data, in_pos, upper_pos, num_pixels, out),
        9 => predictor_sub9_sse2(data, in_pos, upper_pos, num_pixels, out),
        10 => predictor_sub10_sse2(data, in_pos, upper_pos, num_pixels, out),
        11 => predictor_sub11_sse2(data, in_pos, upper_pos, num_pixels, out),
        12 => predictor_sub12_sse2(data, in_pos, upper_pos, num_pixels, out),
        13 => predictor_sub13_sse2(data, in_pos, upper_pos, num_pixels, out),
        _ => predictor_sub0_sse2(data, in_pos, upper_pos, num_pixels, out),
    }
}

// upstream: src/dsp/lossless_enc_avx2.c SubtractGreenFromBlueAndRed_AVX2
#[target_feature(enable = "avx2")]
pub(crate) fn subtract_green_from_blue_and_red_avx2(argb_data: &mut [u32], num_pixels: i32) {
    let k_cst_shuffle = _mm256_set_epi8(
        -1, 29, -1, 29, -1, 25, -1, 25, -1, 21, -1, 21, -1, 17, -1, 17, -1, 13, -1, 13, -1, 9, -1,
        9, -1, 5, -1, 5, -1, 1, -1, 1,
    );
    let n = usize::try_from(num_pixels).unwrap_or(0);
    let (chunks, tail) = argb_data[..n].as_chunks_mut::<8>();
    for chunk in chunks {
        let input = loadu_si256(chunk); // argb
        let in_0g0g = _mm256_shuffle_epi8(input, k_cst_shuffle);
        let out = _mm256_sub_epi8(input, in_0g0g);
        storeu_si256(chunk, out);
    }
    // fallthrough and finish off with plain-SSE
    if !tail.is_empty() {
        subtract_green_from_blue_and_red_sse41(tail, rem_i32(tail.len()));
    }
}

// upstream: src/dsp/lossless_enc_avx2.c TransformColor_AVX2
#[target_feature(enable = "avx2")]
#[expect(non_snake_case, reason = "the C register names A to G")]
#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "the C pointer parameter, as in vp8l_transform_color"
)]
pub(crate) fn transform_color_avx2(m: &VP8LMultipliers, argb_data: &mut [u32], num_pixels: i32) {
    let mults_rb = mk_cst_16(cst_5b(m.green_to_red), cst_5b(m.green_to_blue));
    let mults_b2 = mk_cst_16(cst_5b(m.red_to_blue), 0);
    let mask_rb = _mm256_set1_epi32(0x00ff_00ff); // red-blue masks
    let k_cst_shuffle = _mm256_set_epi8(
        29, -1, 29, -1, 25, -1, 25, -1, 21, -1, 21, -1, 17, -1, 17, -1, 13, -1, 13, -1, 9, -1, 9,
        -1, 5, -1, 5, -1, 1, -1, 1, -1,
    );
    let n = usize::try_from(num_pixels).unwrap_or(0);
    let (chunks, tail) = argb_data[..n].as_chunks_mut::<8>();
    for chunk in chunks {
        let input = loadu_si256(chunk); // argb
        let A = _mm256_shuffle_epi8(input, k_cst_shuffle); // g0g0
        let B = _mm256_mulhi_epi16(A, mults_rb); // x dr  x db1
        let C = _mm256_slli_epi16::<8>(input); // r 0   b   0
        let D = _mm256_mulhi_epi16(C, mults_b2); // x db2 0   0
        let E = _mm256_srli_epi32::<16>(D); // 0 0   x db2
        let F = _mm256_add_epi8(E, B); // x dr  x  db
        let G = _mm256_and_si256(F, mask_rb); // 0 dr  0  db
        let out = _mm256_sub_epi8(input, G);
        storeu_si256(chunk, out);
    }
    // fallthrough and finish off with plain-C
    if !tail.is_empty() {
        transform_color_sse2(m, tail, rem_i32(tail.len()));
    }
}

/// The start of row `y` of a tile, `argb + y * stride` in C.
#[inline]
fn row_start(y: i32, stride: i32) -> usize {
    usize::try_from(i64::from(y) * i64::from(stride)).expect("a tile row lies in its buffer")
}

// upstream: src/dsp/lossless_enc_avx2.c CollectColorBlueTransforms_AVX2
#[target_feature(enable = "avx2")]
#[expect(non_snake_case, reason = "the C register names A1 to E")]
pub(crate) fn collect_color_blue_transforms_avx2(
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
    let mult = mk_cst_16(cst_5b(red_to_blue as u8) + 256, cst_5b(green_to_blue as u8));
    let perm = _mm256_setr_epi8(
        -1, 1, -1, 2, -1, 5, -1, 6, -1, 9, -1, 10, -1, 13, -1, 14, -1, 17, -1, 18, -1, 21, -1, 22,
        -1, 25, -1, 26, -1, 29, -1, 30,
    );
    let pack = _mm256_setr_epi8(
        0, 4, 8, 12, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 0, 4, 8, 12, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1,
    );
    let vec_w = usize::try_from(tile_width).unwrap_or(0) & !7;
    if vec_w >= 8 && tile_height > 0 {
        let histo_bins: &mut [u32; 256] = (&mut histo[..256])
            .try_into()
            .expect("histogram has 256 bins");
        for y in 0..tile_height {
            let src = row_start(y, stride);
            let chunks = argb[src..][..vec_w].as_chunks::<8>().0;
            for chunk in chunks {
                let A = loadu_si256(chunk);
                let B = _mm256_shuffle_epi8(A, perm);
                let C = _mm256_mulhi_epi16(B, mult);
                let D = _mm256_sub_epi16(A, C);
                let E = _mm256_add_epi16(_mm256_srli_epi32::<16>(D), D);
                let p = _mm256_shuffle_epi8(E, pack);
                count4(
                    histo_bins,
                    _mm_cvtsi128_si32(_mm256_castsi256_si128(p)).cast_unsigned(),
                );
                count4(
                    histo_bins,
                    _mm_cvtsi128_si32(_mm256_extracti128_si256::<1>(p)).cast_unsigned(),
                );
            }
        }
    }
    let left_over = tile_width & 7;
    if left_over > 0 {
        collect_color_blue_transforms_sse41(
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

// upstream: src/dsp/lossless_enc_avx2.c CollectColorRedTransforms_AVX2
#[target_feature(enable = "avx2")]
#[expect(non_snake_case, reason = "the C register names A1 to D")]
pub(crate) fn collect_color_red_transforms_avx2(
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
    let mult = mk_cst_16(0, cst_5b(green_to_red as u8));
    let mask_g = _mm256_set1_epi32(0x0000_ff00);
    let pack = _mm256_setr_epi8(
        2, 6, 10, 14, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 2, 6, 10, 14, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1,
    );
    let vec_w = usize::try_from(tile_width).unwrap_or(0) & !7;
    if vec_w >= 8 && tile_height > 0 {
        let histo_bins: &mut [u32; 256] = (&mut histo[..256])
            .try_into()
            .expect("histogram has 256 bins");
        for y in 0..tile_height {
            let src = row_start(y, stride);
            let chunks = argb[src..][..vec_w].as_chunks::<8>().0;
            for chunk in chunks {
                let A = loadu_si256(chunk);
                let B = _mm256_and_si256(A, mask_g);
                let C = _mm256_madd_epi16(B, mult);
                let D = _mm256_sub_epi16(A, C);
                let p = _mm256_shuffle_epi8(D, pack);
                count4(
                    histo_bins,
                    _mm_cvtsi128_si32(_mm256_castsi256_si128(p)).cast_unsigned(),
                );
                count4(
                    histo_bins,
                    _mm_cvtsi128_si32(_mm256_extracti128_si256::<1>(p)).cast_unsigned(),
                );
            }
        }
    }
    let left_over = tile_width & 7;
    if left_over > 0 {
        collect_color_red_transforms_sse41(
            &argb[idx(tile_width - left_over)..],
            stride,
            left_over,
            tile_height,
            green_to_red,
            histo,
        );
    }
}

// upstream: src/dsp/lossless_enc_avx2.c AddVector_AVX2
#[target_feature(enable = "avx2")]
pub(crate) fn add_vector_avx2(a: &[u32], b: &[u32], out: &mut [u32], size: i32) {
    // Size is, at minimum, NUM_DISTANCE_CODES (40) and may be as large as
    // NUM_LITERAL_CODES (256) + NUM_LENGTH_CODES (24) + (0 or a non-zero power of
    // 2). See the usage in VP8LHistogramAdd().
    debug_assert!(size >= 32);
    debug_assert_eq!(size % 2, 0);
    let n = idx(size);
    let (a32, a_rem) = a[..n].as_chunks::<32>();
    let (b32, b_rem) = b[..n].as_chunks::<32>();
    let (o32, o_rem) = out[..n].as_chunks_mut::<32>();
    for ((ac, bc), oc) in a32.iter().zip(b32).zip(o32) {
        let a0 = loadu_si256(&ac[0..8]);
        let a1 = loadu_si256(&ac[8..16]);
        let a2 = loadu_si256(&ac[16..24]);
        let a3 = loadu_si256(&ac[24..32]);
        let b0 = loadu_si256(&bc[0..8]);
        let b1 = loadu_si256(&bc[8..16]);
        let b2 = loadu_si256(&bc[16..24]);
        let b3 = loadu_si256(&bc[24..32]);
        storeu_si256(&mut oc[0..8], _mm256_add_epi32(a0, b0));
        storeu_si256(&mut oc[8..16], _mm256_add_epi32(a1, b1));
        storeu_si256(&mut oc[16..24], _mm256_add_epi32(a2, b2));
        storeu_si256(&mut oc[24..32], _mm256_add_epi32(a3, b3));
    }
    let (a8, a_tail) = a_rem.as_chunks::<8>();
    let (b8, b_tail) = b_rem.as_chunks::<8>();
    let (o8, o_tail) = o_rem.as_chunks_mut::<8>();
    for ((ac, bc), oc) in a8.iter().zip(b8).zip(o8) {
        storeu_si256(oc, _mm256_add_epi32(loadu_si256(ac), loadu_si256(bc)));
    }
    for ((&av, &bv), ov) in a_tail.iter().zip(b_tail).zip(o_tail) {
        *ov = av.wrapping_add(bv);
    }
}

// upstream: src/dsp/lossless_enc_avx2.c AddVectorEq_AVX2
#[target_feature(enable = "avx2")]
pub(crate) fn add_vector_eq_avx2(a: &[u32], out: &mut [u32], size: i32) {
    // Size is, at minimum, NUM_DISTANCE_CODES (40) and may be as large as
    // NUM_LITERAL_CODES (256) + NUM_LENGTH_CODES (24) + (0 or a non-zero power of
    // 2). See the usage in VP8LHistogramAdd().
    debug_assert!(size >= 32);
    debug_assert_eq!(size % 2, 0);
    let n = idx(size);
    let (a32, a_rem) = a[..n].as_chunks::<32>();
    let (o32, o_rem) = out[..n].as_chunks_mut::<32>();
    for (ac, oc) in a32.iter().zip(o32) {
        let a0 = loadu_si256(&ac[0..8]);
        let a1 = loadu_si256(&ac[8..16]);
        let a2 = loadu_si256(&ac[16..24]);
        let a3 = loadu_si256(&ac[24..32]);
        let b0 = loadu_si256(&oc[0..8]);
        let b1 = loadu_si256(&oc[8..16]);
        let b2 = loadu_si256(&oc[16..24]);
        let b3 = loadu_si256(&oc[24..32]);
        storeu_si256(&mut oc[0..8], _mm256_add_epi32(a0, b0));
        storeu_si256(&mut oc[8..16], _mm256_add_epi32(a1, b1));
        storeu_si256(&mut oc[16..24], _mm256_add_epi32(a2, b2));
        storeu_si256(&mut oc[24..32], _mm256_add_epi32(a3, b3));
    }
    let (a8, a_tail) = a_rem.as_chunks::<8>();
    let (o8, o_tail) = o_rem.as_chunks_mut::<8>();
    for (ac, oc) in a8.iter().zip(o8) {
        let sum = _mm256_add_epi32(loadu_si256(ac), loadu_si256(oc));
        storeu_si256(oc, sum);
    }
    for (&av, ov) in a_tail.iter().zip(o_tail) {
        *ov = ov.wrapping_add(av);
    }
}

/// Packs four 8-lane 32-bit comparison masks (`0` / `-1`) into a 32-bit lane bitmask.
#[target_feature(enable = "avx2")]
#[inline]
fn movemask_epi32x8(m0: __m256i, m1: __m256i, m2: __m256i, m3: __m256i, perm: __m256i) -> u32 {
    let packed = _mm256_packs_epi16(_mm256_packs_epi32(m0, m1), _mm256_packs_epi32(m2, m3));
    let ordered = _mm256_permutevar8x32_epi32(packed, perm);
    _mm256_movemask_epi8(ordered).cast_unsigned()
}

/// Horizontal bitwise OR of eight `u32` lanes.
#[target_feature(enable = "avx2")]
#[inline]
fn hor_epi32_256(v: __m256i) -> u32 {
    let s = _mm_or_si128(_mm256_castsi256_si128(v), _mm256_extracti128_si256::<1>(v));
    let s = _mm_or_si128(s, _mm_srli_si128::<8>(s));
    let s = _mm_or_si128(s, _mm_srli_si128::<4>(s));
    _mm_cvtsi128_si32(s).cast_unsigned()
}

/// Horizontal wrapping sum of eight `u32` lanes.
#[target_feature(enable = "avx2")]
#[inline]
fn hsum_epi32_256(v: __m256i) -> u32 {
    let s = _mm_add_epi32(_mm256_castsi256_si128(v), _mm256_extracti128_si256::<1>(v));
    let s = _mm_add_epi32(s, _mm_srli_si128::<8>(s));
    let s = _mm_add_epi32(s, _mm_srli_si128::<4>(s));
    _mm_cvtsi128_si32(s).cast_unsigned()
}

// upstream: src/dsp/lossless_enc_avx2.c CombinedShannonEntropy_AVX2
#[target_feature(enable = "avx2")]
#[expect(non_snake_case, reason = "the C parameter names X and Y")]
pub(crate) fn combined_shannon_entropy_avx2(X: &[u32], Y: &[u32]) -> u64 {
    let mut ret_x: u64 = 0;
    let mut ret_xy: u64 = 0;
    let zero = _mm256_setzero_si256();
    let perm = _mm256_set_epi32(7, 3, 6, 2, 5, 1, 4, 0);
    let mut x_total = zero;
    let mut comb_total = zero;

    let x_chunks = X[..256].as_chunks::<32>().0;
    let y_chunks = Y[..256].as_chunks::<32>().0;
    for (xc, yc) in x_chunks.iter().zip(y_chunks) {
        let x0 = loadu_si256(&xc[0..8]);
        let y0 = loadu_si256(&yc[0..8]);
        let x1 = loadu_si256(&xc[8..16]);
        let y1 = loadu_si256(&yc[8..16]);
        let x2 = loadu_si256(&xc[16..24]);
        let y2 = loadu_si256(&yc[16..24]);
        let x3 = loadu_si256(&xc[24..32]);
        let y3 = loadu_si256(&yc[24..32]);
        let xy0 = _mm256_add_epi32(x0, y0);
        let xy1 = _mm256_add_epi32(x1, y1);
        let xy2 = _mm256_add_epi32(x2, y2);
        let xy3 = _mm256_add_epi32(x3, y3);

        x_total = _mm256_add_epi32(
            x_total,
            _mm256_add_epi32(_mm256_add_epi32(x0, x1), _mm256_add_epi32(x2, x3)),
        );
        comb_total = _mm256_add_epi32(
            comb_total,
            _mm256_add_epi32(_mm256_add_epi32(xy0, xy1), _mm256_add_epi32(xy2, xy3)),
        );

        let or_x = _mm256_or_si256(_mm256_or_si256(x0, x1), _mm256_or_si256(x2, x3));
        let or_xy = _mm256_or_si256(_mm256_or_si256(xy0, xy1), _mm256_or_si256(xy2, xy3));
        let bits = hor_epi32_256(_mm256_or_si256(or_x, or_xy));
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
        let mut x_nz = !movemask_epi32x8(
            _mm256_cmpeq_epi32(x0, zero),
            _mm256_cmpeq_epi32(x1, zero),
            _mm256_cmpeq_epi32(x2, zero),
            _mm256_cmpeq_epi32(x3, zero),
            perm,
        );
        let mut comb_nz = !movemask_epi32x8(
            _mm256_cmpeq_epi32(xy0, zero),
            _mm256_cmpeq_epi32(xy1, zero),
            _mm256_cmpeq_epi32(xy2, zero),
            _mm256_cmpeq_epi32(xy3, zero),
            perm,
        );
        if bits < 65_536 {
            while x_nz != 0 {
                let j = (x_nz.trailing_zeros() as usize) & 31;
                ret_x = ret_x.wrapping_add(fast_s_log2_u16_branchless(xc[j]));
                x_nz &= x_nz - 1;
            }
            while comb_nz != 0 {
                let j = (comb_nz.trailing_zeros() as usize) & 31;
                let xy = xc[j].wrapping_add(yc[j]);
                ret_xy = ret_xy.wrapping_add(fast_s_log2_u16_branchless(xy));
                comb_nz &= comb_nz - 1;
            }
        } else {
            while x_nz != 0 {
                let j = (x_nz.trailing_zeros() as usize) & 31;
                ret_x = ret_x.wrapping_add(vp8l_fast_s_log2(xc[j]));
                x_nz &= x_nz - 1;
            }
            while comb_nz != 0 {
                let j = (comb_nz.trailing_zeros() as usize) & 31;
                let xy = xc[j].wrapping_add(yc[j]);
                ret_xy = ret_xy.wrapping_add(vp8l_fast_s_log2(xy));
                comb_nz &= comb_nz - 1;
            }
        }
    }
    let sum_x = hsum_epi32_256(x_total);
    let sum_xy = hsum_epi32_256(comb_total);
    let retval = ret_x.wrapping_add(ret_xy);
    vp8l_fast_s_log2(sum_x)
        .wrapping_add(vp8l_fast_s_log2(sum_xy))
        .wrapping_sub(retval)
}

// upstream: src/dsp/lossless_enc_avx2.c VectorMismatch_AVX2
#[target_feature(enable = "avx2")]
pub(crate) fn vector_mismatch_avx2(array1: &[u32], array2: &[u32], length: i32) -> i32 {
    let n = usize::try_from(length).unwrap_or(0);
    let a1 = &array1[..n];
    let a2 = &array2[..n];
    let mut match_len: usize = 0;

    let (c1_16, rem1) = a1.as_chunks::<16>();
    let (c2_16, rem2) = a2.as_chunks::<16>();
    let mut mismatched = false;
    for (x, y) in c1_16.iter().zip(c2_16) {
        let a0 = loadu_si256(&x[0..8]);
        let b0 = loadu_si256(&y[0..8]);
        if _mm256_movemask_epi8(_mm256_cmpeq_epi32(a0, b0)).cast_unsigned() != 0xffff_ffff {
            mismatched = true;
            break;
        }
        match_len += 8;
        let a1 = loadu_si256(&x[8..16]);
        let b1 = loadu_si256(&y[8..16]);
        if _mm256_movemask_epi8(_mm256_cmpeq_epi32(a1, b1)).cast_unsigned() != 0xffff_ffff {
            mismatched = true;
            break;
        }
        match_len += 8;
    }
    if !mismatched
        && rem1.len() >= 8
        && _mm256_movemask_epi8(_mm256_cmpeq_epi32(
            loadu_si256(&rem1[0..8]),
            loadu_si256(&rem2[0..8]),
        ))
        .cast_unsigned()
            == 0xffff_ffff
    {
        match_len += 8;
    }
    while match_len < n && a1[match_len] == a2[match_len] {
        match_len += 1;
    }
    rem_i32(match_len)
}

/// `_mm256_storeu2_m128i(&dst[hi], &dst[lo], a)`: the low half of `a` at
/// `lo`, the high half at `hi` (deviation 1).
#[target_feature(enable = "avx2")]
#[inline]
fn storeu2_m128i(dst: &mut [u32], hi: usize, lo: usize, a: __m256i) {
    storeu_si128(&mut dst[lo..], _mm256_castsi256_si128(a));
    storeu_si128(&mut dst[hi..], _mm256_extracti128_si256::<1>(a));
}

// upstream: src/dsp/lossless_enc_avx2.c BundleColorMap_AVX2
#[target_feature(enable = "avx2")]
pub(crate) fn bundle_color_map_avx2(row: &[u8], width: i32, xbits: i32, dst: &mut [u32]) {
    debug_assert!(xbits >= 0);
    debug_assert!(xbits <= 3);
    let n = usize::try_from(width).unwrap_or(0);
    let (row_chunks, row_tail) = row[..n].as_chunks::<32>();
    let d: usize;
    match xbits {
        0 => {
            let ff = _mm256_set1_epi16(0xff00_u16.cast_signed());
            let zero = _mm256_setzero_si256();
            d = row_chunks.len() * 32;
            let dst_chunks = dst[..d].as_chunks_mut::<32>().0;
            // Store 0xff000000 | (row[x] << 8).
            for (rc, dc) in row_chunks.iter().zip(dst_chunks) {
                let input = loadu_si256(rc);
                let in_lo = _mm256_unpacklo_epi8(zero, input);
                let dst0 = _mm256_unpacklo_epi16(in_lo, ff);
                let dst1 = _mm256_unpackhi_epi16(in_lo, ff);
                let in_hi = _mm256_unpackhi_epi8(zero, input);
                let dst2 = _mm256_unpacklo_epi16(in_hi, ff);
                let dst3 = _mm256_unpackhi_epi16(in_hi, ff);
                storeu2_m128i(dc, 16, 0, dst0);
                storeu2_m128i(dc, 20, 4, dst1);
                storeu2_m128i(dc, 24, 8, dst2);
                storeu2_m128i(dc, 28, 12, dst3);
            }
        }
        1 => {
            let ff = _mm256_set1_epi16(0xff00_u16.cast_signed());
            let mul = _mm256_set1_epi16(0x110);
            d = row_chunks.len() * 16;
            let dst_chunks = dst[..d].as_chunks_mut::<16>().0;
            for (rc, dc) in row_chunks.iter().zip(dst_chunks) {
                // 0a0b | (where a/b are 4 bits).
                let input = loadu_si256(rc);
                let tmp = _mm256_mullo_epi16(input, mul); // aba0
                let pack = _mm256_and_si256(tmp, ff); // ab00
                let dst0 = _mm256_unpacklo_epi16(pack, ff);
                let dst1 = _mm256_unpackhi_epi16(pack, ff);
                storeu2_m128i(dc, 8, 0, dst0);
                storeu2_m128i(dc, 12, 4, dst1);
            }
        }
        2 => {
            let mask_or = _mm256_set1_epi32(0xff00_0000_u32.cast_signed());
            let mul_cst = _mm256_set1_epi16(0x0104);
            let mask_mul = _mm256_set1_epi16(0x0f00);
            d = row_chunks.len() * 8;
            let dst_chunks = dst[..d].as_chunks_mut::<8>().0;
            for (rc, dc) in row_chunks.iter().zip(dst_chunks) {
                // 000a000b000c000d | (where a/b/c/d are 2 bits).
                let input = loadu_si256(rc);
                let mul = _mm256_mullo_epi16(input, mul_cst); // 00ab00b000cd00d0
                let tmp = _mm256_and_si256(mul, mask_mul); //  00ab000000cd0000
                let shift = _mm256_srli_epi32::<12>(tmp); // 00000000ab000000
                let pack = _mm256_or_si256(shift, tmp); // 00000000abcd0000
                // Convert to 0xff00**00.
                let res = _mm256_or_si256(pack, mask_or);
                storeu_si256(dc, res);
            }
        }
        _ => {
            debug_assert_eq!(xbits, 3);
            d = row_chunks.len() * 4;
            let dst_chunks = dst[..d].as_chunks_mut::<4>().0;
            for (rc, dc) in row_chunks.iter().zip(dst_chunks) {
                // 0000000a00000000b... | (where a/b are 1 bit).
                let input = loadu_si256(rc);
                let shift = _mm256_slli_epi64::<7>(input);
                let mv = _mm256_movemask_epi8(shift).cast_unsigned();
                dc[0] = 0xff00_0000 | ((mv & 0xff) << 8);
                dc[1] = 0xff00_0000 | (mv & 0xff00);
                dc[2] = 0xff00_0000 | ((mv & 0x00ff_0000) >> 8);
                dc[3] = 0xff00_0000 | ((mv & 0xff00_0000) >> 16);
            }
        }
    }
    if !row_tail.is_empty() {
        bundle_color_map_sse2(row_tail, rem_i32(row_tail.len()), xbits, &mut dst[d..]);
    }
}

// upstream: src/dsp/lossless_enc_avx2.c Average2_m256i
#[target_feature(enable = "avx2")]
#[inline]
fn average2_m256i(a0: __m256i, a1: __m256i) -> __m256i {
    // (a + b) >> 1 = ((a + b + 1) >> 1) - ((a ^ b) & 1)
    let ones = _mm256_set1_epi8(1);
    let avg1 = _mm256_avg_epu8(a0, a1);
    let one = _mm256_and_si256(_mm256_xor_si256(a0, a1), ones);
    _mm256_sub_epi8(avg1, one)
}

// upstream: src/dsp/lossless_enc_avx2.c PredictorSub0_AVX2
#[target_feature(enable = "avx2")]
pub(crate) fn predictor_sub0_avx2(
    data: &[u32],
    in_pos: usize,
    _upper_pos: usize,
    num_pixels: i32,
    out: &mut [u32],
) {
    let n = usize::try_from(num_pixels).unwrap_or(0);
    let vec_n = n & !7;
    let black = _mm256_set1_epi32(ARGB_BLACK.cast_signed());
    if vec_n > 0 {
        for (s, d) in data[in_pos..][..vec_n]
            .as_chunks::<8>()
            .0
            .iter()
            .zip(out[..vec_n].as_chunks_mut::<8>().0)
        {
            storeu_si256(d, _mm256_sub_epi8(loadu_si256(s), black));
        }
    }
    if vec_n < n {
        // C: upper is NULL.
        predictors_sub_sse(
            0,
            data,
            in_pos + vec_n,
            0,
            rem_i32(n - vec_n),
            &mut out[vec_n..],
        );
    }
}

// upstream: src/dsp/lossless_enc_avx2.c GENERATE_PREDICTOR_1
/// The residual against one neighbor, given by its row and its offset from
/// pixel `i`.
macro_rules! generate_predictor_1 {
    ($x:literal, $name:ident, $row:ident, $delta:literal) => {
        #[target_feature(enable = "avx2")]
        pub(crate) fn $name(
            data: &[u32],
            in_pos: usize,
            upper_pos: usize,
            num_pixels: i32,
            out: &mut [u32],
        ) {
            let n = usize::try_from(num_pixels).unwrap_or(0);
            let vec_n = n & !7;
            if vec_n > 0 {
                let pred_pos = neighbor_base(Row::$row, $delta, in_pos, upper_pos);
                for ((s, p), d) in data[in_pos..][..vec_n]
                    .as_chunks::<8>()
                    .0
                    .iter()
                    .zip(data[pred_pos..][..vec_n].as_chunks::<8>().0)
                    .zip(out[..vec_n].as_chunks_mut::<8>().0)
                {
                    let res = _mm256_sub_epi8(loadu_si256(s), loadu_si256(p));
                    storeu_si256(d, res);
                }
            }
            if vec_n < n {
                predictors_sub_sse(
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

// upstream: src/dsp/lossless_enc_avx2.c PredictorSub1_AVX2
generate_predictor_1!(1, predictor_sub1_avx2, In, -1); // Predictor1: L
// upstream: src/dsp/lossless_enc_avx2.c PredictorSub2_AVX2
generate_predictor_1!(2, predictor_sub2_avx2, Upper, 0); // Predictor2: T
// upstream: src/dsp/lossless_enc_avx2.c PredictorSub3_AVX2
generate_predictor_1!(3, predictor_sub3_avx2, Upper, 1); // Predictor3: TR
// upstream: src/dsp/lossless_enc_avx2.c PredictorSub4_AVX2
generate_predictor_1!(4, predictor_sub4_avx2, Upper, -1); // Predictor4: TL

// upstream: src/dsp/lossless_enc_avx2.c PredictorSub5_AVX2
#[target_feature(enable = "avx2")]
#[expect(non_snake_case, reason = "the C register names L, T and TR")]
pub(crate) fn predictor_sub5_avx2(
    data: &[u32],
    in_pos: usize,
    upper_pos: usize,
    num_pixels: i32,
    out: &mut [u32],
) {
    let n = usize::try_from(num_pixels).unwrap_or(0);
    let vec_n = n & !7;
    if vec_n > 0 {
        let in_span = &data[at(in_pos, -1)..][..=vec_n];
        let upper_span = &data[upper_pos..][..=vec_n];
        for ((((l_c, s_c), t_c), tr_c), d) in in_span[..vec_n]
            .as_chunks::<8>()
            .0
            .iter()
            .zip(in_span[1..].as_chunks::<8>().0)
            .zip(upper_span[..vec_n].as_chunks::<8>().0)
            .zip(upper_span[1..].as_chunks::<8>().0)
            .zip(out[..vec_n].as_chunks_mut::<8>().0)
        {
            let L = loadu_si256(l_c);
            let T = loadu_si256(t_c);
            let TR = loadu_si256(tr_c);
            let src = loadu_si256(s_c);
            let avg = average2_m256i(L, TR);
            let pred = average2_m256i(avg, T);
            storeu_si256(d, _mm256_sub_epi8(src, pred));
        }
    }
    if vec_n < n {
        predictors_sub_sse(
            5,
            data,
            in_pos + vec_n,
            upper_pos + vec_n,
            rem_i32(n - vec_n),
            &mut out[vec_n..],
        );
    }
}

// upstream: src/dsp/lossless_enc_avx2.c GENERATE_PREDICTOR_2
/// The residual against the average of two neighbors, each given by its row
/// and its offset from pixel `i`.
macro_rules! generate_predictor_2 {
    ($x:literal, $name:ident, ($a_row:ident, $a_delta:literal), ($b_row:ident, $b_delta:literal)) => {
        #[target_feature(enable = "avx2")]
        pub(crate) fn $name(
            data: &[u32],
            in_pos: usize,
            upper_pos: usize,
            num_pixels: i32,
            out: &mut [u32],
        ) {
            let n = usize::try_from(num_pixels).unwrap_or(0);
            let vec_n = n & !7;
            if vec_n > 0 {
                let a_pos = neighbor_base(Row::$a_row, $a_delta, in_pos, upper_pos);
                let b_pos = neighbor_base(Row::$b_row, $b_delta, in_pos, upper_pos);
                for (((a_c, b_c), s_c), d) in data[a_pos..][..vec_n]
                    .as_chunks::<8>()
                    .0
                    .iter()
                    .zip(data[b_pos..][..vec_n].as_chunks::<8>().0)
                    .zip(data[in_pos..][..vec_n].as_chunks::<8>().0)
                    .zip(out[..vec_n].as_chunks_mut::<8>().0)
                {
                    let pred = average2_m256i(loadu_si256(a_c), loadu_si256(b_c));
                    storeu_si256(d, _mm256_sub_epi8(loadu_si256(s_c), pred));
                }
            }
            if vec_n < n {
                predictors_sub_sse(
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

// upstream: src/dsp/lossless_enc_avx2.c PredictorSub6_AVX2
generate_predictor_2!(6, predictor_sub6_avx2, (In, -1), (Upper, -1)); // Predictor6: avg(L, TL)
// upstream: src/dsp/lossless_enc_avx2.c PredictorSub7_AVX2
generate_predictor_2!(7, predictor_sub7_avx2, (In, -1), (Upper, 0)); // Predictor7: avg(L, T)
// upstream: src/dsp/lossless_enc_avx2.c PredictorSub8_AVX2
generate_predictor_2!(8, predictor_sub8_avx2, (Upper, -1), (Upper, 0)); // Predictor8: avg(TL, T)
// upstream: src/dsp/lossless_enc_avx2.c PredictorSub9_AVX2
generate_predictor_2!(9, predictor_sub9_avx2, (Upper, 0), (Upper, 1)); // Predictor9: average(T, TR)

// upstream: src/dsp/lossless_enc_avx2.c PredictorSub10_AVX2
#[target_feature(enable = "avx2")]
#[expect(non_snake_case, reason = "the C register names L, TL, T and TR")]
pub(crate) fn predictor_sub10_avx2(
    data: &[u32],
    in_pos: usize,
    upper_pos: usize,
    num_pixels: i32,
    out: &mut [u32],
) {
    let n = usize::try_from(num_pixels).unwrap_or(0);
    let vec_n = n & !7;
    if vec_n > 0 {
        let in_span = &data[at(in_pos, -1)..][..=vec_n];
        let upper_span = &data[at(upper_pos, -1)..][..vec_n + 2];
        for (((((l_c, s_c), tl_c), t_c), tr_c), d) in in_span[..vec_n]
            .as_chunks::<8>()
            .0
            .iter()
            .zip(in_span[1..].as_chunks::<8>().0)
            .zip(upper_span[..vec_n].as_chunks::<8>().0)
            .zip(upper_span[1..=vec_n].as_chunks::<8>().0)
            .zip(upper_span[2..].as_chunks::<8>().0)
            .zip(out[..vec_n].as_chunks_mut::<8>().0)
        {
            let L = loadu_si256(l_c);
            let src = loadu_si256(s_c);
            let TL = loadu_si256(tl_c);
            let T = loadu_si256(t_c);
            let TR = loadu_si256(tr_c);
            let avg_ttr = average2_m256i(T, TR);
            let avg_ltl = average2_m256i(L, TL);
            let avg = average2_m256i(avg_ttr, avg_ltl);
            storeu_si256(d, _mm256_sub_epi8(src, avg));
        }
    }
    if vec_n < n {
        predictors_sub_sse(
            10,
            data,
            in_pos + vec_n,
            upper_pos + vec_n,
            rem_i32(n - vec_n),
            &mut out[vec_n..],
        );
    }
}

// upstream: src/dsp/lossless_enc_avx2.c GetSumAbsDiff32_AVX2
#[target_feature(enable = "avx2")]
#[inline]
#[expect(non_snake_case, reason = "the C parameter names A and B")]
fn get_sum_abs_diff32_avx2(A: __m256i, B: __m256i) -> __m256i {
    // We can unpack with any value on the upper 32 bits, provided it's the same
    // on both operands (to that their sum of abs diff is zero). Here we use *A.
    let a_lo = _mm256_unpacklo_epi32(A, A);
    let b_lo = _mm256_unpacklo_epi32(B, A);
    let a_hi = _mm256_unpackhi_epi32(A, A);
    let b_hi = _mm256_unpackhi_epi32(B, A);
    let s_lo = _mm256_sad_epu8(a_lo, b_lo);
    let s_hi = _mm256_sad_epu8(a_hi, b_hi);
    _mm256_packs_epi32(s_lo, s_hi)
}

// upstream: src/dsp/lossless_enc_avx2.c PredictorSub11_AVX2
#[target_feature(enable = "avx2")]
#[expect(non_snake_case, reason = "the C register names L, T, TL, A and B")]
pub(crate) fn predictor_sub11_avx2(
    data: &[u32],
    in_pos: usize,
    upper_pos: usize,
    num_pixels: i32,
    out: &mut [u32],
) {
    let n = usize::try_from(num_pixels).unwrap_or(0);
    let vec_n = n & !7;
    if vec_n > 0 {
        let in_span = &data[at(in_pos, -1)..][..=vec_n];
        let upper_span = &data[at(upper_pos, -1)..][..=vec_n];
        for ((((l_c, s_c), tl_c), t_c), d) in in_span[..vec_n]
            .as_chunks::<8>()
            .0
            .iter()
            .zip(in_span[1..].as_chunks::<8>().0)
            .zip(upper_span[..vec_n].as_chunks::<8>().0)
            .zip(upper_span[1..].as_chunks::<8>().0)
            .zip(out[..vec_n].as_chunks_mut::<8>().0)
        {
            let L = loadu_si256(l_c);
            let T = loadu_si256(t_c);
            let TL = loadu_si256(tl_c);
            let src = loadu_si256(s_c);
            let pa = get_sum_abs_diff32_avx2(T, TL); // pa = sum |T-TL|
            let pb = get_sum_abs_diff32_avx2(L, TL); // pb = sum |L-TL|
            let mask = _mm256_cmpgt_epi32(pb, pa);
            let A = _mm256_and_si256(mask, L);
            let B = _mm256_andnot_si256(mask, T);
            let pred = _mm256_or_si256(A, B); // pred = (L > T)? L : T
            storeu_si256(d, _mm256_sub_epi8(src, pred));
        }
    }
    if vec_n < n {
        predictors_sub_sse(
            11,
            data,
            in_pos + vec_n,
            upper_pos + vec_n,
            rem_i32(n - vec_n),
            &mut out[vec_n..],
        );
    }
}

// upstream: src/dsp/lossless_enc_avx2.c PredictorSub12_AVX2
#[target_feature(enable = "avx2")]
#[expect(non_snake_case, reason = "the C register names L, T and TL")]
pub(crate) fn predictor_sub12_avx2(
    data: &[u32],
    in_pos: usize,
    upper_pos: usize,
    num_pixels: i32,
    out: &mut [u32],
) {
    let n = usize::try_from(num_pixels).unwrap_or(0);
    let vec_n = n & !7;
    let zero = _mm256_setzero_si256();
    if vec_n > 0 {
        let in_span = &data[at(in_pos, -1)..][..=vec_n];
        let upper_span = &data[at(upper_pos, -1)..][..=vec_n];
        for ((((l_c, s_c), tl_c), t_c), d) in in_span[..vec_n]
            .as_chunks::<8>()
            .0
            .iter()
            .zip(in_span[1..].as_chunks::<8>().0)
            .zip(upper_span[..vec_n].as_chunks::<8>().0)
            .zip(upper_span[1..].as_chunks::<8>().0)
            .zip(out[..vec_n].as_chunks_mut::<8>().0)
        {
            let src = loadu_si256(s_c);
            let L = loadu_si256(l_c);
            let L_lo = _mm256_unpacklo_epi8(L, zero);
            let L_hi = _mm256_unpackhi_epi8(L, zero);
            let T = loadu_si256(t_c);
            let T_lo = _mm256_unpacklo_epi8(T, zero);
            let T_hi = _mm256_unpackhi_epi8(T, zero);
            let TL = loadu_si256(tl_c);
            let TL_lo = _mm256_unpacklo_epi8(TL, zero);
            let TL_hi = _mm256_unpackhi_epi8(TL, zero);
            let diff_lo = _mm256_sub_epi16(T_lo, TL_lo);
            let diff_hi = _mm256_sub_epi16(T_hi, TL_hi);
            let pred_lo = _mm256_add_epi16(L_lo, diff_lo);
            let pred_hi = _mm256_add_epi16(L_hi, diff_hi);
            let pred = _mm256_packus_epi16(pred_lo, pred_hi);
            storeu_si256(d, _mm256_sub_epi8(src, pred));
        }
    }
    if vec_n < n {
        predictors_sub_sse(
            12,
            data,
            in_pos + vec_n,
            upper_pos + vec_n,
            rem_i32(n - vec_n),
            &mut out[vec_n..],
        );
    }
}

// upstream: src/dsp/lossless_enc_avx2.c PredictorSub13_AVX2
#[target_feature(enable = "avx2")]
#[expect(non_snake_case, reason = "the C register names L, T, TL and A4")]
pub(crate) fn predictor_sub13_avx2(
    data: &[u32],
    in_pos: usize,
    upper_pos: usize,
    num_pixels: i32,
    out: &mut [u32],
) {
    let n = usize::try_from(num_pixels).unwrap_or(0);
    let vec_n = n & !7;
    let zero = _mm256_setzero_si256();
    if vec_n > 0 {
        let in_span = &data[at(in_pos, -1)..][..=vec_n];
        let upper_span = &data[at(upper_pos, -1)..][..=vec_n];
        for ((((l_c, s_c), tl_c), t_c), d) in in_span[..vec_n]
            .as_chunks::<8>()
            .0
            .iter()
            .zip(in_span[1..].as_chunks::<8>().0)
            .zip(upper_span[..vec_n].as_chunks::<8>().0)
            .zip(upper_span[1..].as_chunks::<8>().0)
            .zip(out[..vec_n].as_chunks_mut::<8>().0)
        {
            let L = loadu_si256(l_c);
            let src = loadu_si256(s_c);
            let T = loadu_si256(t_c);
            let TL = loadu_si256(tl_c);
            // lo.
            let L_lo = _mm256_unpacklo_epi8(L, zero);
            let T_lo = _mm256_unpacklo_epi8(T, zero);
            let TL_lo = _mm256_unpacklo_epi8(TL, zero);
            let sum_lo = _mm256_add_epi16(T_lo, L_lo);
            let avg_lo = _mm256_srli_epi16::<1>(sum_lo);
            let A1_lo = _mm256_sub_epi16(avg_lo, TL_lo);
            let bit_fix_lo = _mm256_cmpgt_epi16(TL_lo, avg_lo);
            let A2_lo = _mm256_sub_epi16(A1_lo, bit_fix_lo);
            let A3_lo = _mm256_srai_epi16::<1>(A2_lo);
            let A4_lo = _mm256_add_epi16(avg_lo, A3_lo);
            // hi.
            let L_hi = _mm256_unpackhi_epi8(L, zero);
            let T_hi = _mm256_unpackhi_epi8(T, zero);
            let TL_hi = _mm256_unpackhi_epi8(TL, zero);
            let sum_hi = _mm256_add_epi16(T_hi, L_hi);
            let avg_hi = _mm256_srli_epi16::<1>(sum_hi);
            let A1_hi = _mm256_sub_epi16(avg_hi, TL_hi);
            let bit_fix_hi = _mm256_cmpgt_epi16(TL_hi, avg_hi);
            let A2_hi = _mm256_sub_epi16(A1_hi, bit_fix_hi);
            let A3_hi = _mm256_srai_epi16::<1>(A2_hi);
            let A4_hi = _mm256_add_epi16(avg_hi, A3_hi);

            let pred = _mm256_packus_epi16(A4_lo, A4_hi);
            storeu_si256(d, _mm256_sub_epi8(src, pred));
        }
    }
    if vec_n < n {
        predictors_sub_sse(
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
// Entry points (ADR 0008). The dispatch functions of `src/dsp/lossless_enc.rs`
// call them only after `features().sse2`, `features().sse4_1` and
// `features().avx2`, the answers of `VP8GetCPUInfo(kSSE2)`, `(kSSE4_1)` and
// `(kAVX2)`, selected the AVX2 variant.

/// Entry point of [`subtract_green_from_blue_and_red_avx2`].
pub(crate) fn subtract_green_from_blue_and_red(argb_data: &mut [u32], num_pixels: i32) {
    // SAFETY: called only after `features().avx2` selected the AVX2 variant,
    // so the CPU has AVX2.
    unsafe { subtract_green_from_blue_and_red_avx2(argb_data, num_pixels) }
}

/// Entry point of [`transform_color_avx2`].
#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "the C pointer parameter, as in vp8l_transform_color"
)]
pub(crate) fn transform_color(m: &VP8LMultipliers, argb_data: &mut [u32], num_pixels: i32) {
    // SAFETY: called only after `features().avx2` selected the AVX2 variant,
    // so the CPU has AVX2.
    unsafe { transform_color_avx2(m, argb_data, num_pixels) }
}

/// Entry point of [`collect_color_blue_transforms_avx2`].
pub(crate) fn collect_color_blue_transforms(
    argb: &[u32],
    stride: i32,
    tile_width: i32,
    tile_height: i32,
    green_to_blue: i32,
    red_to_blue: i32,
    histo: &mut [u32],
) {
    // SAFETY: called only after `features().avx2` selected the AVX2 variant,
    // so the CPU has AVX2.
    unsafe {
        collect_color_blue_transforms_avx2(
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

/// Entry point of [`collect_color_red_transforms_avx2`].
pub(crate) fn collect_color_red_transforms(
    argb: &[u32],
    stride: i32,
    tile_width: i32,
    tile_height: i32,
    green_to_red: i32,
    histo: &mut [u32],
) {
    // SAFETY: called only after `features().avx2` selected the AVX2 variant,
    // so the CPU has AVX2.
    unsafe {
        collect_color_red_transforms_avx2(
            argb,
            stride,
            tile_width,
            tile_height,
            green_to_red,
            histo,
        );
    }
}

/// Entry point of [`add_vector_avx2`].
pub(crate) fn add_vector(a: &[u32], b: &[u32], out: &mut [u32], size: i32) {
    // SAFETY: called only after `features().avx2` selected the AVX2 variant,
    // so the CPU has AVX2.
    unsafe { add_vector_avx2(a, b, out, size) }
}

/// Entry point of [`add_vector_eq_avx2`].
pub(crate) fn add_vector_eq(a: &[u32], out: &mut [u32], size: i32) {
    // SAFETY: called only after `features().avx2` selected the AVX2 variant,
    // so the CPU has AVX2.
    unsafe { add_vector_eq_avx2(a, out, size) }
}

/// Entry point of [`combined_shannon_entropy_avx2`].
pub(crate) fn combined_shannon_entropy(x: &[u32], y: &[u32]) -> u64 {
    // SAFETY: called only after `features().avx2` selected the AVX2 variant,
    // so the CPU has AVX2.
    unsafe { combined_shannon_entropy_avx2(x, y) }
}

/// Entry point of [`vector_mismatch_avx2`].
pub(crate) fn vector_mismatch(array1: &[u32], array2: &[u32], length: i32) -> i32 {
    // SAFETY: called only after `features().avx2` selected the AVX2 variant,
    // so the CPU has AVX2.
    unsafe { vector_mismatch_avx2(array1, array2, length) }
}

/// Entry point of [`bundle_color_map_avx2`].
pub(crate) fn bundle_color_map(row: &[u8], width: i32, xbits: i32, dst: &mut [u32]) {
    // SAFETY: called only after `features().avx2` selected the AVX2 variant,
    // so the CPU has AVX2.
    unsafe { bundle_color_map_avx2(row, width, xbits, dst) }
}

/// Generates the entry point of an AVX2 batch predictor for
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
            // SAFETY: called only after `features().avx2` selected the AVX2
            // variant, so the CPU has AVX2.
            unsafe { $body(data, in_pos, upper_pos, num_pixels, out) }
        }
    };
}

predictor_sub_entry!(predictor_sub0, predictor_sub0_avx2);
predictor_sub_entry!(predictor_sub1, predictor_sub1_avx2);
predictor_sub_entry!(predictor_sub2, predictor_sub2_avx2);
predictor_sub_entry!(predictor_sub3, predictor_sub3_avx2);
predictor_sub_entry!(predictor_sub4, predictor_sub4_avx2);
predictor_sub_entry!(predictor_sub5, predictor_sub5_avx2);
predictor_sub_entry!(predictor_sub6, predictor_sub6_avx2);
predictor_sub_entry!(predictor_sub7, predictor_sub7_avx2);
predictor_sub_entry!(predictor_sub8, predictor_sub8_avx2);
predictor_sub_entry!(predictor_sub9, predictor_sub9_avx2);
predictor_sub_entry!(predictor_sub10, predictor_sub10_avx2);
predictor_sub_entry!(predictor_sub11, predictor_sub11_avx2);
predictor_sub_entry!(predictor_sub12, predictor_sub12_avx2);
predictor_sub_entry!(predictor_sub13, predictor_sub13_avx2);

/// `VP8LPredictorsSub` as `VP8LEncDspInitAVX2` fills it, with
/// `PredictorSub0_AVX2` for the sentinels 14 and 15.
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
