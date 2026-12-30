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

// Ported from upstream/aom/av1/common/convolve.c.

use core::mem::MaybeUninit;

use crate::aom_dsp::aom_convolve::{
    aom_convolve_copy_c, aom_highbd_convolve_copy_c, get_filter_base, get_filter_offset,
};
use crate::aom_dsp::aom_dsp_common::{clamp, clip_pixel, clip_pixel_highbd};
use crate::aom_ports::mem::CONVERT_TO_SHORTPTR;
use crate::av1::common::filter::av1_get_interp_filter_subpel_kernel;
use crate::platform::c_assert;
use crate::types::*;

trait ConvPixel: Copy {
    const IS_HIGHBD: bool;
    fn to_i32(self) -> i32;
    fn clip(v: i32, bd: i32) -> Self;
    fn finalize_2d_sr(res: i32, bits: i32, bd: i32) -> Self;
}

impl ConvPixel for u8 {
    const IS_HIGHBD: bool = false;

    #[inline(always)]
    fn to_i32(self) -> i32 {
        i32::from(self)
    }

    #[inline(always)]
    fn clip(v: i32, _bd: i32) -> Self {
        clip_pixel(v)
    }

    #[inline(always)]
    fn finalize_2d_sr(res: i32, bits: i32, _bd: i32) -> Self {
        clip_pixel((i32::from(res as i16) + ((1 << bits) >> 1)) >> bits)
    }
}

impl ConvPixel for u16 {
    const IS_HIGHBD: bool = true;

    #[inline(always)]
    fn to_i32(self) -> i32 {
        i32::from(self)
    }

    #[inline(always)]
    fn clip(v: i32, bd: i32) -> Self {
        clip_pixel_highbd(v, bd)
    }

    #[inline(always)]
    fn finalize_2d_sr(res: i32, bits: i32, bd: i32) -> Self {
        clip_pixel_highbd((res + ((1 << bits) >> 1)) >> bits, bd)
    }
}

#[inline]
fn round_shift(v: i32, bits: i32) -> i32 {
    (v + ((1 << bits) >> 1)) >> bits
}

#[inline]
fn convolve_horiz_rs_row<T: ConvPixel>(
    src_row: &[T],
    min_col: isize,
    dst_row: &mut [MaybeUninit<T>],
    x_filters: &[i16],
    x0_qn: i32,
    x_step_qn: i32,
    bd: i32,
) {
    let half_tap = (UPSCALE_NORMATIVE_TAPS / 2 - 1) as isize;
    let taps = UPSCALE_NORMATIVE_TAPS as usize;
    let mut x_qn = x0_qn;
    for dst_px in dst_row.iter_mut() {
        let col_start = ((x_qn >> RS_SCALE_SUBPEL_BITS) as isize - half_tap - min_col) as usize;
        let x_filter_idx = (x_qn & RS_SCALE_SUBPEL_MASK) >> RS_SCALE_EXTRA_BITS;
        c_assert!(
            x_filter_idx <= (1 << 6) - 1,
            c"x_filter_idx <= RS_SUBPEL_MASK",
            c"upstream/aom/av1/common/convolve.c",
            37,
            c"convolve_horiz_rs_row"
        );
        let f_off = (x_filter_idx as usize) * taps;
        let x_filter = &x_filters[f_off..f_off + taps];
        let win = &src_row[col_start..col_start + taps];
        let mut sum = 0i32;
        for (&s, &f) in win.iter().zip(x_filter) {
            sum += s.to_i32() * i32::from(f);
        }
        dst_px.write(T::clip(round_shift(sum, 7), bd));
        x_qn += x_step_qn;
    }
}

#[inline]
fn convolve_2d_horiz_row<T: ConvPixel>(
    src_row: &[T],
    im_row: &mut [i16],
    x_filter: &[i16],
    bd: i32,
    round_0: i32,
) {
    let taps = x_filter.len();
    let init_sum = 1 << (bd + FILTER_BITS - 1);
    let round_add = (1 << round_0) >> 1;
    let check_bound = taps <= 8;
    let max_sum = 1 << (bd + FILTER_BITS + 1);
    for (x, dst) in im_row.iter_mut().enumerate() {
        let win = &src_row[x..x + taps];
        let mut sum = init_sum;
        for (&s, &f) in win.iter().zip(x_filter) {
            sum += i32::from(f) * s.to_i32();
        }
        c_assert!(
            !check_bound || (0 <= sum && sum < max_sum),
            c"filter_params_x->taps > 8 || (0 <= sum && sum < (1 << (bd + FILTER_BITS + 1)))",
            c"upstream/aom/av1/common/convolve.c",
            110,
            c"convolve_2d_horiz_row"
        );
        *dst = ((sum + round_add) >> round_0) as i16;
    }
}

#[inline]
#[allow(clippy::too_many_arguments)]
fn convolve_2d_sr_vert_row<T: ConvPixel>(
    im_block: &[i16],
    im_stride: usize,
    y: usize,
    dst_row: &mut [MaybeUninit<T>],
    y_filter: &[i16],
    offset_bits: i32,
    round_1: i32,
    bits: i32,
    bd: i32,
) {
    let taps = y_filter.len();
    let init_sum = 1 << offset_bits;
    let round_add = (1 << round_1) >> 1;
    let bias = (1 << (offset_bits - round_1)) + (1 << (offset_bits - round_1 - 1));
    let check_bound = taps <= 8;
    let max_sum = 1 << (offset_bits + 2);
    for (x, dst_px) in dst_row.iter_mut().enumerate() {
        let mut sum = init_sum;
        for (k, &f) in y_filter.iter().enumerate() {
            sum += i32::from(f) * i32::from(im_block[(y + k) * im_stride + x]);
        }
        c_assert!(
            !check_bound || (0 <= sum && sum < max_sum),
            c"filter_params_y->taps > 8 || (0 <= sum && sum < (1 << (offset_bits + 2)))",
            c"upstream/aom/av1/common/convolve.c",
            128,
            c"convolve_2d_sr_vert_row"
        );
        let res = ((sum + round_add) >> round_1) - bias;
        dst_px.write(T::finalize_2d_sr(res, bits, bd));
    }
}

#[inline]
#[allow(clippy::too_many_arguments)]
fn convolve_dist_wtd_combine_row<T: ConvPixel>(
    res_row: &[i32],
    conv_row: &[CONV_BUF_TYPE],
    dst_row: &mut [MaybeUninit<T>],
    cp: &ConvolveParams,
    round_offset: i32,
    round_bits: i32,
    bd: i32,
) {
    let use_dist = cp.use_dist_wtd_comp_avg != 0;
    let fwd = i32::from(cp.fwd_offset);
    let bck = i32::from(cp.bck_offset);
    let round_add = (1 << round_bits) >> 1;
    for ((dst_px, &prev), &res) in dst_row.iter_mut().zip(conv_row).zip(res_row) {
        let mut tmp = i32::from(prev);
        if use_dist {
            tmp = (tmp * fwd + res * bck) >> DIST_PRECISION_BITS;
        } else {
            tmp = (tmp + res) >> 1;
        }
        tmp -= round_offset;
        dst_px.write(T::clip((tmp + round_add) >> round_bits, bd));
    }
}

#[inline]
fn store_conv_row(res_row: &[i32], conv_row: &mut [MaybeUninit<CONV_BUF_TYPE>]) {
    for (dst, &res) in conv_row.iter_mut().zip(res_row) {
        dst.write(res as CONV_BUF_TYPE);
    }
}

#[inline]
#[allow(clippy::too_many_arguments)]
fn convolve_2d_dist_wtd_vert_sums(
    im_block: &[i16],
    im_stride: usize,
    y: usize,
    w: usize,
    y_filter: &[i16],
    offset_bits: i32,
    round_1: i32,
    out: &mut [i32],
) {
    let taps = y_filter.len();
    let init_sum = 1 << offset_bits;
    let round_add = (1 << round_1) >> 1;
    let check_bound = taps <= 8;
    let max_sum = 1 << (offset_bits + 2);
    for (x, slot) in out.iter_mut().enumerate().take(w) {
        let mut sum = init_sum;
        for (k, &f) in y_filter.iter().enumerate() {
            sum += i32::from(f) * i32::from(im_block[(y + k) * im_stride + x]);
        }
        c_assert!(
            !check_bound || (0 <= sum && sum < max_sum),
            c"filter_params_y->taps > 8 || (0 <= sum && sum < (1 << (offset_bits + 2)))",
            c"upstream/aom/av1/common/convolve.c",
            339,
            c"convolve_2d_dist_wtd_vert_sums"
        );
        *slot = i32::from(((sum + round_add) >> round_1) as CONV_BUF_TYPE);
    }
}

#[inline]
fn convolve_y_sr_row<T: ConvPixel>(
    src_rows: &[&[T]],
    dst_row: &mut [MaybeUninit<T>],
    y_filter: &[i16],
    bd: i32,
) {
    for (x, dst_px) in dst_row.iter_mut().enumerate() {
        let mut res = 0i32;
        for (row, &f) in src_rows.iter().zip(y_filter) {
            res += i32::from(f) * row[x].to_i32();
        }
        dst_px.write(T::clip(round_shift(res, 7), bd));
    }
}

#[inline]
#[allow(clippy::too_many_arguments)]
fn convolve_y_dist_wtd_sums<T: ConvPixel>(
    src_rows: &[&[T]],
    w: usize,
    y_filter: &[i16],
    bits: i32,
    round_1: i32,
    round_offset: i32,
    out: &mut [i32],
) {
    let scale = 1 << bits;
    let round_add = (1 << round_1) >> 1;
    for (x, slot) in out.iter_mut().enumerate().take(w) {
        let mut res = 0i32;
        for (row, &f) in src_rows.iter().zip(y_filter) {
            res += i32::from(f) * row[x].to_i32();
        }
        res *= scale;
        *slot = ((res + round_add) >> round_1) + round_offset;
    }
}

#[inline]
fn convolve_x_sr_row<T: ConvPixel>(
    src_row: &[T],
    dst_row: &mut [MaybeUninit<T>],
    x_filter: &[i16],
    round_0: i32,
    bits: i32,
    bd: i32,
) {
    let taps = x_filter.len();
    let r0_add = (1 << round_0) >> 1;
    let bits_add = (1 << bits) >> 1;
    for (x, dst_px) in dst_row.iter_mut().enumerate() {
        let win = &src_row[x..x + taps];
        let mut res = 0i32;
        for (&s, &f) in win.iter().zip(x_filter) {
            res += i32::from(f) * s.to_i32();
        }
        res = (res + r0_add) >> round_0;
        dst_px.write(T::clip((res + bits_add) >> bits, bd));
    }
}

#[inline]
#[allow(clippy::too_many_arguments)]
fn convolve_x_dist_wtd_sums<T: ConvPixel>(
    src_row: &[T],
    w: usize,
    x_filter: &[i16],
    round_0: i32,
    bits: i32,
    round_offset: i32,
    out: &mut [i32],
) {
    let taps = x_filter.len();
    let r0_add = (1 << round_0) >> 1;
    let scale = 1 << bits;
    for (x, slot) in out.iter_mut().enumerate().take(w) {
        let win = &src_row[x..x + taps];
        let mut res = 0i32;
        for (&s, &f) in win.iter().zip(x_filter) {
            res += i32::from(f) * s.to_i32();
        }
        *slot = scale * ((res + r0_add) >> round_0) + round_offset;
    }
}

#[inline]
fn convolve_copy_dist_wtd_sums<T: ConvPixel>(
    src_row: &[T],
    bits: i32,
    round_offset: i32,
    out: &mut [i32],
) {
    for (slot, &s) in out.iter_mut().zip(src_row) {
        let res = ((s.to_i32() << bits) as CONV_BUF_TYPE as i32 + round_offset) as CONV_BUF_TYPE;
        *slot = i32::from(res);
    }
}

#[inline]
fn intrabc_2d_horiz_u8(src_row: &[u8], im_row: &mut [i16]) {
    let bd = 8;
    for (x, dst) in im_row.iter_mut().enumerate() {
        let sum = (1 << bd) + i32::from(src_row[x]) + i32::from(src_row[x + 1]);
        c_assert!(
            0 <= sum && sum < (1 << (bd + 2)),
            c"0 <= sum && sum < (1 << (bd + 2))",
            c"upstream/aom/av1/common/convolve.c",
            220,
            c"av1_convolve_2d_sr_intrabc_c"
        );
        *dst = sum as i16;
    }
}

#[inline]
fn intrabc_2d_vert_u8(row0: &[i16], row1: &[i16], dst_row: &mut [MaybeUninit<u8>]) {
    let bd = 8;
    let bias = (1 << bd) + (1 << (bd - 1));
    for ((dst_px, &v0), &v1) in dst_row.iter_mut().zip(row0).zip(row1) {
        let sum = (1 << (bd + 2)) + i32::from(v0) + i32::from(v1);
        c_assert!(
            0 <= sum && sum < (1 << (bd + 4)),
            c"0 <= sum && sum < (1 << (bd + 4))",
            c"upstream/aom/av1/common/convolve.c",
            234,
            c"av1_convolve_2d_sr_intrabc_c"
        );
        let res = (((sum + 2) >> 2) - bias) as i16;
        dst_px.write(clip_pixel(i32::from(res)));
    }
}

#[inline]
fn intrabc_2d_horiz_u16(src_row: &[u16], im_row: &mut [i16], bd: i32, round_0: i32) {
    let init = 1 << (bd + FILTER_BITS - 1);
    let max_sum = 1 << (bd + FILTER_BITS + 1);
    let r0_add = (1 << round_0) >> 1;
    for (x, dst) in im_row.iter_mut().enumerate() {
        let sum = init + 64 * (i32::from(src_row[x]) + i32::from(src_row[x + 1]));
        c_assert!(
            0 <= sum && sum < max_sum,
            c"0 <= sum && sum < (1 << (bd + FILTER_BITS + 1))",
            c"upstream/aom/av1/common/convolve.c",
            828,
            c"av1_highbd_convolve_2d_sr_intrabc_c"
        );
        *dst = ((sum + r0_add) >> round_0) as i16;
    }
}

