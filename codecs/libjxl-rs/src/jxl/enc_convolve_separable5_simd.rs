// Copyright (c) the JPEG XL Project Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license in LICENSE.

//! Separable5 of lib/jxl/enc_convolve_separable5.cc for the NEON and AVX2
//! targets (port ADR 0004), written once against [`SimdF32`] (`HWY_CAPPED(float, 16)`
//! is 4 lanes on NEON and 8 lanes on AVX2, equal to `HWY_FULL(float)`).

use super::base::data_parallel::{ThreadPool, run_on_pool_exclusive_no_init};
use super::base::rect::Rect;
use super::base::status::{Status, StatusCode};
use super::convolve::WeightsSeparable5;
use super::convolve_slow::slow_separable5;
use super::enc_convolve_separable5::border_row_indices;
use super::hwy::{Kernel, SimdF32, Target, dispatch};
use super::image::ImageF;
use super::image_ops::mirror;

const RADIUS: usize = 2;

#[inline(always)]
fn first_l1_indices<D: SimdF32>(d: D) -> D::I {
    const LANES: [i32; 16] = [0, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14];
    d.load_i32(&LANES[..D::LANES])
}

#[inline(always)]
fn first_l2_indices<D: SimdF32>(d: D) -> D::I {
    const LANES: [i32; 16] = [1, 0, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13];
    d.load_i32(&LANES[..D::LANES])
}

#[inline(always)]
fn mirror_lanes<D: SimdF32, const M: i32>(d: D) -> D::I {
    let n = D::LANES as i32;
    let mut indices = [0i32; 16];
    for (i, slot) in indices.iter_mut().enumerate().take(D::LANES) {
        let up = (i as i32 + M).min(n - 1);
        let down = (i as i32 + M - n).max(0);
        *slot = up - down;
    }
    d.load_i32(&indices[..D::LANES])
}

#[inline(always)]
#[expect(clippy::too_many_arguments, reason = "mirrors the source helper")]
fn horz_convolve_first<D: SimdF32>(
    d: D,
    row: &[f32],
    x: usize,
    wh0: D::V,
    wh1: D::V,
    wh2: D::V,
    fl1: D::I,
    fl2: D::I,
) -> D::V {
    let c = d.load(&row[x..]);
    let mul0 = d.mul(c, wh0);
    let l1 = d.table_lookup_lanes(c, fl1);
    let l2 = d.table_lookup_lanes(c, fl2);
    let r1 = d.load(&row[x + 1..]);
    let r2 = d.load(&row[x + 2..]);
    let mul1 = d.mul_add(d.add(l1, r1), wh1, mul0);
    d.mul_add(d.add(l2, r2), wh2, mul1)
}

#[inline(always)]
fn horz_convolve<D: SimdF32>(d: D, row: &[f32], x: usize, wh0: D::V, wh1: D::V, wh2: D::V) -> D::V {
    let c = d.load(&row[x..]);
    let mul0 = d.mul(c, wh0);
    let l1 = d.load(&row[x - 1..]);
    let r1 = d.load(&row[x + 1..]);
    let l2 = d.load(&row[x - 2..]);
    let r2 = d.load(&row[x + 2..]);
    let sum1 = d.add(l1, r1);
    let mul1 = d.mul_add(sum1, wh1, mul0);
    let sum2 = d.add(l2, r2);
    d.mul_add(sum2, wh2, mul1)
}

#[inline(always)]
#[expect(clippy::too_many_arguments, reason = "mirrors the source helper")]
fn horz_convolve_last<D: SimdF32>(
    d: D,
    size_mod_n: usize,
    row: &[f32],
    x: usize,
    xsize: usize,
    wh0: D::V,
    wh1: D::V,
    wh2: D::V,
    ml1: D::I,
    ml2: D::I,
) -> D::V {
    let c = d.load(&row[x..]);
    let mul0 = d.mul(c, wh0);
    let l1 = d.load(&row[x - 1..]);
    let l2 = d.load(&row[x - 2..]);
    let (r1, r2) = if size_mod_n == 0 {
        (d.table_lookup_lanes(c, ml1), d.table_lookup_lanes(c, ml2))
    } else {
        // size_mod_n == 1
        let last = d.load(&row[xsize - D::LANES..]);
        (last, d.table_lookup_lanes(last, ml1))
    };
    let sum1 = d.add(l1, r1);
    let mul1 = d.mul_add(sum1, wh1, mul0);
    let sum2 = d.add(l2, r2);
    d.mul_add(sum2, wh2, mul1)
}

