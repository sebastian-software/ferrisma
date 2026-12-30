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

// Ported from upstream/aom/aom_dsp/psnr.c.

use crate::aom_dsp::aom_dsp_rtcd::{aom_highbd_sse, aom_sse, aom_var_2d_u16, aom_var_2d_u8};
use crate::aom_dsp::sse::sse_row;
use crate::aom_ports::mem::CONVERT_TO_SHORTPTR;
use crate::platform::c_assert;
use crate::types::*;

#[inline]
fn sse_to_psnr(samples: f64, peak: f64, sse: f64) -> f64 {
    if sse > 0.0f64 {
        let psnr = 10.0f64 * (samples * peak * peak / sse).log10();
        if psnr > MAX_PSNR {
            MAX_PSNR
        } else {
            psnr
        }
    } else {
        MAX_PSNR
    }
}

#[inline]
fn highbd_sse_shift_row(a: &[u16], b: &[u16], input_shift: u32) -> i64 {
    let mut sse: i64 = 0;
    for (&av, &bv) in a.iter().zip(b) {
        let diff = i64::from((i32::from(av) >> input_shift) - (i32::from(bv) >> input_shift));
        sse = sse.wrapping_add(diff.wrapping_mul(diff));
    }
    sse
}

#[inline]
fn var_from_plane_sum(var_2d: u64, width: i32, height: i32) -> u64 {
    var_2d.wrapping_div(width.wrapping_mul(height) as u64)
}

#[inline]
fn plane_offset(vstart: i32, stride: i32, hstart: i32) -> isize {
    vstart as isize * stride as isize + hstart as isize
}

#[inline]
fn validate_plane_sse(
    is_y: bool,
    highbd: bool,
    a_w: i32,
    b_w: i32,
    a_h: i32,
    b_h: i32,
    a_flags: i32,
    b_flags: i32,
) {
    if is_y {
        c_assert!(
            a_w == b_w,
            c"a->y_crop_width == b->y_crop_width",
            c"upstream/aom/aom_dsp/psnr.c",
            193,
            c"aom_get_y_sse"
        );
        c_assert!(
            a_h == b_h,
            c"a->y_crop_height == b->y_crop_height",
            c"upstream/aom/aom_dsp/psnr.c",
            194,
            c"aom_get_y_sse"
        );
    } else {
        c_assert!(
            a_w == b_w,
            c"a->uv_crop_width == b->uv_crop_width",
            c"upstream/aom/aom_dsp/psnr.c",
            210,
            c"aom_get_u_sse"
        );
        c_assert!(
            a_h == b_h,
            c"a->uv_crop_height == b->uv_crop_height",
            c"upstream/aom/aom_dsp/psnr.c",
            211,
            c"aom_get_u_sse"
        );
    }
    if highbd {
        c_assert!(
            a_flags & YV12_FLAG_HIGHBITDEPTH != 0,
            c"(a->flags & YV12_FLAG_HIGHBITDEPTH) != 0",
            c"upstream/aom/aom_dsp/psnr.c",
            268,
            c"aom_highbd_get_y_sse"
        );
        c_assert!(
            b_flags & YV12_FLAG_HIGHBITDEPTH != 0,
            c"(b->flags & YV12_FLAG_HIGHBITDEPTH) != 0",
            c"upstream/aom/aom_dsp/psnr.c",
            269,
            c"aom_highbd_get_y_sse"
        );
    }
}

#[inline]
fn validate_psnr_dims(
    a_y_w: i32,
    b_y_w: i32,
    a_y_h: i32,
    b_y_h: i32,
    a_uv_w: i32,
    b_uv_w: i32,
    a_uv_h: i32,
    b_uv_h: i32,
) {
    c_assert!(
        a_y_w == b_y_w,
        c"a->y_crop_width == b->y_crop_width",
        c"upstream/aom/aom_dsp/psnr.c",
        349,
        c"aom_calc_highbd_psnr"
    );
    c_assert!(
        a_y_h == b_y_h,
        c"a->y_crop_height == b->y_crop_height",
        c"upstream/aom/aom_dsp/psnr.c",
        350,
        c"aom_calc_highbd_psnr"
    );
    c_assert!(
        a_uv_w == b_uv_w,
        c"a->uv_crop_width == b->uv_crop_width",
        c"upstream/aom/aom_dsp/psnr.c",
        351,
        c"aom_calc_highbd_psnr"
    );
    c_assert!(
        a_uv_h == b_uv_h,
        c"a->uv_crop_height == b->uv_crop_height",
        c"upstream/aom/aom_dsp/psnr.c",
        352,
        c"aom_calc_highbd_psnr"
    );
}