#[inline]
#[allow(clippy::too_many_arguments)]
fn intrabc_2d_vert_u16(
    row0: &[i16],
    row1: &[i16],
    dst_row: &mut [MaybeUninit<u16>],
    offset_bits: i32,
    round_1: i32,
    bits: i32,
    bd: i32,
) {
    let init = 1 << offset_bits;
    let max_sum = 1 << (offset_bits + 2);
    let r1_add = (1 << round_1) >> 1;
    let bias = (1 << (offset_bits - round_1)) + (1 << (offset_bits - round_1 - 1));
    let bits_add = (1 << bits) >> 1;
    for ((dst_px, &v0), &v1) in dst_row.iter_mut().zip(row0).zip(row1) {
        let sum = init + 64 * (i32::from(v0) + i32::from(v1));
        c_assert!(
            0 <= sum && sum < max_sum,
            c"0 <= sum && sum < (1 << (offset_bits + 2))",
            c"upstream/aom/av1/common/convolve.c",
            844,
            c"av1_highbd_convolve_2d_sr_intrabc_c"
        );
        let res = ((sum + r1_add) >> round_1) - bias;
        dst_px.write(clip_pixel_highbd((res + bits_add) >> bits, bd));
    }
}

#[inline]
fn intrabc_y_row<T: ConvPixel>(row0: &[T], row1: &[T], dst_row: &mut [MaybeUninit<T>], bd: i32) {
    for ((dst_px, &a), &b) in dst_row.iter_mut().zip(row0).zip(row1) {
        dst_px.write(T::clip((a.to_i32() + b.to_i32() + 1) >> 1, bd));
    }
}

#[inline]
fn intrabc_x_row_u8(src_row: &[u8], dst_row: &mut [MaybeUninit<u8>]) {
    for (x, dst_px) in dst_row.iter_mut().enumerate() {
        let res = i32::from(src_row[x]) + i32::from(src_row[x + 1]);
        dst_px.write(clip_pixel((res + 1) >> 1));
    }
}

#[inline]
fn intrabc_x_row_u16(
    src_row: &[u16],
    dst_row: &mut [MaybeUninit<u16>],
    round_0: i32,
    bits: i32,
    bd: i32,
) {
    let r0_add = (1 << round_0) >> 1;
    let bits_add = (1 << bits) >> 1;
    for (x, dst_px) in dst_row.iter_mut().enumerate() {
        let mut res = 64 * (i32::from(src_row[x]) + i32::from(src_row[x + 1]));
        res = (res + r0_add) >> round_0;
        dst_px.write(clip_pixel_highbd((res + bits_add) >> bits, bd));
    }
}

#[inline]
#[allow(clippy::too_many_arguments)]
fn convolve_2d_scale_horiz_row<T: ConvPixel>(
    src_row: &[T],
    min_col: isize,
    im_row: &mut [i16],
    x_filters_table: &[i16],
    taps: usize,
    fo_horiz: isize,
    subpel_x_qn: i32,
    x_step_qn: i32,
    bd: i32,
    round_0: i32,
) {
    let init_sum = 1 << (bd + FILTER_BITS - 1);
    let max_sum = 1 << (bd + FILTER_BITS + 1);
    let r0_add = (1 << round_0) >> 1;
    let check_bound = taps <= 8;
    let mut x_qn = subpel_x_qn;
    for dst in im_row.iter_mut() {
        let col_start = ((x_qn >> SCALE_SUBPEL_BITS) as isize - fo_horiz - min_col) as usize;
        let x_filter_idx = (x_qn & SCALE_SUBPEL_MASK) >> SCALE_EXTRA_BITS;
        c_assert!(
            x_filter_idx < (1 << 4),
            c"x_filter_idx < SUBPEL_SHIFTS",
            c"upstream/aom/av1/common/convolve.c",
            517,
            c"convolve_2d_scale_horiz_row"
        );
        let f_off = (x_filter_idx as usize) * taps;
        let x_filter = &x_filters_table[f_off..f_off + taps];
        let win = &src_row[col_start..col_start + taps];
        let mut sum = init_sum;
        for (&s, &f) in win.iter().zip(x_filter) {
            sum += i32::from(f) * s.to_i32();
        }
        c_assert!(
            !check_bound || (0 <= sum && sum < max_sum),
            c"filter_params_x->taps > 8 || (0 <= sum && sum < (1 << (bd + FILTER_BITS + 1)))",
            c"upstream/aom/av1/common/convolve.c",
            525,
            c"convolve_2d_scale_horiz_row"
        );
        *dst = ((sum + r0_add) >> round_0) as i16;
        x_qn += x_step_qn;
    }
}

#[inline]
#[allow(clippy::too_many_arguments)]
fn convolve_2d_scale_vert_sums(
    im_block: &[i16],
    im_stride: usize,
    y_base: usize,
    w: usize,
    y_filter: &[i16],
    offset_bits: i32,
    round_1: i32,
    out: &mut [i32],
) {
    let taps = y_filter.len();
    let init_sum = 1 << offset_bits;
    let max_sum = 1 << (offset_bits + 2);
    let r1_add = (1 << round_1) >> 1;
    let check_bound = taps <= 8;
    for (x, slot) in out.iter_mut().enumerate().take(w) {
        let mut sum = init_sum;
        for (k, &f) in y_filter.iter().enumerate() {
            sum += i32::from(f) * i32::from(im_block[(y_base + k) * im_stride + x]);
        }
        c_assert!(
            !check_bound || (0 <= sum && sum < max_sum),
            c"filter_params_y->taps > 8 || (0 <= sum && sum < (1 << (offset_bits + 2)))",
            c"upstream/aom/av1/common/convolve.c",
            548,
            c"convolve_2d_scale_vert_sums"
        );
        *slot = i32::from(((sum + r1_add) >> round_1) as CONV_BUF_TYPE);
    }
}

#[inline]
fn convolve_scale_store_single<T: ConvPixel>(
    res_row: &[i32],
    dst_row: &mut [MaybeUninit<T>],
    round_offset: i32,
    bits: i32,
    bd: i32,
) {
    let bits_add = (1 << bits) >> 1;
    for (dst_px, &res) in dst_row.iter_mut().zip(res_row) {
        let tmp = res - round_offset;
        dst_px.write(T::clip((tmp + bits_add) >> bits, bd));
    }
}

#[inline]
fn wiener_horiz_row_fixed<T: ConvPixel>(
    src_row: &[T],
    min_col: isize,
    dst_row: &mut [u16],
    x_filter: &[i16; 8],
    x_step_px: isize,
    round0_bits: i32,
    bd: i32,
) {
    let half_tap = (SUBPEL_TAPS / 2 - 1) as isize;
    let clamp_max = (1 << (bd + 1 + FILTER_BITS - round0_bits)) - 1;
    let bias = 1 << (bd + FILTER_BITS - 1);
    let r0_add = (1 << round0_bits) >> 1;
    for (x, dst_px) in dst_row.iter_mut().enumerate() {
        let col_start = (x as isize * x_step_px - half_tap - min_col) as usize;
        let win = &src_row[col_start..col_start + 8];
        let mut dot = 0i32;
        for (&s, &f) in win.iter().zip(x_filter.iter()) {
            dot += s.to_i32() * i32::from(f);
        }
        let rounding = (win[3].to_i32() << FILTER_BITS) + bias;
        let sum = dot + rounding;
        *dst_px = clamp((sum + r0_add) >> round0_bits, 0, clamp_max) as u16;
    }
}

#[inline]
#[allow(clippy::too_many_arguments)]
fn wiener_horiz_row_table<T: ConvPixel>(
    src_row: &[T],
    min_col: isize,
    dst_row: &mut [u16],
    x_filters: &[InterpKernel; 16],
    x0_q4: i32,
    x_step_q4: i32,
    round0_bits: i32,
    bd: i32,
) {
    let half_tap = (SUBPEL_TAPS / 2 - 1) as isize;
    let clamp_max = (1 << (bd + 1 + FILTER_BITS - round0_bits)) - 1;
    let bias = 1 << (bd + FILTER_BITS - 1);
    let r0_add = (1 << round0_bits) >> 1;
    let mut x_q4 = x0_q4;
    for dst_px in dst_row.iter_mut() {
        let col_start = ((x_q4 >> SUBPEL_BITS) as isize - half_tap - min_col) as usize;
        let win = &src_row[col_start..col_start + 8];
        let x_filter = &x_filters[(x_q4 & SUBPEL_MASK) as usize];
        let mut dot = 0i32;
        for (&s, &f) in win.iter().zip(x_filter.iter()) {
            dot += s.to_i32() * i32::from(f);
        }
        let rounding = (win[3].to_i32() << FILTER_BITS) + bias;
        let sum = dot + rounding;
        *dst_px = clamp((sum + r0_add) >> round0_bits, 0, clamp_max) as u16;
        x_q4 += x_step_q4;
    }
}

#[inline]
fn wiener_vert_row<T: ConvPixel>(
    temp: &[u16],
    temp_stride: usize,
    y_base: usize,
    dst_row: &mut [MaybeUninit<T>],
    y_filter: &[i16; 8],
    round1_bits: i32,
    bd: i32,
) {
    let bias = 1 << (bd + round1_bits - 1);
    let r1_add = (1 << round1_bits) >> 1;
    let r0 = &temp[y_base * temp_stride..];
    let r1 = &temp[(y_base + 1) * temp_stride..];
    let r2 = &temp[(y_base + 2) * temp_stride..];
    let r3 = &temp[(y_base + 3) * temp_stride..];
    let r4 = &temp[(y_base + 4) * temp_stride..];
    let r5 = &temp[(y_base + 5) * temp_stride..];
    let r6 = &temp[(y_base + 6) * temp_stride..];
    let r7 = &temp[(y_base + 7) * temp_stride..];
    let [f0, f1, f2, f3, f4, f5, f6, f7] = [
        i32::from(y_filter[0]),
        i32::from(y_filter[1]),
        i32::from(y_filter[2]),
        i32::from(y_filter[3]),
        i32::from(y_filter[4]),
        i32::from(y_filter[5]),
        i32::from(y_filter[6]),
        i32::from(y_filter[7]),
    ];
    for (x, dst_px) in dst_row.iter_mut().enumerate() {
        let center = i32::from(r3[x]);
        let dot = i32::from(r0[x]) * f0
            + i32::from(r1[x]) * f1
            + i32::from(r2[x]) * f2
            + center * f3
            + i32::from(r4[x]) * f4
            + i32::from(r5[x]) * f5
            + i32::from(r6[x]) * f6
            + i32::from(r7[x]) * f7;
        let sum = dot + (center << FILTER_BITS) - bias;
        dst_px.write(T::clip((sum + r1_add) >> round1_bits, bd));
    }
}

#[inline]
fn col_span(
    start_qn: i32,
    step_qn: i32,
    count: usize,
    subpel_bits: i32,
    fo: isize,
    taps: usize,
) -> (isize, usize) {
    let first = (start_qn >> subpel_bits) as isize - fo;
    let last = ((start_qn + (count as i32 - 1) * step_qn) >> subpel_bits) as isize - fo;
    let min_col = first.min(last);
    let max_col = first.max(last) + (taps as isize - 1);
    (min_col, (max_col - min_col + 1) as usize)
}

// SAFETY: caller guarantees `src` is aligned for `T` and covers `h` readable
// rows spanning the resampled columns at `src_stride`, `dst` is aligned for `T`
// and covers `h` writable (possibly uninitialized) rows of `w` `T` at
// `dst_stride` not aliasing `src`, and `x_filters` points to `64 *
// UPSCALE_NORMATIVE_TAPS` readable `i16` coefficients.
#[allow(clippy::too_many_arguments)]
unsafe fn convolve_horiz_rs_raw<T: ConvPixel>(
    src: *const T,
    src_stride: i32,
    dst: *mut T,
    dst_stride: i32,
    w: i32,
    h: i32,
    x_filters: *const i16,
    x0_qn: i32,
    x_step_qn: i32,
    bd: i32,
) {
    if w <= 0 || h <= 0 {
        return;
    }
    let w_usize = w as usize;
    let h_usize = h as usize;
    let src_stride = src_stride as isize;
    let dst_stride = dst_stride as isize;
    let taps = UPSCALE_NORMATIVE_TAPS as usize;
    let (min_col, span_len) = col_span(
        x0_qn,
        x_step_qn,
        w_usize,
        RS_SCALE_SUBPEL_BITS,
        (UPSCALE_NORMATIVE_TAPS / 2 - 1) as isize,
        taps,
    );
    let x_filters_slice = core::slice::from_raw_parts(x_filters, (1 << 6) * taps);
    for y in 0..h_usize {
        let src_row =
            core::slice::from_raw_parts(src.offset(y as isize * src_stride + min_col), span_len);
        let dst_row = core::slice::from_raw_parts_mut(
            dst.offset(y as isize * dst_stride).cast::<MaybeUninit<T>>(),
            w_usize,
        );
        convolve_horiz_rs_row(
            src_row,
            min_col,
            dst_row,
            x_filters_slice,
            x0_qn,
            x_step_qn,
            bd,
        );
    }
}

// SAFETY: caller guarantees `src`, `dst`, and `x_filters` satisfy
// `convolve_horiz_rs_raw::<u8>` preconditions.
pub unsafe extern "C-unwind" fn av1_convolve_horiz_rs_c(
    src: *const u8,
    src_stride: i32,
    dst: *mut u8,
    dst_stride: i32,
    w: i32,
    h: i32,
    x_filters: *const i16,
    x0_qn: i32,
    x_step_qn: i32,
) {
    convolve_horiz_rs_raw::<u8>(
        src, src_stride, dst, dst_stride, w, h, x_filters, x0_qn, x_step_qn, 8,
    );
}

// SAFETY: caller guarantees `src`, `dst`, and `x_filters` satisfy
// `convolve_horiz_rs_raw::<u16>` preconditions for bit depth `bd`.
pub unsafe extern "C-unwind" fn av1_highbd_convolve_horiz_rs_c(
    src: *const u16,
    src_stride: i32,
    dst: *mut u16,
    dst_stride: i32,
    w: i32,
    h: i32,
    x_filters: *const i16,
    x0_qn: i32,
    x_step_qn: i32,
    bd: i32,
) {
    convolve_horiz_rs_raw::<u16>(
        src, src_stride, dst, dst_stride, w, h, x_filters, x0_qn, x_step_qn, bd,
    );
}

