// Copyright (c) the JPEG XL Project Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license in LICENSE.

//! Separable5 from lib/jxl/enc_convolve_separable5.cc: the one-lane
//! (HWY_SCALAR) separable 5x5 convolution with mirrored borders and dispatch to
//! `enc_convolve_separable5_simd` on the encoder's SIMD path (port ADR 0004).
//!
//! Highway's scalar `MulAdd` is a separate binary32 product and addition;
//! `enc_convolve_separable5.cc` uses `HWY_CAPPED(float, 16)` which is 1 lane
//! on `HWY_SCALAR`, so `rect.xsize() % 1 == 0` and the scalar tail is never
//! reached on the scalar target.

use super::base::data_parallel::{ThreadPool, run_on_pool_exclusive_no_init};
use super::base::rect::Rect;
use super::base::status::{Status, StatusCode};
use super::convolve::WeightsSeparable5;
use super::convolve_slow::slow_separable5;
use super::image::ImageF;
use super::image_ops::mirror;

const RADIUS: usize = 2;

const BORDER_LUT: [usize; 4 * 8] = [
    0, 0, 0, 0, 0, 0xBAD, 0xBAD, 0xBAD, // 1 row
    1, 0, 0, 1, 1, 0, 0xBAD, 0xBAD, // 2 rows
    1, 0, 0, 1, 2, 2, 1, 0xBAD, // 3 rows
    1, 0, 0, 1, 2, 3, 3, 2, // 4 rows
];

pub(crate) fn border_row_indices(in_ysize: usize, img_y: usize) -> [usize; 5] {
    if in_ysize <= 2 * RADIUS {
        let o = in_ysize * 8 - 6 + img_y;
        [
            BORDER_LUT[o - 2],
            BORDER_LUT[o - 1],
            img_y,
            BORDER_LUT[o + 1],
            BORDER_LUT[o + 2],
        ]
    } else if img_y < RADIUS {
        if img_y == 0 {
            [1, 0, 0, 1, 2]
        } else {
            // img_y == 1
            [0, 0, 1, 2, 3]
        }
    } else if img_y + 1 == in_ysize {
        [img_y - 2, img_y - 1, img_y, img_y, img_y - 1]
    } else {
        // img_y + 2 == in_ysize
        [img_y - 2, img_y - 1, img_y, img_y + 1, img_y + 1]
    }
}

#[inline(always)]
fn horz_convolve_first(row: &[f32], x: usize, xsize: usize, wh0: f32, wh1: f32, wh2: f32) -> f32 {
    let xi = x as i64;
    let xs = xsize as i64;
    let c = row[x];
    let mul0 = c * wh0;
    let l1 = row[mirror(xi - 1, xs) as usize];
    let l2 = row[mirror(xi - 2, xs) as usize];
    let r1 = row[x + 1];
    let r2 = row[x + 2];
    let mul1 = (l1 + r1) * wh1 + mul0;
    (l2 + r2) * wh2 + mul1
}

#[inline(always)]
fn horz_convolve(row: &[f32], x: usize, wh0: f32, wh1: f32, wh2: f32) -> f32 {
    let c = row[x];
    let mul0 = c * wh0;
    let l1 = row[x - 1];
    let r1 = row[x + 1];
    let l2 = row[x - 2];
    let r2 = row[x + 2];
    let sum1 = l1 + r1;
    let mul1 = sum1 * wh1 + mul0;
    let sum2 = l2 + r2;
    sum2 * wh2 + mul1
}

#[inline(always)]
fn horz_convolve_last(row: &[f32], x: usize, xsize: usize, wh0: f32, wh1: f32, wh2: f32) -> f32 {
    let xi = x as i64;
    let xs = xsize as i64;
    let c = row[x];
    let mul0 = c * wh0;
    let l1 = row[x - 1];
    let l2 = row[x - 2];
    let r1 = row[mirror(xi + 1, xs) as usize];
    let r2 = row[mirror(xi + 2, xs) as usize];
    let sum1 = l1 + r1;
    let mul1 = sum1 * wh1 + mul0;
    let sum2 = l2 + r2;
    sum2 * wh2 + mul1
}

