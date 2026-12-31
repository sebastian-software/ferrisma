/*
 * Copyright (c) 2020, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

// Translated by hand from upstream/aom/av1/common/arm/reconintra_neon.c
// (ADR 0056). Intrinsic sequences, helper structure, and names follow the
// original.
//
// Translation notes:
// - The stack scratch arrays `edge[]` are zero-initialised; the original
//   leaves the padding beyond the copied edge uninitialised, and those lanes
//   are either masked off or written past the compared edge in both versions.
use core::arch::aarch64::*;
use core::mem::MaybeUninit;

use crate::av1::common::common_data::{tx_size_high, tx_size_wide};
use crate::simd::aom_dsp__arm__mem_neon::{
    array_mut, st_u8x8_uninit_at, strided_row_off, strided_slice_bounds,
};

const FILTER_INTRA_SCALE_BITS: i32 = 4;
const FILTER_INTRA_MODES: usize = 5;

/// `TX_SIZE` from av1/common/enums.h.
pub type TX_SIZE = u8;

// These kernels are a transposed version of those defined in reconintra.c,
// with the absolute value of the negatives taken in the top row.
#[repr(C, align(16))]
struct Aligned16<T>(T);

#[rustfmt::skip]
static av1_filter_intra_taps_neon: Aligned16<[[[u8; 8]; 7]; FILTER_INTRA_MODES]> = Aligned16([
    [
        [  6,  5,  3,  3,  4,  3,  3,  3 ],
        [ 10,  2,  1,  1,  6,  2,  2,  1 ],
        [  0, 10,  1,  1,  0,  6,  2,  2 ],
        [  0,  0, 10,  2,  0,  0,  6,  2 ],
        [  0,  0,  0, 10,  0,  0,  0,  6 ],
        [ 12,  9,  7,  5,  2,  2,  2,  3 ],
        [  0,  0,  0,  0, 12,  9,  7,  5 ],
    ],
    [
        [ 10,  6,  4,  2, 10,  6,  4,  2 ],
        [ 16,  0,  0,  0, 16,  0,  0,  0 ],
        [  0, 16,  0,  0,  0, 16,  0,  0 ],
        [  0,  0, 16,  0,  0,  0, 16,  0 ],
        [  0,  0,  0, 16,  0,  0,  0, 16 ],
        [ 10,  6,  4,  2,  0,  0,  0,  0 ],
        [  0,  0,  0,  0, 10,  6,  4,  2 ],
    ],
    [
        [  8,  8,  8,  8,  4,  4,  4,  4 ],
        [  8,  0,  0,  0,  4,  0,  0,  0 ],
        [  0,  8,  0,  0,  0,  4,  0,  0 ],
        [  0,  0,  8,  0,  0,  0,  4,  0 ],
        [  0,  0,  0,  8,  0,  0,  0,  4 ],
        [ 16, 16, 16, 16,  0,  0,  0,  0 ],
        [  0,  0,  0,  0, 16, 16, 16, 16 ],
    ],
    [
        [  2,  1,  1,  0,  1,  1,  1,  1 ],
        [  8,  3,  2,  1,  4,  3,  2,  2 ],
        [  0,  8,  3,  2,  0,  4,  3,  2 ],
        [  0,  0,  8,  3,  0,  0,  4,  3 ],
        [  0,  0,  0,  8,  0,  0,  0,  4 ],
        [ 10,  6,  4,  2,  3,  4,  4,  3 ],
        [  0,  0,  0,  0, 10,  6,  4,  3 ],
    ],
    [
        [ 12, 10,  9,  8, 10,  9,  8,  7 ],
        [ 14,  0,  0,  0, 12,  1,  0,  0 ],
        [  0, 14,  0,  0,  0, 12,  0,  0 ],
        [  0,  0, 14,  0,  0,  0, 12,  1 ],
        [  0,  0,  0, 14,  0,  0,  0, 12 ],
        [ 14, 12, 11, 10,  0,  0,  1,  1 ],
        [  0,  0,  0,  0, 14, 12, 11,  9 ],
    ],
]);

#[inline]
#[target_feature(enable = "neon")]
pub(crate) fn load_u8x8(s: &[u8; 8]) -> uint8x8_t {
    vreinterpret_u8_u64(vdup_n_u64(u64::from_ne_bytes(*s)))
}

#[inline]
#[target_feature(enable = "neon")]
pub(crate) fn load_u8x4_dup(s: &[u8; 4]) -> uint8x8_t {
    vreinterpret_u8_u32(vdup_n_u32(u32::from_ne_bytes(*s)))
}

#[inline]
#[target_feature(enable = "neon")]
pub(crate) fn store_u8x8_uninit(dst: &mut [MaybeUninit<u8>; 8], val: uint8x8_t) {
    let bytes = vget_lane_u64::<0>(vreinterpret_u64_u8(val)).to_ne_bytes();
    dst.write_copy_of_slice(&bytes);
}

#[inline]
#[target_feature(enable = "neon")]
fn store_u8x4_x2_uninit(
    dst0: &mut [MaybeUninit<u8>; 4],
    dst1: &mut [MaybeUninit<u8>; 4],
    val: uint8x8_t,
) {
    let u = vreinterpret_u32_u8(val);
    dst0.write_copy_of_slice(&vget_lane_u32::<0>(u).to_ne_bytes());
    dst1.write_copy_of_slice(&vget_lane_u32::<1>(u).to_ne_bytes());
}

#[inline]
#[target_feature(enable = "neon")]
#[allow(clippy::too_many_arguments)]
fn filter_intra_predictor(
    s0: uint8x8_t,
    s1: uint8x8_t,
    s2: uint8x8_t,
    s3: uint8x8_t,
    s4: uint8x8_t,
    s5: uint8x8_t,
    s6: uint8x8_t,
    f0: uint8x8_t,
    f1: uint8x8_t,
    f2: uint8x8_t,
    f3: uint8x8_t,
    f4: uint8x8_t,
    f5: uint8x8_t,
    f6: uint8x8_t,
) -> uint8x8_t {
    let mut acc = vmull_u8(s1, f1);
    // First row of each filter has all negative values so subtract.
    acc = vmlsl_u8(acc, s0, f0);
    acc = vmlal_u8(acc, s2, f2);
    acc = vmlal_u8(acc, s3, f3);
    acc = vmlal_u8(acc, s4, f4);
    acc = vmlal_u8(acc, s5, f5);
    acc = vmlal_u8(acc, s6, f6);

    vqrshrun_n_s16::<FILTER_INTRA_SCALE_BITS>(vreinterpretq_s16_u16(acc))
}

#[inline]
#[target_feature(enable = "neon")]
fn load_filter_intra_taps(mode: usize) -> [uint8x8_t; 7] {
    let taps = &av1_filter_intra_taps_neon.0[mode];
    [
        load_u8x8(&taps[0]),
        load_u8x8(&taps[1]),
        load_u8x8(&taps[2]),
        load_u8x8(&taps[3]),
        load_u8x8(&taps[4]),
        load_u8x8(&taps[5]),
        load_u8x8(&taps[6]),
    ]
}

#[inline]
#[target_feature(enable = "neon")]
fn filter_intra_4x2(
    s1234: uint8x8_t,
    d0: &mut [MaybeUninit<u8>; 4],
    d1: &mut [MaybeUninit<u8>; 4],
    top_left: u8,
    left0: u8,
    left1: u8,
    f: [uint8x8_t; 7],
) -> uint8x8_t {
    let [f0, f1, f2, f3, f4, f5, f6] = f;
    let res = filter_intra_predictor(
        vdup_n_u8(top_left),
        vdup_lane_u8::<0>(s1234),
        vdup_lane_u8::<1>(s1234),
        vdup_lane_u8::<2>(s1234),
        vdup_lane_u8::<3>(s1234),
        vdup_n_u8(left0),
        vdup_n_u8(left1),
        f0,
        f1,
        f2,
        f3,
        f4,
        f5,
        f6,
    );
    store_u8x4_x2_uninit(d0, d1, res);
    vext_u8::<4>(res, res)
}

#[inline]
#[target_feature(enable = "neon")]
fn filter_intra_8x2(
    s1234: uint8x8_t,
    d0: &mut [MaybeUninit<u8>; 8],
    d1: &mut [MaybeUninit<u8>; 8],
    top_left: u8,
    left0: u8,
    left1: u8,
    f: [uint8x8_t; 7],
) -> uint8x8_t {
    let [f0, f1, f2, f3, f4, f5, f6] = f;
    let s4_lo = vdup_lane_u8::<3>(s1234);
    let res_lo = filter_intra_predictor(
        vdup_n_u8(top_left),
        vdup_lane_u8::<0>(s1234),
        vdup_lane_u8::<1>(s1234),
        vdup_lane_u8::<2>(s1234),
        s4_lo,
        vdup_n_u8(left0),
        vdup_n_u8(left1),
        f0,
        f1,
        f2,
        f3,
        f4,
        f5,
        f6,
    );
    let res_hi = filter_intra_predictor(
        s4_lo,
        vdup_lane_u8::<4>(s1234),
        vdup_lane_u8::<5>(s1234),
        vdup_lane_u8::<6>(s1234),
        vdup_lane_u8::<7>(s1234),
        vdup_lane_u8::<3>(res_lo),
        vdup_lane_u8::<7>(res_lo),
        f0,
        f1,
        f2,
        f3,
        f4,
        f5,
        f6,
    );
    let res = vzip_u32(vreinterpret_u32_u8(res_lo), vreinterpret_u32_u8(res_hi));
    let row1 = vreinterpret_u8_u32(res.1);
    store_u8x8_uninit(d0, vreinterpret_u8_u32(res.0));
    store_u8x8_uninit(d1, row1);
    row1
}

#[inline]
#[target_feature(enable = "neon")]
fn filter_intra_wide_row_pair(
    prev_row: &[u8],
    dst_row0: &mut [MaybeUninit<u8>],
    dst_row1: &mut [MaybeUninit<u8>],
    next_prev: &mut [u8],
    top_left: u8,
    left0: u8,
    left1: u8,
    f: [uint8x8_t; 7],
) {
    let [f0, f1, f2, f3, f4, f5, f6] = f;
    let mut s0_lo = vdup_n_u8(top_left);
    let mut s5_lo = vdup_n_u8(left0);
    let mut s6_lo = vdup_n_u8(left1);

    for (((p, d0), d1), np) in prev_row
        .as_chunks::<8>()
        .0
        .iter()
        .zip(dst_row0.as_chunks_mut::<8>().0.iter_mut())
        .zip(dst_row1.as_chunks_mut::<8>().0.iter_mut())
        .zip(next_prev.as_chunks_mut::<8>().0.iter_mut())
    {
        let s1234 = load_u8x8(p);
        let s4_lo = vdup_lane_u8::<3>(s1234);
        let res_lo = filter_intra_predictor(
            s0_lo,
            vdup_lane_u8::<0>(s1234),
            vdup_lane_u8::<1>(s1234),
            vdup_lane_u8::<2>(s1234),
            s4_lo,
            s5_lo,
            s6_lo,
            f0,
            f1,
            f2,
            f3,
            f4,
            f5,
            f6,
        );

        let s4_hi = vdup_lane_u8::<7>(s1234);
        let res_hi = filter_intra_predictor(
            s4_lo,
            vdup_lane_u8::<4>(s1234),
            vdup_lane_u8::<5>(s1234),
            vdup_lane_u8::<6>(s1234),
            s4_hi,
            vdup_lane_u8::<3>(res_lo),
            vdup_lane_u8::<7>(res_lo),
            f0,
            f1,
            f2,
            f3,
            f4,
            f5,
            f6,
        );

        let res = vzip_u32(vreinterpret_u32_u8(res_lo), vreinterpret_u32_u8(res_hi));
        let r1_bytes = vget_lane_u64::<0>(vreinterpret_u64_u32(res.1)).to_ne_bytes();
        store_u8x8_uninit(d0, vreinterpret_u8_u32(res.0));
        d1.write_copy_of_slice(&r1_bytes);
        *np = r1_bytes;

        s0_lo = s4_hi;
        s5_lo = vdup_lane_u8::<3>(res_hi);
        s6_lo = vdup_lane_u8::<7>(res_hi);
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn filter_intra_predictor_slice(
    dst: &mut [MaybeUninit<u8>],
    dr0: usize,
    stride: isize,
    width: usize,
    above: &[u8],
    top_left_init: u8,
    left: &[u8],
    mode: i32,
) {
    let f = load_filter_intra_taps(mode as usize);
    let left_pairs = left.as_chunks::<2>().0;
    if left_pairs.is_empty() {
        return;
    }
    let mut top_left = top_left_init;
    if width == 4 {
        let mut prev = load_u8x4_dup(above[..4].try_into().unwrap());
        for (p_idx, &[l0, l1]) in left_pairs.iter().enumerate() {
            let o0 = strided_row_off(dr0, 2 * p_idx, stride);
            let o1 = strided_row_off(dr0, 2 * p_idx + 1, stride);
            let mut d0 = [MaybeUninit::uninit(); 4];
            let mut d1 = [MaybeUninit::uninit(); 4];
            prev = filter_intra_4x2(prev, &mut d0, &mut d1, top_left, l0, l1, f);
            array_mut::<_, 4>(dst, o0).copy_from_slice(&d0);
            array_mut::<_, 4>(dst, o1).copy_from_slice(&d1);
            top_left = l1;
        }
    } else if width == 8 {
        let mut prev = load_u8x8(above[..8].try_into().unwrap());
        for (p_idx, &[l0, l1]) in left_pairs.iter().enumerate() {
            let o0 = strided_row_off(dr0, 2 * p_idx, stride);
            let o1 = strided_row_off(dr0, 2 * p_idx + 1, stride);
            let mut d0 = [MaybeUninit::uninit(); 8];
            let mut d1 = [MaybeUninit::uninit(); 8];
            prev = filter_intra_8x2(prev, &mut d0, &mut d1, top_left, l0, l1, f);
            array_mut::<_, 8>(dst, o0).copy_from_slice(&d0);
            array_mut::<_, 8>(dst, o1).copy_from_slice(&d1);
            top_left = l1;
        }
    } else {
        let mut prev_buf = [0u8; 32];
        let mut next_buf = [0u8; 32];
        prev_buf[..width].copy_from_slice(&above[..width]);
        for (p_idx, &[l0, l1]) in left_pairs.iter().enumerate() {
            let o0 = strided_row_off(dr0, 2 * p_idx, stride);
            let o1 = strided_row_off(dr0, 2 * p_idx + 1, stride);
            let mut row0 = [MaybeUninit::uninit(); 32];
            let mut row1 = [MaybeUninit::uninit(); 32];
            filter_intra_wide_row_pair(
                &prev_buf[..width],
                &mut row0[..width],
                &mut row1[..width],
                &mut next_buf[..width],
                top_left,
                l0,
                l1,
                f,
            );
            dst[o0..o0 + width].copy_from_slice(&row0[..width]);
            dst[o1..o1 + width].copy_from_slice(&row1[..width]);
            prev_buf[..width].copy_from_slice(&next_buf[..width]);
            top_left = l1;
        }
    }
}

// SAFETY: caller guarantees `tx_size` has `width <= 32` (multiple of 4) and
// `height <= 32` (multiple of 2), `mode` is in `0..FILTER_INTRA_MODES`,
// `above` is readable for `[-1..width]`, `left` is readable for `[0..height]`,
// `stride.unsigned_abs() >= width` so `dst` rows are pairwise disjoint, `dst`
// has `height` writable (possibly uninitialized) rows of `width` bytes at
// stride `stride`, and `dst` does not overlap `above` or `left`.
pub unsafe extern "C-unwind" fn av1_filter_intra_predictor_neon(
    dst: *mut u8,
    stride: isize,
    tx_size: TX_SIZE,
    above: *const u8,
    left: *const u8,
    mode: i32,
) {
    let (w, h) = (tx_size_wide[tx_size as usize] as usize, tx_size_high[tx_size as usize] as usize);
    let (doff, dr0, dlen) = strided_slice_bounds(h, stride, w);
    filter_intra_predictor_slice(
        core::slice::from_raw_parts_mut(dst.offset(doff).cast(), dlen), dr0, stride, w,
        core::slice::from_raw_parts(above, w), *above.offset(-1), core::slice::from_raw_parts(left, h), mode,
    );
}

#[inline]
#[target_feature(enable = "neon")]
fn filter_edge_s1_vec(cur: uint8x8_t, next: uint8x8_t) -> [u8; 8] {
    let s0 = vext_u8::<1>(cur, next);
    let s1 = vext_u8::<2>(cur, next);
    let s2 = vext_u8::<3>(cur, next);
    // (4*a + 8*b + 4*c) >> 4 == (a + (b << 1) + c) >> 2
    let t0 = vaddl_u8(s0, s2);
    let t1 = vaddl_u8(s1, s1);
    let res = vrshrn_n_u16::<2>(vaddq_u16(t0, t1));
    vget_lane_u64::<0>(vreinterpret_u64_u8(res)).to_ne_bytes()
}

#[inline]
#[target_feature(enable = "neon")]
fn filter_edge_s2_vec(cur: uint8x8_t, next: uint8x8_t, filter: uint8x8x3_t) -> [u8; 8] {
    let s0 = vext_u8::<1>(cur, next);
    let s1 = vext_u8::<2>(cur, next);
    let s2 = vext_u8::<3>(cur, next);
    let mut accum = vmull_u8(s0, filter.0);
    accum = vmlal_u8(accum, s1, filter.1);
    accum = vmlal_u8(accum, s2, filter.2);
    let res = vrshrn_n_u16::<4>(accum);
    vget_lane_u64::<0>(vreinterpret_u64_u8(res)).to_ne_bytes()
}

#[inline]
#[target_feature(enable = "neon")]
fn filter_edge_s3_vec(cur: uint8x8_t, next: uint8x8_t) -> [u8; 8] {
    let s1 = vext_u8::<1>(cur, next);
    let s2 = vext_u8::<2>(cur, next);
    let s3 = vext_u8::<3>(cur, next);
    let s4 = vext_u8::<4>(cur, next);
    // (2*a + 4*b + 4*c + 4*d + 2*e) >> 4 == (a + ((b + c + d) << 1) + e) >> 3
    let t0 = vaddl_u8(cur, s4);
    let mut t1 = vaddl_u8(s1, s2);
    t1 = vaddw_u8(t1, s3);
    t1 = vaddq_u16(t1, t1);
    let res = vrshrn_n_u16::<3>(vaddq_u16(t0, t1));
    vget_lane_u64::<0>(vreinterpret_u64_u8(res)).to_ne_bytes()
}

#[inline]
#[target_feature(enable = "neon")]
fn filter_intra_edge_neon_slice(p: &mut [u8], strength: i32) {
    let sz = p.len();
    if sz <= 1 {
        return;
    }
    assert!(sz <= 129);

    let mut edge = [0u8; 144];
    edge[1..1 + sz].copy_from_slice(p);
    edge[0] = edge[1];
    edge[sz + 1] = edge[sz];
    edge[sz + 2] = edge[sz];

    let e8 = edge.as_chunks::<8>().0;
    // Don't overwrite first pixel.
    let (dst_chunks, dst_tail) = p[1..].as_chunks_mut::<8>();
    let n_full = dst_chunks.len();

    let mut cur = load_u8x8(&e8[0]);
    if strength == 1 {
        for (i, d) in dst_chunks.iter_mut().enumerate() {
            let next = load_u8x8(&e8[i + 1]);
            *d = filter_edge_s1_vec(cur, next);
            cur = next;
        }
        if !dst_tail.is_empty() {
            let bytes = filter_edge_s1_vec(cur, load_u8x8(&e8[n_full + 1]));
            dst_tail.copy_from_slice(&bytes[..dst_tail.len()]);
        }
    } else if strength == 2 {
        let filter = uint8x8x3_t(vdup_n_u8(5), vdup_n_u8(6), vdup_n_u8(5));
        for (i, d) in dst_chunks.iter_mut().enumerate() {
            let next = load_u8x8(&e8[i + 1]);
            *d = filter_edge_s2_vec(cur, next, filter);
            cur = next;
        }
        if !dst_tail.is_empty() {
            let bytes = filter_edge_s2_vec(cur, load_u8x8(&e8[n_full + 1]), filter);
            dst_tail.copy_from_slice(&bytes[..dst_tail.len()]);
        }
    } else {
        for (i, d) in dst_chunks.iter_mut().enumerate() {
            let next = load_u8x8(&e8[i + 1]);
            *d = filter_edge_s3_vec(cur, next);
            cur = next;
        }
        if !dst_tail.is_empty() {
            let bytes = filter_edge_s3_vec(cur, load_u8x8(&e8[n_full + 1]));
            dst_tail.copy_from_slice(&bytes[..dst_tail.len()]);
        }
    }
}

// SAFETY: caller guarantees `sz` is in `0..=129` and `p` points to `sz`
// initialized readable and writable `u8` pixels.
pub unsafe extern "C-unwind" fn av1_filter_intra_edge_neon(p: *mut u8, sz: i32, strength: i32) {
    if strength != 0 && sz > 0 {
        filter_intra_edge_neon_slice(core::slice::from_raw_parts_mut(p, sz as usize), strength);
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn upsample_intra_edge_step_vec(s0: uint8x8_t, next: uint8x8_t) -> uint8x8x2_t {
    let s1 = vext_u8::<1>(s0, next);
    let s2 = vext_u8::<2>(s0, next);
    let s3 = vext_u8::<3>(s0, next);

    let t0 = vreinterpretq_s16_u16(vaddl_u8(s0, s3));
    let mut t1 = vreinterpretq_s16_u16(vaddl_u8(s1, s2));
    t1 = vmulq_n_s16(t1, 9);
    t1 = vsubq_s16(t1, t0);

    uint8x8x2_t(vqrshrun_n_s16::<4>(t1), s2)
}

#[inline]
#[target_feature(enable = "neon")]
fn upsample_intra_edge_neon_core(src: &[u8], p_m1: u8) -> ([uint8x8x2_t; 2], usize) {
    let sz = src.len();
    let mut edge = [0u8; 24];
    edge[0] = p_m1;
    edge[1] = p_m1;
    edge[2..2 + sz].copy_from_slice(src);
    edge[sz + 2] = edge[sz + 1];

    let e8 = edge.as_chunks::<8>().0;
    let v0 = load_u8x8(&e8[0]);
    let v1 = load_u8x8(&e8[1]);
    let z = vdup_n_u8(0);
    let mut out = [uint8x8x2_t(z, z), uint8x8x2_t(z, z)];
    let chunks = sz.div_ceil(8);
    out[0] = upsample_intra_edge_step_vec(v0, v1);
    if chunks > 1 {
        out[1] = upsample_intra_edge_step_vec(v1, load_u8x8(&e8[2]));
    }
    (out, chunks)
}

#[inline]
#[target_feature(enable = "neon")]
fn upsample_write_slice(
    dst: &mut [MaybeUninit<u8>],
    p_m1: u8,
    vecs: [uint8x8x2_t; 2],
    chunks: usize,
) {
    dst[0].write(p_m1);
    for (i, v) in vecs.into_iter().take(chunks).enumerate() {
        let base = 1 + i * 16;
        st_u8x8_uninit_at(dst, base, vzip1_u8(v.0, v.1));
        st_u8x8_uninit_at(dst, base + 8, vzip2_u8(v.0, v.1));
    }
}

// SAFETY: caller guarantees `sz` is in `0..=MAX_UPSAMPLE_SZ`, `p` has readable
// initialized pixels at `[-1..sz]`, and `p` is writable for
// `[-2..(-1 + 16 * ceil(sz / 8))]`.
pub unsafe extern "C-unwind" fn av1_upsample_intra_edge_neon(p: *mut u8, sz: i32) {
    if sz == 0 { return; }
    let p_m1 = *p.offset(-1);
    let (vecs, chunks) = upsample_intra_edge_neon_core(core::slice::from_raw_parts(p, sz as usize), p_m1);
    upsample_write_slice(core::slice::from_raw_parts_mut(p.offset(-2).cast(), 1 + chunks * 16), p_m1, vecs, chunks);
}