#[inline]
fn invalid_plane(highbd: bool) -> i64 {
    let line = if highbd { 324 } else { 331 };
    c_assert!(
        false,
        c"plane >= 0 && plane <= 2",
        c"upstream/aom/aom_dsp/psnr.c",
        line,
        c"aom_get_sse_plane"
    );
    0
}

fn compute_psnr_arrays(
    widths: [i32; 3],
    heights: [i32; 3],
    peak: f64,
    mut plane_sse: impl FnMut(usize, i32, i32) -> u64,
) -> ([f64; 4], [u64; 4], [u32; 4]) {
    let mut psnr = [0.0f64; 4];
    let mut sse_arr = [0u64; 4];
    let mut samples_arr = [0u32; 4];
    let mut total_sse: u64 = 0;
    let mut total_samples: u32 = 0;
    for i in 0..3 {
        let w = widths[i];
        let h = heights[i];
        let samples = w.wrapping_mul(h) as u32;
        let sse = plane_sse(i, w, h);
        sse_arr[1 + i] = sse;
        samples_arr[1 + i] = samples;
        psnr[1 + i] = sse_to_psnr(samples as f64, peak, sse as f64);
        total_sse = total_sse.wrapping_add(sse);
        total_samples = total_samples.wrapping_add(samples);
    }
    sse_arr[0] = total_sse;
    samples_arr[0] = total_samples;
    psnr[0] = sse_to_psnr(total_samples as f64, peak, total_sse as f64);
    (psnr, sse_arr, samples_arr)
}

#[inline]
fn tiled_sse(
    width: i32,
    height: i32,
    mut strip_sse: impl FnMut(isize, isize, usize, isize) -> i64,
    mut tile_16x16_sse: impl FnMut(isize, isize) -> i64,
) -> i64 {
    if width <= 0 || height <= 0 {
        return 0;
    }
    let dw = width % 16;
    let dh = height % 16;
    let w_main = width - dw;
    let h_main = height - dh;
    let mut total: i64 = 0;
    if dw > 0 {
        total = total.wrapping_add(strip_sse(w_main as isize, 0, dw as usize, height as isize));
    }
    if dh > 0 && w_main > 0 {
        total = total.wrapping_add(strip_sse(0, h_main as isize, w_main as usize, dh as isize));
    }
    for y in 0..(height / 16) as isize {
        for x in 0..(width / 16) as isize {
            total = total.wrapping_add(tile_16x16_sse(x * 16, y * 16));
        }
    }
    total
}

// SAFETY: caller guarantees `a` and `b` point to `height` readable rows of
// `width` `u8` samples at `a_stride` and `b_stride`, and `aom_sse` RTCD is
// initialized.
unsafe fn get_sse(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    width: i32,
    height: i32,
) -> i64 {
    let sse_fn = aom_sse.expect("non-null function pointer");
    tiled_sse(
        width,
        height,
        |x0, y0, w, h| {
            let mut sum: i64 = 0;
            for y in y0..y0 + h {
                let ra = core::slice::from_raw_parts(a.offset(y * a_stride as isize + x0), w);
                let rb = core::slice::from_raw_parts(b.offset(y * b_stride as isize + x0), w);
                sum = sum.wrapping_add(sse_row(ra, rb));
            }
            sum
        },
        |x, y| {
            sse_fn(
                a.offset(y * a_stride as isize + x),
                a_stride,
                b.offset(y * b_stride as isize + x),
                b_stride,
                16,
                16,
            )
        },
    )
}