// SAFETY: caller guarantees `filter_params_x`, `filter_params_y`, and
// `conv_params` point to valid initialized structs, `src` covers `h + taps_y -
// 1` readable rows of `w + taps_x - 1` `T` starting at `(-fo_vert, -fo_horiz)`,
// and `dst` / `conv_params.dst` cover `h x w` writable/readable rows per
// `IS_DIST_WTD` and `do_average`, not aliasing `src`.
#[allow(clippy::too_many_arguments)]
unsafe fn convolve_2d_raw<T: ConvPixel, const IS_DIST_WTD: bool>(
    src: *const T,
    src_stride: i32,
    dst: *mut T,
    dst_stride: i32,
    w: i32,
    h: i32,
    filter_params_x: *const InterpFilterParams,
    filter_params_y: *const InterpFilterParams,
    subpel_x_qn: i32,
    subpel_y_qn: i32,
    conv_params: *mut ConvolveParams,
    bd: i32,
) {
    let cp = *conv_params;
    let taps_x = (*filter_params_x).taps as usize;
    let taps_y = (*filter_params_y).taps as usize;
    let bits = FILTER_BITS * 2 - cp.round_0 - cp.round_1;
    if !IS_DIST_WTD {
        c_assert!(
            w <= (1 << 7) && h <= (1 << 7),
            c"w <= MAX_SB_SIZE && h <= MAX_SB_SIZE",
            c"upstream/aom/av1/common/convolve.c",
            87,
            c"convolve_2d_raw"
        );
    }
    if T::IS_HIGHBD {
        c_assert!(
            bits >= 0,
            c"bits >= 0",
            c"upstream/aom/av1/common/convolve.c",
            751,
            c"convolve_2d_raw"
        );
    }
    if w <= 0 || h <= 0 {
        return;
    }

    let w_usize = w as usize;
    let h_usize = h as usize;
    let im_h = h_usize + taps_y - 1;
    let fo_vert = (taps_y as isize) / 2 - 1;
    let fo_horiz = (taps_x as isize) / 2 - 1;
    let src_stride = src_stride as isize;
    let dst_stride = dst_stride as isize;
    let dst16_stride = cp.dst_stride as isize;

    let x_filter_ptr =
        av1_get_interp_filter_subpel_kernel(filter_params_x, subpel_x_qn & SUBPEL_MASK);
    let y_filter_ptr =
        av1_get_interp_filter_subpel_kernel(filter_params_y, subpel_y_qn & SUBPEL_MASK);
    let x_filter = core::slice::from_raw_parts(x_filter_ptr, taps_x);
    let y_filter = core::slice::from_raw_parts(y_filter_ptr, taps_y);

    let mut im_block = [0i16; 17792];
    let src_row_len = w_usize + taps_x - 1;
    for y in 0..im_h {
        let src_row = core::slice::from_raw_parts(
            src.offset((y as isize - fo_vert) * src_stride - fo_horiz),
            src_row_len,
        );
        let im_row = &mut im_block[y * w_usize..(y + 1) * w_usize];
        convolve_2d_horiz_row(src_row, im_row, x_filter, bd, cp.round_0);
    }

    let offset_bits = bd + 2 * FILTER_BITS - cp.round_0;
    if IS_DIST_WTD {
        let round_offset =
            (1 << (offset_bits - cp.round_1)) + (1 << (offset_bits - cp.round_1 - 1));
        let mut row_res = [0i32; MAX_SB_SIZE as usize];
        for y in 0..h_usize {
            convolve_2d_dist_wtd_vert_sums(
                &im_block,
                w_usize,
                y,
                w_usize,
                y_filter,
                offset_bits,
                cp.round_1,
                &mut row_res,
            );
            let conv_ptr = cp.dst.offset(y as isize * dst16_stride);
            if cp.do_average != 0 {
                let conv_row = core::slice::from_raw_parts(conv_ptr, w_usize);
                let dst_row = core::slice::from_raw_parts_mut(
                    dst.offset(y as isize * dst_stride).cast::<MaybeUninit<T>>(),
                    w_usize,
                );
                convolve_dist_wtd_combine_row(
                    &row_res[..w_usize],
                    conv_row,
                    dst_row,
                    &cp,
                    round_offset,
                    bits,
                    bd,
                );
            } else {
                let conv_row = core::slice::from_raw_parts_mut(
                    conv_ptr.cast::<MaybeUninit<CONV_BUF_TYPE>>(),
                    w_usize,
                );
                store_conv_row(&row_res[..w_usize], conv_row);
            }
        }
    } else {
        for y in 0..h_usize {
            let dst_row = core::slice::from_raw_parts_mut(
                dst.offset(y as isize * dst_stride).cast::<MaybeUninit<T>>(),
                w_usize,
            );
            convolve_2d_sr_vert_row(
                &im_block,
                w_usize,
                y,
                dst_row,
                y_filter,
                offset_bits,
                cp.round_1,
                bits,
                bd,
            );
        }
    }
}

// SAFETY: caller guarantees `src`, `dst`, `filter_params_x`, `filter_params_y`,
// and `conv_params` satisfy `convolve_2d_raw::<u8, false>` preconditions.
pub unsafe extern "C-unwind" fn av1_convolve_2d_sr_c(
    src: *const u8,
    src_stride: i32,
    dst: *mut u8,
    dst_stride: i32,
    w: i32,
    h: i32,
    filter_params_x: *const InterpFilterParams,
    filter_params_y: *const InterpFilterParams,
    subpel_x_qn: i32,
    subpel_y_qn: i32,
    conv_params: *mut ConvolveParams,
) {
    convolve_2d_raw::<u8, false>(
        src,
        src_stride,
        dst,
        dst_stride,
        w,
        h,
        filter_params_x,
        filter_params_y,
        subpel_x_qn,
        subpel_y_qn,
        conv_params,
        8,
    );
}

// SAFETY: caller guarantees `filter_params_y` is valid with `taps <= 12`, `src`
// covers `h + taps - 1` readable rows of `w` `T` starting at `-fo_vert`, and
// `dst` / `conv_params.dst` cover `h x w` rows per `IS_DIST_WTD` and
// `do_average`, not aliasing `src`.
#[allow(clippy::too_many_arguments)]
unsafe fn convolve_y_raw<T: ConvPixel, const IS_DIST_WTD: bool>(
    src: *const T,
    src_stride: i32,
    dst: *mut T,
    dst_stride: i32,
    w: i32,
    h: i32,
    filter_params_y: *const InterpFilterParams,
    subpel_y_qn: i32,
    conv_params: *const ConvolveParams,
    bd: i32,
) {
    let taps_y = (*filter_params_y).taps as usize;
    let fo_vert = (taps_y as isize) / 2 - 1;
    let y_filter_ptr =
        av1_get_interp_filter_subpel_kernel(filter_params_y, subpel_y_qn & SUBPEL_MASK);
    let y_filter = core::slice::from_raw_parts(y_filter_ptr, taps_y);

    if IS_DIST_WTD {
        let cp = *conv_params;
        let bits = FILTER_BITS - cp.round_0;
        let round_bits = 2 * FILTER_BITS - cp.round_0 - cp.round_1;
        if T::IS_HIGHBD {
            c_assert!(
                round_bits >= 0,
                c"round_bits >= 0",
                c"upstream/aom/av1/common/convolve.c",
                1038,
                c"av1_highbd_dist_wtd_convolve_y_c"
            );
            c_assert!(
                bits >= 0,
                c"bits >= 0",
                c"upstream/aom/av1/common/convolve.c",
                1039,
                c"av1_highbd_dist_wtd_convolve_y_c"
            );
        }
        if w <= 0 || h <= 0 {
            return;
        }
        let w_usize = w as usize;
        let h_usize = h as usize;
        let src_stride = src_stride as isize;
        let dst_stride = dst_stride as isize;
        let dst16_stride = cp.dst_stride as isize;
        let offset_bits = bd + 2 * FILTER_BITS - cp.round_0;
        let round_offset =
            (1 << (offset_bits - cp.round_1)) + (1 << (offset_bits - cp.round_1 - 1));
        let mut row_res = [0i32; MAX_SB_SIZE as usize];
        let mut src_rows: [&[T]; 12] = [&[]; 12];
        for y in 0..h_usize {
            for (k, slot) in src_rows.iter_mut().enumerate().take(taps_y) {
                *slot = core::slice::from_raw_parts(
                    src.offset((y as isize - fo_vert + k as isize) * src_stride),
                    w_usize,
                );
            }
            convolve_y_dist_wtd_sums(
                &src_rows[..taps_y],
                w_usize,
                y_filter,
                bits,
                cp.round_1,
                round_offset,
                &mut row_res,
            );
            let conv_ptr = cp.dst.offset(y as isize * dst16_stride);
            if cp.do_average != 0 {
                let conv_row = core::slice::from_raw_parts(conv_ptr, w_usize);
                let dst_row = core::slice::from_raw_parts_mut(
                    dst.offset(y as isize * dst_stride).cast::<MaybeUninit<T>>(),
                    w_usize,
                );
                convolve_dist_wtd_combine_row(
                    &row_res[..w_usize],
                    conv_row,
                    dst_row,
                    &cp,
                    round_offset,
                    round_bits,
                    bd,
                );
            } else {
                let conv_row = core::slice::from_raw_parts_mut(
                    conv_ptr.cast::<MaybeUninit<CONV_BUF_TYPE>>(),
                    w_usize,
                );
                store_conv_row(&row_res[..w_usize], conv_row);
            }
        }
    } else {
        if w <= 0 || h <= 0 {
            return;
        }
        let w_usize = w as usize;
        let h_usize = h as usize;
        let src_stride = src_stride as isize;
        let dst_stride = dst_stride as isize;
        let mut src_rows: [&[T]; 12] = [&[]; 12];
        for y in 0..h_usize {
            for (k, slot) in src_rows.iter_mut().enumerate().take(taps_y) {
                *slot = core::slice::from_raw_parts(
                    src.offset((y as isize - fo_vert + k as isize) * src_stride),
                    w_usize,
                );
            }
            let dst_row = core::slice::from_raw_parts_mut(
                dst.offset(y as isize * dst_stride).cast::<MaybeUninit<T>>(),
                w_usize,
            );
            convolve_y_sr_row(&src_rows[..taps_y], dst_row, y_filter, bd);
        }
    }
}

// SAFETY: caller guarantees `src`, `dst`, and `filter_params_y` satisfy
// `convolve_y_raw::<u8, false>` preconditions.
pub unsafe extern "C-unwind" fn av1_convolve_y_sr_c(
    src: *const u8,
    src_stride: i32,
    dst: *mut u8,
    dst_stride: i32,
    w: i32,
    h: i32,
    filter_params_y: *const InterpFilterParams,
    subpel_y_qn: i32,
) {
    convolve_y_raw::<u8, false>(
        src,
        src_stride,
        dst,
        dst_stride,
        w,
        h,
        filter_params_y,
        subpel_y_qn,
        core::ptr::null(),
        8,
    );
}

// SAFETY: caller guarantees `filter_params_x` and `conv_params` are valid,
// `src` covers `h` readable rows of `w + taps - 1` `T` starting at `-fo_horiz`,
// and `dst` / `conv_params.dst` cover `h x w` rows per `IS_DIST_WTD` and
// `do_average`, not aliasing `src`.
#[allow(clippy::too_many_arguments)]
unsafe fn convolve_x_raw<T: ConvPixel, const IS_DIST_WTD: bool>(
    src: *const T,
    src_stride: i32,
    dst: *mut T,
    dst_stride: i32,
    w: i32,
    h: i32,
    filter_params_x: *const InterpFilterParams,
    subpel_x_qn: i32,
    conv_params: *mut ConvolveParams,
    bd: i32,
) {
    let cp = *conv_params;
    let taps_x = (*filter_params_x).taps as usize;
    let fo_horiz = (taps_x as isize) / 2 - 1;

    if IS_DIST_WTD {
        let bits = FILTER_BITS - cp.round_1;
        let round_bits = 2 * FILTER_BITS - cp.round_0 - cp.round_1;
        if T::IS_HIGHBD {
            c_assert!(
                round_bits >= 0,
                c"round_bits >= 0",
                c"upstream/aom/av1/common/convolve.c",
                990,
                c"av1_highbd_dist_wtd_convolve_x_c"
            );
            c_assert!(
                bits >= 0,
                c"bits >= 0",
                c"upstream/aom/av1/common/convolve.c",
                991,
                c"av1_highbd_dist_wtd_convolve_x_c"
            );
        }
        if w <= 0 || h <= 0 {
            return;
        }
        let w_usize = w as usize;
        let h_usize = h as usize;
        let src_stride = src_stride as isize;
        let dst_stride = dst_stride as isize;
        let dst16_stride = cp.dst_stride as isize;
        let offset_bits = bd + 2 * FILTER_BITS - cp.round_0;
        let round_offset =
            (1 << (offset_bits - cp.round_1)) + (1 << (offset_bits - cp.round_1 - 1));
        let x_filter_ptr =
            av1_get_interp_filter_subpel_kernel(filter_params_x, subpel_x_qn & SUBPEL_MASK);
        let x_filter = core::slice::from_raw_parts(x_filter_ptr, taps_x);
        let src_row_len = w_usize + taps_x - 1;
        let mut row_res = [0i32; MAX_SB_SIZE as usize];
        for y in 0..h_usize {
            let src_row = core::slice::from_raw_parts(
                src.offset(y as isize * src_stride - fo_horiz),
                src_row_len,
            );
            convolve_x_dist_wtd_sums(
                src_row,
                w_usize,
                x_filter,
                cp.round_0,
                bits,
                round_offset,
                &mut row_res,
            );
            let conv_ptr = cp.dst.offset(y as isize * dst16_stride);
            if cp.do_average != 0 {
                let conv_row = core::slice::from_raw_parts(conv_ptr, w_usize);
                let dst_row = core::slice::from_raw_parts_mut(
                    dst.offset(y as isize * dst_stride).cast::<MaybeUninit<T>>(),
                    w_usize,
                );
                convolve_dist_wtd_combine_row(
                    &row_res[..w_usize],
                    conv_row,
                    dst_row,
                    &cp,
                    round_offset,
                    round_bits,
                    bd,
                );
            } else {
                let conv_row = core::slice::from_raw_parts_mut(
                    conv_ptr.cast::<MaybeUninit<CONV_BUF_TYPE>>(),
                    w_usize,
                );
                store_conv_row(&row_res[..w_usize], conv_row);
            }
        }
    } else {
        let bits = FILTER_BITS - cp.round_0;
        c_assert!(
            bits >= 0,
            c"bits >= 0",
            c"upstream/aom/av1/common/convolve.c",
            165,
            c"convolve_x_raw"
        );
        c_assert!(
            7 - cp.round_1 >= 0 || cp.round_0 + cp.round_1 == 2 * 7,
            c"(FILTER_BITS - conv_params->round_1) >= 0 || ((conv_params->round_0 + conv_params->round_1) == 2 * FILTER_BITS)",
            c"upstream/aom/av1/common/convolve.c",
            167,
            c"convolve_x_raw"
        );
        if w <= 0 || h <= 0 {
            return;
        }
        let w_usize = w as usize;
        let h_usize = h as usize;
        let src_stride = src_stride as isize;
        let dst_stride = dst_stride as isize;
        let x_filter_ptr =
            av1_get_interp_filter_subpel_kernel(filter_params_x, subpel_x_qn & SUBPEL_MASK);
        let x_filter = core::slice::from_raw_parts(x_filter_ptr, taps_x);
        let src_row_len = w_usize + taps_x - 1;
        for y in 0..h_usize {
            let src_row = core::slice::from_raw_parts(
                src.offset(y as isize * src_stride - fo_horiz),
                src_row_len,
            );
            let dst_row = core::slice::from_raw_parts_mut(
                dst.offset(y as isize * dst_stride).cast::<MaybeUninit<T>>(),
                w_usize,
            );
            convolve_x_sr_row(src_row, dst_row, x_filter, cp.round_0, bits, bd);
        }
    }
}

