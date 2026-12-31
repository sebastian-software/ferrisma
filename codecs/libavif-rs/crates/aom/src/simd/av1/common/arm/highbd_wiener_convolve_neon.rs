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

// Translated by hand from
// upstream/aom/av1/common/arm/highbd_wiener_convolve_neon.c (ADR 0056).
// Intrinsic sequences, helper structure, and names follow the original. The
// function-generating C macros become macro_rules! that receive the generated
// function names explicitly.
#![allow(non_snake_case, non_upper_case_globals, unused_assignments, unused_mut)]
#![allow(unused_variables, dead_code, clippy::all)]

use crate::aom_ports::mem::CONVERT_TO_SHORTPTR;
use crate::types::WienerConvolveParams;
use core::arch::aarch64::*;
use core::mem::MaybeUninit;

use crate::simd::aom_dsp__arm__mem_neon::{
    st_u16x8_uninit_at, strided_row_off, strided_slice_bounds,
};
use crate::simd::av1__common__arm__cfl_neon::load_u16x4;
use crate::simd::av1__common__arm__highbd_reconintra_neon::store_u16x8_to_array;
use crate::simd::av1__common__arm__wiener_convolve_neon::{
    WIENER_IM_COLS8, WIENER_IM_ROWS, WienerVert5State, WienerVert7State, get_wiener_filter_taps,
    load_im_s16x8, load_wiener_filter_s16x4, wiener_vert_5tap_init, wiener_vert_7tap_init,
    with_wiener_im_buf,
};

// aom_dsp/aom_filter.h
const FILTER_BITS: i32 = 7;
// av1/common/convolve.h
const WIENER_ROUND0_BITS: i32 = 3;
#[inline(always)]
fn WIENER_CLAMP_LIMIT(r0: i32, bd: i32) -> i32 {
    1 << (bd + 1 + FILTER_BITS - r0)
}
// av1/common/restoration.h
const WIENER_WIN: i32 = 7;
const WIENER_WIN_REDUCED: i32 = WIENER_WIN - 2;

macro_rules! hbd_wiener_5tap_horiz {
    ($convolve:ident, $row_fn:ident, $shift:expr) => {
        #[inline]
        #[target_feature(enable = "neon")]
        fn $convolve(
            s0: int16x8_t,
            s1: int16x8_t,
            s2: int16x8_t,
            s3: int16x8_t,
            s4: int16x8_t,
            x_filter: int16x4_t,
            round_vec: int32x4_t,
            im_max_val: uint16x8_t,
        ) -> uint16x8_t {
            /* Wiener filter is symmetric so add mirrored source elements. */
            let s04: int16x8_t = vaddq_s16(s0, s4);
            let s13: int16x8_t = vaddq_s16(s1, s3);

            /* x_filter[0] = 0. (5-tap filters are 0-padded to 7 taps.) */
            let mut sum_lo: int32x4_t =
                vmlal_lane_s16::<1>(round_vec, vget_low_s16(s04), x_filter);
            sum_lo = vmlal_lane_s16::<2>(sum_lo, vget_low_s16(s13), x_filter);
            sum_lo = vmlal_lane_s16::<3>(sum_lo, vget_low_s16(s2), x_filter);

            let mut sum_hi: int32x4_t =
                vmlal_lane_s16::<1>(round_vec, vget_high_s16(s04), x_filter);
            sum_hi = vmlal_lane_s16::<2>(sum_hi, vget_high_s16(s13), x_filter);
            sum_hi = vmlal_lane_s16::<3>(sum_hi, vget_high_s16(s2), x_filter);

            let res_lo: uint16x4_t = vqrshrun_n_s32::<{ $shift }>(sum_lo);
            let res_hi: uint16x4_t = vqrshrun_n_s32::<{ $shift }>(sum_hi);

            vminq_u16(vcombine_u16(res_lo, res_hi), im_max_val)
        }

        #[inline]
        #[target_feature(enable = "neon")]
        fn $row_fn(
            src_row: &[u16],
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
            let mut cur = load_im_s16x8(&chunks[0]);
            for (d, next_chunk) in dst_row[..n - 1].iter_mut().zip(&chunks[1..n]) {
                let next = load_im_s16x8(next_chunk);
                let d0 = $convolve(
                    cur,
                    vextq_s16::<1>(cur, next),
                    vextq_s16::<2>(cur, next),
                    vextq_s16::<3>(cur, next),
                    vextq_s16::<4>(cur, next),
                    x_filter,
                    round_vec,
                    im_max_val,
                );
                *d = store_u16x8_to_array(d0);
                cur = next;
            }
            if let [t0, t1, t2, t3, ..] = *tail {
                let next =
                    vcombine_s16(vreinterpret_s16_u16(load_u16x4(&[t0, t1, t2, t3])), vdup_n_s16(0));
                let d0 = $convolve(
                    cur,
                    vextq_s16::<1>(cur, next),
                    vextq_s16::<2>(cur, next),
                    vextq_s16::<3>(cur, next),
                    vextq_s16::<4>(cur, next),
                    x_filter,
                    round_vec,
                    im_max_val,
                );
                dst_row[n - 1] = store_u16x8_to_array(d0);
            }
        }
    };
}

