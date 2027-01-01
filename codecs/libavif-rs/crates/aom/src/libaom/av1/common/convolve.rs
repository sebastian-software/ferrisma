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

use crate::aom_dsp::aom_convolve::{aom_convolve_copy_c, aom_highbd_convolve_copy_c};
use crate::aom_dsp::aom_dsp_common::{clamp, clip_pixel, clip_pixel_highbd};
use crate::aom_ports::mem::CONVERT_TO_SHORTPTR;
use crate::platform::c_assert;
use crate::types::*;

trait ConvPixel: Copy {
    const IS_HIGHBD: bool;
    fn to_i32(self) -> i32;
    fn clip(v: i32, bd: i32) -> Self;
    fn finalize_2d_sr(res: i32, bits: i32, bd: i32) -> Self;
    fn intrabc_2d_horiz(src_row: &[Self], im_row: &mut [i16], bd: i32, round_0: i32);
    fn intrabc_2d_vert(
        row0: &[i16],
        row1: &[i16],
        dst_row: &mut [MaybeUninit<Self>],
        offset_bits: i32,
        round_1: i32,
        bits: i32,
        bd: i32,
    );
    fn intrabc_x(
        src_row: &[Self],
        dst_row: &mut [MaybeUninit<Self>],
        round_0: i32,
        bits: i32,
        bd: i32,
    );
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

    #[inline]
    fn intrabc_2d_horiz(src_row: &[Self], im_row: &mut [i16], _bd: i32, _round_0: i32) {
        intrabc_2d_horiz_u8(src_row, im_row);
    }

    #[inline]
    fn intrabc_2d_vert(
        row0: &[i16],
        row1: &[i16],
        dst_row: &mut [MaybeUninit<Self>],
        _offset_bits: i32,
        _round_1: i32,
        _bits: i32,
        _bd: i32,
    ) {
        intrabc_2d_vert_u8(row0, row1, dst_row);
    }

    #[inline]
    fn intrabc_x(
        src_row: &[Self],
        dst_row: &mut [MaybeUninit<Self>],
        _round_0: i32,
        _bits: i32,
        _bd: i32,
    ) {
        intrabc_x_row_u8(src_row, dst_row);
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

    #[inline]
    fn intrabc_2d_horiz(src_row: &[Self], im_row: &mut [i16], bd: i32, round_0: i32) {
        intrabc_2d_horiz_u16(src_row, im_row, bd, round_0);
    }

    #[inline]
    fn intrabc_2d_vert(
        row0: &[i16],
        row1: &[i16],
        dst_row: &mut [MaybeUninit<Self>],
        offset_bits: i32,
        round_1: i32,
        bits: i32,
        bd: i32,
    ) {
        intrabc_2d_vert_u16(row0, row1, dst_row, offset_bits, round_1, bits, bd);
    }

    #[inline]
    fn intrabc_x(
        src_row: &[Self],
        dst_row: &mut [MaybeUninit<Self>],
        round_0: i32,
        bits: i32,
        bd: i32,
    ) {
        intrabc_x_row_u16(src_row, dst_row, round_0, bits, bd);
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

mod raw_conv {
    use core::marker::PhantomData;
    use core::mem::MaybeUninit;

    use crate::aom_dsp::aom_convolve::{get_filter_base, get_filter_offset};
    use crate::av1::common::filter::av1_get_interp_filter_subpel_kernel;
    use crate::types::{
        ConvolveParams, InterpFilterParams, InterpKernel, WienerConvolveParams, CONV_BUF_TYPE,
        SUBPEL_MASK, UPSCALE_NORMATIVE_TAPS,
    };

    use super::{
        convolve_2d_safe, convolve_2d_scale_safe, convolve_2d_sr_intrabc_safe,
        convolve_horiz_rs_safe, convolve_x_safe, convolve_x_sr_intrabc_safe, convolve_y_safe,
        convolve_y_sr_intrabc_safe, dist_wtd_convolve_2d_copy_safe, select_facade_kind, spec_2d,
        spec_rect, spec_rs, spec_scale, spec_wiener, spec_x, spec_y, wiener_convolve_add_src_safe,
        ConvPixel, FacadeKind,
    };

    struct SrcSpec<T> {
        ptr: *const T,
        stride: isize,
        min_y: isize,
        end_y: isize,
        col_off: isize,
        row_len: usize,
    }

    struct DstSpec<T> {
        ptr: *mut T,
        stride: isize,
        h: usize,
        w: usize,
    }

    struct ConvBufSpec {
        ptr: *mut CONV_BUF_TYPE,
        stride: isize,
        h: usize,
        w: usize,
        has_conv: bool,
        conv_init: bool,
    }

    pub(super) struct SrcRows<'a, T>(SrcSpec<T>, PhantomData<&'a [T]>);
    pub(super) struct DstRows<'a, T>(DstSpec<T>, PhantomData<&'a mut [T]>);
    pub(super) struct ConvBufRows<'a>(ConvBufSpec, PhantomData<&'a mut [CONV_BUF_TYPE]>);

    pub(super) struct ConvSpec<T> {
        pub(super) src: *const T,
        pub(super) src_stride: isize,
        pub(super) src_min_y: isize,
        pub(super) src_end_y: isize,
        pub(super) src_col_off: isize,
        pub(super) src_row_len: usize,
        pub(super) dst: *mut T,
        pub(super) dst_stride: isize,
        pub(super) dst_h: usize,
        pub(super) dst_w: usize,
        pub(super) conv: *mut CONV_BUF_TYPE,
        pub(super) conv_stride: isize,
        pub(super) has_conv: bool,
        pub(super) conv_init: bool,
    }

