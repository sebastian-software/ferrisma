/*
 * Copyright (c) 2023, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

// Translated by hand from upstream/aom/av1/common/arm/highbd_reconintra_neon.c
// (ADR 0056). Intrinsic sequences, helper structure, and names follow the
// original.
//
// Translation note: the stack scratch arrays `edge[]` are zero-initialised;
// the original leaves the padding beyond the copied edge uninitialised, and
// those lanes are either masked off or written past the compared edge in both
// versions.
use core::arch::aarch64::*;
use core::mem::MaybeUninit;
use crate::simd::aom_dsp__arm__mem_neon::st_u16x8_uninit_at;

#[inline]
#[target_feature(enable = "neon")]
pub(crate) fn load_u16x8(a: &[u16; 8]) -> uint16x8_t {
    let v = vdupq_n_u16(a[0]);
    let v = vsetq_lane_u16::<1>(a[1], v);
    let v = vsetq_lane_u16::<2>(a[2], v);
    let v = vsetq_lane_u16::<3>(a[3], v);
    let v = vsetq_lane_u16::<4>(a[4], v);
    let v = vsetq_lane_u16::<5>(a[5], v);
    let v = vsetq_lane_u16::<6>(a[6], v);
    vsetq_lane_u16::<7>(a[7], v)
}

#[inline]
#[target_feature(enable = "neon")]
pub(crate) fn store_u16x8_to_array(v: uint16x8_t) -> [u16; 8] {
    let u = vreinterpretq_u64_u16(v);
    let lo = vgetq_lane_u64::<0>(u);
    let hi = vgetq_lane_u64::<1>(u);
    [
        lo as u16,
        (lo >> 16) as u16,
        (lo >> 32) as u16,
        (lo >> 48) as u16,
        hi as u16,
        (hi >> 16) as u16,
        (hi >> 32) as u16,
        (hi >> 48) as u16,
    ]
}

#[inline]
#[target_feature(enable = "neon")]
fn hbd_filter_edge_s1_vec(cur: uint16x8_t, next: uint16x8_t) -> [u16; 8] {
    let s0 = vextq_u16::<1>(cur, next);
    let s1 = vextq_u16::<2>(cur, next);
    let s2 = vextq_u16::<3>(cur, next);
    // (4*a + 8*b + 4*c) >> 4 == (a + (b << 1) + c) >> 2
    let t0 = vaddq_u16(s0, s2);
    let t1 = vaddq_u16(s1, s1);
    store_u16x8_to_array(vrshrq_n_u16::<2>(vaddq_u16(t0, t1)))
}

#[inline]
#[target_feature(enable = "neon")]
fn hbd_filter_edge_s2_vec(
    cur: uint16x8_t,
    next: uint16x8_t,
    filter: uint16x8x3_t,
) -> [u16; 8] {
    let s0 = vextq_u16::<1>(cur, next);
    let s1 = vextq_u16::<2>(cur, next);
    let s2 = vextq_u16::<3>(cur, next);
    let mut accum = vmulq_u16(s0, filter.0);
    accum = vmlaq_u16(accum, s1, filter.1);
    accum = vmlaq_u16(accum, s2, filter.2);
    store_u16x8_to_array(vrshrq_n_u16::<4>(accum))
}

#[inline]
#[target_feature(enable = "neon")]
fn hbd_filter_edge_s3_vec(cur: uint16x8_t, next: uint16x8_t) -> [u16; 8] {
    let s1 = vextq_u16::<1>(cur, next);
    let s2 = vextq_u16::<2>(cur, next);
    let s3 = vextq_u16::<3>(cur, next);
    let s4 = vextq_u16::<4>(cur, next);
    // (2*a + 4*b + 4*c + 4*d + 2*e) >> 4 == (a + ((b + c + d) << 1) + e) >> 3
    let t0 = vaddq_u16(cur, s4);
    let mut t1 = vaddq_u16(s1, s2);
    t1 = vaddq_u16(t1, s3);
    t1 = vaddq_u16(t1, t1);
    store_u16x8_to_array(vrshrq_n_u16::<3>(vaddq_u16(t0, t1)))
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_filter_intra_edge_neon_slice(p: &mut [u16], strength: i32) {
    let sz = p.len();
    if sz <= 1 {
        return;
    }
    assert!(sz <= 129);

    let mut edge = [0u16; 144];
    edge[1..1 + sz].copy_from_slice(p);
    edge[0] = edge[1];
    edge[sz + 1] = edge[sz];
    edge[sz + 2] = edge[sz];

    let e8 = edge.as_chunks::<8>().0;
    // Don't overwrite first pixel.
    let (dst_chunks, dst_tail) = p[1..].as_chunks_mut::<8>();
    let n_full = dst_chunks.len();

    let mut cur = load_u16x8(&e8[0]);
    if strength == 1 {
        for (d, next_chunk) in dst_chunks.iter_mut().zip(&e8[1..]) {
            let next = load_u16x8(next_chunk);
            *d = hbd_filter_edge_s1_vec(cur, next);
            cur = next;
        }
        if !dst_tail.is_empty() {
            let arr = hbd_filter_edge_s1_vec(cur, load_u16x8(&e8[n_full + 1]));
            dst_tail.copy_from_slice(&arr[..dst_tail.len()]);
        }
    } else if strength == 2 {
        let filter = uint16x8x3_t(vdupq_n_u16(5), vdupq_n_u16(6), vdupq_n_u16(5));
        for (d, next_chunk) in dst_chunks.iter_mut().zip(&e8[1..]) {
            let next = load_u16x8(next_chunk);
            *d = hbd_filter_edge_s2_vec(cur, next, filter);
            cur = next;
        }
        if !dst_tail.is_empty() {
            let arr = hbd_filter_edge_s2_vec(cur, load_u16x8(&e8[n_full + 1]), filter);
            dst_tail.copy_from_slice(&arr[..dst_tail.len()]);
        }
    } else {
        for (d, next_chunk) in dst_chunks.iter_mut().zip(&e8[1..]) {
            let next = load_u16x8(next_chunk);
            *d = hbd_filter_edge_s3_vec(cur, next);
            cur = next;
        }
        if !dst_tail.is_empty() {
            let arr = hbd_filter_edge_s3_vec(cur, load_u16x8(&e8[n_full + 1]));
            dst_tail.copy_from_slice(&arr[..dst_tail.len()]);
        }
    }
}

// SAFETY: caller guarantees `sz` is in `0..=129` and `p` is aligned for `u16`
// and points to `sz` initialized readable and writable `u16` pixels.
pub unsafe extern "C-unwind" fn av1_highbd_filter_intra_edge_neon(p: *mut u16, sz: i32, strength: i32) {
    if strength != 0 && sz > 0 {
        highbd_filter_intra_edge_neon_slice(core::slice::from_raw_parts_mut(p, sz as usize), strength);
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_upsample_intra_edge_step_12(
    s0: uint16x8_t,
    next: uint16x8_t,
    pixel_val_max: uint16x8_t,
) -> uint16x8x2_t {
    let s1 = vextq_u16::<1>(s0, next);
    let s2 = vextq_u16::<2>(s0, next);
    let s3 = vextq_u16::<3>(s0, next);

    let t0 = vaddq_u16(s1, s2);
    let t1 = vaddq_u16(s0, s3);
    let mut acc0 = vmull_n_u16(vget_low_u16(t0), 9);
    acc0 = vqsubq_u32(acc0, vmovl_u16(vget_low_u16(t1)));
    let mut acc1 = vmull_n_u16(vget_high_u16(t0), 9);
    acc1 = vqsubq_u32(acc1, vmovl_u16(vget_high_u16(t1)));

    let res0 = vcombine_u16(vrshrn_n_u32::<4>(acc0), vrshrn_n_u32::<4>(acc1));
    // Clamp pixel values at bitdepth maximum.
    uint16x8x2_t(vminq_u16(res0, pixel_val_max), s2)
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_upsample_intra_edge_step_8_10(
    s0: uint16x8_t,
    next: uint16x8_t,
    pixel_val_max: uint16x8_t,
) -> uint16x8x2_t {
    let s1 = vextq_u16::<1>(s0, next);
    let s2 = vextq_u16::<2>(s0, next);
    let s3 = vextq_u16::<3>(s0, next);

    let t0 = vaddq_u16(s0, s3);
    let mut t1 = vaddq_u16(s1, s2);
    t1 = vmulq_n_u16(t1, 9);
    t1 = vqsubq_u16(t1, t0);

    let res0 = vrshrq_n_u16::<4>(t1);
    // Clamp pixel values at bitdepth maximum.
    uint16x8x2_t(vminq_u16(res0, pixel_val_max), s2)
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_upsample_intra_edge_neon_core(
    src: &[u16],
    p_m1: u16,
    bd: i32,
) -> ([uint16x8x2_t; 2], usize) {
    const MAX_UPSAMPLE_SZ: usize = 16;
    let sz = src.len();
    debug_assert!(sz <= MAX_UPSAMPLE_SZ);
    let mut edge = [0u16; 24];
    edge[0] = p_m1;
    edge[1] = p_m1;
    edge[2..2 + sz].copy_from_slice(src);
    edge[sz + 2] = edge[sz + 1];

    let e8 = edge.as_chunks::<8>().0;
    let v0 = load_u16x8(&e8[0]);
    let v1 = load_u16x8(&e8[1]);
    let z = vdupq_n_u16(0);
    let mut out = [uint16x8x2_t(z, z), uint16x8x2_t(z, z)];
    let pixel_val_max = vdupq_n_u16(((1 << bd) - 1) as u16);
    let chunks = sz.div_ceil(8);
    if bd == 12 {
        out[0] = highbd_upsample_intra_edge_step_12(v0, v1, pixel_val_max);
        if chunks > 1 {
            out[1] = highbd_upsample_intra_edge_step_12(v1, load_u16x8(&e8[2]), pixel_val_max);
        }
    } else {
        // Bit depth is 8 or 10.
        out[0] = highbd_upsample_intra_edge_step_8_10(v0, v1, pixel_val_max);
        if chunks > 1 {
            out[1] = highbd_upsample_intra_edge_step_8_10(v1, load_u16x8(&e8[2]), pixel_val_max);
        }
    }
    (out, chunks)
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_upsample_write_slice(
    dst: &mut [MaybeUninit<u16>],
    p_m1: u16,
    vecs: [uint16x8x2_t; 2],
    chunks: usize,
) {
    dst[0].write(p_m1);
    for (i, v) in vecs.into_iter().take(chunks).enumerate() {
        let base = 1 + i * 16;
        st_u16x8_uninit_at(dst, base, vzip1q_u16(v.0, v.1));
        st_u16x8_uninit_at(dst, base + 8, vzip2q_u16(v.0, v.1));
    }
}

// SAFETY: caller guarantees `sz` is in `0..=MAX_UPSAMPLE_SZ`, `p` is aligned
// for `u16`, `p` has readable initialized pixels at `[-1..sz]`, and `p` is
// writable for `[-2..(-1 + 16 * ceil(sz / 8))]`.
pub unsafe extern "C-unwind" fn av1_highbd_upsample_intra_edge_neon(p: *mut u16, sz: i32, bd: i32) {
    if sz == 0 { return; }
    let p_m1 = *p.offset(-1);
    let (vecs, chunks) = highbd_upsample_intra_edge_neon_core(core::slice::from_raw_parts(p, sz as usize), p_m1, bd);
    highbd_upsample_write_slice(core::slice::from_raw_parts_mut(p.offset(-2).cast(), 1 + chunks * 16), p_m1, vecs, chunks);
}