hbd_wiener_5tap_horiz!(
    highbd_wiener_convolve5_8_2d_h,
    highbd_convolve_add_src_5tap_horiz_row,
    WIENER_ROUND0_BITS
);
hbd_wiener_5tap_horiz!(
    highbd_12_wiener_convolve5_8_2d_h,
    highbd_12_convolve_add_src_5tap_horiz_row,
    WIENER_ROUND0_BITS + 2
);

macro_rules! hbd_wiener_7tap_horiz {
    ($convolve:ident, $row_fn:ident, $shift:expr) => {
        #[inline]
        #[target_feature(enable = "neon")]
        fn $convolve(
            s0: int16x8_t,
            s1: int16x8_t,
            s2: int16x8_t,
            s3: int16x8_t,
            s4: int16x8_t,
            s5: int16x8_t,
            s6: int16x8_t,
            x_filter: int16x4_t,
            round_vec: int32x4_t,
            im_max_val: uint16x8_t,
        ) -> uint16x8_t {
            /* Wiener filter is symmetric so add mirrored source elements. */
            let s06: int16x8_t = vaddq_s16(s0, s6);
            let s15: int16x8_t = vaddq_s16(s1, s5);
            let s24: int16x8_t = vaddq_s16(s2, s4);

            let mut sum_lo: int32x4_t =
                vmlal_lane_s16::<0>(round_vec, vget_low_s16(s06), x_filter);
            sum_lo = vmlal_lane_s16::<1>(sum_lo, vget_low_s16(s15), x_filter);
            sum_lo = vmlal_lane_s16::<2>(sum_lo, vget_low_s16(s24), x_filter);
            sum_lo = vmlal_lane_s16::<3>(sum_lo, vget_low_s16(s3), x_filter);

            let mut sum_hi: int32x4_t =
                vmlal_lane_s16::<0>(round_vec, vget_high_s16(s06), x_filter);
            sum_hi = vmlal_lane_s16::<1>(sum_hi, vget_high_s16(s15), x_filter);
            sum_hi = vmlal_lane_s16::<2>(sum_hi, vget_high_s16(s24), x_filter);
            sum_hi = vmlal_lane_s16::<3>(sum_hi, vget_high_s16(s3), x_filter);

            let res_lo: uint16x4_t = vqrshrun_n_s32::<{ $shift }>(sum_lo);
            let res_hi: uint16x4_t = vqrshrun_n_s32::<{ $shift }>(sum_hi);

            vminq_u16(vcombine_u16(res_lo, res_hi), im_max_val)
        }

        #[inline]
        #[target_feature(enable = "neon")]
        fn $row_fn(
            src_row: &[u16],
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
            let mut cur = load_im_s16x8(&chunks[0]);
            for (d, next_chunk) in dst_row[..n - 1].iter_mut().zip(&chunks[1..n]) {
                let next = load_im_s16x8(next_chunk);
                let d0 = $convolve(
                    cur,
                    vextq_s16::<1>(cur, next),
                    vextq_s16::<2>(cur, next),
                    vextq_s16::<3>(cur, next),
                    vextq_s16::<4>(cur, next),
                    vextq_s16::<5>(cur, next),
                    vextq_s16::<6>(cur, next),
                    x_filter,
                    round_vec,
                    im_max_val,
                );
                *d = store_u16x8_to_array(d0);
                cur = next;
            }
            if let [t0, t1, t2, t3, t4, t5, ..] = *tail {
                let next = load_im_s16x8(&[t0, t1, t2, t3, t4, t5, 0, 0]);
                let d0 = $convolve(
                    cur,
                    vextq_s16::<1>(cur, next),
                    vextq_s16::<2>(cur, next),
                    vextq_s16::<3>(cur, next),
                    vextq_s16::<4>(cur, next),
                    vextq_s16::<5>(cur, next),
                    vextq_s16::<6>(cur, next),
                    x_filter,
                    round_vec,
                    im_max_val,
                );
                dst_row[n - 1] = store_u16x8_to_array(d0);
            }
        }
    };
}

