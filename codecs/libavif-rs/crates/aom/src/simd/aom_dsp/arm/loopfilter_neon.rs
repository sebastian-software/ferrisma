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

// Translated by hand from upstream/aom/aom_dsp/arm/loopfilter_neon.c
// (ADR 0056). Function names, helper structure, and intrinsic sequences follow
// the original.
#![allow(non_snake_case, non_upper_case_globals, unused_assignments, unused_mut)]
#![allow(clippy::all)]

use core::arch::aarch64::*;

use crate::simd::aom_dsp__arm__mem_neon::*;

// av1/common/enums.h
const MI_SIZE: isize = 4;

#[inline]
#[target_feature(enable = "neon")]
fn transpose_u8_8x4(a: &mut [uint8x8_t; 4]) {
    let b0 = vtrn_u8(a[0], a[1]);
    let b1 = vtrn_u8(a[2], a[3]);
    let c0 = vtrn_u16(vreinterpret_u16_u8(b0.0), vreinterpret_u16_u8(b1.0));
    let c1 = vtrn_u16(vreinterpret_u16_u8(b0.1), vreinterpret_u16_u8(b1.1));
    a[0] = vreinterpret_u8_u16(c0.0);
    a[1] = vreinterpret_u8_u16(c1.0);
    a[2] = vreinterpret_u8_u16(c0.1);
    a[3] = vreinterpret_u8_u16(c1.1);
}

#[inline]
#[target_feature(enable = "neon")]
fn transpose_u8_4x4(a: &mut [uint8x8_t; 2]) {
    let b0 = vtrn_u16(vreinterpret_u16_u8(a[0]), vreinterpret_u16_u8(a[1]));
    let c0 = vtrn_u32(vreinterpret_u32_u16(b0.0), vreinterpret_u32_u16(b0.1));
    let d0 = vtrn_u8(vreinterpret_u8_u32(c0.0), vreinterpret_u8_u32(c0.1));
    a[0] = d0.0;
    a[1] = d0.1;
}

#[inline]
#[target_feature(enable = "neon")]
fn lpf_mask(
    p3q3: uint8x8_t,
    p2q2: uint8x8_t,
    p1q1: uint8x8_t,
    p0q0: uint8x8_t,
    blimit: u8,
    limit: u8,
) -> uint8x8_t {
    // Calculate mask values for four samples
    let limit_8x8: uint8x8_t = vdup_n_u8(limit);
    let blimit_16x4: uint16x4_t = vdup_n_u16(blimit as u16);

    let mut mask_8x8 = vabd_u8(p3q3, p2q2);
    mask_8x8 = vmax_u8(mask_8x8, vabd_u8(p2q2, p1q1));
    mask_8x8 = vmax_u8(mask_8x8, vabd_u8(p1q1, p0q0));
    mask_8x8 = vcle_u8(mask_8x8, limit_8x8);

    let mut temp_8x8 = vreinterpret_u8_u32(vrev64_u32(vreinterpret_u32_u8(mask_8x8)));
    mask_8x8 = vand_u8(mask_8x8, temp_8x8);

    let p0q0_p1q1 = vtrn_u32(vreinterpret_u32_u8(p0q0), vreinterpret_u32_u8(p1q1));
    temp_8x8 = vabd_u8(
        vreinterpret_u8_u32(p0q0_p1q1.0),
        vreinterpret_u8_u32(p0q0_p1q1.1),
    );
    let temp_16x8 = vmovl_u8(temp_8x8);
    let mut temp0_16x4 = vshl_n_u16::<1>(vget_low_u16(temp_16x8));
    let temp1_16x4 = vshr_n_u16::<1>(vget_high_u16(temp_16x8));
    temp0_16x4 = vadd_u16(temp0_16x4, temp1_16x4);
    temp0_16x4 = vcle_u16(temp0_16x4, blimit_16x4);
    temp_8x8 = vmovn_u16(vcombine_u16(temp0_16x4, temp0_16x4));

    vand_u8(mask_8x8, temp_8x8)
}

#[inline]
#[target_feature(enable = "neon")]
fn lpf_mask2(p1q1: uint8x8_t, p0q0: uint8x8_t, blimit: u8, limit: u8) -> uint8x8_t {
    let blimit_16x4: uint16x4_t = vdup_n_u16(blimit as u16);
    let limit_8x8: uint8x8_t = vdup_n_u8(limit);

    let mut mask_8x8 = vabd_u8(p1q1, p0q0);
    mask_8x8 = vcle_u8(mask_8x8, limit_8x8);

    let mut temp_8x8 = vreinterpret_u8_u32(vrev64_u32(vreinterpret_u32_u8(mask_8x8)));
    mask_8x8 = vand_u8(mask_8x8, temp_8x8);

    let p0q0_p1q1 = vtrn_u32(vreinterpret_u32_u8(p0q0), vreinterpret_u32_u8(p1q1));
    temp_8x8 = vabd_u8(
        vreinterpret_u8_u32(p0q0_p1q1.0),
        vreinterpret_u8_u32(p0q0_p1q1.1),
    );
    let temp_16x8 = vmovl_u8(temp_8x8);
    let mut temp0_16x4 = vshl_n_u16::<1>(vget_low_u16(temp_16x8));
    let temp1_16x4 = vshr_n_u16::<1>(vget_high_u16(temp_16x8));
    temp0_16x4 = vadd_u16(temp0_16x4, temp1_16x4);
    temp0_16x4 = vcle_u16(temp0_16x4, blimit_16x4);
    temp_8x8 = vmovn_u16(vcombine_u16(temp0_16x4, temp0_16x4));

    vand_u8(mask_8x8, temp_8x8)
}

#[inline]
#[target_feature(enable = "neon")]
fn lpf_flat_mask4(
    p3q3: uint8x8_t,
    p2q2: uint8x8_t,
    p1q1: uint8x8_t,
    p0q0: uint8x8_t,
) -> uint8x8_t {
    let thresh_8x8: uint8x8_t = vdup_n_u8(1); // for bd==8 threshold is always 1

    let mut flat_8x8 = vabd_u8(p1q1, p0q0);
    flat_8x8 = vmax_u8(flat_8x8, vabd_u8(p2q2, p0q0));
    flat_8x8 = vmax_u8(flat_8x8, vabd_u8(p3q3, p0q0));
    flat_8x8 = vcle_u8(flat_8x8, thresh_8x8);

    let temp_8x8 = vreinterpret_u8_u32(vrev64_u32(vreinterpret_u32_u8(flat_8x8)));
    vand_u8(flat_8x8, temp_8x8)
}

#[inline]
#[target_feature(enable = "neon")]
fn lpf_flat_mask3(p2q2: uint8x8_t, p1q1: uint8x8_t, p0q0: uint8x8_t) -> uint8x8_t {
    let thresh_8x8: uint8x8_t = vdup_n_u8(1); // for bd==8 threshold is always 1

    let mut flat_8x8 = vabd_u8(p1q1, p0q0);
    flat_8x8 = vmax_u8(flat_8x8, vabd_u8(p2q2, p0q0));
    flat_8x8 = vcle_u8(flat_8x8, thresh_8x8);

    let temp_8x8 = vreinterpret_u8_u32(vrev64_u32(vreinterpret_u32_u8(flat_8x8)));
    vand_u8(flat_8x8, temp_8x8)
}