#[inline(always)]
#[expect(clippy::too_many_arguments, reason = "mirrors the source helper")]
fn convolve_row_d<D: SimdF32>(
    d: D,
    size_mod_n: usize,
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

    let wh0 = d.load_dup128(&weights.horz[0..4]);
    let wh1 = d.load_dup128(&weights.horz[4..8]);
    let wh2 = d.load_dup128(&weights.horz[8..12]);
    let wv0 = d.load_dup128(&weights.vert[0..4]);
    let wv1 = d.load_dup128(&weights.vert[4..8]);
    let wv2 = d.load_dup128(&weights.vert[8..12]);
    let fl1 = first_l1_indices(d);
    let fl2 = first_l2_indices(d);
    let ml1 = mirror_lanes::<D, 1>(d);
    let ml2 = mirror_lanes::<D, 2>(d);

    let n = D::LANES;
    let mut x = 0usize;
    while x < RADIUS {
        let conv0 = d.mul(
            horz_convolve_first(d, row_m, x, wh0, wh1, wh2, fl1, fl2),
            wv0,
        );
        let conv1t = horz_convolve_first(d, row_t1, x, wh0, wh1, wh2, fl1, fl2);
        let conv1b = horz_convolve_first(d, row_b1, x, wh0, wh1, wh2, fl1, fl2);
        let conv1 = d.mul_add(d.add(conv1t, conv1b), wv1, conv0);
        let conv2t = horz_convolve_first(d, row_t2, x, wh0, wh1, wh2, fl1, fl2);
        let conv2b = horz_convolve_first(d, row_b2, x, wh0, wh1, wh2, fl1, fl2);
        let conv2 = d.mul_add(d.add(conv2t, conv2b), wv2, conv1);
        d.store(conv2, &mut row_out[x..]);
        x += n;
    }

    while x + n + RADIUS <= xsize {
        let conv0 = d.mul(horz_convolve(d, row_m, x, wh0, wh1, wh2), wv0);
        let conv1t = horz_convolve(d, row_t1, x, wh0, wh1, wh2);
        let conv1b = horz_convolve(d, row_b1, x, wh0, wh1, wh2);
        let conv1 = d.mul_add(d.add(conv1t, conv1b), wv1, conv0);
        let conv2t = horz_convolve(d, row_t2, x, wh0, wh1, wh2);
        let conv2b = horz_convolve(d, row_b2, x, wh0, wh1, wh2);
        let conv2 = d.mul_add(d.add(conv2t, conv2b), wv2, conv1);
        d.store(conv2, &mut row_out[x..]);
        x += n;
    }

    if size_mod_n < RADIUS {
        let conv0 = d.mul(
            horz_convolve_last(d, size_mod_n, row_m, x, xsize, wh0, wh1, wh2, ml1, ml2),
            wv0,
        );
        let conv1t = horz_convolve_last(d, size_mod_n, row_t1, x, xsize, wh0, wh1, wh2, ml1, ml2);
        let conv1b = horz_convolve_last(d, size_mod_n, row_b1, x, xsize, wh0, wh1, wh2, ml1, ml2);
        let conv1 = d.mul_add(d.add(conv1t, conv1b), wv1, conv0);
        let conv2t = horz_convolve_last(d, size_mod_n, row_t2, x, xsize, wh0, wh1, wh2, ml1, ml2);
        let conv2b = horz_convolve_last(d, size_mod_n, row_b2, x, xsize, wh0, wh1, wh2, ml1, ml2);
        let conv2 = d.mul_add(d.add(conv2t, conv2b), wv2, conv1);
        d.store(conv2, &mut row_out[x..]);
        x += n;
    }

    if size_mod_n != 0 {
        let rows = [row_t2, row_t1, row_m, row_b1, row_b2];
        let xs = xsize as i64;
        while x < xsize {
            let mut mul = 0.0f32;
            for dy in -2i64..=2 {
                let wy = weights.vert[dy.unsigned_abs() as usize * 4];
                let clamped_row = rows[(dy + 2) as usize];
                for dx in -2i64..=2 {
                    let wx = weights.horz[dx.unsigned_abs() as usize * 4];
                    let clamped_x = mirror(x as i64 + dx, xs) as usize;
                    mul = (clamped_row[clamped_x] * wx).mul_add(wy, mul);
                }
            }
            row_out[x] = mul;
            x += 1;
        }
    }
}

struct Row<'a> {
    size_mod_n: usize,
    input: &'a ImageF,
    rect: Rect,
    weights: &'a WeightsSeparable5,
    y: usize,
    border: bool,
    row_out: &'a mut [f32],
}
impl Kernel for Row<'_> {
    type Output = ();
    #[inline(always)]
    fn run<D: SimdF32>(self, d: D) {
        convolve_row_d(
            d,
            self.size_mod_n,
            self.input,
            self.rect,
            self.weights,
            self.y,
            self.border,
            self.row_out,
        );
    }
}

/// `Separable5` instantiated for one SIMD target (NEON or AVX2).
pub fn separable5_simd(
    target: Target,
    input: &ImageF,
    rect: Rect,
    weights: &WeightsSeparable5,
    pool: Option<&ThreadPool>,
    out: &mut ImageF,
) -> Status {
    let lanes = target.lanes();
    let min_width = lanes + RADIUS;
    if rect.xsize() < min_width {
        let out_rect = Rect::new(0, 0, out.xsize(), out.ysize());
        return slow_separable5(input, rect, weights, pool, out, out_rect);
    }
    if rect.xsize() != out.xsize() || rect.ysize() != out.ysize() {
        return Err(StatusCode::GenericError);
    }
    let size_mod_n = (rect.xsize() % lanes).min(3);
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
            dispatch(
                target,
                Row {
                    size_mod_n,
                    input,
                    rect,
                    weights,
                    y,
                    border: true,
                    row_out: out.row_mut(y),
                },
            );
        }
    }
    if yend > ybegin {
        let begin = (ybegin - rect.y0()) as u32;
        let end = (yend - rect.y0()) as u32;
        let process_row = |out: &mut ImageF, y: u32, _thread: usize| -> Status {
            dispatch(
                target,
                Row {
                    size_mod_n,
                    input,
                    rect,
                    weights,
                    y: y as usize,
                    border: false,
                    row_out: out.row_mut(y as usize),
                },
            );
            Ok(())
        };
        // SAFETY: Each task writes only its own row of `out` and reads `input`
        // and `weights` through shared borrows.
        unsafe { run_on_pool_exclusive_no_init(pool, begin, end, out, process_row) }?;
    }
    if yend < rect.y1() {
        for y in (yend - rect.y0())..rect.ysize() {
            dispatch(
                target,
                Row {
                    size_mod_n,
                    input,
                    rect,
                    weights,
                    y,
                    border: true,
                    row_out: out.row_mut(y),
                },
            );
        }
    }
    Ok(())
}
