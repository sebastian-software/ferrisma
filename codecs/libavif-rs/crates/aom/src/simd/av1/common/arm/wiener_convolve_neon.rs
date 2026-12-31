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

// Translated by hand from upstream/aom/av1/common/arm/wiener_convolve_neon.c
// (ADR 0056). Intrinsic sequences, helper structure, and names follow the
// original.
#![allow(non_snake_case, non_upper_case_globals, unused_assignments, unused_mut)]
#![allow(unused_variables, dead_code, clippy::all)]

use crate::types::WienerConvolveParams;
use core::arch::aarch64::*;
use core::mem::MaybeUninit;
use std::cell::RefCell;

use crate::simd::aom_dsp__arm__mem_neon::{
    st_u8x8_uninit_at, strided_row_off, strided_slice_bounds,
};
use crate::simd::av1__common__arm__highbd_reconintra_neon::{load_u16x8, store_u16x8_to_array};
use crate::simd::av1__common__arm__reconintra_neon::load_u8x8;

// aom_dsp/aom_filter.h
const FILTER_BITS: i32 = 7;
// av1/common/convolve.h
const WIENER_ROUND0_BITS: i32 = 3;
// av1/common/enums.h
pub(crate) const MAX_SB_SIZE: usize = 128;
// av1/common/restoration.h
const WIENER_WIN: i32 = 7;
const WIENER_WIN_REDUCED: i32 = WIENER_WIN - 2;
pub(crate) const WIENER_IM_ROWS: usize = MAX_SB_SIZE + WIENER_WIN as usize - 1;
pub(crate) const WIENER_IM_COLS8: usize = MAX_SB_SIZE / 8;

#[repr(C, align(16))]
pub(crate) struct WienerImBuf(pub(crate) [[[u16; 8]; WIENER_IM_COLS8]; WIENER_IM_ROWS]);

std::thread_local! {
    static WIENER_IM_SCRATCH: RefCell<Box<WienerImBuf>> = RefCell::new(
        Box::new(WienerImBuf([[[0u16; 8]; WIENER_IM_COLS8]; WIENER_IM_ROWS]))
    );
}

#[inline(always)]
pub(crate) fn with_wiener_im_buf<R>(f: impl FnOnce(&mut WienerImBuf) -> R) -> R {
    WIENER_IM_SCRATCH.with_borrow_mut(|buf| f(buf))
}

#[inline]
#[target_feature(enable = "neon")]
pub(crate) fn load_wiener_filter_s16x4(filter: &[i16; 8]) -> int16x4_t {
    let packed = (filter[0] as u16 as u64)
        | ((filter[1] as u16 as u64) << 16)
        | ((filter[2] as u16 as u64) << 32)
        | ((filter[3] as u16 as u64) << 48);
    // Add 128 to tap 3. (Needed for rounding.)
    vadd_s16(vreinterpret_s16_u64(vdup_n_u64(packed)), vreinterpret_s16_u64(vdup_n_u64(128u64 << 48)))
}

#[inline]
#[target_feature(enable = "neon")]
pub(crate) fn load_im_s16x8(block: &[u16; 8]) -> int16x8_t {
    vreinterpretq_s16_u16(load_u16x8(block))
}

#[inline]
#[target_feature(enable = "neon")]
fn wiener_convolve5_8_2d_h(
    t0: uint8x8_t,
    t1: uint8x8_t,
    t2: uint8x8_t,
    t3: uint8x8_t,
    t4: uint8x8_t,
    x_filter: int16x4_t,
    round_vec: int32x4_t,
    im_max_val: uint16x8_t,
) -> uint16x8_t {
    // Since the Wiener filter is symmetric about the middle tap (tap 2) add
    // mirrored source elements before multiplying filter coefficients.
    let s04: int16x8_t = vreinterpretq_s16_u16(vaddl_u8(t0, t4));
    let s13: int16x8_t = vreinterpretq_s16_u16(vaddl_u8(t1, t3));
    let s2: int16x8_t = vreinterpretq_s16_u16(vmovl_u8(t2));

    // x_filter[0] = 0. (5-tap filters are 0-padded to 7 taps.)
    let mut sum_lo: int32x4_t = vmlal_lane_s16::<1>(round_vec, vget_low_s16(s04), x_filter);
    sum_lo = vmlal_lane_s16::<2>(sum_lo, vget_low_s16(s13), x_filter);
    sum_lo = vmlal_lane_s16::<3>(sum_lo, vget_low_s16(s2), x_filter);

    let mut sum_hi: int32x4_t = vmlal_lane_s16::<1>(round_vec, vget_high_s16(s04), x_filter);
    sum_hi = vmlal_lane_s16::<2>(sum_hi, vget_high_s16(s13), x_filter);
    sum_hi = vmlal_lane_s16::<3>(sum_hi, vget_high_s16(s2), x_filter);

    let res: uint16x8_t = vcombine_u16(
        vqrshrun_n_s32::<WIENER_ROUND0_BITS>(sum_lo),
        vqrshrun_n_s32::<WIENER_ROUND0_BITS>(sum_hi),
    );

    vminq_u16(res, im_max_val)
}