// SAFETY: caller guarantees `a8` and `b8` are `CONVERT_TO_BYTEPTR`-encoded
// pointers to `height` readable rows of `width` `u16` samples at `a_stride`
// and `b_stride`, and `aom_highbd_sse` RTCD is initialized.
unsafe fn highbd_get_sse(
    a8: *const u8,
    a_stride: i32,
    b8: *const u8,
    b_stride: i32,
    width: i32,
    height: i32,
) -> i64 {
    let a = CONVERT_TO_SHORTPTR(a8).cast_const();
    let b = CONVERT_TO_SHORTPTR(b8).cast_const();
    let sse_fn = aom_highbd_sse.expect("non-null function pointer");
    tiled_sse(
        width,
        height,
        |x0, y0, w, h| {
            let mut sum: i64 = 0;
            for y in y0..y0 + h {
                let ra = core::slice::from_raw_parts(a.offset(y * a_stride as isize + x0), w);
                let rb = core::slice::from_raw_parts(b.offset(y * b_stride as isize + x0), w);
                sum = sum.wrapping_add(sse_row(ra, rb));
            }
            sum
        },
        |x, y| {
            sse_fn(
                a8.wrapping_offset(y * a_stride as isize + x),
                a_stride,
                b8.wrapping_offset(y * b_stride as isize + x),
                b_stride,
                16,
                16,
            )
        },
    )
}

// SAFETY: caller guarantees `a` points to a valid `YV12_BUFFER_CONFIG` whose
// `plane` (`0..3`) buffer covers `[hstart..hstart+width] x [vstart..vstart+height]`
// (encoded via `CONVERT_TO_BYTEPTR` when `highbd`), and RTCD `aom_var_2d_u{8,16}`
// is initialized.
#[inline]
unsafe fn plane_var(
    a: *const YV12_BUFFER_CONFIG,
    plane: usize,
    hstart: i32,
    width: i32,
    vstart: i32,
    height: i32,
    highbd: bool,
) -> u64 {
    let stride = (*a).c2rust_unnamed_3.strides[usize::from(plane != 0)];
    let base = (*a).c2rust_unnamed_4.buffers[plane];
    let ptr = base.wrapping_offset(plane_offset(vstart, stride, hstart));
    let var_2d = if highbd {
        aom_var_2d_u16.expect("non-null function pointer")(ptr, stride, width, height)
    } else {
        aom_var_2d_u8.expect("non-null function pointer")(ptr, stride, width, height)
    };
    var_from_plane_sum(var_2d, width, height)
}

// SAFETY: caller guarantees `a` and `b` point to valid `YV12_BUFFER_CONFIG`
// structs whose `plane` (`0..3`) buffers cover `[hstart..hstart+width] x
// [vstart..vstart+height]` (encoded via `CONVERT_TO_BYTEPTR` when `highbd`).
#[inline]
unsafe fn plane_sse_part(
    a: *const YV12_BUFFER_CONFIG,
    b: *const YV12_BUFFER_CONFIG,
    plane: usize,
    hstart: i32,
    width: i32,
    vstart: i32,
    height: i32,
    highbd: bool,
) -> i64 {
    let s_idx = usize::from(plane != 0);
    let a_stride = (*a).c2rust_unnamed_3.strides[s_idx];
    let b_stride = (*b).c2rust_unnamed_3.strides[s_idx];
    let pa = (*a).c2rust_unnamed_4.buffers[plane]
        .wrapping_offset(plane_offset(vstart, a_stride, hstart));
    let pb = (*b).c2rust_unnamed_4.buffers[plane]
        .wrapping_offset(plane_offset(vstart, b_stride, hstart));
    if highbd {
        highbd_get_sse(pa, a_stride, pb, b_stride, width, height)
    } else {
        get_sse(pa, a_stride, pb, b_stride, width, height)
    }
}

// SAFETY: caller guarantees `a` and `b` point to valid `YV12_BUFFER_CONFIG`
// structs with matching crop dimensions on `plane` (`0..3`) and readable plane
// buffers (with `YV12_FLAG_HIGHBITDEPTH` set when `highbd`).
#[inline]
unsafe fn plane_sse_full(
    a: *const YV12_BUFFER_CONFIG,
    b: *const YV12_BUFFER_CONFIG,
    plane: usize,
    highbd: bool,
) -> i64 {
    let s_idx = usize::from(plane != 0);
    let aw = (*a).c2rust_unnamed_1.crop_widths[s_idx];
    let bw = (*b).c2rust_unnamed_1.crop_widths[s_idx];
    let ah = (*a).c2rust_unnamed_2.crop_heights[s_idx];
    let bh = (*b).c2rust_unnamed_2.crop_heights[s_idx];
    validate_plane_sse(plane == 0, highbd, aw, bw, ah, bh, (*a).flags, (*b).flags);
    let a_stride = (*a).c2rust_unnamed_3.strides[s_idx];
    let b_stride = (*b).c2rust_unnamed_3.strides[s_idx];
    let pa = (*a).c2rust_unnamed_4.buffers[plane];
    let pb = (*b).c2rust_unnamed_4.buffers[plane];
    if highbd {
        highbd_get_sse(pa, a_stride, pb, b_stride, aw, ah)
    } else {
        get_sse(pa, a_stride, pb, b_stride, aw, ah)
    }
}