    pub(super) enum WienerFilter<'a> {
        Fixed([i16; 8]),
        Table {
            offset_q4: i32,
            table: &'a [InterpKernel; 16],
        },
    }

    fn split_spec<T>(s: ConvSpec<T>) -> (SrcSpec<T>, DstSpec<T>, ConvBufSpec) {
        if s.src_min_y < s.src_end_y && s.src_row_len > 0 {
            assert!(!s.src.is_null() && s.src.is_aligned());
            assert!(s
                .src_min_y
                .checked_mul(s.src_stride)
                .and_then(|o| o.checked_add(s.src_col_off))
                .is_some());
            assert!((s.src_end_y - 1)
                .checked_mul(s.src_stride)
                .and_then(|o| o.checked_add(s.src_col_off))
                .is_some());
        } else {
            assert!(s.src_min_y <= s.src_end_y);
        }
        if s.dst_h > 0 && s.dst_w > 0 {
            assert!(!s.dst.is_null() && s.dst.is_aligned());
            assert!(isize::try_from(s.dst_h - 1)
                .ok()
                .and_then(|m| m.checked_mul(s.dst_stride))
                .is_some());
            if s.has_conv {
                assert!(!s.conv.is_null() && s.conv.is_aligned());
                assert!(isize::try_from(s.dst_h - 1)
                    .ok()
                    .and_then(|m| m.checked_mul(s.conv_stride))
                    .is_some());
            }
        }
        (
            SrcSpec {
                ptr: s.src,
                stride: s.src_stride,
                min_y: s.src_min_y,
                end_y: s.src_end_y,
                col_off: s.src_col_off,
                row_len: s.src_row_len,
            },
            DstSpec {
                ptr: s.dst,
                stride: s.dst_stride,
                h: s.dst_h,
                w: s.dst_w,
            },
            ConvBufSpec {
                ptr: s.conv,
                stride: s.conv_stride,
                h: s.dst_h,
                w: s.dst_w,
                has_conv: s.has_conv,
                conv_init: s.conv_init,
            },
        )
    }

    // SAFETY: caller guarantees `spec.src` covers readable rows `src_min_y..src_end_y` of
    // length `src_row_len` starting at `src_col_off` with stride `src_stride`; `spec.dst`
    // covers `dst_h x dst_w` writable elements at `dst_stride` not aliasing `src` or `conv`;
    // and when `has_conv`, `spec.conv` covers `dst_h x dst_w` `CONV_BUF_TYPE` entries at
    // `conv_stride` (initialized if `conv_init`).
    #[inline]
    pub(super) unsafe fn open<'a, T>(
        spec: ConvSpec<T>,
    ) -> (SrcRows<'a, T>, DstRows<'a, T>, ConvBufRows<'a>) {
        let (a, b, c) = split_spec(spec);
        (
            SrcRows(a, PhantomData),
            DstRows(b, PhantomData),
            ConvBufRows(c, PhantomData),
        )
    }

    impl<'a, T: Copy> SrcRows<'a, T> {
        #[inline]
        pub(super) fn row(&self, y: isize) -> &'a [T] {
            assert!(y >= self.0.min_y && y < self.0.end_y);
            if self.0.row_len == 0 {
                return &[];
            }
            let off = y * self.0.stride + self.0.col_off;
            // SAFETY: `y` is within `[min_y, end_y)` validated by `raw_conv::open`.
            unsafe { core::slice::from_raw_parts(self.0.ptr.offset(off), self.0.row_len) }
        }
    }

    impl<'a, T: Copy> DstRows<'a, T> {
        #[inline]
        pub(super) fn row_mut(&mut self, y: usize) -> &mut [MaybeUninit<T>] {
            assert!(y < self.0.h);
            if self.0.w == 0 {
                return &mut [];
            }
            let off = y as isize * self.0.stride;
            // SAFETY: `y < h` and `dst` is exclusively writable per `raw_conv::open`.
            unsafe { core::slice::from_raw_parts_mut(self.0.ptr.offset(off).cast(), self.0.w) }
        }
    }

    impl<'a> ConvBufRows<'a> {
        #[inline]
        pub(super) fn row(&self, y: usize) -> &[CONV_BUF_TYPE] {
            assert!(self.0.has_conv && self.0.conv_init && y < self.0.h);
            if self.0.w == 0 {
                return &[];
            }
            let off = y as isize * self.0.stride;
            // SAFETY: `y < h` and `conv` is initialized per `raw_conv::open`.
            unsafe { core::slice::from_raw_parts(self.0.ptr.offset(off), self.0.w) }
        }

        #[inline]
        pub(super) fn row_mut(&mut self, y: usize) -> &mut [MaybeUninit<CONV_BUF_TYPE>] {
            assert!(self.0.has_conv && y < self.0.h);
            if self.0.w == 0 {
                return &mut [];
            }
            let off = y as isize * self.0.stride;
            // SAFETY: `y < h` and `conv` is exclusively writable per `raw_conv::open`.
            unsafe { core::slice::from_raw_parts_mut(self.0.ptr.offset(off).cast(), self.0.w) }
        }
    }

    // SAFETY: caller guarantees `params` is valid and covers `subpel_idx..subpel_idx + count`.
    #[inline]
    pub(super) unsafe fn subpel_slice<'a>(
        params: *const InterpFilterParams,
        subpel_idx: i32,
        count: usize,
    ) -> &'a [i16] {
        let p = av1_get_interp_filter_subpel_kernel(params, subpel_idx);
        core::slice::from_raw_parts(p, (*params).taps as usize * count)
    }

    // SAFETY: caller guarantees `filter` points to 8 readable `i16`s when `(step_q4 & 15) == 0`,
    // or into a 256-byte-aligned `[InterpKernel; 16]` table otherwise.
    #[inline]
    pub(super) unsafe fn wiener_filter<'a>(filter: *const i16, step_q4: i32) -> WienerFilter<'a> {
        if (step_q4 & 15) == 0 {
            WienerFilter::Fixed(*(filter as *const [i16; 8]))
        } else {
            let b = get_filter_base(filter);
            let o = get_filter_offset(filter, b);
            WienerFilter::Table {
                offset_q4: o,
                table: &*(b as *const [InterpKernel; 16]),
            }
        }
    }

    pub(super) struct Buf<T> {
        pub(super) s: *const T,
        pub(super) ss: isize,
        pub(super) d: *mut T,
        pub(super) ds: isize,
        pub(super) w: i32,
        pub(super) h: i32,
    }

    pub(super) enum Op<T> {
        Sr2d(
            *const InterpFilterParams,
            *const InterpFilterParams,
            i32,
            i32,
            *mut ConvolveParams,
            i32,
        ),
        SrY(*const InterpFilterParams, i32, i32),
        SrX(*const InterpFilterParams, i32, *mut ConvolveParams, i32),
        I2d(
            *const InterpFilterParams,
            *const InterpFilterParams,
            i32,
            i32,
            *mut ConvolveParams,
            i32,
        ),
        IY(*const InterpFilterParams, i32, i32),
        IX(*const InterpFilterParams, i32, *mut ConvolveParams, i32),
        D2d(
            *const InterpFilterParams,
            *const InterpFilterParams,
            i32,
            i32,
            *mut ConvolveParams,
            i32,
        ),
        DY(*const InterpFilterParams, i32, *mut ConvolveParams, i32),
        DX(*const InterpFilterParams, i32, *mut ConvolveParams, i32),
        DC(*mut ConvolveParams, i32),
        Scale(
            *const InterpFilterParams,
            *const InterpFilterParams,
            i32,
            i32,
            i32,
            i32,
            *mut ConvolveParams,
            i32,
        ),
        Rs(*const i16, i32, i32, i32),
        Wiener(
            *const i16,
            i32,
            *const i16,
            i32,
            *const WienerConvolveParams,
            i32,
        ),
        Facade {
            flts: *mut *const InterpFilterParams,
            x: i32,
            xs: i32,
            y: i32,
            ys: i32,
            sc: i32,
            cp: *mut ConvolveParams,
            bd: i32,
            copy_fn: unsafe extern "C-unwind" fn(*const T, isize, *mut T, isize, i32, i32),
        },
    }

    pub(super) struct ConvCall<T> {
        b: Buf<T>,
        op: Op<T>,
    }

    impl<T: ConvPixel> ConvCall<T> {
        // SAFETY: caller guarantees `b` buffers and all raw pointers in `op` satisfy the
        // preconditions of the selected convolution kernel.
        #[inline(always)]
        pub(super) unsafe fn new(b: Buf<T>, op: Op<T>) -> Self {
            Self { b, op }
        }

        #[inline(always)]
        pub(super) fn exec(self) {
            let b = self.b;
            let op = match self.op {
                Op::Facade {
                    flts,
                    x,
                    xs,
                    y,
                    ys,
                    sc,
                    cp,
                    bd,
                    copy_fn,
                } => {
                    // SAFETY: `ConvCall::new` guarantees `flts` points to 2 valid filter params
                    // and `cp` is valid for reading `ConvolveParams`.
                    let (fx, fy, cp_v) = unsafe { (*flts, *flts.add(1), *cp) };
                    // SAFETY: `ConvCall::new` guarantees `fx` and `fy` are valid filter params.
                    let (tx, ty) = unsafe { ((*fx).taps as i32, (*fy).taps as i32) };
                    match select_facade_kind(
                        tx,
                        ty,
                        x,
                        y,
                        sc,
                        cp_v.is_compound,
                        cp_v.dst.is_null(),
                        T::IS_HIGHBD,
                    ) {
                        FacadeKind::Copy => {
                            // SAFETY: `ConvCall::new` guarantees `b` satisfies `copy_fn`.
                            unsafe { copy_fn(b.s, b.ss, b.d, b.ds, b.w, b.h) };
                            return;
                        }
                        FacadeKind::Intrabc2d => Op::I2d(fx, fy, x, y, cp, bd),
                        FacadeKind::IntrabcX => Op::IX(fx, x, cp, bd),
                        FacadeKind::IntrabcY => Op::IY(fy, y, bd),
                        FacadeKind::Scale => Op::Scale(fx, fy, x, xs, y, ys, cp, bd),
                        FacadeKind::DistWtdCopy => Op::DC(cp, bd),
                        FacadeKind::DistWtdX => Op::DX(fx, x, cp, bd),
                        FacadeKind::DistWtdY => Op::DY(fy, y, cp, bd),
                        FacadeKind::DistWtd2d => Op::D2d(fx, fy, x, y, cp, bd),
                        FacadeKind::SrX => Op::SrX(fx, x, cp, bd),
                        FacadeKind::SrY => Op::SrY(fy, y, bd),
                        FacadeKind::Sr2d => Op::Sr2d(fx, fy, x, y, cp, bd),
                    }
                }
                other => other,
            };

            let (cp_p, fx_q, fy_q) = match op {
                Op::Sr2d(fx, fy, x, y, cp, _) | Op::D2d(fx, fy, x, y, cp, _) => (
                    cp,
                    Some((fx, x & SUBPEL_MASK, 1)),
                    Some((fy, y & SUBPEL_MASK, 1)),
                ),
                Op::SrY(fy, y, _) => (core::ptr::null_mut(), None, Some((fy, y & SUBPEL_MASK, 1))),
                Op::DY(fy, y, cp, _) => (cp, None, Some((fy, y & SUBPEL_MASK, 1))),
                Op::SrX(fx, x, cp, _) | Op::DX(fx, x, cp, _) => {
                    (cp, Some((fx, x & SUBPEL_MASK, 1)), None)
                }
                Op::I2d(fx, fy, _, _, cp, _) => (cp, Some((fx, 0, 0)), Some((fy, 0, 0))),
                Op::IY(fy, _, _) => (core::ptr::null_mut(), None, Some((fy, 0, 0))),
                Op::IX(fx, _, cp, _) => (cp, Some((fx, 0, 0)), None),
                Op::DC(cp, _) => (cp, None, None),
                Op::Scale(fx, fy, _, _, _, _, cp, _) => (cp, Some((fx, 0, 16)), Some((fy, 0, 16))),
                Op::Rs(..) | Op::Wiener(..) | Op::Facade { .. } => {
                    (core::ptr::null_mut(), None, None)
                }
            };

            let cp_opt = if cp_p.is_null() {
                None
            } else {
                // SAFETY: `ConvCall::new` guarantees non-null `cp_p` points to valid `ConvolveParams`.
                Some(unsafe { *cp_p })
            };
            let (tx, xf) = match fx_q {
                Some((p, idx, cnt)) => {
                    // SAFETY: `ConvCall::new` guarantees `p` is valid (and covers `cnt` filters when `cnt > 0`).
                    unsafe {
                        (
                            (*p).taps as i32,
                            if cnt > 0 {
                                subpel_slice(p, idx, cnt)
                            } else {
                                &[]
                            },
                        )
                    }
                }
                None => (0, &[][..]),
            };
            let (ty, yf) = match fy_q {
                Some((p, idx, cnt)) => {
                    // SAFETY: `ConvCall::new` guarantees `p` is valid (and covers `cnt` filters when `cnt > 0`).
                    unsafe {
                        (
                            (*p).taps as i32,
                            if cnt > 0 {
                                subpel_slice(p, idx, cnt)
                            } else {
                                &[]
                            },
                        )
                    }
                }
                None => (0, &[][..]),
            };

            let b2 = (b.s, b.ss as i32, b.d, b.ds as i32, b.w, b.h);
            let rs_xf = match op {
                Op::Rs(p, _, _, _) => {
                    // SAFETY: `ConvCall::new` guarantees `p` points to 64 RS filter kernels.
                    unsafe { core::slice::from_raw_parts(p, 64 * UPSCALE_NORMATIVE_TAPS as usize) }
                }
                _ => &[],
            };
            let w_data = match op {
                Op::Wiener(fx, xs, fy, ys, wcp, _) => {
                    // SAFETY: `ConvCall::new` guarantees `wcp`, `fx`, `fy` satisfy Wiener preconditions.
                    Some(unsafe { (*wcp, wiener_filter(fx, xs), wiener_filter(fy, ys)) })
                }
                _ => None,
            };

            let (mc, ih, spec) = match op {
                Op::Sr2d(..) => (0, 0, spec_2d(b2, xf.len(), yf.len(), None)),
                Op::D2d(..) => (0, 0, spec_2d(b2, xf.len(), yf.len(), cp_opt.as_ref())),
                Op::SrY(..) => (
                    0,
                    0,
                    spec_y(b.s, b.ss as i32, b.d, b.ds as i32, b.w, b.h, yf.len(), None),
                ),
                Op::DY(..) => (
                    0,
                    0,
                    spec_y(
                        b.s,
                        b.ss as i32,
                        b.d,
                        b.ds as i32,
                        b.w,
                        b.h,
                        yf.len(),
                        cp_opt.as_ref(),
                    ),
                ),
                Op::SrX(..) => (
                    0,
                    0,
                    spec_x(b.s, b.ss as i32, b.d, b.ds as i32, b.w, b.h, xf.len(), None),
                ),
                Op::DX(..) => (
                    0,
                    0,
                    spec_x(
                        b.s,
                        b.ss as i32,
                        b.d,
                        b.ds as i32,
                        b.w,
                        b.h,
                        xf.len(),
                        cp_opt.as_ref(),
                    ),
                ),
                Op::I2d(..) => (0, 0, spec_rect(b2, 1, 1, None)),
                Op::IY(..) => (0, 0, spec_rect(b2, 1, 0, None)),
                Op::IX(..) => (0, 0, spec_rect(b2, 0, 1, None)),
                Op::DC(..) => (0, 0, spec_rect(b2, 0, 0, cp_opt.as_ref())),
                Op::Scale(_, _, x0, xs, y0, ys, _, _) => {
                    let (m, s) = spec_scale(
                        b2,
                        (tx as usize, ty as usize),
                        (x0, xs, y0, ys),
                        cp_opt.as_ref().unwrap(),
                    );
                    (m, 0, s)
                }
                Op::Rs(_, x0, xs, _) => {
                    let (m, s) = spec_rs(b.s, b.ss as i32, b.d, b.ds as i32, b.w, b.h, x0, xs);
                    (m, 0, s)
                }
                Op::Wiener(_, xs, _, ys, _, _) => {
                    let (_, ref wfx, ref wfy) = w_data.as_ref().unwrap();
                    spec_wiener(b.s, b.ss, b.d, b.ds, b.w, b.h, wfx, xs, wfy, ys)
                }
                Op::Facade { .. } => unreachable!(),
            };

            // SAFETY: `ConvCall::new` guarantees `b` and `cp_opt` cover the spans computed in `spec`.
            let (sv, mut dv, mut cv) = unsafe { open(spec) };
            match op {
                Op::Sr2d(.., bd) => convolve_2d_safe::<T, false>(
                    &sv,
                    &mut dv,
                    &mut cv,
                    b.w,
                    b.h,
                    xf,
                    yf,
                    cp_opt.unwrap(),
                    bd,
                ),
                Op::D2d(.., bd) => convolve_2d_safe::<T, true>(
                    &sv,
                    &mut dv,
                    &mut cv,
                    b.w,
                    b.h,
                    xf,
                    yf,
                    cp_opt.unwrap(),
                    bd,
                ),
                Op::SrY(.., bd) => {
                    convolve_y_safe::<T, false>(&sv, &mut dv, &mut cv, b.w, b.h, yf, None, bd)
                }
                Op::DY(.., bd) => {
                    convolve_y_safe::<T, true>(&sv, &mut dv, &mut cv, b.w, b.h, yf, cp_opt, bd)
                }
                Op::SrX(.., bd) => convolve_x_safe::<T, false>(
                    &sv,
                    &mut dv,
                    &mut cv,
                    b.w,
                    b.h,
                    xf,
                    cp_opt.unwrap(),
                    bd,
                ),
                Op::DX(.., bd) => convolve_x_safe::<T, true>(
                    &sv,
                    &mut dv,
                    &mut cv,
                    b.w,
                    b.h,
                    xf,
                    cp_opt.unwrap(),
                    bd,
                ),
                Op::I2d(_, _, x, y, _, bd) => convolve_2d_sr_intrabc_safe(
                    &sv,
                    &mut dv,
                    b.w,
                    b.h,
                    tx,
                    ty,
                    x,
                    y,
                    cp_opt.unwrap(),
                    bd,
                ),
                Op::IY(_, y, bd) => convolve_y_sr_intrabc_safe(&sv, &mut dv, b.w, b.h, ty, y, bd),
                Op::IX(_, x, _, bd) => {
                    convolve_x_sr_intrabc_safe(&sv, &mut dv, b.w, b.h, tx, x, cp_opt.unwrap(), bd)
                }
                Op::DC(_, bd) => dist_wtd_convolve_2d_copy_safe(
                    &sv,
                    &mut dv,
                    &mut cv,
                    b.w,
                    b.h,
                    cp_opt.unwrap(),
                    bd,
                ),
                Op::Scale(_, _, x0, xs, y0, ys, _, bd) => convolve_2d_scale_safe(
                    &sv,
                    &mut dv,
                    &mut cv,
                    b.w,
                    b.h,
                    xf,
                    yf,
                    tx as usize,
                    ty as usize,
                    mc,
                    x0,
                    xs,
                    y0,
                    ys,
                    cp_opt.unwrap(),
                    bd,
                ),
                Op::Rs(_, x0, xs, bd) => {
                    convolve_horiz_rs_safe(&sv, &mut dv, b.w, b.h, mc, rs_xf, x0, xs, bd)
                }
                Op::Wiener(_, xs, _, ys, _, bd) => {
                    let (wcp, wfx, wfy) = w_data.unwrap();
                    wiener_convolve_add_src_safe(
                        &sv, &mut dv, wfx, xs, wfy, ys, b.w, b.h, mc, ih, wcp, bd,
                    );
                }
                Op::Facade { .. } => unreachable!(),
            }
        }
    }
}

