/*
 * Copyright (c) 2022, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

// Translated by hand from upstream/aom/aom_dsp/arm/highbd_loopfilter_neon.c
// (ADR 0056). Function names, helper structure, and intrinsic sequences follow
// the original; only the AOM_ARCH_AARCH64 branch of permute_acdb64 is
// retained. The `int` thresholds passed to `uint16_t` parameters keep C's
// implicit conversion (`as u16`).
#![allow(non_snake_case, non_upper_case_globals, unused_assignments, unused_mut)]
#![allow(clippy::all)]

use core::arch::aarch64::*;

use crate::simd::aom_dsp__arm__mem_neon::*;

#[inline]
#[target_feature(enable = "neon")]
pub(crate) fn transpose_u16_4x4(a: &mut [uint16x4_t; 4]) {
    let b = vtrn_u16(a[0], a[1]);
    let c = vtrn_u16(a[2], a[3]);
    let d = vtrn_u32(vreinterpret_u32_u16(b.0), vreinterpret_u32_u16(c.0));
    let e = vtrn_u32(vreinterpret_u32_u16(b.1), vreinterpret_u32_u16(c.1));
    a[0] = vreinterpret_u16_u32(d.0);
    a[1] = vreinterpret_u16_u32(e.0);
    a[2] = vreinterpret_u16_u32(d.1);
    a[3] = vreinterpret_u16_u32(e.1);
}

#[inline]
#[target_feature(enable = "neon")]
pub(crate) fn transpose_u16_4x8(a: &mut [uint16x8_t; 4]) {
    let b0 = vtrnq_u16(a[0], a[1]);
    let b1 = vtrnq_u16(a[2], a[3]);
    let c0 = vtrnq_u32(vreinterpretq_u32_u16(b0.0), vreinterpretq_u32_u16(b1.0));
    let c1 = vtrnq_u32(vreinterpretq_u32_u16(b0.1), vreinterpretq_u32_u16(b1.1));
    a[0] = vreinterpretq_u16_u32(c0.0);
    a[1] = vreinterpretq_u16_u32(c1.0);
    a[2] = vreinterpretq_u16_u32(c0.1);
    a[3] = vreinterpretq_u16_u32(c1.1);
}

#[inline]
#[target_feature(enable = "neon")]
fn loop_filter_transpose_u16_4x8(a: &mut [uint16x8_t; 4]) {
    let b0 = vtrnq_u16(a[0], a[1]);
    let b1 = vtrnq_u16(a[2], a[3]);
    let r0 = vrev64q_u32(vreinterpretq_u32_u16(b0.1));
    let r1 = vrev64q_u32(vreinterpretq_u32_u16(b1.1));
    let c0 = vzipq_u32(vreinterpretq_u32_u16(b0.0), vreinterpretq_u32_u16(b1.0));
    let c1 = vzipq_u32(r0, r1);
    let d0_0 = vreinterpretq_u16_u64(vtrn1q_u64(
        vreinterpretq_u64_u32(c0.0),
        vreinterpretq_u64_u32(c1.1),
    ));
    let d0_1 = vreinterpretq_u16_u64(vtrn2q_u64(
        vreinterpretq_u64_u32(c0.0),
        vreinterpretq_u64_u32(c1.1),
    ));
    let d1_0 = vreinterpretq_u16_u64(vtrn1q_u64(
        vreinterpretq_u64_u32(c1.0),
        vreinterpretq_u64_u32(c0.1),
    ));
    let d1_1 = vreinterpretq_u16_u64(vtrn2q_u64(
        vreinterpretq_u64_u32(c1.0),
        vreinterpretq_u64_u32(c0.1),
    ));
    a[0] = d1_0; // p0q0
    a[1] = d0_1; // p1q1
    a[2] = d1_1; // p2q2
    a[3] = d0_0; // p3q3
}

#[inline]
#[target_feature(enable = "neon")]
fn clip3_s16(val: int16x4_t, low: int16x4_t, high: int16x4_t) -> int16x4_t {
    vmin_s16(vmax_s16(val, low), high)
}

#[inline]
#[target_feature(enable = "neon")]
fn convert_to_unsigned_pixel_u16(val: int16x8_t, bitdepth: i32) -> uint16x8_t {
    let low: int16x8_t = vdupq_n_s16(0);
    let high: uint16x8_t = vdupq_n_u16(((1 << bitdepth) - 1) as u16);

    vminq_u16(vreinterpretq_u16_s16(vmaxq_s16(val, low)), high)
}

// (abs(p1 - p0) > thresh) || (abs(q1 - q0) > thresh)
#[inline]
#[target_feature(enable = "neon")]
fn hev(abd_p0p1_q0q1: uint16x8_t, thresh: u16) -> uint16x4_t {
    let a: uint16x8_t = vcgtq_u16(abd_p0p1_q0q1, vdupq_n_u16(thresh));
    vorr_u16(vget_low_u16(a), vget_high_u16(a))
}

// abs(p0 - q0) * 2 + abs(p1 - q1) / 2 <= outer_thresh
#[inline]
#[target_feature(enable = "neon")]
fn outer_threshold(
    p1: uint16x4_t,
    p0: uint16x4_t,
    q0: uint16x4_t,
    q1: uint16x4_t,
    outer_thresh: u16,
) -> uint16x4_t {
    let abd_p0q0: uint16x4_t = vabd_u16(p0, q0);
    let abd_p1q1: uint16x4_t = vabd_u16(p1, q1);
    let p0q0_double: uint16x4_t = vshl_n_u16::<1>(abd_p0q0);
    let p1q1_half: uint16x4_t = vshr_n_u16::<1>(abd_p1q1);
    let sum: uint16x4_t = vadd_u16(p0q0_double, p1q1_half);
    vcle_u16(sum, vdup_n_u16(outer_thresh))
}

// abs(p1 - p0) <= inner_thresh && abs(q1 - q0) <= inner_thresh &&
//   outer_threshold()
#[inline]
#[target_feature(enable = "neon")]
fn needs_filter4(
    abd_p0p1_q0q1: uint16x8_t,
    inner_thresh: u16,
    outer_mask: uint16x4_t,
) -> uint16x4_t {
    let a: uint16x8_t = vcleq_u16(abd_p0p1_q0q1, vdupq_n_u16(inner_thresh));
    let inner_mask: uint16x4_t = vand_u16(vget_low_u16(a), vget_high_u16(a));
    vand_u16(inner_mask, outer_mask)
}

// abs(p2 - p1) <= inner_thresh && abs(p1 - p0) <= inner_thresh &&
//   abs(q1 - q0) <= inner_thresh && abs(q2 - q1) <= inner_thresh &&
//   outer_threshold()
#[inline]
#[target_feature(enable = "neon")]
fn needs_filter6(
    abd_p0p1_q0q1: uint16x8_t,
    abd_p1p2_q1q2: uint16x8_t,
    inner_thresh: u16,
    outer_mask: uint16x4_t,
) -> uint16x4_t {
    let a: uint16x8_t = vmaxq_u16(abd_p0p1_q0q1, abd_p1p2_q1q2);
    let b: uint16x8_t = vcleq_u16(a, vdupq_n_u16(inner_thresh));
    let inner_mask: uint16x4_t = vand_u16(vget_low_u16(b), vget_high_u16(b));
    vand_u16(inner_mask, outer_mask)
}

// abs(p3 - p2) <= inner_thresh && abs(p2 - p1) <= inner_thresh &&
//   abs(p1 - p0) <= inner_thresh && abs(q1 - q0) <= inner_thresh &&
//   abs(q2 - q1) <= inner_thresh && abs(q3 - q2) <= inner_thresh
//   outer_threshold()
#[inline]
#[target_feature(enable = "neon")]
fn needs_filter8(
    abd_p0p1_q0q1: uint16x8_t,
    abd_p1p2_q1q2: uint16x8_t,
    abd_p2p3_q2q3: uint16x8_t,
    inner_thresh: u16,
    outer_mask: uint16x4_t,
) -> uint16x4_t {
    let a: uint16x8_t = vmaxq_u16(abd_p0p1_q0q1, abd_p1p2_q1q2);
    let b: uint16x8_t = vmaxq_u16(a, abd_p2p3_q2q3);
    let c: uint16x8_t = vcleq_u16(b, vdupq_n_u16(inner_thresh));
    let inner_mask: uint16x4_t = vand_u16(vget_low_u16(c), vget_high_u16(c));
    vand_u16(inner_mask, outer_mask)
}

// -----------------------------------------------------------------------------
// filterN_masks functions.

#[inline]
#[target_feature(enable = "neon")]
fn filter4_masks(
    p0q0: uint16x8_t,
    p1q1: uint16x8_t,
    hev_thresh: u16,
    outer_mask: uint16x4_t,
    inner_thresh: u16,
) -> (uint16x4_t, uint16x4_t) {
    let p0p1_q0q1: uint16x8_t = vabdq_u16(p0q0, p1q1);
    let hev_tmp_mask: uint16x4_t = hev(p0p1_q0q1, hev_thresh);
    let needs_filter4_mask = needs_filter4(p0p1_q0q1, inner_thresh, outer_mask);
    // filter2() will only be applied if both needs_filter4() and hev() are true.
    let hev_mask = vand_u16(hev_tmp_mask, needs_filter4_mask);
    (hev_mask, needs_filter4_mask)
}

// abs(p1 - p0) <= flat_thresh && abs(q1 - q0) <= flat_thresh &&
//   abs(p2 - p0) <= flat_thresh && abs(q2 - q0) <= flat_thresh
// |flat_thresh| == 4 for 10 bit decode.
#[inline]
#[target_feature(enable = "neon")]
fn is_flat3(abd_p0p1_q0q1: uint16x8_t, abd_p0p2_q0q2: uint16x8_t, bitdepth: i32) -> uint16x4_t {
    let flat_thresh: i32 = 1 << (bitdepth - 8);
    let a: uint16x8_t = vmaxq_u16(abd_p0p1_q0q1, abd_p0p2_q0q2);
    let b: uint16x8_t = vcleq_u16(a, vdupq_n_u16(flat_thresh as u16));
    vand_u16(vget_low_u16(b), vget_high_u16(b))
}

#[inline]
#[target_feature(enable = "neon")]
fn filter6_masks(
    p2q2: uint16x8_t,
    p1q1: uint16x8_t,
    p0q0: uint16x8_t,
    hev_thresh: u16,
    outer_mask: uint16x4_t,
    inner_thresh: u16,
    bitdepth: i32,
) -> (uint16x4_t, uint16x4_t, uint16x4_t) {
    let abd_p0p1_q0q1: uint16x8_t = vabdq_u16(p0q0, p1q1);
    let hev_mask = hev(abd_p0p1_q0q1, hev_thresh);
    let is_flat3_mask = is_flat3(abd_p0p1_q0q1, vabdq_u16(p0q0, p2q2), bitdepth);
    let needs_filter6_mask =
        needs_filter6(abd_p0p1_q0q1, vabdq_u16(p1q1, p2q2), inner_thresh, outer_mask);
    (needs_filter6_mask, is_flat3_mask, hev_mask)
}

// is_flat4 uses N=1, IsFlatOuter4 uses N=4.
#[inline]
#[target_feature(enable = "neon")]
fn is_flat4(
    abd_pnp0_qnq0: uint16x8_t,
    abd_pn1p0_qn1q0: uint16x8_t,
    abd_pn2p0_qn2q0: uint16x8_t,
    bitdepth: i32,
) -> uint16x4_t {
    let flat_thresh: i32 = 1 << (bitdepth - 8);
    let a: uint16x8_t = vmaxq_u16(abd_pnp0_qnq0, abd_pn1p0_qn1q0);
    let b: uint16x8_t = vmaxq_u16(a, abd_pn2p0_qn2q0);
    let c: uint16x8_t = vcleq_u16(b, vdupq_n_u16(flat_thresh as u16));
    vand_u16(vget_low_u16(c), vget_high_u16(c))
}

#[inline]
#[target_feature(enable = "neon")]
fn filter8_masks(
    p3q3: uint16x8_t,
    p2q2: uint16x8_t,
    p1q1: uint16x8_t,
    p0q0: uint16x8_t,
    hev_thresh: u16,
    outer_mask: uint16x4_t,
    inner_thresh: u16,
    bitdepth: i32,
) -> (uint16x4_t, uint16x4_t, uint16x4_t) {
    let abd_p0p1_q0q1: uint16x8_t = vabdq_u16(p0q0, p1q1);
    let hev_mask = hev(abd_p0p1_q0q1, hev_thresh);
    let v_is_flat4: uint16x4_t = is_flat4(
        abd_p0p1_q0q1,
        vabdq_u16(p0q0, p2q2),
        vabdq_u16(p0q0, p3q3),
        bitdepth,
    );
    let needs_filter8_mask = needs_filter8(
        abd_p0p1_q0q1,
        vabdq_u16(p1q1, p2q2),
        vabdq_u16(p2q2, p3q3),
        inner_thresh,
        outer_mask,
    );
    let is_flat4_mask = vand_u16(v_is_flat4, needs_filter8_mask);
    (needs_filter8_mask, is_flat4_mask, hev_mask)
}

// -----------------------------------------------------------------------------
// filterN functions.

// Calculate filter4() or filter2() based on |hev_mask|.
#[inline]
#[target_feature(enable = "neon")]
fn filter4(
    p0q0: uint16x8_t,
    p0q1: uint16x8_t,
    p1q1: uint16x8_t,
    hev_mask: uint16x4_t,
    bitdepth: i32,
) -> (uint16x8_t, uint16x8_t) {
    let q0p1: uint16x8_t = vextq_u16::<4>(p0q0, p1q1);
    // a = 3 * (q0 - p0) + Clip3(p1 - q1, min_signed_val, max_signed_val);
    let q0mp0_p1mq1: int16x8_t = vreinterpretq_s16_u16(vsubq_u16(q0p1, p0q1));
    let q0mp0_3: int16x4_t = vmul_n_s16(vget_low_s16(q0mp0_p1mq1), 3);

    let min_signed_pixel: int16x4_t = vdup_n_s16((-(1 << (bitdepth - 1))) as i16);
    let max_signed_pixel: int16x4_t = vdup_n_s16(((1 << (bitdepth - 1)) - 1) as i16);
    let p1mq1: int16x4_t = vget_high_s16(q0mp0_p1mq1);
    let p1mq1_saturated: int16x4_t = clip3_s16(p1mq1, min_signed_pixel, max_signed_pixel);
    let hev_option: int16x4_t = vand_s16(vreinterpret_s16_u16(hev_mask), p1mq1_saturated);

    let a: int16x4_t = vadd_s16(q0mp0_3, hev_option);

    let plus_four: int16x4_t =
        clip3_s16(vadd_s16(a, vdup_n_s16(4)), min_signed_pixel, max_signed_pixel);
    let plus_three: int16x4_t =
        clip3_s16(vadd_s16(a, vdup_n_s16(3)), min_signed_pixel, max_signed_pixel);
    let a1: int16x4_t = vshr_n_s16::<3>(plus_four);
    let a2: int16x4_t = vshr_n_s16::<3>(plus_three);

    // a3 = (a1 + 1) >> 1;
    let a3: int16x4_t = vrshr_n_s16::<1>(a1);

    let a3_ma3: int16x8_t = vcombine_s16(a3, vneg_s16(a3));
    let p1q1_a3: int16x8_t = vaddq_s16(vreinterpretq_s16_u16(p1q1), a3_ma3);

    let a2_ma1: int16x8_t = vcombine_s16(a2, vneg_s16(a1));
    let p0q0_a: int16x8_t = vaddq_s16(vreinterpretq_s16_u16(p0q0), a2_ma1);
    (
        convert_to_unsigned_pixel_u16(p1q1_a3, bitdepth),
        convert_to_unsigned_pixel_u16(p0q0_a, bitdepth),
    )
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_lpf_4_core(
    src: [uint16x4_t; 4],
    blimit: u8,
    limit: u8,
    thresh: u8,
    bd: i32,
) -> Option<[uint16x4_t; 4]> {
    let outer_thresh: i32 = (blimit as i32) << (bd - 8);
    let inner_thresh: i32 = (limit as i32) << (bd - 8);
    let hev_thresh: i32 = (thresh as i32) << (bd - 8);
    let outer_mask: uint16x4_t =
        outer_threshold(src[0], src[1], src[2], src[3], outer_thresh as u16);
    let p0q0: uint16x8_t = vcombine_u16(src[1], src[2]);
    let p1q1: uint16x8_t = vcombine_u16(src[0], src[3]);
    let (hev_mask, needs_filter4_mask) = filter4_masks(
        p0q0,
        p1q1,
        hev_thresh as u16,
        outer_mask,
        inner_thresh as u16,
    );

    if vget_lane_u64::<0>(vreinterpret_u64_u16(needs_filter4_mask)) == 0 {
        return None;
    }

    let hev_mask_8: uint16x8_t = vcombine_u16(hev_mask, hev_mask);
    let needs_filter4_mask_8: uint16x8_t = vcombine_u16(needs_filter4_mask, needs_filter4_mask);

    let p0q1: uint16x8_t = vcombine_u16(src[1], src[3]);
    let (f_p1q1, f_p0q0) = filter4(p0q0, p0q1, p1q1, hev_mask, bd);

    let p0q0_output: uint16x8_t = vbslq_u16(needs_filter4_mask_8, f_p0q0, p0q0);
    let p1q1_mask: uint16x8_t = veorq_u16(hev_mask_8, needs_filter4_mask_8);
    let p1q1_output: uint16x8_t = vbslq_u16(p1q1_mask, f_p1q1, p1q1);

    Some([
        vget_low_u16(p1q1_output),
        vget_low_u16(p0q0_output),
        vget_high_u16(p0q0_output),
        vget_high_u16(p1q1_output),
    ])
}

// SAFETY: caller guarantees `s` allows reading and writing 4 `u16` elements at
// rows `[-2, +2)` separated by `pitch`, and `blimit`, `limit`, and `thresh`
// each point to 1 readable `u8`.
pub unsafe extern "C-unwind" fn aom_highbd_lpf_horizontal_4_neon(
    s: *mut u16,
    pitch: i32,
    blimit: *const u8,
    limit: *const u8,
    thresh: *const u8,
    bd: i32,
) {
    let pitch = pitch as isize;
    let mut src: [uint16x4_t; 4] = [vdup_n_u16(0); 4];
    {
        let [s0, s1, s2, s3] = &mut src;
        load_u16_4x4(s.offset(-2 * pitch), pitch, s0, s1, s2, s3);
    }
    if let Some(out) = highbd_lpf_4_core(src, *blimit, *limit, *thresh, bd) {
        store_u16_4x4(s.offset(-2 * pitch), pitch, out[0], out[1], out[2], out[3]);
    }
}

// SAFETY: caller guarantees `s` allows two adjacent 4-column horizontal-4
// filter spans at columns `0..4` and `4..8`, and each threshold pointer is
// readable.
pub unsafe extern "C-unwind" fn aom_highbd_lpf_horizontal_4_dual_neon(
    s: *mut u16,
    pitch: i32,
    blimit0: *const u8,
    limit0: *const u8,
    thresh0: *const u8,
    blimit1: *const u8,
    limit1: *const u8,
    thresh1: *const u8,
    bd: i32,
) {
    aom_highbd_lpf_horizontal_4_neon(s, pitch, blimit0, limit0, thresh0, bd);
    aom_highbd_lpf_horizontal_4_neon(s.offset(4), pitch, blimit1, limit1, thresh1, bd);
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_lpf_vertical_4_core(
    mut src: [uint16x4_t; 4],
    blimit: u8,
    limit: u8,
    thresh: u8,
    bd: i32,
) -> Option<[uint16x4_t; 4]> {
    transpose_u16_4x4(&mut src);
    let mut output = highbd_lpf_4_core(src, blimit, limit, thresh, bd)?;
    transpose_u16_4x4(&mut output);
    Some(output)
}

// SAFETY: caller guarantees `s` allows reading and writing 4 rows spanning
// `[-2, +2)` `u16` elements around each row origin separated by `pitch`, and
// `blimit`, `limit`, and `thresh` each point to 1 readable `u8`.
pub unsafe extern "C-unwind" fn aom_highbd_lpf_vertical_4_neon(
    s: *mut u16,
    pitch: i32,
    blimit: *const u8,
    limit: *const u8,
    thresh: *const u8,
    bd: i32,
) {
    let pitch = pitch as isize;
    let mut src: [uint16x4_t; 4] = [vdup_n_u16(0); 4];
    {
        let [s0, s1, s2, s3] = &mut src;
        load_u16_4x4(s.offset(-2), pitch, s0, s1, s2, s3);
    }
    if let Some(out) = highbd_lpf_vertical_4_core(src, *blimit, *limit, *thresh, bd) {
        store_u16_4x4(s.offset(-2), pitch, out[0], out[1], out[2], out[3]);
    }
}

// SAFETY: caller guarantees `s` allows two consecutive vertical-4 filter spans
// at `0` and `4 * pitch` rows, and each threshold pointer is readable.
pub unsafe extern "C-unwind" fn aom_highbd_lpf_vertical_4_dual_neon(
    s: *mut u16,
    pitch: i32,
    blimit0: *const u8,
    limit0: *const u8,
    thresh0: *const u8,
    blimit1: *const u8,
    limit1: *const u8,
    thresh1: *const u8,
    bd: i32,
) {
    aom_highbd_lpf_vertical_4_neon(s, pitch, blimit0, limit0, thresh0, bd);
    aom_highbd_lpf_vertical_4_neon(
        s.offset(4 * pitch as isize),
        pitch,
        blimit1,
        limit1,
        thresh1,
        bd,
    );
}

#[inline]
#[target_feature(enable = "neon")]
fn filter6(p2q2: uint16x8_t, p1q1: uint16x8_t, p0q0: uint16x8_t) -> (uint16x8_t, uint16x8_t) {
    let mut sum: uint16x8_t = vaddq_u16(p2q2, p1q1);
    sum = vaddq_u16(sum, p0q0);

    let q0p0: uint16x8_t = vextq_u16::<4>(p0q0, p0q0);
    let outer_sum: uint16x8_t = vaddq_u16(p2q2, q0p0);
    sum = vmlaq_n_u16(outer_sum, sum, 2);

    let p1q1_output = vrshrq_n_u16::<3>(sum);

    sum = vmlsq_n_u16(sum, p2q2, 2);
    let q1p1: uint16x8_t = vextq_u16::<4>(p1q1, p1q1);
    sum = vaddq_u16(sum, vaddq_u16(q0p0, q1p1));

    (p1q1_output, vrshrq_n_u16::<3>(sum))
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_lpf_6_core(
    src: [uint16x4_t; 6],
    blimit: u8,
    limit: u8,
    thresh: u8,
    bd: i32,
) -> Option<[uint16x4_t; 4]> {
    let outer_thresh: i32 = (blimit as i32) << (bd - 8);
    let inner_thresh: i32 = (limit as i32) << (bd - 8);
    let hev_thresh: i32 = (thresh as i32) << (bd - 8);
    let outer_mask: uint16x4_t =
        outer_threshold(src[1], src[2], src[3], src[4], outer_thresh as u16);
    let p0q0: uint16x8_t = vcombine_u16(src[2], src[3]);
    let p1q1: uint16x8_t = vcombine_u16(src[1], src[4]);
    let p2q2: uint16x8_t = vcombine_u16(src[0], src[5]);
    let (needs_filter_mask, is_flat3_mask, hev_mask) = filter6_masks(
        p2q2,
        p1q1,
        p0q0,
        hev_thresh as u16,
        outer_mask,
        inner_thresh as u16,
        bd,
    );

    if vget_lane_u64::<0>(vreinterpret_u64_u16(needs_filter_mask)) == 0 {
        return None;
    }

    let (p1q1_output, p0q0_output) =
        if vget_lane_s64::<0>(vreinterpret_s64_u16(is_flat3_mask)) == -1
            && vget_lane_s64::<0>(vreinterpret_s64_u16(needs_filter_mask)) == -1
        {
            filter6(p2q2, p1q1, p0q0)
        } else {
            let hev_mask_8: uint16x8_t = vcombine_u16(hev_mask, hev_mask);
            let is_flat3_mask_8: uint16x8_t = vcombine_u16(is_flat3_mask, is_flat3_mask);
            let needs_filter_mask_8: uint16x8_t =
                vcombine_u16(needs_filter_mask, needs_filter_mask);

            let p0q1: uint16x8_t = vcombine_u16(src[2], src[4]);
            let (mut f4_p1q1, f4_p0q0) = filter4(p0q0, p0q1, p1q1, hev_mask, bd);
            f4_p1q1 = vbslq_u16(hev_mask_8, p1q1, f4_p1q1);

            if vget_lane_u64::<0>(vreinterpret_u64_u16(is_flat3_mask)) == 0 {
                (
                    vbslq_u16(needs_filter_mask_8, f4_p1q1, p1q1),
                    vbslq_u16(needs_filter_mask_8, f4_p0q0, p0q0),
                )
            } else {
                let (f6_p1q1, f6_p0q0) = filter6(p2q2, p1q1, p0q0);
                let p1q1_out = vbslq_u16(
                    needs_filter_mask_8,
                    vbslq_u16(is_flat3_mask_8, f6_p1q1, f4_p1q1),
                    p1q1,
                );
                let p0q0_out = vbslq_u16(
                    needs_filter_mask_8,
                    vbslq_u16(is_flat3_mask_8, f6_p0q0, f4_p0q0),
                    p0q0,
                );
                (p1q1_out, p0q0_out)
            }
        };

    Some([
        vget_low_u16(p1q1_output),
        vget_low_u16(p0q0_output),
        vget_high_u16(p0q0_output),
        vget_high_u16(p1q1_output),
    ])
}

// SAFETY: caller guarantees `s` allows reading 4 `u16` elements at rows
// `[-3, +3)` and writing at rows `[-2, +2)` separated by `pitch`, and `blimit`,
// `limit`, and `thresh` each point to 1 readable `u8`.
pub unsafe extern "C-unwind" fn aom_highbd_lpf_horizontal_6_neon(
    s: *mut u16,
    pitch: i32,
    blimit: *const u8,
    limit: *const u8,
    thresh: *const u8,
    bd: i32,
) {
    let pitch = pitch as isize;
    let mut src: [uint16x4_t; 6] = [vdup_n_u16(0); 6];
    {
        let [s0, s1, s2, s3, s4, s5] = &mut src;
        load_u16_4x6(s.offset(-3 * pitch), pitch, s0, s1, s2, s3, s4, s5);
    }
    if let Some(out) = highbd_lpf_6_core(src, *blimit, *limit, *thresh, bd) {
        store_u16_4x4(s.offset(-2 * pitch), pitch, out[0], out[1], out[2], out[3]);
    }
}

// SAFETY: caller guarantees `s` allows two adjacent 4-column horizontal-6
// filter spans at columns `0..4` and `4..8`, and each threshold pointer is
// readable.
pub unsafe extern "C-unwind" fn aom_highbd_lpf_horizontal_6_dual_neon(
    s: *mut u16,
    pitch: i32,
    blimit0: *const u8,
    limit0: *const u8,
    thresh0: *const u8,
    blimit1: *const u8,
    limit1: *const u8,
    thresh1: *const u8,
    bd: i32,
) {
    aom_highbd_lpf_horizontal_6_neon(s, pitch, blimit0, limit0, thresh0, bd);
    aom_highbd_lpf_horizontal_6_neon(s.offset(4), pitch, blimit1, limit1, thresh1, bd);
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_lpf_vertical_6_core(
    mut src_raw: [uint16x8_t; 4],
    blimit: u8,
    limit: u8,
    thresh: u8,
    bd: i32,
) -> Option<[uint16x4_t; 4]> {
    transpose_u16_4x8(&mut src_raw);
    let src: [uint16x4_t; 6] = [
        vget_low_u16(src_raw[0]),
        vget_low_u16(src_raw[1]),
        vget_low_u16(src_raw[2]),
        vget_low_u16(src_raw[3]),
        vget_high_u16(src_raw[0]),
        vget_high_u16(src_raw[1]),
    ];
    let mut output = highbd_lpf_6_core(src, blimit, limit, thresh, bd)?;
    transpose_u16_4x4(&mut output);
    Some(output)
}

// SAFETY: caller guarantees `s` allows reading 8 `u16` elements from `s - 3`
// (2-element overread) and writing 4 `u16` elements at `[-2, +2)` across 4 rows
// separated by `pitch`, and `blimit`, `limit`, and `thresh` are readable.
pub unsafe extern "C-unwind" fn aom_highbd_lpf_vertical_6_neon(
    s: *mut u16,
    pitch: i32,
    blimit: *const u8,
    limit: *const u8,
    thresh: *const u8,
    bd: i32,
) {
    let pitch = pitch as isize;
    let mut src_raw: [uint16x8_t; 4] = [vdupq_n_u16(0); 4];
    {
        let [r0, r1, r2, r3] = &mut src_raw;
        load_u16_8x4(s.offset(-3), pitch, r0, r1, r2, r3);
    }
    if let Some(out) = highbd_lpf_vertical_6_core(src_raw, *blimit, *limit, *thresh, bd) {
        store_u16_4x4(s.offset(-2), pitch, out[0], out[1], out[2], out[3]);
    }
}

// SAFETY: caller guarantees `s` allows two consecutive vertical-6 filter spans
// at `0` and `4 * pitch` rows, and each threshold pointer is readable.
pub unsafe extern "C-unwind" fn aom_highbd_lpf_vertical_6_dual_neon(
    s: *mut u16,
    pitch: i32,
    blimit0: *const u8,
    limit0: *const u8,
    thresh0: *const u8,
    blimit1: *const u8,
    limit1: *const u8,
    thresh1: *const u8,
    bd: i32,
) {
    aom_highbd_lpf_vertical_6_neon(s, pitch, blimit0, limit0, thresh0, bd);
    aom_highbd_lpf_vertical_6_neon(
        s.offset(4 * pitch as isize),
        pitch,
        blimit1,
        limit1,
        thresh1,
        bd,
    );
}

#[inline]
#[target_feature(enable = "neon")]
fn filter8(
    p3q3: uint16x8_t,
    p2q2: uint16x8_t,
    p1q1: uint16x8_t,
    p0q0: uint16x8_t,
) -> (uint16x8_t, uint16x8_t, uint16x8_t) {
    let p23q23: uint16x8_t = vaddq_u16(p3q3, p2q2);
    let p01q01: uint16x8_t = vaddq_u16(p0q0, p1q1);
    let mut sum: uint16x8_t = vmlaq_n_u16(p01q01, p23q23, 2);
    sum = vaddq_u16(sum, p3q3);

    let q0p0: uint16x8_t = vextq_u16::<4>(p0q0, p0q0);
    sum = vaddq_u16(sum, q0p0);
    let p2q2_output = vrshrq_n_u16::<3>(sum);

    sum = vsubq_u16(sum, p23q23);
    let q1p1: uint16x8_t = vextq_u16::<4>(p1q1, p1q1);
    sum = vaddq_u16(sum, vaddq_u16(p1q1, q1p1));
    let p1q1_output = vrshrq_n_u16::<3>(sum);

    sum = vsubq_u16(sum, vaddq_u16(p3q3, p1q1));
    let q2p2: uint16x8_t = vextq_u16::<4>(p2q2, p2q2);
    sum = vaddq_u16(sum, vaddq_u16(p0q0, q2p2));
    let p0q0_output = vrshrq_n_u16::<3>(sum);

    (p2q2_output, p1q1_output, p0q0_output)
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_lpf_8_vectors(
    p0q0: uint16x8_t,
    p1q1: uint16x8_t,
    p2q2: uint16x8_t,
    p3q3: uint16x8_t,
    blimit: u8,
    limit: u8,
    thresh: u8,
    bd: i32,
) -> Option<(uint16x8_t, uint16x8_t, uint16x8_t)> {
    let outer_thresh: i32 = (blimit as i32) << (bd - 8);
    let inner_thresh: i32 = (limit as i32) << (bd - 8);
    let hev_thresh: i32 = (thresh as i32) << (bd - 8);
    let outer_mask: uint16x4_t = outer_threshold(
        vget_low_u16(p1q1),
        vget_low_u16(p0q0),
        vget_high_u16(p0q0),
        vget_high_u16(p1q1),
        outer_thresh as u16,
    );
    let (needs_filter_mask, is_flat4_mask, hev_mask) = filter8_masks(
        p3q3,
        p2q2,
        p1q1,
        p0q0,
        hev_thresh as u16,
        outer_mask,
        inner_thresh as u16,
        bd,
    );

    if vget_lane_u64::<0>(vreinterpret_u64_u16(needs_filter_mask)) == 0 {
        return None;
    }

    let (p2q2_output, p1q1_output, p0q0_output) =
        if vget_lane_s64::<0>(vreinterpret_s64_u16(is_flat4_mask)) == -1
            && vget_lane_s64::<0>(vreinterpret_s64_u16(needs_filter_mask)) == -1
        {
            filter8(p3q3, p2q2, p1q1, p0q0)
        } else {
            let hev_mask_8: uint16x8_t = vcombine_u16(hev_mask, hev_mask);
            let needs_filter_mask_8: uint16x8_t =
                vcombine_u16(needs_filter_mask, needs_filter_mask);

            let p0q1: uint16x8_t = vcombine_u16(vget_low_u16(p0q0), vget_high_u16(p1q1));
            let (mut f4_p1q1, f4_p0q0) = filter4(p0q0, p0q1, p1q1, hev_mask, bd);
            f4_p1q1 = vbslq_u16(hev_mask_8, p1q1, f4_p1q1);

            if vget_lane_u64::<0>(vreinterpret_u64_u16(is_flat4_mask)) == 0 {
                (
                    p2q2,
                    vbslq_u16(needs_filter_mask_8, f4_p1q1, p1q1),
                    vbslq_u16(needs_filter_mask_8, f4_p0q0, p0q0),
                )
            } else {
                let is_flat4_mask_8: uint16x8_t = vcombine_u16(is_flat4_mask, is_flat4_mask);
                let (f8_p2q2, f8_p1q1, f8_p0q0) = filter8(p3q3, p2q2, p1q1, p0q0);
                let p2_out = vbslq_u16(is_flat4_mask_8, f8_p2q2, p2q2);
                let p1_out = vbslq_u16(
                    needs_filter_mask_8,
                    vbslq_u16(is_flat4_mask_8, f8_p1q1, f4_p1q1),
                    p1q1,
                );
                let p0_out = vbslq_u16(
                    needs_filter_mask_8,
                    vbslq_u16(is_flat4_mask_8, f8_p0q0, f4_p0q0),
                    p0q0,
                );
                (p2_out, p1_out, p0_out)
            }
        };

    Some((p0q0_output, p1q1_output, p2q2_output))
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_lpf_horizontal_8_core(
    src: [uint16x4_t; 8],
    blimit: u8,
    limit: u8,
    thresh: u8,
    bd: i32,
) -> Option<[uint16x4_t; 6]> {
    let p0q0 = vcombine_u16(src[3], src[4]);
    let p1q1 = vcombine_u16(src[2], src[5]);
    let p2q2 = vcombine_u16(src[1], src[6]);
    let p3q3 = vcombine_u16(src[0], src[7]);
    let (p0_out, p1_out, p2_out) =
        highbd_lpf_8_vectors(p0q0, p1q1, p2q2, p3q3, blimit, limit, thresh, bd)?;
    Some([
        vget_low_u16(p2_out),
        vget_low_u16(p1_out),
        vget_low_u16(p0_out),
        vget_high_u16(p0_out),
        vget_high_u16(p1_out),
        vget_high_u16(p2_out),
    ])
}

// SAFETY: caller guarantees `s` allows reading 4 `u16` elements at rows
// `[-4, +4)` and writing at rows `[-3, +3)` separated by `pitch`, and `blimit`,
// `limit`, and `thresh` each point to 1 readable `u8`.
pub unsafe extern "C-unwind" fn aom_highbd_lpf_horizontal_8_neon(
    s: *mut u16,
    pitch: i32,
    blimit: *const u8,
    limit: *const u8,
    thresh: *const u8,
    bd: i32,
) {
    let pitch = pitch as isize;
    let mut src: [uint16x4_t; 8] = [vdup_n_u16(0); 8];
    {
        let [s0, s1, s2, s3, s4, s5, s6, s7] = &mut src;
        load_u16_4x8(s.offset(-4 * pitch), pitch, s0, s1, s2, s3, s4, s5, s6, s7);
    }
    if let Some(out) = highbd_lpf_horizontal_8_core(src, *blimit, *limit, *thresh, bd) {
        store_u16_4x6(
            s.offset(-3 * pitch),
            pitch,
            out[0],
            out[1],
            out[2],
            out[3],
            out[4],
            out[5],
        );
    }
}

// SAFETY: caller guarantees `s` allows two adjacent 4-column horizontal-8
// filter spans at columns `0..4` and `4..8`, and each threshold pointer is
// readable.
pub unsafe extern "C-unwind" fn aom_highbd_lpf_horizontal_8_dual_neon(
    s: *mut u16,
    pitch: i32,
    blimit0: *const u8,
    limit0: *const u8,
    thresh0: *const u8,
    blimit1: *const u8,
    limit1: *const u8,
    thresh1: *const u8,
    bd: i32,
) {
    aom_highbd_lpf_horizontal_8_neon(s, pitch, blimit0, limit0, thresh0, bd);
    aom_highbd_lpf_horizontal_8_neon(s.offset(4), pitch, blimit1, limit1, thresh1, bd);
}

#[inline]
#[target_feature(enable = "neon")]
fn reverse_low_half(a: uint16x8_t) -> uint16x8_t {
    vcombine_u16(vrev64_u16(vget_low_u16(a)), vget_high_u16(a))
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_lpf_vertical_8_core(
    mut src: [uint16x8_t; 4],
    blimit: u8,
    limit: u8,
    thresh: u8,
    bd: i32,
) -> Option<[uint16x8_t; 4]> {
    loop_filter_transpose_u16_4x8(&mut src);
    let (p0_out, p1_out, p2_out) =
        highbd_lpf_8_vectors(src[0], src[1], src[2], src[3], blimit, limit, thresh, bd)?;
    let mut output: [uint16x8_t; 4] = [p0_out, p1_out, p2_out, src[3]];
    transpose_u16_4x8(&mut output);
    Some([
        reverse_low_half(output[0]),
        reverse_low_half(output[1]),
        reverse_low_half(output[2]),
        reverse_low_half(output[3]),
    ])
}

// SAFETY: caller guarantees `s` allows reading and writing 4 rows spanning
// `[-4, +4)` `u16` elements around each row origin separated by `pitch`, and
// `blimit`, `limit`, and `thresh` each point to 1 readable `u8`.
pub unsafe extern "C-unwind" fn aom_highbd_lpf_vertical_8_neon(
    s: *mut u16,
    pitch: i32,
    blimit: *const u8,
    limit: *const u8,
    thresh: *const u8,
    bd: i32,
) {
    let pitch = pitch as isize;
    let mut src: [uint16x8_t; 4] = [vdupq_n_u16(0); 4];
    {
        let [s0, s1, s2, s3] = &mut src;
        load_u16_8x4(s.offset(-4), pitch, s0, s1, s2, s3);
    }
    if let Some(out) = highbd_lpf_vertical_8_core(src, *blimit, *limit, *thresh, bd) {
        store_u16_8x4(s.offset(-4), pitch, out[0], out[1], out[2], out[3]);
    }
}

// SAFETY: caller guarantees `s` allows two consecutive vertical-8 filter spans
// at `0` and `4 * pitch` rows, and each threshold pointer is readable.
pub unsafe extern "C-unwind" fn aom_highbd_lpf_vertical_8_dual_neon(
    s: *mut u16,
    pitch: i32,
    blimit0: *const u8,
    limit0: *const u8,
    thresh0: *const u8,
    blimit1: *const u8,
    limit1: *const u8,
    thresh1: *const u8,
    bd: i32,
) {
    aom_highbd_lpf_vertical_8_neon(s, pitch, blimit0, limit0, thresh0, bd);
    aom_highbd_lpf_vertical_8_neon(
        s.offset(4 * pitch as isize),
        pitch,
        blimit1,
        limit1,
        thresh1,
        bd,
    );
}

#[inline]
#[target_feature(enable = "neon")]
fn filter14(
    p6q6: uint16x8_t,
    p5q5: uint16x8_t,
    p4q4: uint16x8_t,
    p3q3: uint16x8_t,
    p2q2: uint16x8_t,
    p1q1: uint16x8_t,
    p0q0: uint16x8_t,
) -> [uint16x8_t; 6] {
    let p6q6_x7: uint16x8_t = vsubq_u16(vshlq_n_u16::<3>(p6q6), p6q6);
    let p45q45: uint16x8_t = vaddq_u16(p5q5, p4q4);
    let mut sum: uint16x8_t = vmlaq_n_u16(p6q6_x7, p45q45, 2);
    sum = vaddq_u16(vaddq_u16(p3q3, p2q2), sum);
    sum = vaddq_u16(vaddq_u16(p1q1, p0q0), sum);
    let q0p0: uint16x8_t = vextq_u16::<4>(p0q0, p0q0);
    sum = vaddq_u16(sum, q0p0);
    let p5q5_output = vrshrq_n_u16::<4>(sum);

    sum = vsubq_u16(sum, vshlq_n_u16::<1>(p6q6));
    let q1p1: uint16x8_t = vextq_u16::<4>(p1q1, p1q1);
    sum = vaddq_u16(vaddq_u16(p3q3, q1p1), sum);
    let p4q4_output = vrshrq_n_u16::<4>(sum);

    sum = vsubq_u16(sum, vaddq_u16(p6q6, p5q5));
    let q2p2: uint16x8_t = vextq_u16::<4>(p2q2, p2q2);
    sum = vaddq_u16(vaddq_u16(p2q2, q2p2), sum);
    let p3q3_output = vrshrq_n_u16::<4>(sum);

    sum = vsubq_u16(sum, vaddq_u16(p6q6, p4q4));
    let q3p3: uint16x8_t = vextq_u16::<4>(p3q3, p3q3);
    sum = vaddq_u16(vaddq_u16(p1q1, q3p3), sum);
    let p2q2_output = vrshrq_n_u16::<4>(sum);

    sum = vsubq_u16(sum, vaddq_u16(p6q6, p3q3));
    let q4p4: uint16x8_t = vextq_u16::<4>(p4q4, p4q4);
    sum = vaddq_u16(vaddq_u16(p0q0, q4p4), sum);
    let p1q1_output = vrshrq_n_u16::<4>(sum);

    sum = vsubq_u16(sum, vaddq_u16(p6q6, p2q2));
    let q5p5: uint16x8_t = vextq_u16::<4>(p5q5, p5q5);
    sum = vaddq_u16(vaddq_u16(q0p0, q5p5), sum);
    let p0q0_output = vrshrq_n_u16::<4>(sum);

    [
        p0q0_output,
        p1q1_output,
        p2q2_output,
        p3q3_output,
        p4q4_output,
        p5q5_output,
    ]
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_lpf_14_vectors<const CALLSITE: u8>(
    p: [uint16x8_t; 7],
    blimit: u8,
    limit: u8,
    thresh: u8,
    bd: i32,
) -> Option<[uint16x8_t; 6]> {
    // p = [p0q0, p1q1, p2q2, p3q3, p4q4, p5q5, p6q6]
    let [p0q0, p1q1, p2q2, p3q3, p4q4, p5q5, p6q6] = p;
    let outer_thresh: i32 = (blimit as i32) << (bd - 8);
    let inner_thresh: i32 = (limit as i32) << (bd - 8);
    let hev_thresh: i32 = (thresh as i32) << (bd - 8);
    let outer_mask: uint16x4_t = outer_threshold(
        vget_low_u16(p1q1),
        vget_low_u16(p0q0),
        vget_high_u16(p0q0),
        vget_high_u16(p1q1),
        outer_thresh as u16,
    );
    let (needs_filter_mask, is_flat4_mask, hev_mask) = filter8_masks(
        p3q3,
        p2q2,
        p1q1,
        p0q0,
        hev_thresh as u16,
        outer_mask,
        inner_thresh as u16,
        bd,
    );

    if vget_lane_u64::<0>(vreinterpret_u64_u16(needs_filter_mask)) == 0 {
        return None;
    }

    let is_flat4_outer_mask: uint16x4_t = vand_u16(
        is_flat4_mask,
        is_flat4(
            vabdq_u16(p0q0, p4q4),
            vabdq_u16(p0q0, p5q5),
            vabdq_u16(p0q0, p6q6),
            bd,
        ),
    );

    let out = if vget_lane_s64::<0>(vreinterpret_s64_u16(is_flat4_outer_mask)) == -1 {
        filter14(p6q6, p5q5, p4q4, p3q3, p2q2, p1q1, p0q0)
    } else if vget_lane_s64::<0>(vreinterpret_s64_u16(is_flat4_mask)) == -1
        && vget_lane_u64::<0>(vreinterpret_u64_u16(is_flat4_outer_mask)) == 0
    {
        let (f8_p2q2, f8_p1q1, f8_p0q0) = filter8(p3q3, p2q2, p1q1, p0q0);
        [f8_p0q0, f8_p1q1, f8_p2q2, p3q3, p4q4, p5q5]
    } else {
        let hev_mask_8: uint16x8_t = vcombine_u16(hev_mask, hev_mask);
        let needs_filter_mask_8: uint16x8_t = vcombine_u16(needs_filter_mask, needs_filter_mask);

        let p0q1: uint16x8_t = vcombine_u16(vget_low_u16(p0q0), vget_high_u16(p1q1));
        let (mut f4_p1q1, f4_p0q0) = filter4(p0q0, p0q1, p1q1, hev_mask, bd);
        f4_p1q1 = vbslq_u16(hev_mask_8, p1q1, f4_p1q1);

        if vget_lane_u64::<0>(vreinterpret_u64_u16(is_flat4_mask)) == 0 {
            [
                vbslq_u16(needs_filter_mask_8, f4_p0q0, p0q0),
                vbslq_u16(needs_filter_mask_8, f4_p1q1, p1q1),
                p2q2,
                p3q3,
                p4q4,
                p5q5,
            ]
        } else {
            let use_filter8_mask: uint16x8_t = vcombine_u16(is_flat4_mask, is_flat4_mask);
            let (f8_p2q2, f8_p1q1, f8_p0q0) = filter8(p3q3, p2q2, p1q1, p0q0);
            if vget_lane_u64::<0>(vreinterpret_u64_u16(is_flat4_outer_mask)) == 0 {
                let p2_out = vbslq_u16(use_filter8_mask, f8_p2q2, p2q2);
                let p1_out = vbslq_u16(
                    needs_filter_mask_8,
                    vbslq_u16(use_filter8_mask, f8_p1q1, f4_p1q1),
                    p1q1,
                );
                let p0_out = vbslq_u16(
                    needs_filter_mask_8,
                    vbslq_u16(use_filter8_mask, f8_p0q0, f4_p0q0),
                    p0q0,
                );
                [p0_out, p1_out, p2_out, p3q3, p4q4, p5q5]
            } else {
                let use_filter14_mask: uint16x8_t =
                    vcombine_u16(is_flat4_outer_mask, is_flat4_outer_mask);
                let f14 = filter14(p6q6, p5q5, p4q4, p3q3, p2q2, p1q1, p0q0);
                let p5_out = vbslq_u16(use_filter14_mask, f14[5], p5q5);
                let p4_out = vbslq_u16(use_filter14_mask, f14[4], p4q4);
                let p3_out = vbslq_u16(use_filter14_mask, f14[3], p3q3);
                let mut p2_out = vbslq_u16(use_filter14_mask, f14[2], f8_p2q2);
                p2_out = vbslq_u16(use_filter8_mask, p2_out, p2q2);
                p2_out = vbslq_u16(needs_filter_mask_8, p2_out, p2q2);
                let mut p1_out = vbslq_u16(use_filter14_mask, f14[1], f8_p1q1);
                p1_out = vbslq_u16(use_filter8_mask, p1_out, f4_p1q1);
                p1_out = vbslq_u16(needs_filter_mask_8, p1_out, p1q1);
                let mut p0_out = vbslq_u16(use_filter14_mask, f14[0], f8_p0q0);
                p0_out = vbslq_u16(use_filter8_mask, p0_out, f4_p0q0);
                p0_out = vbslq_u16(needs_filter_mask_8, p0_out, p0q0);
                [p0_out, p1_out, p2_out, p3_out, p4_out, p5_out]
            }
        }
    };

    Some(out)
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_lpf_horizontal_14_core(
    src: [uint16x4_t; 14],
    blimit: u8,
    limit: u8,
    thresh: u8,
    bd: i32,
) -> Option<[uint16x4_t; 12]> {
    let p = [
        vcombine_u16(src[6], src[7]),
        vcombine_u16(src[5], src[8]),
        vcombine_u16(src[4], src[9]),
        vcombine_u16(src[3], src[10]),
        vcombine_u16(src[2], src[11]),
        vcombine_u16(src[1], src[12]),
        vcombine_u16(src[0], src[13]),
    ];
    let out = highbd_lpf_14_vectors::<0>(p, blimit, limit, thresh, bd)?;
    Some([
        vget_low_u16(out[5]),
        vget_low_u16(out[4]),
        vget_low_u16(out[3]),
        vget_low_u16(out[2]),
        vget_low_u16(out[1]),
        vget_low_u16(out[0]),
        vget_high_u16(out[0]),
        vget_high_u16(out[1]),
        vget_high_u16(out[2]),
        vget_high_u16(out[3]),
        vget_high_u16(out[4]),
        vget_high_u16(out[5]),
    ])
}

// SAFETY: caller guarantees `s` allows reading 4 `u16` elements at rows
// `[-7, +7)` and writing at rows `[-6, +6)` separated by `pitch`, and `blimit`,
// `limit`, and `thresh` each point to 1 readable `u8`.
pub unsafe extern "C-unwind" fn aom_highbd_lpf_horizontal_14_neon(
    s: *mut u16,
    pitch: i32,
    blimit: *const u8,
    limit: *const u8,
    thresh: *const u8,
    bd: i32,
) {
    let pitch = pitch as isize;
    let mut src: [uint16x4_t; 14] = [vdup_n_u16(0); 14];
    {
        let [s0, s1, s2, s3, s4, s5, s6, s7, s8, s9, s10, s11, s12, s13] = &mut src;
        load_u16_4x14(
            s.offset(-7 * pitch),
            pitch,
            s0,
            s1,
            s2,
            s3,
            s4,
            s5,
            s6,
            s7,
            s8,
            s9,
            s10,
            s11,
            s12,
            s13,
        );
    }
    if let Some(out) = highbd_lpf_horizontal_14_core(src, *blimit, *limit, *thresh, bd) {
        store_u16_4x12(
            s.offset(-6 * pitch),
            pitch,
            out[0],
            out[1],
            out[2],
            out[3],
            out[4],
            out[5],
            out[6],
            out[7],
            out[8],
            out[9],
            out[10],
            out[11],
        );
    }
}

// SAFETY: caller guarantees `s` allows two adjacent 4-column horizontal-14
// filter spans at columns `0..4` and `4..8`, and each threshold pointer is
// readable.
pub unsafe extern "C-unwind" fn aom_highbd_lpf_horizontal_14_dual_neon(
    s: *mut u16,
    pitch: i32,
    blimit0: *const u8,
    limit0: *const u8,
    thresh0: *const u8,
    blimit1: *const u8,
    limit1: *const u8,
    thresh1: *const u8,
    bd: i32,
) {
    aom_highbd_lpf_horizontal_14_neon(s, pitch, blimit0, limit0, thresh0, bd);
    aom_highbd_lpf_horizontal_14_neon(s.offset(4), pitch, blimit1, limit1, thresh1, bd);
}

#[inline]
#[target_feature(enable = "neon")]
fn permute_acdb64(ab: uint16x8_t, cd: uint16x8_t) -> uint16x8x2_t {
    uint16x8x2_t(
        vreinterpretq_u16_u64(vtrn1q_u64(
            vreinterpretq_u64_u16(ab),
            vreinterpretq_u64_u16(cd),
        )),
        vreinterpretq_u16_u64(vtrn2q_u64(
            vreinterpretq_u64_u16(cd),
            vreinterpretq_u64_u16(ab),
        )),
    )
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_lpf_vertical_14_core(
    mut src_p: [uint16x8_t; 4],
    mut src_q: [uint16x8_t; 4],
    blimit: u8,
    limit: u8,
    thresh: u8,
    bd: i32,
) -> Option<([uint16x8_t; 4], [uint16x8_t; 4])> {
    transpose_u16_4x8(&mut src_p);
    transpose_u16_4x8(&mut src_q);

    let p = [
        vextq_u16::<4>(src_p[3], src_q[0]),
        vextq_u16::<4>(src_p[2], src_q[1]),
        vextq_u16::<4>(src_p[1], src_q[2]),
        vextq_u16::<4>(src_p[0], src_q[3]),
        vcombine_u16(vget_low_u16(src_p[3]), vget_high_u16(src_q[0])),
        vcombine_u16(vget_low_u16(src_p[2]), vget_high_u16(src_q[1])),
        vcombine_u16(vget_low_u16(src_p[1]), vget_high_u16(src_q[2])),
    ];
    let p7q7 = vcombine_u16(vget_low_u16(src_p[0]), vget_high_u16(src_q[3]));

    let out = highbd_lpf_14_vectors::<1>(p, blimit, limit, thresh, bd)?;

    let p7p3_q3q7 = permute_acdb64(p7q7, out[3]);
    let p6p2_q2q6 = permute_acdb64(p[6], out[2]);
    let p5p1_q1q5 = permute_acdb64(out[5], out[1]);
    let p4p0_q0q4 = permute_acdb64(out[4], out[0]);

    let mut output_p = [p7p3_q3q7.0, p6p2_q2q6.0, p5p1_q1q5.0, p4p0_q0q4.0];
    let mut output_q = [p4p0_q0q4.1, p5p1_q1q5.1, p6p2_q2q6.1, p7p3_q3q7.1];

    transpose_u16_4x8(&mut output_p);
    transpose_u16_4x8(&mut output_q);
    Some((output_p, output_q))
}

// SAFETY: caller guarantees `s` allows reading and writing 4 rows spanning
// `[-8, +8)` `u16` elements around each row origin separated by `pitch`, and
// `blimit`, `limit`, and `thresh` each point to 1 readable `u8`.
pub unsafe extern "C-unwind" fn aom_highbd_lpf_vertical_14_neon(
    s: *mut u16,
    pitch: i32,
    blimit: *const u8,
    limit: *const u8,
    thresh: *const u8,
    bd: i32,
) {
    let pitch = pitch as isize;
    let mut src_p: [uint16x8_t; 4] = [vdupq_n_u16(0); 4];
    {
        let [s0, s1, s2, s3] = &mut src_p;
        load_u16_8x4(s.offset(-8), pitch, s0, s1, s2, s3);
    }
    let mut src_q: [uint16x8_t; 4] = [vdupq_n_u16(0); 4];
    {
        let [s0, s1, s2, s3] = &mut src_q;
        load_u16_8x4(s, pitch, s0, s1, s2, s3);
    }
    if let Some((out_p, out_q)) =
        highbd_lpf_vertical_14_core(src_p, src_q, *blimit, *limit, *thresh, bd)
    {
        store_u16_8x4(s.offset(-8), pitch, out_p[0], out_p[1], out_p[2], out_p[3]);
        store_u16_8x4(s, pitch, out_q[0], out_q[1], out_q[2], out_q[3]);
    }
}

// SAFETY: caller guarantees `s` allows two consecutive vertical-14 filter spans
// at `0` and `4 * pitch` rows, and each threshold pointer is readable.
pub unsafe extern "C-unwind" fn aom_highbd_lpf_vertical_14_dual_neon(
    s: *mut u16,
    pitch: i32,
    blimit0: *const u8,
    limit0: *const u8,
    thresh0: *const u8,
    blimit1: *const u8,
    limit1: *const u8,
    thresh1: *const u8,
    bd: i32,
) {
    aom_highbd_lpf_vertical_14_neon(s, pitch, blimit0, limit0, thresh0, bd);
    aom_highbd_lpf_vertical_14_neon(
        s.offset(4 * pitch as isize),
        pitch,
        blimit1,
        limit1,
        thresh1,
        bd,
    );
}