// SAFETY: caller guarantees `a` points to a valid 8-bit `YV12_BUFFER_CONFIG`
// whose Y plane covers `[hstart..hstart+width] x [vstart..vstart+height]`.
pub unsafe extern "C-unwind" fn aom_get_y_var(
    a: *const YV12_BUFFER_CONFIG,
    hstart: i32,
    width: i32,
    vstart: i32,
    height: i32,
) -> u64 {
    plane_var(a, 0, hstart, width, vstart, height, false)
}

// SAFETY: caller guarantees `a` points to a valid 8-bit `YV12_BUFFER_CONFIG`
// whose U plane covers `[hstart..hstart+width] x [vstart..vstart+height]`.
pub unsafe extern "C-unwind" fn aom_get_u_var(
    a: *const YV12_BUFFER_CONFIG,
    hstart: i32,
    width: i32,
    vstart: i32,
    height: i32,
) -> u64 {
    plane_var(a, 1, hstart, width, vstart, height, false)
}

// SAFETY: caller guarantees `a` points to a valid 8-bit `YV12_BUFFER_CONFIG`
// whose V plane covers `[hstart..hstart+width] x [vstart..vstart+height]`.
pub unsafe extern "C-unwind" fn aom_get_v_var(
    a: *const YV12_BUFFER_CONFIG,
    hstart: i32,
    width: i32,
    vstart: i32,
    height: i32,
) -> u64 {
    plane_var(a, 2, hstart, width, vstart, height, false)
}

// SAFETY: caller guarantees `a` and `b` point to valid 8-bit `YV12_BUFFER_CONFIG`
// buffers whose Y planes cover `[hstart..hstart+width] x [vstart..vstart+height]`.
pub unsafe extern "C-unwind" fn aom_get_y_sse_part(
    a: *const YV12_BUFFER_CONFIG,
    b: *const YV12_BUFFER_CONFIG,
    hstart: i32,
    width: i32,
    vstart: i32,
    height: i32,
) -> i64 {
    plane_sse_part(a, b, 0, hstart, width, vstart, height, false)
}

// SAFETY: caller guarantees `a` and `b` point to valid 8-bit `YV12_BUFFER_CONFIG`
// buffers with matching Y crop dimensions.
pub unsafe extern "C-unwind" fn aom_get_y_sse(
    a: *const YV12_BUFFER_CONFIG,
    b: *const YV12_BUFFER_CONFIG,
) -> i64 {
    plane_sse_full(a, b, 0, false)
}

// SAFETY: caller guarantees `a` and `b` point to valid 8-bit `YV12_BUFFER_CONFIG`
// buffers whose U planes cover `[hstart..hstart+width] x [vstart..vstart+height]`.
pub unsafe extern "C-unwind" fn aom_get_u_sse_part(
    a: *const YV12_BUFFER_CONFIG,
    b: *const YV12_BUFFER_CONFIG,
    hstart: i32,
    width: i32,
    vstart: i32,
    height: i32,
) -> i64 {
    plane_sse_part(a, b, 1, hstart, width, vstart, height, false)
}

// SAFETY: caller guarantees `a` and `b` point to valid 8-bit `YV12_BUFFER_CONFIG`
// buffers with matching UV crop dimensions.
pub unsafe extern "C-unwind" fn aom_get_u_sse(
    a: *const YV12_BUFFER_CONFIG,
    b: *const YV12_BUFFER_CONFIG,
) -> i64 {
    plane_sse_full(a, b, 1, false)
}

// SAFETY: caller guarantees `a` and `b` point to valid 8-bit `YV12_BUFFER_CONFIG`
// buffers whose V planes cover `[hstart..hstart+width] x [vstart..vstart+height]`.
pub unsafe extern "C-unwind" fn aom_get_v_sse_part(
    a: *const YV12_BUFFER_CONFIG,
    b: *const YV12_BUFFER_CONFIG,
    hstart: i32,
    width: i32,
    vstart: i32,
    height: i32,
) -> i64 {
    plane_sse_part(a, b, 2, hstart, width, vstart, height, false)
}

