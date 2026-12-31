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

// Translated by hand from upstream/aom/aom_dsp/arm/subtract_neon.c (ADR 0056).
use core::arch::aarch64::*;
use core::mem::MaybeUninit;

use crate::aom_ports::mem::CONVERT_TO_SHORTPTR;
use crate::simd::aom_dsp__arm__mem_neon::{
    for_each_row_triple, for_each_row_triple_dyn, ld_u16x4, ld_u16x8, ld_u8x16, load_u8x8,
    plane_span, st_s16x4_uninit, store_s16x8,
};

#[inline]
#[target_feature(enable = "neon")]
fn subtract_block_slice(
    rows: i32,
    cols: i32,
    diff: &mut [MaybeUninit<i16>],
    diff_stride: usize,
    src: &[u8],
    src_stride: usize,
    pred: &[u8],
    pred_stride: usize,
) {
    let (r, c) = (rows as usize, cols as usize);
    if cols > 16 {
        for_each_row_triple_dyn(diff, diff_stride, src, src_stride, pred, pred_stride, c, r, |dr, sr, pr| {
            for ((dc, sc), pc) in dr
                .as_chunks_mut::<32>()
                .0
                .iter_mut()
                .zip(sr.as_chunks::<32>().0.iter())
                .zip(pr.as_chunks::<32>().0.iter())
            {
                let (s0, s1) = sc.split_first_chunk::<16>().unwrap();
                let s1: &[u8; 16] = s1.try_into().unwrap();
                let (p0, p1) = pc.split_first_chunk::<16>().unwrap();
                let p1: &[u8; 16] = p1.try_into().unwrap();
                let (v_src_00, v_src_16) = (ld_u8x16(s0), ld_u8x16(s1));
                let (v_pred_00, v_pred_16) = (ld_u8x16(p0), ld_u8x16(p1));
                let (d_chunks, _) = dc.as_chunks_mut::<8>();
                store_s16x8(&mut d_chunks[0], vreinterpretq_s16_u16(vsubl_u8(vget_low_u8(v_src_00), vget_low_u8(v_pred_00))));
                store_s16x8(&mut d_chunks[1], vreinterpretq_s16_u16(vsubl_u8(vget_high_u8(v_src_00), vget_high_u8(v_pred_00))));
                store_s16x8(&mut d_chunks[2], vreinterpretq_s16_u16(vsubl_u8(vget_low_u8(v_src_16), vget_low_u8(v_pred_16))));
                store_s16x8(&mut d_chunks[3], vreinterpretq_s16_u16(vsubl_u8(vget_high_u8(v_src_16), vget_high_u8(v_pred_16))));
            }
        });
    } else if cols > 8 {
        for_each_row_triple::<MaybeUninit<i16>, u8, u8, 16>(
            diff,
            diff_stride,
            src,
            src_stride,
            pred,
            pred_stride,
            r,
            |dr, sr, pr| {
                let v_src = ld_u8x16(sr);
                let v_pred = ld_u8x16(pr);
                let (d0, d1) = dr.split_first_chunk_mut::<8>().unwrap();
                let d1: &mut [MaybeUninit<i16>; 8] = d1.try_into().unwrap();
                store_s16x8(d0, vreinterpretq_s16_u16(vsubl_u8(vget_low_u8(v_src), vget_low_u8(v_pred))));
                store_s16x8(d1, vreinterpretq_s16_u16(vsubl_u8(vget_high_u8(v_src), vget_high_u8(v_pred))));
            },
        );
    } else if cols > 4 {
        for_each_row_triple::<MaybeUninit<i16>, u8, u8, 8>(
            diff,
            diff_stride,
            src,
            src_stride,
            pred,
            pred_stride,
            r,
            |dr, sr, pr| {
                store_s16x8(dr, vreinterpretq_s16_u16(vsubl_u8(load_u8x8(sr), load_u8x8(pr))));
            },
        );
    } else {
        for_each_row_triple_dyn(diff, diff_stride, src, src_stride, pred, pred_stride, c, r, |dr, sr, pr| {
            for ((d, &s), &p) in dr.iter_mut().zip(sr.iter()).zip(pr.iter()) {
                d.write((s as i32 - p as i32) as i16);
            }
        });
    }
}