use raw_conv::{Buf, ConvCall as R, Op};

#[inline(always)]
fn buf_i<T>(s: *const T, ss: i32, d: *mut T, ds: i32, w: i32, h: i32) -> Buf<T> {
    Buf {
        s,
        ss: ss as isize,
        d,
        ds: ds as isize,
        w,
        h,
    }
}

#[inline(always)]
fn buf_is<T>(s: *const T, ss: isize, d: *mut T, ds: isize, w: i32, h: i32) -> Buf<T> {
    Buf { s, ss, d, ds, w, h }
}

#[inline(always)]
fn buf_h(s: *const u8, ss: isize, d: *mut u8, ds: isize, w: i32, h: i32) -> Buf<u16> {
    Buf {
        s: CONVERT_TO_SHORTPTR(s),
        ss,
        d: CONVERT_TO_SHORTPTR(d),
        ds,
        w,
        h,
    }
}

#[inline(always)]
#[allow(clippy::too_many_arguments)]
fn fac8(
    flts: *mut *const InterpFilterParams,
    x: i32,
    xs: i32,
    y: i32,
    ys: i32,
    sc: i32,
    cp: *mut ConvolveParams,
) -> Op<u8> {
    Op::Facade {
        flts,
        x,
        xs,
        y,
        ys,
        sc,
        cp,
        bd: 8,
        copy_fn: aom_convolve_copy_c,
    }
}