// SAFETY: caller guarantees `a` and `b` point to valid 8-bit `YV12_BUFFER_CONFIG`
// buffers with matching UV crop dimensions.
pub unsafe extern "C-unwind" fn aom_get_v_sse(
    a: *const YV12_BUFFER_CONFIG,
    b: *const YV12_BUFFER_CONFIG,
) -> i64 {
    plane_sse_full(a, b, 2, false)
}

// SAFETY: caller guarantees `a` points to a valid high-bitdepth `YV12_BUFFER_CONFIG`
// whose Y plane covers `[hstart..hstart+width] x [vstart..vstart+height]`.
pub unsafe extern "C-unwind" fn aom_highbd_get_y_var(
    a: *const YV12_BUFFER_CONFIG,
    hstart: i32,
    width: i32,
    vstart: i32,
    height: i32,
) -> u64 {
    plane_var(a, 0, hstart, width, vstart, height, true)
}

// SAFETY: caller guarantees `a` points to a valid high-bitdepth `YV12_BUFFER_CONFIG`
// whose U plane covers `[hstart..hstart+width] x [vstart..vstart+height]`.
pub unsafe extern "C-unwind" fn aom_highbd_get_u_var(
    a: *const YV12_BUFFER_CONFIG,
    hstart: i32,
    width: i32,
    vstart: i32,
    height: i32,
) -> u64 {
    plane_var(a, 1, hstart, width, vstart, height, true)
}

// SAFETY: caller guarantees `a` points to a valid high-bitdepth `YV12_BUFFER_CONFIG`
// whose V plane covers `[hstart..hstart+width] x [vstart..vstart+height]`.
pub unsafe extern "C-unwind" fn aom_highbd_get_v_var(
    a: *const YV12_BUFFER_CONFIG,
    hstart: i32,
    width: i32,
    vstart: i32,
    height: i32,
) -> u64 {
    plane_var(a, 2, hstart, width, vstart, height, true)
}

// SAFETY: caller guarantees `a` and `b` point to valid high-bitdepth
// `YV12_BUFFER_CONFIG` buffers whose Y planes cover `[hstart..hstart+width] x
// [vstart..vstart+height]`.
pub unsafe extern "C-unwind" fn aom_highbd_get_y_sse_part(
    a: *const YV12_BUFFER_CONFIG,
    b: *const YV12_BUFFER_CONFIG,
    hstart: i32,
    width: i32,
    vstart: i32,
    height: i32,
) -> i64 {
    plane_sse_part(a, b, 0, hstart, width, vstart, height, true)
}

// SAFETY: caller guarantees `a` and `b` point to valid high-bitdepth
// `YV12_BUFFER_CONFIG` buffers with matching Y crop dimensions.
pub unsafe extern "C-unwind" fn aom_highbd_get_y_sse(
    a: *const YV12_BUFFER_CONFIG,
    b: *const YV12_BUFFER_CONFIG,
) -> i64 {
    plane_sse_full(a, b, 0, true)
}

// SAFETY: caller guarantees `a` and `b` point to valid high-bitdepth
// `YV12_BUFFER_CONFIG` buffers whose U planes cover `[hstart..hstart+width] x
// [vstart..vstart+height]`.
pub unsafe extern "C-unwind" fn aom_highbd_get_u_sse_part(
    a: *const YV12_BUFFER_CONFIG,
    b: *const YV12_BUFFER_CONFIG,
    hstart: i32,
    width: i32,
    vstart: i32,
    height: i32,
) -> i64 {
    plane_sse_part(a, b, 1, hstart, width, vstart, height, true)
}

// SAFETY: caller guarantees `a` and `b` point to valid high-bitdepth
// `YV12_BUFFER_CONFIG` buffers with matching UV crop dimensions.
pub unsafe extern "C-unwind" fn aom_highbd_get_u_sse(
    a: *const YV12_BUFFER_CONFIG,
    b: *const YV12_BUFFER_CONFIG,
) -> i64 {
    plane_sse_full(a, b, 1, true)
}