// SAFETY: caller guarantees `src`, `dst`, `filter_params_x`, and `conv_params`
// satisfy `convolve_x_raw::<u8, false>` preconditions.
pub unsafe extern "C-unwind" fn av1_convolve_x_sr_c(
    src: *const u8,
    src_stride: i32,
    dst: *mut u8,
    dst_stride: i32,
    w: i32,
    h: i32,
    filter_params_x: *const InterpFilterParams,
    subpel_x_qn: i32,
    conv_params: *mut ConvolveParams,
) {
    convolve_x_raw::<u8, false>(
        src,
        src_stride,
        dst,
        dst_stride,
        w,
        h,
        filter_params_x,
        subpel_x_qn,
        conv_params,
        8,
    );
}

// SAFETY: caller guarantees `filter_params_x`, `filter_params_y`, and
// `conv_params` are valid for 2-tap IntraBC convolution, `src` covers `h + 1`
// readable rows of `w + 1` `u8` at `src_stride`, and `dst` covers `h` writable
// (possibly uninitialized) rows of `w` `u8` at `dst_stride` not aliasing `src`.
pub unsafe extern "C-unwind" fn av1_convolve_2d_sr_intrabc_c(
    src: *const u8,
    src_stride: i32,
    dst: *mut u8,
    dst_stride: i32,
    w: i32,
    h: i32,
    filter_params_x: *const InterpFilterParams,
    filter_params_y: *const InterpFilterParams,
    subpel_x_qn: i32,
    subpel_y_qn: i32,
    conv_params: *mut ConvolveParams,
) {
    let cp = *conv_params;
    c_assert!(
        subpel_x_qn == 8,
        c"subpel_x_qn == 8",
        c"upstream/aom/av1/common/convolve.c",
        198,
        c"av1_convolve_2d_sr_intrabc_c"
    );
    c_assert!(
        subpel_y_qn == 8,
        c"subpel_y_qn == 8",
        c"upstream/aom/av1/common/convolve.c",
        199,
        c"av1_convolve_2d_sr_intrabc_c"
    );
    c_assert!(
        (*filter_params_x).taps as i32 == 2 && (*filter_params_y).taps as i32 == 2,
        c"filter_params_x->taps == 2 && filter_params_y->taps == 2",
        c"upstream/aom/av1/common/convolve.c",
        200,
        c"av1_convolve_2d_sr_intrabc_c"
    );
    c_assert!(
        cp.round_0 + cp.round_1 == 2 * 7,
        c"(conv_params->round_0 + conv_params->round_1) == 2 * FILTER_BITS",
        c"upstream/aom/av1/common/convolve.c",
        201,
        c"av1_convolve_2d_sr_intrabc_c"
    );
    c_assert!(
        w <= (1 << 7) && h <= (1 << 7),
        c"w <= MAX_SB_SIZE && h <= MAX_SB_SIZE",
        c"upstream/aom/av1/common/convolve.c",
        211,
        c"av1_convolve_2d_sr_intrabc_c"
    );
    if w <= 0 || h <= 0 {
        return;
    }
    let w_usize = w as usize;
    let h_usize = h as usize;
    let src_stride = src_stride as isize;
    let dst_stride = dst_stride as isize;
    let mut im_block = [0i16; 17792];
    for y in 0..=h_usize {
        let src_row = core::slice::from_raw_parts(src.offset(y as isize * src_stride), w_usize + 1);
        intrabc_2d_horiz_u8(src_row, &mut im_block[y * w_usize..(y + 1) * w_usize]);
    }
    for y in 0..h_usize {
        let row0 = &im_block[y * w_usize..(y + 1) * w_usize];
        let row1 = &im_block[(y + 1) * w_usize..(y + 2) * w_usize];
        let dst_row = core::slice::from_raw_parts_mut(
            dst.offset(y as isize * dst_stride)
                .cast::<MaybeUninit<u8>>(),
            w_usize,
        );
        intrabc_2d_vert_u8(row0, row1, dst_row);
    }
}

// SAFETY: caller guarantees `filter_params_y` is valid for 2-tap IntraBC, `src`
// covers `h + 1` readable rows of `w` `u8` at `src_stride`, and `dst` covers
// `h` writable (possibly uninitialized) rows of `w` `u8` at `dst_stride` not
// aliasing `src`.
pub unsafe extern "C-unwind" fn av1_convolve_y_sr_intrabc_c(
    src: *const u8,
    src_stride: i32,
    dst: *mut u8,
    dst_stride: i32,
    w: i32,
    h: i32,
    filter_params_y: *const InterpFilterParams,
    subpel_y_qn: i32,
) {
    c_assert!(
        subpel_y_qn == 8,
        c"subpel_y_qn == 8",
        c"upstream/aom/av1/common/convolve.c",
        250,
        c"av1_convolve_y_sr_intrabc_c"
    );
    c_assert!(
        (*filter_params_y).taps as i32 == 2,
        c"filter_params_y->taps == 2",
        c"upstream/aom/av1/common/convolve.c",
        251,
        c"av1_convolve_y_sr_intrabc_c"
    );
    if w <= 0 || h <= 0 {
        return;
    }
    let w_usize = w as usize;
    let src_stride = src_stride as isize;
    let dst_stride = dst_stride as isize;
    for y in 0..h as usize {
        let row0 = core::slice::from_raw_parts(src.offset(y as isize * src_stride), w_usize);
        let row1 = core::slice::from_raw_parts(src.offset((y as isize + 1) * src_stride), w_usize);
        let dst_row = core::slice::from_raw_parts_mut(
            dst.offset(y as isize * dst_stride)
                .cast::<MaybeUninit<u8>>(),
            w_usize,
        );
        intrabc_y_row(row0, row1, dst_row, 8);
    }
}

// SAFETY: caller guarantees `filter_params_x` and `conv_params` are valid for
// 2-tap IntraBC, `src` covers `h` readable rows of `w + 1` `u8` at
// `src_stride`, and `dst` covers `h` writable (possibly uninitialized) rows of
// `w` `u8` at `dst_stride` not aliasing `src`.
pub unsafe extern "C-unwind" fn av1_convolve_x_sr_intrabc_c(
    src: *const u8,
    src_stride: i32,
    dst: *mut u8,
    dst_stride: i32,
    w: i32,
    h: i32,
    filter_params_x: *const InterpFilterParams,
    subpel_x_qn: i32,
    conv_params: *mut ConvolveParams,
) {
    let cp = *conv_params;
    c_assert!(
        subpel_x_qn == 8,
        c"subpel_x_qn == 8",
        c"upstream/aom/av1/common/convolve.c",
        274,
        c"av1_convolve_x_sr_intrabc_c"
    );
    c_assert!(
        (*filter_params_x).taps as i32 == 2,
        c"filter_params_x->taps == 2",
        c"upstream/aom/av1/common/convolve.c",
        275,
        c"av1_convolve_x_sr_intrabc_c"
    );
    c_assert!(
        cp.round_0 + cp.round_1 == 2 * 7,
        c"(conv_params->round_0 + conv_params->round_1) == 2 * FILTER_BITS",
        c"upstream/aom/av1/common/convolve.c",
        276,
        c"av1_convolve_x_sr_intrabc_c"
    );
    if w <= 0 || h <= 0 {
        return;
    }
    let w_usize = w as usize;
    let src_stride = src_stride as isize;
    let dst_stride = dst_stride as isize;
    for y in 0..h as usize {
        let src_row = core::slice::from_raw_parts(src.offset(y as isize * src_stride), w_usize + 1);
        let dst_row = core::slice::from_raw_parts_mut(
            dst.offset(y as isize * dst_stride)
                .cast::<MaybeUninit<u8>>(),
            w_usize,
        );
        intrabc_x_row_u8(src_row, dst_row);
    }
}

// SAFETY: caller guarantees `src`, `dst`, `filter_params_x`, `filter_params_y`,
// and `conv_params` satisfy `convolve_2d_raw::<u8, true>` preconditions.
pub unsafe extern "C-unwind" fn av1_dist_wtd_convolve_2d_c(
    src: *const u8,
    src_stride: i32,
    dst: *mut u8,
    dst_stride: i32,
    w: i32,
    h: i32,
    filter_params_x: *const InterpFilterParams,
    filter_params_y: *const InterpFilterParams,
    subpel_x_qn: i32,
    subpel_y_qn: i32,
    conv_params: *mut ConvolveParams,
) {
    convolve_2d_raw::<u8, true>(
        src,
        src_stride,
        dst,
        dst_stride,
        w,
        h,
        filter_params_x,
        filter_params_y,
        subpel_x_qn,
        subpel_y_qn,
        conv_params,
        8,
    );
}

// SAFETY: caller guarantees `src`, `dst`, `filter_params_y`, and `conv_params`
// satisfy `convolve_y_raw::<u8, true>` preconditions.
pub unsafe extern "C-unwind" fn av1_dist_wtd_convolve_y_c(
    src: *const u8,
    src_stride: i32,
    dst: *mut u8,
    dst_stride: i32,
    w: i32,
    h: i32,
    filter_params_y: *const InterpFilterParams,
    subpel_y_qn: i32,
    conv_params: *mut ConvolveParams,
) {
    convolve_y_raw::<u8, true>(
        src,
        src_stride,
        dst,
        dst_stride,
        w,
        h,
        filter_params_y,
        subpel_y_qn,
        conv_params,
        8,
    );
}

// SAFETY: caller guarantees `src`, `dst`, `filter_params_x`, and `conv_params`
// satisfy `convolve_x_raw::<u8, true>` preconditions.
pub unsafe extern "C-unwind" fn av1_dist_wtd_convolve_x_c(
    src: *const u8,
    src_stride: i32,
    dst: *mut u8,
    dst_stride: i32,
    w: i32,
    h: i32,
    filter_params_x: *const InterpFilterParams,
    subpel_x_qn: i32,
    conv_params: *mut ConvolveParams,
) {
    convolve_x_raw::<u8, true>(
        src,
        src_stride,
        dst,
        dst_stride,
        w,
        h,
        filter_params_x,
        subpel_x_qn,
        conv_params,
        8,
    );
}

// SAFETY: caller guarantees `conv_params` is valid, `src` covers `h` readable
// rows of `w` `T` at `src_stride`, `conv_params.dst` covers `h x w`
// `CONV_BUF_TYPE` entries at `conv_params.dst_stride` (initialized when
// `do_average != 0`), and `dst` covers `h x w` writable `T` rows when
// `do_average != 0`, none aliasing each other.
#[allow(clippy::too_many_arguments)]
unsafe fn dist_wtd_convolve_2d_copy_raw<T: ConvPixel>(
    src: *const T,
    src_stride: i32,
    dst: *mut T,
    dst_stride: i32,
    w: i32,
    h: i32,
    conv_params: *mut ConvolveParams,
    bd: i32,
) {
    let cp = *conv_params;
    let bits = FILTER_BITS * 2 - cp.round_1 - cp.round_0;
    if T::IS_HIGHBD {
        c_assert!(
            bits >= 0,
            c"bits >= 0",
            c"upstream/aom/av1/common/convolve.c",
            1083,
            c"av1_highbd_dist_wtd_convolve_2d_copy_c"
        );
    }
    if w <= 0 || h <= 0 {
        return;
    }
    let w_usize = w as usize;
    let src_stride = src_stride as isize;
    let dst_stride = dst_stride as isize;
    let dst16_stride = cp.dst_stride as isize;
    let offset_bits = bd + 2 * FILTER_BITS - cp.round_0;
    let round_offset = (1 << (offset_bits - cp.round_1)) + (1 << (offset_bits - cp.round_1 - 1));
    let mut row_res = [0i32; MAX_SB_SIZE as usize];
    for y in 0..h as usize {
        let src_row = core::slice::from_raw_parts(src.offset(y as isize * src_stride), w_usize);
        convolve_copy_dist_wtd_sums(src_row, bits, round_offset, &mut row_res[..w_usize]);
        let conv_ptr = cp.dst.offset(y as isize * dst16_stride);
        if cp.do_average != 0 {
            let conv_row = core::slice::from_raw_parts(conv_ptr, w_usize);
            let dst_row = core::slice::from_raw_parts_mut(
                dst.offset(y as isize * dst_stride).cast::<MaybeUninit<T>>(),
                w_usize,
            );
            convolve_dist_wtd_combine_row(
                &row_res[..w_usize],
                conv_row,
                dst_row,
                &cp,
                round_offset,
                bits,
                bd,
            );
        } else {
            let conv_row = core::slice::from_raw_parts_mut(
                conv_ptr.cast::<MaybeUninit<CONV_BUF_TYPE>>(),
                w_usize,
            );
            store_conv_row(&row_res[..w_usize], conv_row);
        }
    }
}

// SAFETY: caller guarantees `src`, `dst`, and `conv_params` satisfy
// `dist_wtd_convolve_2d_copy_raw::<u8>` preconditions.
pub unsafe extern "C-unwind" fn av1_dist_wtd_convolve_2d_copy_c(
    src: *const u8,
    src_stride: i32,
    dst: *mut u8,
    dst_stride: i32,
    w: i32,
    h: i32,
    conv_params: *mut ConvolveParams,
) {
    dist_wtd_convolve_2d_copy_raw::<u8>(src, src_stride, dst, dst_stride, w, h, conv_params, 8);
}