// SAFETY: caller guarantees `rows > 0`, `cols > 0` (multiple of 32 when > 16,
// 16 when > 8, 8 when > 4), `src` and `pred` each point to `rows` readable
// rows of `cols` `u8` values at their strides, and `diff` points to `rows`
// writable rows of `cols` `i16` values at `diff_stride`.
pub unsafe extern "C-unwind" fn aom_subtract_block_neon(
    rows: i32,
    cols: i32,
    diff: *mut i16,
    diff_stride: isize,
    src: *const u8,
    src_stride: isize,
    pred: *const u8,
    pred_stride: isize,
) {
    let (ds, ss, ps, r, c) = (diff_stride as usize, src_stride as usize, pred_stride as usize, rows as usize, cols as usize);
    let diff_s = core::slice::from_raw_parts_mut(diff.cast::<MaybeUninit<i16>>(), plane_span(r, ds, c));
    let src_s = core::slice::from_raw_parts(src, plane_span(r, ss, c));
    let pred_s = core::slice::from_raw_parts(pred, plane_span(r, ps, c));
    subtract_block_slice(rows, cols, diff_s, ds, src_s, ss, pred_s, ps);
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_subtract_block_slice(
    rows: i32,
    cols: i32,
    diff: &mut [MaybeUninit<i16>],
    diff_stride: usize,
    src: &[u16],
    src_stride: usize,
    pred: &[u16],
    pred_stride: usize,
) {
    let (r, c) = (rows as usize, cols as usize);
    if cols > 16 {
        for_each_row_triple_dyn(diff, diff_stride, src, src_stride, pred, pred_stride, c, r, |dr, sr, pr| {
            for ((dc, sc), pc) in dr
                .as_chunks_mut::<16>()
                .0
                .iter_mut()
                .zip(sr.as_chunks::<16>().0.iter())
                .zip(pr.as_chunks::<16>().0.iter())
            {
                let (s0, s1) = sc.split_first_chunk::<8>().unwrap();
                let s1: &[u16; 8] = s1.try_into().unwrap();
                let (p0, p1) = pc.split_first_chunk::<8>().unwrap();
                let p1: &[u16; 8] = p1.try_into().unwrap();
                let (d0, d1) = dc.split_first_chunk_mut::<8>().unwrap();
                let d1: &mut [MaybeUninit<i16>; 8] = d1.try_into().unwrap();
                store_s16x8(d0, vreinterpretq_s16_u16(vsubq_u16(ld_u16x8(s0), ld_u16x8(p0))));
                store_s16x8(d1, vreinterpretq_s16_u16(vsubq_u16(ld_u16x8(s1), ld_u16x8(p1))));
            }
        });
    } else if cols > 8 {
        for_each_row_triple::<MaybeUninit<i16>, u16, u16, 16>(
            diff,
            diff_stride,
            src,
            src_stride,
            pred,
            pred_stride,
            r,
            |dr, sr, pr| {
                let (s0, s1) = sr.split_first_chunk::<8>().unwrap();
                let s1: &[u16; 8] = s1.try_into().unwrap();
                let (p0, p1) = pr.split_first_chunk::<8>().unwrap();
                let p1: &[u16; 8] = p1.try_into().unwrap();
                let (d0, d1) = dr.split_first_chunk_mut::<8>().unwrap();
                let d1: &mut [MaybeUninit<i16>; 8] = d1.try_into().unwrap();
                store_s16x8(d0, vreinterpretq_s16_u16(vsubq_u16(ld_u16x8(s0), ld_u16x8(p0))));
                store_s16x8(d1, vreinterpretq_s16_u16(vsubq_u16(ld_u16x8(s1), ld_u16x8(p1))));
            },
        );
    } else if cols > 4 {
        for_each_row_triple::<MaybeUninit<i16>, u16, u16, 8>(
            diff,
            diff_stride,
            src,
            src_stride,
            pred,
            pred_stride,
            r,
            |dr, sr, pr| {
                store_s16x8(dr, vreinterpretq_s16_u16(vsubq_u16(ld_u16x8(sr), ld_u16x8(pr))));
            },
        );
    } else {
        for_each_row_triple::<MaybeUninit<i16>, u16, u16, 4>(
            diff,
            diff_stride,
            src,
            src_stride,
            pred,
            pred_stride,
            r,
            |dr, sr, pr| {
                st_s16x4_uninit(dr, vreinterpret_s16_u16(vsub_u16(ld_u16x4(sr), ld_u16x4(pr))));
            },
        );
    }
}

// SAFETY: caller guarantees `rows > 0` (even when `cols <= 8`), `cols` is
// 4, 8, 16, or a positive multiple of 16, `src8` and `pred8` encode valid
// `u16` pointers (via `CONVERT_TO_SHORTPTR`) to `rows` readable rows of `cols`
// `u16` values at their strides, and `diff` points to `rows` writable rows of
// `cols` `i16` values at `diff_stride`.
pub unsafe extern "C-unwind" fn aom_highbd_subtract_block_neon(
    rows: i32,
    cols: i32,
    diff: *mut i16,
    diff_stride: isize,
    src8: *const u8,
    src_stride: isize,
    pred8: *const u8,
    pred_stride: isize,
) {
    let (ds, ss, ps, r, c) = (diff_stride as usize, src_stride as usize, pred_stride as usize, rows as usize, cols as usize);
    let diff_s = core::slice::from_raw_parts_mut(diff.cast::<MaybeUninit<i16>>(), plane_span(r, ds, c));
    let src_s = core::slice::from_raw_parts(CONVERT_TO_SHORTPTR(src8), plane_span(r, ss, c));
    let pred_s = core::slice::from_raw_parts(CONVERT_TO_SHORTPTR(pred8), plane_span(r, ps, c));
    highbd_subtract_block_slice(rows, cols, diff_s, ds, src_s, ss, pred_s, ps);
}
