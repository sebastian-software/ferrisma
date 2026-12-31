/*
 * Copyright (c) 2016, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

// Translated by hand from upstream/aom/aom_dsp/x86/highbd_subtract_sse2.c
// (ADR 0056, ADR 0058). Upstream compiles this file with -msse2.
use core::arch::x86_64::*;

use crate::aom_ports::mem::CONVERT_TO_SHORTPTR;

fn is_supported_block_size(rows: i32, cols: i32) -> bool {
    matches!(
        (rows, cols),
        (4, 4 | 8 | 16)
            | (8, 4 | 8 | 16 | 32)
            | (16, 4 | 8 | 16 | 32 | 64)
            | (32, 8 | 16 | 32 | 64)
            | (64, 16 | 32 | 64 | 128)
            | (128, 64 | 128)
    )
}

#[inline]
#[target_feature(enable = "sse2")]
fn sub_4_vecs_epi16(u: [__m128i; 4], v: [__m128i; 4]) -> [__m128i; 4] {
    [
        _mm_sub_epi16(u[0], v[0]),
        _mm_sub_epi16(u[1], v[1]),
        _mm_sub_epi16(u[2], v[2]),
        _mm_sub_epi16(u[3], v[3]),
    ]
}

#[target_feature(enable = "sse2")]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C-unwind" fn aom_highbd_subtract_block_sse2(
    rows: i32,
    cols: i32,
    diff: *mut i16,
    diff_stride: isize,
    src8: *const u8,
    src_stride: isize,
    pred8: *const u8,
    pred_stride: isize,
) {
    // SAFETY: caller guarantees `(rows, cols)` is a valid AV1 block size, `src8` and `pred8`
    // are `CONVERT_TO_BYTEPTR`-encoded pointers to `rows` readable, initialized rows of `cols`
    // `u16` samples at `src_stride`/`pred_stride`, and `diff` points to `rows` writable rows of
    // `cols` `i16` slots at `diff_stride` not overlapping `src` or `pred`.
    assert!(is_supported_block_size(rows, cols), "unsupported block size");
    let src: *const u16 = CONVERT_TO_SHORTPTR(src8);
    let pred: *const u16 = CONVERT_TO_SHORTPTR(pred8);
    if cols == 4 {
        for r in (0..rows as isize).step_by(4) {
            let u = [
                _mm_loadl_epi64(src.offset(r * src_stride) as *const __m128i),
                _mm_loadl_epi64(src.offset((r + 1) * src_stride) as *const __m128i),
                _mm_loadl_epi64(src.offset((r + 2) * src_stride) as *const __m128i),
                _mm_loadl_epi64(src.offset((r + 3) * src_stride) as *const __m128i),
            ];
            let v = [
                _mm_loadl_epi64(pred.offset(r * pred_stride) as *const __m128i),
                _mm_loadl_epi64(pred.offset((r + 1) * pred_stride) as *const __m128i),
                _mm_loadl_epi64(pred.offset((r + 2) * pred_stride) as *const __m128i),
                _mm_loadl_epi64(pred.offset((r + 3) * pred_stride) as *const __m128i),
            ];
            let x = sub_4_vecs_epi16(u, v);
            _mm_storel_epi64(diff.offset(r * diff_stride) as *mut __m128i, x[0]);
            _mm_storel_epi64(diff.offset((r + 1) * diff_stride) as *mut __m128i, x[1]);
            _mm_storel_epi64(diff.offset((r + 2) * diff_stride) as *mut __m128i, x[2]);
            _mm_storel_epi64(diff.offset((r + 3) * diff_stride) as *mut __m128i, x[3]);
        }
    } else {
        for r in (0..rows as isize).step_by(4) {
            for c in (0..cols as usize).step_by(8) {
                let u = [
                    _mm_loadu_si128(src.offset(r * src_stride).add(c) as *const __m128i),
                    _mm_loadu_si128(src.offset((r + 1) * src_stride).add(c) as *const __m128i),
                    _mm_loadu_si128(src.offset((r + 2) * src_stride).add(c) as *const __m128i),
                    _mm_loadu_si128(src.offset((r + 3) * src_stride).add(c) as *const __m128i),
                ];
                let v = [
                    _mm_loadu_si128(pred.offset(r * pred_stride).add(c) as *const __m128i),
                    _mm_loadu_si128(pred.offset((r + 1) * pred_stride).add(c) as *const __m128i),
                    _mm_loadu_si128(pred.offset((r + 2) * pred_stride).add(c) as *const __m128i),
                    _mm_loadu_si128(pred.offset((r + 3) * pred_stride).add(c) as *const __m128i),
                ];
                let x = sub_4_vecs_epi16(u, v);
                _mm_storeu_si128(diff.offset(r * diff_stride).add(c) as *mut __m128i, x[0]);
                _mm_storeu_si128(diff.offset((r + 1) * diff_stride).add(c) as *mut __m128i, x[1]);
                _mm_storeu_si128(diff.offset((r + 2) * diff_stride).add(c) as *mut __m128i, x[2]);
                _mm_storeu_si128(diff.offset((r + 3) * diff_stride).add(c) as *mut __m128i, x[3]);
            }
        }
    }
}