// SAFETY: caller guarantees `filter_params_x`, `filter_params_y`, and
// `conv_params` are valid, `src` covers the scaled input window across `im_h`
// rows at `src_stride`, `dst` / `conv_params.dst` cover `h x w` rows per
// `is_compound` and `do_average`, and none alias `src`.
#[allow(clippy::too_many_arguments)]
unsafe fn convolve_2d_scale_raw<T: ConvPixel>(
    src: *const T,
    src_stride: i32,
    dst: *mut T,
    dst_stride: i32,
    w: i32,
    h: i32,
    filter_params_x: *const InterpFilterParams,
    filter_params_y: *const InterpFilterParams,
    subpel_x_qn: i32,
    x_step_qn: i32,
    subpel_y_qn: i32,
    y_step_qn: i32,
    conv_params: *mut ConvolveParams,
    bd: i32,
) {
    let cp = *conv_params;
    let bits = FILTER_BITS * 2 - cp.round_0 - cp.round_1;
    c_assert!(
        bits >= 0,
        c"bits >= 0",
        c"upstream/aom/av1/common/convolve.c",
        504,
        c"convolve_2d_scale_raw"
    );
    if w <= 0 || h <= 0 {
        return;
    }

    let w_usize = w as usize;
    let h_usize = h as usize;
    let taps_x = (*filter_params_x).taps as usize;
    let taps_y = (*filter_params_y).taps as usize;
    let fo_vert = (taps_y as isize) / 2 - 1;
    let fo_horiz = (taps_x as isize) / 2 - 1;
    let im_h =
        ((((h - 1) * y_step_qn + subpel_y_qn) >> SCALE_SUBPEL_BITS) + taps_y as i32) as usize;

    let src_stride = src_stride as isize;
    let dst_stride = dst_stride as isize;
    let dst16_stride = cp.dst_stride as isize;

    let x_filters_base = av1_get_interp_filter_subpel_kernel(filter_params_x, 0);
    let x_filters_table = core::slice::from_raw_parts(x_filters_base, (1 << 4) * taps_x);
    let (min_col, span_len) = col_span(
        subpel_x_qn,
        x_step_qn,
        w_usize,
        SCALE_SUBPEL_BITS,
        fo_horiz,
        taps_x,
    );

    let mut im_block = [0i16; 34304];
    for y in 0..im_h {
        let src_row = core::slice::from_raw_parts(
            src.offset((y as isize - fo_vert) * src_stride + min_col),
            span_len,
        );
        let im_row = &mut im_block[y * w_usize..(y + 1) * w_usize];
        convolve_2d_scale_horiz_row(
            src_row,
            min_col,
            im_row,
            x_filters_table,
            taps_x,
            fo_horiz,
            subpel_x_qn,
            x_step_qn,
            bd,
            cp.round_0,
        );
    }

    let offset_bits = bd + 2 * FILTER_BITS - cp.round_0;
    let round_offset = (1 << (offset_bits - cp.round_1)) + (1 << (offset_bits - cp.round_1 - 1));
    let mut row_res = [0i32; MAX_SB_SIZE as usize];
    let mut y_qn = subpel_y_qn;
    for y in 0..h_usize {
        let y_base = (y_qn >> SCALE_SUBPEL_BITS) as usize;
        let y_filter_idx = (y_qn & SCALE_SUBPEL_MASK) >> SCALE_EXTRA_BITS;
        c_assert!(
            y_filter_idx < (1 << 4),
            c"y_filter_idx < SUBPEL_SHIFTS",
            c"upstream/aom/av1/common/convolve.c",
            540,
            c"convolve_2d_scale_raw"
        );
        let y_filter_ptr = av1_get_interp_filter_subpel_kernel(filter_params_y, y_filter_idx);
        let y_filter = core::slice::from_raw_parts(y_filter_ptr, taps_y);
        convolve_2d_scale_vert_sums(
            &im_block,
            w_usize,
            y_base,
            w_usize,
            y_filter,
            offset_bits,
            cp.round_1,
            &mut row_res,
        );
        if cp.is_compound != 0 {
            let conv_ptr = cp.dst.offset(y as isize * dst16_stride);
            if cp.do_average != 0 {
                let conv_row = core::slice::from_raw_parts(conv_ptr, w_usize);
                let dst_row = core::slice::from_raw_parts_mut(
                    dst.offset(y as isize * dst_stride).cast::<MaybeUninit<T>>(),
                    w_usize,
                );
                convolve_dist_wtd_combine_row(
                    &row_res[..w_usize],
                    conv_row,
                    dst_row,
                    &cp,
                    round_offset,
                    bits,
                    bd,
                );
            } else {
                let conv_row = core::slice::from_raw_parts_mut(
                    conv_ptr.cast::<MaybeUninit<CONV_BUF_TYPE>>(),
                    w_usize,
                );
                store_conv_row(&row_res[..w_usize], conv_row);
            }
        } else {
            let dst_row = core::slice::from_raw_parts_mut(
                dst.offset(y as isize * dst_stride).cast::<MaybeUninit<T>>(),
                w_usize,
            );
            convolve_scale_store_single(&row_res[..w_usize], dst_row, round_offset, bits, bd);
        }
        y_qn += y_step_qn;
    }
}

// SAFETY: caller guarantees `src`, `dst`, `filter_params_x`, `filter_params_y`,
// and `conv_params` satisfy `convolve_2d_scale_raw::<u8>` preconditions.
pub unsafe extern "C-unwind" fn av1_convolve_2d_scale_c(
    src: *const u8,
    src_stride: i32,
    dst: *mut u8,
    dst_stride: i32,
    w: i32,
    h: i32,
    filter_params_x: *const InterpFilterParams,
    filter_params_y: *const InterpFilterParams,
    subpel_x_qn: i32,
    x_step_qn: i32,
    subpel_y_qn: i32,
    y_step_qn: i32,
    conv_params: *mut ConvolveParams,
) {
    convolve_2d_scale_raw::<u8>(
        src,
        src_stride,
        dst,
        dst_stride,
        w,
        h,
        filter_params_x,
        filter_params_y,
        subpel_x_qn,
        x_step_qn,
        subpel_y_qn,
        y_step_qn,
        conv_params,
        8,
    );
}

// SAFETY: caller guarantees `interp_filters` points to 2 valid
// `*const InterpFilterParams` pointers, `conv_params` is valid, and `src`/`dst`
// satisfy the selected 8-bit convolution kernel's preconditions.
pub unsafe extern "C-unwind" fn av1_convolve_2d_facade(
    src: *const u8,
    src_stride: i32,
    dst: *mut u8,
    dst_stride: i32,
    w: i32,
    h: i32,
    interp_filters: *mut *const InterpFilterParams,
    subpel_x_qn: i32,
    x_step_q4: i32,
    subpel_y_qn: i32,
    y_step_q4: i32,
    scaled: i32,
    conv_params: *mut ConvolveParams,
) {
    let filter_params_x = *interp_filters.offset(0);
    let filter_params_y = *interp_filters.offset(1);
    if (*filter_params_x).taps as i32 == 2 || (*filter_params_y).taps as i32 == 2 {
        c_assert!(
            (*filter_params_x).taps as i32 == 2 && (*filter_params_y).taps as i32 == 2,
            c"filter_params_x->taps == 2 && filter_params_y->taps == 2",
            c"upstream/aom/av1/common/convolve.c",
            655,
            c"av1_convolve_2d_facade"
        );
        c_assert!(
            scaled == 0,
            c"!scaled",
            c"upstream/aom/av1/common/convolve.c",
            656,
            c"av1_convolve_2d_facade"
        );
        if subpel_x_qn != 0 && subpel_y_qn != 0 {
            av1_convolve_2d_sr_intrabc_c(
                src,
                src_stride,
                dst,
                dst_stride,
                w,
                h,
                filter_params_x,
                filter_params_y,
                subpel_x_qn,
                subpel_y_qn,
                conv_params,
            );
            return;
        } else if subpel_x_qn != 0 {
            av1_convolve_x_sr_intrabc_c(
                src,
                src_stride,
                dst,
                dst_stride,
                w,
                h,
                filter_params_x,
                subpel_x_qn,
                conv_params,
            );
            return;
        } else if subpel_y_qn != 0 {
            av1_convolve_y_sr_intrabc_c(
                src,
                src_stride,
                dst,
                dst_stride,
                w,
                h,
                filter_params_y,
                subpel_y_qn,
            );
            return;
        }
    }
    if scaled != 0 {
        if (*conv_params).is_compound != 0 {
            c_assert!(
                !(*conv_params).dst.is_null(),
                c"conv_params->dst != NULL",
                c"upstream/aom/av1/common/convolve.c",
                585,
                c"convolve_2d_scale_wrapper"
            );
        }
        av1_convolve_2d_scale_c(
            src,
            src_stride,
            dst,
            dst_stride,
            w,
            h,
            filter_params_x,
            filter_params_y,
            subpel_x_qn,
            x_step_q4,
            subpel_y_qn,
            y_step_q4,
            conv_params,
        );
    } else if (*conv_params).is_compound != 0 {
        match (subpel_x_qn != 0, subpel_y_qn != 0) {
            (false, false) => {
                av1_dist_wtd_convolve_2d_copy_c(src, src_stride, dst, dst_stride, w, h, conv_params)
            }
            (true, false) => av1_dist_wtd_convolve_x_c(
                src,
                src_stride,
                dst,
                dst_stride,
                w,
                h,
                filter_params_x,
                subpel_x_qn,
                conv_params,
            ),
            (false, true) => av1_dist_wtd_convolve_y_c(
                src,
                src_stride,
                dst,
                dst_stride,
                w,
                h,
                filter_params_y,
                subpel_y_qn,
                conv_params,
            ),
            (true, true) => av1_dist_wtd_convolve_2d_c(
                src,
                src_stride,
                dst,
                dst_stride,
                w,
                h,
                filter_params_x,
                filter_params_y,
                subpel_x_qn,
                subpel_y_qn,
                conv_params,
            ),
        }
    } else {
        match (subpel_x_qn != 0, subpel_y_qn != 0) {
            (false, false) => {
                aom_convolve_copy_c(src, src_stride as isize, dst, dst_stride as isize, w, h)
            }
            (true, false) => av1_convolve_x_sr_c(
                src,
                src_stride,
                dst,
                dst_stride,
                w,
                h,
                filter_params_x,
                subpel_x_qn,
                conv_params,
            ),
            (false, true) => av1_convolve_y_sr_c(
                src,
                src_stride,
                dst,
                dst_stride,
                w,
                h,
                filter_params_y,
                subpel_y_qn,
            ),
            (true, true) => av1_convolve_2d_sr_c(
                src,
                src_stride,
                dst,
                dst_stride,
                w,
                h,
                filter_params_x,
                filter_params_y,
                subpel_x_qn,
                subpel_y_qn,
                conv_params,
            ),
        }
    }
}

// SAFETY: caller guarantees `src`, `dst`, `filter_params_x`, and `conv_params`
// satisfy `convolve_x_raw::<u16, false>` preconditions for bit depth `bd`.
pub unsafe extern "C-unwind" fn av1_highbd_convolve_x_sr_c(
    src: *const u16,
    src_stride: i32,
    dst: *mut u16,
    dst_stride: i32,
    w: i32,
    h: i32,
    filter_params_x: *const InterpFilterParams,
    subpel_x_qn: i32,
    conv_params: *mut ConvolveParams,
    bd: i32,
) {
    convolve_x_raw::<u16, false>(
        src,
        src_stride,
        dst,
        dst_stride,
        w,
        h,
        filter_params_x,
        subpel_x_qn,
        conv_params,
        bd,
    );
}

// SAFETY: caller guarantees `src`, `dst`, and `filter_params_y` satisfy
// `convolve_y_raw::<u16, false>` preconditions for bit depth `bd`.
pub unsafe extern "C-unwind" fn av1_highbd_convolve_y_sr_c(
    src: *const u16,
    src_stride: i32,
    dst: *mut u16,
    dst_stride: i32,
    w: i32,
    h: i32,
    filter_params_y: *const InterpFilterParams,
    subpel_y_qn: i32,
    bd: i32,
) {
    convolve_y_raw::<u16, false>(
        src,
        src_stride,
        dst,
        dst_stride,
        w,
        h,
        filter_params_y,
        subpel_y_qn,
        core::ptr::null(),
        bd,
    );
}

// SAFETY: caller guarantees `src`, `dst`, `filter_params_x`, `filter_params_y`,
// and `conv_params` satisfy `convolve_2d_raw::<u16, false>` preconditions for
// bit depth `bd`.
pub unsafe extern "C-unwind" fn av1_highbd_convolve_2d_sr_c(
    src: *const u16,
    src_stride: i32,
    dst: *mut u16,
    dst_stride: i32,
    w: i32,
    h: i32,
    filter_params_x: *const InterpFilterParams,
    filter_params_y: *const InterpFilterParams,
    subpel_x_qn: i32,
    subpel_y_qn: i32,
    conv_params: *mut ConvolveParams,
    bd: i32,
) {
    convolve_2d_raw::<u16, false>(
        src,
        src_stride,
        dst,
        dst_stride,
        w,
        h,
        filter_params_x,
        filter_params_y,
        subpel_x_qn,
        subpel_y_qn,
        conv_params,
        bd,
    );
}