#[inline(always)]
#[allow(clippy::too_many_arguments)]
fn fac16(
    flts: *mut *const InterpFilterParams,
    x: i32,
    xs: i32,
    y: i32,
    ys: i32,
    sc: i32,
    cp: *mut ConvolveParams,
    bd: i32,
) -> Op<u16> {
    Op::Facade {
        flts,
        x,
        xs,
        y,
        ys,
        sc,
        cp,
        bd,
        copy_fn: aom_highbd_convolve_copy_c,
    }
}

#[inline]
#[allow(clippy::too_many_arguments)]
fn make_spec<T>(
    src: *const T,
    src_stride: isize,
    src_min_y: isize,
    src_end_y: isize,
    src_col_off: isize,
    src_row_len: usize,
    dst: *mut T,
    dst_stride: isize,
    w: i32,
    h: i32,
    cp: Option<&ConvolveParams>,
) -> raw_conv::ConvSpec<T> {
    let (conv, conv_stride, has_conv, conv_init) = match cp {
        Some(c) => (c.dst, c.dst_stride as isize, true, c.do_average != 0),
        None => (core::ptr::null_mut(), 0, false, false),
    };
    if w <= 0 || h <= 0 {
        return raw_conv::ConvSpec {
            src: core::ptr::null(),
            src_stride: 0,
            src_min_y: 0,
            src_end_y: 0,
            src_col_off: 0,
            src_row_len: 0,
            dst: core::ptr::null_mut(),
            dst_stride: 0,
            dst_h: 0,
            dst_w: 0,
            conv: core::ptr::null_mut(),
            conv_stride: 0,
            has_conv: false,
            conv_init: false,
        };
    }
    raw_conv::ConvSpec {
        src,
        src_stride,
        src_min_y,
        src_end_y,
        src_col_off,
        src_row_len,
        dst,
        dst_stride,
        dst_h: h as usize,
        dst_w: w as usize,
        conv,
        conv_stride,
        has_conv,
        conv_init,
    }
}

type Buf2d<T> = (*const T, i32, *mut T, i32, i32, i32);

#[inline]
fn spec_rect<T>(
    b: Buf2d<T>,
    extra_h: isize,
    extra_w: usize,
    cp: Option<&ConvolveParams>,
) -> raw_conv::ConvSpec<T> {
    let (src, ss, dst, ds, w, h) = b;
    make_spec(
        src,
        ss as isize,
        0,
        h as isize + extra_h,
        0,
        w.max(0) as usize + extra_w,
        dst,
        ds as isize,
        w,
        h,
        cp,
    )
}

#[inline]
fn spec_2d<T>(
    b: Buf2d<T>,
    tx: usize,
    ty: usize,
    cp: Option<&ConvolveParams>,
) -> raw_conv::ConvSpec<T> {
    let (src, ss, dst, ds, w, h) = b;
    let (fv, fh) = (ty as isize / 2 - 1, tx as isize / 2 - 1);
    let len = (w.max(0) as usize) + tx.saturating_sub(1);
    make_spec(
        src,
        ss as isize,
        -fv,
        h as isize + ty as isize - 1 - fv,
        -fh,
        len,
        dst,
        ds as isize,
        w,
        h,
        cp,
    )
}

#[inline]
#[allow(clippy::too_many_arguments)]
fn spec_y<T>(
    src: *const T,
    ss: i32,
    dst: *mut T,
    ds: i32,
    w: i32,
    h: i32,
    ty: usize,
    cp: Option<&ConvolveParams>,
) -> raw_conv::ConvSpec<T> {
    let fv = ty as isize / 2 - 1;
    make_spec(
        src,
        ss as isize,
        -fv,
        h as isize + ty as isize - 1 - fv,
        0,
        w.max(0) as usize,
        dst,
        ds as isize,
        w,
        h,
        cp,
    )
}

#[inline]
#[allow(clippy::too_many_arguments)]
fn spec_x<T>(
    src: *const T,
    ss: i32,
    dst: *mut T,
    ds: i32,
    w: i32,
    h: i32,
    tx: usize,
    cp: Option<&ConvolveParams>,
) -> raw_conv::ConvSpec<T> {
    let fh = tx as isize / 2 - 1;
    let len = (w.max(0) as usize) + tx.saturating_sub(1);
    make_spec(
        src,
        ss as isize,
        0,
        h as isize,
        -fh,
        len,
        dst,
        ds as isize,
        w,
        h,
        cp,
    )
}

#[inline]
#[allow(clippy::too_many_arguments)]
fn spec_rs<T>(
    src: *const T,
    ss: i32,
    dst: *mut T,
    ds: i32,
    w: i32,
    h: i32,
    x0_qn: i32,
    x_step_qn: i32,
) -> (isize, raw_conv::ConvSpec<T>) {
    if w <= 0 || h <= 0 {
        return (0, make_spec(src, 0, 0, 0, 0, 0, dst, 0, w, h, None));
    }
    let (mc, span) = col_span(
        x0_qn,
        x_step_qn,
        w as usize,
        RS_SCALE_SUBPEL_BITS,
        (UPSCALE_NORMATIVE_TAPS / 2 - 1) as isize,
        UPSCALE_NORMATIVE_TAPS as usize,
    );
    (
        mc,
        make_spec(
            src,
            ss as isize,
            0,
            h as isize,
            mc,
            span,
            dst,
            ds as isize,
            w,
            h,
            None,
        ),
    )
}

#[inline]
#[allow(clippy::too_many_arguments)]
fn spec_scale<T>(
    b: Buf2d<T>,
    taps: (usize, usize),
    q: (i32, i32, i32, i32),
    cp: &ConvolveParams,
) -> (isize, raw_conv::ConvSpec<T>) {
    let (src, ss, dst, ds, w, h) = b;
    let ((tx, ty), (x0, xs, y0, ys)) = (taps, q);
    if w <= 0 || h <= 0 {
        return (0, make_spec(src, 0, 0, 0, 0, 0, dst, 0, w, h, None));
    }
    let (fv, fh) = (ty as isize / 2 - 1, tx as isize / 2 - 1);
    let im_h = ((((h - 1) * ys + y0) >> SCALE_SUBPEL_BITS) + ty as i32) as isize;
    let (mc, span) = col_span(x0, xs, w as usize, SCALE_SUBPEL_BITS, fh, tx);
    let copt = (cp.is_compound != 0).then_some(cp);
    (
        mc,
        make_spec(
            src,
            ss as isize,
            -fv,
            im_h - fv,
            mc,
            span,
            dst,
            ds as isize,
            w,
            h,
            copt,
        ),
    )
}