// SAFETY: caller guarantees `a` and `b` point to valid high-bitdepth
// `YV12_BUFFER_CONFIG` buffers whose V planes cover `[hstart..hstart+width] x
// [vstart..vstart+height]`.
pub unsafe extern "C-unwind" fn aom_highbd_get_v_sse_part(
    a: *const YV12_BUFFER_CONFIG,
    b: *const YV12_BUFFER_CONFIG,
    hstart: i32,
    width: i32,
    vstart: i32,
    height: i32,
) -> i64 {
    plane_sse_part(a, b, 2, hstart, width, vstart, height, true)
}

// SAFETY: caller guarantees `a` and `b` point to valid high-bitdepth
// `YV12_BUFFER_CONFIG` buffers with matching UV crop dimensions.
pub unsafe extern "C-unwind" fn aom_highbd_get_v_sse(
    a: *const YV12_BUFFER_CONFIG,
    b: *const YV12_BUFFER_CONFIG,
) -> i64 {
    plane_sse_full(a, b, 2, true)
}

// SAFETY: caller guarantees `a` and `b` point to valid `YV12_BUFFER_CONFIG`
// buffers with matching crop dimensions for `plane` (`0..=2`), and highbd flags
// set when `highbd != 0`.
pub unsafe extern "C-unwind" fn aom_get_sse_plane(
    a: *const YV12_BUFFER_CONFIG,
    b: *const YV12_BUFFER_CONFIG,
    plane: i32,
    highbd: i32,
) -> i64 {
    match (highbd != 0, plane) {
        (true, 0) => aom_highbd_get_y_sse(a, b),
        (true, 1) => aom_highbd_get_u_sse(a, b),
        (true, 2) => aom_highbd_get_v_sse(a, b),
        (false, 0) => aom_get_y_sse(a, b),
        (false, 1) => aom_get_u_sse(a, b),
        (false, 2) => aom_get_v_sse(a, b),
        _ => invalid_plane(highbd != 0),
    }
}

// SAFETY: caller guarantees `a` and `b` point to valid `YV12_BUFFER_CONFIG`
// buffers with matching Y and UV crop dimensions and readable planes, and
// `psnr` is valid for writes (it may point to uninitialized `PSNR_STATS`).
pub unsafe extern "C-unwind" fn aom_calc_highbd_psnr(
    a: *const YV12_BUFFER_CONFIG,
    b: *const YV12_BUFFER_CONFIG,
    psnr: *mut PSNR_STATS,
    bit_depth: u32,
    in_bit_depth: u32,
) {
    let a_yw = (*a).c2rust_unnamed_1.c2rust_unnamed.y_crop_width;
    let b_yw = (*b).c2rust_unnamed_1.c2rust_unnamed.y_crop_width;
    let a_yh = (*a).c2rust_unnamed_2.c2rust_unnamed.y_crop_height;
    let b_yh = (*b).c2rust_unnamed_2.c2rust_unnamed.y_crop_height;
    let a_uw = (*a).c2rust_unnamed_1.c2rust_unnamed.uv_crop_width;
    let b_uw = (*b).c2rust_unnamed_1.c2rust_unnamed.uv_crop_width;
    let a_uh = (*a).c2rust_unnamed_2.c2rust_unnamed.uv_crop_height;
    let b_uh = (*b).c2rust_unnamed_2.c2rust_unnamed.uv_crop_height;
    validate_psnr_dims(a_yw, b_yw, a_yh, b_yh, a_uw, b_uw, a_uh, b_uh);

    let widths = [a_yw, a_uw, a_uw];
    let heights = [a_yh, a_uh, a_uh];
    let a_strides = [
        (*a).c2rust_unnamed_3.c2rust_unnamed.y_stride,
        (*a).c2rust_unnamed_3.c2rust_unnamed.uv_stride,
        (*a).c2rust_unnamed_3.c2rust_unnamed.uv_stride,
    ];
    let b_strides = [
        (*b).c2rust_unnamed_3.c2rust_unnamed.y_stride,
        (*b).c2rust_unnamed_3.c2rust_unnamed.uv_stride,
        (*b).c2rust_unnamed_3.c2rust_unnamed.uv_stride,
    ];
    let a_bufs = (*a).c2rust_unnamed_4.buffers;
    let b_bufs = (*b).c2rust_unnamed_4.buffers;
    let is_hbd = (*a).flags & YV12_FLAG_HIGHBITDEPTH != 0;
    let input_shift = bit_depth.wrapping_sub(in_bit_depth);
    let peak = (255u32 << in_bit_depth.wrapping_sub(8)) as f64;

    let (p_arr, s_arr, n_arr) = compute_psnr_arrays(widths, heights, peak, |i, w, h| {
        if is_hbd {
            if input_shift != 0 {
                let pa = CONVERT_TO_SHORTPTR(a_bufs[i]).cast_const();
                let pb = CONVERT_TO_SHORTPTR(b_bufs[i]).cast_const();
                let mut total: i64 = 0;
                if w > 0 && h > 0 {
                    for y in 0..h as isize {
                        let ra = core::slice::from_raw_parts(
                            pa.offset(y * a_strides[i] as isize),
                            w as usize,
                        );
                        let rb = core::slice::from_raw_parts(
                            pb.offset(y * b_strides[i] as isize),
                            w as usize,
                        );
                        total = total.wrapping_add(highbd_sse_shift_row(ra, rb, input_shift));
                    }
                }
                total as u64
            } else {
                highbd_get_sse(a_bufs[i], a_strides[i], b_bufs[i], b_strides[i], w, h) as u64
            }
        } else {
            get_sse(a_bufs[i], a_strides[i], b_bufs[i], b_strides[i], w, h) as u64
        }
    });
    (&raw mut (*psnr).psnr).write(p_arr);
    (&raw mut (*psnr).sse).write(s_arr);
    (&raw mut (*psnr).samples).write(n_arr);

    if is_hbd && in_bit_depth < bit_depth {
        let hbd_peak = (255u32 << bit_depth.wrapping_sub(8)) as f64;
        let (p_hbd, s_hbd, n_hbd) = compute_psnr_arrays(widths, heights, hbd_peak, |i, w, h| {
            highbd_get_sse(a_bufs[i], a_strides[i], b_bufs[i], b_strides[i], w, h) as u64
        });
        (&raw mut (*psnr).psnr_hbd).write(p_hbd);
        (&raw mut (*psnr).sse_hbd).write(s_hbd);
        (&raw mut (*psnr).samples_hbd).write(n_hbd);
    }
}