// SAFETY: caller guarantees `filter_params_x`, `filter_params_y`, and
// `conv_params` are valid for highbd 2-tap IntraBC, `src` covers `h + 1`
// readable rows of `w + 1` `u16` at `src_stride`, and `dst` covers `h` writable
// (possibly uninitialized) rows of `w` `u16` at `dst_stride` not aliasing `src`.
pub unsafe extern "C-unwind" fn av1_highbd_convolve_2d_sr_intrabc_c(
    src: *const u16,
    src_stride: i32,
    dst: *mut u16,
    dst_stride: i32,
    w: i32,
    h: i32,
    filter_params_x: *const InterpFilterParams,
    filter_params_y: *const InterpFilterParams,
    subpel_x_qn: i32,
    subpel_y_qn: i32,
    conv_params: *mut ConvolveParams,
    bd: i32,
) {
    let cp = *conv_params;
    let bits = FILTER_BITS * 2 - cp.round_0 - cp.round_1;
    c_assert!(
        bits >= 0,
        c"bits >= 0",
        c"upstream/aom/av1/common/convolve.c",
        806,
        c"av1_highbd_convolve_2d_sr_intrabc_c"
    );
    c_assert!(
        subpel_x_qn == 8,
        c"subpel_x_qn == 8",
        c"upstream/aom/av1/common/convolve.c",
        807,
        c"av1_highbd_convolve_2d_sr_intrabc_c"
    );
    c_assert!(
        subpel_y_qn == 8,
        c"subpel_y_qn == 8",
        c"upstream/aom/av1/common/convolve.c",
        808,
        c"av1_highbd_convolve_2d_sr_intrabc_c"
    );
    c_assert!(
        (*filter_params_x).taps as i32 == 2 && (*filter_params_y).taps as i32 == 2,
        c"filter_params_x->taps == 2 && filter_params_y->taps == 2",
        c"upstream/aom/av1/common/convolve.c",
        809,
        c"av1_highbd_convolve_2d_sr_intrabc_c"
    );
    c_assert!(
        cp.round_0 + cp.round_1 == 2 * 7,
        c"(conv_params->round_0 + conv_params->round_1) == 2 * FILTER_BITS",
        c"upstream/aom/av1/common/convolve.c",
        810,
        c"av1_highbd_convolve_2d_sr_intrabc_c"
    );
    c_assert!(
        w <= (1 << 7) && h <= (1 << 7),
        c"w <= MAX_SB_SIZE && h <= MAX_SB_SIZE",
        c"upstream/aom/av1/common/convolve.c",
        820,
        c"av1_highbd_convolve_2d_sr_intrabc_c"
    );
    if w <= 0 || h <= 0 {
        return;
    }
    let w_usize = w as usize;
    let h_usize = h as usize;
    let src_stride = src_stride as isize;
    let dst_stride = dst_stride as isize;
    let mut im_block = [0i16; 17792];
    for y in 0..=h_usize {
        let src_row = core::slice::from_raw_parts(src.offset(y as isize * src_stride), w_usize + 1);
        intrabc_2d_horiz_u16(
            src_row,
            &mut im_block[y * w_usize..(y + 1) * w_usize],
            bd,
            cp.round_0,
        );
    }
    let offset_bits = bd + 2 * FILTER_BITS - cp.round_0;
    for y in 0..h_usize {
        let row0 = &im_block[y * w_usize..(y + 1) * w_usize];
        let row1 = &im_block[(y + 1) * w_usize..(y + 2) * w_usize];
        let dst_row = core::slice::from_raw_parts_mut(
            dst.offset(y as isize * dst_stride)
                .cast::<MaybeUninit<u16>>(),
            w_usize,
        );
        intrabc_2d_vert_u16(row0, row1, dst_row, offset_bits, cp.round_1, bits, bd);
    }
}

// SAFETY: caller guarantees `filter_params_y` is valid for 2-tap IntraBC, `src`
// covers `h + 1` readable rows of `w` `u16` at `src_stride`, and `dst` covers
// `h` writable (possibly uninitialized) rows of `w` `u16` at `dst_stride` not
// aliasing `src`.
pub unsafe extern "C-unwind" fn av1_highbd_convolve_y_sr_intrabc_c(
    src: *const u16,
    src_stride: i32,
    dst: *mut u16,
    dst_stride: i32,
    w: i32,
    h: i32,
    filter_params_y: *const InterpFilterParams,
    subpel_y_qn: i32,
    bd: i32,
) {
    c_assert!(
        subpel_y_qn == 8,
        c"subpel_y_qn == 8",
        c"upstream/aom/av1/common/convolve.c",
        862,
        c"av1_highbd_convolve_y_sr_intrabc_c"
    );
    c_assert!(
        (*filter_params_y).taps as i32 == 2,
        c"filter_params_y->taps == 2",
        c"upstream/aom/av1/common/convolve.c",
        863,
        c"av1_highbd_convolve_y_sr_intrabc_c"
    );
    if w <= 0 || h <= 0 {
        return;
    }
    let w_usize = w as usize;
    let src_stride = src_stride as isize;
    let dst_stride = dst_stride as isize;
    for y in 0..h as usize {
        let row0 = core::slice::from_raw_parts(src.offset(y as isize * src_stride), w_usize);
        let row1 = core::slice::from_raw_parts(src.offset((y as isize + 1) * src_stride), w_usize);
        let dst_row = core::slice::from_raw_parts_mut(
            dst.offset(y as isize * dst_stride)
                .cast::<MaybeUninit<u16>>(),
            w_usize,
        );
        intrabc_y_row(row0, row1, dst_row, bd);
    }
}

// SAFETY: caller guarantees `filter_params_x` and `conv_params` are valid for
// highbd 2-tap IntraBC, `src` covers `h` readable rows of `w + 1` `u16` at
// `src_stride`, and `dst` covers `h` writable (possibly uninitialized) rows of
// `w` `u16` at `dst_stride` not aliasing `src`.
pub unsafe extern "C-unwind" fn av1_highbd_convolve_x_sr_intrabc_c(
    src: *const u16,
    src_stride: i32,
    dst: *mut u16,
    dst_stride: i32,
    w: i32,
    h: i32,
    filter_params_x: *const InterpFilterParams,
    subpel_x_qn: i32,
    conv_params: *mut ConvolveParams,
    bd: i32,
) {
    let cp = *conv_params;
    let bits = FILTER_BITS - cp.round_0;
    c_assert!(
        bits >= 0,
        c"bits >= 0",
        c"upstream/aom/av1/common/convolve.c",
        886,
        c"av1_highbd_convolve_x_sr_intrabc_c"
    );
    c_assert!(
        subpel_x_qn == 8,
        c"subpel_x_qn == 8",
        c"upstream/aom/av1/common/convolve.c",
        887,
        c"av1_highbd_convolve_x_sr_intrabc_c"
    );
    c_assert!(
        (*filter_params_x).taps as i32 == 2,
        c"filter_params_x->taps == 2",
        c"upstream/aom/av1/common/convolve.c",
        888,
        c"av1_highbd_convolve_x_sr_intrabc_c"
    );
    c_assert!(
        cp.round_0 + cp.round_1 == 2 * 7,
        c"(conv_params->round_0 + conv_params->round_1) == 2 * FILTER_BITS",
        c"upstream/aom/av1/common/convolve.c",
        889,
        c"av1_highbd_convolve_x_sr_intrabc_c"
    );
    if w <= 0 || h <= 0 {
        return;
    }
    let w_usize = w as usize;
    let src_stride = src_stride as isize;
    let dst_stride = dst_stride as isize;
    for y in 0..h as usize {
        let src_row = core::slice::from_raw_parts(src.offset(y as isize * src_stride), w_usize + 1);
        let dst_row = core::slice::from_raw_parts_mut(
            dst.offset(y as isize * dst_stride)
                .cast::<MaybeUninit<u16>>(),
            w_usize,
        );
        intrabc_x_row_u16(src_row, dst_row, cp.round_0, bits, bd);
    }
}

// SAFETY: caller guarantees `src`, `dst`, `filter_params_x`, `filter_params_y`,
// and `conv_params` satisfy `convolve_2d_raw::<u16, true>` preconditions for
// bit depth `bd`.
pub unsafe extern "C-unwind" fn av1_highbd_dist_wtd_convolve_2d_c(
    src: *const u16,
    src_stride: i32,
    dst: *mut u16,
    dst_stride: i32,
    w: i32,
    h: i32,
    filter_params_x: *const InterpFilterParams,
    filter_params_y: *const InterpFilterParams,
    subpel_x_qn: i32,
    subpel_y_qn: i32,
    conv_params: *mut ConvolveParams,
    bd: i32,
) {
    convolve_2d_raw::<u16, true>(
        src,
        src_stride,
        dst,
        dst_stride,
        w,
        h,
        filter_params_x,
        filter_params_y,
        subpel_x_qn,
        subpel_y_qn,
        conv_params,
        bd,
    );
}

// SAFETY: caller guarantees `src`, `dst`, `filter_params_x`, and `conv_params`
// satisfy `convolve_x_raw::<u16, true>` preconditions for bit depth `bd`.
pub unsafe extern "C-unwind" fn av1_highbd_dist_wtd_convolve_x_c(
    src: *const u16,
    src_stride: i32,
    dst: *mut u16,
    dst_stride: i32,
    w: i32,
    h: i32,
    filter_params_x: *const InterpFilterParams,
    subpel_x_qn: i32,
    conv_params: *mut ConvolveParams,
    bd: i32,
) {
    convolve_x_raw::<u16, true>(
        src,
        src_stride,
        dst,
        dst_stride,
        w,
        h,
        filter_params_x,
        subpel_x_qn,
        conv_params,
        bd,
    );
}

// SAFETY: caller guarantees `src`, `dst`, `filter_params_y`, and `conv_params`
// satisfy `convolve_y_raw::<u16, true>` preconditions for bit depth `bd`.
pub unsafe extern "C-unwind" fn av1_highbd_dist_wtd_convolve_y_c(
    src: *const u16,
    src_stride: i32,
    dst: *mut u16,
    dst_stride: i32,
    w: i32,
    h: i32,
    filter_params_y: *const InterpFilterParams,
    subpel_y_qn: i32,
    conv_params: *mut ConvolveParams,
    bd: i32,
) {
    convolve_y_raw::<u16, true>(
        src,
        src_stride,
        dst,
        dst_stride,
        w,
        h,
        filter_params_y,
        subpel_y_qn,
        conv_params,
        bd,
    );
}

// SAFETY: caller guarantees `src`, `dst`, and `conv_params` satisfy
// `dist_wtd_convolve_2d_copy_raw::<u16>` preconditions for bit depth `bd`.
pub unsafe extern "C-unwind" fn av1_highbd_dist_wtd_convolve_2d_copy_c(
    src: *const u16,
    src_stride: i32,
    dst: *mut u16,
    dst_stride: i32,
    w: i32,
    h: i32,
    conv_params: *mut ConvolveParams,
    bd: i32,
) {
    dist_wtd_convolve_2d_copy_raw::<u16>(src, src_stride, dst, dst_stride, w, h, conv_params, bd);
}

// SAFETY: caller guarantees `src`, `dst`, `filter_params_x`, `filter_params_y`,
// and `conv_params` satisfy `convolve_2d_scale_raw::<u16>` preconditions for
// bit depth `bd`.
pub unsafe extern "C-unwind" fn av1_highbd_convolve_2d_scale_c(
    src: *const u16,
    src_stride: i32,
    dst: *mut u16,
    dst_stride: i32,
    w: i32,
    h: i32,
    filter_params_x: *const InterpFilterParams,
    filter_params_y: *const InterpFilterParams,
    subpel_x_qn: i32,
    x_step_qn: i32,
    subpel_y_qn: i32,
    y_step_qn: i32,
    conv_params: *mut ConvolveParams,
    bd: i32,
) {
    convolve_2d_scale_raw::<u16>(
        src,
        src_stride,
        dst,
        dst_stride,
        w,
        h,
        filter_params_x,
        filter_params_y,
        subpel_x_qn,
        x_step_qn,
        subpel_y_qn,
        y_step_qn,
        conv_params,
        bd,
    );
}

// SAFETY: caller guarantees `interp_filters` points to 2 valid
// `*const InterpFilterParams` pointers, `conv_params` is valid, and `src8`/
// `dst8` are `CONVERT_TO_BYTEPTR`-encoded `u16` buffers satisfying the selected
// highbd convolution kernel's preconditions for bit depth `bd`.
pub unsafe extern "C-unwind" fn av1_highbd_convolve_2d_facade(
    src8: *const u8,
    src_stride: i32,
    dst8: *mut u8,
    dst_stride: i32,
    w: i32,
    h: i32,
    interp_filters: *mut *const InterpFilterParams,
    subpel_x_qn: i32,
    x_step_q4: i32,
    subpel_y_qn: i32,
    y_step_q4: i32,
    scaled: i32,
    conv_params: *mut ConvolveParams,
    bd: i32,
) {
    let src = CONVERT_TO_SHORTPTR(src8);
    let dst = CONVERT_TO_SHORTPTR(dst8);
    let filter_params_x = *interp_filters.offset(0);
    let filter_params_y = *interp_filters.offset(1);
    if (*filter_params_x).taps as i32 == 2 || (*filter_params_y).taps as i32 == 2 {
        c_assert!(
            (*filter_params_x).taps as i32 == 2 && (*filter_params_y).taps as i32 == 2,
            c"filter_params_x->taps == 2 && filter_params_y->taps == 2",
            c"upstream/aom/av1/common/convolve.c",
            1264,
            c"av1_highbd_convolve_2d_facade"
        );
        c_assert!(
            scaled == 0,
            c"!scaled",
            c"upstream/aom/av1/common/convolve.c",
            1265,
            c"av1_highbd_convolve_2d_facade"
        );
        if subpel_x_qn != 0 && subpel_y_qn != 0 {
            av1_highbd_convolve_2d_sr_intrabc_c(
                src,
                src_stride,
                dst,
                dst_stride,
                w,
                h,
                filter_params_x,
                filter_params_y,
                subpel_x_qn,
                subpel_y_qn,
                conv_params,
                bd,
            );
            return;
        } else if subpel_x_qn != 0 {
            av1_highbd_convolve_x_sr_intrabc_c(
                src,
                src_stride,
                dst,
                dst_stride,
                w,
                h,
                filter_params_x,
                subpel_x_qn,
                conv_params,
                bd,
            );
            return;
        } else if subpel_y_qn != 0 {
            av1_highbd_convolve_y_sr_intrabc_c(
                src,
                src_stride,
                dst,
                dst_stride,
                w,
                h,
                filter_params_y,
                subpel_y_qn,
                bd,
            );
            return;
        }
    }
    if scaled != 0 {
        if (*conv_params).is_compound != 0 {
            c_assert!(
                !(*conv_params).dst.is_null(),
                c"conv_params->dst != NULL",
                c"upstream/aom/av1/common/convolve.c",
                1285,
                c"av1_highbd_convolve_2d_facade"
            );
        }
        av1_highbd_convolve_2d_scale_c(
            src,
            src_stride,
            dst,
            dst_stride,
            w,
            h,
            filter_params_x,
            filter_params_y,
            subpel_x_qn,
            x_step_q4,
            subpel_y_qn,
            y_step_q4,
            conv_params,
            bd,
        );
    } else if (*conv_params).is_compound != 0 {
        match (subpel_x_qn != 0, subpel_y_qn != 0) {
            (false, false) => av1_highbd_dist_wtd_convolve_2d_copy_c(
                src,
                src_stride,
                dst,
                dst_stride,
                w,
                h,
                conv_params,
                bd,
            ),
            (true, false) => av1_highbd_dist_wtd_convolve_x_c(
                src,
                src_stride,
                dst,
                dst_stride,
                w,
                h,
                filter_params_x,
                subpel_x_qn,
                conv_params,
                bd,
            ),
            (false, true) => av1_highbd_dist_wtd_convolve_y_c(
                src,
                src_stride,
                dst,
                dst_stride,
                w,
                h,
                filter_params_y,
                subpel_y_qn,
                conv_params,
                bd,
            ),
            (true, true) => av1_highbd_dist_wtd_convolve_2d_c(
                src,
                src_stride,
                dst,
                dst_stride,
                w,
                h,
                filter_params_x,
                filter_params_y,
                subpel_x_qn,
                subpel_y_qn,
                conv_params,
                bd,
            ),
        }
    } else {
        match (subpel_x_qn != 0, subpel_y_qn != 0) {
            (false, false) => {
                aom_highbd_convolve_copy_c(src, src_stride as isize, dst, dst_stride as isize, w, h)
            }
            (true, false) => av1_highbd_convolve_x_sr_c(
                src,
                src_stride,
                dst,
                dst_stride,
                w,
                h,
                filter_params_x,
                subpel_x_qn,
                conv_params,
                bd,
            ),
            (false, true) => av1_highbd_convolve_y_sr_c(
                src,
                src_stride,
                dst,
                dst_stride,
                w,
                h,
                filter_params_y,
                subpel_y_qn,
                bd,
            ),
            (true, true) => av1_highbd_convolve_2d_sr_c(
                src,
                src_stride,
                dst,
                dst_stride,
                w,
                h,
                filter_params_x,
                filter_params_y,
                subpel_x_qn,
                subpel_y_qn,
                conv_params,
                bd,
            ),
        }
    }
}