hbd_wiener_7tap_horiz!(
    highbd_wiener_convolve7_8_2d_h,
    highbd_convolve_add_src_7tap_horiz_row,
    WIENER_ROUND0_BITS
);
hbd_wiener_7tap_horiz!(
    highbd_12_wiener_convolve7_8_2d_h,
    highbd_12_convolve_add_src_7tap_horiz_row,
    WIENER_ROUND0_BITS + 2
);

macro_rules! hbd_wiener_5tap_vert {
    ($convolve:ident, $x4_fn:ident, $x1_fn:ident, $shift:expr) => {
        #[inline]
        #[target_feature(enable = "neon")]
        fn $convolve(
            s0: int16x8_t,
            s1: int16x8_t,
            s2: int16x8_t,
            s3: int16x8_t,
            s4: int16x8_t,
            y_filter: int16x4_t,
            round_vec: int32x4_t,
            res_max_val: uint16x8_t,
        ) -> uint16x8_t {
            let y_filter_lo: int32x2_t = vget_low_s32(vmovl_s16(y_filter));
            let y_filter_hi: int32x2_t = vget_high_s32(vmovl_s16(y_filter));
            /* Wiener filter is symmetric so add mirrored source elements. */
            let s04_lo: int32x4_t = vaddl_s16(vget_low_s16(s0), vget_low_s16(s4));
            let s13_lo: int32x4_t = vaddl_s16(vget_low_s16(s1), vget_low_s16(s3));

            /* y_filter[0] = 0. (5-tap filters are 0-padded to 7 taps.) */
            let mut sum_lo: int32x4_t = vmlaq_lane_s32::<1>(round_vec, s04_lo, y_filter_lo);
            sum_lo = vmlaq_lane_s32::<0>(sum_lo, s13_lo, y_filter_hi);
            sum_lo = vmlaq_lane_s32::<1>(sum_lo, vmovl_s16(vget_low_s16(s2)), y_filter_hi);

            let s04_hi: int32x4_t = vaddl_s16(vget_high_s16(s0), vget_high_s16(s4));
            let s13_hi: int32x4_t = vaddl_s16(vget_high_s16(s1), vget_high_s16(s3));

            let mut sum_hi: int32x4_t = vmlaq_lane_s32::<1>(round_vec, s04_hi, y_filter_lo);
            sum_hi = vmlaq_lane_s32::<0>(sum_hi, s13_hi, y_filter_hi);
            sum_hi = vmlaq_lane_s32::<1>(sum_hi, vmovl_s16(vget_high_s16(s2)), y_filter_hi);

            let res_lo: uint16x4_t = vqrshrun_n_s32::<{ $shift }>(sum_lo);
            let res_hi: uint16x4_t = vqrshrun_n_s32::<{ $shift }>(sum_hi);

            vminq_u16(vcombine_u16(res_lo, res_hi), res_max_val)
        }

        #[inline]
        #[target_feature(enable = "neon")]
        fn $x4_fn(
            st: &mut WienerVert5State,
            rows: &[[[u16; 8]; WIENER_IM_COLS8]; 4],
            col: usize,
            y_filter: int16x4_t,
            round_vec: int32x4_t,
            res_max_val: uint16x8_t,
        ) -> [uint16x8_t; 4] {
            let c = col & (WIENER_IM_COLS8 - 1);
            let [s0, s1, s2, s3] = st.0;
            let s4 = load_im_s16x8(&rows[0][c]);
            let s5 = load_im_s16x8(&rows[1][c]);
            let s6 = load_im_s16x8(&rows[2][c]);
            let s7 = load_im_s16x8(&rows[3][c]);
            st.0 = [s4, s5, s6, s7];
            [
                $convolve(s0, s1, s2, s3, s4, y_filter, round_vec, res_max_val),
                $convolve(s1, s2, s3, s4, s5, y_filter, round_vec, res_max_val),
                $convolve(s2, s3, s4, s5, s6, y_filter, round_vec, res_max_val),
                $convolve(s3, s4, s5, s6, s7, y_filter, round_vec, res_max_val),
            ]
        }

        #[inline]
        #[target_feature(enable = "neon")]
        fn $x1_fn(
            st: &mut WienerVert5State,
            row: &[[u16; 8]; WIENER_IM_COLS8],
            col: usize,
            y_filter: int16x4_t,
            round_vec: int32x4_t,
            res_max_val: uint16x8_t,
        ) -> uint16x8_t {
            let c = col & (WIENER_IM_COLS8 - 1);
            let [s0, s1, s2, s3] = st.0;
            let s4 = load_im_s16x8(&row[c]);
            st.0 = [s1, s2, s3, s4];
            $convolve(s0, s1, s2, s3, s4, y_filter, round_vec, res_max_val)
        }
    };
}