fn convolve_row(
    input: &ImageF,
    rect: Rect,
    weights: &WeightsSeparable5,
    y: usize,
    border: bool,
    row_out: &mut [f32],
) {
    let xsize = rect.xsize();
    let img_y = rect.y0() + y;
    let [y_t2, y_t1, y_m, y_b1, y_b2] = if border {
        border_row_indices(input.ysize(), img_y)
    } else {
        [img_y - 2, img_y - 1, img_y, img_y + 1, img_y + 2]
    };
    let row_t2 = &input.row(y_t2)[rect.x0()..];
    let row_t1 = &input.row(y_t1)[rect.x0()..];
    let row_m = &input.row(y_m)[rect.x0()..];
    let row_b1 = &input.row(y_b1)[rect.x0()..];
    let row_b2 = &input.row(y_b2)[rect.x0()..];

    let wh0 = weights.horz[0];
    let wh1 = weights.horz[4];
    let wh2 = weights.horz[8];
    let wv0 = weights.vert[0];
    let wv1 = weights.vert[4];
    let wv2 = weights.vert[8];

    let mut x = 0usize;
    while x < RADIUS {
        let conv0 = horz_convolve_first(row_m, x, xsize, wh0, wh1, wh2) * wv0;
        let conv1t = horz_convolve_first(row_t1, x, xsize, wh0, wh1, wh2);
        let conv1b = horz_convolve_first(row_b1, x, xsize, wh0, wh1, wh2);
        let conv1 = (conv1t + conv1b) * wv1 + conv0;
        let conv2t = horz_convolve_first(row_t2, x, xsize, wh0, wh1, wh2);
        let conv2b = horz_convolve_first(row_b2, x, xsize, wh0, wh1, wh2);
        let conv2 = (conv2t + conv2b) * wv2 + conv1;
        row_out[x] = conv2;
        x += 1;
    }

    while x + 1 + RADIUS <= xsize {
        let conv0 = horz_convolve(row_m, x, wh0, wh1, wh2) * wv0;
        let conv1t = horz_convolve(row_t1, x, wh0, wh1, wh2);
        let conv1b = horz_convolve(row_b1, x, wh0, wh1, wh2);
        let conv1 = (conv1t + conv1b) * wv1 + conv0;
        let conv2t = horz_convolve(row_t2, x, wh0, wh1, wh2);
        let conv2b = horz_convolve(row_b2, x, wh0, wh1, wh2);
        let conv2 = (conv2t + conv2b) * wv2 + conv1;
        row_out[x] = conv2;
        x += 1;
    }

    while x < xsize {
        let conv0 = horz_convolve_last(row_m, x, xsize, wh0, wh1, wh2) * wv0;
        let conv1t = horz_convolve_last(row_t1, x, xsize, wh0, wh1, wh2);
        let conv1b = horz_convolve_last(row_b1, x, xsize, wh0, wh1, wh2);
        let conv1 = (conv1t + conv1b) * wv1 + conv0;
        let conv2t = horz_convolve_last(row_t2, x, xsize, wh0, wh1, wh2);
        let conv2b = horz_convolve_last(row_b2, x, xsize, wh0, wh1, wh2);
        let conv2 = (conv2t + conv2b) * wv2 + conv1;
        row_out[x] = conv2;
        x += 1;
    }
}

/// Scalar `Separable5` from lib/jxl/enc_convolve_separable5.cc.
pub fn separable5_scalar(
    input: &ImageF,
    rect: Rect,
    weights: &WeightsSeparable5,
    pool: Option<&ThreadPool>,
    out: &mut ImageF,
) -> Status {
    let min_width = 2 * RADIUS;
    if rect.xsize() < min_width {
        let out_rect = Rect::new(0, 0, out.xsize(), out.ysize());
        return slow_separable5(input, rect, weights, pool, out, out_rect);
    }
    if rect.xsize() != out.xsize() || rect.ysize() != out.ysize() {
        return Err(StatusCode::GenericError);
    }
    let mut ybegin = rect.y0();
    let mut yend = rect.y1();
    while ybegin < yend && ybegin < RADIUS {
        ybegin += 1;
    }
    while ybegin < yend && yend + RADIUS > input.ysize() {
        yend -= 1;
    }
    if ybegin > rect.y0() {
        for y in 0..(ybegin - rect.y0()) {
            convolve_row(input, rect, weights, y, true, out.row_mut(y));
        }
    }
    if yend > ybegin {
        let begin = (ybegin - rect.y0()) as u32;
        let end = (yend - rect.y0()) as u32;
        let process_row = |out: &mut ImageF, y: u32, _thread: usize| -> Status {
            convolve_row(
                input,
                rect,
                weights,
                y as usize,
                false,
                out.row_mut(y as usize),
            );
            Ok(())
        };
        // SAFETY: Each task writes only its own row of `out` and reads `input`
        // and `weights` through shared borrows.
        unsafe { run_on_pool_exclusive_no_init(pool, begin, end, out, process_row) }?;
    }
    if yend < rect.y1() {
        for y in (yend - rect.y0())..rect.ysize() {
            convolve_row(input, rect, weights, y, true, out.row_mut(y));
        }
    }
    Ok(())
}

/// `Separable5` from lib/jxl/enc_convolve_separable5.cc, dispatching to the
/// encoder's SIMD target when active.
pub fn separable5(
    input: &ImageF,
    rect: Rect,
    weights: &WeightsSeparable5,
    pool: Option<&ThreadPool>,
    out: &mut ImageF,
) -> Status {
    if let Some(target) = super::hwy::encoder_target() {
        return super::enc_convolve_separable5_simd::separable5_simd(
            target, input, rect, weights, pool, out,
        );
    }
    separable5_scalar(input, rect, weights, pool, out)
}