// SAFETY: caller guarantees `src` is aligned for `T` and covers the Wiener
// 8-tap padded input neighborhood around `w x h` at `src_stride`, `dst` is
// aligned for `T` and covers `h` writable (possibly uninitialized) rows of `w`
// `T` at `dst_stride` not aliasing `src`, `filter_x` and `filter_y` point to 8
// readable `i16` taps (or into a 256-byte-aligned `[InterpKernel; 16]` table
// when `x_step_q4`/`y_step_q4` is not a multiple of 16), and `conv_params` is
// valid.
#[allow(clippy::too_many_arguments)]
unsafe fn wiener_convolve_add_src_raw<T: ConvPixel>(
    src: *const T,
    src_stride: isize,
    dst: *mut T,
    dst_stride: isize,
    filter_x: *const i16,
    x_step_q4: i32,
    filter_y: *const i16,
    y_step_q4: i32,
    w: i32,
    h: i32,
    conv_params: *const WienerConvolveParams,
    bd: i32,
) {
    let cp = *conv_params;
    c_assert!(
        w <= (1 << 7),
        c"w <= MAX_SB_SIZE",
        c"upstream/aom/av1/common/convolve.c",
        1418,
        c"wiener_convolve_add_src_raw"
    );
    c_assert!(
        h <= (1 << 7),
        c"h <= MAX_SB_SIZE",
        c"upstream/aom/av1/common/convolve.c",
        1419,
        c"wiener_convolve_add_src_raw"
    );
    c_assert!(
        y_step_q4 <= 32,
        c"y_step_q4 <= 32",
        c"upstream/aom/av1/common/convolve.c",
        1420,
        c"wiener_convolve_add_src_raw"
    );
    c_assert!(
        x_step_q4 <= 32,
        c"x_step_q4 <= 32",
        c"upstream/aom/av1/common/convolve.c",
        1421,
        c"wiener_convolve_add_src_raw"
    );
    if T::IS_HIGHBD {
        c_assert!(
            bd + 7 - cp.round_0 + 2 <= 16,
            c"bd + FILTER_BITS - conv_params->round_0 + 2 <= 16",
            c"upstream/aom/av1/common/convolve.c",
            1503,
            c"av1_highbd_wiener_convolve_add_src_c"
        );
    }
    if w <= 0 || h <= 0 {
        return;
    }

    let w_usize = w as usize;
    let h_usize = h as usize;
    let half_tap = (SUBPEL_TAPS / 2 - 1) as isize;
    let temp_stride = MAX_SB_SIZE as usize;
    let mut temp = [0u16; 33664];

    let fixed_x = (x_step_q4 & SUBPEL_MASK) == 0;
    let fixed_y = (y_step_q4 & SUBPEL_MASK) == 0;
    let (y0_q4, y_filters_ptr) = if fixed_y {
        (0i32, core::ptr::null())
    } else {
        let base = get_filter_base(filter_y);
        (get_filter_offset(filter_y, base), base)
    };
    let intermediate_height = if T::IS_HIGHBD {
        (((h - 1) * y_step_q4 + y0_q4) >> SUBPEL_BITS) + SUBPEL_TAPS
    } else {
        (((h - 1) * y_step_q4 + y0_q4) >> SUBPEL_BITS) + SUBPEL_TAPS - 1
    } as usize;

    if fixed_x {
        let x_kernel: [i16; 8] = *(filter_x as *const [i16; 8]);
        let x_step_px = (x_step_q4 >> SUBPEL_BITS) as isize;
        let (min_col, span_len) = col_span(0, x_step_q4, w_usize, SUBPEL_BITS, half_tap, 8);
        for y in 0..intermediate_height {
            let src_row = core::slice::from_raw_parts(
                src.offset((y as isize - half_tap) * src_stride + min_col),
                span_len,
            );
            let temp_row = &mut temp[y * temp_stride..y * temp_stride + w_usize];
            wiener_horiz_row_fixed(
                src_row, min_col, temp_row, &x_kernel, x_step_px, cp.round_0, bd,
            );
        }
    } else {
        let x_base = get_filter_base(filter_x);
        let x0_q4 = get_filter_offset(filter_x, x_base);
        let x_filters = &*(x_base as *const [InterpKernel; 16]);
        let (min_col, span_len) = col_span(x0_q4, x_step_q4, w_usize, SUBPEL_BITS, half_tap, 8);
        for y in 0..intermediate_height {
            let src_row = core::slice::from_raw_parts(
                src.offset((y as isize - half_tap) * src_stride + min_col),
                span_len,
            );
            let temp_row = &mut temp[y * temp_stride..y * temp_stride + w_usize];
            wiener_horiz_row_table(
                src_row, min_col, temp_row, x_filters, x0_q4, x_step_q4, cp.round_0, bd,
            );
        }
    }

    if fixed_y {
        let y_kernel: [i16; 8] = *(filter_y as *const [i16; 8]);
        let y_step_px = (y_step_q4 >> SUBPEL_BITS) as usize;
        for y in 0..h_usize {
            let dst_row = core::slice::from_raw_parts_mut(
                dst.offset(y as isize * dst_stride).cast::<MaybeUninit<T>>(),
                w_usize,
            );
            wiener_vert_row(
                &temp,
                temp_stride,
                y * y_step_px,
                dst_row,
                &y_kernel,
                cp.round_1,
                bd,
            );
        }
    } else {
        let y_filters = &*(y_filters_ptr as *const [InterpKernel; 16]);
        let mut y_q4 = y0_q4;
        for y in 0..h_usize {
            let y_base = (y_q4 >> SUBPEL_BITS) as usize;
            let y_kernel = &y_filters[(y_q4 & SUBPEL_MASK) as usize];
            let dst_row = core::slice::from_raw_parts_mut(
                dst.offset(y as isize * dst_stride).cast::<MaybeUninit<T>>(),
                w_usize,
            );
            wiener_vert_row(
                &temp,
                temp_stride,
                y_base,
                dst_row,
                y_kernel,
                cp.round_1,
                bd,
            );
            y_q4 += y_step_q4;
        }
    }
}

// SAFETY: caller guarantees `src`, `dst`, `filter_x`, `filter_y`, and
// `conv_params` satisfy `wiener_convolve_add_src_raw::<u8>` preconditions.
pub unsafe extern "C-unwind" fn av1_wiener_convolve_add_src_c(
    src: *const u8,
    src_stride: isize,
    dst: *mut u8,
    dst_stride: isize,
    filter_x: *const i16,
    x_step_q4: i32,
    filter_y: *const i16,
    y_step_q4: i32,
    w: i32,
    h: i32,
    conv_params: *const WienerConvolveParams,
) {
    wiener_convolve_add_src_raw::<u8>(
        src,
        src_stride,
        dst,
        dst_stride,
        filter_x,
        x_step_q4,
        filter_y,
        y_step_q4,
        w,
        h,
        conv_params,
        8,
    );
}

// SAFETY: caller guarantees `src` and `dst` are `CONVERT_TO_BYTEPTR`-encoded
// `u16` buffers and, with `filter_x`, `filter_y`, and `conv_params`, satisfy
// `wiener_convolve_add_src_raw::<u16>` preconditions for bit depth `bd`.
pub unsafe extern "C-unwind" fn av1_highbd_wiener_convolve_add_src_c(
    src: *const u8,
    src_stride: isize,
    dst: *mut u8,
    dst_stride: isize,
    filter_x: *const i16,
    x_step_q4: i32,
    filter_y: *const i16,
    y_step_q4: i32,
    w: i32,
    h: i32,
    conv_params: *const WienerConvolveParams,
    bd: i32,
) {
    wiener_convolve_add_src_raw::<u16>(
        CONVERT_TO_SHORTPTR(src),
        src_stride,
        CONVERT_TO_SHORTPTR(dst),
        dst_stride,
        filter_x,
        x_step_q4,
        filter_y,
        y_step_q4,
        w,
        h,
        conv_params,
        bd,
    );
}

#[inline]
pub(crate) extern "C-unwind" fn get_conv_params(
    do_average: i32,
    plane: i32,
    bd: i32,
) -> ConvolveParams {
    get_conv_params_no_round(do_average, plane, core::ptr::null_mut(), 0, 0, bd)
}

