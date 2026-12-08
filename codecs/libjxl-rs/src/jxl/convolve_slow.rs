// Copyright (c) the JPEG XL Project Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license in LICENSE.

//! SlowSymmetric3 and SlowSeparable5 from lib/jxl/convolve_slow.cc.
//!
//! Contraction: Clang's default `-ffp-contract=on` fuses the first product of
//! `row_in[ix] * wc + (row_in[xm1] + row_in[xp1]) * wlr` with the addition in
//! the pinned native AArch64 object (FMADD after the separate second product),
//! then adds that sum to `sum` separately. Baseline x86-64 has no FMA and keeps
//! both products and additions separate. `kernel_row` reproduces both.
//! Similarly, SlowSeparablePixel's `mul += row[sx] * wx * wy` contracts
//! `(row[sx] * wx) * wy + mul` on AArch64 (`mul_add_f32`).
use super::base::data_parallel::{ThreadPool, run_on_pool_exclusive_no_init};
use super::base::float::mul_add_f32;
use super::base::rect::Rect;
use super::base::status::{Status, StatusCode, StatusOr};
use super::convolve::{WeightsSeparable5, WeightsSymmetric3};
use super::image::ImageF;
use super::image_ops::{Wrap, WrapMirror, WrapUnchanged};

#[cfg(target_arch = "aarch64")]
fn kernel_row(center: f32, wc: f32, neighbors: f32, wlr: f32) -> f32 {
    center.mul_add(wc, neighbors * wlr)
}
#[cfg(not(target_arch = "aarch64"))]
fn kernel_row(center: f32, wc: f32, neighbors: f32, wlr: f32) -> f32 {
    center * wc + neighbors * wlr
}

fn slow_symmetric3_pixel<WrapX: Wrap, WrapY: Wrap>(
    input: &ImageF,
    ix: i64,
    iy: i64,
    xsize: i64,
    ysize: i64,
    weights: &WeightsSymmetric3,
) -> f32 {
    let mut sum = 0.0f32;

    // ix: image; kx: kernel
    for ky in -1i64..=1 {
        let y = WrapY::wrap(iy + ky, ysize);
        let row_in = input.row(y as usize);

        let wc = if ky == 0 { weights.c[0] } else { weights.r[0] };
        let wlr = if ky == 0 { weights.r[0] } else { weights.d[0] };

        let xm1 = WrapX::wrap(ix - 1, xsize);
        let xp1 = WrapX::wrap(ix + 1, xsize);
        sum += kernel_row(
            row_in[ix as usize],
            wc,
            row_in[xm1 as usize] + row_in[xp1 as usize],
            wlr,
        );
    }
    sum
}

fn slow_symmetric3_row<WrapY: Wrap>(
    input: &ImageF,
    iy: i64,
    xsize: i64,
    ysize: i64,
    weights: &WeightsSymmetric3,
    row_out: &mut [f32],
) {
    row_out[0] = slow_symmetric3_pixel::<WrapMirror, WrapY>(input, 0, iy, xsize, ysize, weights);
    for ix in 1..xsize - 1 {
        row_out[ix as usize] =
            slow_symmetric3_pixel::<WrapUnchanged, WrapY>(input, ix, iy, xsize, ysize, weights);
    }
    {
        let ix = xsize - 1;
        row_out[ix as usize] =
            slow_symmetric3_pixel::<WrapMirror, WrapY>(input, ix, iy, xsize, ysize, weights);
    }
}

/// Original SlowSymmetric3. As in the source, rows and columns are indexed
/// from the planes' origins and only the rectangle's size is used; the input
/// and output planes are separate owners.
pub fn slow_symmetric3(
    input: &ImageF,
    rect: Rect,
    weights: &WeightsSymmetric3,
    pool: Option<&ThreadPool>,
    out: &mut ImageF,
) -> Status {
    let xsize = rect.xsize() as i64;
    let ysize = rect.ysize() as i64;
    const RADIUS: i64 = 1;

    let process_row = |out: &mut ImageF, task: u32, _thread: usize| -> Status {
        let iy = i64::from(task);
        let out_row = out.row_mut(iy as usize);

        if iy < RADIUS || iy >= ysize - RADIUS {
            slow_symmetric3_row::<WrapMirror>(input, iy, xsize, ysize, weights, out_row);
        } else {
            slow_symmetric3_row::<WrapUnchanged>(input, iy, xsize, ysize, weights, out_row);
        }
        Ok(())
    };
    // SAFETY: The rows write only the exclusively borrowed output plane and
    // read the input plane and weights through shared borrows; none of them
    // holds a thread-affine value.
    unsafe { run_on_pool_exclusive_no_init(pool, 0, ysize as u32, out, process_row) }?;
    Ok(())
}

fn slow_separable_pixel(
    input: &ImageF,
    rect: Rect,
    x: i64,
    y: i64,
    radius: i64,
    horz_weights: &[f32],
    vert_weights: &[f32],
) -> StatusOr<f32> {
    let xsize = input.xsize() as i64;
    let ysize = input.ysize() as i64;

    let mut mul = 0.0f32;
    for dy in -radius..=radius {
        let wy = vert_weights[dy.unsigned_abs() as usize * 4];
        let sy = WrapMirror::wrap(rect.y0() as i64 + y + dy, ysize);
        if sy < 0 || sy >= ysize {
            return Err(StatusCode::GenericError);
        }
        let row = input.row(sy as usize);
        for dx in -radius..=radius {
            let wx = horz_weights[dx.unsigned_abs() as usize * 4];
            let sx = WrapMirror::wrap(rect.x0() as i64 + x + dx, xsize);
            if sx < 0 || sx >= xsize {
                return Err(StatusCode::GenericError);
            }
            mul = mul_add_f32(row[sx as usize] * wx, wy, mul);
        }
    }
    Ok(mul)
}

/// Original SlowSeparable5 from lib/jxl/convolve_slow.cc.
pub fn slow_separable5(
    input: &ImageF,
    in_rect: Rect,
    weights: &WeightsSeparable5,
    pool: Option<&ThreadPool>,
    out: &mut ImageF,
    out_rect: Rect,
) -> Status {
    if in_rect.xsize() != out_rect.xsize()
        || in_rect.ysize() != out_rect.ysize()
        || !in_rect.is_inside(Rect::new(0, 0, input.xsize(), input.ysize()))
        || !out_rect.is_inside(Rect::new(0, 0, out.xsize(), out.ysize()))
    {
        return Err(StatusCode::GenericError);
    }
    let horz_weights = &weights.horz;
    let vert_weights = &weights.vert;
    let ysize = in_rect.ysize();
    let process_row = |out: &mut ImageF, task: u32, _thread: usize| -> Status {
        let y = i64::from(task);
        let row_out = &mut out.row_mut(out_rect.y0() + task as usize)[out_rect.x0()..];
        for (x, dst) in row_out.iter_mut().enumerate().take(in_rect.xsize()) {
            *dst =
                slow_separable_pixel(input, in_rect, x as i64, y, 2, horz_weights, vert_weights)?;
        }
        Ok(())
    };
    // SAFETY: The rows write only the exclusively borrowed output plane and
    // read the input plane and weights through shared borrows; none of them
    // holds a thread-affine value.
    unsafe { run_on_pool_exclusive_no_init(pool, 0, ysize as u32, out, process_row) }?;
    Ok(())
}