#[inline]
#[allow(clippy::too_many_arguments)]
fn spec_wiener<T: ConvPixel>(
    src: *const T,
    ss: isize,
    dst: *mut T,
    ds: isize,
    w: i32,
    h: i32,
    fx: &raw_conv::WienerFilter<'_>,
    x_step_q4: i32,
    fy: &raw_conv::WienerFilter<'_>,
    y_step_q4: i32,
) -> (isize, usize, raw_conv::ConvSpec<T>) {
    let x0 = match fx {
        raw_conv::WienerFilter::Fixed(_) => 0,
        raw_conv::WienerFilter::Table { offset_q4, .. } => *offset_q4,
    };
    let y0 = match fy {
        raw_conv::WienerFilter::Fixed(_) => 0,
        raw_conv::WienerFilter::Table { offset_q4, .. } => *offset_q4,
    };
    let extra = if T::IS_HIGHBD {
        SUBPEL_TAPS
    } else {
        SUBPEL_TAPS - 1
    };
    let im_h = ((((h - 1) * y_step_q4 + y0) >> SUBPEL_BITS) + extra).max(0) as usize;
    if w <= 0 || h <= 0 {
        return (0, im_h, make_spec(src, 0, 0, 0, 0, 0, dst, 0, w, h, None));
    }
    let half = (SUBPEL_TAPS / 2 - 1) as isize;
    let (mc, span) = col_span(x0, x_step_q4, w as usize, SUBPEL_BITS, half, 8);
    (
        mc,
        im_h,
        make_spec(
            src,
            ss,
            -half,
            im_h as isize - half,
            mc,
            span,
            dst,
            ds,
            w,
            h,
            None,
        ),
    )
}

#[allow(clippy::too_many_arguments)]
fn convolve_horiz_rs_safe<T: ConvPixel>(
    src: &raw_conv::SrcRows<'_, T>,
    dst: &mut raw_conv::DstRows<'_, T>,
    w: i32,
    h: i32,
    min_col: isize,
    x_filters: &[i16],
    x0_qn: i32,
    x_step_qn: i32,
    bd: i32,
) {
    if w <= 0 || h <= 0 {
        return;
    }
    for y in 0..h as usize {
        convolve_horiz_rs_row(
            src.row(y as isize),
            min_col,
            dst.row_mut(y),
            x_filters,
            x0_qn,
            x_step_qn,
            bd,
        );
    }
}

// SAFETY: caller guarantees `src`, `dst`, and `x_filters` satisfy 8-bit horizontal RS preconditions.
pub unsafe extern "C-unwind" fn av1_convolve_horiz_rs_c(
    s: *const u8,
    ss: i32,
    d: *mut u8,
    ds: i32,
    w: i32,
    h: i32,
    xf: *const i16,
    x0: i32,
    xs: i32,
) {
    R::new(buf_i(s, ss, d, ds, w, h), Op::Rs(xf, x0, xs, 8)).exec();
}

// SAFETY: caller guarantees `src`, `dst`, and `x_filters` satisfy highbd horizontal RS preconditions.
pub unsafe extern "C-unwind" fn av1_highbd_convolve_horiz_rs_c(
    s: *const u16,
    ss: i32,
    d: *mut u16,
    ds: i32,
    w: i32,
    h: i32,
    xf: *const i16,
    x0: i32,
    xs: i32,
    bd: i32,
) {
    R::new(buf_i(s, ss, d, ds, w, h), Op::Rs(xf, x0, xs, bd)).exec();
}

#[inline]
fn with_scratch_i16(need: usize, f: impl FnOnce(&mut [i16])) {
    #[cold]
    #[inline(never)]
    fn large(f: impl FnOnce(&mut [i16])) {
        let mut buf = [0i16; 34304];
        f(&mut buf);
    }
    if need <= 512 {
        let mut buf = [0i16; 512];
        f(&mut buf[..need]);
    } else if need <= 4096 {
        let mut buf = [0i16; 4096];
        f(&mut buf[..need]);
    } else {
        large(f);
    }
}

#[inline]
fn with_scratch_u16(need: usize, f: impl FnOnce(&mut [u16])) {
    #[cold]
    #[inline(never)]
    fn large(f: impl FnOnce(&mut [u16])) {
        let mut buf = [0u16; 33664];
        f(&mut buf);
    }
    if need <= 1024 {
        let mut buf = [0u16; 1024];
        f(&mut buf[..need]);
    } else if need <= 4096 {
        let mut buf = [0u16; 4096];
        f(&mut buf[..need]);
    } else {
        large(f);
    }
}

#[allow(clippy::too_many_arguments)]
fn convolve_2d_safe<T: ConvPixel, const IS_DIST_WTD: bool>(
    src: &raw_conv::SrcRows<'_, T>,
    dst: &mut raw_conv::DstRows<'_, T>,
    conv: &mut raw_conv::ConvBufRows<'_>,
    w: i32,
    h: i32,
    x_filter: &[i16],
    y_filter: &[i16],
    cp: ConvolveParams,
    bd: i32,
) {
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
    let im_h = h_usize + y_filter.len() - 1;
    let fo_vert = (y_filter.len() as isize) / 2 - 1;

    with_scratch_i16(im_h * w_usize, |im_block| {
        for y in 0..im_h {
            let im_row = &mut im_block[y * w_usize..(y + 1) * w_usize];
            convolve_2d_horiz_row(
                src.row(y as isize - fo_vert),
                im_row,
                x_filter,
                bd,
                cp.round_0,
            );
        }

        let offset_bits = bd + 2 * FILTER_BITS - cp.round_0;
        if IS_DIST_WTD {
            let round_offset =
                (1 << (offset_bits - cp.round_1)) + (1 << (offset_bits - cp.round_1 - 1));
            let mut row_res = [0i32; MAX_SB_SIZE as usize];
            for y in 0..h_usize {
                convolve_2d_dist_wtd_vert_sums(
                    im_block,
                    w_usize,
                    y,
                    w_usize,
                    y_filter,
                    offset_bits,
                    cp.round_1,
                    &mut row_res,
                );
                if cp.do_average != 0 {
                    convolve_dist_wtd_combine_row(
                        &row_res[..w_usize],
                        conv.row(y),
                        dst.row_mut(y),
                        &cp,
                        round_offset,
                        bits,
                        bd,
                    );
                } else {
                    store_conv_row(&row_res[..w_usize], conv.row_mut(y));
                }
            }
        } else {
            for y in 0..h_usize {
                convolve_2d_sr_vert_row(
                    im_block,
                    w_usize,
                    y,
                    dst.row_mut(y),
                    y_filter,
                    offset_bits,
                    cp.round_1,
                    bits,
                    bd,
                );
            }
        }
    });
}

