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

// Translated by hand from upstream/aom/av1/common/arm/selfguided_neon.c
// (ADR 0056). Intrinsic sequences, helper structure, and names follow the
// original; the CONFIG_AV1_HIGHBITDEPTH branches are retained (the port's
// configuration enables high bit depth). Intermediate scratch buffers live in
// a 16-byte-aligned fixed-stride per-thread workspace so hot calls avoid both
// heap allocation and full-buffer zeroing while keeping all inner SIMD helpers
// in safe Rust.
#![allow(non_snake_case, non_upper_case_globals, unused_assignments, unused_mut)]
#![allow(unused_variables, dead_code, clippy::all)]

use crate::aom_ports::mem::CONVERT_TO_SHORTPTR;
use crate::av1::common::restoration::{
    av1_decode_xq, av1_one_by_x, av1_sgr_params, av1_x_by_xplus1,
};
use crate::simd::aom_dsp__arm__mem_neon::{strided_row_off, strided_slice_bounds};
use crate::simd::av1__common__arm__cfl_neon::{load_s16x4, load_u16x4};
use crate::simd::av1__common__arm__highbd_reconintra_neon::{load_u16x8, store_u16x8_to_array};
use crate::simd::av1__common__arm__reconintra_neon::{load_u8x8, store_u8x8_uninit};
use crate::types::sgr_params_type;
use core::arch::aarch64::*;
use core::cell::RefCell;
use core::mem::MaybeUninit;

// av1/common/restoration.h
const RESTORATION_PROC_UNIT_SIZE: i32 = 64;
const RESTORATION_UNIT_OFFSET: i32 = 8;
const SGRPROJ_BORDER_VERT: i32 = 3;
const SGRPROJ_BORDER_HORZ: i32 = 3;
const RESTORATION_BORDER_VERT: i32 = SGRPROJ_BORDER_VERT;
const RESTORATION_BORDER_HORZ: i32 = SGRPROJ_BORDER_HORZ;
const RESTORATION_UNITSIZE_MAX: i32 = 256;
const RESTORATION_UNITPELS_HORZ_MAX: i32 =
    RESTORATION_UNITSIZE_MAX * 3 / 2 + 2 * RESTORATION_BORDER_HORZ + 16;
const RESTORATION_UNITPELS_VERT_MAX: i32 =
    RESTORATION_UNITSIZE_MAX * 3 / 2 + 2 * RESTORATION_BORDER_VERT + RESTORATION_UNIT_OFFSET;
const RESTORATION_UNITPELS_MAX: usize =
    (RESTORATION_UNITPELS_HORZ_MAX * RESTORATION_UNITPELS_VERT_MAX) as usize;
const SGRPROJ_PRJ_BITS: i32 = 7;
const SGRPROJ_RST_BITS: i32 = 4;
const SGRPROJ_SGR_BITS: i32 = 8;
const SGRPROJ_SGR: i32 = 1 << SGRPROJ_SGR_BITS;
const MAX_RADIUS: i32 = 2;
const SGRPROJ_MTABLE_BITS: i32 = 20;
const SGRPROJ_RECIP_BITS: i32 = 12;

// Constants used for right shift in final_filter calculation.
const NB_EVEN: i32 = 5;
const NB_ODD: i32 = 4;

// Fixed 2D scratch dimensions covering width, height <= 64 (+ 6 border + SIMD overhang).
// Stage 2 of boxsum1/boxsum2 writes starting at column 0 (representing original
// ab_origin column 2), keeping all subsequent calc_ab and final_filter loads
// and stores 16-byte aligned with zero unaligned window assembly.
const DGD_COLS8: usize = 9; // 9 * 8 = 72 >= 64 + 6
const DGD_ROWS: usize = 80; // 64 + 12 = 76 <= 80
const BUF_COLS8: usize = 10; // 10 * 8 = 80 (covers 70 + 8 padding & lookahead)
const BUF_COLS4: usize = 20; // 20 * 4 = 80
const BUF_ROWS: usize = 80; // max row written/read is 73 < 80

#[repr(C, align(16))]
struct SgrScratch {
    dgd16: [[[u16; 8]; DGD_COLS8]; DGD_ROWS],
    square_sum: [[[i32; 4]; BUF_COLS4]; BUF_ROWS],
    sum_i32: [[[i32; 4]; BUF_COLS4]; BUF_ROWS],
    sum_u16: [[[u16; 4]; BUF_COLS4]; BUF_ROWS],
    tmp16_i16: [[[i16; 4]; BUF_COLS4]; BUF_ROWS],
    a16: [[[u16; 4]; BUF_COLS4]; BUF_ROWS],
}

#[repr(C, align(16))]
struct SgrFltScratch {
    flt0: [[i32; 64]; 64],
    flt1: [[i32; 64]; 64],
}

impl SgrScratch {
    fn new_boxed() -> Box<(Self, SgrFltScratch)> {
        Box::new((
            Self {
                dgd16: [[[0; 8]; DGD_COLS8]; DGD_ROWS],
                square_sum: [[[0; 4]; BUF_COLS4]; BUF_ROWS],
                sum_i32: [[[0; 4]; BUF_COLS4]; BUF_ROWS],
                sum_u16: [[[0; 4]; BUF_COLS4]; BUF_ROWS],
                tmp16_i16: [[[0; 4]; BUF_COLS4]; BUF_ROWS],
                a16: [[[0; 4]; BUF_COLS4]; BUF_ROWS],
            },
            SgrFltScratch {
                flt0: [[0; 64]; 64],
                flt1: [[0; 64]; 64],
            },
        ))
    }
}

std::thread_local! {
    static SGR_SCRATCH: RefCell<Box<(SgrScratch, SgrFltScratch)>> = RefCell::new(SgrScratch::new_boxed());
}

trait SgrSlot: Sized {
    fn from_i32(v: i32) -> Self;
}

impl SgrSlot for i32 {
    #[inline(always)]
    fn from_i32(v: i32) -> Self {
        v
    }
}