#[inline]
#[target_feature(enable = "neon")]
fn lpf_mask3_chroma(
    p2q2: uint8x8_t,
    p1q1: uint8x8_t,
    p0q0: uint8x8_t,
    blimit: u8,
    limit: u8,
) -> uint8x8_t {
    // Calculate mask3 values for four samples
    let limit_8x8: uint8x8_t = vdup_n_u8(limit);
    let blimit_16x4: uint16x4_t = vdup_n_u16(blimit as u16);

    let mut mask_8x8 = vabd_u8(p2q2, p1q1);
    mask_8x8 = vmax_u8(mask_8x8, vabd_u8(p1q1, p0q0));
    mask_8x8 = vcle_u8(mask_8x8, limit_8x8);

    let mut temp_8x8 = vreinterpret_u8_u32(vrev64_u32(vreinterpret_u32_u8(mask_8x8)));
    mask_8x8 = vand_u8(mask_8x8, temp_8x8);

    let p0q0_p1q1 = vtrn_u32(vreinterpret_u32_u8(p0q0), vreinterpret_u32_u8(p1q1));
    temp_8x8 = vabd_u8(
        vreinterpret_u8_u32(p0q0_p1q1.0),
        vreinterpret_u8_u32(p0q0_p1q1.1),
    );
    let temp_16x8 = vmovl_u8(temp_8x8);
    let mut temp0_16x4 = vshl_n_u16::<1>(vget_low_u16(temp_16x8));
    let temp1_16x4 = vshr_n_u16::<1>(vget_high_u16(temp_16x8));
    temp0_16x4 = vadd_u16(temp0_16x4, temp1_16x4);
    temp0_16x4 = vcle_u16(temp0_16x4, blimit_16x4);
    temp_8x8 = vmovn_u16(vcombine_u16(temp0_16x4, temp0_16x4));

    vand_u8(mask_8x8, temp_8x8)
}

#[inline]
#[target_feature(enable = "neon")]
fn filter4(
    p0q0: uint8x8_t,
    p1q1: uint8x8_t,
    mask_8x8: uint8x8_t,
    thresh: u8,
) -> (uint8x8_t, uint8x8_t) {
    let thresh_f4: uint8x8_t = vdup_n_u8(thresh);
    let sign_mask: int8x8_t = vdup_n_s8(0x80u8 as i8);
    let val_4: int8x8_t = vdup_n_s8(4);
    let val_3: int8x8_t = vdup_n_s8(3);

    let pq_s0: int8x8_t = veor_s8(vreinterpret_s8_u8(p0q0), sign_mask);
    let pq_s1: int8x8_t = veor_s8(vreinterpret_s8_u8(p1q1), sign_mask);

    let ps0_qs0: int32x2x2_t = vtrn_s32(vreinterpret_s32_s8(pq_s0), vreinterpret_s32_s8(pq_s0));
    let ps1_qs1: int32x2x2_t = vtrn_s32(vreinterpret_s32_s8(pq_s1), vreinterpret_s32_s8(pq_s1));
    let ps0_s8: int8x8_t = vreinterpret_s8_s32(ps0_qs0.0);
    let qs0_s8: int8x8_t = vreinterpret_s8_s32(ps0_qs0.1);
    let ps1_s8: int8x8_t = vreinterpret_s8_s32(ps1_qs1.0);
    let qs1_s8: int8x8_t = vreinterpret_s8_s32(ps1_qs1.1);

    // hev_mask
    let temp0_8x8: uint8x8_t = vcgt_u8(vabd_u8(p0q0, p1q1), thresh_f4);
    let temp1_8x8: uint8x8_t = vreinterpret_u8_u32(vrev64_u32(vreinterpret_u32_u8(temp0_8x8)));
    let hev_8x8: int8x8_t = vreinterpret_s8_u8(vorr_u8(temp0_8x8, temp1_8x8));

    // add outer taps if we have high edge variance
    let mut filter_s8: int8x8_t = vqsub_s8(ps1_s8, qs1_s8);
    filter_s8 = vand_s8(filter_s8, hev_8x8);

    // inner taps
    let temp_s8: int8x8_t = vqsub_s8(qs0_s8, ps0_s8);
    let mut filter_s16: int16x8_t = vmovl_s8(filter_s8);
    filter_s16 = vmlal_s8(filter_s16, temp_s8, val_3);
    filter_s8 = vqmovn_s16(filter_s16);
    filter_s8 = vand_s8(filter_s8, vreinterpret_s8_u8(mask_8x8));

    let mut filter1_s8: int8x8_t = vqadd_s8(filter_s8, val_4);
    let mut filter2_s8: int8x8_t = vqadd_s8(filter_s8, val_3);
    filter1_s8 = vshr_n_s8::<3>(filter1_s8);
    filter2_s8 = vshr_n_s8::<3>(filter2_s8);

    let oq0: int8x8_t = veor_s8(vqsub_s8(qs0_s8, filter1_s8), sign_mask);
    let op0: int8x8_t = veor_s8(vqadd_s8(ps0_s8, filter2_s8), sign_mask);

    filter_s8 = vrshr_n_s8::<1>(filter1_s8);
    filter_s8 = vbic_s8(filter_s8, hev_8x8);

    let oq1: int8x8_t = veor_s8(vqsub_s8(qs1_s8, filter_s8), sign_mask);
    let op1: int8x8_t = veor_s8(vqadd_s8(ps1_s8, filter_s8), sign_mask);

    (
        vreinterpret_u8_s8(vext_s8::<4>(op0, oq0)),
        vreinterpret_u8_s8(vext_s8::<4>(op1, oq1)),
    )
}

#[inline]
#[target_feature(enable = "neon")]
fn filter8(
    p0q0: uint8x8_t,
    p1q1: uint8x8_t,
    p2q2: uint8x8_t,
    p3q3: uint8x8_t,
) -> (uint8x8_t, uint8x8_t, uint8x8_t) {
    // Reverse p and q.
    let q0p0: uint8x8_t = vext_u8::<4>(p0q0, p0q0);
    let q1p1: uint8x8_t = vext_u8::<4>(p1q1, p1q1);
    let q2p2: uint8x8_t = vext_u8::<4>(p2q2, p2q2);

    let p0q0_p1q1: uint16x8_t = vaddl_u8(p0q0, p1q1);
    let p2q2_p3q3: uint16x8_t = vaddl_u8(p3q3, p2q2);
    let out: uint16x8_t = vaddq_u16(p0q0_p1q1, p2q2_p3q3);

    let q0p0_p3q3: uint16x8_t = vaddl_u8(q0p0, p3q3);
    let out_q0p0_p3q3: uint16x8_t = vaddq_u16(out, q0p0_p3q3);

    let out_pq2: uint16x8_t = vaddq_u16(out_q0p0_p3q3, p2q2_p3q3);

    let p1q1_q1p1: uint16x8_t = vaddl_u8(p1q1, q1p1);
    let out_pq1: uint16x8_t = vaddq_u16(out_q0p0_p3q3, p1q1_q1p1);

    let q0p0_p0q0: uint16x8_t = vaddl_u8(q0p0, p0q0);
    let q1p1_q2p2: uint16x8_t = vaddl_u8(q1p1, q2p2);
    let mut out_pq0: uint16x8_t = vaddq_u16(q0p0_p0q0, q1p1_q2p2);
    out_pq0 = vaddq_u16(out_pq0, out);

    (
        vrshrn_n_u16::<3>(out_pq0),
        vrshrn_n_u16::<3>(out_pq1),
        vrshrn_n_u16::<3>(out_pq2),
    )
}