#[allow(clippy::too_many_arguments)]
fn convolve_y_safe<T: ConvPixel, const IS_DIST_WTD: bool>(
    src: &raw_conv::SrcRows<'_, T>,
    dst: &mut raw_conv::DstRows<'_, T>,
    conv: &mut raw_conv::ConvBufRows<'_>,
    w: i32,
    h: i32,
    y_filter: &[i16],
    conv_params: Option<ConvolveParams>,
    bd: i32,
) {
    let taps_y = y_filter.len();
    let fo_vert = (taps_y as isize) / 2 - 1;
    if IS_DIST_WTD {
        let cp = conv_params.expect("dist_wtd requires conv_params");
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
        let offset_bits = bd + 2 * FILTER_BITS - cp.round_0;
        let round_offset =
            (1 << (offset_bits - cp.round_1)) + (1 << (offset_bits - cp.round_1 - 1));
        let mut row_res = [0i32; MAX_SB_SIZE as usize];
        let mut src_rows: [&[T]; 12] = [&[]; 12];
        for y in 0..h as usize {
            for (k, slot) in src_rows.iter_mut().enumerate().take(taps_y) {
                *slot = src.row(y as isize - fo_vert + k as isize);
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
            if cp.do_average != 0 {
                convolve_dist_wtd_combine_row(
                    &row_res[..w_usize],
                    conv.row(y),
                    dst.row_mut(y),
                    &cp,
                    round_offset,
                    round_bits,
                    bd,
                );
            } else {
                store_conv_row(&row_res[..w_usize], conv.row_mut(y));
            }
        }
    } else {
        if w <= 0 || h <= 0 {
            return;
        }
        let mut src_rows: [&[T]; 12] = [&[]; 12];
        for y in 0..h as usize {
            for (k, slot) in src_rows.iter_mut().enumerate().take(taps_y) {
                *slot = src.row(y as isize - fo_vert + k as isize);
            }
            convolve_y_sr_row(&src_rows[..taps_y], dst.row_mut(y), y_filter, bd);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn convolve_x_safe<T: ConvPixel, const IS_DIST_WTD: bool>(
    src: &raw_conv::SrcRows<'_, T>,
    dst: &mut raw_conv::DstRows<'_, T>,
    conv: &mut raw_conv::ConvBufRows<'_>,
    w: i32,
    h: i32,
    x_filter: &[i16],
    cp: ConvolveParams,
    bd: i32,
) {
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
        let offset_bits = bd + 2 * FILTER_BITS - cp.round_0;
        let round_offset =
            (1 << (offset_bits - cp.round_1)) + (1 << (offset_bits - cp.round_1 - 1));
        let mut row_res = [0i32; MAX_SB_SIZE as usize];
        for y in 0..h as usize {
            convolve_x_dist_wtd_sums(
                src.row(y as isize),
                w_usize,
                x_filter,
                cp.round_0,
                bits,
                round_offset,
                &mut row_res,
            );
            if cp.do_average != 0 {
                convolve_dist_wtd_combine_row(
                    &row_res[..w_usize],
                    conv.row(y),
                    dst.row_mut(y),
                    &cp,
                    round_offset,
                    round_bits,
                    bd,
                );
            } else {
                store_conv_row(&row_res[..w_usize], conv.row_mut(y));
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
        for y in 0..h as usize {
            convolve_x_sr_row(
                src.row(y as isize),
                dst.row_mut(y),
                x_filter,
                cp.round_0,
                bits,
                bd,
            );
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn convolve_2d_sr_intrabc_safe<T: ConvPixel>(
    src: &raw_conv::SrcRows<'_, T>,
    dst: &mut raw_conv::DstRows<'_, T>,
    w: i32,
    h: i32,
    taps_x: i32,
    taps_y: i32,
    subpel_x_qn: i32,
    subpel_y_qn: i32,
    cp: ConvolveParams,
    bd: i32,
) {
    let bits = FILTER_BITS * 2 - cp.round_0 - cp.round_1;
    if T::IS_HIGHBD {
        c_assert!(
            bits >= 0,
            c"bits >= 0",
            c"upstream/aom/av1/common/convolve.c",
            806,
            c"av1_highbd_convolve_2d_sr_intrabc_c"
        );
    }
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
        taps_x == 2 && taps_y == 2,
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
    with_scratch_i16((h_usize + 1) * w_usize, |im_block| {
        for y in 0..=h_usize {
            T::intrabc_2d_horiz(
                src.row(y as isize),
                &mut im_block[y * w_usize..(y + 1) * w_usize],
                bd,
                cp.round_0,
            );
        }
        let offset_bits = bd + 2 * FILTER_BITS - cp.round_0;
        for y in 0..h_usize {
            let r0 = &im_block[y * w_usize..(y + 1) * w_usize];
            let r1 = &im_block[(y + 1) * w_usize..(y + 2) * w_usize];
            T::intrabc_2d_vert(r0, r1, dst.row_mut(y), offset_bits, cp.round_1, bits, bd);
        }
    });
}

fn convolve_y_sr_intrabc_safe<T: ConvPixel>(
    src: &raw_conv::SrcRows<'_, T>,
    dst: &mut raw_conv::DstRows<'_, T>,
    w: i32,
    h: i32,
    taps_y: i32,
    subpel_y_qn: i32,
    bd: i32,
) {
    c_assert!(
        subpel_y_qn == 8,
        c"subpel_y_qn == 8",
        c"upstream/aom/av1/common/convolve.c",
        250,
        c"av1_convolve_y_sr_intrabc_c"
    );
    c_assert!(
        taps_y == 2,
        c"filter_params_y->taps == 2",
        c"upstream/aom/av1/common/convolve.c",
        251,
        c"av1_convolve_y_sr_intrabc_c"
    );
    if w <= 0 || h <= 0 {
        return;
    }
    for y in 0..h as usize {
        intrabc_y_row(
            src.row(y as isize),
            src.row(y as isize + 1),
            dst.row_mut(y),
            bd,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn convolve_x_sr_intrabc_safe<T: ConvPixel>(
    src: &raw_conv::SrcRows<'_, T>,
    dst: &mut raw_conv::DstRows<'_, T>,
    w: i32,
    h: i32,
    taps_x: i32,
    subpel_x_qn: i32,
    cp: ConvolveParams,
    bd: i32,
) {
    let bits = FILTER_BITS - cp.round_0;
    if T::IS_HIGHBD {
        c_assert!(
            bits >= 0,
            c"bits >= 0",
            c"upstream/aom/av1/common/convolve.c",
            886,
            c"av1_highbd_convolve_x_sr_intrabc_c"
        );
    }
    c_assert!(
        subpel_x_qn == 8,
        c"subpel_x_qn == 8",
        c"upstream/aom/av1/common/convolve.c",
        274,
        c"av1_convolve_x_sr_intrabc_c"
    );
    c_assert!(
        taps_x == 2,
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
    for y in 0..h as usize {
        T::intrabc_x(src.row(y as isize), dst.row_mut(y), cp.round_0, bits, bd);
    }
}

fn dist_wtd_convolve_2d_copy_safe<T: ConvPixel>(
    src: &raw_conv::SrcRows<'_, T>,
    dst: &mut raw_conv::DstRows<'_, T>,
    conv: &mut raw_conv::ConvBufRows<'_>,
    w: i32,
    h: i32,
    cp: ConvolveParams,
    bd: i32,
) {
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
    let offset_bits = bd + 2 * FILTER_BITS - cp.round_0;
    let round_offset = (1 << (offset_bits - cp.round_1)) + (1 << (offset_bits - cp.round_1 - 1));
    let mut row_res = [0i32; MAX_SB_SIZE as usize];
    for y in 0..h as usize {
        convolve_copy_dist_wtd_sums(
            src.row(y as isize),
            bits,
            round_offset,
            &mut row_res[..w_usize],
        );
        if cp.do_average != 0 {
            convolve_dist_wtd_combine_row(
                &row_res[..w_usize],
                conv.row(y),
                dst.row_mut(y),
                &cp,
                round_offset,
                bits,
                bd,
            );
        } else {
            store_conv_row(&row_res[..w_usize], conv.row_mut(y));
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn convolve_2d_scale_safe<T: ConvPixel>(
    src: &raw_conv::SrcRows<'_, T>,
    dst: &mut raw_conv::DstRows<'_, T>,
    conv: &mut raw_conv::ConvBufRows<'_>,
    w: i32,
    h: i32,
    x_filters_table: &[i16],
    y_filters_table: &[i16],
    taps_x: usize,
    taps_y: usize,
    min_col: isize,
    subpel_x_qn: i32,
    x_step_qn: i32,
    subpel_y_qn: i32,
    y_step_qn: i32,
    cp: ConvolveParams,
    bd: i32,
) {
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
    let fo_vert = (taps_y as isize) / 2 - 1;
    let fo_horiz = (taps_x as isize) / 2 - 1;
    let im_h =
        ((((h - 1) * y_step_qn + subpel_y_qn) >> SCALE_SUBPEL_BITS) + taps_y as i32) as usize;

    with_scratch_i16(im_h * w_usize, |im_block| {
        for y in 0..im_h {
            let im_row = &mut im_block[y * w_usize..(y + 1) * w_usize];
            convolve_2d_scale_horiz_row(
                src.row(y as isize - fo_vert),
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
        let round_offset =
            (1 << (offset_bits - cp.round_1)) + (1 << (offset_bits - cp.round_1 - 1));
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
            let y_off = (y_filter_idx as usize) * taps_y;
            let y_filter = &y_filters_table[y_off..y_off + taps_y];
            convolve_2d_scale_vert_sums(
                im_block,
                w_usize,
                y_base,
                w_usize,
                y_filter,
                offset_bits,
                cp.round_1,
                &mut row_res,
            );
            if cp.is_compound != 0 {
                if cp.do_average != 0 {
                    convolve_dist_wtd_combine_row(
                        &row_res[..w_usize],
                        conv.row(y),
                        dst.row_mut(y),
                        &cp,
                        round_offset,
                        bits,
                        bd,
                    );
                } else {
                    store_conv_row(&row_res[..w_usize], conv.row_mut(y));
                }
            } else {
                convolve_scale_store_single(
                    &row_res[..w_usize],
                    dst.row_mut(y),
                    round_offset,
                    bits,
                    bd,
                );
            }
            y_qn += y_step_qn;
        }
    });
}

#[allow(clippy::too_many_arguments)]
fn wiener_convolve_add_src_safe<T: ConvPixel>(
    src: &raw_conv::SrcRows<'_, T>,
    dst: &mut raw_conv::DstRows<'_, T>,
    fx: raw_conv::WienerFilter<'_>,
    x_step_q4: i32,
    fy: raw_conv::WienerFilter<'_>,
    y_step_q4: i32,
    w: i32,
    h: i32,
    min_col: isize,
    intermediate_height: usize,
    cp: WienerConvolveParams,
    bd: i32,
) {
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
    let temp_stride = w_usize;
    with_scratch_u16((intermediate_height + 1) * temp_stride, |temp| {
        match fx {
            raw_conv::WienerFilter::Fixed(x_kernel) => {
                let x_step_px = (x_step_q4 >> SUBPEL_BITS) as isize;
                for y in 0..intermediate_height {
                    let temp_row = &mut temp[y * temp_stride..y * temp_stride + w_usize];
                    wiener_horiz_row_fixed(
                        src.row(y as isize - half_tap),
                        min_col,
                        temp_row,
                        &x_kernel,
                        x_step_px,
                        cp.round_0,
                        bd,
                    );
                }
            }
            raw_conv::WienerFilter::Table { offset_q4, table } => {
                for y in 0..intermediate_height {
                    let temp_row = &mut temp[y * temp_stride..y * temp_stride + w_usize];
                    wiener_horiz_row_table(
                        src.row(y as isize - half_tap),
                        min_col,
                        temp_row,
                        table,
                        offset_q4,
                        x_step_q4,
                        cp.round_0,
                        bd,
                    );
                }
            }
        }

        match fy {
            raw_conv::WienerFilter::Fixed(y_kernel) => {
                let y_step_px = (y_step_q4 >> SUBPEL_BITS) as usize;
                for y in 0..h_usize {
                    wiener_vert_row(
                        temp,
                        temp_stride,
                        y * y_step_px,
                        dst.row_mut(y),
                        &y_kernel,
                        cp.round_1,
                        bd,
                    );
                }
            }
            raw_conv::WienerFilter::Table { offset_q4, table } => {
                let mut y_q4 = offset_q4;
                for y in 0..h_usize {
                    let y_base = (y_q4 >> SUBPEL_BITS) as usize;
                    let y_kernel = &table[(y_q4 & SUBPEL_MASK) as usize];
                    wiener_vert_row(
                        temp,
                        temp_stride,
                        y_base,
                        dst.row_mut(y),
                        y_kernel,
                        cp.round_1,
                        bd,
                    );
                    y_q4 += y_step_q4;
                }
            }
        }
    });
}

#[derive(Clone, Copy)]
enum FacadeKind {
    Intrabc2d,
    IntrabcX,
    IntrabcY,
    Scale,
    DistWtdCopy,
    DistWtdX,
    DistWtdY,
    DistWtd2d,
    Copy,
    SrX,
    SrY,
    Sr2d,
}

#[allow(clippy::too_many_arguments)]
fn select_facade_kind(
    taps_x: i32,
    taps_y: i32,
    subpel_x_qn: i32,
    subpel_y_qn: i32,
    scaled: i32,
    is_compound: i32,
    conv_dst_is_null: bool,
    highbd: bool,
) -> FacadeKind {
    if taps_x == 2 || taps_y == 2 {
        let (line_taps, line_scaled, fn_name) = if highbd {
            (1264, 1265, c"av1_highbd_convolve_2d_facade")
        } else {
            (655, 656, c"av1_convolve_2d_facade")
        };
        c_assert!(
            taps_x == 2 && taps_y == 2,
            c"filter_params_x->taps == 2 && filter_params_y->taps == 2",
            c"upstream/aom/av1/common/convolve.c",
            line_taps,
            fn_name
        );
        c_assert!(
            scaled == 0,
            c"!scaled",
            c"upstream/aom/av1/common/convolve.c",
            line_scaled,
            fn_name
        );
        match (subpel_x_qn != 0, subpel_y_qn != 0) {
            (true, true) => return FacadeKind::Intrabc2d,
            (true, false) => return FacadeKind::IntrabcX,
            (false, true) => return FacadeKind::IntrabcY,
            (false, false) => {}
        }
    }
    if scaled != 0 {
        if is_compound != 0 {
            let (line, fn_name) = if highbd {
                (1285, c"av1_highbd_convolve_2d_facade")
            } else {
                (585, c"convolve_2d_scale_wrapper")
            };
            c_assert!(
                !conv_dst_is_null,
                c"conv_params->dst != NULL",
                c"upstream/aom/av1/common/convolve.c",
                line,
                fn_name
            );
        }
        FacadeKind::Scale
    } else if is_compound != 0 {
        match (subpel_x_qn != 0, subpel_y_qn != 0) {
            (false, false) => FacadeKind::DistWtdCopy,
            (true, false) => FacadeKind::DistWtdX,
            (false, true) => FacadeKind::DistWtdY,
            (true, true) => FacadeKind::DistWtd2d,
        }
    } else {
        match (subpel_x_qn != 0, subpel_y_qn != 0) {
            (false, false) => FacadeKind::Copy,
            (true, false) => FacadeKind::SrX,
            (false, true) => FacadeKind::SrY,
            (true, true) => FacadeKind::Sr2d,
        }
    }
}

macro_rules! define_convolve_family {
    (
        $T:ty, $HBD:expr;
        ($($bd_arg:ident : $bd_ty:ty),*);
        $bd_val:expr;
        $c_2d:ident, $c_y:ident, $c_x:ident,
        $c_i2d:ident, $c_iy:ident, $c_ix:ident,
        $c_d2d:ident, $c_dy:ident, $c_dx:ident, $c_dc:ident,
        $c_sc:ident
    ) => {
        // SAFETY: caller guarantees `src`, `dst`, `fx`, `fy`, and `cp` satisfy 2D SR convolution preconditions.
        pub unsafe extern "C-unwind" fn $c_2d(s: *const $T, ss: i32, d: *mut $T, ds: i32, w: i32, h: i32, fx: *const InterpFilterParams, fy: *const InterpFilterParams, x: i32, y: i32, cp: *mut ConvolveParams $(, $bd_arg: $bd_ty)*) {
            R::new(buf_i(s, ss, d, ds, w, h), Op::Sr2d(fx, fy, x, y, cp, $bd_val)).exec();
        }
        // SAFETY: caller guarantees `src`, `dst`, and `fy` satisfy vertical SR convolution preconditions.
        pub unsafe extern "C-unwind" fn $c_y(s: *const $T, ss: i32, d: *mut $T, ds: i32, w: i32, h: i32, fy: *const InterpFilterParams, y: i32 $(, $bd_arg: $bd_ty)*) {
            R::new(buf_i(s, ss, d, ds, w, h), Op::SrY(fy, y, $bd_val)).exec();
        }
        // SAFETY: caller guarantees `src`, `dst`, `fx`, and `cp` satisfy horizontal SR convolution preconditions.
        pub unsafe extern "C-unwind" fn $c_x(s: *const $T, ss: i32, d: *mut $T, ds: i32, w: i32, h: i32, fx: *const InterpFilterParams, x: i32, cp: *mut ConvolveParams $(, $bd_arg: $bd_ty)*) {
            R::new(buf_i(s, ss, d, ds, w, h), Op::SrX(fx, x, cp, $bd_val)).exec();
        }
        // SAFETY: caller guarantees 2D IntraBC convolution preconditions.
        pub unsafe extern "C-unwind" fn $c_i2d(s: *const $T, ss: i32, d: *mut $T, ds: i32, w: i32, h: i32, fx: *const InterpFilterParams, fy: *const InterpFilterParams, x: i32, y: i32, cp: *mut ConvolveParams $(, $bd_arg: $bd_ty)*) {
            R::new(buf_i(s, ss, d, ds, w, h), Op::I2d(fx, fy, x, y, cp, $bd_val)).exec();
        }
        // SAFETY: caller guarantees vertical IntraBC convolution preconditions.
        pub unsafe extern "C-unwind" fn $c_iy(s: *const $T, ss: i32, d: *mut $T, ds: i32, w: i32, h: i32, fy: *const InterpFilterParams, y: i32 $(, $bd_arg: $bd_ty)*) {
            R::new(buf_i(s, ss, d, ds, w, h), Op::IY(fy, y, $bd_val)).exec();
        }
        // SAFETY: caller guarantees horizontal IntraBC convolution preconditions.
        pub unsafe extern "C-unwind" fn $c_ix(s: *const $T, ss: i32, d: *mut $T, ds: i32, w: i32, h: i32, fx: *const InterpFilterParams, x: i32, cp: *mut ConvolveParams $(, $bd_arg: $bd_ty)*) {
            R::new(buf_i(s, ss, d, ds, w, h), Op::IX(fx, x, cp, $bd_val)).exec();
        }
        // SAFETY: caller guarantees 2D dist-weighted convolution preconditions.
        pub unsafe extern "C-unwind" fn $c_d2d(s: *const $T, ss: i32, d: *mut $T, ds: i32, w: i32, h: i32, fx: *const InterpFilterParams, fy: *const InterpFilterParams, x: i32, y: i32, cp: *mut ConvolveParams $(, $bd_arg: $bd_ty)*) {
            R::new(buf_i(s, ss, d, ds, w, h), Op::D2d(fx, fy, x, y, cp, $bd_val)).exec();
        }
        // SAFETY: caller guarantees vertical dist-weighted convolution preconditions.
        pub unsafe extern "C-unwind" fn $c_dy(s: *const $T, ss: i32, d: *mut $T, ds: i32, w: i32, h: i32, fy: *const InterpFilterParams, y: i32, cp: *mut ConvolveParams $(, $bd_arg: $bd_ty)*) {
            R::new(buf_i(s, ss, d, ds, w, h), Op::DY(fy, y, cp, $bd_val)).exec();
        }
        // SAFETY: caller guarantees horizontal dist-weighted convolution preconditions.
        pub unsafe extern "C-unwind" fn $c_dx(s: *const $T, ss: i32, d: *mut $T, ds: i32, w: i32, h: i32, fx: *const InterpFilterParams, x: i32, cp: *mut ConvolveParams $(, $bd_arg: $bd_ty)*) {
            R::new(buf_i(s, ss, d, ds, w, h), Op::DX(fx, x, cp, $bd_val)).exec();
        }
        // SAFETY: caller guarantees dist-weighted 2D copy preconditions.
        pub unsafe extern "C-unwind" fn $c_dc(s: *const $T, ss: i32, d: *mut $T, ds: i32, w: i32, h: i32, cp: *mut ConvolveParams $(, $bd_arg: $bd_ty)*) {
            R::new(buf_i(s, ss, d, ds, w, h), Op::DC(cp, $bd_val)).exec();
        }
        // SAFETY: caller guarantees 2D scaled convolution preconditions.
        pub unsafe extern "C-unwind" fn $c_sc(s: *const $T, ss: i32, d: *mut $T, ds: i32, w: i32, h: i32, fx: *const InterpFilterParams, fy: *const InterpFilterParams, x0: i32, xs: i32, y0: i32, ys: i32, cp: *mut ConvolveParams $(, $bd_arg: $bd_ty)*) {
            R::new(buf_i(s, ss, d, ds, w, h), Op::Scale(fx, fy, x0, xs, y0, ys, cp, $bd_val)).exec();
        }
    };
}

define_convolve_family!(
    u8, false; (); 8;
    av1_convolve_2d_sr_c, av1_convolve_y_sr_c, av1_convolve_x_sr_c,
    av1_convolve_2d_sr_intrabc_c, av1_convolve_y_sr_intrabc_c, av1_convolve_x_sr_intrabc_c,
    av1_dist_wtd_convolve_2d_c, av1_dist_wtd_convolve_y_c, av1_dist_wtd_convolve_x_c, av1_dist_wtd_convolve_2d_copy_c,
    av1_convolve_2d_scale_c
);

define_convolve_family!(
    u16, true; (bd: i32); bd;
    av1_highbd_convolve_2d_sr_c, av1_highbd_convolve_y_sr_c, av1_highbd_convolve_x_sr_c,
    av1_highbd_convolve_2d_sr_intrabc_c, av1_highbd_convolve_y_sr_intrabc_c, av1_highbd_convolve_x_sr_intrabc_c,
    av1_highbd_dist_wtd_convolve_2d_c, av1_highbd_dist_wtd_convolve_y_c, av1_highbd_dist_wtd_convolve_x_c, av1_highbd_dist_wtd_convolve_2d_copy_c,
    av1_highbd_convolve_2d_scale_c
);

// SAFETY: caller guarantees `interp_filters` points to 2 valid filter params, `conv_params` is valid,
// and `src`/`dst` satisfy the selected 8-bit convolution kernel's preconditions.
pub unsafe extern "C-unwind" fn av1_convolve_2d_facade(
    s: *const u8,
    ss: i32,
    d: *mut u8,
    ds: i32,
    w: i32,
    h: i32,
    flts: *mut *const InterpFilterParams,
    x: i32,
    xs: i32,
    y: i32,
    ys: i32,
    sc: i32,
    cp: *mut ConvolveParams,
) {
    R::new(buf_i(s, ss, d, ds, w, h), fac8(flts, x, xs, y, ys, sc, cp)).exec();
}

// SAFETY: caller guarantees `interp_filters` points to 2 valid filter params, `conv_params` is valid,
// and `src8`/`dst8` are `CONVERT_TO_BYTEPTR`-encoded `u16` buffers satisfying highbd preconditions.
pub unsafe extern "C-unwind" fn av1_highbd_convolve_2d_facade(
    s8: *const u8,
    ss: i32,
    d8: *mut u8,
    ds: i32,
    w: i32,
    h: i32,
    flts: *mut *const InterpFilterParams,
    x: i32,
    xs: i32,
    y: i32,
    ys: i32,
    sc: i32,
    cp: *mut ConvolveParams,
    bd: i32,
) {
    R::new(
        buf_h(s8, ss as isize, d8, ds as isize, w, h),
        fac16(flts, x, xs, y, ys, sc, cp, bd),
    )
    .exec();
}

// SAFETY: caller guarantees 8-bit Wiener convolution preconditions.
pub unsafe extern "C-unwind" fn av1_wiener_convolve_add_src_c(
    s: *const u8,
    ss: isize,
    d: *mut u8,
    ds: isize,
    fx: *const i16,
    xs: i32,
    fy: *const i16,
    ys: i32,
    w: i32,
    h: i32,
    cp_p: *const WienerConvolveParams,
) {
    R::new(
        buf_is(s, ss, d, ds, w, h),
        Op::Wiener(fx, xs, fy, ys, cp_p, 8),
    )
    .exec();
}

// SAFETY: caller guarantees `src`/`dst` are `CONVERT_TO_BYTEPTR`-encoded `u16` buffers satisfying highbd Wiener preconditions.
pub unsafe extern "C-unwind" fn av1_highbd_wiener_convolve_add_src_c(
    s: *const u8,
    ss: isize,
    d: *mut u8,
    ds: isize,
    fx: *const i16,
    xs: i32,
    fy: *const i16,
    ys: i32,
    w: i32,
    h: i32,
    cp_p: *const WienerConvolveParams,
    bd: i32,
) {
    R::new(
        buf_h(s, ss, d, ds, w, h),
        Op::Wiener(fx, xs, fy, ys, cp_p, bd),
    )
    .exec();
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
        let (cp, fx, fy) = (
            *conv_params,
            raw_conv::wiener_filter(filter_x, x_step_q4),
            raw_conv::wiener_filter(filter_y, y_step_q4),
        );
        let (mc, im_h, sp) = spec_wiener(
            src, src_stride, dst, dst_stride, w, h, &fx, x_step_q4, &fy, y_step_q4,
        );
        let (s, mut d, _) = raw_conv::open(sp);
        wiener_convolve_add_src_safe(
            &s, &mut d, fx, x_step_q4, fy, y_step_q4, w, h, mc, im_h, cp, bd,
        );
    }

    #[test]
    fn convolve_sr_x_y_2d_and_intrabc_8_10_12bit_negative_stride() {
        const W: usize = 8;
        const H: usize = 8;
        const PAD: usize = 4;
        const SSTRIDE: usize = W + 2 * PAD;
        const DSTRIDE: usize = 12;

        let fp = av1_get_interp_filter_params_with_block_size(EIGHTTAP_REGULAR as InterpFilter, 8);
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

    #[test]
    #[should_panic]
    fn conv_rows_reject_uninitialized_conv_buf_read() {
        let src = [0u8; 16];
        let mut dst = [0u8; 16];
        let spec = make_spec(src.as_ptr(), 4, 0, 4, 0, 4, dst.as_mut_ptr(), 4, 4, 4, None);
        // SAFETY: `src` and `dst` are disjoint 4x4 buffers; `has_conv` is false.
        let (_, _, conv) = unsafe { raw_conv::open(spec) };
        let _ = conv.row(0);
    }
}
