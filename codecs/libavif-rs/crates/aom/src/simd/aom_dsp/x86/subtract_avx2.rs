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

// Translated by hand from upstream/aom/aom_dsp/x86/subtract_avx2.c (ADR 0056,
// ADR 0058). Upstream compiles this file with -mavx2.
//
// For widths other than 16, 32, 64 and 128 the original falls back to
// aom_subtract_block_sse2(), which upstream implements only in NASM
// (aom_dsp/x86/subtract_sse2.asm) and the port therefore does not translate
// (ADR 0058). The translation falls back to aom_subtract_block_c() instead;
// both compute `src - pred` for every sample, so the output is identical.
use core::arch::x86_64::*;

use crate::aom_dsp::subtract::aom_subtract_block_c;

#[inline]
#[target_feature(enable = "avx2")]
fn subtract16_vec_avx2(s: __m128i, p: __m128i) -> __m256i {
    let s_0 = _mm256_cvtepu8_epi16(s);
    let p_0 = _mm256_cvtepu8_epi16(p);
    _mm256_sub_epi16(s_0, p_0)
}

#[inline]
#[target_feature(enable = "avx2")]
fn subtract32_vec_avx2(s: __m256i, p: __m256i) -> (__m256i, __m256i) {
    let set_one_minusone = _mm256_set1_epi32(0xff01ff01u32 as i32);
    let diff0 = _mm256_maddubs_epi16(_mm256_unpacklo_epi8(s, p), set_one_minusone);
    let diff1 = _mm256_maddubs_epi16(_mm256_unpackhi_epi8(s, p), set_one_minusone);
    (
        _mm256_permute2x128_si256::<0x20>(diff0, diff1),
        _mm256_permute2x128_si256::<0x31>(diff0, diff1),
    )
}

#[inline]
#[target_feature(enable = "avx2")]
#[allow(clippy::too_many_arguments)]
fn subtract_block_core_avx2(
    rows: i32,
    cols: i32,
    mut load16_src: impl FnMut(isize) -> __m128i,
    mut load16_pred: impl FnMut(isize) -> __m128i,
    mut store16_diff: impl FnMut(isize, __m256i),
    mut load32_src: impl FnMut(isize, usize) -> __m256i,
    mut load32_pred: impl FnMut(isize, usize) -> __m256i,
    mut store32_diff: impl FnMut(isize, usize, __m256i),
    fallback: impl FnOnce(),
) {
    match cols {
        16 => {
            for r in 0..rows.max(0) as isize {
                let s = load16_src(r);
                let p = load16_pred(r);
                store16_diff(r, subtract16_vec_avx2(s, p));
            }
        }
        32 | 64 | 128 => {
            let chunks = (cols / 32) as usize;
            for r in 0..rows.max(0) as isize {
                for c in 0..chunks {
                    let off = c * 32;
                    let s = load32_src(r, off);
                    let p = load32_pred(r, off);
                    let (d0, d1) = subtract32_vec_avx2(s, p);
                    store32_diff(r, off, d0);
                    store32_diff(r, off + 16, d1);
                }
            }
        }
        // Upstream: aom_subtract_block_sse2() (NASM only, see above).
        _ => fallback(),
    }
}

#[target_feature(enable = "avx2")]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C-unwind" fn aom_subtract_block_avx2(
    rows: i32,
    cols: i32,
    diff_ptr: *mut i16,
    diff_stride: isize,
    src_ptr: *const u8,
    src_stride: isize,
    pred_ptr: *const u8,
    pred_stride: isize,
) {
    // SAFETY: caller guarantees `src_ptr` and `pred_ptr` each point to `rows` readable,
    // initialized rows of `cols` `u8` samples at `src_stride`/`pred_stride`, and `diff_ptr`
    // points to `rows` writable rows of `cols` `i16` slots at `diff_stride` (32-byte aligned per
    // row for `cols` in `{16, 32, 64, 128}`) not overlapping `src_ptr` or `pred_ptr`.
    subtract_block_core_avx2(
        rows,
        cols,
        |r| _mm_lddqu_si128(src_ptr.offset(r * src_stride) as *const __m128i),
        |r| _mm_lddqu_si128(pred_ptr.offset(r * pred_stride) as *const __m128i),
        |r, v| _mm256_store_si256(diff_ptr.offset(r * diff_stride) as *mut __m256i, v),
        |r, off| _mm256_lddqu_si256(src_ptr.offset(r * src_stride).add(off) as *const __m256i),
        |r, off| _mm256_lddqu_si256(pred_ptr.offset(r * pred_stride).add(off) as *const __m256i),
        |r, off, v| _mm256_store_si256(diff_ptr.offset(r * diff_stride).add(off) as *mut __m256i, v),
        || aom_subtract_block_c(rows, cols, diff_ptr, diff_stride, src_ptr, src_stride, pred_ptr, pred_stride),
    );
}