impl SgrSlot for MaybeUninit<i32> {
    #[inline(always)]
    fn from_i32(v: i32) -> Self {
        MaybeUninit::new(v)
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn load_s32x4(a: &[i32; 4]) -> int32x4_t {
    let v = vdupq_n_s32(a[0]);
    let v = vsetq_lane_s32::<1>(a[1], v);
    let v = vsetq_lane_s32::<2>(a[2], v);
    vsetq_lane_s32::<3>(a[3], v)
}

#[inline]
#[target_feature(enable = "neon")]
fn load_u32x4_from_i32(a: &[i32; 4]) -> uint32x4_t {
    vreinterpretq_u32_s32(load_s32x4(a))
}

#[inline]
#[target_feature(enable = "neon")]
fn load_u16x8_pair(pair: &[[u16; 4]; 2]) -> uint16x8_t {
    let a = &pair[0];
    let b = &pair[1];
    let v = vdupq_n_u16(a[0]);
    let v = vsetq_lane_u16::<1>(a[1], v);
    let v = vsetq_lane_u16::<2>(a[2], v);
    let v = vsetq_lane_u16::<3>(a[3], v);
    let v = vsetq_lane_u16::<4>(b[0], v);
    let v = vsetq_lane_u16::<5>(b[1], v);
    let v = vsetq_lane_u16::<6>(b[2], v);
    vsetq_lane_u16::<7>(b[3], v)
}

#[inline]
#[target_feature(enable = "neon")]
fn store_u16x8_pair(pair: &mut [[u16; 4]; 2], v: uint16x8_t) {
    let u = vreinterpretq_u64_u16(v);
    let lo = vgetq_lane_u64::<0>(u);
    let hi = vgetq_lane_u64::<1>(u);
    pair[0] = [lo as u16, (lo >> 16) as u16, (lo >> 32) as u16, (lo >> 48) as u16];
    pair[1] = [hi as u16, (hi >> 16) as u16, (hi >> 32) as u16, (hi >> 48) as u16];
}

#[inline]
#[target_feature(enable = "neon")]
fn store_s16x8_pair(pair: &mut [[i16; 4]; 2], v: int16x8_t) {
    let u = vreinterpretq_u64_s16(v);
    let lo = vgetq_lane_u64::<0>(u);
    let hi = vgetq_lane_u64::<1>(u);
    pair[0] = [lo as i16, (lo >> 16) as i16, (lo >> 32) as i16, (lo >> 48) as i16];
    pair[1] = [hi as i16, (hi >> 16) as i16, (hi >> 32) as i16, (hi >> 48) as i16];
}

#[inline]
#[target_feature(enable = "neon")]
fn store_s32x4(d: &mut [i32; 4], v: int32x4_t) {
    let u = vreinterpretq_u64_s32(v);
    let lo = vgetq_lane_u64::<0>(u);
    let hi = vgetq_lane_u64::<1>(u);
    d[0] = lo as i32;
    d[1] = (lo >> 32) as i32;
    d[2] = hi as i32;
    d[3] = (hi >> 32) as i32;
}

#[inline]
#[target_feature(enable = "neon")]
fn store_s32x8_uninit<T: SgrSlot>(d: &mut [T; 8], v0: int32x4_t, v1: int32x4_t) {
    let u0 = vreinterpretq_u64_s32(v0);
    let lo0 = vgetq_lane_u64::<0>(u0);
    let hi0 = vgetq_lane_u64::<1>(u0);
    let u1 = vreinterpretq_u64_s32(v1);
    let lo1 = vgetq_lane_u64::<0>(u1);
    let hi1 = vgetq_lane_u64::<1>(u1);
    d[0] = T::from_i32(lo0 as i32);
    d[1] = T::from_i32((lo0 >> 32) as i32);
    d[2] = T::from_i32(hi0 as i32);
    d[3] = T::from_i32((hi0 >> 32) as i32);
    d[4] = T::from_i32(lo1 as i32);
    d[5] = T::from_i32((lo1 >> 32) as i32);
    d[6] = T::from_i32(hi1 as i32);
    d[7] = T::from_i32((hi1 >> 32) as i32);
}

#[inline]
#[target_feature(enable = "neon")]
fn write_s32x8_tail_uninit<T: SgrSlot>(dst: &mut [T], v0: int32x4_t, v1: int32x4_t) {
    let u0 = vreinterpretq_u64_s32(v0);
    let lo0 = vgetq_lane_u64::<0>(u0);
    let hi0 = vgetq_lane_u64::<1>(u0);
    let u1 = vreinterpretq_u64_s32(v1);
    let lo1 = vgetq_lane_u64::<0>(u1);
    let hi1 = vgetq_lane_u64::<1>(u1);
    let both = [
        lo0 as i32,
        (lo0 >> 32) as i32,
        hi0 as i32,
        (hi0 >> 32) as i32,
        lo1 as i32,
        (lo1 >> 32) as i32,
        hi1 as i32,
        (hi1 >> 32) as i32,
    ];
    for (d, &v) in dst.iter_mut().zip(&both) {
        *d = T::from_i32(v);
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn store_u16x4(d: &mut [u16; 4], v: uint16x4_t) {
    let w = vget_lane_u64::<0>(vreinterpret_u64_u16(v));
    d[0] = w as u16;
    d[1] = (w >> 16) as u16;
    d[2] = (w >> 32) as u16;
    d[3] = (w >> 48) as u16;
}

#[inline]
#[target_feature(enable = "neon")]
fn store_u16x8(d: &mut [u16; 8], v: uint16x8_t) {
    *d = store_u16x8_to_array(v);
}

#[inline]
#[target_feature(enable = "neon")]
fn transpose_s16_4x4(a: [int16x4_t; 4]) -> [int16x4_t; 4] {
    let b0 = vtrn_s16(a[0], a[1]);
    let b1 = vtrn_s16(a[2], a[3]);
    let c0 = vtrn_s32(vreinterpret_s32_s16(b0.0), vreinterpret_s32_s16(b1.0));
    let c1 = vtrn_s32(vreinterpret_s32_s16(b0.1), vreinterpret_s32_s16(b1.1));
    [
        vreinterpret_s16_s32(c0.0),
        vreinterpret_s16_s32(c1.0),
        vreinterpret_s16_s32(c0.1),
        vreinterpret_s16_s32(c1.1),
    ]
}

#[inline]
#[target_feature(enable = "neon")]
fn transpose_s32_4x4(a: [int32x4_t; 4]) -> [int32x4_t; 4] {
    let b0 = vtrnq_s32(a[0], a[1]);
    let b1 = vtrnq_s32(a[2], a[3]);
    let c0_0 = vreinterpretq_s32_s64(vtrn1q_s64(
        vreinterpretq_s64_s32(b0.0),
        vreinterpretq_s64_s32(b1.0),
    ));
    let c0_1 = vreinterpretq_s32_s64(vtrn2q_s64(
        vreinterpretq_s64_s32(b0.0),
        vreinterpretq_s64_s32(b1.0),
    ));
    let c1_0 = vreinterpretq_s32_s64(vtrn1q_s64(
        vreinterpretq_s64_s32(b0.1),
        vreinterpretq_s64_s32(b1.1),
    ));
    let c1_1 = vreinterpretq_s32_s64(vtrn2q_s64(
        vreinterpretq_s64_s32(b0.1),
        vreinterpretq_s64_s32(b1.1),
    ));
    [c0_0, c1_0, c0_1, c1_1]
}

#[inline]
#[target_feature(enable = "neon")]
fn lookup_x_by_xplus1_u16x4(p: uint32x4_t) -> uint16x4_t {
    let u = vreinterpretq_u64_u32(p);
    let lo = vgetq_lane_u64::<0>(u);
    let hi = vgetq_lane_u64::<1>(u);
    let a0 = av1_x_by_xplus1[lo as u8 as usize] as u64;
    let a1 = av1_x_by_xplus1[(lo >> 32) as u8 as usize] as u64;
    let a2 = av1_x_by_xplus1[hi as u8 as usize] as u64;
    let a3 = av1_x_by_xplus1[(hi >> 32) as u8 as usize] as u64;
    vcreate_u16(a0 | (a1 << 16) | (a2 << 32) | (a3 << 48))
}

#[inline]
#[target_feature(enable = "neon")]
fn calc_ab_fast_step(
    mut s0: uint32x4_t,
    mut s1: uint32x4_t,
    mut s2: uint32x4_t,
    mut s3: uint32x4_t,
    mut s4: uint32x4_t,
    mut s5: uint32x4_t,
    mut s6: uint32x4_t,
    mut s7: uint32x4_t,
    sr4: int32x4_t,
    sr5: int32x4_t,
    sr6: int32x4_t,
    sr7: int32x4_t,
    const_n_val: uint32x4_t,
    s_vec: uint32x4_t,
    const_val: uint32x4_t,
    one_by_n_minus_1_vec: uint32x4_t,
    sgrproj_sgr: uint16x4_t,
) -> ([uint16x4_t; 4], [int32x4_t; 4]) {
    s0 = vmulq_u32(s0, const_n_val);
    s1 = vmulq_u32(s1, const_n_val);
    s2 = vmulq_u32(s2, const_n_val);
    s3 = vmulq_u32(s3, const_n_val);

    let mut q0 = vmulq_u32(s4, s4);
    let mut q1 = vmulq_u32(s5, s5);
    let mut q2 = vmulq_u32(s6, s6);
    let mut q3 = vmulq_u32(s7, s7);

    let mut p0 = vcleq_u32(q0, s0);
    let mut p1 = vcleq_u32(q1, s1);
    let mut p2 = vcleq_u32(q2, s2);
    let mut p3 = vcleq_u32(q3, s3);

    q0 = vsubq_u32(s0, q0);
    q1 = vsubq_u32(s1, q1);
    q2 = vsubq_u32(s2, q2);
    q3 = vsubq_u32(s3, q3);

    p0 = vandq_u32(p0, q0);
    p1 = vandq_u32(p1, q1);
    p2 = vandq_u32(p2, q2);
    p3 = vandq_u32(p3, q3);

    p0 = vmulq_u32(p0, s_vec);
    p1 = vmulq_u32(p1, s_vec);
    p2 = vmulq_u32(p2, s_vec);
    p3 = vmulq_u32(p3, s_vec);

    p0 = vrshrq_n_u32::<SGRPROJ_MTABLE_BITS>(p0);
    p1 = vrshrq_n_u32::<SGRPROJ_MTABLE_BITS>(p1);
    p2 = vrshrq_n_u32::<SGRPROJ_MTABLE_BITS>(p2);
    p3 = vrshrq_n_u32::<SGRPROJ_MTABLE_BITS>(p3);

    p0 = vminq_u32(p0, const_val);
    p1 = vminq_u32(p1, const_val);
    p2 = vminq_u32(p2, const_val);
    p3 = vminq_u32(p3, const_val);

    let d0 = lookup_x_by_xplus1_u16x4(p0);
    let d1 = lookup_x_by_xplus1_u16x4(p1);
    let d2 = lookup_x_by_xplus1_u16x4(p2);
    let d3 = lookup_x_by_xplus1_u16x4(p3);

    p0 = vsubl_u16(sgrproj_sgr, d0);
    p1 = vsubl_u16(sgrproj_sgr, d1);
    p2 = vsubl_u16(sgrproj_sgr, d2);
    p3 = vsubl_u16(sgrproj_sgr, d3);

    s4 = vmulq_u32(vreinterpretq_u32_s32(sr4), one_by_n_minus_1_vec);
    s5 = vmulq_u32(vreinterpretq_u32_s32(sr5), one_by_n_minus_1_vec);
    s6 = vmulq_u32(vreinterpretq_u32_s32(sr6), one_by_n_minus_1_vec);
    s7 = vmulq_u32(vreinterpretq_u32_s32(sr7), one_by_n_minus_1_vec);

    s4 = vmulq_u32(s4, p0);
    s5 = vmulq_u32(s5, p1);
    s6 = vmulq_u32(s6, p2);
    s7 = vmulq_u32(s7, p3);

    p0 = vrshrq_n_u32::<SGRPROJ_RECIP_BITS>(s4);
    p1 = vrshrq_n_u32::<SGRPROJ_RECIP_BITS>(s5);
    p2 = vrshrq_n_u32::<SGRPROJ_RECIP_BITS>(s6);
    p3 = vrshrq_n_u32::<SGRPROJ_RECIP_BITS>(s7);

    (
        [d0, d1, d2, d3],
        [
            vreinterpretq_s32_u32(p0),
            vreinterpretq_s32_u32(p1),
            vreinterpretq_s32_u32(p2),
            vreinterpretq_s32_u32(p3),
        ],
    )
}

#[inline]
#[target_feature(enable = "neon")]
fn calc_ab_full_row(
    mut s_lo: uint32x4_t,
    mut s_hi: uint32x4_t,
    s16: uint16x8_t,
    s16_shifted: uint16x8_t,
    const_n_val: uint32x4_t,
    s_vec: uint32x4_t,
    const_val: uint32x4_t,
    one_by_n_minus_1_vec: uint16x4_t,
    sgrproj_sgr: uint16x8_t,
) -> (uint16x8_t, int32x4_t, int32x4_t) {
    s_lo = vmulq_u32(s_lo, const_n_val);
    s_hi = vmulq_u32(s_hi, const_n_val);

    let d_lo = vget_low_u16(s16_shifted);
    let d_hi = vget_high_u16(s16_shifted);
    let q_lo = vmull_u16(d_lo, d_lo);
    let q_hi = vmull_u16(d_hi, d_hi);

    let mut p_lo = vandq_u32(vcleq_u32(q_lo, s_lo), vsubq_u32(s_lo, q_lo));
    let mut p_hi = vandq_u32(vcleq_u32(q_hi, s_hi), vsubq_u32(s_hi, q_hi));

    p_lo = vminq_u32(vrshrq_n_u32::<SGRPROJ_MTABLE_BITS>(vmulq_u32(p_lo, s_vec)), const_val);
    p_hi = vminq_u32(vrshrq_n_u32::<SGRPROJ_MTABLE_BITS>(vmulq_u32(p_hi, s_vec)), const_val);

    let a = vcombine_u16(lookup_x_by_xplus1_u16x4(p_lo), lookup_x_by_xplus1_u16x4(p_hi));
    let inv_a = vsubq_u16(sgrproj_sgr, a);

    let b_lo = vrshrq_n_u32::<SGRPROJ_RECIP_BITS>(vmulq_u32(
        vmull_u16(vget_low_u16(s16), one_by_n_minus_1_vec),
        vmovl_u16(vget_low_u16(inv_a)),
    ));
    let b_hi = vrshrq_n_u32::<SGRPROJ_RECIP_BITS>(vmulq_u32(
        vmull_u16(vget_high_u16(s16), one_by_n_minus_1_vec),
        vmovl_u16(vget_high_u16(inv_a)),
    ));
    (a, vreinterpretq_s32_u32(b_lo), vreinterpretq_s32_u32(b_hi))
}

#[inline]
#[target_feature(enable = "neon")]
fn boxsum2_square_sum_calc(
    t1: int16x4_t,
    t2: int16x4_t,
    t3: int16x4_t,
    t4: int16x4_t,
    t5: int16x4_t,
    t6: int16x4_t,
    t7: int16x4_t,
    t8: int16x4_t,
    t9: int16x4_t,
    t10: int16x4_t,
    t11: int16x4_t,
) -> [int32x4_t; 4] {
    let d1: int32x4_t = vmull_s16(t1, t1);
    let d2: int32x4_t = vmull_s16(t2, t2);
    let d3: int32x4_t = vmull_s16(t3, t3);
    let d4: int32x4_t = vmull_s16(t4, t4);
    let d5: int32x4_t = vmull_s16(t5, t5);
    let d6: int32x4_t = vmull_s16(t6, t6);
    let d7: int32x4_t = vmull_s16(t7, t7);
    let d8: int32x4_t = vmull_s16(t8, t8);
    let d9: int32x4_t = vmull_s16(t9, t9);
    let d10: int32x4_t = vmull_s16(t10, t10);
    let d11: int32x4_t = vmull_s16(t11, t11);

    let r12: int32x4_t = vaddq_s32(d1, d2);
    let r34: int32x4_t = vaddq_s32(d3, d4);
    let r67: int32x4_t = vaddq_s32(d6, d7);
    let r89: int32x4_t = vaddq_s32(d8, d9);
    let r1011: int32x4_t = vaddq_s32(d10, d11);
    let r345: int32x4_t = vaddq_s32(r34, d5);
    let r6789: int32x4_t = vaddq_s32(r67, r89);
    let r789: int32x4_t = vsubq_s32(r6789, d6);
    [
        vaddq_s32(r12, r345),
        vaddq_s32(r67, r345),
        vaddq_s32(d5, r6789),
        vaddq_s32(r789, r1011),
    ]
}

#[inline]
#[target_feature(enable = "neon")]
fn boxsum2(
    src: &[[[u16; 8]; DGD_COLS8]; DGD_ROWS],
    dst16: &mut [[[i16; 4]; BUF_COLS4]; BUF_ROWS],
    dst32: &mut [[[i32; 4]; BUF_COLS4]; BUF_ROWS],
    dst2: &mut [[[i32; 4]; BUF_COLS4]; BUF_ROWS],
    width: usize,
    height: usize,
) {
    debug_assert!(width > 2 * SGRPROJ_BORDER_HORZ as usize);
    debug_assert!(height > 2 * SGRPROJ_BORDER_VERT as usize);

    let w_blocks8 = (width + 7) >> 3;
    let h_blocks8 = (height + 7) >> 3;
    let w_blocks4 = (width + 3) >> 2;
    assert!(w_blocks8 <= DGD_COLS8 && h_blocks8 <= 9 && w_blocks4 <= 18);

    // Stage 1: vertical 5-row sum on every second row.
    for col8 in 0..w_blocks8 {
        let c0 = col8 << 1;
        let c1 = c0 + 1;
        for y_blk in 0..h_blocks8 {
            let sy = y_blk << 3;
            let dy = 2 + sy;
            let t1 = vreinterpretq_s16_u16(load_u16x8(&src[sy][col8]));
            let t2 = vreinterpretq_s16_u16(load_u16x8(&src[sy + 1][col8]));
            let t3 = vreinterpretq_s16_u16(load_u16x8(&src[sy + 2][col8]));
            let t4 = vreinterpretq_s16_u16(load_u16x8(&src[sy + 3][col8]));
            let t5 = vreinterpretq_s16_u16(load_u16x8(&src[sy + 4][col8]));
            let t6 = vreinterpretq_s16_u16(load_u16x8(&src[sy + 5][col8]));
            let t7 = vreinterpretq_s16_u16(load_u16x8(&src[sy + 6][col8]));
            let t8 = vreinterpretq_s16_u16(load_u16x8(&src[sy + 7][col8]));
            let t9 = vreinterpretq_s16_u16(load_u16x8(&src[sy + 8][col8]));
            let t10 = vreinterpretq_s16_u16(load_u16x8(&src[sy + 9][col8]));
            let t11 = vreinterpretq_s16_u16(load_u16x8(&src[sy + 10][col8]));

            let q12 = vaddq_s16(t1, t2);
            let q34 = vaddq_s16(t3, t4);
            let q67 = vaddq_s16(t6, t7);
            let q89 = vaddq_s16(t8, t9);
            let q1011 = vaddq_s16(t10, t11);
            let q345 = vaddq_s16(q34, t5);
            let q6789 = vaddq_s16(q67, q89);
            let q789 = vaddq_s16(q89, t7);
            let q12345 = vaddq_s16(q12, q345);
            let q34567 = vaddq_s16(q67, q345);
            let q56789 = vaddq_s16(t5, q6789);
            let q7891011 = vaddq_s16(q789, q1011);

            store_s16x8_pair(&mut dst16[dy].as_chunks_mut::<2>().0[col8], q12345);
            store_s16x8_pair(&mut dst16[dy + 2].as_chunks_mut::<2>().0[col8], q34567);
            store_s16x8_pair(&mut dst16[dy + 4].as_chunks_mut::<2>().0[col8], q56789);
            store_s16x8_pair(&mut dst16[dy + 6].as_chunks_mut::<2>().0[col8], q7891011);

            let r_lo = boxsum2_square_sum_calc(
                vget_low_s16(t1),
                vget_low_s16(t2),
                vget_low_s16(t3),
                vget_low_s16(t4),
                vget_low_s16(t5),
                vget_low_s16(t6),
                vget_low_s16(t7),
                vget_low_s16(t8),
                vget_low_s16(t9),
                vget_low_s16(t10),
                vget_low_s16(t11),
            );
            let r_hi = boxsum2_square_sum_calc(
                vget_high_s16(t1),
                vget_high_s16(t2),
                vget_high_s16(t3),
                vget_high_s16(t4),
                vget_high_s16(t5),
                vget_high_s16(t6),
                vget_high_s16(t7),
                vget_high_s16(t8),
                vget_high_s16(t9),
                vget_high_s16(t10),
                vget_high_s16(t11),
            );
            store_s32x4(&mut dst2[dy][c0], r_lo[0]);
            store_s32x4(&mut dst2[dy + 2][c0], r_lo[1]);
            store_s32x4(&mut dst2[dy + 4][c0], r_lo[2]);
            store_s32x4(&mut dst2[dy + 6][c0], r_lo[3]);
            store_s32x4(&mut dst2[dy][c1], r_hi[0]);
            store_s32x4(&mut dst2[dy + 2][c1], r_hi[1]);
            store_s32x4(&mut dst2[dy + 4][c1], r_hi[2]);
            store_s32x4(&mut dst2[dy + 6][c1], r_hi[3]);
        }
    }

    // Zero only the trailing 4-element chunk beyond Stage 1 read by Stage 2.
    let tail_c = w_blocks8 << 1;
    let row_end = 2 + (h_blocks8 << 3);
    for r in (2..row_end).step_by(2) {
        dst16[r][tail_c] = [0; 4];
        dst2[r][tail_c] = [0; 4];
    }

    // Stage 2: horizontal 5-column sum on every second row, written at col 0.
    for (s16_blk, (d32_blk, d2_blk)) in dst16[2..]
        .as_chunks::<8>()
        .0
        .iter()
        .take(h_blocks8)
        .zip(
            dst32[2..]
                .as_chunks_mut::<8>()
                .0
                .iter_mut()
                .zip(dst2[2..].as_chunks_mut::<8>().0.iter_mut()),
        )
    {
        let [mut s1, mut s2, mut s3, mut s4] = transpose_s16_4x4([
            load_s16x4(&s16_blk[0][0]),
            load_s16x4(&s16_blk[2][0]),
            load_s16x4(&s16_blk[4][0]),
            load_s16x4(&s16_blk[6][0]),
        ]);
        let [mut d1, mut d2, mut d3, mut d4] = transpose_s32_4x4([
            load_s32x4(&d2_blk[0][0]),
            load_s32x4(&d2_blk[2][0]),
            load_s32x4(&d2_blk[4][0]),
            load_s32x4(&d2_blk[6][0]),
        ]);

        for c in 0..w_blocks4 {
            let [s5, s6, s7, s8] = transpose_s16_4x4([
                load_s16x4(&s16_blk[0][c + 1]),
                load_s16x4(&s16_blk[2][c + 1]),
                load_s16x4(&s16_blk[4][c + 1]),
                load_s16x4(&s16_blk[6][c + 1]),
            ]);
            let [d5, d6, d7, d8] = transpose_s32_4x4([
                load_s32x4(&d2_blk[0][c + 1]),
                load_s32x4(&d2_blk[2][c + 1]),
                load_s32x4(&d2_blk[4][c + 1]),
                load_s32x4(&d2_blk[6][c + 1]),
            ]);

            let q23 = vaddl_s16(s2, s3);
            let q45 = vaddl_s16(s4, s5);
            let q67 = vaddl_s16(s6, s7);
            let q2345 = vaddq_s32(q23, q45);
            let q4567 = vaddq_s32(q45, q67);
            let q12345 = vaddq_s32(vmovl_s16(s1), q2345);
            let q23456 = vaddq_s32(q2345, vmovl_s16(s6));
            let q34567 = vaddq_s32(q4567, vmovl_s16(s3));
            let q45678 = vaddq_s32(q4567, vmovl_s16(s8));

            let q_tr = transpose_s32_4x4([q12345, q23456, q34567, q45678]);
            store_s32x4(&mut d32_blk[0][c], q_tr[0]);
            store_s32x4(&mut d32_blk[2][c], q_tr[1]);
            store_s32x4(&mut d32_blk[4][c], q_tr[2]);
            store_s32x4(&mut d32_blk[6][c], q_tr[3]);
            s1 = s5;
            s2 = s6;
            s3 = s7;
            s4 = s8;

            let r23 = vaddq_s32(d2, d3);
            let r45 = vaddq_s32(d4, d5);
            let r67 = vaddq_s32(d6, d7);
            let r2345 = vaddq_s32(r23, r45);
            let r4567 = vaddq_s32(r45, r67);
            let r12345 = vaddq_s32(d1, r2345);
            let r23456 = vaddq_s32(r2345, d6);
            let r34567 = vaddq_s32(r4567, d3);
            let r45678 = vaddq_s32(r4567, d8);

            let r_tr = transpose_s32_4x4([r12345, r23456, r34567, r45678]);
            store_s32x4(&mut d2_blk[0][c], r_tr[0]);
            store_s32x4(&mut d2_blk[2][c], r_tr[1]);
            store_s32x4(&mut d2_blk[4][c], r_tr[2]);
            store_s32x4(&mut d2_blk[6][c], r_tr[3]);
            d1 = d5;
            d2 = d6;
            d3 = d7;
            d4 = d8;
        }
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn calc_ab_internal_lbd(
    A: &[[[i32; 4]; BUF_COLS4]; BUF_ROWS],
    A16: &mut [[[u16; 4]; BUF_COLS4]; BUF_ROWS],
    B16: &[[[u16; 4]; BUF_COLS4]; BUF_ROWS],
    B: &mut [[[i32; 4]; BUF_COLS4]; BUF_ROWS],
    width: usize,
    height: usize,
    r: i32,
    s: i32,
) {
    let n: u32 = ((2 * r + 1) * (2 * r + 1)) as u32;
    let const_n_val = vdupq_n_u32(n);
    let sgrproj_sgr = vdupq_n_u16(SGRPROJ_SGR as u16);
    let one_by_n_minus_1_vec = vdup_n_u16(av1_one_by_x[(n - 1) as usize] as u16);
    let const_val = vdupq_n_u32(255);
    let s_vec = vdupq_n_u32(s as u32);

    let rows = (height + 3) & !3;
    let w_blocks8 = (width + 7) >> 3;
    assert!(rows <= BUF_ROWS - 2 && w_blocks8 <= BUF_COLS8);

    for ((a_row, b16_row), (a16_row, b_row)) in A[2..2 + rows]
        .iter()
        .zip(B16[2..2 + rows].iter())
        .zip(A16[2..2 + rows].iter_mut().zip(B[2..2 + rows].iter_mut()))
    {
        for (((a_pair, b16_pair), a16_pair), b_pair) in a_row
            .as_chunks::<2>()
            .0
            .iter()
            .zip(b16_row.as_chunks::<2>().0.iter())
            .zip(a16_row.as_chunks_mut::<2>().0.iter_mut())
            .zip(b_row.as_chunks_mut::<2>().0.iter_mut())
            .take(w_blocks8)
        {
            let s_lo = load_u32x4_from_i32(&a_pair[0]);
            let s_hi = load_u32x4_from_i32(&a_pair[1]);
            let s16 = load_u16x8_pair(b16_pair);
            let (a_out, b_lo, b_hi) = calc_ab_full_row(
                s_lo,
                s_hi,
                s16,
                s16,
                const_n_val,
                s_vec,
                const_val,
                one_by_n_minus_1_vec,
                sgrproj_sgr,
            );
            store_u16x8_pair(a16_pair, a_out);
            store_s32x4(&mut b_pair[0], b_lo);
            store_s32x4(&mut b_pair[1], b_hi);
        }
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn calc_ab_internal_hbd(
    A: &[[[i32; 4]; BUF_COLS4]; BUF_ROWS],
    A16: &mut [[[u16; 4]; BUF_COLS4]; BUF_ROWS],
    B16: &[[[u16; 4]; BUF_COLS4]; BUF_ROWS],
    B: &mut [[[i32; 4]; BUF_COLS4]; BUF_ROWS],
    width: usize,
    height: usize,
    bit_depth: i32,
    r: i32,
    s: i32,
) {
    let n: u32 = ((2 * r + 1) * (2 * r + 1)) as u32;
    let bd_min_2_vec = vdupq_n_s16(-(bit_depth - 8) as i16);
    let bd_min_1_vec = vdupq_n_s32(-((bit_depth - 8) << 1));
    let const_n_val = vdupq_n_u32(n);
    let sgrproj_sgr = vdupq_n_u16(SGRPROJ_SGR as u16);
    let one_by_n_minus_1_vec = vdup_n_u16(av1_one_by_x[(n - 1) as usize] as u16);
    let const_val = vdupq_n_u32(255);
    let s_vec = vdupq_n_u32(s as u32);

    let rows = (height + 3) & !3;
    let w_blocks8 = (width + 7) >> 3;
    assert!(rows <= BUF_ROWS - 2 && w_blocks8 <= BUF_COLS8);

    for ((a_row, b16_row), (a16_row, b_row)) in A[2..2 + rows]
        .iter()
        .zip(B16[2..2 + rows].iter())
        .zip(A16[2..2 + rows].iter_mut().zip(B[2..2 + rows].iter_mut()))
    {
        for (((a_pair, b16_pair), a16_pair), b_pair) in a_row
            .as_chunks::<2>()
            .0
            .iter()
            .zip(b16_row.as_chunks::<2>().0.iter())
            .zip(a16_row.as_chunks_mut::<2>().0.iter_mut())
            .zip(b_row.as_chunks_mut::<2>().0.iter_mut())
            .take(w_blocks8)
        {
            let s_lo = vrshlq_u32(load_u32x4_from_i32(&a_pair[0]), bd_min_1_vec);
            let s_hi = vrshlq_u32(load_u32x4_from_i32(&a_pair[1]), bd_min_1_vec);
            let s16 = load_u16x8_pair(b16_pair);
            let s16_shifted = vrshlq_u16(s16, bd_min_2_vec);
            let (a_out, b_lo, b_hi) = calc_ab_full_row(
                s_lo,
                s_hi,
                s16,
                s16_shifted,
                const_n_val,
                s_vec,
                const_val,
                one_by_n_minus_1_vec,
                sgrproj_sgr,
            );
            store_u16x8_pair(a16_pair, a_out);
            store_s32x4(&mut b_pair[0], b_lo);
            store_s32x4(&mut b_pair[1], b_hi);
        }
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn calc_ab_fast_internal_lbd(
    A: &[[[i32; 4]; BUF_COLS4]; BUF_ROWS],
    A16: &mut [[[u16; 4]; BUF_COLS4]; BUF_ROWS],
    B: &mut [[[i32; 4]; BUF_COLS4]; BUF_ROWS],
    width: usize,
    height: usize,
    r: i32,
    s: i32,
) {
    let n: u32 = ((2 * r + 1) * (2 * r + 1)) as u32;
    let const_n_val = vdupq_n_u32(n);
    let sgrproj_sgr = vdup_n_u16(SGRPROJ_SGR as u16);
    let one_by_n_minus_1_vec = vdupq_n_u32(av1_one_by_x[(n - 1) as usize] as u32);
    let const_val = vdupq_n_u32(255);
    let s_vec = vdupq_n_u32(s as u32);

    let h_blocks8 = (height + 7) >> 3;
    let w_blocks4 = (width + 3) >> 2;
    assert!(h_blocks8 <= (BUF_ROWS - 2) / 8 && w_blocks4 <= BUF_COLS4);

    for (a_blk, (a16_blk, b_blk)) in A[2..]
        .as_chunks::<8>()
        .0
        .iter()
        .take(h_blocks8)
        .zip(
            A16[2..]
                .as_chunks_mut::<8>()
                .0
                .iter_mut()
                .zip(B[2..].as_chunks_mut::<8>().0.iter_mut()),
        )
    {
        for c in 0..w_blocks4 {
            let sr0 = load_s32x4(&a_blk[0][c]);
            let sr1 = load_s32x4(&a_blk[2][c]);
            let sr2 = load_s32x4(&a_blk[4][c]);
            let sr3 = load_s32x4(&a_blk[6][c]);
            let sr4 = load_s32x4(&b_blk[0][c]);
            let sr5 = load_s32x4(&b_blk[2][c]);
            let sr6 = load_s32x4(&b_blk[4][c]);
            let sr7 = load_s32x4(&b_blk[6][c]);

            let (a_out, b_out) = calc_ab_fast_step(
                vreinterpretq_u32_s32(sr0),
                vreinterpretq_u32_s32(sr1),
                vreinterpretq_u32_s32(sr2),
                vreinterpretq_u32_s32(sr3),
                vreinterpretq_u32_s32(sr4),
                vreinterpretq_u32_s32(sr5),
                vreinterpretq_u32_s32(sr6),
                vreinterpretq_u32_s32(sr7),
                sr4,
                sr5,
                sr6,
                sr7,
                const_n_val,
                s_vec,
                const_val,
                one_by_n_minus_1_vec,
                sgrproj_sgr,
            );
            store_u16x4(&mut a16_blk[0][c], a_out[0]);
            store_u16x4(&mut a16_blk[2][c], a_out[1]);
            store_u16x4(&mut a16_blk[4][c], a_out[2]);
            store_u16x4(&mut a16_blk[6][c], a_out[3]);
            store_s32x4(&mut b_blk[0][c], b_out[0]);
            store_s32x4(&mut b_blk[2][c], b_out[1]);
            store_s32x4(&mut b_blk[4][c], b_out[2]);
            store_s32x4(&mut b_blk[6][c], b_out[3]);
        }
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn calc_ab_fast_internal_hbd(
    A: &[[[i32; 4]; BUF_COLS4]; BUF_ROWS],
    A16: &mut [[[u16; 4]; BUF_COLS4]; BUF_ROWS],
    B: &mut [[[i32; 4]; BUF_COLS4]; BUF_ROWS],
    width: usize,
    height: usize,
    bit_depth: i32,
    r: i32,
    s: i32,
) {
    let n: u32 = ((2 * r + 1) * (2 * r + 1)) as u32;
    let bd_min_2_vec = vdupq_n_s32(-(bit_depth - 8));
    let bd_min_1_vec = vdupq_n_s32(-((bit_depth - 8) << 1));
    let const_n_val = vdupq_n_u32(n);
    let sgrproj_sgr = vdup_n_u16(SGRPROJ_SGR as u16);
    let one_by_n_minus_1_vec = vdupq_n_u32(av1_one_by_x[(n - 1) as usize] as u32);
    let const_val = vdupq_n_u32(255);
    let s_vec = vdupq_n_u32(s as u32);

    let h_blocks8 = (height + 7) >> 3;
    let w_blocks4 = (width + 3) >> 2;
    assert!(h_blocks8 <= (BUF_ROWS - 2) / 8 && w_blocks4 <= BUF_COLS4);

    for (a_blk, (a16_blk, b_blk)) in A[2..]
        .as_chunks::<8>()
        .0
        .iter()
        .take(h_blocks8)
        .zip(
            A16[2..]
                .as_chunks_mut::<8>()
                .0
                .iter_mut()
                .zip(B[2..].as_chunks_mut::<8>().0.iter_mut()),
        )
    {
        for c in 0..w_blocks4 {
            let sr0 = load_s32x4(&a_blk[0][c]);
            let sr1 = load_s32x4(&a_blk[2][c]);
            let sr2 = load_s32x4(&a_blk[4][c]);
            let sr3 = load_s32x4(&a_blk[6][c]);
            let sr4 = load_s32x4(&b_blk[0][c]);
            let sr5 = load_s32x4(&b_blk[2][c]);
            let sr6 = load_s32x4(&b_blk[4][c]);
            let sr7 = load_s32x4(&b_blk[6][c]);

            let s0 = vrshlq_u32(vreinterpretq_u32_s32(sr0), bd_min_1_vec);
            let s1 = vrshlq_u32(vreinterpretq_u32_s32(sr1), bd_min_1_vec);
            let s2 = vrshlq_u32(vreinterpretq_u32_s32(sr2), bd_min_1_vec);
            let s3 = vrshlq_u32(vreinterpretq_u32_s32(sr3), bd_min_1_vec);
            let s4 = vrshlq_u32(vreinterpretq_u32_s32(sr4), bd_min_2_vec);
            let s5 = vrshlq_u32(vreinterpretq_u32_s32(sr5), bd_min_2_vec);
            let s6 = vrshlq_u32(vreinterpretq_u32_s32(sr6), bd_min_2_vec);
            let s7 = vrshlq_u32(vreinterpretq_u32_s32(sr7), bd_min_2_vec);

            let (a_out, b_out) = calc_ab_fast_step(
                s0,
                s1,
                s2,
                s3,
                s4,
                s5,
                s6,
                s7,
                sr4,
                sr5,
                sr6,
                sr7,
                const_n_val,
                s_vec,
                const_val,
                one_by_n_minus_1_vec,
                sgrproj_sgr,
            );
            store_u16x4(&mut a16_blk[0][c], a_out[0]);
            store_u16x4(&mut a16_blk[2][c], a_out[1]);
            store_u16x4(&mut a16_blk[4][c], a_out[2]);
            store_u16x4(&mut a16_blk[6][c], a_out[3]);
            store_s32x4(&mut b_blk[0][c], b_out[0]);
            store_s32x4(&mut b_blk[2][c], b_out[1]);
            store_s32x4(&mut b_blk[4][c], b_out[2]);
            store_s32x4(&mut b_blk[6][c], b_out[3]);
        }
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn boxsum1(
    src: &[[[u16; 8]; DGD_COLS8]; DGD_ROWS],
    dst1: &mut [[[u16; 4]; BUF_COLS4]; BUF_ROWS],
    dst2: &mut [[[i32; 4]; BUF_COLS4]; BUF_ROWS],
    width: usize,
    height: usize,
) {
    debug_assert!(width > 2 * SGRPROJ_BORDER_HORZ as usize);
    debug_assert!(height > 2 * SGRPROJ_BORDER_VERT as usize);

    let w_blocks8 = (width + 7) >> 3;
    let h_blocks4 = (height + 3) >> 2;
    let w_blocks4 = (width + 3) >> 2;
    assert!(w_blocks8 <= DGD_COLS8 && h_blocks4 <= (BUF_ROWS - 2) / 4 && w_blocks4 <= 18);

    // Stage 1: vertical 3-row sum starting at row 2.
    for col8 in 0..w_blocks8 {
        let s2 = vreinterpretq_s16_u16(load_u16x8(&src[1][col8]));
        let s3 = vreinterpretq_s16_u16(load_u16x8(&src[2][col8]));
        let mut s4 = vreinterpretq_s16_u16(load_u16x8(&src[3][col8]));

        let q23 = vaddq_s16(s2, s3);
        let mut q234 = vaddq_s16(q23, s4);
        let mut q34 = vaddq_s16(s3, s4);

        let r2_l = vmull_s16(vget_low_s16(s2), vget_low_s16(s2));
        let r3_l = vmull_s16(vget_low_s16(s3), vget_low_s16(s3));
        let mut r4_low = vmull_s16(vget_low_s16(s4), vget_low_s16(s4));
        let r23_l = vaddq_s32(r2_l, r3_l);
        let mut r234_low = vaddq_s32(r23_l, r4_low);
        let mut r34_low = vaddq_s32(r3_l, r4_low);

        let r2_h = vmull_s16(vget_high_s16(s2), vget_high_s16(s2));
        let r3_h = vmull_s16(vget_high_s16(s3), vget_high_s16(s3));
        let mut r4_high = vmull_s16(vget_high_s16(s4), vget_high_s16(s4));
        let r23_h = vaddq_s32(r2_h, r3_h);
        let mut r234_high = vaddq_s32(r23_h, r4_high);
        let mut r34_high = vaddq_s32(r3_h, r4_high);

        let c0 = col8 << 1;
        let c1 = c0 + 1;
        for (s_blk, (d1_blk, d2_blk)) in src[4..]
            .as_chunks::<4>()
            .0
            .iter()
            .take(h_blocks4)
            .zip(
                dst1[2..]
                    .as_chunks_mut::<4>()
                    .0
                    .iter_mut()
                    .zip(dst2[2..].as_chunks_mut::<4>().0.iter_mut()),
            )
        {
            let s5 = vreinterpretq_s16_u16(load_u16x8(&s_blk[0][col8]));
            let s6 = vreinterpretq_s16_u16(load_u16x8(&s_blk[1][col8]));
            let s7 = vreinterpretq_s16_u16(load_u16x8(&s_blk[2][col8]));
            let s8 = vreinterpretq_s16_u16(load_u16x8(&s_blk[3][col8]));

            let q345 = vaddq_s16(s5, q34);
            let q56 = vaddq_s16(s5, s6);
            let q456 = vaddq_s16(s4, q56);
            let q567 = vaddq_s16(s7, q56);
            let q78 = vaddq_s16(s7, s8);
            let q678 = vaddq_s16(s6, q78);

            store_u16x8_pair(
                &mut d1_blk[0].as_chunks_mut::<2>().0[col8],
                vreinterpretq_u16_s16(q234),
            );
            store_u16x8_pair(
                &mut d1_blk[1].as_chunks_mut::<2>().0[col8],
                vreinterpretq_u16_s16(q345),
            );
            store_u16x8_pair(
                &mut d1_blk[2].as_chunks_mut::<2>().0[col8],
                vreinterpretq_u16_s16(q456),
            );
            store_u16x8_pair(
                &mut d1_blk[3].as_chunks_mut::<2>().0[col8],
                vreinterpretq_u16_s16(q567),
            );

            s4 = s8;
            q34 = q78;
            q234 = q678;

            let r5 = vmull_s16(vget_low_s16(s5), vget_low_s16(s5));
            let r6 = vmull_s16(vget_low_s16(s6), vget_low_s16(s6));
            let r7 = vmull_s16(vget_low_s16(s7), vget_low_s16(s7));
            let r8 = vmull_s16(vget_low_s16(s8), vget_low_s16(s8));

            let r345 = vaddq_s32(r5, r34_low);
            let r56 = vaddq_s32(r5, r6);
            let r456 = vaddq_s32(r4_low, r56);
            let r567 = vaddq_s32(r7, r56);
            let r78 = vaddq_s32(r7, r8);
            let r678 = vaddq_s32(r6, r78);
            store_s32x4(&mut d2_blk[0][c0], r234_low);
            store_s32x4(&mut d2_blk[1][c0], r345);
            store_s32x4(&mut d2_blk[2][c0], r456);
            store_s32x4(&mut d2_blk[3][c0], r567);

            r4_low = r8;
            r34_low = r78;
            r234_low = r678;

            let r5 = vmull_s16(vget_high_s16(s5), vget_high_s16(s5));
            let r6 = vmull_s16(vget_high_s16(s6), vget_high_s16(s6));
            let r7 = vmull_s16(vget_high_s16(s7), vget_high_s16(s7));
            let r8 = vmull_s16(vget_high_s16(s8), vget_high_s16(s8));

            let r345 = vaddq_s32(r5, r34_high);
            let r56 = vaddq_s32(r5, r6);
            let r456 = vaddq_s32(r4_high, r56);
            let r567 = vaddq_s32(r7, r56);
            let r78 = vaddq_s32(r7, r8);
            let r678 = vaddq_s32(r6, r78);
            store_s32x4(&mut d2_blk[0][c1], r234_high);
            store_s32x4(&mut d2_blk[1][c1], r345);
            store_s32x4(&mut d2_blk[2][c1], r456);
            store_s32x4(&mut d2_blk[3][c1], r567);

            r4_high = r8;
            r34_high = r78;
            r234_high = r678;
        }
    }

    // Zero top 2 rows (read by Stage 2) and the trailing 4-element chunk only.
    let tail_c = w_blocks8 << 1;
    for r in 0..2 {
        dst1[r][..=tail_c].fill([0; 4]);
        dst2[r][..=tail_c].fill([0; 4]);
    }
    let row_end = (h_blocks4 << 2) + 2;
    for r in 2..row_end {
        dst1[r][tail_c] = [0; 4];
        dst2[r][tail_c] = [0; 4];
    }

    // Stage 2: horizontal 3-column sum in place on rows 0..4*h_blocks4, written at col 0.
    for (d1_blk, d2_blk) in dst1
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .zip(dst2.as_chunks_mut::<4>().0.iter_mut())
        .take(h_blocks4)
    {
        let [_d1, d2, d3, mut d4] = transpose_s16_4x4([
            vreinterpret_s16_u16(load_u16x4(&d1_blk[0][0])),
            vreinterpret_s16_u16(load_u16x4(&d1_blk[1][0])),
            vreinterpret_s16_u16(load_u16x4(&d1_blk[2][0])),
            vreinterpret_s16_u16(load_u16x4(&d1_blk[3][0])),
        ]);
        let [_r1, r2, r3, mut r4] = transpose_s32_4x4([
            load_s32x4(&d2_blk[0][0]),
            load_s32x4(&d2_blk[1][0]),
            load_s32x4(&d2_blk[2][0]),
            load_s32x4(&d2_blk[3][0]),
        ]);

        let q23 = vadd_s16(d2, d3);
        let mut q234 = vadd_s16(q23, d4);
        let mut q34 = vadd_s16(d3, d4);

        let r23 = vaddq_s32(r2, r3);
        let mut r234 = vaddq_s32(r23, r4);
        let mut r34 = vaddq_s32(r3, r4);

        for c in 0..w_blocks4 {
            let [d5, d6, d7, d8] = transpose_s16_4x4([
                vreinterpret_s16_u16(load_u16x4(&d1_blk[0][c + 1])),
                vreinterpret_s16_u16(load_u16x4(&d1_blk[1][c + 1])),
                vreinterpret_s16_u16(load_u16x4(&d1_blk[2][c + 1])),
                vreinterpret_s16_u16(load_u16x4(&d1_blk[3][c + 1])),
            ]);
            let [r5, r6, r7, r8] = transpose_s32_4x4([
                load_s32x4(&d2_blk[0][c + 1]),
                load_s32x4(&d2_blk[1][c + 1]),
                load_s32x4(&d2_blk[2][c + 1]),
                load_s32x4(&d2_blk[3][c + 1]),
            ]);

            let q345 = vadd_s16(d5, q34);
            let q56 = vadd_s16(d5, d6);
            let q456 = vadd_s16(d4, q56);
            let q567 = vadd_s16(d7, q56);
            let q78 = vadd_s16(d7, d8);
            let q678 = vadd_s16(d6, q78);
            let q_tr = transpose_s16_4x4([q234, q345, q456, q567]);
            store_u16x4(&mut d1_blk[0][c], vreinterpret_u16_s16(q_tr[0]));
            store_u16x4(&mut d1_blk[1][c], vreinterpret_u16_s16(q_tr[1]));
            store_u16x4(&mut d1_blk[2][c], vreinterpret_u16_s16(q_tr[2]));
            store_u16x4(&mut d1_blk[3][c], vreinterpret_u16_s16(q_tr[3]));

            d4 = d8;
            q34 = q78;
            q234 = q678;

            let r345 = vaddq_s32(r5, r34);
            let r56 = vaddq_s32(r5, r6);
            let r456 = vaddq_s32(r4, r56);
            let r567 = vaddq_s32(r7, r56);
            let r78 = vaddq_s32(r7, r8);
            let r678 = vaddq_s32(r6, r78);
            let r_tr = transpose_s32_4x4([r234, r345, r456, r567]);
            store_s32x4(&mut d2_blk[0][c], r_tr[0]);
            store_s32x4(&mut d2_blk[1][c], r_tr[1]);
            store_s32x4(&mut d2_blk[2][c], r_tr[2]);
            store_s32x4(&mut d2_blk[3][c], r_tr[3]);

            r4 = r8;
            r34 = r78;
            r234 = r678;
        }
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn cross_sum_inp_s32_vec(
    t0: int32x4_t,
    t1: int32x4_t,
    m0: int32x4_t,
    m1: int32x4_t,
    b0: int32x4_t,
    b1: int32x4_t,
) -> int32x4_t {
    let xt = vextq_s32::<1>(t0, t1);
    let xtr = vextq_s32::<2>(t0, t1);
    let x = vextq_s32::<1>(m0, m1);
    let xr = vextq_s32::<2>(m0, m1);
    let xb = vextq_s32::<1>(b0, b1);
    let xbr = vextq_s32::<2>(b0, b1);

    let fours = vaddq_s32(m0, vaddq_s32(xt, vaddq_s32(xr, vaddq_s32(xb, x))));
    let threes = vaddq_s32(t0, vaddq_s32(xtr, vaddq_s32(xbr, b0)));
    vsubq_s32(vshlq_n_s32::<2>(vaddq_s32(fours, threes)), threes)
}

#[inline]
#[target_feature(enable = "neon")]
fn cross_sum_inp_u16_vec(
    mut xtl: uint16x8_t,
    t_next: uint16x8_t,
    mut xl: uint16x8_t,
    m_next: uint16x8_t,
    mut xbl: uint16x8_t,
    b_next: uint16x8_t,
) -> (int32x4_t, int32x4_t) {
    let mut xt = vextq_u16::<1>(xtl, t_next);
    let xtr = vextq_u16::<2>(xtl, t_next);
    let x = vextq_u16::<1>(xl, m_next);
    let xr = vextq_u16::<2>(xl, m_next);
    let mut xb = vextq_u16::<1>(xbl, b_next);
    let xbr = vextq_u16::<2>(xbl, b_next);

    xb = vaddq_u16(xb, x);
    xt = vaddq_u16(xt, xr);
    xl = vaddq_u16(xl, xb);
    xl = vaddq_u16(xl, xt);

    let r0 = vshlq_n_u16::<2>(xl);

    xbl = vaddq_u16(xbl, xbr);
    xtl = vaddq_u16(xtl, xtr);
    xtl = vaddq_u16(xtl, xbl);

    let mut r1 = vshlq_n_u16::<2>(xtl);
    r1 = vsubq_u16(r1, xtl);

    let a0 = vreinterpretq_s32_u32(vaddq_u32(
        vmovl_u16(vget_low_u16(r0)),
        vmovl_u16(vget_low_u16(r1)),
    ));
    let a1 = vreinterpretq_s32_u32(vaddq_u32(
        vmovl_u16(vget_high_u16(r0)),
        vmovl_u16(vget_high_u16(r1)),
    ));
    (a0, a1)
}

#[inline]
#[target_feature(enable = "neon")]
fn cross_sum_fast_even_s32_vec(
    t0: int32x4_t,
    t1: int32x4_t,
    b0: int32x4_t,
    b1: int32x4_t,
) -> int32x4_t {
    let xt = vextq_s32::<1>(t0, t1);
    let xtr = vextq_s32::<2>(t0, t1);
    let xb = vextq_s32::<1>(b0, b1);
    let xbr = vextq_s32::<2>(b0, b1);

    let fives = vaddq_s32(t0, vaddq_s32(xtr, vaddq_s32(xbr, b0)));
    let sixes = vaddq_s32(xt, xb);
    let fives_plus_sixes = vaddq_s32(fives, sixes);

    vaddq_s32(
        vaddq_s32(vshlq_n_s32::<2>(fives_plus_sixes), fives_plus_sixes),
        sixes,
    )
}

#[inline]
#[target_feature(enable = "neon")]
fn cross_sum_fast_even_u16_vec(
    mut xtl: uint16x8_t,
    t_next: uint16x8_t,
    xbl: uint16x8_t,
    b_next: uint16x8_t,
) -> (int32x4_t, int32x4_t) {
    let xt = vextq_u16::<1>(xtl, t_next);
    let mut xtr = vextq_u16::<2>(xtl, t_next);
    let mut xb = vextq_u16::<1>(xbl, b_next);
    let mut xbr = vextq_u16::<2>(xbl, b_next);

    xbr = vaddq_u16(xbr, xbl);
    xtr = vaddq_u16(xtr, xtl);
    xbr = vaddq_u16(xbr, xtr);
    xtl = vshlq_n_u16::<2>(xbr);
    xbr = vaddq_u16(xtl, xbr);

    xb = vaddq_u16(xb, xt);
    let xb0 = vshlq_n_u16::<1>(xb);
    xb = vshlq_n_u16::<2>(xb);
    xb = vaddq_u16(xb, xb0);

    let a0 = vreinterpretq_s32_u32(vaddq_u32(
        vmovl_u16(vget_low_u16(xbr)),
        vmovl_u16(vget_low_u16(xb)),
    ));
    let a1 = vreinterpretq_s32_u32(vaddq_u32(
        vmovl_u16(vget_high_u16(xbr)),
        vmovl_u16(vget_high_u16(xb)),
    ));
    (a0, a1)
}

#[inline]
#[target_feature(enable = "neon")]
fn cross_sum_fast_odd_s32_vec(m0: int32x4_t, m1: int32x4_t) -> int32x4_t {
    let x = vextq_s32::<1>(m0, m1);
    let xr = vextq_s32::<2>(m0, m1);
    let fives = vaddq_s32(m0, xr);
    let sixes = x;
    let fives_plus_sixes = vaddq_s32(fives, sixes);

    vaddq_s32(
        vaddq_s32(vshlq_n_s32::<2>(fives_plus_sixes), fives_plus_sixes),
        sixes,
    )
}

#[inline]
#[target_feature(enable = "neon")]
fn cross_sum_fast_odd_u16_vec(mut xl: uint16x8_t, m_next: uint16x8_t) -> (int32x4_t, int32x4_t) {
    let mut x = vextq_u16::<1>(xl, m_next);
    let xr = vextq_u16::<2>(xl, m_next);
    xl = vaddq_u16(xl, xr);
    let mut x0 = vshlq_n_u16::<2>(xl);
    xl = vaddq_u16(xl, x0);

    x0 = vshlq_n_u16::<1>(x);
    x = vshlq_n_u16::<2>(x);
    x = vaddq_u16(x, x0);

    let a0 = vreinterpretq_s32_u32(vaddq_u32(
        vmovl_u16(vget_low_u16(xl)),
        vmovl_u16(vget_low_u16(x)),
    ));
    let a1 = vreinterpretq_s32_u32(vaddq_u32(
        vmovl_u16(vget_high_u16(xl)),
        vmovl_u16(vget_high_u16(x)),
    ));
    (a0, a1)
}

#[inline]
#[target_feature(enable = "neon")]
fn final_filter_fast_row<T: SgrSlot>(scratch: &SgrScratch, row: usize, dst_row: &mut [T]) {
    debug_assert!(SGRPROJ_SGR_BITS == 8);
    debug_assert!(SGRPROJ_RST_BITS == 4);
    let ab_row = SGRPROJ_BORDER_VERT as usize + row;
    let dgd_row = &scratch.dgd16[ab_row];
    let (dst8, dst_tail) = dst_row.as_chunks_mut::<8>();
    let n_full = dst8.len();
    assert!(n_full + usize::from(!dst_tail.is_empty()) <= 8);

    let mut d_cur = load_u16x8(&dgd_row[0]);
    if (row & 1) == 0 {
        let top_a = scratch.a16[ab_row - 1].as_chunks::<2>().0;
        let bot_a = scratch.a16[ab_row + 1].as_chunks::<2>().0;
        let top_b = &scratch.sum_i32[ab_row - 1];
        let bot_b = &scratch.sum_i32[ab_row + 1];

        let mut ta_cur = load_u16x8_pair(&top_a[0]);
        let mut ba_cur = load_u16x8_pair(&bot_a[0]);
        let mut tb0 = load_s32x4(&top_b[0]);
        let mut bb0 = load_s32x4(&bot_b[0]);

        for (c, dst_chunk) in dst8.iter_mut().enumerate() {
            let d_next = load_u16x8(&dgd_row[c + 1]);
            let s0 = vreinterpretq_s16_u16(vextq_u16::<3>(d_cur, d_next));
            d_cur = d_next;

            let ta_next = load_u16x8_pair(&top_a[c + 1]);
            let ba_next = load_u16x8_pair(&bot_a[c + 1]);
            let (mut a_res0, mut a_res1) =
                cross_sum_fast_even_u16_vec(ta_cur, ta_next, ba_cur, ba_next);
            ta_cur = ta_next;
            ba_cur = ba_next;

            a_res0 = vmulq_s32(vmovl_s16(vget_low_s16(s0)), a_res0);
            a_res1 = vmulq_s32(vmovl_s16(vget_high_s16(s0)), a_res1);

            let c2 = c << 1;
            let tb1 = load_s32x4(&top_b[c2 + 1]);
            let tb2 = load_s32x4(&top_b[c2 + 2]);
            let bb1 = load_s32x4(&bot_b[c2 + 1]);
            let bb2 = load_s32x4(&bot_b[c2 + 2]);
            let b_res0 = cross_sum_fast_even_s32_vec(tb0, tb1, bb0, bb1);
            let b_res1 = cross_sum_fast_even_s32_vec(tb1, tb2, bb1, bb2);
            tb0 = tb2;
            bb0 = bb2;

            a_res0 = vrshrq_n_s32::<{ SGRPROJ_SGR_BITS + NB_EVEN - SGRPROJ_RST_BITS }>(
                vaddq_s32(a_res0, b_res0),
            );
            a_res1 = vrshrq_n_s32::<{ SGRPROJ_SGR_BITS + NB_EVEN - SGRPROJ_RST_BITS }>(
                vaddq_s32(a_res1, b_res1),
            );
            store_s32x8_uninit(dst_chunk, a_res0, a_res1);
        }
        if !dst_tail.is_empty() {
            let c = n_full;
            let d_next = load_u16x8(&dgd_row[c + 1]);
            let s0 = vreinterpretq_s16_u16(vextq_u16::<3>(d_cur, d_next));
            let ta_next = load_u16x8_pair(&top_a[c + 1]);
            let ba_next = load_u16x8_pair(&bot_a[c + 1]);
            let (mut a_res0, mut a_res1) =
                cross_sum_fast_even_u16_vec(ta_cur, ta_next, ba_cur, ba_next);
            a_res0 = vmulq_s32(vmovl_s16(vget_low_s16(s0)), a_res0);
            a_res1 = vmulq_s32(vmovl_s16(vget_high_s16(s0)), a_res1);

            let c2 = c << 1;
            let tb1 = load_s32x4(&top_b[c2 + 1]);
            let tb2 = load_s32x4(&top_b[c2 + 2]);
            let bb1 = load_s32x4(&bot_b[c2 + 1]);
            let bb2 = load_s32x4(&bot_b[c2 + 2]);
            let b_res0 = cross_sum_fast_even_s32_vec(tb0, tb1, bb0, bb1);
            let b_res1 = cross_sum_fast_even_s32_vec(tb1, tb2, bb1, bb2);
            a_res0 = vrshrq_n_s32::<{ SGRPROJ_SGR_BITS + NB_EVEN - SGRPROJ_RST_BITS }>(
                vaddq_s32(a_res0, b_res0),
            );
            a_res1 = vrshrq_n_s32::<{ SGRPROJ_SGR_BITS + NB_EVEN - SGRPROJ_RST_BITS }>(
                vaddq_s32(a_res1, b_res1),
            );
            write_s32x8_tail_uninit(dst_tail, a_res0, a_res1);
        }
    } else {
        let mid_a = scratch.a16[ab_row].as_chunks::<2>().0;
        let mid_b = &scratch.sum_i32[ab_row];

        let mut ma_cur = load_u16x8_pair(&mid_a[0]);
        let mut mb0 = load_s32x4(&mid_b[0]);

        for (c, dst_chunk) in dst8.iter_mut().enumerate() {
            let d_next = load_u16x8(&dgd_row[c + 1]);
            let s0 = vreinterpretq_s16_u16(vextq_u16::<3>(d_cur, d_next));
            d_cur = d_next;

            let ma_next = load_u16x8_pair(&mid_a[c + 1]);
            let (mut a_res0, mut a_res1) = cross_sum_fast_odd_u16_vec(ma_cur, ma_next);
            ma_cur = ma_next;

            a_res0 = vmulq_s32(vmovl_s16(vget_low_s16(s0)), a_res0);
            a_res1 = vmulq_s32(vmovl_s16(vget_high_s16(s0)), a_res1);

            let c2 = c << 1;
            let mb1 = load_s32x4(&mid_b[c2 + 1]);
            let mb2 = load_s32x4(&mid_b[c2 + 2]);
            let b_res0 = cross_sum_fast_odd_s32_vec(mb0, mb1);
            let b_res1 = cross_sum_fast_odd_s32_vec(mb1, mb2);
            mb0 = mb2;

            a_res0 = vrshrq_n_s32::<{ SGRPROJ_SGR_BITS + NB_ODD - SGRPROJ_RST_BITS }>(
                vaddq_s32(a_res0, b_res0),
            );
            a_res1 = vrshrq_n_s32::<{ SGRPROJ_SGR_BITS + NB_ODD - SGRPROJ_RST_BITS }>(
                vaddq_s32(a_res1, b_res1),
            );
            store_s32x8_uninit(dst_chunk, a_res0, a_res1);
        }
        if !dst_tail.is_empty() {
            let c = n_full;
            let d_next = load_u16x8(&dgd_row[c + 1]);
            let s0 = vreinterpretq_s16_u16(vextq_u16::<3>(d_cur, d_next));
            let ma_next = load_u16x8_pair(&mid_a[c + 1]);
            let (mut a_res0, mut a_res1) = cross_sum_fast_odd_u16_vec(ma_cur, ma_next);
            a_res0 = vmulq_s32(vmovl_s16(vget_low_s16(s0)), a_res0);
            a_res1 = vmulq_s32(vmovl_s16(vget_high_s16(s0)), a_res1);

            let c2 = c << 1;
            let mb1 = load_s32x4(&mid_b[c2 + 1]);
            let mb2 = load_s32x4(&mid_b[c2 + 2]);
            let b_res0 = cross_sum_fast_odd_s32_vec(mb0, mb1);
            let b_res1 = cross_sum_fast_odd_s32_vec(mb1, mb2);
            a_res0 = vrshrq_n_s32::<{ SGRPROJ_SGR_BITS + NB_ODD - SGRPROJ_RST_BITS }>(
                vaddq_s32(a_res0, b_res0),
            );
            a_res1 = vrshrq_n_s32::<{ SGRPROJ_SGR_BITS + NB_ODD - SGRPROJ_RST_BITS }>(
                vaddq_s32(a_res1, b_res1),
            );
            write_s32x8_tail_uninit(dst_tail, a_res0, a_res1);
        }
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn final_filter_row<T: SgrSlot>(scratch: &SgrScratch, row: usize, dst_row: &mut [T]) {
    debug_assert!(SGRPROJ_SGR_BITS == 8);
    debug_assert!(SGRPROJ_RST_BITS == 4);
    let ab_row = SGRPROJ_BORDER_VERT as usize + row;
    let dgd_row = &scratch.dgd16[ab_row];
    let top_a = scratch.a16[ab_row - 1].as_chunks::<2>().0;
    let mid_a = scratch.a16[ab_row].as_chunks::<2>().0;
    let bot_a = scratch.a16[ab_row + 1].as_chunks::<2>().0;
    let top_b = &scratch.sum_i32[ab_row - 1];
    let mid_b = &scratch.sum_i32[ab_row];
    let bot_b = &scratch.sum_i32[ab_row + 1];

    let (dst8, dst_tail) = dst_row.as_chunks_mut::<8>();
    let n_full = dst8.len();
    assert!(n_full + usize::from(!dst_tail.is_empty()) <= 8);

    let mut d_cur = load_u16x8(&dgd_row[0]);
    let mut ta_cur = load_u16x8_pair(&top_a[0]);
    let mut ma_cur = load_u16x8_pair(&mid_a[0]);
    let mut ba_cur = load_u16x8_pair(&bot_a[0]);
    let mut tb0 = load_s32x4(&top_b[0]);
    let mut mb0 = load_s32x4(&mid_b[0]);
    let mut bb0 = load_s32x4(&bot_b[0]);

    for (c, dst_chunk) in dst8.iter_mut().enumerate() {
        let d_next = load_u16x8(&dgd_row[c + 1]);
        let s0 = vreinterpretq_s16_u16(vextq_u16::<3>(d_cur, d_next));
        d_cur = d_next;

        let ta_next = load_u16x8_pair(&top_a[c + 1]);
        let ma_next = load_u16x8_pair(&mid_a[c + 1]);
        let ba_next = load_u16x8_pair(&bot_a[c + 1]);
        let (mut a_res0, mut a_res1) =
            cross_sum_inp_u16_vec(ta_cur, ta_next, ma_cur, ma_next, ba_cur, ba_next);
        ta_cur = ta_next;
        ma_cur = ma_next;
        ba_cur = ba_next;

        a_res0 = vmulq_s32(vmovl_s16(vget_low_s16(s0)), a_res0);
        a_res1 = vmulq_s32(vmovl_s16(vget_high_s16(s0)), a_res1);

        let c2 = c << 1;
        let tb1 = load_s32x4(&top_b[c2 + 1]);
        let tb2 = load_s32x4(&top_b[c2 + 2]);
        let mb1 = load_s32x4(&mid_b[c2 + 1]);
        let mb2 = load_s32x4(&mid_b[c2 + 2]);
        let bb1 = load_s32x4(&bot_b[c2 + 1]);
        let bb2 = load_s32x4(&bot_b[c2 + 2]);
        let b_res0 = cross_sum_inp_s32_vec(tb0, tb1, mb0, mb1, bb0, bb1);
        let b_res1 = cross_sum_inp_s32_vec(tb1, tb2, mb1, mb2, bb1, bb2);
        tb0 = tb2;
        mb0 = mb2;
        bb0 = bb2;

        a_res0 = vrshrq_n_s32::<{ SGRPROJ_SGR_BITS + NB_EVEN - SGRPROJ_RST_BITS }>(
            vaddq_s32(a_res0, b_res0),
        );
        a_res1 = vrshrq_n_s32::<{ SGRPROJ_SGR_BITS + NB_EVEN - SGRPROJ_RST_BITS }>(
            vaddq_s32(a_res1, b_res1),
        );
        store_s32x8_uninit(dst_chunk, a_res0, a_res1);
    }
    if !dst_tail.is_empty() {
        let c = n_full;
        let d_next = load_u16x8(&dgd_row[c + 1]);
        let s0 = vreinterpretq_s16_u16(vextq_u16::<3>(d_cur, d_next));
        let ta_next = load_u16x8_pair(&top_a[c + 1]);
        let ma_next = load_u16x8_pair(&mid_a[c + 1]);
        let ba_next = load_u16x8_pair(&bot_a[c + 1]);
        let (mut a_res0, mut a_res1) =
            cross_sum_inp_u16_vec(ta_cur, ta_next, ma_cur, ma_next, ba_cur, ba_next);
        a_res0 = vmulq_s32(vmovl_s16(vget_low_s16(s0)), a_res0);
        a_res1 = vmulq_s32(vmovl_s16(vget_high_s16(s0)), a_res1);

        let c2 = c << 1;
        let tb1 = load_s32x4(&top_b[c2 + 1]);
        let tb2 = load_s32x4(&top_b[c2 + 2]);
        let mb1 = load_s32x4(&mid_b[c2 + 1]);
        let mb2 = load_s32x4(&mid_b[c2 + 2]);
        let bb1 = load_s32x4(&bot_b[c2 + 1]);
        let bb2 = load_s32x4(&bot_b[c2 + 2]);
        let b_res0 = cross_sum_inp_s32_vec(tb0, tb1, mb0, mb1, bb0, bb1);
        let b_res1 = cross_sum_inp_s32_vec(tb1, tb2, mb1, mb2, bb1, bb2);
        a_res0 = vrshrq_n_s32::<{ SGRPROJ_SGR_BITS + NB_EVEN - SGRPROJ_RST_BITS }>(
            vaddq_s32(a_res0, b_res0),
        );
        a_res1 = vrshrq_n_s32::<{ SGRPROJ_SGR_BITS + NB_EVEN - SGRPROJ_RST_BITS }>(
            vaddq_s32(a_res1, b_res1),
        );
        write_s32x8_tail_uninit(dst_tail, a_res0, a_res1);
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn restoration_fast_prepare(
    scratch: &mut SgrScratch,
    width: usize,
    height: usize,
    bit_depth: i32,
    params: &sgr_params_type,
) {
    let r = params.r[0];
    let width_ext = width + 2 * SGRPROJ_BORDER_HORZ as usize;
    let height_ext = height + 2 * SGRPROJ_BORDER_VERT as usize;

    debug_assert!(r <= MAX_RADIUS, "Need MAX_RADIUS >= r");
    debug_assert!(
        r <= SGRPROJ_BORDER_VERT - 1 && r <= SGRPROJ_BORDER_HORZ - 1,
        "Need SGRPROJ_BORDER_* >= r+1"
    );
    debug_assert!(r == 2);

    boxsum2(
        &scratch.dgd16,
        &mut scratch.tmp16_i16,
        &mut scratch.sum_i32,
        &mut scratch.square_sum,
        width_ext,
        height_ext,
    );

    if bit_depth > 8 {
        calc_ab_fast_internal_hbd(
            &scratch.square_sum,
            &mut scratch.a16,
            &mut scratch.sum_i32,
            width + 2,
            height + 2,
            bit_depth,
            r,
            params.s[0],
        );
    } else {
        calc_ab_fast_internal_lbd(
            &scratch.square_sum,
            &mut scratch.a16,
            &mut scratch.sum_i32,
            width + 2,
            height + 2,
            r,
            params.s[0],
        );
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn restoration_full_prepare(
    scratch: &mut SgrScratch,
    width: usize,
    height: usize,
    bit_depth: i32,
    params: &sgr_params_type,
) {
    let r = params.r[1];
    let width_ext = width + 2 * SGRPROJ_BORDER_HORZ as usize;
    let height_ext = height + 2 * SGRPROJ_BORDER_VERT as usize;

    debug_assert!(r <= MAX_RADIUS, "Need MAX_RADIUS >= r");
    debug_assert!(
        r <= SGRPROJ_BORDER_VERT - 1 && r <= SGRPROJ_BORDER_HORZ - 1,
        "Need SGRPROJ_BORDER_* >= r+1"
    );
    debug_assert!(r == 1);

    boxsum1(
        &scratch.dgd16,
        &mut scratch.sum_u16,
        &mut scratch.square_sum,
        width_ext,
        height_ext,
    );

    if bit_depth > 8 {
        calc_ab_internal_hbd(
            &scratch.square_sum,
            &mut scratch.a16,
            &scratch.sum_u16,
            &mut scratch.sum_i32,
            width + 2,
            height + 2,
            bit_depth,
            r,
            params.s[1],
        );
    } else {
        calc_ab_internal_lbd(
            &scratch.square_sum,
            &mut scratch.a16,
            &scratch.sum_u16,
            &mut scratch.sum_i32,
            width + 2,
            height + 2,
            r,
            params.s[1],
        );
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn copy_u8_to_u16_row(src: &[u8], dst: &mut [[u16; 8]; DGD_COLS8]) {
    let (src8, src_tail) = src.as_chunks::<8>();
    let n8 = src8.len();
    for (s, d) in src8.iter().zip(dst.iter_mut()) {
        store_u16x8(d, vmovl_u8(load_u8x8(s)));
    }
    if !src_tail.is_empty() {
        let mut tail = [0u16; 8];
        for (d, &s) in tail.iter_mut().zip(src_tail) {
            *d = u16::from(s);
        }
        dst[n8] = tail;
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn copy_u16_to_dgd_row(src: &[u16], dst: &mut [[u16; 8]; DGD_COLS8]) {
    let (src8, src_tail) = src.as_chunks::<8>();
    let n8 = src8.len();
    for (s, d) in src8.iter().zip(dst.iter_mut()) {
        *d = *s;
    }
    if !src_tail.is_empty() {
        let mut tail = [0u16; 8];
        for (d, &s) in tail.iter_mut().zip(src_tail) {
            *d = s;
        }
        dst[n8] = tail;
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn load_s32x8_tail(chunk: &[i32]) -> (int32x4_t, int32x4_t) {
    let mut tmp = [0i32; 8];
    for (d, &v) in tmp.iter_mut().zip(chunk) {
        *d = v;
    }
    (
        load_s32x4(&[tmp[0], tmp[1], tmp[2], tmp[3]]),
        load_s32x4(&[tmp[4], tmp[5], tmp[6], tmp[7]]),
    )
}

#[inline]
#[target_feature(enable = "neon")]
fn apply_sgr_combine_8_vecs(
    s0: int16x8_t,
    has_r0: bool,
    has_r1: bool,
    f0: (int32x4_t, int32x4_t),
    f1: (int32x4_t, int32x4_t),
    xq0_vec: int32x4_t,
    xq1_vec: int32x4_t,
    zero: int16x8_t,
) -> uint16x8_t {
    let u0 = vshll_n_s16::<SGRPROJ_RST_BITS>(vget_low_s16(s0));
    let u4 = vshll_n_s16::<SGRPROJ_RST_BITS>(vget_high_s16(s0));

    let mut v0 = vshlq_n_s32::<SGRPROJ_PRJ_BITS>(u0);
    let mut v4 = vshlq_n_s32::<SGRPROJ_PRJ_BITS>(u4);

    if has_r0 {
        v0 = vmlaq_s32(v0, xq0_vec, vsubq_s32(f0.0, u0));
        v4 = vmlaq_s32(v4, xq0_vec, vsubq_s32(f0.1, u4));
    }

    if has_r1 {
        v0 = vmlaq_s32(v0, xq1_vec, vsubq_s32(f1.0, u0));
        v4 = vmlaq_s32(v4, xq1_vec, vsubq_s32(f1.1, u4));
    }

    let d0 = vqrshrn_n_s32::<{ SGRPROJ_PRJ_BITS + SGRPROJ_RST_BITS }>(v0);
    let d4 = vqrshrn_n_s32::<{ SGRPROJ_PRJ_BITS + SGRPROJ_RST_BITS }>(v4);
    let r0 = vcombine_s16(d0, d4);
    vreinterpretq_u16_s16(vmaxq_s16(r0, zero))
}

#[inline]
#[target_feature(enable = "neon")]
fn apply_sgr_combine_row_u8(
    dgd_row: &[[u16; 8]; DGD_COLS8],
    flt0_row: &[i32],
    flt1_row: &[i32],
    dst_row: &mut [MaybeUninit<u8>],
    has_r0: bool,
    has_r1: bool,
    xq: [i32; 2],
) {
    let xq0_vec = vdupq_n_s32(xq[0]);
    let xq1_vec = vdupq_n_s32(xq[1]);
    let zero = vdupq_n_s16(0);
    let z32 = vdupq_n_s32(0);
    let (dst8, dst_tail) = dst_row.as_chunks_mut::<8>();
    let n_full = dst8.len();
    assert!(n_full + usize::from(!dst_tail.is_empty()) <= 8);

    let (f0_chunks, f0_tail) = flt0_row.as_chunks::<4>();
    let (f1_chunks, f1_tail) = flt1_row.as_chunks::<4>();
    let f0_pairs = f0_chunks.as_chunks::<2>().0;
    let f1_pairs = f1_chunks.as_chunks::<2>().0;

    let mut d_cur = load_u16x8(&dgd_row[0]);
    for (c, dst_chunk) in dst8.iter_mut().enumerate() {
        let d_next = load_u16x8(&dgd_row[c + 1]);
        let s0 = vreinterpretq_s16_u16(vextq_u16::<3>(d_cur, d_next));
        d_cur = d_next;

        let f0 = if has_r0 {
            (load_s32x4(&f0_pairs[c][0]), load_s32x4(&f0_pairs[c][1]))
        } else {
            (z32, z32)
        };
        let f1 = if has_r1 {
            (load_s32x4(&f1_pairs[c][0]), load_s32x4(&f1_pairs[c][1]))
        } else {
            (z32, z32)
        };
        let r4 = apply_sgr_combine_8_vecs(s0, has_r0, has_r1, f0, f1, xq0_vec, xq1_vec, zero);
        store_u8x8_uninit(dst_chunk, vqmovn_u16(r4));
    }
    if !dst_tail.is_empty() {
        let d_next = load_u16x8(&dgd_row[n_full + 1]);
        let s0 = vreinterpretq_s16_u16(vextq_u16::<3>(d_cur, d_next));
        let off = n_full << 3;
        let f0 = if has_r0 { load_s32x8_tail(&flt0_row[off..]) } else { (z32, z32) };
        let f1 = if has_r1 { load_s32x8_tail(&flt1_row[off..]) } else { (z32, z32) };
        let _ = (f0_tail, f1_tail);
        let r4 = apply_sgr_combine_8_vecs(s0, has_r0, has_r1, f0, f1, xq0_vec, xq1_vec, zero);
        let bytes = vget_lane_u64::<0>(vreinterpret_u64_u8(vqmovn_u16(r4))).to_ne_bytes();
        for (d, &b) in dst_tail.iter_mut().zip(&bytes) {
            d.write(b);
        }
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn apply_sgr_combine_row_u16(
    dgd_row: &[[u16; 8]; DGD_COLS8],
    flt0_row: &[i32],
    flt1_row: &[i32],
    dst_row: &mut [MaybeUninit<u16>],
    has_r0: bool,
    has_r1: bool,
    xq: [i32; 2],
    bit_depth: i32,
) {
    let xq0_vec = vdupq_n_s32(xq[0]);
    let xq1_vec = vdupq_n_s32(xq[1]);
    let zero = vdupq_n_s16(0);
    let z32 = vdupq_n_s32(0);
    let max = vdupq_n_u16(((1 << bit_depth) - 1) as u16);
    let (dst8, dst_tail) = dst_row.as_chunks_mut::<8>();
    let n_full = dst8.len();
    assert!(n_full + usize::from(!dst_tail.is_empty()) <= 8);

    let f0_pairs = flt0_row.as_chunks::<4>().0.as_chunks::<2>().0;
    let f1_pairs = flt1_row.as_chunks::<4>().0.as_chunks::<2>().0;

    let mut d_cur = load_u16x8(&dgd_row[0]);
    for (c, dst_chunk) in dst8.iter_mut().enumerate() {
        let d_next = load_u16x8(&dgd_row[c + 1]);
        let s0 = vreinterpretq_s16_u16(vextq_u16::<3>(d_cur, d_next));
        d_cur = d_next;

        let f0 = if has_r0 {
            (load_s32x4(&f0_pairs[c][0]), load_s32x4(&f0_pairs[c][1]))
        } else {
            (z32, z32)
        };
        let f1 = if has_r1 {
            (load_s32x4(&f1_pairs[c][0]), load_s32x4(&f1_pairs[c][1]))
        } else {
            (z32, z32)
        };
        let mut r4 = apply_sgr_combine_8_vecs(s0, has_r0, has_r1, f0, f1, xq0_vec, xq1_vec, zero);
        r4 = vminq_u16(r4, max);
        let arr = store_u16x8_to_array(r4);
        for i in 0..8 {
            dst_chunk[i].write(arr[i]);
        }
    }
    if !dst_tail.is_empty() {
        let d_next = load_u16x8(&dgd_row[n_full + 1]);
        let s0 = vreinterpretq_s16_u16(vextq_u16::<3>(d_cur, d_next));
        let off = n_full << 3;
        let f0 = if has_r0 { load_s32x8_tail(&flt0_row[off..]) } else { (z32, z32) };
        let f1 = if has_r1 { load_s32x8_tail(&flt1_row[off..]) } else { (z32, z32) };
        let mut r4 = apply_sgr_combine_8_vecs(s0, has_r0, has_r1, f0, f1, xq0_vec, xq1_vec, zero);
        r4 = vminq_u16(r4, max);
        let arr = store_u16x8_to_array(r4);
        for (d, &v) in dst_tail.iter_mut().zip(&arr) {
            d.write(v);
        }
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn load_dgd16_u8_slice(
    src: &[u8],
    sr0: usize,
    stride: isize,
    width: usize,
    height: usize,
    dgd16: &mut [[[u16; 8]; DGD_COLS8]; DGD_ROWS],
) {
    let (w_ext, h_ext) = (width + 2 * SGRPROJ_BORDER_HORZ as usize, height + 2 * SGRPROJ_BORDER_VERT as usize);
    let w_blocks8 = (w_ext + 7) >> 3;
    for row in 0..h_ext {
        let off = strided_row_off(sr0, row, stride);
        copy_u8_to_u16_row(&src[off..off + w_ext], &mut dgd16[row]);
    }
    let zero_end = (h_ext + 11).min(DGD_ROWS);
    for row in h_ext..zero_end {
        dgd16[row][..w_blocks8].fill([0; 8]);
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn load_dgd16_u16_slice(
    src: &[u16],
    sr0: usize,
    stride: isize,
    width: usize,
    height: usize,
    dgd16: &mut [[[u16; 8]; DGD_COLS8]; DGD_ROWS],
) {
    let (w_ext, h_ext) = (width + 2 * SGRPROJ_BORDER_HORZ as usize, height + 2 * SGRPROJ_BORDER_VERT as usize);
    let w_blocks8 = (w_ext + 7) >> 3;
    for row in 0..h_ext {
        let off = strided_row_off(sr0, row, stride);
        copy_u16_to_dgd_row(&src[off..off + w_ext], &mut dgd16[row]);
    }
    let zero_end = (h_ext + 11).min(DGD_ROWS);
    for row in h_ext..zero_end {
        dgd16[row][..w_blocks8].fill([0; 8]);
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn selfguided_restoration_run(
    scratch: &mut SgrScratch,
    w: usize,
    h: usize,
    bit_depth: i32,
    params: &sgr_params_type,
    mut flt0: Option<(&mut [MaybeUninit<i32>], usize, isize)>,
    mut flt1: Option<(&mut [MaybeUninit<i32>], usize, isize)>,
) {
    if let Some((f0, r0, fs)) = flt0.as_mut() {
        restoration_fast_prepare(scratch, w, h, bit_depth, params);
        for row in 0..h {
            let off = strided_row_off(*r0, row, *fs);
            final_filter_fast_row(scratch, row, &mut f0[off..off + w]);
        }
    }
    if let Some((f1, r1, fs)) = flt1.as_mut() {
        restoration_full_prepare(scratch, w, h, bit_depth, params);
        for row in 0..h {
            let off = strided_row_off(*r1, row, *fs);
            final_filter_row(scratch, row, &mut f1[off..off + w]);
        }
    }
}

// SAFETY: caller guarantees `width <= 64` and `height <= 64`, `dat8` (encoded
// with `CONVERT_TO_BYTEPTR` and `u16`-aligned when `highbd != 0`) has `height`
// initialized rows of `width` pixels at stride `stride` (positive or negative)
// plus a 3-pixel readable border on all four sides, `sgr_params_idx` is in
// `0..16`, and `flt0` (when `params.r[0] > 0`) and `flt1` (when
// `params.r[1] > 0`) are `i32`-aligned, non-overlapping buffers (disjoint from
// each other and `dat8`) each with `height` writable (possibly uninitialized)
// rows of `width` `i32`s at stride `flt_stride`.
pub unsafe extern "C-unwind" fn av1_selfguided_restoration_neon(
    dat8: *const u8,
    width: i32,
    height: i32,
    stride: i32,
    flt0: *mut i32,
    flt1: *mut i32,
    flt_stride: i32,
    sgr_params_idx: i32,
    bit_depth: i32,
    highbd: i32,
) -> i32 {
    if width <= 0 || height <= 0 { return 0; }
    let (w, h, s, fs, params) = (width as usize, height as usize, stride as isize, flt_stride as isize, &av1_sgr_params[sgr_params_idx as usize]);
    let (so, sr0, slen) = strided_slice_bounds(h + 6, s, w + 6);
    let (fo, fr0, flen) = strided_slice_bounds(h, fs, w);
    let b_off = -3 * s - 3 + so;
    SGR_SCRATCH.with(|cell| {
        let (scratch, _) = &mut **cell.borrow_mut();
        if highbd != 0 { load_dgd16_u16_slice(core::slice::from_raw_parts(CONVERT_TO_SHORTPTR(dat8).offset(b_off), slen), sr0, s, w, h, &mut scratch.dgd16); }
        else { load_dgd16_u8_slice(core::slice::from_raw_parts(dat8.offset(b_off), slen), sr0, s, w, h, &mut scratch.dgd16); }
        let f0 = (params.r[0] > 0).then(|| (core::slice::from_raw_parts_mut(flt0.offset(fo).cast(), flen), fr0, fs));
        let f1 = (params.r[1] > 0).then(|| (core::slice::from_raw_parts_mut(flt1.offset(fo).cast(), flen), fr0, fs));
        selfguided_restoration_run(scratch, w, h, bit_depth, params, f0, f1);
    });
    0
}

#[inline]
#[target_feature(enable = "neon")]
fn apply_sgr_prepare_flts(
    scratch: &mut SgrScratch,
    flts: &mut SgrFltScratch,
    w: usize,
    h: usize,
    bit_depth: i32,
    params: &sgr_params_type,
) {
    if params.r[0] > 0 {
        restoration_fast_prepare(scratch, w, h, bit_depth, params);
        for row in 0..h {
            final_filter_fast_row(scratch, row, &mut flts.flt0[row][..w]);
        }
    }
    if params.r[1] > 0 {
        restoration_full_prepare(scratch, w, h, bit_depth, params);
        for row in 0..h {
            final_filter_row(scratch, row, &mut flts.flt1[row][..w]);
        }
    }
}

#[inline]
#[target_feature(enable = "neon")]
#[allow(clippy::too_many_arguments)]
fn apply_sgr_combine_u8_slice(
    scratch: &SgrScratch,
    flts: &SgrFltScratch,
    dst: &mut [MaybeUninit<u8>],
    dr0: usize,
    ds: isize,
    w: usize,
    h: usize,
    params: &sgr_params_type,
    xq: [i32; 2],
) {
    let (has_r0, has_r1) = (params.r[0] > 0, params.r[1] > 0);
    for row in 0..h {
        let off = strided_row_off(dr0, row, ds);
        apply_sgr_combine_row_u8(
            &scratch.dgd16[SGRPROJ_BORDER_VERT as usize + row],
            if has_r0 { &flts.flt0[row][..w] } else { &[] },
            if has_r1 { &flts.flt1[row][..w] } else { &[] },
            &mut dst[off..off + w],
            has_r0,
            has_r1,
            xq,
        );
    }
}

#[inline]
#[target_feature(enable = "neon")]
#[allow(clippy::too_many_arguments)]
fn apply_sgr_combine_u16_slice(
    scratch: &SgrScratch,
    flts: &SgrFltScratch,
    dst: &mut [MaybeUninit<u16>],
    dr0: usize,
    ds: isize,
    w: usize,
    h: usize,
    params: &sgr_params_type,
    xq: [i32; 2],
    bit_depth: i32,
) {
    let (has_r0, has_r1) = (params.r[0] > 0, params.r[1] > 0);
    for row in 0..h {
        let off = strided_row_off(dr0, row, ds);
        apply_sgr_combine_row_u16(
            &scratch.dgd16[SGRPROJ_BORDER_VERT as usize + row],
            if has_r0 { &flts.flt0[row][..w] } else { &[] },
            if has_r1 { &flts.flt1[row][..w] } else { &[] },
            &mut dst[off..off + w],
            has_r0,
            has_r1,
            xq,
            bit_depth,
        );
    }
}

// SAFETY: caller guarantees `width <= 64` and `height <= 64`, `dat8` and
// `dst8` (encoded with `CONVERT_TO_BYTEPTR` and `u16`-aligned when
// `highbd != 0`, and allowed to alias because `dat8` is copied into the
// thread-local scratch buffer before `dst8` is written) cover `width x height`
// pixels at `stride` / `dst_stride` (positive or negative) with a 3-pixel
// readable border on `dat8`, `eps` is in `0..16`, `xqd` is `i32`-aligned and
// points to 2 readable `i32`s.
pub unsafe extern "C-unwind" fn av1_apply_selfguided_restoration_neon(
    dat8: *const u8,
    width: i32,
    height: i32,
    stride: i32,
    eps: i32,
    xqd: *const i32,
    dst8: *mut u8,
    dst_stride: i32,
    _tmpbuf: *mut i32,
    bit_depth: i32,
    highbd: i32,
) -> i32 {
    if width <= 0 || height <= 0 { return 0; }
    let (w, h, s, ds, params) = (width as usize, height as usize, stride as isize, dst_stride as isize, &av1_sgr_params[eps as usize]);
    let mut xq = [0i32; 2];
    av1_decode_xq(xqd, xq.as_mut_ptr(), params as *const _);
    let ((so, sr0, slen), (doff, dr0, dlen)) = (strided_slice_bounds(h + 6, s, w + 6), strided_slice_bounds(h, ds, w));
    let b_off = -3 * s - 3 + so;
    SGR_SCRATCH.with(|cell| {
        let (scratch, flts) = &mut **cell.borrow_mut();
        if highbd != 0 { load_dgd16_u16_slice(core::slice::from_raw_parts(CONVERT_TO_SHORTPTR(dat8).offset(b_off), slen), sr0, s, w, h, &mut scratch.dgd16); }
        else { load_dgd16_u8_slice(core::slice::from_raw_parts(dat8.offset(b_off), slen), sr0, s, w, h, &mut scratch.dgd16); }
        apply_sgr_prepare_flts(scratch, flts, w, h, bit_depth, params);
        if highbd != 0 { apply_sgr_combine_u16_slice(scratch, flts, core::slice::from_raw_parts_mut(CONVERT_TO_SHORTPTR(dst8).offset(doff).cast(), dlen), dr0, ds, w, h, params, xq, bit_depth); }
        else { apply_sgr_combine_u8_slice(scratch, flts, core::slice::from_raw_parts_mut(dst8.offset(doff).cast(), dlen), dr0, ds, w, h, params, xq); }
    });
    0
}