#[inline]
#[target_feature(enable = "neon")]
fn filter14(
    p0q0: uint8x8_t,
    p1q1: uint8x8_t,
    p2q2: uint8x8_t,
    p3q3: uint8x8_t,
    p4q4: uint8x8_t,
    p5q5: uint8x8_t,
    p6q6: uint8x8_t,
) -> [uint8x8_t; 6] {
    // Reverse p and q.
    let q0p0: uint8x8_t = vext_u8::<4>(p0q0, p0q0);
    let q1p1: uint8x8_t = vext_u8::<4>(p1q1, p1q1);
    let q2p2: uint8x8_t = vext_u8::<4>(p2q2, p2q2);
    let q3p3: uint8x8_t = vext_u8::<4>(p3q3, p3q3);
    let q4p4: uint8x8_t = vext_u8::<4>(p4q4, p4q4);
    let q5p5: uint8x8_t = vext_u8::<4>(p5q5, p5q5);

    let p0q0_p1q1: uint16x8_t = vaddl_u8(p0q0, p1q1);
    let p2q2_p3q3: uint16x8_t = vaddl_u8(p2q2, p3q3);
    let mut out: uint16x8_t = vaddq_u16(p0q0_p1q1, p2q2_p3q3);

    let q0p0_p4q4: uint16x8_t = vaddl_u8(q0p0, p4q4);
    let p5q5_p6q6: uint16x8_t = vaddl_u8(p5q5, p6q6);
    let tmp: uint16x8_t = vaddq_u16(q0p0_p4q4, p5q5_p6q6);
    // This offset removes the need for a rounding shift at the end.
    let tmp_offset: uint16x8_t = vaddq_u16(tmp, vdupq_n_u16(1 << 3));
    out = vaddq_u16(out, tmp_offset);

    let mut out_pq5: uint16x8_t = vaddw_u8(out, p4q4);
    let mut out_pq4: uint16x8_t = vaddw_u8(out_pq5, p3q3);
    let mut out_pq3: uint16x8_t = vaddw_u8(out_pq4, p2q2);

    out_pq5 = vaddw_u8(out_pq5, p5q5);

    let mut out_pq0: uint16x8_t = vaddw_u8(out, p1q1);
    let mut out_pq1: uint16x8_t = vaddw_u8(out_pq0, p2q2);
    let mut out_pq2: uint16x8_t = vaddw_u8(out_pq1, p3q3);

    let p0q0_q0p0: uint16x8_t = vaddl_u8(p0q0, q0p0);
    out_pq0 = vaddq_u16(out_pq0, p0q0_q0p0);

    let p0q0_p6q6: uint16x8_t = vaddl_u8(p0q0, p6q6);
    out_pq1 = vaddq_u16(out_pq1, p0q0_p6q6);
    let p5q5_q1p1: uint16x8_t = vaddl_u8(p5q5, q1p1);
    out_pq4 = vaddq_u16(out_pq4, p5q5_q1p1);

    let p6q6_p6q6: uint16x8_t = vaddl_u8(p6q6, p6q6);
    out_pq2 = vaddq_u16(out_pq2, p6q6_p6q6);
    let mut p6q6_temp: uint16x8_t = vaddw_u8(p6q6_p6q6, p6q6);
    out_pq3 = vaddq_u16(out_pq3, p6q6_temp);
    p6q6_temp = vaddw_u8(p6q6_temp, p6q6);
    out_pq4 = vaddq_u16(out_pq4, p6q6_temp);
    p6q6_temp = vaddq_u16(p6q6_temp, p6q6_p6q6);
    out_pq5 = vaddq_u16(out_pq5, p6q6_temp);

    let mut qp_sum: uint16x8_t = vaddl_u8(q2p2, q1p1);
    out_pq3 = vaddq_u16(out_pq3, qp_sum);

    qp_sum = vaddw_u8(qp_sum, q3p3);
    out_pq2 = vaddq_u16(out_pq2, qp_sum);

    qp_sum = vaddw_u8(qp_sum, q4p4);
    out_pq1 = vaddq_u16(out_pq1, qp_sum);

    qp_sum = vaddw_u8(qp_sum, q5p5);
    out_pq0 = vaddq_u16(out_pq0, qp_sum);

    [
        vshrn_n_u16::<4>(out_pq0),
        vshrn_n_u16::<4>(out_pq1),
        vshrn_n_u16::<4>(out_pq2),
        vshrn_n_u16::<4>(out_pq3),
        vshrn_n_u16::<4>(out_pq4),
        vshrn_n_u16::<4>(out_pq5),
    ]
}