#[inline]
pub(crate) extern "C-unwind" fn get_conv_params_no_round(
    cmp_index: i32,
    plane: i32,
    dst: *mut CONV_BUF_TYPE,
    dst_stride: i32,
    is_compound: i32,
    bd: i32,
) -> ConvolveParams {
    let mut conv_params = ConvolveParams {
        do_average: 0,
        dst: core::ptr::null_mut(),
        dst_stride: 0,
        round_0: 0,
        round_1: 0,
        plane: 0,
        is_compound: 0,
        use_dist_wtd_comp_avg: 0,
        fwd_offset: 0,
        bck_offset: 0,
    };
    c_assert!(
        cmp_index == 0 || is_compound != 0,
        c"IMPLIES(cmp_index, is_compound)",
        c"upstream/aom/av1/common/convolve.h",
        73,
        c"get_conv_params_no_round"
    );
    conv_params.is_compound = is_compound;
    conv_params.use_dist_wtd_comp_avg = 0;
    conv_params.round_0 = ROUND0_BITS;
    conv_params.round_1 = if is_compound != 0 {
        COMPOUND_ROUND1_BITS
    } else {
        2 * FILTER_BITS - conv_params.round_0
    };
    let intbufrange = bd + FILTER_BITS - conv_params.round_0 + 2;
    c_assert!(
        !(bd < 12) || intbufrange <= 16,
        c"IMPLIES(bd < 12, intbufrange <= 16)",
        c"upstream/aom/av1/common/convolve.h",
        82,
        c"get_conv_params_no_round"
    );
    if intbufrange > 16 {
        conv_params.round_0 += intbufrange - 16;
        if is_compound == 0 {
            conv_params.round_1 -= intbufrange - 16;
        }
    }
    conv_params.dst = dst;
    conv_params.dst_stride = dst_stride;
    conv_params.plane = plane;
    conv_params.do_average = cmp_index;
    conv_params
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::av1::common::filter::av1_get_interp_filter_params_with_block_size;

    #[test]
    fn convolve_sr_x_y_2d_and_intrabc_8_10_12bit_negative_stride() {
        const W: usize = 8;
        const H: usize = 8;
        const PAD: usize = 4;
        const SSTRIDE: usize = W + 2 * PAD;
        const DSTRIDE: usize = 12;

        // SAFETY: `EIGHTTAP_REGULAR` is a valid `InterpFilter` value.
        let fp = unsafe {
            av1_get_interp_filter_params_with_block_size(EIGHTTAP_REGULAR as InterpFilter, 8)
        };
        let fp_bc_val = InterpFilterParams {
            filter_ptr: core::ptr::null(),
            taps: 2,
            interp_filter: BILINEAR,
        };
        let fp_bc = &raw const fp_bc_val;

        let mut src8 = [0u8; (H + 2 * PAD) * SSTRIDE];
        for r in 0..(H + 2 * PAD) {
            for c in 0..SSTRIDE {
                src8[r * SSTRIDE + c] = ((r * 29 + c * 17 + 7) & 0xff) as u8;
            }
        }
        let mut src8_rev = [0u8; (H + 2 * PAD) * SSTRIDE];
        for r in 0..(H + 2 * PAD) {
            src8_rev[(H + 2 * PAD - 1 - r) * SSTRIDE..(H + 2 * PAD - r) * SSTRIDE]
                .copy_from_slice(&src8[r * SSTRIDE..(r + 1) * SSTRIDE]);
        }
        let mut cp8 = get_conv_params_no_round(0, 0, core::ptr::null_mut(), 0, 0, 8);
        let mut pos_x = [MaybeUninit::<u8>::uninit(); H * DSTRIDE];
        let mut neg_x = [MaybeUninit::<u8>::uninit(); H * DSTRIDE];
        let mut pos_y = [MaybeUninit::<u8>::uninit(); H * DSTRIDE];
        let mut neg_y = [MaybeUninit::<u8>::uninit(); H * DSTRIDE];
        let mut pos_2d = [MaybeUninit::<u8>::uninit(); H * DSTRIDE];
        let mut neg_2d = [MaybeUninit::<u8>::uninit(); H * DSTRIDE];
        let mut bc_2d = [MaybeUninit::<u8>::uninit(); H * DSTRIDE];
        let mut bc_x = [MaybeUninit::<u8>::uninit(); H * DSTRIDE];
        let mut bc_y = [MaybeUninit::<u8>::uninit(); H * DSTRIDE];
        // SAFETY: `src8` and `src8_rev` have `PAD` border pixels on all sides around `H x W`,
        // and all destination arrays have `H` rows of `W` writable `u8` at stride `DSTRIDE`.
        unsafe {
            let s_pos = src8.as_ptr().add(PAD * SSTRIDE + PAD);
            let s_neg = src8_rev.as_ptr().add((PAD + H - 1) * SSTRIDE + PAD);
            av1_convolve_x_sr_c(
                s_pos,
                SSTRIDE as i32,
                pos_x.as_mut_ptr().cast(),
                DSTRIDE as i32,
                W as i32,
                H as i32,
                fp,
                5 << (RS_SCALE_SUBPEL_BITS - SUBPEL_BITS),
                &raw mut cp8,
            );
            av1_convolve_x_sr_c(
                s_neg,
                -(SSTRIDE as i32),
                neg_x.as_mut_ptr().add((H - 1) * DSTRIDE).cast(),
                -(DSTRIDE as i32),
                W as i32,
                H as i32,
                fp,
                5 << (RS_SCALE_SUBPEL_BITS - SUBPEL_BITS),
                &raw mut cp8,
            );
            av1_convolve_y_sr_c(
                s_pos,
                SSTRIDE as i32,
                pos_y.as_mut_ptr().cast(),
                DSTRIDE as i32,
                W as i32,
                H as i32,
                fp,
                7 << (RS_SCALE_SUBPEL_BITS - SUBPEL_BITS),
            );
            av1_convolve_y_sr_c(
                s_neg,
                -(SSTRIDE as i32),
                neg_y.as_mut_ptr().add((H - 1) * DSTRIDE).cast(),
                -(DSTRIDE as i32),
                W as i32,
                H as i32,
                fp,
                7 << (RS_SCALE_SUBPEL_BITS - SUBPEL_BITS),
            );
            av1_convolve_2d_sr_c(
                s_pos,
                SSTRIDE as i32,
                pos_2d.as_mut_ptr().cast(),
                DSTRIDE as i32,
                W as i32,
                H as i32,
                fp,
                fp,
                5 << (RS_SCALE_SUBPEL_BITS - SUBPEL_BITS),
                7 << (RS_SCALE_SUBPEL_BITS - SUBPEL_BITS),
                &raw mut cp8,
            );
            av1_convolve_2d_sr_c(
                s_neg,
                -(SSTRIDE as i32),
                neg_2d.as_mut_ptr().add((H - 1) * DSTRIDE).cast(),
                -(DSTRIDE as i32),
                W as i32,
                H as i32,
                fp,
                fp,
                5 << (RS_SCALE_SUBPEL_BITS - SUBPEL_BITS),
                7 << (RS_SCALE_SUBPEL_BITS - SUBPEL_BITS),
                &raw mut cp8,
            );
            av1_convolve_2d_sr_intrabc_c(
                s_pos,
                SSTRIDE as i32,
                bc_2d.as_mut_ptr().cast(),
                DSTRIDE as i32,
                W as i32,
                H as i32,
                fp_bc,
                fp_bc,
                8,
                8,
                &raw mut cp8,
            );
            av1_convolve_x_sr_intrabc_c(
                s_pos,
                SSTRIDE as i32,
                bc_x.as_mut_ptr().cast(),
                DSTRIDE as i32,
                W as i32,
                H as i32,
                fp_bc,
                8,
                &raw mut cp8,
            );
            av1_convolve_y_sr_intrabc_c(
                s_pos,
                SSTRIDE as i32,
                bc_y.as_mut_ptr().cast(),
                DSTRIDE as i32,
                W as i32,
                H as i32,
                fp_bc,
                8,
            );
        }
        for r in 0..H {
            for c in 0..W {
                // SAFETY: all destination entries in `0..H x 0..W` were written above.
                unsafe {
                    assert_eq!(
                        pos_x[r * DSTRIDE + c].assume_init(),
                        neg_x[(H - 1 - r) * DSTRIDE + c].assume_init()
                    );
                    assert_eq!(
                        pos_y[r * DSTRIDE + c].assume_init(),
                        neg_y[(H - 1 - r) * DSTRIDE + c].assume_init()
                    );
                    assert_eq!(
                        pos_2d[r * DSTRIDE + c].assume_init(),
                        neg_2d[(H - 1 - r) * DSTRIDE + c].assume_init()
                    );
                    let s00 = i32::from(src8[(PAD + r) * SSTRIDE + PAD + c]);
                    let s01 = i32::from(src8[(PAD + r) * SSTRIDE + PAD + c + 1]);
                    let s10 = i32::from(src8[(PAD + r + 1) * SSTRIDE + PAD + c]);
                    assert_eq!(
                        bc_x[r * DSTRIDE + c].assume_init(),
                        ((s00 + s01 + 1) >> 1) as u8
                    );
                    assert_eq!(
                        bc_y[r * DSTRIDE + c].assume_init(),
                        ((s00 + s10 + 1) >> 1) as u8
                    );
                    let _ = bc_2d[r * DSTRIDE + c].assume_init();
                }
            }
        }

        // High-bitdepth 8/10/12-bit 2D SR + IntraBC + dist_wtd compound checks.
        for bd in [8, 10, 12] {
            let max_val = (1u32 << bd) - 1;
            let mut src16 = [0u16; (H + 2 * PAD) * SSTRIDE];
            for r in 0..(H + 2 * PAD) {
                for c in 0..SSTRIDE {
                    src16[r * SSTRIDE + c] = (((r * 131 + c * 67 + 19) as u32) & max_val) as u16;
                }
            }
            let mut cp = get_conv_params_no_round(0, 0, core::ptr::null_mut(), 0, 0, bd);
            let mut out16 = [MaybeUninit::<u16>::uninit(); H * DSTRIDE];
            let mut out16_bc = [MaybeUninit::<u16>::uninit(); H * DSTRIDE];
            let mut conv_buf = [MaybeUninit::<CONV_BUF_TYPE>::uninit(); H * DSTRIDE];
            let mut comp_out = [MaybeUninit::<u16>::uninit(); H * DSTRIDE];
            let mut cp_comp =
                get_conv_params_no_round(0, 0, conv_buf.as_mut_ptr().cast(), DSTRIDE as i32, 1, bd);
            cp_comp.use_dist_wtd_comp_avg = 1;
            cp_comp.fwd_offset = 10;
            cp_comp.bck_offset = 6;
            // SAFETY: `src16` has `PAD` border pixels on all sides and all output arrays cover
            // `H x W` at `DSTRIDE`.
            unsafe {
                let s = src16.as_ptr().add(PAD * SSTRIDE + PAD);
                av1_highbd_convolve_2d_sr_c(
                    s,
                    SSTRIDE as i32,
                    out16.as_mut_ptr().cast(),
                    DSTRIDE as i32,
                    W as i32,
                    H as i32,
                    fp,
                    fp,
                    3 << (RS_SCALE_SUBPEL_BITS - SUBPEL_BITS),
                    9 << (RS_SCALE_SUBPEL_BITS - SUBPEL_BITS),
                    &raw mut cp,
                    bd,
                );
                av1_highbd_convolve_2d_sr_intrabc_c(
                    s,
                    SSTRIDE as i32,
                    out16_bc.as_mut_ptr().cast(),
                    DSTRIDE as i32,
                    W as i32,
                    H as i32,
                    fp_bc,
                    fp_bc,
                    8,
                    8,
                    &raw mut cp,
                    bd,
                );
                av1_highbd_dist_wtd_convolve_2d_c(
                    s,
                    SSTRIDE as i32,
                    comp_out.as_mut_ptr().cast(),
                    DSTRIDE as i32,
                    W as i32,
                    H as i32,
                    fp,
                    fp,
                    3 << (RS_SCALE_SUBPEL_BITS - SUBPEL_BITS),
                    9 << (RS_SCALE_SUBPEL_BITS - SUBPEL_BITS),
                    &raw mut cp_comp,
                    bd,
                );
                cp_comp.do_average = 1;
                av1_highbd_dist_wtd_convolve_2d_c(
                    s,
                    SSTRIDE as i32,
                    comp_out.as_mut_ptr().cast(),
                    DSTRIDE as i32,
                    W as i32,
                    H as i32,
                    fp,
                    fp,
                    3 << (RS_SCALE_SUBPEL_BITS - SUBPEL_BITS),
                    9 << (RS_SCALE_SUBPEL_BITS - SUBPEL_BITS),
                    &raw mut cp_comp,
                    bd,
                );
            }
            for r in 0..H {
                for c in 0..W {
                    // SAFETY: initialized by the highbd convolve calls above.
                    let sr = unsafe { out16[r * DSTRIDE + c].assume_init() };
                    let bc = unsafe { out16_bc[r * DSTRIDE + c].assume_init() };
                    let comp = unsafe { comp_out[r * DSTRIDE + c].assume_init() };
                    assert!(u32::from(sr) <= max_val);
                    assert!(u32::from(bc) <= max_val);
                    assert!((i32::from(sr) - i32::from(comp)).abs() <= 1);
                }
            }
        }
    }

    #[test]
    fn convolve_horiz_rs_scale_and_wiener_handle_identity_and_negative_stride() {
        const W: usize = 8;
        const H: usize = 8;
        const PAD: usize = 4;
        const SSTRIDE: usize = W + 2 * PAD;
        const DSTRIDE: usize = 12;

        let mut src8 = [0u8; (H + 2 * PAD) * SSTRIDE];
        for r in 0..(H + 2 * PAD) {
            for c in 0..SSTRIDE {
                src8[r * SSTRIDE + c] = ((r * 19 + c * 23 + 31) & 0xff) as u8;
            }
        }
        let mut src8_rev = [0u8; (H + 2 * PAD) * SSTRIDE];
        for r in 0..(H + 2 * PAD) {
            src8_rev[(H + 2 * PAD - 1 - r) * SSTRIDE..(H + 2 * PAD - r) * SSTRIDE]
                .copy_from_slice(&src8[r * SSTRIDE..(r + 1) * SSTRIDE]);
        }

        // Identity Wiener filter [0; 8] (since `wiener_convolve_add_src` adds 128*src) must
        // preserve input exactly; symmetric Wiener filter has sum 0, while RS filter sums to 128.
        let id_filter = [0i16; 8];
        let wiener_sym = [3i16, -7, 15, -22, 15, -7, 3, 0];
        let rs_filter = [[3i16, -7, 15, 106, 15, -7, 3, 0]; 64];
        let wcp = WienerConvolveParams {
            round_0: WIENER_ROUND0_BITS,
            round_1: 2 * FILTER_BITS - WIENER_ROUND0_BITS,
        };
        let mut id_out = [MaybeUninit::<u8>::uninit(); H * DSTRIDE];
        let mut sym_pos = [MaybeUninit::<u8>::uninit(); H * DSTRIDE];
        let mut sym_neg = [MaybeUninit::<u8>::uninit(); H * DSTRIDE];
        let mut rs_pos = [MaybeUninit::<u8>::uninit(); H * DSTRIDE];
        let mut rs_neg = [MaybeUninit::<u8>::uninit(); H * DSTRIDE];
        // SAFETY: `src8`/`src8_rev` have `PAD >= 4` border pixels on all sides around `H x W`,
        // and all output buffers cover `H x W` at stride +/-`DSTRIDE`.
        unsafe {
            let s_pos = src8.as_ptr().add(PAD * SSTRIDE + PAD);
            let s_neg = src8_rev.as_ptr().add((PAD + H - 1) * SSTRIDE + PAD);
            wiener_convolve_add_src_raw::<u8>(
                s_pos,
                SSTRIDE as isize,
                id_out.as_mut_ptr().cast(),
                DSTRIDE as isize,
                id_filter.as_ptr(),
                16,
                id_filter.as_ptr(),
                16,
                W as i32,
                H as i32,
                &raw const wcp,
                8,
            );
            wiener_convolve_add_src_raw::<u8>(
                s_pos,
                SSTRIDE as isize,
                sym_pos.as_mut_ptr().cast(),
                DSTRIDE as isize,
                wiener_sym.as_ptr(),
                16,
                wiener_sym.as_ptr(),
                16,
                W as i32,
                H as i32,
                &raw const wcp,
                8,
            );
            wiener_convolve_add_src_raw::<u8>(
                s_neg,
                -(SSTRIDE as isize),
                sym_neg.as_mut_ptr().add((H - 1) * DSTRIDE).cast(),
                -(DSTRIDE as isize),
                wiener_sym.as_ptr(),
                16,
                wiener_sym.as_ptr(),
                16,
                W as i32,
                H as i32,
                &raw const wcp,
                8,
            );
            av1_convolve_horiz_rs_c(
                s_pos,
                SSTRIDE as i32,
                rs_pos.as_mut_ptr().cast(),
                DSTRIDE as i32,
                W as i32,
                H as i32,
                rs_filter.as_ptr().cast(),
                0,
                1 << RS_SCALE_SUBPEL_BITS,
            );
            av1_convolve_horiz_rs_c(
                s_neg,
                -(SSTRIDE as i32),
                rs_neg.as_mut_ptr().add((H - 1) * DSTRIDE).cast(),
                -(DSTRIDE as i32),
                W as i32,
                H as i32,
                rs_filter.as_ptr().cast(),
                0,
                1 << RS_SCALE_SUBPEL_BITS,
            );
        }
        for r in 0..H {
            for c in 0..W {
                // SAFETY: initialized by the calls above.
                unsafe {
                    assert_eq!(
                        id_out[r * DSTRIDE + c].assume_init(),
                        src8[(PAD + r) * SSTRIDE + PAD + c]
                    );
                    assert_eq!(
                        sym_pos[r * DSTRIDE + c].assume_init(),
                        sym_neg[(H - 1 - r) * DSTRIDE + c].assume_init()
                    );
                    assert_eq!(
                        rs_pos[r * DSTRIDE + c].assume_init(),
                        rs_neg[(H - 1 - r) * DSTRIDE + c].assume_init()
                    );
                }
            }
        }

        // Highbd 10-bit & 12-bit Wiener via `wiener_convolve_add_src_raw::<u16>` (Miri-safe).
        for bd in [10, 12] {
            let max_val = (1u32 << bd) - 1;
            let round_0 = WIENER_ROUND0_BITS + if bd == 12 { 2 } else { 0 };
            let wcp_bd = WienerConvolveParams {
                round_0,
                round_1: 2 * FILTER_BITS - round_0,
            };
            let mut src16 = [0u16; (H + 2 * PAD) * SSTRIDE];
            for r in 0..(H + 2 * PAD) {
                for c in 0..SSTRIDE {
                    src16[r * SSTRIDE + c] = (((r * 173 + c * 91 + 43) as u32) & max_val) as u16;
                }
            }
            let mut out16 = [MaybeUninit::<u16>::uninit(); H * DSTRIDE];
            // SAFETY: `src16` has `PAD` border pixels and `out16` covers `H x W` at `DSTRIDE`.
            unsafe {
                wiener_convolve_add_src_raw::<u16>(
                    src16.as_ptr().add(PAD * SSTRIDE + PAD),
                    SSTRIDE as isize,
                    out16.as_mut_ptr().cast(),
                    DSTRIDE as isize,
                    id_filter.as_ptr(),
                    16,
                    id_filter.as_ptr(),
                    16,
                    W as i32,
                    H as i32,
                    &raw const wcp_bd,
                    bd,
                );
            }
            for r in 0..H {
                for c in 0..W {
                    // SAFETY: initialized above.
                    assert_eq!(
                        unsafe { out16[r * DSTRIDE + c].assume_init() },
                        src16[(PAD + r) * SSTRIDE + PAD + c]
                    );
                }
            }
        }
    }
}
