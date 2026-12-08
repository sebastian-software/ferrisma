// Copyright (c) the JPEG XL Project Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license in LICENSE.

//! SIMD `SumOfSquareDifferences` from lib/jxl/enc_detect_dots.cc for NEON and
//! AVX2 targets (port ADR 0004).

use super::base::data_parallel::{ThreadPool, run_on_pool_exclusive_no_init};
use super::base::status::StatusOr;
use super::hwy::{Kernel, SimdF32, Target, dispatch};
use super::image::{Image3F, ImageF};

struct Row<'a> {
    orig_row0: &'a [f32],
    orig_row1: &'a [f32],
    orig_row2: &'a [f32],
    smooth_row0: &'a [f32],
    smooth_row1: &'a [f32],
    smooth_row2: &'a [f32],
    sos_row: &'a mut [f32],
    xsize: usize,
}

impl Kernel for Row<'_> {
    type Output = ();
    #[inline(always)]
    fn run<D: SimdF32>(self, d: D) {
        let color_coef0 = d.set(0.0f32);
        let color_coef1 = d.set(10.0f32);
        let color_coef2 = d.set(0.0f32);
        let mut x = 0;
        while x < self.xsize {
            let mut v0 = d.sub(d.load(&self.orig_row0[x..]), d.load(&self.smooth_row0[x..]));
            let mut v1 = d.sub(d.load(&self.orig_row1[x..]), d.load(&self.smooth_row1[x..]));
            let mut v2 = d.sub(d.load(&self.orig_row2[x..]), d.load(&self.smooth_row2[x..]));
            v0 = d.mul(d.mul(v0, v0), color_coef0);
            v1 = d.mul(d.mul(v1, v1), color_coef1);
            v2 = d.mul(d.mul(v2, v2), color_coef2);
            let sos = d.add(v0, d.add(v1, v2));
            d.store(sos, &mut self.sos_row[x..]);
            x += D::LANES;
        }
    }
}

pub fn sum_of_square_differences_simd(
    target: Target,
    forig: &Image3F,
    smooth: &Image3F,
    pool: Option<&ThreadPool>,
) -> StatusOr<ImageF> {
    let memory_manager = forig.memory_manager();
    let xsize = forig.xsize();
    let ysize = forig.ysize();
    let mut sum_of_squares = ImageF::create_in(xsize, ysize, 0, memory_manager)?;
    let process_row = |out: &mut ImageF, task: u32, _thread: usize| {
        let y = task as usize;
        dispatch(
            target,
            Row {
                orig_row0: forig.plane_row(0, y),
                orig_row1: forig.plane_row(1, y),
                orig_row2: forig.plane_row(2, y),
                smooth_row0: smooth.plane_row(0, y),
                smooth_row1: smooth.plane_row(1, y),
                smooth_row2: smooth.plane_row(2, y),
                sos_row: out.row_mut(y),
                xsize,
            },
        );
        Ok(())
    };
    // SAFETY: Each task writes only its own row of `sum_of_squares` and reads
    // `forig` and `smooth` through shared borrows.
    unsafe {
        run_on_pool_exclusive_no_init(pool, 0, ysize as u32, &mut sum_of_squares, process_row)
    }?;
    Ok(sum_of_squares)
}