#[inline]
#[target_feature(enable = "neon")]
fn lpf_14_neon<const CALLSITE: u8>(p: &mut [uint8x8_t; 7], blimit: u8, limit: u8, thresh: u8) {
    // p = [p0q0, p1q1, p2q2, p3q3, p4q4, p5q5, p6q6]
    let mask_8x8: uint8x8_t = lpf_mask(p[3], p[2], p[1], p[0], blimit, limit);
    let flat_8x8: uint8x8_t = lpf_flat_mask4(p[3], p[2], p[1], p[0]);
    let flat2_8x8: uint8x8_t = lpf_flat_mask4(p[6], p[5], p[4], p[0]);

    // No filtering.
    if vget_lane_u64::<0>(vreinterpret_u64_u8(mask_8x8)) == 0 {
        return;
    }

    let filter8_cond: uint8x8_t = vand_u8(flat_8x8, mask_8x8);
    let filter4_cond: uint8x8_t = vmvn_u8(filter8_cond);
    let filter14_cond: uint8x8_t = vand_u8(filter8_cond, flat2_8x8);

    if vget_lane_s64::<0>(vreinterpret_s64_u8(filter14_cond)) == -1 {
        // Only filter14() applies.
        let out_f14 = filter14(p[0], p[1], p[2], p[3], p[4], p[5], p[6]);
        p[0] = out_f14[0];
        p[1] = out_f14[1];
        p[2] = out_f14[2];
        p[3] = out_f14[3];
        p[4] = out_f14[4];
        p[5] = out_f14[5];
    } else if vget_lane_u64::<0>(vreinterpret_u64_u8(filter14_cond)) == 0
        && vget_lane_s64::<0>(vreinterpret_s64_u8(filter8_cond)) == -1
    {
        // Only filter8() applies.
        let (o0, o1, o2) = filter8(p[0], p[1], p[2], p[3]);
        p[0] = o0;
        p[1] = o1;
        p[2] = o2;
    } else {
        let (out_f4_pq0, out_f4_pq1) = filter4(p[0], p[1], mask_8x8, thresh);

        if vget_lane_u64::<0>(vreinterpret_u64_u8(filter14_cond)) == 0
            && vget_lane_u64::<0>(vreinterpret_u64_u8(filter8_cond)) == 0
        {
            // filter8() and filter14() do not apply, but filter4() applies to one or
            // more values.
            p[0] = vbsl_u8(filter4_cond, out_f4_pq0, p[0]);
            p[1] = vbsl_u8(filter4_cond, out_f4_pq1, p[1]);
        } else {
            let (out_f7_pq0, out_f7_pq1, out_f7_pq2) = filter8(p[0], p[1], p[2], p[3]);

            if vget_lane_u64::<0>(vreinterpret_u64_u8(filter14_cond)) == 0 {
                // filter14() does not apply, but filter8() and filter4() apply to one
                // or more values. filter4 outputs
                p[0] = vbsl_u8(filter4_cond, out_f4_pq0, p[0]);
                p[1] = vbsl_u8(filter4_cond, out_f4_pq1, p[1]);

                // filter8 outputs
                p[0] = vbsl_u8(filter8_cond, out_f7_pq0, p[0]);
                p[1] = vbsl_u8(filter8_cond, out_f7_pq1, p[1]);
                p[2] = vbsl_u8(filter8_cond, out_f7_pq2, p[2]);
            } else {
                // All filters may contribute values to final outputs.
                let out_f14 = filter14(p[0], p[1], p[2], p[3], p[4], p[5], p[6]);

                // filter4 outputs
                p[0] = vbsl_u8(filter4_cond, out_f4_pq0, p[0]);
                p[1] = vbsl_u8(filter4_cond, out_f4_pq1, p[1]);

                // filter8 outputs
                p[0] = vbsl_u8(filter8_cond, out_f7_pq0, p[0]);
                p[1] = vbsl_u8(filter8_cond, out_f7_pq1, p[1]);
                p[2] = vbsl_u8(filter8_cond, out_f7_pq2, p[2]);

                // filter14 outputs
                p[0] = vbsl_u8(filter14_cond, out_f14[0], p[0]);
                p[1] = vbsl_u8(filter14_cond, out_f14[1], p[1]);
                p[2] = vbsl_u8(filter14_cond, out_f14[2], p[2]);
                p[3] = vbsl_u8(filter14_cond, out_f14[3], p[3]);
                p[4] = vbsl_u8(filter14_cond, out_f14[4], p[4]);
                p[5] = vbsl_u8(filter14_cond, out_f14[5], p[5]);
            }
        }
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn lpf_8_neon(p: &mut [uint8x8_t; 4], blimit: u8, limit: u8, thresh: u8) {
    // p = [p0q0, p1q1, p2q2, p3q3]
    let mask_8x8: uint8x8_t = lpf_mask(p[3], p[2], p[1], p[0], blimit, limit);
    let flat_8x8: uint8x8_t = lpf_flat_mask4(p[3], p[2], p[1], p[0]);

    // No filtering.
    if vget_lane_u64::<0>(vreinterpret_u64_u8(mask_8x8)) == 0 {
        return;
    }

    let filter8_cond: uint8x8_t = vand_u8(flat_8x8, mask_8x8);
    let filter4_cond: uint8x8_t = vmvn_u8(filter8_cond);

    // Not needing filter4() at all is a very common case, so isolate it to avoid
    // needlessly computing filter4().
    if vget_lane_s64::<0>(vreinterpret_s64_u8(filter8_cond)) == -1 {
        let (o0, o1, o2) = filter8(p[0], p[1], p[2], p[3]);
        p[0] = o0;
        p[1] = o1;
        p[2] = o2;
    } else {
        let (out_f4_pq0, out_f4_pq1) = filter4(p[0], p[1], mask_8x8, thresh);

        if vget_lane_u64::<0>(vreinterpret_u64_u8(filter8_cond)) == 0 {
            // filter8() does not apply, but filter4() applies to one or more values.
            p[0] = vbsl_u8(filter4_cond, out_f4_pq0, p[0]);
            p[1] = vbsl_u8(filter4_cond, out_f4_pq1, p[1]);
        } else {
            let (out_f7_pq0, out_f7_pq1, out_f7_pq2) = filter8(p[0], p[1], p[2], p[3]);

            // filter4 outputs
            p[0] = vbsl_u8(filter4_cond, out_f4_pq0, p[0]);
            p[1] = vbsl_u8(filter4_cond, out_f4_pq1, p[1]);

            // filter8 outputs
            p[0] = vbsl_u8(filter8_cond, out_f7_pq0, p[0]);
            p[1] = vbsl_u8(filter8_cond, out_f7_pq1, p[1]);
            p[2] = vbsl_u8(filter8_cond, out_f7_pq2, p[2]);
        }
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn filter6(p0q0: uint8x8_t, p1q1: uint8x8_t, p2q2: uint8x8_t) -> (uint8x8_t, uint8x8_t) {
    let q0p0: uint8x8_t = vext_u8::<4>(p0q0, p0q0);

    let p0q0_p1q1: uint16x8_t = vaddl_u8(p0q0, p1q1);
    let mut out: uint16x8_t = vaddq_u16(p0q0_p1q1, p0q0_p1q1);

    let q0p0_p2q2: uint16x8_t = vaddl_u8(q0p0, p2q2);
    out = vaddq_u16(out, q0p0_p2q2);

    let q0p0_q1p1: uint16x8_t = vextq_u16::<4>(p0q0_p1q1, p0q0_p1q1);
    let out_pq0: uint16x8_t = vaddq_u16(out, q0p0_q1p1);

    let p2q2_p2q2: uint16x8_t = vaddl_u8(p2q2, p2q2);
    let out_pq1: uint16x8_t = vaddq_u16(out, p2q2_p2q2);

    (vrshrn_n_u16::<3>(out_pq0), vrshrn_n_u16::<3>(out_pq1))
}

#[inline]
#[target_feature(enable = "neon")]
fn lpf_6_neon(p: &mut [uint8x8_t; 3], blimit: u8, limit: u8, thresh: u8) {
    // p = [p0q0, p1q1, p2q2]
    let mask_8x8: uint8x8_t = lpf_mask3_chroma(p[2], p[1], p[0], blimit, limit);
    let flat_8x8: uint8x8_t = lpf_flat_mask3(p[2], p[1], p[0]);

    // No filtering.
    if vget_lane_u64::<0>(vreinterpret_u64_u8(mask_8x8)) == 0 {
        return;
    }

    let filter6_cond: uint8x8_t = vand_u8(flat_8x8, mask_8x8);
    let filter4_cond: uint8x8_t = vmvn_u8(filter6_cond);

    // Not needing filter4 at all is a very common case, so isolate it to avoid
    // needlessly computing filter4.
    if vget_lane_s64::<0>(vreinterpret_s64_u8(filter6_cond)) == -1 {
        let (o0, o1) = filter6(p[0], p[1], p[2]);
        p[0] = o0;
        p[1] = o1;
    } else {
        let (out_f4_pq0, out_f4_pq1) = filter4(p[0], p[1], mask_8x8, thresh);

        if vget_lane_u64::<0>(vreinterpret_u64_u8(filter6_cond)) == 0 {
            // filter6 does not apply, but filter4 applies to one or more values.
            p[0] = vbsl_u8(filter4_cond, out_f4_pq0, p[0]);
            p[1] = vbsl_u8(filter4_cond, out_f4_pq1, p[1]);
        } else {
            // All filters may contribute to the final output.
            let (out_f6_pq0, out_f6_pq1) = filter6(p[0], p[1], p[2]);

            // filter4 outputs
            p[0] = vbsl_u8(filter4_cond, out_f4_pq0, p[0]);
            p[1] = vbsl_u8(filter4_cond, out_f4_pq1, p[1]);

            // filter6 outputs
            p[0] = vbsl_u8(filter6_cond, out_f6_pq0, p[0]);
            p[1] = vbsl_u8(filter6_cond, out_f6_pq1, p[1]);
        }
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn lpf_4_neon(p: &mut [uint8x8_t; 2], blimit: u8, limit: u8, thresh: u8) {
    // p = [p0q0, p1q1]
    let mask_8x8: uint8x8_t = lpf_mask2(p[1], p[0], blimit, limit);

    // No filtering.
    if vget_lane_u64::<0>(vreinterpret_u64_u8(mask_8x8)) == 0 {
        return;
    }

    let (o0, o1) = filter4(p[0], p[1], mask_8x8, thresh);
    p[0] = o0;
    p[1] = o1;
}

#[inline]
#[target_feature(enable = "neon")]
fn lpf_vertical_14_core(
    rows: [uint8x16_t; 4],
    blimit: u8,
    limit: u8,
    thresh: u8,
) -> [uint8x16_t; 4] {
    let mut lo = [
        vget_low_u8(rows[0]),
        vget_low_u8(rows[1]),
        vget_low_u8(rows[2]),
        vget_low_u8(rows[3]),
    ];
    transpose_u8_8x4(&mut lo);

    let mut hi = [
        vget_high_u8(rows[0]),
        vget_high_u8(rows[1]),
        vget_high_u8(rows[2]),
        vget_high_u8(rows[3]),
    ];
    transpose_u8_8x4(&mut hi);

    let pxqx_p3q3 = vtrn_u32(
        vreinterpret_u32_u8(lo[0]),
        vrev64_u32(vreinterpret_u32_u8(hi[3])),
    );
    let p5q5_p1q1 = vtrn_u32(
        vreinterpret_u32_u8(lo[2]),
        vrev64_u32(vreinterpret_u32_u8(hi[1])),
    );
    let p4q4_p0q0 = vtrn_u32(
        vreinterpret_u32_u8(lo[3]),
        vrev64_u32(vreinterpret_u32_u8(hi[0])),
    );
    let p6q6_p2q2 = vtrn_u32(
        vreinterpret_u32_u8(lo[1]),
        vrev64_u32(vreinterpret_u32_u8(hi[2])),
    );

    let mut p = [
        vreinterpret_u8_u32(p4q4_p0q0.1),
        vreinterpret_u8_u32(p5q5_p1q1.1),
        vreinterpret_u8_u32(p6q6_p2q2.1),
        vreinterpret_u8_u32(pxqx_p3q3.1),
        vreinterpret_u8_u32(p4q4_p0q0.0),
        vreinterpret_u8_u32(p5q5_p1q1.0),
        vreinterpret_u8_u32(p6q6_p2q2.0),
    ];

    lpf_14_neon::<0>(&mut p, blimit, limit, thresh);

    let mut pxqx_p3q3 = vtrn_u32(pxqx_p3q3.0, vreinterpret_u32_u8(p[3]));
    let mut p5q5_p1q1 = vtrn_u32(vreinterpret_u32_u8(p[5]), vreinterpret_u32_u8(p[1]));
    let mut p4q4_p0q0 = vtrn_u32(vreinterpret_u32_u8(p[4]), vreinterpret_u32_u8(p[0]));
    let mut p6q6_p2q2 = vtrn_u32(vreinterpret_u32_u8(p[6]), vreinterpret_u32_u8(p[2]));

    pxqx_p3q3.1 = vrev64_u32(pxqx_p3q3.1);
    p5q5_p1q1.1 = vrev64_u32(p5q5_p1q1.1);
    p4q4_p0q0.1 = vrev64_u32(p4q4_p0q0.1);
    p6q6_p2q2.1 = vrev64_u32(p6q6_p2q2.1);

    let mut hi_out = [
        vreinterpret_u8_u32(p4q4_p0q0.1),
        vreinterpret_u8_u32(p5q5_p1q1.1),
        vreinterpret_u8_u32(p6q6_p2q2.1),
        vreinterpret_u8_u32(pxqx_p3q3.1),
    ];
    transpose_u8_8x4(&mut hi_out);

    let mut lo_out = [
        vreinterpret_u8_u32(pxqx_p3q3.0),
        vreinterpret_u8_u32(p6q6_p2q2.0),
        vreinterpret_u8_u32(p5q5_p1q1.0),
        vreinterpret_u8_u32(p4q4_p0q0.0),
    ];
    transpose_u8_8x4(&mut lo_out);

    [
        vcombine_u8(lo_out[0], hi_out[0]),
        vcombine_u8(lo_out[1], hi_out[1]),
        vcombine_u8(lo_out[2], hi_out[2]),
        vcombine_u8(lo_out[3], hi_out[3]),
    ]
}

// SAFETY: caller guarantees `src` allows reading and writing 4 rows spanning
// `[-8, +8)` bytes around each row origin separated by `stride`, and `blimit`,
// `limit`, and `thresh` each point to 1 readable `u8`.
pub unsafe extern "C-unwind" fn aom_lpf_vertical_14_neon(
    src: *mut u8,
    stride: i32,
    blimit: *const u8,
    limit: *const u8,
    thresh: *const u8,
) {
    let stride = stride as isize;
    let mut rows = [vdupq_n_u8(0); 4];
    {
        let [r0, r1, r2, r3] = &mut rows;
        load_u8_16x4(src.offset(-8), stride, r0, r1, r2, r3);
    }
    let out = lpf_vertical_14_core(rows, *blimit, *limit, *thresh);
    store_u8_16x4(src.offset(-8), stride, out[0], out[1], out[2], out[3]);
}

// SAFETY: caller guarantees `s` allows two consecutive vertical-14 filter
// spans at `0` and `4 * pitch` rows, and each threshold pointer is readable.
pub unsafe extern "C-unwind" fn aom_lpf_vertical_14_dual_neon(
    s: *mut u8,
    pitch: i32,
    blimit0: *const u8,
    limit0: *const u8,
    thresh0: *const u8,
    blimit1: *const u8,
    limit1: *const u8,
    thresh1: *const u8,
) {
    aom_lpf_vertical_14_neon(s, pitch, blimit0, limit0, thresh0);
    aom_lpf_vertical_14_neon(s.offset(4 * pitch as isize), pitch, blimit1, limit1, thresh1);
}

// SAFETY: caller guarantees `s` allows 16 rows spanning `[-8, +8)` bytes around
// each row origin separated by `pitch`, and each threshold pointer is readable.
pub unsafe extern "C-unwind" fn aom_lpf_vertical_14_quad_neon(
    s: *mut u8,
    pitch: i32,
    blimit: *const u8,
    limit: *const u8,
    thresh: *const u8,
) {
    aom_lpf_vertical_14_dual_neon(s, pitch, blimit, limit, thresh, blimit, limit, thresh);
    aom_lpf_vertical_14_dual_neon(
        s.offset(2 * MI_SIZE * pitch as isize),
        pitch,
        blimit,
        limit,
        thresh,
        blimit,
        limit,
        thresh,
    );
}

#[inline]
#[target_feature(enable = "neon")]
fn lpf_vertical_8_core(
    mut rows: [uint8x8_t; 4],
    blimit: u8,
    limit: u8,
    thresh: u8,
) -> [uint8x8_t; 4] {
    transpose_u8_8x4(&mut rows);

    let p3q3_p0q0 = vtrn_u32(
        vreinterpret_u32_u8(rows[0]),
        vrev64_u32(vreinterpret_u32_u8(rows[3])),
    );
    let p2q2_p1q1 = vtrn_u32(
        vreinterpret_u32_u8(rows[1]),
        vrev64_u32(vreinterpret_u32_u8(rows[2])),
    );

    let mut p = [
        vreinterpret_u8_u32(vrev64_u32(p3q3_p0q0.1)),
        vreinterpret_u8_u32(vrev64_u32(p2q2_p1q1.1)),
        vreinterpret_u8_u32(p2q2_p1q1.0),
        vreinterpret_u8_u32(p3q3_p0q0.0),
    ];

    lpf_8_neon(&mut p, blimit, limit, thresh);

    let p3q3_p0q0 = vtrn_u32(
        vreinterpret_u32_u8(p[3]),
        vrev64_u32(vreinterpret_u32_u8(p[0])),
    );
    let p2q2_p1q1 = vtrn_u32(
        vreinterpret_u32_u8(p[2]),
        vrev64_u32(vreinterpret_u32_u8(p[1])),
    );

    let mut out = [
        vreinterpret_u8_u32(p3q3_p0q0.0),
        vreinterpret_u8_u32(p2q2_p1q1.0),
        vreinterpret_u8_u32(vrev64_u32(p2q2_p1q1.1)),
        vreinterpret_u8_u32(vrev64_u32(p3q3_p0q0.1)),
    ];
    transpose_u8_8x4(&mut out);
    out
}

// SAFETY: caller guarantees `src` allows reading and writing 4 rows spanning
// `[-4, +4)` bytes around each row origin separated by `stride`, and `blimit`,
// `limit`, and `thresh` each point to 1 readable `u8`.
pub unsafe extern "C-unwind" fn aom_lpf_vertical_8_neon(
    src: *mut u8,
    stride: i32,
    blimit: *const u8,
    limit: *const u8,
    thresh: *const u8,
) {
    let stride = stride as isize;
    let mut rows = [vdup_n_u8(0); 4];
    {
        let [r0, r1, r2, r3] = &mut rows;
        load_u8_8x4(src.offset(-4), stride, r0, r1, r2, r3);
    }
    let out = lpf_vertical_8_core(rows, *blimit, *limit, *thresh);
    store_u8_8x4(src.offset(-4), stride, out[0], out[1], out[2], out[3]);
}

// SAFETY: caller guarantees `s` allows two consecutive vertical-8 filter spans
// at `0` and `4 * pitch` rows, and each threshold pointer is readable.
pub unsafe extern "C-unwind" fn aom_lpf_vertical_8_dual_neon(
    s: *mut u8,
    pitch: i32,
    blimit0: *const u8,
    limit0: *const u8,
    thresh0: *const u8,
    blimit1: *const u8,
    limit1: *const u8,
    thresh1: *const u8,
) {
    aom_lpf_vertical_8_neon(s, pitch, blimit0, limit0, thresh0);
    aom_lpf_vertical_8_neon(s.offset(4 * pitch as isize), pitch, blimit1, limit1, thresh1);
}

// SAFETY: caller guarantees `s` allows 16 rows spanning `[-4, +4)` bytes around
// each row origin separated by `pitch`, and each threshold pointer is readable.
pub unsafe extern "C-unwind" fn aom_lpf_vertical_8_quad_neon(
    s: *mut u8,
    pitch: i32,
    blimit: *const u8,
    limit: *const u8,
    thresh: *const u8,
) {
    aom_lpf_vertical_8_dual_neon(s, pitch, blimit, limit, thresh, blimit, limit, thresh);
    aom_lpf_vertical_8_dual_neon(
        s.offset(2 * MI_SIZE * pitch as isize),
        pitch,
        blimit,
        limit,
        thresh,
        blimit,
        limit,
        thresh,
    );
}

#[inline]
#[target_feature(enable = "neon")]
fn lpf_vertical_6_core(
    mut rows: [uint8x8_t; 4],
    blimit: u8,
    limit: u8,
    thresh: u8,
) -> [uint8x8_t; 4] {
    transpose_u8_8x4(&mut rows);

    let pxqy_p0q0 = vtrn_u32(
        vreinterpret_u32_u8(rows[0]),
        vrev64_u32(vreinterpret_u32_u8(rows[3])),
    );
    let p2q2_p1q1 = vtrn_u32(
        vreinterpret_u32_u8(rows[1]),
        vrev64_u32(vreinterpret_u32_u8(rows[2])),
    );

    let pxqy = vreinterpret_u8_u32(pxqy_p0q0.0);
    let mut p = [
        vreinterpret_u8_u32(vrev64_u32(pxqy_p0q0.1)),
        vreinterpret_u8_u32(vrev64_u32(p2q2_p1q1.1)),
        vreinterpret_u8_u32(p2q2_p1q1.0),
    ];

    lpf_6_neon(&mut p, blimit, limit, thresh);

    let pxqy_p0q0 = vtrn_u32(
        vreinterpret_u32_u8(pxqy),
        vrev64_u32(vreinterpret_u32_u8(p[0])),
    );
    let p2q2_p1q1 = vtrn_u32(
        vreinterpret_u32_u8(p[2]),
        vrev64_u32(vreinterpret_u32_u8(p[1])),
    );

    let mut out = [
        vreinterpret_u8_u32(pxqy_p0q0.0),
        vreinterpret_u8_u32(p2q2_p1q1.0),
        vreinterpret_u8_u32(vrev64_u32(p2q2_p1q1.1)),
        vreinterpret_u8_u32(vrev64_u32(pxqy_p0q0.1)),
    ];
    transpose_u8_8x4(&mut out);
    out
}

// SAFETY: caller guarantees `src` allows reading and writing 4 rows spanning
// `[-4, +4)` bytes around each row origin separated by `stride`, and `blimit`,
// `limit`, and `thresh` each point to 1 readable `u8`.
pub unsafe extern "C-unwind" fn aom_lpf_vertical_6_neon(
    src: *mut u8,
    stride: i32,
    blimit: *const u8,
    limit: *const u8,
    thresh: *const u8,
) {
    let stride = stride as isize;
    let mut rows = [vdup_n_u8(0); 4];
    {
        let [r0, r1, r2, r3] = &mut rows;
        load_u8_8x4(src.offset(-4), stride, r0, r1, r2, r3);
    }
    let out = lpf_vertical_6_core(rows, *blimit, *limit, *thresh);
    store_u8_8x4(src.offset(-4), stride, out[0], out[1], out[2], out[3]);
}

// SAFETY: caller guarantees `s` allows two consecutive vertical-6 filter spans
// at `0` and `4 * pitch` rows, and each threshold pointer is readable.
pub unsafe extern "C-unwind" fn aom_lpf_vertical_6_dual_neon(
    s: *mut u8,
    pitch: i32,
    blimit0: *const u8,
    limit0: *const u8,
    thresh0: *const u8,
    blimit1: *const u8,
    limit1: *const u8,
    thresh1: *const u8,
) {
    aom_lpf_vertical_6_neon(s, pitch, blimit0, limit0, thresh0);
    aom_lpf_vertical_6_neon(s.offset(4 * pitch as isize), pitch, blimit1, limit1, thresh1);
}

// SAFETY: caller guarantees `s` allows 16 rows spanning `[-4, +4)` bytes around
// each row origin separated by `pitch`, and each threshold pointer is readable.
pub unsafe extern "C-unwind" fn aom_lpf_vertical_6_quad_neon(
    s: *mut u8,
    pitch: i32,
    blimit: *const u8,
    limit: *const u8,
    thresh: *const u8,
) {
    aom_lpf_vertical_6_dual_neon(s, pitch, blimit, limit, thresh, blimit, limit, thresh);
    aom_lpf_vertical_6_dual_neon(
        s.offset(2 * MI_SIZE * pitch as isize),
        pitch,
        blimit,
        limit,
        thresh,
        blimit,
        limit,
        thresh,
    );
}

#[inline]
#[target_feature(enable = "neon")]
fn lpf_vertical_4_core(
    mut rows: [uint8x8_t; 2],
    blimit: u8,
    limit: u8,
    thresh: u8,
) -> [uint8x8_t; 2] {
    transpose_u8_4x4(&mut rows);

    let p1q0_p0q1 = vtrn_u32(vreinterpret_u32_u8(rows[0]), vreinterpret_u32_u8(rows[1]));
    let pq_rev = vrev64_u32(p1q0_p0q1.1);
    let p1q1_p0q0 = vtrn_u32(p1q0_p0q1.0, pq_rev);

    let mut p = [
        vreinterpret_u8_u32(p1q1_p0q0.1),
        vreinterpret_u8_u32(p1q1_p0q0.0),
    ];

    lpf_4_neon(&mut p, blimit, limit, thresh);

    let p1p0_q1q0 = vtrn_u32(vreinterpret_u32_u8(p[1]), vreinterpret_u32_u8(p[0]));
    let mut out = [
        vreinterpret_u8_u32(p1p0_q1q0.0),
        vreinterpret_u8_u32(vrev64_u32(p1p0_q1q0.1)),
    ];
    transpose_u8_4x4(&mut out);
    out
}

// SAFETY: caller guarantees `src` allows reading and writing 4 rows spanning
// `[-2, +2)` bytes around each row origin separated by `stride`, and `blimit`,
// `limit`, and `thresh` each point to 1 readable `u8`.
pub unsafe extern "C-unwind" fn aom_lpf_vertical_4_neon(
    src: *mut u8,
    stride: i32,
    blimit: *const u8,
    limit: *const u8,
    thresh: *const u8,
) {
    let stride = stride as isize;
    let mut rows = [vdup_n_u8(0); 2];
    {
        let [r0, r1] = &mut rows;
        load_unaligned_u8_4x4(src.offset(-2), stride, r0, r1);
    }
    let out = lpf_vertical_4_core(rows, *blimit, *limit, *thresh);
    store_u8x4_strided_x2(src.offset(-2), 2 * stride, out[0]);
    store_u8x4_strided_x2(src.offset(stride - 2), 2 * stride, out[1]);
}

// SAFETY: caller guarantees `s` allows two consecutive vertical-4 filter spans
// at `0` and `4 * pitch` rows, and each threshold pointer is readable.
pub unsafe extern "C-unwind" fn aom_lpf_vertical_4_dual_neon(
    s: *mut u8,
    pitch: i32,
    blimit0: *const u8,
    limit0: *const u8,
    thresh0: *const u8,
    blimit1: *const u8,
    limit1: *const u8,
    thresh1: *const u8,
) {
    aom_lpf_vertical_4_neon(s, pitch, blimit0, limit0, thresh0);
    aom_lpf_vertical_4_neon(s.offset(4 * pitch as isize), pitch, blimit1, limit1, thresh1);
}

// SAFETY: caller guarantees `s` allows 16 rows spanning `[-2, +2)` bytes around
// each row origin separated by `pitch`, and each threshold pointer is readable.
pub unsafe extern "C-unwind" fn aom_lpf_vertical_4_quad_neon(
    s: *mut u8,
    pitch: i32,
    blimit: *const u8,
    limit: *const u8,
    thresh: *const u8,
) {
    aom_lpf_vertical_4_dual_neon(s, pitch, blimit, limit, thresh, blimit, limit, thresh);
    aom_lpf_vertical_4_dual_neon(
        s.offset(2 * MI_SIZE * pitch as isize),
        pitch,
        blimit,
        limit,
        thresh,
        blimit,
        limit,
        thresh,
    );
}

// SAFETY: caller guarantees `src` allows reading 4 bytes at rows `[-7, +7)` and
// writing 4 bytes at rows `[-6, +6)` separated by `stride`, and `blimit`,
// `limit`, and `thresh` each point to 1 readable `u8`.
pub unsafe extern "C-unwind" fn aom_lpf_horizontal_14_neon(
    src: *mut u8,
    stride: i32,
    blimit: *const u8,
    limit: *const u8,
    thresh: *const u8,
) {
    let stride = stride as isize;
    let mut p = [
        load_u8_4x2(src.offset(-1 * stride), 1 * stride),
        load_u8_4x2(src.offset(-2 * stride), 3 * stride),
        load_u8_4x2(src.offset(-3 * stride), 5 * stride),
        load_u8_4x2(src.offset(-4 * stride), 7 * stride),
        load_u8_4x2(src.offset(-5 * stride), 9 * stride),
        load_u8_4x2(src.offset(-6 * stride), 11 * stride),
        load_u8_4x2(src.offset(-7 * stride), 13 * stride),
    ];

    lpf_14_neon::<1>(&mut p, *blimit, *limit, *thresh);

    store_u8x4_strided_x2(src.offset(-1 * stride), 1 * stride, p[0]);
    store_u8x4_strided_x2(src.offset(-2 * stride), 3 * stride, p[1]);
    store_u8x4_strided_x2(src.offset(-3 * stride), 5 * stride, p[2]);
    store_u8x4_strided_x2(src.offset(-4 * stride), 7 * stride, p[3]);
    store_u8x4_strided_x2(src.offset(-5 * stride), 9 * stride, p[4]);
    store_u8x4_strided_x2(src.offset(-6 * stride), 11 * stride, p[5]);
}

// SAFETY: caller guarantees `s` allows two adjacent 4-column horizontal-14
// filter spans at columns `0..4` and `4..8`, and each threshold pointer is
// readable.
pub unsafe extern "C-unwind" fn aom_lpf_horizontal_14_dual_neon(
    s: *mut u8,
    pitch: i32,
    blimit0: *const u8,
    limit0: *const u8,
    thresh0: *const u8,
    blimit1: *const u8,
    limit1: *const u8,
    thresh1: *const u8,
) {
    aom_lpf_horizontal_14_neon(s, pitch, blimit0, limit0, thresh0);
    aom_lpf_horizontal_14_neon(s.offset(4), pitch, blimit1, limit1, thresh1);
}

// SAFETY: caller guarantees `s` allows 16 columns across rows `[-7, +7)` at
// `pitch`, and each threshold pointer is readable.
pub unsafe extern "C-unwind" fn aom_lpf_horizontal_14_quad_neon(
    s: *mut u8,
    pitch: i32,
    blimit: *const u8,
    limit: *const u8,
    thresh: *const u8,
) {
    aom_lpf_horizontal_14_dual_neon(s, pitch, blimit, limit, thresh, blimit, limit, thresh);
    aom_lpf_horizontal_14_dual_neon(
        s.offset(2 * MI_SIZE),
        pitch,
        blimit,
        limit,
        thresh,
        blimit,
        limit,
        thresh,
    );
}

// SAFETY: caller guarantees `src` allows reading and writing 4 bytes at rows
// `[-4, +4)` separated by `stride`, and `blimit`, `limit`, and `thresh` each
// point to 1 readable `u8`.
pub unsafe extern "C-unwind" fn aom_lpf_horizontal_8_neon(
    src: *mut u8,
    stride: i32,
    blimit: *const u8,
    limit: *const u8,
    thresh: *const u8,
) {
    let stride = stride as isize;
    let mut p = [
        load_u8_4x2(src.offset(-1 * stride), 1 * stride),
        load_u8_4x2(src.offset(-2 * stride), 3 * stride),
        load_u8_4x2(src.offset(-3 * stride), 5 * stride),
        load_u8_4x2(src.offset(-4 * stride), 7 * stride),
    ];

    lpf_8_neon(&mut p, *blimit, *limit, *thresh);

    store_u8x4_strided_x2(src.offset(-1 * stride), 1 * stride, p[0]);
    store_u8x4_strided_x2(src.offset(-2 * stride), 3 * stride, p[1]);
    store_u8x4_strided_x2(src.offset(-3 * stride), 5 * stride, p[2]);
    store_u8x4_strided_x2(src.offset(-4 * stride), 7 * stride, p[3]);
}

// SAFETY: caller guarantees `s` allows two adjacent 4-column horizontal-8
// filter spans at columns `0..4` and `4..8`, and each threshold pointer is
// readable.
pub unsafe extern "C-unwind" fn aom_lpf_horizontal_8_dual_neon(
    s: *mut u8,
    pitch: i32,
    blimit0: *const u8,
    limit0: *const u8,
    thresh0: *const u8,
    blimit1: *const u8,
    limit1: *const u8,
    thresh1: *const u8,
) {
    aom_lpf_horizontal_8_neon(s, pitch, blimit0, limit0, thresh0);
    aom_lpf_horizontal_8_neon(s.offset(4), pitch, blimit1, limit1, thresh1);
}

// SAFETY: caller guarantees `s` allows 16 columns across rows `[-4, +4)` at
// `pitch`, and each threshold pointer is readable.
pub unsafe extern "C-unwind" fn aom_lpf_horizontal_8_quad_neon(
    s: *mut u8,
    pitch: i32,
    blimit: *const u8,
    limit: *const u8,
    thresh: *const u8,
) {
    aom_lpf_horizontal_8_dual_neon(s, pitch, blimit, limit, thresh, blimit, limit, thresh);
    aom_lpf_horizontal_8_dual_neon(
        s.offset(2 * MI_SIZE),
        pitch,
        blimit,
        limit,
        thresh,
        blimit,
        limit,
        thresh,
    );
}

// SAFETY: caller guarantees `src` allows reading and writing 4 bytes at rows
// `[-3, +3)` separated by `stride`, and `blimit`, `limit`, and `thresh` each
// point to 1 readable `u8`.
pub unsafe extern "C-unwind" fn aom_lpf_horizontal_6_neon(
    src: *mut u8,
    stride: i32,
    blimit: *const u8,
    limit: *const u8,
    thresh: *const u8,
) {
    let stride = stride as isize;
    let mut p = [
        load_u8_4x2(src.offset(-1 * stride), 1 * stride),
        load_u8_4x2(src.offset(-2 * stride), 3 * stride),
        load_u8_4x2(src.offset(-3 * stride), 5 * stride),
    ];

    lpf_6_neon(&mut p, *blimit, *limit, *thresh);

    store_u8x4_strided_x2(src.offset(-1 * stride), 1 * stride, p[0]);
    store_u8x4_strided_x2(src.offset(-2 * stride), 3 * stride, p[1]);
    store_u8x4_strided_x2(src.offset(-3 * stride), 5 * stride, p[2]);
}

// SAFETY: caller guarantees `s` allows two adjacent 4-column horizontal-6
// filter spans at columns `0..4` and `4..8`, and each threshold pointer is
// readable.
pub unsafe extern "C-unwind" fn aom_lpf_horizontal_6_dual_neon(
    s: *mut u8,
    pitch: i32,
    blimit0: *const u8,
    limit0: *const u8,
    thresh0: *const u8,
    blimit1: *const u8,
    limit1: *const u8,
    thresh1: *const u8,
) {
    aom_lpf_horizontal_6_neon(s, pitch, blimit0, limit0, thresh0);
    aom_lpf_horizontal_6_neon(s.offset(4), pitch, blimit1, limit1, thresh1);
}

// SAFETY: caller guarantees `s` allows 16 columns across rows `[-3, +3)` at
// `pitch`, and each threshold pointer is readable.
pub unsafe extern "C-unwind" fn aom_lpf_horizontal_6_quad_neon(
    s: *mut u8,
    pitch: i32,
    blimit: *const u8,
    limit: *const u8,
    thresh: *const u8,
) {
    aom_lpf_horizontal_6_dual_neon(s, pitch, blimit, limit, thresh, blimit, limit, thresh);
    aom_lpf_horizontal_6_dual_neon(
        s.offset(2 * MI_SIZE),
        pitch,
        blimit,
        limit,
        thresh,
        blimit,
        limit,
        thresh,
    );
}

// SAFETY: caller guarantees `src` allows reading and writing 4 bytes at rows
// `[-2, +2)` separated by `stride`, and `blimit`, `limit`, and `thresh` each
// point to 1 readable `u8`.
pub unsafe extern "C-unwind" fn aom_lpf_horizontal_4_neon(
    src: *mut u8,
    stride: i32,
    blimit: *const u8,
    limit: *const u8,
    thresh: *const u8,
) {
    let stride = stride as isize;
    let mut p = [
        load_u8_4x2(src.offset(-1 * stride), 1 * stride),
        load_u8_4x2(src.offset(-2 * stride), 3 * stride),
    ];

    lpf_4_neon(&mut p, *blimit, *limit, *thresh);

    store_u8x4_strided_x2(src.offset(-1 * stride), 1 * stride, p[0]);
    store_u8x4_strided_x2(src.offset(-2 * stride), 3 * stride, p[1]);
}

// SAFETY: caller guarantees `s` allows two adjacent 4-column horizontal-4
// filter spans at columns `0..4` and `4..8`, and each threshold pointer is
// readable.
pub unsafe extern "C-unwind" fn aom_lpf_horizontal_4_dual_neon(
    s: *mut u8,
    pitch: i32,
    blimit0: *const u8,
    limit0: *const u8,
    thresh0: *const u8,
    blimit1: *const u8,
    limit1: *const u8,
    thresh1: *const u8,
) {
    aom_lpf_horizontal_4_neon(s, pitch, blimit0, limit0, thresh0);
    aom_lpf_horizontal_4_neon(s.offset(4), pitch, blimit1, limit1, thresh1);
}

// SAFETY: caller guarantees `s` allows 16 columns across rows `[-2, +2)` at
// `pitch`, and each threshold pointer is readable.
pub unsafe extern "C-unwind" fn aom_lpf_horizontal_4_quad_neon(
    s: *mut u8,
    pitch: i32,
    blimit: *const u8,
    limit: *const u8,
    thresh: *const u8,
) {
    aom_lpf_horizontal_4_dual_neon(s, pitch, blimit, limit, thresh, blimit, limit, thresh);
    aom_lpf_horizontal_4_dual_neon(
        s.offset(2 * MI_SIZE),
        pitch,
        blimit,
        limit,
        thresh,
        blimit,
        limit,
        thresh,
    );
}