#[inline]
#[target_feature(enable = "neon")]
fn convolve_add_src_horiz_5tap_row_neon(
    src_row: &[u8],
    dst_row: &mut [[u16; 8]],
    x_filter: int16x4_t,
    round_vec: int32x4_t,
    im_max_val: uint16x8_t,
) {
    let n = dst_row.len();
    let (chunks, tail) = src_row.as_chunks::<8>();
    if n == 0 || chunks.len() < n {
        return;
    }
    let mut cur = load_u8x8(&chunks[0]);
    for (d, next_chunk) in dst_row[..n - 1].iter_mut().zip(&chunks[1..n]) {
        let next = load_u8x8(next_chunk);
        let d0 = wiener_convolve5_8_2d_h(
            cur,
            vext_u8::<1>(cur, next),
            vext_u8::<2>(cur, next),
            vext_u8::<3>(cur, next),
            vext_u8::<4>(cur, next),
            x_filter,
            round_vec,
            im_max_val,
        );
        *d = store_u16x8_to_array(d0);
        cur = next;
    }
    if let [t0, t1, t2, t3, ..] = *tail {
        let next = vreinterpret_u8_u32(vdup_n_u32(u32::from_ne_bytes([t0, t1, t2, t3])));
        let d0 = wiener_convolve5_8_2d_h(
            cur,
            vext_u8::<1>(cur, next),
            vext_u8::<2>(cur, next),
            vext_u8::<3>(cur, next),
            vext_u8::<4>(cur, next),
            x_filter,
            round_vec,
            im_max_val,
        );
        dst_row[n - 1] = store_u16x8_to_array(d0);
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn wiener_convolve7_8_2d_h(
    t0: uint8x8_t,
    t1: uint8x8_t,
    t2: uint8x8_t,
    t3: uint8x8_t,
    t4: uint8x8_t,
    t5: uint8x8_t,
    t6: uint8x8_t,
    x_filter: int16x4_t,
    round_vec: int32x4_t,
    im_max_val: uint16x8_t,
) -> uint16x8_t {
    // Since the Wiener filter is symmetric about the middle tap (tap 3) add
    // mirrored source elements before multiplying by filter coefficients.
    let s06: int16x8_t = vreinterpretq_s16_u16(vaddl_u8(t0, t6));
    let s15: int16x8_t = vreinterpretq_s16_u16(vaddl_u8(t1, t5));
    let s24: int16x8_t = vreinterpretq_s16_u16(vaddl_u8(t2, t4));
    let s3: int16x8_t = vreinterpretq_s16_u16(vmovl_u8(t3));

    let mut sum_lo: int32x4_t = vmlal_lane_s16::<0>(round_vec, vget_low_s16(s06), x_filter);
    sum_lo = vmlal_lane_s16::<1>(sum_lo, vget_low_s16(s15), x_filter);
    sum_lo = vmlal_lane_s16::<2>(sum_lo, vget_low_s16(s24), x_filter);
    sum_lo = vmlal_lane_s16::<3>(sum_lo, vget_low_s16(s3), x_filter);

    let mut sum_hi: int32x4_t = vmlal_lane_s16::<0>(round_vec, vget_high_s16(s06), x_filter);
    sum_hi = vmlal_lane_s16::<1>(sum_hi, vget_high_s16(s15), x_filter);
    sum_hi = vmlal_lane_s16::<2>(sum_hi, vget_high_s16(s24), x_filter);
    sum_hi = vmlal_lane_s16::<3>(sum_hi, vget_high_s16(s3), x_filter);

    let res: uint16x8_t = vcombine_u16(
        vqrshrun_n_s32::<WIENER_ROUND0_BITS>(sum_lo),
        vqrshrun_n_s32::<WIENER_ROUND0_BITS>(sum_hi),
    );

    vminq_u16(res, im_max_val)
}

#[inline]
#[target_feature(enable = "neon")]
fn convolve_add_src_horiz_7tap_row_neon(
    src_row: &[u8],
    dst_row: &mut [[u16; 8]],
    x_filter: int16x4_t,
    round_vec: int32x4_t,
    im_max_val: uint16x8_t,
) {
    let n = dst_row.len();
    let (chunks, tail) = src_row.as_chunks::<8>();
    if n == 0 || chunks.len() < n {
        return;
    }
    let mut cur = load_u8x8(&chunks[0]);
    for (d, next_chunk) in dst_row[..n - 1].iter_mut().zip(&chunks[1..n]) {
        let next = load_u8x8(next_chunk);
        let d0 = wiener_convolve7_8_2d_h(
            cur,
            vext_u8::<1>(cur, next),
            vext_u8::<2>(cur, next),
            vext_u8::<3>(cur, next),
            vext_u8::<4>(cur, next),
            vext_u8::<5>(cur, next),
            vext_u8::<6>(cur, next),
            x_filter,
            round_vec,
            im_max_val,
        );
        *d = store_u16x8_to_array(d0);
        cur = next;
    }
    if let [t0, t1, t2, t3, t4, t5, ..] = *tail {
        let next = load_u8x8(&[t0, t1, t2, t3, t4, t5, 0, 0]);
        let d0 = wiener_convolve7_8_2d_h(
            cur,
            vext_u8::<1>(cur, next),
            vext_u8::<2>(cur, next),
            vext_u8::<3>(cur, next),
            vext_u8::<4>(cur, next),
            vext_u8::<5>(cur, next),
            vext_u8::<6>(cur, next),
            x_filter,
            round_vec,
            im_max_val,
        );
        dst_row[n - 1] = store_u16x8_to_array(d0);
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn wiener_convolve5_8_2d_v(
    s0: int16x8_t,
    s1: int16x8_t,
    s2: int16x8_t,
    s3: int16x8_t,
    s4: int16x8_t,
    y_filter: int16x4_t,
    round_vec: int32x4_t,
) -> uint8x8_t {
    // Since the Wiener filter is symmetric about the middle tap (tap 2) add
    // mirrored source elements before multiplying by filter coefficients.
    let s04: int16x8_t = vaddq_s16(s0, s4);
    let s13: int16x8_t = vaddq_s16(s1, s3);

    let mut sum_lo: int32x4_t = vmlal_lane_s16::<1>(round_vec, vget_low_s16(s04), y_filter);
    sum_lo = vmlal_lane_s16::<2>(sum_lo, vget_low_s16(s13), y_filter);
    sum_lo = vmlal_lane_s16::<3>(sum_lo, vget_low_s16(s2), y_filter);

    let mut sum_hi: int32x4_t = vmlal_lane_s16::<1>(round_vec, vget_high_s16(s04), y_filter);
    sum_hi = vmlal_lane_s16::<2>(sum_hi, vget_high_s16(s13), y_filter);
    sum_hi = vmlal_lane_s16::<3>(sum_hi, vget_high_s16(s2), y_filter);

    let res_lo: int16x4_t = vshrn_n_s32::<{ 2 * FILTER_BITS - WIENER_ROUND0_BITS }>(sum_lo);
    let res_hi: int16x4_t = vshrn_n_s32::<{ 2 * FILTER_BITS - WIENER_ROUND0_BITS }>(sum_hi);

    vqmovun_s16(vcombine_s16(res_lo, res_hi))
}

#[inline]
#[target_feature(enable = "neon")]
fn wiener_convolve7_8_2d_v(
    s0: int16x8_t,
    s1: int16x8_t,
    s2: int16x8_t,
    s3: int16x8_t,
    s4: int16x8_t,
    s5: int16x8_t,
    s6: int16x8_t,
    y_filter: int16x4_t,
    round_vec: int32x4_t,
) -> uint8x8_t {
    // Since the Wiener filter is symmetric about the middle tap (tap 3) add
    // mirrored source elements before multiplying by filter coefficients.
    let s06: int16x8_t = vaddq_s16(s0, s6);
    let s15: int16x8_t = vaddq_s16(s1, s5);
    let s24: int16x8_t = vaddq_s16(s2, s4);

    let mut sum_lo: int32x4_t = vmlal_lane_s16::<0>(round_vec, vget_low_s16(s06), y_filter);
    sum_lo = vmlal_lane_s16::<1>(sum_lo, vget_low_s16(s15), y_filter);
    sum_lo = vmlal_lane_s16::<2>(sum_lo, vget_low_s16(s24), y_filter);
    sum_lo = vmlal_lane_s16::<3>(sum_lo, vget_low_s16(s3), y_filter);

    let mut sum_hi: int32x4_t = vmlal_lane_s16::<0>(round_vec, vget_high_s16(s06), y_filter);
    sum_hi = vmlal_lane_s16::<1>(sum_hi, vget_high_s16(s15), y_filter);
    sum_hi = vmlal_lane_s16::<2>(sum_hi, vget_high_s16(s24), y_filter);
    sum_hi = vmlal_lane_s16::<3>(sum_hi, vget_high_s16(s3), y_filter);

    let res_lo: int16x4_t = vshrn_n_s32::<{ 2 * FILTER_BITS - WIENER_ROUND0_BITS }>(sum_lo);
    let res_hi: int16x4_t = vshrn_n_s32::<{ 2 * FILTER_BITS - WIENER_ROUND0_BITS }>(sum_hi);

    vqmovun_s16(vcombine_s16(res_lo, res_hi))
}

pub(crate) struct WienerVert5State(pub(crate) [int16x8_t; 4]);
pub(crate) struct WienerVert7State(pub(crate) [int16x8_t; 6]);

#[inline]
#[target_feature(enable = "neon")]
pub(crate) fn wiener_vert_5tap_init(
    im: &[[[u16; 8]; WIENER_IM_COLS8]; WIENER_IM_ROWS],
    col: usize,
) -> WienerVert5State {
    let c = col & (WIENER_IM_COLS8 - 1);
    WienerVert5State([
        load_im_s16x8(&im[0][c]),
        load_im_s16x8(&im[1][c]),
        load_im_s16x8(&im[2][c]),
        load_im_s16x8(&im[3][c]),
    ])
}

#[inline]
#[target_feature(enable = "neon")]
pub(crate) fn wiener_vert_7tap_init(
    im: &[[[u16; 8]; WIENER_IM_COLS8]; WIENER_IM_ROWS],
    col: usize,
) -> WienerVert7State {
    let c = col & (WIENER_IM_COLS8 - 1);
    WienerVert7State([
        load_im_s16x8(&im[0][c]),
        load_im_s16x8(&im[1][c]),
        load_im_s16x8(&im[2][c]),
        load_im_s16x8(&im[3][c]),
        load_im_s16x8(&im[4][c]),
        load_im_s16x8(&im[5][c]),
    ])
}

#[inline]
#[target_feature(enable = "neon")]
fn wiener_vert_5tap_step4_neon(
    st: &mut WienerVert5State,
    rows: &[[[u16; 8]; WIENER_IM_COLS8]; 4],
    col: usize,
    y_filter: int16x4_t,
    round_vec: int32x4_t,
) -> [uint8x8_t; 4] {
    let c = col & (WIENER_IM_COLS8 - 1);
    let [s0, s1, s2, s3] = st.0;
    let s4 = load_im_s16x8(&rows[0][c]);
    let s5 = load_im_s16x8(&rows[1][c]);
    let s6 = load_im_s16x8(&rows[2][c]);
    let s7 = load_im_s16x8(&rows[3][c]);
    st.0 = [s4, s5, s6, s7];
    [
        wiener_convolve5_8_2d_v(s0, s1, s2, s3, s4, y_filter, round_vec),
        wiener_convolve5_8_2d_v(s1, s2, s3, s4, s5, y_filter, round_vec),
        wiener_convolve5_8_2d_v(s2, s3, s4, s5, s6, y_filter, round_vec),
        wiener_convolve5_8_2d_v(s3, s4, s5, s6, s7, y_filter, round_vec),
    ]
}

#[inline]
#[target_feature(enable = "neon")]
fn wiener_vert_5tap_step1_neon(
    st: &mut WienerVert5State,
    row: &[[u16; 8]; WIENER_IM_COLS8],
    col: usize,
    y_filter: int16x4_t,
    round_vec: int32x4_t,
) -> uint8x8_t {
    let c = col & (WIENER_IM_COLS8 - 1);
    let [s0, s1, s2, s3] = st.0;
    let s4 = load_im_s16x8(&row[c]);
    st.0 = [s1, s2, s3, s4];
    wiener_convolve5_8_2d_v(s0, s1, s2, s3, s4, y_filter, round_vec)
}

#[inline]
#[target_feature(enable = "neon")]
fn wiener_vert_7tap_step4_neon(
    st: &mut WienerVert7State,
    rows: &[[[u16; 8]; WIENER_IM_COLS8]; 4],
    col: usize,
    y_filter: int16x4_t,
    round_vec: int32x4_t,
) -> [uint8x8_t; 4] {
    let c = col & (WIENER_IM_COLS8 - 1);
    let [s0, s1, s2, s3, s4, s5] = st.0;
    let s6 = load_im_s16x8(&rows[0][c]);
    let s7 = load_im_s16x8(&rows[1][c]);
    let s8 = load_im_s16x8(&rows[2][c]);
    let s9 = load_im_s16x8(&rows[3][c]);
    st.0 = [s4, s5, s6, s7, s8, s9];
    [
        wiener_convolve7_8_2d_v(s0, s1, s2, s3, s4, s5, s6, y_filter, round_vec),
        wiener_convolve7_8_2d_v(s1, s2, s3, s4, s5, s6, s7, y_filter, round_vec),
        wiener_convolve7_8_2d_v(s2, s3, s4, s5, s6, s7, s8, y_filter, round_vec),
        wiener_convolve7_8_2d_v(s3, s4, s5, s6, s7, s8, s9, y_filter, round_vec),
    ]
}

#[inline]
#[target_feature(enable = "neon")]
fn wiener_vert_7tap_step1_neon(
    st: &mut WienerVert7State,
    row: &[[u16; 8]; WIENER_IM_COLS8],
    col: usize,
    y_filter: int16x4_t,
    round_vec: int32x4_t,
) -> uint8x8_t {
    let c = col & (WIENER_IM_COLS8 - 1);
    let [s0, s1, s2, s3, s4, s5] = st.0;
    let s6 = load_im_s16x8(&row[c]);
    st.0 = [s1, s2, s3, s4, s5, s6];
    wiener_convolve7_8_2d_v(s0, s1, s2, s3, s4, s5, s6, y_filter, round_vec)
}

struct WienerSetup {
    x_taps: i32,
    y_taps: i32,
    x_filter: int16x4_t,
    y_filter: int16x4_t,
    im_max_val: uint16x8_t,
    horiz_round: int32x4_t,
    vert_round: int32x4_t,
}

#[inline]
#[target_feature(enable = "neon")]
fn wiener_lbd_setup(x_flt: &[i16; 8], y_flt: &[i16; 8]) -> WienerSetup {
    let bd = 8;
    WienerSetup {
        x_taps: get_wiener_filter_taps(x_flt),
        y_taps: get_wiener_filter_taps(y_flt),
        x_filter: load_wiener_filter_s16x4(x_flt),
        y_filter: load_wiener_filter_s16x4(y_flt),
        im_max_val: vdupq_n_u16(((1 << (bd + 1 + FILTER_BITS - WIENER_ROUND0_BITS)) - 1) as u16),
        horiz_round: vdupq_n_s32(1 << (bd + FILTER_BITS - 1)),
        vert_round: vdupq_n_s32(
            (1 << (2 * FILTER_BITS - WIENER_ROUND0_BITS - 1))
                - (1 << (bd + (2 * FILTER_BITS - WIENER_ROUND0_BITS) - 1)),
        ),
    }
}

#[inline(always)]
pub(crate) fn get_wiener_filter_taps(filter: &[i16; 8]) -> i32 {
    debug_assert!(filter[7] == 0);
    if filter[0] == 0 && filter[6] == 0 {
        return WIENER_WIN_REDUCED;
    }
    WIENER_WIN
}

#[inline]
#[target_feature(enable = "neon")]
fn wiener_lbd_horiz_pass(
    im: &mut [[[u16; 8]; WIENER_IM_COLS8]; WIENER_IM_ROWS],
    src: &[u8],
    sr0: usize,
    src_stride: isize,
    src_row_w: usize,
    im_h: usize,
    cols8: usize,
    s: &WienerSetup,
) {
    let is_5h = s.x_taps == WIENER_WIN_REDUCED;
    for (row, dst_row) in im[..im_h].iter_mut().enumerate() {
        let roff = strided_row_off(sr0, row, src_stride);
        let src_row = &src[roff..roff + src_row_w];
        if is_5h {
            convolve_add_src_horiz_5tap_row_neon(src_row, &mut dst_row[..cols8], s.x_filter, s.horiz_round, s.im_max_val);
        } else {
            convolve_add_src_horiz_7tap_row_neon(src_row, &mut dst_row[..cols8], s.x_filter, s.horiz_round, s.im_max_val);
        }
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn wiener_lbd_vert_pass(
    im: &[[[u16; 8]; WIENER_IM_COLS8]; WIENER_IM_ROWS],
    dst: &mut [MaybeUninit<u8>],
    dr0: usize,
    dst_stride: isize,
    hu: usize,
    cols8: usize,
    s: &WienerSetup,
) {
    if s.y_taps == WIENER_WIN_REDUCED {
        let (rows4, rows1) = im[4..4 + hu].as_chunks::<4>();
        for col in 0..cols8 {
            let mut st = wiener_vert_5tap_init(im, col);
            let mut r = 0usize;
            for r4 in rows4 {
                let o = wiener_vert_5tap_step4_neon(&mut st, r4, col, s.y_filter, s.vert_round);
                for (k, &v) in o.iter().enumerate() {
                    st_u8x8_uninit_at(dst, strided_row_off(dr0, r + k, dst_stride) + (col << 3), v);
                }
                r += 4;
            }
            for r1 in rows1 {
                let v = wiener_vert_5tap_step1_neon(&mut st, r1, col, s.y_filter, s.vert_round);
                st_u8x8_uninit_at(dst, strided_row_off(dr0, r, dst_stride) + (col << 3), v);
                r += 1;
            }
        }
    } else {
        let (rows4, rows1) = im[6..6 + hu].as_chunks::<4>();
        for col in 0..cols8 {
            let mut st = wiener_vert_7tap_init(im, col);
            let mut r = 0usize;
            for r4 in rows4 {
                let o = wiener_vert_7tap_step4_neon(&mut st, r4, col, s.y_filter, s.vert_round);
                for (k, &v) in o.iter().enumerate() {
                    st_u8x8_uninit_at(dst, strided_row_off(dr0, r + k, dst_stride) + (col << 3), v);
                }
                r += 4;
            }
            for r1 in rows1 {
                let v = wiener_vert_7tap_step1_neon(&mut st, r1, col, s.y_filter, s.vert_round);
                st_u8x8_uninit_at(dst, strided_row_off(dr0, r, dst_stride) + (col << 3), v);
                r += 1;
            }
        }
    }
}

// Wiener filter 2D
// Apply horizontal filter and store in a temporary buffer. When applying
// vertical filter, overwrite the original pixel values.
//
// SAFETY: caller guarantees `w` is a positive multiple of 8 with `w <= 128`,
// `0 < h <= 128`, `x_filter` and `y_filter` each point to 8 readable `i16`
// taps with tap 7 zero, `conv_params` is a readable `WienerConvolveParams`,
// `src` has `(h + y_taps - 1)` readable initialized rows of `(w + x_taps - 1)`
// `u8` pixels starting at `src.offset(-(x_taps / 2) - (y_taps / 2) * src_stride)`
// with stride `src_stride`, and `dst` has `h` writable (possibly uninitialized)
// rows of `w` `u8` pixels at stride `dst_stride` (`src` and `dst` may alias
// because the horizontal pass reads all of `src` into the disjoint thread-local
// scratch buffer before the vertical pass writes `dst`).
pub unsafe extern "C-unwind" fn av1_wiener_convolve_add_src_neon(
    src: *const u8,
    src_stride: isize,
    dst: *mut u8,
    dst_stride: isize,
    x_filter: *const i16,
    _x_step_q4: i32,
    y_filter: *const i16,
    _y_step_q4: i32,
    w: i32,
    h: i32,
    _conv_params: *const WienerConvolveParams,
) {
    let s = wiener_lbd_setup(&*x_filter.cast(), &*y_filter.cast());
    let (wu, hu, cols8) = (w as usize, h as usize, (w as usize) >> 3);
    let (im_h, src_w) = ((h + s.y_taps - 1) as usize, wu + (s.x_taps - 1) as usize);
    let (so, sr0, slen) = strided_slice_bounds(im_h, src_stride, src_w);
    let (doff, dr0, dlen) = strided_slice_bounds(hu, dst_stride, wu);
    let src_ptr = src.offset(-(s.x_taps as isize / 2) - (s.y_taps as isize / 2) * src_stride + so);
    with_wiener_im_buf(|im| {
        wiener_lbd_horiz_pass(&mut im.0, core::slice::from_raw_parts(src_ptr, slen), sr0, src_stride, src_w, im_h, cols8, &s);
        wiener_lbd_vert_pass(&im.0, core::slice::from_raw_parts_mut(dst.offset(doff).cast(), dlen), dr0, dst_stride, hu, cols8, &s);
    });
}