// SAFETY: caller guarantees `a` and `b` point to valid 8-bit `YV12_BUFFER_CONFIG`
// buffers with matching Y and UV crop dimensions and readable planes, and
// `psnr` is valid for writes (it may point to uninitialized `PSNR_STATS`).
pub unsafe extern "C-unwind" fn aom_calc_psnr(
    a: *const YV12_BUFFER_CONFIG,
    b: *const YV12_BUFFER_CONFIG,
    psnr: *mut PSNR_STATS,
) {
    let a_yw = (*a).c2rust_unnamed_1.c2rust_unnamed.y_crop_width;
    let b_yw = (*b).c2rust_unnamed_1.c2rust_unnamed.y_crop_width;
    let a_yh = (*a).c2rust_unnamed_2.c2rust_unnamed.y_crop_height;
    let b_yh = (*b).c2rust_unnamed_2.c2rust_unnamed.y_crop_height;
    let a_uw = (*a).c2rust_unnamed_1.c2rust_unnamed.uv_crop_width;
    let b_uw = (*b).c2rust_unnamed_1.c2rust_unnamed.uv_crop_width;
    let a_uh = (*a).c2rust_unnamed_2.c2rust_unnamed.uv_crop_height;
    let b_uh = (*b).c2rust_unnamed_2.c2rust_unnamed.uv_crop_height;
    validate_psnr_dims(a_yw, b_yw, a_yh, b_yh, a_uw, b_uw, a_uh, b_uh);

    let widths = [a_yw, a_uw, a_uw];
    let heights = [a_yh, a_uh, a_uh];
    let a_strides = [
        (*a).c2rust_unnamed_3.c2rust_unnamed.y_stride,
        (*a).c2rust_unnamed_3.c2rust_unnamed.uv_stride,
        (*a).c2rust_unnamed_3.c2rust_unnamed.uv_stride,
    ];
    let b_strides = [
        (*b).c2rust_unnamed_3.c2rust_unnamed.y_stride,
        (*b).c2rust_unnamed_3.c2rust_unnamed.uv_stride,
        (*b).c2rust_unnamed_3.c2rust_unnamed.uv_stride,
    ];
    let a_bufs = (*a).c2rust_unnamed_4.buffers;
    let b_bufs = (*b).c2rust_unnamed_4.buffers;

    let (p_arr, s_arr, n_arr) = compute_psnr_arrays(widths, heights, 255.0f64, |i, w, h| {
        get_sse(a_bufs[i], a_strides[i], b_bufs[i], b_strides[i], w, h) as u64
    });
    (&raw mut (*psnr).psnr).write(p_arr);
    (&raw mut (*psnr).sse).write(s_arr);
    (&raw mut (*psnr).samples).write(n_arr);
}