hbd_wiener_5tap_vert!(
    highbd_wiener_convolve5_8_2d_v,
    highbd_convolve_add_src_5tap_vert_x4,
    highbd_convolve_add_src_5tap_vert_x1,
    2 * FILTER_BITS - WIENER_ROUND0_BITS
);
hbd_wiener_5tap_vert!(
    highbd_12_wiener_convolve5_8_2d_v,
    highbd_12_convolve_add_src_5tap_vert_x4,
    highbd_12_convolve_add_src_5tap_vert_x1,
    2 * FILTER_BITS - WIENER_ROUND0_BITS - 2
);

macro_rules! hbd_wiener_7tap_vert {
    ($convolve:ident, $x4_fn:ident, $x1_fn:ident, $shift:expr) => {
        #[inline]
        #[target_feature(enable = "neon")]
        fn $convolve(
            s0: int16x8_t,
            s1: int16x8_t,
            s2: int16x8_t,
            s3: int16x8_t,
            s4: int16x8_t,
            s5: int16x8_t,
            s6: int16x8_t,
            y_filter: int16x4_t,
            round_vec: int32x4_t,
            res_max_val: uint16x8_t,
        ) -> uint16x8_t {
            let y_filter_lo: int32x2_t = vget_low_s32(vmovl_s16(y_filter));
            let y_filter_hi: int32x2_t = vget_high_s32(vmovl_s16(y_filter));
            /* Wiener filter is symmetric so add mirrored source elements. */
            let s06_lo: int32x4_t = vaddl_s16(vget_low_s16(s0), vget_low_s16(s6));
            let s15_lo: int32x4_t = vaddl_s16(vget_low_s16(s1), vget_low_s16(s5));
            let s24_lo: int32x4_t = vaddl_s16(vget_low_s16(s2), vget_low_s16(s4));

            let mut sum_lo: int32x4_t = vmlaq_lane_s32::<0>(round_vec, s06_lo, y_filter_lo);
            sum_lo = vmlaq_lane_s32::<1>(sum_lo, s15_lo, y_filter_lo);
            sum_lo = vmlaq_lane_s32::<0>(sum_lo, s24_lo, y_filter_hi);
            sum_lo = vmlaq_lane_s32::<1>(sum_lo, vmovl_s16(vget_low_s16(s3)), y_filter_hi);

            let s06_hi: int32x4_t = vaddl_s16(vget_high_s16(s0), vget_high_s16(s6));
            let s15_hi: int32x4_t = vaddl_s16(vget_high_s16(s1), vget_high_s16(s5));
            let s24_hi: int32x4_t = vaddl_s16(vget_high_s16(s2), vget_high_s16(s4));

            let mut sum_hi: int32x4_t = vmlaq_lane_s32::<0>(round_vec, s06_hi, y_filter_lo);
            sum_hi = vmlaq_lane_s32::<1>(sum_hi, s15_hi, y_filter_lo);
            sum_hi = vmlaq_lane_s32::<0>(sum_hi, s24_hi, y_filter_hi);
            sum_hi = vmlaq_lane_s32::<1>(sum_hi, vmovl_s16(vget_high_s16(s3)), y_filter_hi);

            let res_lo: uint16x4_t = vqrshrun_n_s32::<{ $shift }>(sum_lo);
            let res_hi: uint16x4_t = vqrshrun_n_s32::<{ $shift }>(sum_hi);

            vminq_u16(vcombine_u16(res_lo, res_hi), res_max_val)
        }

        #[inline]
        #[target_feature(enable = "neon")]
        fn $x4_fn(
            st: &mut WienerVert7State,
            rows: &[[[u16; 8]; WIENER_IM_COLS8]; 4],
            col: usize,
            y_filter: int16x4_t,
            round_vec: int32x4_t,
            res_max_val: uint16x8_t,
        ) -> [uint16x8_t; 4] {
            let c = col & (WIENER_IM_COLS8 - 1);
            let [s0, s1, s2, s3, s4, s5] = st.0;
            let s6 = load_im_s16x8(&rows[0][c]);
            let s7 = load_im_s16x8(&rows[1][c]);
            let s8 = load_im_s16x8(&rows[2][c]);
            let s9 = load_im_s16x8(&rows[3][c]);
            st.0 = [s4, s5, s6, s7, s8, s9];
            [
                $convolve(s0, s1, s2, s3, s4, s5, s6, y_filter, round_vec, res_max_val),
                $convolve(s1, s2, s3, s4, s5, s6, s7, y_filter, round_vec, res_max_val),
                $convolve(s2, s3, s4, s5, s6, s7, s8, y_filter, round_vec, res_max_val),
                $convolve(s3, s4, s5, s6, s7, s8, s9, y_filter, round_vec, res_max_val),
            ]
        }

        #[inline]
        #[target_feature(enable = "neon")]
        fn $x1_fn(
            st: &mut WienerVert7State,
            row: &[[u16; 8]; WIENER_IM_COLS8],
            col: usize,
            y_filter: int16x4_t,
            round_vec: int32x4_t,
            res_max_val: uint16x8_t,
        ) -> uint16x8_t {
            let c = col & (WIENER_IM_COLS8 - 1);
            let [s0, s1, s2, s3, s4, s5] = st.0;
            let s6 = load_im_s16x8(&row[c]);
            st.0 = [s1, s2, s3, s4, s5, s6];
            $convolve(s0, s1, s2, s3, s4, s5, s6, y_filter, round_vec, res_max_val)
        }
    };
}

hbd_wiener_7tap_vert!(
    highbd_wiener_convolve7_8_2d_v,
    highbd_convolve_add_src_7tap_vert_x4,
    highbd_convolve_add_src_7tap_vert_x1,
    2 * FILTER_BITS - WIENER_ROUND0_BITS
);
hbd_wiener_7tap_vert!(
    highbd_12_wiener_convolve7_8_2d_v,
    highbd_12_convolve_add_src_7tap_vert_x4,
    highbd_12_convolve_add_src_7tap_vert_x1,
    2 * FILTER_BITS - WIENER_ROUND0_BITS - 2
);

struct HbdWienerSetup {
    x_taps: i32,
    y_taps: i32,
    x_filter: int16x4_t,
    y_filter: int16x4_t,
    im_max_val: uint16x8_t,
    horiz_round: int32x4_t,
    res_max_val: uint16x8_t,
    vert_round: int32x4_t,
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_wiener_setup(
    x_flt: &[i16; 8],
    y_flt: &[i16; 8],
    round_0: i32,
    round_1: i32,
    bd: i32,
) -> HbdWienerSetup {
    HbdWienerSetup {
        x_taps: get_wiener_filter_taps(x_flt),
        y_taps: get_wiener_filter_taps(y_flt),
        x_filter: load_wiener_filter_s16x4(x_flt),
        y_filter: load_wiener_filter_s16x4(y_flt),
        im_max_val: vdupq_n_u16((WIENER_CLAMP_LIMIT(round_0, bd) - 1) as u16),
        horiz_round: vdupq_n_s32(1 << (bd + FILTER_BITS - 1)),
        res_max_val: vdupq_n_u16(((1 << bd) - 1) as u16),
        vert_round: vdupq_n_s32(-(1 << (bd + round_1 - 1))),
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_wiener_horiz_row(
    is_12: bool,
    is_5tap: bool,
    src_row: &[u16],
    dst_row: &mut [[u16; 8]],
    s: &HbdWienerSetup,
) {
    match (is_12, is_5tap) {
        (true, true) => highbd_12_convolve_add_src_5tap_horiz_row(
            src_row, dst_row, s.x_filter, s.horiz_round, s.im_max_val,
        ),
        (true, false) => highbd_12_convolve_add_src_7tap_horiz_row(
            src_row, dst_row, s.x_filter, s.horiz_round, s.im_max_val,
        ),
        (false, true) => highbd_convolve_add_src_5tap_horiz_row(
            src_row, dst_row, s.x_filter, s.horiz_round, s.im_max_val,
        ),
        (false, false) => highbd_convolve_add_src_7tap_horiz_row(
            src_row, dst_row, s.x_filter, s.horiz_round, s.im_max_val,
        ),
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_wiener_vert_5tap_x4(
    is_12: bool,
    st: &mut WienerVert5State,
    rows: &[[[u16; 8]; WIENER_IM_COLS8]; 4],
    col: usize,
    s: &HbdWienerSetup,
) -> [uint16x8_t; 4] {
    if is_12 {
        highbd_12_convolve_add_src_5tap_vert_x4(st, rows, col, s.y_filter, s.vert_round, s.res_max_val)
    } else {
        highbd_convolve_add_src_5tap_vert_x4(st, rows, col, s.y_filter, s.vert_round, s.res_max_val)
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_wiener_vert_7tap_x4(
    is_12: bool,
    st: &mut WienerVert7State,
    rows: &[[[u16; 8]; WIENER_IM_COLS8]; 4],
    col: usize,
    s: &HbdWienerSetup,
) -> [uint16x8_t; 4] {
    if is_12 {
        highbd_12_convolve_add_src_7tap_vert_x4(st, rows, col, s.y_filter, s.vert_round, s.res_max_val)
    } else {
        highbd_convolve_add_src_7tap_vert_x4(st, rows, col, s.y_filter, s.vert_round, s.res_max_val)
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_wiener_vert_5tap_x1(
    is_12: bool,
    st: &mut WienerVert5State,
    row: &[[u16; 8]; WIENER_IM_COLS8],
    col: usize,
    s: &HbdWienerSetup,
) -> uint16x8_t {
    if is_12 {
        highbd_12_convolve_add_src_5tap_vert_x1(st, row, col, s.y_filter, s.vert_round, s.res_max_val)
    } else {
        highbd_convolve_add_src_5tap_vert_x1(st, row, col, s.y_filter, s.vert_round, s.res_max_val)
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_wiener_vert_7tap_x1(
    is_12: bool,
    st: &mut WienerVert7State,
    row: &[[u16; 8]; WIENER_IM_COLS8],
    col: usize,
    s: &HbdWienerSetup,
) -> uint16x8_t {
    if is_12 {
        highbd_12_convolve_add_src_7tap_vert_x1(st, row, col, s.y_filter, s.vert_round, s.res_max_val)
    } else {
        highbd_convolve_add_src_7tap_vert_x1(st, row, col, s.y_filter, s.vert_round, s.res_max_val)
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_wiener_horiz_pass(
    im: &mut [[[u16; 8]; WIENER_IM_COLS8]; WIENER_IM_ROWS],
    src: &[u16],
    sr0: usize,
    src_stride: isize,
    src_row_w: usize,
    im_h: usize,
    cols8: usize,
    is_12: bool,
    s: &HbdWienerSetup,
) {
    let is_5h = s.x_taps == WIENER_WIN_REDUCED;
    for (row, dst_row) in im[..im_h].iter_mut().enumerate() {
        let roff = strided_row_off(sr0, row, src_stride);
        highbd_wiener_horiz_row(is_12, is_5h, &src[roff..roff + src_row_w], &mut dst_row[..cols8], s);
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_wiener_vert_pass(
    im: &[[[u16; 8]; WIENER_IM_COLS8]; WIENER_IM_ROWS],
    dst: &mut [MaybeUninit<u16>],
    dr0: usize,
    dst_stride: isize,
    hu: usize,
    cols8: usize,
    is_12: bool,
    s: &HbdWienerSetup,
) {
    if s.y_taps == WIENER_WIN_REDUCED {
        let (rows4, rows1) = im[4..4 + hu].as_chunks::<4>();
        for col in 0..cols8 {
            let mut st = wiener_vert_5tap_init(im, col);
            let mut r = 0usize;
            for r4 in rows4 {
                let out = highbd_wiener_vert_5tap_x4(is_12, &mut st, r4, col, s);
                for (k, &v) in out.iter().enumerate() {
                    st_u16x8_uninit_at(dst, strided_row_off(dr0, r + k, dst_stride) + (col << 3), v);
                }
                r += 4;
            }
            for r1 in rows1 {
                let d0 = highbd_wiener_vert_5tap_x1(is_12, &mut st, r1, col, s);
                st_u16x8_uninit_at(dst, strided_row_off(dr0, r, dst_stride) + (col << 3), d0);
                r += 1;
            }
        }
    } else {
        let (rows4, rows1) = im[6..6 + hu].as_chunks::<4>();
        for col in 0..cols8 {
            let mut st = wiener_vert_7tap_init(im, col);
            let mut r = 0usize;
            for r4 in rows4 {
                let out = highbd_wiener_vert_7tap_x4(is_12, &mut st, r4, col, s);
                for (k, &v) in out.iter().enumerate() {
                    st_u16x8_uninit_at(dst, strided_row_off(dr0, r + k, dst_stride) + (col << 3), v);
                }
                r += 4;
            }
            for r1 in rows1 {
                let d0 = highbd_wiener_vert_7tap_x1(is_12, &mut st, r1, col, s);
                st_u16x8_uninit_at(dst, strided_row_off(dr0, r, dst_stride) + (col << 3), d0);
                r += 1;
            }
        }
    }
}

// SAFETY: caller guarantees `w` is a positive multiple of 8 with `w <= 128`,
// `0 < h <= 128`, `bd` is 8, 10, or 12, `x_filter` and `y_filter` each point
// to 8 readable `i16` taps with tap 7 zero, `conv_params` is a readable
// `WienerConvolveParams`, `src8` and `dst8` are `CONVERT_TO_BYTEPTR`-encoded
// `u16` buffers where `src` has `(h + y_taps - 1)` readable initialized rows
// of `(w + x_taps - 1)` `u16` pixels starting at
// `src.offset(-(x_taps / 2) - (y_taps / 2) * src_stride)` with stride
// `src_stride`, and `dst` has `h` writable (possibly uninitialized) rows of
// `w` `u16` pixels at stride `dst_stride` (`src` and `dst` may alias because
// the horizontal pass reads all of `src` into the disjoint thread-local
// scratch buffer before the vertical pass writes `dst`).
pub unsafe extern "C-unwind" fn av1_highbd_wiener_convolve_add_src_neon(
    src8: *const u8,
    src_stride: isize,
    dst8: *mut u8,
    dst_stride: isize,
    x_filter: *const i16,
    _x_step_q4: i32,
    y_filter: *const i16,
    _y_step_q4: i32,
    w: i32,
    h: i32,
    conv_params: *const WienerConvolveParams,
    bd: i32,
) {
    let s = highbd_wiener_setup(&*x_filter.cast(), &*y_filter.cast(), (*conv_params).round_0, (*conv_params).round_1, bd);
    let (wu, hu, cols8, is_12) = (w as usize, h as usize, (w as usize) >> 3, bd == 12);
    let (im_h, src_w) = ((h + s.y_taps - 1) as usize, wu + (s.x_taps - 1) as usize);
    let (so, sr0, slen) = strided_slice_bounds(im_h, src_stride, src_w);
    let (doff, dr0, dlen) = strided_slice_bounds(hu, dst_stride, wu);
    let src_ptr = CONVERT_TO_SHORTPTR(src8).offset(-(s.x_taps as isize / 2) - (s.y_taps as isize / 2) * src_stride + so);
    let dst_ptr = CONVERT_TO_SHORTPTR(dst8).offset(doff);
    with_wiener_im_buf(|im| {
        highbd_wiener_horiz_pass(&mut im.0, core::slice::from_raw_parts(src_ptr, slen), sr0, src_stride, src_w, im_h, cols8, is_12, &s);
        highbd_wiener_vert_pass(&im.0, core::slice::from_raw_parts_mut(dst_ptr.cast(), dlen), dr0, dst_stride, hu, cols8, is_12, &s);
    });
}