#[cfg(test)]
mod tests {
    use core::mem::MaybeUninit;

    use super::*;
    use crate::aom_dsp::aom_dsp_rtcd::aom_dsp_rtcd;

    #[test]
    fn calc_psnr_handles_uninitialized_output_and_non_multiple_of_16_dims() {
        // SAFETY: initializes RTCD function pointers before calling PSNR helpers.
        unsafe { aom_dsp_rtcd() };

        let (w, h) = (19usize, 17usize);
        let (uw, uh) = (10usize, 9usize);
        let mut ay = vec![100u8; w * h];
        let mut by = vec![102u8; w * h];
        let mut au = vec![128u8; uw * uh];
        let mut bu = vec![128u8; uw * uh];
        let mut av = vec![64u8; uw * uh];
        let mut bv = vec![65u8; uw * uh];

        let mut cfg_a: YV12_BUFFER_CONFIG = unsafe { core::mem::zeroed() };
        let mut cfg_b: YV12_BUFFER_CONFIG = unsafe { core::mem::zeroed() };
        cfg_a.c2rust_unnamed_1.c2rust_unnamed.y_crop_width = w as i32;
        cfg_a.c2rust_unnamed_2.c2rust_unnamed.y_crop_height = h as i32;
        cfg_a.c2rust_unnamed_1.c2rust_unnamed.uv_crop_width = uw as i32;
        cfg_a.c2rust_unnamed_2.c2rust_unnamed.uv_crop_height = uh as i32;
        cfg_a.c2rust_unnamed_3.c2rust_unnamed.y_stride = w as i32;
        cfg_a.c2rust_unnamed_3.c2rust_unnamed.uv_stride = uw as i32;
        cfg_a.c2rust_unnamed_4.buffers = [ay.as_mut_ptr(), au.as_mut_ptr(), av.as_mut_ptr()];

        cfg_b.c2rust_unnamed_1.c2rust_unnamed.y_crop_width = w as i32;
        cfg_b.c2rust_unnamed_2.c2rust_unnamed.y_crop_height = h as i32;
        cfg_b.c2rust_unnamed_1.c2rust_unnamed.uv_crop_width = uw as i32;
        cfg_b.c2rust_unnamed_2.c2rust_unnamed.uv_crop_height = uh as i32;
        cfg_b.c2rust_unnamed_3.c2rust_unnamed.y_stride = w as i32;
        cfg_b.c2rust_unnamed_3.c2rust_unnamed.uv_stride = uw as i32;
        cfg_b.c2rust_unnamed_4.buffers = [by.as_mut_ptr(), bu.as_mut_ptr(), bv.as_mut_ptr()];

        let mut out = MaybeUninit::<PSNR_STATS>::uninit();
        // SAFETY: `cfg_a`/`cfg_b` point to valid 8-bit plane buffers; `out` is writable.
        unsafe { aom_calc_psnr(&cfg_a, &cfg_b, out.as_mut_ptr()) };

        // SAFETY: `aom_calc_psnr` initializes `sse`, `samples`, and `psnr`.
        let (sse, samples) = unsafe {
            let p = out.as_ptr();
            ((*p).sse, (*p).samples)
        };
        assert_eq!(sse[1], (w * h * 4) as u64);
        assert_eq!(sse[2], 0);
        assert_eq!(sse[3], (uw * uh) as u64);
        assert_eq!(sse[0], sse[1] + sse[2] + sse[3]);
        assert_eq!(
            samples,
            [
                (w * h + 2 * uw * uh) as u32,
                (w * h) as u32,
                (uw * uh) as u32,
                (uw * uh) as u32
            ]
        );
    }

    #[test]
    fn plane_offset_widens_to_isize_without_i32_overflow() {
        assert_eq!(plane_offset(22904, 93760, 4608), 2_147_483_648isize);
        assert_eq!(plane_offset(22904, -93760, 4608), -2_147_474_432isize);
    }
}
